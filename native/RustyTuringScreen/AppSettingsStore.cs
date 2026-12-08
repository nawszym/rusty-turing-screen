using System;
using System.IO;
using System.Security.Cryptography;
using System.Text;
using System.Text.Json;
using Microsoft.Win32;

namespace RustyTuringScreen;

/// <summary>
/// Shared application settings in %APPDATA%\RustyTuring\settings.json. One store
/// prevents saving the language from overwriting the author or projects folder.
/// </summary>
internal static class AppSettingsStore
{
    private static string? _language;
    private static string? _defaultAuthor;
    private static string? _projectsDirectory;
    private static uint _liveIntervalMs = 2000;
    private static string? _activeProjectFile;
    // Streamer credentials are app-wide (Twitch Helix and Kick app tokens).
    // Every user registers their own app; nothing is shipped with the program.
    // Each secret is DPAPI-encrypted at rest with its own entropy and only
    // decrypted in memory on demand.
    private static string? _twitchClientId;
    private static string? _twitchClientSecretProtected;
    private static string? _kickClientId;
    private static string? _kickClientSecretProtected;
    private static uint _streamersPollSeconds = 30;
    private const string TwitchEntropy = "RustyTuring.Twitch.v1";
    private const string KickEntropy = "RustyTuring.Kick.v1";
    // Autostart is enabled by default. The app registers itself on first launch
    // so the user does not have to toggle it on manually; an explicit opt-out
    // in App Settings is persisted and honoured.
    private static bool _startWithWindows = true;
    private static bool _backlightOffOnExit = true;
    private static int _trayBrightness = 80;
    private static bool _autostartSetupDismissed;
    private static bool _loaded;

    public static string? Language
    {
        get { Load(); return _language; }
    }

    /// <summary>Raw setting. Empty means "use the Windows user name".</summary>
    public static string DefaultAuthor
    {
        get { Load(); return _defaultAuthor ?? ""; }
    }

    /// <summary>The author actually used for new projects.</summary>
    public static string EffectiveAuthor
        => string.IsNullOrWhiteSpace(DefaultAuthor) ? Environment.UserName : DefaultAuthor;

    public static string ProjectsDirectory
    {
        get
        {
            Load();
            return string.IsNullOrWhiteSpace(_projectsDirectory)
                ? AppPaths.DefaultProjectsDirectory
                : _projectsDirectory!;
        }
    }

    public static uint LiveIntervalMs
    {
        get { Load(); return _liveIntervalMs; }
    }

    /// <summary>Helix application Client ID; empty means Twitch is off.</summary>
    public static string TwitchClientId
    {
        get { Load(); return _twitchClientId ?? ""; }
    }

    /// <summary>Decrypted Twitch Client Secret. Never persisted in clear text.</summary>
    public static string TwitchClientSecret
    {
        get { Load(); return Unprotect(_twitchClientSecretProtected, TwitchEntropy); }
    }

    public static bool TwitchConfigured
        => TwitchClientId.Length > 0 && TwitchClientSecret.Length > 0;

    public static void SetTwitchCredentials(string clientId, string clientSecret)
    {
        Load();
        var id = (clientId ?? "").Trim();
        var secret = (clientSecret ?? "").Trim();
        var protectedSecret = secret.Length == 0 ? "" : Protect(secret, TwitchEntropy);
        if (string.Equals(_twitchClientId, id, StringComparison.Ordinal)
            && string.Equals(_twitchClientSecretProtected, protectedSecret, StringComparison.Ordinal))
            return;
        _twitchClientId = id;
        _twitchClientSecretProtected = protectedSecret;
        Save();
    }

    /// <summary>Kick application Client ID; empty means Kick is off.</summary>
    public static string KickClientId
    {
        get { Load(); return _kickClientId ?? ""; }
    }

    /// <summary>Decrypted Kick Client Secret. Never persisted in clear text.</summary>
    public static string KickClientSecret
    {
        get { Load(); return Unprotect(_kickClientSecretProtected, KickEntropy); }
    }

    public static bool KickConfigured
        => KickClientId.Length > 0 && KickClientSecret.Length > 0;

    public static void SetKickCredentials(string clientId, string clientSecret)
    {
        Load();
        var id = (clientId ?? "").Trim();
        var secret = (clientSecret ?? "").Trim();
        var protectedSecret = secret.Length == 0 ? "" : Protect(secret, KickEntropy);
        if (string.Equals(_kickClientId, id, StringComparison.Ordinal)
            && string.Equals(_kickClientSecretProtected, protectedSecret, StringComparison.Ordinal))
            return;
        _kickClientId = id;
        _kickClientSecretProtected = protectedSecret;
        Save();
    }

    /// <summary>One shared cadence for both streamer platforms.</summary>
    public static uint StreamersPollSeconds
    {
        get { Load(); return _streamersPollSeconds; }
    }

