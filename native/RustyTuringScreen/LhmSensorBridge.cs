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
    private static readonly string[] PreferredPrefixes =
        { "Core Average", "CPU Package", "Tctl", "Core (Tctl", "Core Max" };

    private readonly Timer? _timer;
    private Computer? _computer;
    private int _busy;
    private bool _disposed;

    public static bool IsElevated { get; } = new WindowsPrincipal(
        WindowsIdentity.GetCurrent()).IsInRole(WindowsBuiltInRole.Administrator);

    public LhmSensorBridge()
    {
        // Without elevation LHM cannot read CPU temperature; clear once and
        // never wake a background timer.
        if (!IsElevated)
        {
            Clear();
            return;
        }
        _timer = new Timer(_ => Poll(), null, 0, 1000);
    }

    private void Poll()
    {
        if (_disposed || Interlocked.Exchange(ref _busy, 1) != 0) return;
        try
        {
            _computer ??= CreateComputer();
            if (_computer is null)
            {
                Clear();
                return;
            }

            SensorOverride? reading = null;
            foreach (var hardware in _computer.Hardware)
            {
                if (hardware.HardwareType != HardwareType.Cpu) continue;
                hardware.Update();
                var temperature = PickTemperature(hardware);
                if (temperature is not null)
                {
                    reading = new SensorOverride(
                        "cpu.temp", temperature, $"{temperature:0}°C", true);
                    break;
                }
            }
            if (reading is not null)
                Push(reading);
            else
                Clear();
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
        // Only CPU is needed; GPU metrics come from ADLX in Rust.
        var computer = new Computer { IsCpuEnabled = true };
        computer.Open();
        return computer;
    }

    private static double? PickTemperature(IHardware hardware)
    {
        double? fallbackCore = null;
        foreach (var sensor in hardware.Sensors)
        {
            if (sensor.SensorType != SensorType.Temperature
                || sensor.Value is not float value
                || float.IsNaN(value))
            {
                continue;
            }

            foreach (var prefix in PreferredPrefixes)
            {
                if (sensor.Name.StartsWith(prefix, StringComparison.OrdinalIgnoreCase))
                    return value;
            }

            if (fallbackCore is null
                && sensor.Name.StartsWith("Core", StringComparison.OrdinalIgnoreCase))
            {
                fallbackCore = value;
            }
        }
        return fallbackCore;
    }

    private static void Push(SensorOverride value)
        => RustNative.SensorsOverride(
            JsonSerializer.Serialize(new[] { value }), out _);

    private static void Clear()
        => RustNative.SensorsOverride("[]", out _);

    public void Dispose()
    {
        _disposed = true;
        _timer?.Dispose();
        try { _computer?.Close(); } catch { /* best effort */ }
        _computer = null;
    }

    private sealed record SensorOverride(string id, double? numeric, string display, bool available);
}
