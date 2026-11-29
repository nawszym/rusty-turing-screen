using System.Security.Principal;
using System.Text.Json;
using LibreHardwareMonitor.Hardware;

namespace RustyTuringScreen;

/// <summary>
/// Thin hardware adapter. When the app runs elevated it reads CPU temperature
/// from LibreHardwareMonitor and hands it to Rust through rts_sensors_override;
/// Rust still owns the snapshot, history and formatting. Without LHM data the
/// override is cleared and the normal sysinfo/WMI path applies.
/// </summary>
internal sealed class LhmSensorBridge : IDisposable
{
    private readonly Timer _timer;
    private Computer? _computer;
    private int _busy;

    public static bool IsElevated { get; } = new WindowsPrincipal(
        WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);

    public LhmSensorBridge() => _timer = new Timer(_ => Poll(), null, 0, 1000);

    private void Poll()
    {
        if (Interlocked.Exchange(ref _busy, 1) != 0) return;
        try
        {
            if (!IsElevated)
            {
                Clear();
                return;
            }

            _computer ??= CreateComputer();
            if (_computer is null)
            {
                Clear();
                return;
            }

            var values = new List<SensorOverride>();
            foreach (var hardware in _computer.Hardware)
            {
                if (hardware.HardwareType != HardwareType.Cpu) continue;
                hardware.Update();
                var temperature = PickTemperature(hardware);
                if (temperature is not null)
                {
                    values.Add(new SensorOverride(
                        "cpu.temp", temperature, $"{temperature:0}°C", true));
                }
            }
            Push(values);
        }
        catch
        {
            // A missing DLL, locked driver or unsupported CPU must never
            // break the app: fall back to the Rust sensor path.
            Clear();
        }
        finally
        {
            Interlocked.Exchange(ref _busy, 0);
        }
    }

    private static Computer? CreateComputer()
    {
        var computer = new Computer { IsCpuEnabled = true, IsGpuEnabled = true };
        computer.Open();
        return computer;
    }

    private static double? PickTemperature(IHardware hardware)
    {
        var sensors = hardware.Sensors
            .Where(sensor => sensor.SensorType == SensorType.Temperature
                && sensor.Value is float value && !float.IsNaN(value))
            .ToList();
        double? First(params string[] prefixes) => sensors
            .FirstOrDefault(sensor => prefixes.Any(prefix =>
                sensor.Name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase)))?.Value;

        // Prefer the package/package-like reading; Tctl/Tdie is the typical
        // AMD Ryzen value. Any "Core..." sensor is the last resort.
        return First("Core Average", "CPU Package", "Tctl", "Core (Tctl", "Core Max")
            ?? First("Core");
    }

    private static void Push(List<SensorOverride> values)
        => RustNative.SensorsOverride(JsonSerializer.Serialize(values), out _);

    private static void Clear()
        => RustNative.SensorsOverride("[]", out _);

    public void Dispose() => _timer.Dispose();

    private sealed record SensorOverride(string id, double? numeric, string display, bool available);
}
