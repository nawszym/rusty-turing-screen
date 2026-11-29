using System.Diagnostics;

namespace RustyTuringScreen;

/// <summary>
/// Elevated autostart. A scheduled task with "highest privileges" starts the
/// app silently at every logon, so LibreHardwareMonitor can read CPU sensors
/// without a UAC prompt. The task name is fixed; the account is whichever user
/// runs the one-time elevated setup.
/// </summary>
internal static class AutostartManager
{
    private const string TaskName = "RustyTuringScreen";
    private const string InstallArgument = "--install-autostart";

    public static bool TaskExists()
    {
        try
        {
            using var process = Run("/Query", $"/TN \"{TaskName}\" /FO LIST");
            return process.ExitCode == 0;
        }
        catch
        {
            return false;
        }
    }

    /// <summary>Creates or removes the elevated logon task. Needs elevation.</summary>
    public static bool SetTask(bool enabled, out string? error)
    {
        error = null;
        var exe = Environment.ProcessPath;
        if (string.IsNullOrEmpty(exe))
        {
            error = "Cannot determine the application path.";
            return false;
        }

        try
        {
            using var process = enabled
                ? Run("/Create", $"/TN \"{TaskName}\" /TR \"\\\"{exe}\\\" --tray\" /SC ONLOGON /RL HIGHEST /F")
                : Run("/Delete", $"/TN \"{TaskName}\" /F");
            process.WaitForExit(5000);
            if (process.ExitCode != 0)
                error = process.StandardError.ReadToEnd().Trim();
            return process.ExitCode == 0;
        }
        catch (Exception exception)
        {
            error = exception.Message;
            return false;
        }
    }

    /// <summary>Refreshes the task command after a rebuild or folder move.</summary>
    public static void EnsureTaskPath()
    {
        if (!LhmSensorBridge.IsElevated || !TaskExists()) return;
        SetTask(true, out _);
    }

    /// <summary>
    /// Requests elevation of this executable. Returns false when the user
    /// declines the UAC prompt or elevation is otherwise unavailable.
    /// </summary>
    public static bool RequestElevatedInstall(bool window, int parentPid, bool restart)
    {
        var exe = Environment.ProcessPath;
        if (string.IsNullOrEmpty(exe)) return false;
        try
        {
            var arguments = $"{InstallArgument} --parent={parentPid}"
                + (restart ? " --restart" : " --no-restart")
                + (window ? " --window" : " --tray");
            using var process = Process.Start(new ProcessStartInfo(exe, arguments)
            {
                UseShellExecute = true,
                Verb = "runas",
            });
            return process is not null;
        }
        catch
        {
            return false;
        }
    }

    /// <summary>
    /// Runs inside the elevated helper: installs the task, drops the Run key
    /// and starts a normal elevated instance so sensors work in this session.
    /// </summary>
    public static void RunElevatedInstall(int parentPid, bool window, bool restart)
    {
        if (!LhmSensorBridge.IsElevated) return;
        if (!SetTask(true, out _)) return;
        RemoveRunKey();
        if (!restart) return;

        // The first-launch caller exits and releases the single-instance
        // mutex before this elevated instance starts the replacement.
        try
        {
            var parent = Process.GetProcessById(parentPid);
            parent.WaitForExit(8000);
        }
        catch
        {
            // The parent may already be gone; the mutex is released on exit.
        }

        var exe = Environment.ProcessPath;
        if (string.IsNullOrEmpty(exe)) return;
        Process.Start(new ProcessStartInfo(exe, window ? "--window" : "--tray")
        {
            UseShellExecute = true,
        });
    }

    private static void RemoveRunKey()
        => Microsoft.Win32.Registry.CurrentUser
            .OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Run", true)
            ?.DeleteValue("RustyTuringScreen", false);

    private static Process Run(string verb, string arguments) => Process.Start(new ProcessStartInfo
    {
        FileName = "schtasks.exe",
        Arguments = $"{verb} {arguments}",
        UseShellExecute = false,
        CreateNoWindow = true,
        RedirectStandardError = true,
    }) ?? throw new InvalidOperationException("Cannot start schtasks.exe.");
}
