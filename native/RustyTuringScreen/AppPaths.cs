using System;
using System.IO;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace RustyTuringScreen;

/// <summary>
/// Application data lives in %APPDATA%\RustyTuring so projects, settings and
/// localization files survive updates and moving the executable folder.
/// </summary>
internal static class AppPaths
{
    private const string AppDataFolder = "RustyTuring";

    public static string DataDirectory { get; } = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), AppDataFolder);

    public static string DefaultProjectsDirectory => Path.Combine(DataDirectory, "Projects");

    public static string ProjectsDirectory => AppSettingsStore.ProjectsDirectory;

    public static string SettingsPath => Path.Combine(DataDirectory, "settings.json");

    public static string RecentStorePath => Path.Combine(DataDirectory, "recent.json");

    public static string LocalizationDirectory => Path.Combine(DataDirectory, "Localization");

    public static string FontsDirectory => Path.Combine(DataDirectory, "Fonts");

    public static string ImagesDirectory => Path.Combine(DataDirectory, "Images");

    /// Snapshot of the design currently shown on the panel.
    public static string CurrentlyDeployedDirectory => Path.Combine(DataDirectory, "currently_deployed");

    public static string DeployedProjectFile => Path.Combine(CurrentlyDeployedDirectory, "project.json");

    public static string DeployedManifestFile => Path.Combine(CurrentlyDeployedDirectory, "manifest.json");

    public static string BundledFontsDirectory =>
        Path.Combine(AppContext.BaseDirectory, "Assets", "Fonts");

    public static string BundledThemesDirectory =>
        Path.Combine(AppContext.BaseDirectory, "Assets", "Themes");

    public static string PreviewFontCacheDirectory =>
        Path.Combine(AppContext.BaseDirectory, "FontCache");

    public static string BundledLocalizationDirectory =>
        Path.Combine(AppContext.BaseDirectory, "Localization");

    public static void Initialize()
    {
        Directory.CreateDirectory(DataDirectory);
        Directory.CreateDirectory(DefaultProjectsDirectory);
        Directory.CreateDirectory(LocalizationDirectory);
        Directory.CreateDirectory(FontsDirectory);
        Directory.CreateDirectory(ImagesDirectory);
        Directory.CreateDirectory(CurrentlyDeployedDirectory);
        SeedLocalization();
        SeedThemes();
    }

    /// <summary>Copies bundled themes into Projects; never overwrites edits.</summary>
    private static void SeedThemes()
    {
        if (!Directory.Exists(BundledThemesDirectory)) return;
        foreach (var source in Directory.EnumerateDirectories(BundledThemesDirectory))
        {
            var name = Path.GetFileName(source);
            var destination = Path.Combine(DefaultProjectsDirectory, name);
            Directory.CreateDirectory(destination);
            foreach (var file in Directory.EnumerateFiles(source))
            {
                var target = Path.Combine(destination, Path.GetFileName(file));
                if (!File.Exists(target)) File.Copy(file, target);
            }
        }
    }

    /// <summary>
    /// Seeds bundled language files on first launch and fills in keys added by
    /// newer builds. Existing translations are never overwritten.
    /// </summary>
    private static void SeedLocalization()
    {
        if (!Directory.Exists(BundledLocalizationDirectory)) return;
        foreach (var source in Directory.EnumerateFiles(BundledLocalizationDirectory, "*.json"))
        {
            var destination = Path.Combine(LocalizationDirectory, Path.GetFileName(source));
            if (!File.Exists(destination))
            {
                File.Copy(source, destination);
                continue;
            }
            MergeMissingStrings(source, destination);
        }
    }

    /// <summary>Adds strings present in the bundled catalog but missing in the user file.</summary>
    private static void MergeMissingStrings(string source, string destination)
    {
        try
        {
            var bundled = JsonNode.Parse(File.ReadAllText(source)) as JsonObject;
            var existing = JsonNode.Parse(File.ReadAllText(destination)) as JsonObject;
            if (bundled?["strings"] is not JsonObject bundledStrings
                || existing?["strings"] is not JsonObject existingStrings) return;

            var added = false;
            foreach (var pair in bundledStrings)
            {
                if (existingStrings.ContainsKey(pair.Key)) continue;
                existingStrings[pair.Key] = pair.Value?.DeepClone();
                added = true;
            }
            if (!added) return;
            File.WriteAllText(destination,
                existing.ToJsonString(new JsonSerializerOptions { WriteIndented = true }));
        }
        catch
        {
            // A broken user catalog must never block startup.
        }
    }
}
