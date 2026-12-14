using System;
using System.Runtime.InteropServices;
using System.Text.Json;

namespace RustyTuringScreen;

internal sealed record SupportedWidgetDto(string Kind, string Category, string Sensor);

internal sealed record FontAssetDto(string File, string Family, bool IsDefault);
internal sealed record ImageAssetDto(string File, uint Width, uint Height);

internal sealed record ProjectSummaryDto(string Name, string Folder, string File);

/// <summary>P/Invoke bridge to rts_ffi (rts-core). C# holds no business logic.</summary>
internal static class RustNative
{
    private const string Library = "rts_ffi";

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_free_string")]
    private static extern void FreeString(IntPtr ptr);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_version")]
    private static extern IntPtr Version();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_ping")]
    private static extern IntPtr Ping();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_detect")]
    private static extern IntPtr Detect();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_create_project")]
    private static extern IntPtr CreateProject(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string name);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_create_project_in")]
    private static extern IntPtr CreateProjectIn(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string destination,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string name,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string author,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string orientation);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_projects_list")]
    private static extern IntPtr ProjectsList(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string root);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_recent_list")]
    private static extern IntPtr RecentList([MarshalAs(UnmanagedType.LPUTF8Str)] string store);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_recent_add")]
    private static extern IntPtr RecentAdd(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string store,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string projectFile);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_recent_remove")]
    private static extern IntPtr RecentRemove(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string store,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string projectFile);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_recent_clear")]
    private static extern IntPtr RecentClear([MarshalAs(UnmanagedType.LPUTF8Str)] string store);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_open_project")]
    private static extern IntPtr OpenProject(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string store,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string projectFile);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_load_project")]
    private static extern IntPtr LoadProject([MarshalAs(UnmanagedType.LPUTF8Str)] string path);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_save_project")]
    private static extern IntPtr SaveProject(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_validate_project")]
    private static extern IntPtr ValidateProject([MarshalAs(UnmanagedType.LPUTF8Str)] string path);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_preview")]
    private static extern IntPtr RenderPreview(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string outputPng);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_ensure_defaults")]
    private static extern IntPtr EnsureDefaults(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string bundledDir);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_fonts_list")]
    private static extern IntPtr FontsList([MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_fonts_add")]
    private static extern IntPtr FontsAdd(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string source);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_fonts_remove")]
    private static extern IntPtr FontsRemove(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string file);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_images_list")]
    private static extern IntPtr ImagesList([MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_images_add")]
    private static extern IntPtr ImagesAdd(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string source);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_images_remove")]
    private static extern IntPtr ImagesRemove(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string appDataRoot,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string file);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_text_frame_size")]
    private static extern IntPtr TextFrameSize(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        float fontSize);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_map_point")]
    private static extern IntPtr MapPoint(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string orientation, uint x, uint y);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_supported_widgets")]
    private static extern IntPtr SupportedWidgets();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_kinds")]
    private static extern IntPtr DynamicKinds();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_add_element")]
    private static extern IntPtr AddElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string kind);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_set_element")]
    private static extern IntPtr SetElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string patch);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_remove_element")]
    private static extern IntPtr RemoveElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_set_visibility")]
    private static extern IntPtr SetVisibility(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        [MarshalAs(UnmanagedType.I1)] bool visible);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_move_layer")]
    private static extern IntPtr MoveLayer(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        int delta);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_frame_geometry")]
    private static extern IntPtr FrameGeometry(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string inputJson);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_brightness")]
    private static extern IntPtr Brightness(byte percent);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_clear")]
    private static extern IntPtr ClearScreen();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_screen")]
    private static extern IntPtr Screen([MarshalAs(UnmanagedType.I1)] bool on);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_orientation")]
    private static extern IntPtr Orientation(byte value);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_sensors")]
    private static extern IntPtr Sensors();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_sensors_override")]
    private static extern IntPtr SensorsOverride(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_start")]
    private static extern IntPtr RuntimeStart();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_project")]
    private static extern IntPtr RuntimeSetProject(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_project_file")]
    private static extern IntPtr RuntimeSetProjectFile(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_clear_project")]
    private static extern IntPtr RuntimeClearProject();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_mode")]
    private static extern IntPtr RuntimeSetMode(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string mode);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_interval")]
    private static extern IntPtr RuntimeSetInterval(uint ms);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_editing")]
    private static extern IntPtr RuntimeSetEditing([MarshalAs(UnmanagedType.I1)] bool active);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_refresh_now")]
    private static extern IntPtr RuntimeRefreshNow();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_stop")]
    private static extern IntPtr RuntimeStop();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_release_port")]
    private static extern IntPtr RuntimeReleasePort();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_set_brightness")]
    private static extern IntPtr RuntimeSetBrightness(int choice);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_shutdown")]
    private static extern IntPtr RuntimeShutdown(
        [MarshalAs(UnmanagedType.I1)] bool offBacklight,
        [MarshalAs(UnmanagedType.I1)] bool fast);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_runtime_status")]
    private static extern IntPtr RuntimeStatus();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_element_preview")]
    private static extern IntPtr ElementPreview(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string outputPng);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra")]
    private static extern IntPtr RenderBgraNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra_sensors")]
    private static extern IntPtr RenderBgraSensorsNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_load")]
    private static extern IntPtr DynamicLoad([MarshalAs(UnmanagedType.LPUTF8Str)] string path);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_prepare")]
    private static extern IntPtr DynamicPrepareNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.I1)] bool landscape);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_save")]
    private static extern IntPtr DynamicSave(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string path,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_add_element")]
    private static extern IntPtr DynamicAddElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string kind,
        int page);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_set_element")]
    private static extern IntPtr DynamicSetElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string patch);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_remove_element")]
    private static extern IntPtr DynamicRemoveElement(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_move_element")]
    private static extern IntPtr DynamicMoveElementNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string json,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string id,
        int delta);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_state")]
    private static extern IntPtr DynamicState();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_set_page")]
    private static extern IntPtr DynamicSetPage(int page);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_set_editing")]
    private static extern IntPtr DynamicSetEditing([MarshalAs(UnmanagedType.I1)] bool active);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_dynamic_set_config")]
    private static extern IntPtr DynamicSetConfig([MarshalAs(UnmanagedType.LPUTF8Str)] string json);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_streamers_configure")]
    private static extern IntPtr StreamersConfigureNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string platform,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string clientId,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string clientSecret);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_streamers_set_interval")]
    private static extern IntPtr StreamersSetIntervalNative(int intervalMs);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_streamers_refresh")]
    private static extern IntPtr StreamersRefreshNative();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_streamers_check")]
    private static extern IntPtr StreamersCheckNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string platform);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_streamers_status")]
    private static extern IntPtr StreamersStatusNative();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra_dynamic")]
    private static extern IntPtr RenderBgraDynamicNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string dynamicJson,
        int page,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra_sensors_dynamic")]
    private static extern IntPtr RenderBgraSensorsDynamicNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string dynamicJson,
        int page,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra_dynamic_edit")]
    private static extern IntPtr RenderBgraDynamicEditNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string dynamicJson,
        int page,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string layersJson,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_bgra_sensors_dynamic_edit")]
    private static extern IntPtr RenderBgraSensorsDynamicEditNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string dynamicJson,
        int page,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string layersJson,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        IntPtr buffer,
        int bufferLength);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_deploy_dynamic")]
    private static extern IntPtr DeployDynamicNative(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string dynamicJson,
        int page,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_editor_freeze_snapshot")]
    private static extern IntPtr EditorFreezeSnapshot();

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_render_live")]
    private static extern IntPtr RenderLive(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string outputPng);

    [DllImport(Library, CallingConvention = CallingConvention.Cdecl, EntryPoint = "rts_deploy")]
    private static extern IntPtr Deploy(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string jsonData,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string assetsDir);

    private static string? Call(Func<IntPtr> nativeCall, out string? error)
    {
        var ptr = nativeCall();
        string text;
        try
        {
            text = Marshal.PtrToStringUTF8(ptr) ?? "{}";
        }
        finally
        {
            FreeString(ptr);
        }

        using var document = JsonDocument.Parse(text);
        var root = document.RootElement;
        if (root.GetProperty("ok").GetBoolean())
        {
            error = null;
            return root.GetProperty("data").GetRawText();
        }

        error = root.GetProperty("error").GetString();
        return null;
    }

    public static string? Version(out string? error) => Call(Version, out error);

    public static string? Ping(out string? error) => Call(Ping, out error);

    public static string? Detect(out string? error) => Call(Detect, out error);

    public static string? CreateProject(string path, string name, out string? error)
        => Call(() => CreateProject(path, name), out error);

    public static string? CreateProjectIn(string destination, string name, string author,
        string orientation, out string? error)
        => Call(() => CreateProjectIn(destination, name, author, orientation), out error);

    public static List<ProjectSummaryDto> ProjectsList(string root, out string? error)
    {
        var raw = Call(() => ProjectsList(root), out error);
        if (raw is null) return new();
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        return JsonSerializer.Deserialize<List<ProjectSummaryDto>>(raw, options) ?? new();
    }

    public static string? RecentList(string store, out string? error)
        => Call(() => RecentList(store), out error);

    public static string? RecentAdd(string store, string projectFile, out string? error)
        => Call(() => RecentAdd(store, projectFile), out error);

    public static string? RecentRemove(string store, string projectFile, out string? error)
        => Call(() => RecentRemove(store, projectFile), out error);

    public static string? RecentClear(string store, out string? error)
        => Call(() => RecentClear(store), out error);

    public static string? OpenProject(string store, string projectFile, out string? error)
        => Call(() => OpenProject(store, projectFile), out error);

    public static string? LoadProject(string path, out string? error)
        => Call(() => LoadProject(path), out error);

    public static string? SaveProject(string path, string json, out string? error)
        => Call(() => SaveProject(path, json), out error);

    public static string? ValidateProject(string path, out string? error)
        => Call(() => ValidateProject(path), out error);

    public static string? RenderPreview(string json, string assetsDir, string outputPng,
        out string? error)
        => Call(() => RenderPreview(json, assetsDir, outputPng), out error);

    public static string? EnsureDefaults(string root, string bundled, out string? error)
        => Call(() => EnsureDefaults(root, bundled), out error);

    public static List<FontAssetDto> FontsList(out string? error)
    {
        var raw = Call(() => FontsList(AppPaths.DataDirectory), out error);
        if (raw is null) return new List<FontAssetDto>();
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        return JsonSerializer.Deserialize<List<FontAssetDto>>(raw, options)
               ?? new List<FontAssetDto>();
    }

    public static FontAssetDto? FontsAdd(string source, out string? error)
    {
        var raw = Call(() => FontsAdd(AppPaths.DataDirectory, source), out error);
        if (raw is null) return null;
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        return JsonSerializer.Deserialize<FontAssetDto>(raw, options);
    }

    public static void FontsRemove(string file, out string? error)
        => Call(() => FontsRemove(AppPaths.DataDirectory, file), out error);

    public static List<ImageAssetDto> ImagesList(out string? error)
    {
        var raw = Call(() => ImagesList(AppPaths.DataDirectory), out error);
        if (raw is null) return new List<ImageAssetDto>();
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        return JsonSerializer.Deserialize<List<ImageAssetDto>>(raw, options)
               ?? new List<ImageAssetDto>();
    }

    public static ImageAssetDto? ImagesAdd(string source, out string? error)
    {
        var raw = Call(() => ImagesAdd(AppPaths.DataDirectory, source), out error);
        if (raw is null) return null;
        var options = new JsonSerializerOptions { PropertyNameCaseInsensitive = true };
        return JsonSerializer.Deserialize<ImageAssetDto>(raw, options);
    }

    public static void ImagesRemove(string file, out string? error)
        => Call(() => ImagesRemove(AppPaths.DataDirectory, file), out error);

    public static (uint Width, uint Height)? TextFrameSize(string json, string assetsDir,
        string id, float fontSize, out string? error)
    {
        var raw = Call(() => TextFrameSize(json, assetsDir, id, fontSize), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return (
            document.RootElement.GetProperty("w").GetUInt32(),
            document.RootElement.GetProperty("h").GetUInt32());
    }

    public static (uint X, uint Y)? MapPoint(string orientation, uint x, uint y,
        out string? error)
    {
        var raw = Call(() => MapPoint(orientation, x, y), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return (
            document.RootElement.GetProperty("x").GetUInt32(),
            document.RootElement.GetProperty("y").GetUInt32());
    }

    private static readonly JsonSerializerOptions CaseInsensitiveOptions = new()
    {
        PropertyNameCaseInsensitive = true,
    };

    public static List<SupportedWidgetDto> SupportedWidgetsList(out string? error)
    {
        var raw = Call(SupportedWidgets, out error);
        if (raw is null) return new List<SupportedWidgetDto>();
        return JsonSerializer.Deserialize<List<SupportedWidgetDto>>(raw, CaseInsensitiveOptions)
               ?? new List<SupportedWidgetDto>();
    }

    /// <summary>Kinds accepted inside a DYNAMIC page (no nested DYNAMIC).</summary>
    public static List<SupportedWidgetDto> DynamicKindsList(out string? error)
    {
        var raw = Call(DynamicKinds, out error);
        if (raw is null) return new List<SupportedWidgetDto>();
        return JsonSerializer.Deserialize<List<SupportedWidgetDto>>(raw, CaseInsensitiveOptions)
               ?? new List<SupportedWidgetDto>();
    }

    public static (string Project, string Id)? AddElement(string json, string kind,
        out string? error)
    {
        var raw = Call(() => AddElement(json, kind), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return (
            document.RootElement.GetProperty("project").GetString() ?? "{}",
            document.RootElement.GetProperty("id").GetString() ?? "");
    }

    public static string? SetElement(string json, string id, string patch, out string? error)
    {
        var raw = Call(() => SetElement(json, id, patch), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("project").GetString();
    }

    public static string? RemoveElement(string json, string id, out string? error)
    {
        var raw = Call(() => RemoveElement(json, id), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("project").GetString();
    }

    public static string? SetVisibility(string json, string id, bool visible, out string? error)
    {
        var raw = Call(() => SetVisibility(json, id, visible), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("project").GetString();
    }

    public static string? MoveLayer(string json, string id, int delta, out string? error)
    {
        var raw = Call(() => MoveLayer(json, id, delta), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("project").GetString();
    }

    public static string? FrameGeometry(string input, out string? error)
        => Call(() => FrameGeometry(input), out error);

    public static string? Brightness(byte percent, out string? error)
        => Call(() => Brightness(percent), out error);

    public static string? ClearScreen(out string? error) => Call(ClearScreen, out error);

    public static string? Screen(bool on, out string? error) => Call(() => Screen(on), out error);

    public static string? Orientation(byte value, out string? error)
        => Call(() => Orientation(value), out error);

    public static string? Sensors(out string? error) => Call(Sensors, out error);

    public static bool SensorsOverride(string json, out string? error)
        => Call(() => SensorsOverride(json), out error) is not null;

    public static bool RuntimeStart(out string? error)
        => Call(RuntimeStart, out error) is not null;

    public static bool RuntimeSetProject(string json, string assetsDir, out string? error)
        => Call(() => RuntimeSetProject(json, assetsDir), out error) is not null;

    public static bool RuntimeSetProjectFile(string path, string assetsDir, out string? error)
        => Call(() => RuntimeSetProjectFile(path, assetsDir), out error) is not null;

    public static bool RuntimeClearProject(out string? error)
        => Call(RuntimeClearProject, out error) is not null;

    public static bool RuntimeSetMode(string mode, out string? error)
        => Call(() => RuntimeSetMode(mode), out error) is not null;

    public static bool RuntimeSetInterval(uint ms, out string? error)
        => Call(() => RuntimeSetInterval(ms), out error) is not null;

    public static bool RuntimeSetEditing(bool active, out string? error)
        => Call(() => RuntimeSetEditing(active), out error) is not null;

    public static bool RuntimeRefreshNow(out string? error)
        => Call(RuntimeRefreshNow, out error) is not null;

    public static bool RuntimeStop(out string? error)
        => Call(RuntimeStop, out error) is not null;

    public static bool RuntimeReleasePort(out string? error)
        => Call(RuntimeReleasePort, out error) is not null;

    public static bool RuntimeSetBrightness(int choice, out string? error)
        => Call(() => RuntimeSetBrightness(choice), out error) is not null;

    public static bool RuntimeShutdown(bool offBacklight, bool fast, out string? error)
        => Call(() => RuntimeShutdown(offBacklight, fast), out error) is not null;

    public static string? RuntimeStatus(out string? error) => Call(RuntimeStatus, out error);

    public static string? ElementPreview(string json, string assetsDir, string id,
        string outputPng, out string? error)
        => Call(() => ElementPreview(json, assetsDir, id, outputPng), out error);

    /// Renders the frame directly into a pinned BGRA buffer (no PNG/file I/O).
    public static bool RenderBgra(string json, string assetsDir, byte[] buffer, out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            var raw = Call(
                () => RenderBgraNative(json, assetsDir, handle.AddrOfPinnedObject(), buffer.Length),
                out error);
            return raw is not null;
        }
        finally
        {
            handle.Free();
        }
    }

    /// Freezes live sensors for editor previews; Deploy keeps using fresh data.
    public static bool FreezeEditorSnapshot(out string? error)
        => Call(EditorFreezeSnapshot, out error) is not null;

    /// Same as RenderBgra, but substitutes sensor values from the cached snapshot.
    public static bool RenderBgraSensors(string json, string assetsDir, byte[] buffer,
        out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            var raw = Call(
                () => RenderBgraSensorsNative(json, assetsDir,
                    handle.AddrOfPinnedObject(), buffer.Length),
                out error);
            return raw is not null;
        }
        finally
        {
            handle.Free();
        }
    }

    public static string? RenderLive(string json, string assetsDir, string outputPng,
        out string? error)
        => Call(() => RenderLive(json, assetsDir, outputPng), out error);

    public static string? Deploy(string json, string assetsDir, out string? error)
        => Call(() => Deploy(json, assetsDir), out error);

    // --- DYNAMIC widget -----------------------------------------------------

    public static string? DynamicLoad(string path, out string? error)
        => Call(() => DynamicLoad(path), out error);

    public static string? DynamicPrepare(string json, bool landscape, out string? error)
        => Call(() => DynamicPrepareNative(json, landscape), out error);

    public static bool DynamicSave(string path, string json, out string? error)
        => Call(() => DynamicSave(path, json), out error) is not null;

    public static (string Json, string Id)? DynamicAddElement(string json, string kind,
        int page, out string? error)
    {
        var raw = Call(() => DynamicAddElement(json, kind, page), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return (document.RootElement.GetProperty("json").GetRawText(),
            document.RootElement.GetProperty("id").GetString() ?? "");
    }

    public static string? DynamicSetElement(string json, string id, string patch,
        out string? error)
    {
        var raw = Call(() => DynamicSetElement(json, id, patch), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("json").GetRawText();
    }

    public static string? DynamicRemoveElement(string json, string id, out string? error)
    {
        var raw = Call(() => DynamicRemoveElement(json, id), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("json").GetRawText();
    }

    public static string? DynamicMoveElement(string json, string id, int delta, out string? error)
    {
        var raw = Call(() => DynamicMoveElementNative(json, id, delta), out error);
        if (raw is null) return null;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.GetProperty("json").GetRawText();
    }

    public static string? DynamicState(out string? error)
        => Call(DynamicState, out error);

    public static bool DynamicSetPage(int page, out string? error)
        => Call(() => DynamicSetPage(page), out error) is not null;

    public static bool DynamicSetEditing(bool active, out string? error)
        => Call(() => DynamicSetEditing(active), out error) is not null;

    public static bool DynamicSetConfig(string json, out string? error)
        => Call(() => DynamicSetConfig(json), out error) is not null;

    public static string? StreamersConfigure(string platform, string clientId, string clientSecret,
        out string? error)
        => Call(() => StreamersConfigureNative(platform, clientId, clientSecret), out error);

    public static string? StreamersSetInterval(uint intervalMs, out string? error)
        => Call(() => StreamersSetIntervalNative((int)Math.Clamp(intervalMs, 15_000u, 300_000u)),
            out error);

    public static string? StreamersRefresh(out string? error)
        => Call(StreamersRefreshNative, out error);

    public static string? StreamersCheck(string platform, out string? error)
        => Call(() => StreamersCheckNative(platform), out error);

    public static string? StreamersStatus(out string? error)
        => Call(StreamersStatusNative, out error);

    public static bool RenderBgraDynamic(string json, string dynamicJson, int page,
        string assetsDir, byte[] buffer, out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            return Call(() => RenderBgraDynamicNative(json, dynamicJson, page, assetsDir,
                handle.AddrOfPinnedObject(), buffer.Length), out error) is not null;
        }
        finally { handle.Free(); }
    }

    public static bool RenderBgraSensorsDynamic(string json, string dynamicJson, int page,
        string assetsDir, byte[] buffer, out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            return Call(() => RenderBgraSensorsDynamicNative(json, dynamicJson, page, assetsDir,
                handle.AddrOfPinnedObject(), buffer.Length), out error) is not null;
        }
        finally { handle.Free(); }
    }

    public static bool RenderBgraDynamicEdit(string json, string dynamicJson, int page,
        string layersJson, string assetsDir, byte[] buffer, out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            return Call(() => RenderBgraDynamicEditNative(json, dynamicJson, page, layersJson,
                assetsDir, handle.AddrOfPinnedObject(), buffer.Length), out error) is not null;
        }
        finally { handle.Free(); }
    }

    public static bool RenderBgraSensorsDynamicEdit(string json, string dynamicJson, int page,
        string layersJson, string assetsDir, byte[] buffer, out string? error)
    {
        var handle = GCHandle.Alloc(buffer, GCHandleType.Pinned);
        try
        {
            return Call(() => RenderBgraSensorsDynamicEditNative(json, dynamicJson, page, layersJson,
                assetsDir, handle.AddrOfPinnedObject(), buffer.Length), out error) is not null;
        }
        finally { handle.Free(); }
    }

    public static string? DeployDynamic(string json, string dynamicJson, int page,
        string assetsDir, out string? error)
        => Call(() => DeployDynamicNative(json, dynamicJson, page, assetsDir), out error);
}
