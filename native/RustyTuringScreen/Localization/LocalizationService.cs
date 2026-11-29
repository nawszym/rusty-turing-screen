using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text.Json;

namespace RustyTuringScreen.Localization;

/// <summary>Binding bridge: XAML binds to Strings[...] and refreshes on language change.</summary>
public sealed class LocalizationBridge : INotifyPropertyChanged
{
    public StringCatalog Strings => LocalizationService.Current;

    public event PropertyChangedEventHandler? PropertyChanged;

    public void Refresh()
        => PropertyChanged?.Invoke(this, new PropertyChangedEventArgs(nameof(Strings)));
}

/// <summary>
/// Language registry loaded from %APPDATA%\RustyTuring\Localization\*.json.
/// Dropping in another JSON file and clicking Reload adds a language without a rebuild.
/// </summary>
public static class LocalizationService
{
    private const string DefaultLanguage = "en";

    private static readonly List<StringCatalog> _languages = new();
    private static StringCatalog _current = new(DefaultLanguage, "English", new Dictionary<string, string>());
    private static LocalizationBridge? _bridge;

    public static IReadOnlyList<StringCatalog> Languages => _languages;
    public static StringCatalog Current => _current;

    public static void Initialize(LocalizationBridge bridge)
    {
        _bridge = bridge;
        LoadCatalogs(preserveCurrent: false);
    }

    public static void Reload() => LoadCatalogs(preserveCurrent: true);

    private static void LoadCatalogs(bool preserveCurrent)
    {
        var previousCode = preserveCurrent ? _current.Code : null;
        var catalogs = LoadFrom(AppPaths.LocalizationDirectory);
        if (catalogs.Count == 0) catalogs = LoadFrom(AppPaths.BundledLocalizationDirectory);

        _languages.Clear();
        if (catalogs.Count == 0)
        {
            _languages.Add(_current);
            return;
        }

        var fallback = catalogs.FirstOrDefault(catalog => catalog.Code == DefaultLanguage)
            ?? catalogs[0];
        foreach (var catalog in catalogs)
            if (!ReferenceEquals(catalog, fallback)) catalog.Fallback = fallback;

        catalogs.Sort((a, b) => string.CompareOrdinal(a.Code, b.Code));
        _languages.AddRange(catalogs);

        var saved = AppSettingsStore.Language ?? DefaultLanguage;
        _current = (previousCode is null
                        ? null
                        : _languages.FirstOrDefault(c => c.Code.Equals(previousCode, StringComparison.OrdinalIgnoreCase)))
                   ?? _languages.FirstOrDefault(c => c.Code.Equals(saved, StringComparison.OrdinalIgnoreCase))
                   ?? _languages.FirstOrDefault(c => c.Code == DefaultLanguage)
                   ?? _languages[0];

        _bridge?.Refresh();
    }

    private static List<StringCatalog> LoadFrom(string directory)
    {
        var result = new List<StringCatalog>();
        if (!Directory.Exists(directory)) return result;

        foreach (var file in Directory.EnumerateFiles(directory, "*.json"))
        {
            var code = Path.GetFileNameWithoutExtension(file);
            try
            {
                using var document = JsonDocument.Parse(File.ReadAllText(file));
                var root = document.RootElement;
                var displayName = root.TryGetProperty("languageName", out var name)
                    ? name.GetString() ?? code
                    : code;
                var strings = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
                if (root.TryGetProperty("strings", out var values))
                {
                    foreach (var property in values.EnumerateObject())
                        strings[property.Name] = property.Value.GetString() ?? property.Name;
                }
                result.Add(new StringCatalog(code, displayName, strings));
            }
            catch (JsonException) { }
            catch (IOException) { }
            catch (UnauthorizedAccessException) { }
        }
        return result;
    }

    public static void SetLanguage(string code)
    {
        var next = _languages.FirstOrDefault(c => c.Code == code);
        if (next is null || ReferenceEquals(next, _current)) return;
        _current = next;
        AppSettingsStore.SetLanguage(code);
        _bridge?.Refresh();
    }

    public static string Get(string key) => _current[key];

    public static string Format(string key, params object[] args)
    {
        var pattern = _current[key];
        try
        {
            return string.Format(CultureInfo.CurrentCulture, pattern, args);
        }
        catch (FormatException)
        {
            return pattern;
        }
    }
}