    public static void SetStreamersPollSeconds(uint seconds)
    {
        Load();
        var value = Math.Clamp(seconds, 15u, 300u);
        if (_streamersPollSeconds == value) return;
        _streamersPollSeconds = value;
        Save();
    }

    private static string Protect(string value, string entropyText)
    {
        try
        {
            var bytes = Encoding.UTF8.GetBytes(value);
            var entropy = Encoding.UTF8.GetBytes(entropyText);
            var cipher = ProtectedData.Protect(bytes, entropy, DataProtectionScope.CurrentUser);
            return Convert.ToBase64String(cipher);
        }
        catch
        {
            // Without DPAPI the secret cannot be stored; keep the platform off.
            return "";
        }
    }

    private static string Unprotect(string? value, string entropyText)
    {
        if (string.IsNullOrEmpty(value)) return "";
        try
        {
            var cipher = Convert.FromBase64String(value);
            var entropy = Encoding.UTF8.GetBytes(entropyText);
            var bytes = ProtectedData.Unprotect(cipher, entropy, DataProtectionScope.CurrentUser);
            return Encoding.UTF8.GetString(bytes);
        }
        catch
        {
            return "";
        }
    }

    public static string? ActiveProjectFile
    {
        get { Load(); return _activeProjectFile; }
    }

    public static bool StartWithWindows
    {
        get { Load(); return _startWithWindows; }
    }

    public static void SetLiveInterval(uint ms)
    {
        Load();
        var value = Math.Clamp(ms, 500u, 60_000u);
        if (_liveIntervalMs == value) return;
        _liveIntervalMs = value;
        Save();
    }

    public static void SetActiveProject(string? file)
    {
        Load();
        if (string.Equals(_activeProjectFile, file, StringComparison.OrdinalIgnoreCase)) return;
        _activeProjectFile = file;
        Save();
    }

    /// <summary>
    /// Reconciles the Run key with the persisted choice at every startup. When
    /// autostart is on this refreshes the command so it always points at the
    /// current executable (e.g. after a rebuild in a different folder).
    /// </summary>
    public static void EnsureStartWithWindows()
    {
        Load();
        // An elevated scheduled task owns autostart; adding a Run key too
        // would start two instances at logon. While running elevated, refresh
        // its command so a rebuilt/moved exe stays correct.
        AutostartManager.EnsureTaskPath();
        if (AutostartManager.TaskExists()) return;
        ApplyStartWithWindows(_startWithWindows);
        // Persist the default on first launch so the choice is explicit and
        // survives even if no other setting is ever changed.
        Save();
    }

    /// <summary>
    /// Set after the user declines the one-time UAC prompt so a later launch
    /// does not ask again. The App Settings button can still retry.
    /// </summary>
    public static bool AutostartSetupDismissed
    {
        get { Load(); return _autostartSetupDismissed; }
    }

    public static void SetAutostartSetupDismissed(bool dismissed)
    {
        Load();
        if (_autostartSetupDismissed == dismissed) return;
        _autostartSetupDismissed = dismissed;
        Save();
    }

    public static void SetStartWithWindows(bool enabled)
    {
        Load();
        _startWithWindows = enabled;
        if (AutostartManager.TaskExists())
        {
            if (!AutostartManager.SetTask(enabled, out _) && enabled)
                ApplyStartWithWindows(true);
        }
        else
        {
            ApplyStartWithWindows(enabled);
        }
        Save();
    }

