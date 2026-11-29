using System;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices;
using System.Threading;
using Microsoft.UI.Xaml;
using RustyTuringScreen.Localization;

namespace RustyTuringScreen;

public partial class App : Application
{
    private const string InstanceMutexName = @"Local\RustyTuringScreen";
    private const int WM_APP = 0x8000;
    private const int WM_SHOW = WM_APP + 2;
    private const uint SMTO_ABORTIFHUNG = 0x0002;

    private static Mutex? _instanceMutex;
    private static LhmSensorBridge? _sensorBridge;

    public static MainWindow? MainWindow { get; private set; }
    public static LocalizationBridge Localization { get; } = new();
    public static bool TrayOnly { get; private set; }

    public App()
    {
        InitializeComponent();
        // Last-resort graceful cleanup; forced process kills cannot be caught.
        // Every graceful process exit follows the same screen-off path as
        // tray Quit. Forced kills cannot be intercepted by any hook.
        AppDomain.CurrentDomain.ProcessExit += (_, _) => ShutdownCore(fast: true, exitApp: false);
        UnhandledException += (_, args) =>
        {
            try
            {
                var log = Path.Combine(AppPaths.DataDirectory, "crash.log");
                Directory.CreateDirectory(AppPaths.DataDirectory);
                File.AppendAllText(log,
                    $"[{DateTime.Now:O}] {args.Exception}\n\n");
            }
            catch
            {
                // Logging must never mask the original failure.
            }
            try { ShutdownCore(fast: true, exitApp: false); } catch { /* best effort */ }
        };
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        var arguments = Environment.GetCommandLineArgs();

        // One-time elevated helper requested by the first launch or the
        // App Settings button. It installs the logon task and then starts a
        // normal elevated instance, so no further UAC prompts are needed.
        if (arguments.Contains("--install-autostart"))
        {
            var parentArgument = arguments.FirstOrDefault(
                value => value.StartsWith("--parent=", StringComparison.Ordinal));
            _ = int.TryParse(parentArgument?["--parent=".Length..], out var parentPid);
            AutostartManager.RunElevatedInstall(
                parentPid, arguments.Contains("--window"), arguments.Contains("--restart"));
            Exit();
            return;
        }

        // The app lives in the tray by default; --window opens the full UI.
        TrayOnly = !arguments.Contains("--window");
        _instanceMutex = new Mutex(true, InstanceMutexName, out var createdNew);
        if (!createdNew)
        {
            SignalExistingInstance();
            Exit();
            return;
        }

        // First launch self-installs elevated autostart. The UAC prompt is
        // unavoidable, but it is the only one. A refusal is remembered and the
        // app starts normally; the settings button can retry at any time.
        if (!LhmSensorBridge.IsElevated
            && !AutostartManager.TaskExists()
            && !AppSettingsStore.AutostartSetupDismissed)
        {
            if (AutostartManager.RequestElevatedInstall(
                    !TrayOnly, Environment.ProcessId, restart: true))
            {
                try { _instanceMutex.ReleaseMutex(); } catch { /* already released */ }
                _instanceMutex.Dispose();
                _instanceMutex = null;
                Exit();
                return;
            }
            AppSettingsStore.SetAutostartSetupDismissed(true);
        }

        AppPaths.Initialize();
        // Autostart is on by default and reconciled on every launch, so the
        // user never has to enable it manually. An explicit opt-out is kept.
        AppSettingsStore.EnsureStartWithWindows();
        LocalizationService.Initialize(Localization);

        // rts_ffi.dll imports VCRUNTIME140.dll from the VC++ Redistributable.
        // Probe functionally before MainWindow issues its first rts_* call.
        if (!CanLoadRustFfi())
        {
            new VcRedistWindow().Activate();
            return;
        }

        RustNative.EnsureDefaults(AppPaths.DataDirectory, AppPaths.BundledFontsDirectory, out _);
        RustNative.RuntimeStart(out _);
        // Runs only when elevated; otherwise it keeps pushing an empty override
        // so Rust's own sensor path stays authoritative.
        _sensorBridge = new LhmSensorBridge();
        RustNative.RuntimeSetInterval(AppSettingsStore.LiveIntervalMs, out _);
        RustNative.RuntimeSetBrightness(AppSettingsStore.TrayBrightness, out _);
        if (File.Exists(AppPaths.DeployedProjectFile))
            RustNative.RuntimeSetProjectFile(
                AppPaths.DeployedProjectFile,
                AppPaths.DataDirectory,
                out _);
        else
            RustNative.RuntimeSetMode("paused", out _);

        MainWindow = new MainWindow();
        if (TrayOnly) MainWindow.HideToTray();
        else MainWindow.Activate();
    }

    /// <summary>Cleans up the background loop and leaves no orphaned process.</summary>
    public static void Shutdown(bool fast = false) => ShutdownCore(fast, exitApp: true);

    /// <summary>Shared screen-off and cleanup path for every exit reason.</summary>
    private static void ShutdownCore(bool fast, bool exitApp)
    {
        MainWindow?.MarkExiting();
        _sensorBridge?.Dispose();
        _sensorBridge = null;
        RustNative.RuntimeShutdown(AppSettingsStore.BacklightOffOnExit, fast, out _);
        MainWindow?.DisposeTray();
        if (exitApp)
        {
            try { _instanceMutex?.ReleaseMutex(); } catch { /* already released */ }
            _instanceMutex?.Dispose();
            _instanceMutex = null;
            Current.Exit();
        }
    }

    private static void SignalExistingInstance()
    {
        try
        {
            using var show = EventWaitHandle.OpenExisting(TrayIcon.ShowEventName);
            show.Set();
        }
        catch
        {
            // The running instance may still be starting up.
        }
    }

    private static bool CanLoadRustFfi()
    {
        var library = Path.Combine(AppContext.BaseDirectory, "rts_ffi.dll");
        if (!File.Exists(library)) return false;
        try
        {
            return NativeLibrary.TryLoad(library, out _);
        }
        catch
        {
            return false;
        }
    }

    [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint message,
        IntPtr wParam, IntPtr lParam, uint flags, uint timeout, out IntPtr result);
}