    private static void ApplyStartWithWindows(bool enabled)
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(
                @"Software\Microsoft\Windows\CurrentVersion\Run", true);
            if (key is null) return;
            if (enabled)
            {
                var exe = Environment.ProcessPath;
                if (!string.IsNullOrEmpty(exe))
                    key.SetValue("RustyTuringScreen", $"\"{exe}\" --tray");
            }
            else
            {
                key.DeleteValue("RustyTuringScreen", false);
            }
        }
        catch
        {
            // A locked registry must not break the editor.
        }
    }

    /// <summary>Brightness chosen in the tray menu. -1 means Off.</summary>
    public static int TrayBrightness
    {
        get { Load(); return _trayBrightness; }
    }

    public static void SetTrayBrightness(int choice)
    {
        Load();
        var value = choice < 0 ? -1 : Math.Min(choice, 100);
        if (_trayBrightness == value) return;
        _trayBrightness = value;
        Save();
    }

    /// <summary>Experimental: sends ScreenOff on exit instead of only a black frame.</summary>
    public static bool BacklightOffOnExit
    {
        get { Load(); return _backlightOffOnExit; }
    }

    public static void SetBacklightOffOnExit(bool enabled)
    {
        Load();
        if (_backlightOffOnExit == enabled) return;
        _backlightOffOnExit = enabled;
        Save();
    }

    public static void SetLanguage(string code)
    {
        Load();
        if (string.Equals(_language, code, StringComparison.Ordinal)) return;
        _language = code;
        Save();
    }

    public static void SetDefaultAuthor(string value)
    {
        Load();
        value ??= string.Empty;
        if (string.Equals(_defaultAuthor, value, StringComparison.Ordinal)) return;
        _defaultAuthor = value;
        Save();
    }

    public static void SetProjectsDirectory(string value)
    {
        Load();
        var normalized = string.IsNullOrWhiteSpace(value)
            ? null
            : Path.GetFullPath(value.Trim().TrimEnd(
                Path.DirectorySeparatorChar, Path.AltDirectorySeparatorChar));
        if (string.Equals(_projectsDirectory, normalized, StringComparison.OrdinalIgnoreCase)) return;
        _projectsDirectory = normalized;
        Save();
    }

    private static void Load()
    {
        AppPaths.Initialize();
        if (_loaded) return;
        _loaded = true;
        try
        {
            if (!File.Exists(AppPaths.SettingsPath)) return;
            using var document = JsonDocument.Parse(File.ReadAllText(AppPaths.SettingsPath));
            var root = document.RootElement;
            if (root.TryGetProperty("language", out var language)) _language = language.GetString();
            if (root.TryGetProperty("defaultAuthor", out var author)) _defaultAuthor = author.GetString();
            if (root.TryGetProperty("projectsDirectory", out var directory))
                _projectsDirectory = directory.GetString();
            if (root.TryGetProperty("liveIntervalMs", out var interval)
                && interval.ValueKind == JsonValueKind.Number)
                _liveIntervalMs = interval.GetUInt32();
            if (root.TryGetProperty("twitchClientId", out var twitchId))
                _twitchClientId = twitchId.GetString();
            if (root.TryGetProperty("twitchClientSecretProtected", out var twitchSecret))
                _twitchClientSecretProtected = twitchSecret.GetString();
            if (root.TryGetProperty("kickClientId", out var kickId))
                _kickClientId = kickId.GetString();
            if (root.TryGetProperty("kickClientSecretProtected", out var kickSecret))
                _kickClientSecretProtected = kickSecret.GetString();
            if (root.TryGetProperty("streamersPollSeconds", out var poll)
                && poll.ValueKind == JsonValueKind.Number)
                _streamersPollSeconds = Math.Clamp(poll.GetUInt32(), 15u, 300u);
            else if (root.TryGetProperty("twitchPollSeconds", out var legacyPoll)
                && legacyPoll.ValueKind == JsonValueKind.Number)
                _streamersPollSeconds = Math.Clamp(legacyPoll.GetUInt32(), 15u, 300u);
            if (root.TryGetProperty("activeProjectFile", out var active))
                _activeProjectFile = active.GetString();
            if (root.TryGetProperty("startWithWindows", out var autostart)
                && (autostart.ValueKind == JsonValueKind.True
                    || autostart.ValueKind == JsonValueKind.False))
                _startWithWindows = autostart.GetBoolean();
            if (root.TryGetProperty("backlightOffOnExit", out var backlight))
                _backlightOffOnExit = backlight.ValueKind != JsonValueKind.False;
            if (root.TryGetProperty("trayBrightness", out var brightness)
                && brightness.ValueKind == JsonValueKind.Number)
                _trayBrightness = Math.Max(-1, Math.Min(brightness.GetInt32(), 100));
            if (root.TryGetProperty("autostartSetupDismissed", out var dismissed)
                && dismissed.ValueKind is JsonValueKind.True or JsonValueKind.False)
                _autostartSetupDismissed = dismissed.GetBoolean();
        }
        catch
        {
            // A broken settings file must never block startup.
        }
    }

    private static void Save()
    {
        try
        {
            var path = AppPaths.SettingsPath;
            var directory = Path.GetDirectoryName(path);
            if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);
            File.WriteAllText(path, JsonSerializer.Serialize(new
            {
                language = _language,
                defaultAuthor = _defaultAuthor,
                projectsDirectory = _projectsDirectory,
                liveIntervalMs = _liveIntervalMs,
                twitchClientId = _twitchClientId,
                twitchClientSecretProtected = _twitchClientSecretProtected,
                kickClientId = _kickClientId,
                kickClientSecretProtected = _kickClientSecretProtected,
                streamersPollSeconds = _streamersPollSeconds,
                activeProjectFile = _activeProjectFile,
                startWithWindows = _startWithWindows,
                backlightOffOnExit = _backlightOffOnExit,
                trayBrightness = _trayBrightness,
                autostartSetupDismissed = _autostartSetupDismissed,
            }));
        }
        catch
        {
            // Settings still work for this session even if saving fails.
        }
    }
}
