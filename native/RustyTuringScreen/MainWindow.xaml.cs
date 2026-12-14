using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Runtime.InteropServices.WindowsRuntime;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using Microsoft.UI.Xaml.Media.Imaging;
using Microsoft.UI.Text;
using RustyTuringScreen.Localization;
using Windows.Foundation;
using Windows.Graphics;
using Windows.Storage;
using Windows.Storage.Pickers;
using Windows.System;
using Windows.UI;
using WinRT.Interop;

namespace RustyTuringScreen;

/// <summary>One row in the Home page's Recent projects list.</summary>
public sealed class RecentProjectView
{
    public string Name { get; set; } = "";
    public string Folder { get; set; } = "";
    public string File { get; set; } = "";
    public string OpenedText { get; set; } = "";
}

/// <summary>One font tile on the Assets tab.</summary>
/// <summary>Metadata describing what was deployed from where.</summary>
public sealed class DeploymentManifest
{
    public int SchemaVersion { get; set; } = 1;
    public string Source { get; set; } = "editor";
    public string? ProjectName { get; set; }
    public string? ProjectFolder { get; set; }
    public string? ProjectFile { get; set; }
    public string DeployedAt { get; set; } = "";
    public string? Orientation { get; set; }
}

public sealed class ProjectTile : System.ComponentModel.INotifyPropertyChanged
{
    private static readonly SolidColorBrush DeployedBorderBrush =
        new(Color.FromArgb(170, 56, 200, 96));
    private static readonly SolidColorBrush DefaultBorderBrush =
        new(Color.FromArgb(40, 255, 255, 255));
    private static readonly SolidColorBrush DeployedBadgeBg =
        new(Color.FromArgb(230, 20, 88, 44));
    private static readonly SolidColorBrush DeployedBadgeFg =
        new(Color.FromArgb(255, 130, 240, 160));
    private static readonly SolidColorBrush BundledBadgeBg =
        new(Color.FromArgb(230, 43, 58, 85));
    private static readonly SolidColorBrush BundledBadgeFg =
        new(Color.FromArgb(255, 156, 198, 255));

    public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;

    private ImageSource? _previewSource;
    private bool _isDeployed;
    private bool _isDeploying;
    private string _orientationText = "";

    public string Name { get; set; } = "";
    public string Folder { get; set; } = "";
    public string File { get; set; } = "";
    public Visibility BadgeVisibility { get; set; } = Visibility.Collapsed;
    public string BadgeText { get; set; } = "";
    public string DeployLabel { get; set; } = "Deploy";
    public string EditLabel { get; set; } = "Edit";

    public Brush CardBorderBrush => _isDeployed ? DeployedBorderBrush : DefaultBorderBrush;
    public Brush BadgeBackground => _isDeployed ? DeployedBadgeBg : BundledBadgeBg;
    public Brush BadgeForeground => _isDeployed ? DeployedBadgeFg : BundledBadgeFg;

    public string OrientationText
    {
        get => _orientationText;
        set
        {
            if (_orientationText == value) return;
            _orientationText = value;
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(OrientationText)));
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(OrientationVisibility)));
        }
    }

    public Visibility OrientationVisibility =>
        string.IsNullOrEmpty(_orientationText) ? Visibility.Collapsed : Visibility.Visible;

    public Visibility PlaceholderVisibility =>
        _previewSource is null ? Visibility.Visible : Visibility.Collapsed;

    public bool IsDeployed
    {
        get => _isDeployed;
        set
        {
            if (_isDeployed == value) return;
            _isDeployed = value;
            RaiseChanged();
        }
    }

    public bool IsDeploying
    {
        get => _isDeploying;
        set
        {
            if (_isDeploying == value) return;
            _isDeploying = value;
            RaiseChanged();
        }
    }

    public bool DeployEnabled => !_isDeployed && !_isDeploying;

    public ImageSource? PreviewSource
    {
        get => _previewSource;
        set
        {
            if (ReferenceEquals(_previewSource, value)) return;
            _previewSource = value;
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(PreviewSource)));
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(PlaceholderVisibility)));
        }
    }

    public void RaiseChanged() => PropertyChanged?.Invoke(this,
        new System.ComponentModel.PropertyChangedEventArgs(""));
}

public sealed class FontAssetView
{
    public string File { get; set; } = "";
    public string Family { get; set; } = "";
    public Visibility BadgeVisibility { get; set; } = Visibility.Collapsed;
    public Visibility RemoveVisibility { get; set; } = Visibility.Visible;
    public string BadgeText { get; set; } = "";
    public string RemoveText { get; set; } = "";
}

public sealed class ImageAssetView : System.ComponentModel.INotifyPropertyChanged
{
    public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;

    private ImageSource? _thumbnail;

    public string File { get; set; } = "";
    public string Size { get; set; } = "";
    public string RemoveText { get; set; } = "";

    public ImageSource? Thumbnail
    {
        get => _thumbnail;
        set
        {
            if (ReferenceEquals(_thumbnail, value)) return;
            _thumbnail = value;
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(Thumbnail)));
            PropertyChanged?.Invoke(this,
                new System.ComponentModel.PropertyChangedEventArgs(nameof(PlaceholderVisibility)));
        }
    }

    public Visibility PlaceholderVisibility =>
        _thumbnail is null ? Visibility.Visible : Visibility.Collapsed;
}

/// <summary>One row in the editor's right-side layers panel (topmost layer first).</summary>
public sealed class LayerRow
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
    public string Subtitle { get; set; } = "";
    public string Glyph { get; set; } = "\uE8B2";
    public bool Visible { get; set; } = true;
    public int Z { get; set; }
    public double X { get; set; }
    public double Y { get; set; }
    public double W { get; set; }
    public double H { get; set; }
    public bool CanMoveUp { get; set; }
    public bool CanMoveDown { get; set; }

    // E890 = View, ED1A = Hide (Segoe Fluent Icons on Windows 11).
    public string VisibilityGlyph => Visible ? "\uE890" : "\uED1A";
    public string VisibilityText =>
        LocalizationService.Get(Visible ? "HideLayer" : "ShowLayer");
    public string MoveUpText => LocalizationService.Get("MoveUp");
    public string MoveDownText => LocalizationService.Get("MoveDown");
    public string RemoveText => LocalizationService.Get("Remove");
    public double ContentOpacity => Visible ? 1.0 : 0.45;
}

/// <summary>One choice in the widget font ComboBox (empty file = Noto Sans default).</summary>
public sealed class FontChoice
{
    public string Name { get; set; } = "";
    public string File { get; set; } = "";
}

/// <summary>One catalog entry in the Add widget flyout.</summary>
public sealed class WidgetCatalogItem
{
    public string Kind { get; set; } = "";
    public string Title { get; set; } = "";
    public string Description { get; set; } = "";
    public string Glyph { get; set; } = "\uE8B2";
}

public sealed class DynamicElementRow : System.ComponentModel.INotifyPropertyChanged
{
    private string _subtitle = "";

    public event System.ComponentModel.PropertyChangedEventHandler? PropertyChanged;

    public string Id { get; set; } = "";
    public string Title { get; set; } = "";

    /// <summary>
    /// Updated in place while a slider or a number box changes, so dragging
    /// never has to rebuild the whole list.
    /// </summary>
    public string Subtitle
    {
        get => _subtitle;
        set
        {
            if (_subtitle == value) return;
            _subtitle = value;
            PropertyChanged?.Invoke(
                this, new System.ComponentModel.PropertyChangedEventArgs(nameof(Subtitle)));
        }
    }

    public bool CanMoveUp { get; set; }
    public bool CanMoveDown { get; set; }
    public string MoveUpText { get; set; } = "Move up";
    public string MoveDownText { get; set; } = "Move down";
    public string RemoveText { get; set; } = "Remove";
}

public sealed class DynamicGhostRow
{
    /// <summary>`main` or `page0`..`page2`.</summary>
    public string Kind { get; set; } = "";
    public string Title { get; set; } = "";
    public string Subtitle { get; set; } = "";
    public string Glyph { get; set; } = "\uE8B2";
    public string EyeGlyph { get; set; } = "\uE890";
    public string EyeText { get; set; } = "Hide";
}

public sealed class ChartSensorChoice
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
}

public sealed class WidgetCatalogGroup
{
    public string Title { get; set; } = "";
    public List<WidgetCatalogItem> Items { get; set; } = new();
    internal ListView? FlyoutList { get; set; }
    internal Expander? FlyoutExpander { get; set; }
}

internal sealed class FrameDragState
{
    public string Id { get; set; } = "";
    public string Handle { get; set; } = "move";
    public Point StartPointer { get; set; }
    public int StartX { get; set; }
    public int StartY { get; set; }
    public int StartW { get; set; }
    public int StartH { get; set; }
    public double StartSize { get; set; }
    public bool ScaleMode { get; set; }
    public int X { get; set; }
    public int Y { get; set; }
    public int W { get; set; }
    public int H { get; set; }
    public double Size { get; set; }
}

internal sealed class DynamicDragState
{
    public string Id { get; set; } = "";
    public string Handle { get; set; } = "move";
    public Point StartPointer { get; set; }
    public int StartX { get; set; }
    public int StartY { get; set; }
    public int StartW { get; set; }
    public int StartH { get; set; }
    public double StartSize { get; set; }
    public bool ScaleMode { get; set; }
    public int X { get; set; }
    public int Y { get; set; }
    public int W { get; set; }
    public int H { get; set; }
    public double Size { get; set; }
    // Snap targets gathered once per drag: the canvas, the main canvas ghost and
    // the other DYNAMIC pages, so pointer moves never parse JSON again.
    public List<int> AlignX { get; set; } = new();
    public List<int> AlignY { get; set; } = new();
}

public sealed partial class MainWindow : Window
{
    private bool _initialized;
    private bool _navigating;
    private bool _refreshingLayers;
    private FileSystemWatcher? _fontWatcher;
    private FileSystemWatcher? _imageWatcher;
    private readonly Microsoft.UI.Dispatching.DispatcherQueue _dispatcher;
    private string? _projectFile;
    private string _projectName = "Home";
    private string _projectJson = "{}";
    private RecentProjectView? _selectedRecent;
    private string? _selectedLayerId;
    private string _dynamicJson = "{}";
    private string? _dynamicFile;
    private int _dynamicPage;
    // Editor-only ghost layers for the DYNAMIC tab. Session state on purpose:
    // the toggles never reach dynamic.json or the panel.
    private bool _ghostMainCanvas = true;
    private readonly bool[] _ghostPages = { true, true, true };
    private string? _selectedDynamicId;
    private WriteableBitmap? _dynamicBitmap;
    private byte[]? _dynamicBuffer;
    private readonly DispatcherTimer _dynamicUiTimer;
    private readonly DispatcherTimer _dynamicRenderTimer;
    private bool _dynamicInspectorPending = true;
    private bool _pendingDynamicDragPreview;
    private bool _loadingDynamic;
    private bool _suppressDynamicMode;
    private bool _refreshingDynamicList;
    private readonly List<DynamicElementRow> _dynamicRows = new();
    private readonly List<WidgetCatalogGroup> _dynamicGroups = new();
    private DynamicDragState? _dynamicDrag;
    private readonly List<Border> _dynamicHandles = new();
    private readonly List<UIElement> _dynamicGuides = new();
    private Border? _dynamicDragFrame;
    // The outline frame and the hit targets are reused while the selection does
    // not change, so a slider tick only moves existing elements.
    private string? _dynamicFrameId;
    private bool _dynamicFrameScaling;
    private readonly Dictionary<string, Border> _dynamicHitTargets = new();
    private string? _dynamicScaleModeId;
    private string _currentView = "home";
    private bool _deployInProgress;
    private string? _activeDeployedFolder;
    private List<LayerRow> _layerRows = new();
    private WriteableBitmap? _previewBitmap;
    private byte[]? _previewBuffer;
    private readonly DispatcherTimer _renderTimer;
    private string? _pendingPreviewJson;
    private bool _pendingDragPreview;

    private const int MaxUndoSteps = 40;
    private readonly List<(string Project, string Dynamic)> _undoStack = new();
    private readonly List<(string Project, string Dynamic)> _redoStack = new();
    private long _lastUndoTick;
    private bool _applyingHistory;
    private bool _loadingBgColor;
    private readonly DispatcherTimer _statusAutoCloseTimer;
    private readonly List<WidgetCatalogGroup> _widgetGroups = new();
    private readonly List<FontChoice> _fontChoices = new();
    private readonly List<ImageAssetDto> _images = new();
    private readonly List<ChartSensorChoice> _chartSensors = new();
    private readonly ObservableCollection<ProjectTile> _projectTiles = new();
    private FrameDragState? _drag;
    private Border? _dragFrame;
    private readonly List<Border> _dragHandles = new();
    private readonly List<Microsoft.UI.Xaml.Shapes.Line> _guideLines = new();
    private string? _scaleModeId;
    private string? _lastFramePressId;
    private long _lastFramePressAt;
    private long _suppressClearUntil;
    private bool _loadingInspector;
    private TrayIcon? _tray;
    private bool _exitRequested;
    private DispatcherTimer? _trayStatusTimer;
    private string? _trayMode = "running";
    private const int GridStep = 16;

    // Renderer resolves fonts under the app-data root.
    private readonly string _assetsDir = AppPaths.DataDirectory;

    public MainWindow()
    {
        AppPaths.Initialize();
        InitializeComponent();
        StreamerSettings.ApplyRequested += props => SetStreamerProps(props, false);
        DynamicStreamerSettings.ApplyRequested += props => SetStreamerProps(props, true);
        _dispatcher = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread()
            ?? throw new InvalidOperationException("No UI DispatcherQueue on this thread.");
        _renderTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(16) };
        _statusAutoCloseTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(3500) };
        _statusAutoCloseTimer.Tick += (_, _) =>
        {
            _statusAutoCloseTimer.Stop();
            StatusInfoBar.IsOpen = false;
        };
        _renderTimer.Tick += (_, _) =>
        {
            _renderTimer.Stop();
            var pending = _pendingDragPreview ? PreviewJsonWithDrag() : _pendingPreviewJson;
            _pendingDragPreview = false;
            _pendingPreviewJson = null;
            RefreshRenderImage(pending);
        };
        _dynamicUiTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(1) };
        _dynamicUiTimer.Tick += (_, _) => RefreshDynamicStatus();
        // Slider drags, colour pickers and text input can fire dozens of edits
        // per second. Coalesce the expensive repaint to one per frame so the
        // UI thread never queues a backlog.
        _dynamicRenderTimer = new DispatcherTimer { Interval = TimeSpan.FromMilliseconds(16) };
        _dynamicRenderTimer.Tick += (_, _) =>
        {
            _dynamicRenderTimer.Stop();
            if (!HasDynamic || _currentView != "dynamic") return;
            if (_pendingDynamicDragPreview)
            {
                _pendingDynamicDragPreview = false;
                RefreshDynamicRender(PreviewDynamicJsonWithDrag());
                return;
            }
            var rebuildList = _dynamicInspectorPending;
            _dynamicInspectorPending = false;
            RefreshDynamicInspector(rebuildList);
            RefreshDynamicRender();
            RefreshDynamicStatus();
        };

        RootGrid.DataContext = App.Localization;
        RootGrid.KeyDown += RootGrid_KeyDown;
        NewProjectDialog.DataContext = App.Localization;
        LanguageCombo.ItemsSource = LocalizationService.Languages;
        LanguageCombo.SelectedItem = LocalizationService.Current;
        DefaultAuthorBox.Text = AppSettingsStore.DefaultAuthor;
        ApplyLocalizedRuntimeTexts();
        PreviewGridToggle.IsChecked = false;
        RefreshToggleVisuals(PreviewGridToggle);
        ProjectsFolderBox.Text = AppPaths.ProjectsDirectory;
        StartWithWindowsToggle.IsOn = AppSettingsStore.StartWithWindows;
        BacklightOffToggle.IsOn = AppSettingsStore.BacklightOffOnExit;
        LhmElevatedBadge.Visibility = LhmSensorBridge.IsElevated
            ? Visibility.Visible : Visibility.Collapsed;
        var interval = AppSettingsStore.LiveIntervalMs.ToString(CultureInfo.InvariantCulture);
        LiveIntervalCombo.SelectedItem = LiveIntervalCombo.Items
            .OfType<ComboBoxItem>().FirstOrDefault(item => item.Tag?.ToString() == interval);
        TwitchClientIdBox.Text = AppSettingsStore.TwitchClientId;
        TwitchClientSecretBox.Password = AppSettingsStore.TwitchClientSecret;
        KickClientIdBox.Text = AppSettingsStore.KickClientId;
        KickClientSecretBox.Password = AppSettingsStore.KickClientSecret;
        var streamerSeconds = AppSettingsStore.StreamersPollSeconds.ToString(CultureInfo.InvariantCulture);
        StreamersPollCombo.SelectedItem = StreamersPollCombo.Items
            .OfType<ComboBoxItem>().FirstOrDefault(item => item.Tag?.ToString() == streamerSeconds);
        LoadFonts();
        LoadImages();
        StartFontWatcher();
        StartImageWatcher();
        BuildWidgetFlyout();
        BuildDynamicFlyout();
        EditorCanvas.IsTabStop = true;
        EditorCanvas.UseSystemFocusVisuals = false;
        Closed += (_, _) =>
        {
            _renderTimer.Stop();
            _dynamicUiTimer.Stop();
            _dynamicRenderTimer.Stop();
            _fontWatcher?.Dispose();
            _imageWatcher?.Dispose();
        };

        AppSettingsNavItem.AddHandler(UIElement.TappedEvent,
            new TappedEventHandler(FooterItem_Tapped), true);

        AppWindow.Resize(new SizeInt32(1280, 800));
        SystemBackdrop = new MicaBackdrop();

        var icon = Path.Combine(AppContext.BaseDirectory, "Assets", "AppIcon.ico");
        if (File.Exists(icon)) AppWindow.SetIcon(icon);

        var titleBar = AppWindow.TitleBar;
        titleBar.BackgroundColor = Color.FromArgb(255, 28, 28, 32);
        titleBar.ButtonBackgroundColor = Color.FromArgb(255, 28, 28, 32);
        titleBar.ButtonHoverBackgroundColor = Color.FromArgb(255, 48, 48, 56);
        titleBar.ButtonPressedBackgroundColor = Color.FromArgb(255, 60, 60, 70);
        titleBar.ForegroundColor = Color.FromArgb(255, 255, 255, 255);
        titleBar.ButtonForegroundColor = Color.FromArgb(255, 255, 255, 255);

        var version = RustNative.Version(out var error);
        if (version is null)
        {
            HomeVersionText.Text = $"Version unavailable: {error}";
        }
        else
        {
            using var versionDoc = JsonDocument.Parse(version);
            HomeVersionText.Text =
                $"Rusty Turing Screen {versionDoc.RootElement.GetProperty("version").GetString()}";
        }

        _initialized = true;
        ApplyStreamerSettings();
        RefreshRecent();
        RefreshProjectGallery();
        ShowView("home");
        SetupTray();
        RestoreActiveProject();
    }

    private void SetupTray()
    {
        _tray = new TrayIcon
        {
            OpenHomeText = LocalizationService.Get("TrayOpenHome"),
            OpenEditorText = LocalizationService.Get("TrayOpenEditor"),
            ToggleText = LocalizationService.Get("TrayPause"),
            RefreshText = LocalizationService.Get("TrayRefresh"),
            QuitText = LocalizationService.Get("TrayQuit"),
            ProjectText = LocalizationService.Get("TrayActiveProject"),
            BrightnessText = LocalizationService.Get("Brightness"),
            BrightnessOffText = LocalizationService.Get("BrightnessOff"),
            OnOpenHome = OpenHomeFromTray,
            OnOpenEditor = OpenEditorFromTray,
            OnToggle = ToggleLiveFromTray,
            OnRefresh = () => RustNative.RuntimeRefreshNow(out _),
            OnQuit = () => _dispatcher.TryEnqueue(() => App.Shutdown(false)),
            GetBrightness = CurrentBrightness,
            OnBrightness = ApplyBrightnessFromTray,
            OnQueryEndSession = () => RustNative.RuntimeShutdown(true, true, out _),
            OnSessionEnd = ending =>
            {
                if (ending) _dispatcher.TryEnqueue(() => App.Shutdown(true));
            },
        };
        _tray.Start();
        UpdateTrayActiveProject();
        UpdateTrayStatus();

        _trayStatusTimer = new DispatcherTimer { Interval = TimeSpan.FromSeconds(5) };
        _trayStatusTimer.Tick += (_, _) => UpdateTrayStatus();
        _trayStatusTimer.Start();

        AppWindow.Closing += (_, args) =>
        {
            if (_exitRequested) return;
            args.Cancel = true;
            HideToTray();
        };
    }

    private void RestoreActiveProject()
    {
        var file = AppSettingsStore.ActiveProjectFile;
        if (string.IsNullOrWhiteSpace(file) || !File.Exists(file)) return;
        OpenProjectFile(file, showEditor: false);
    }

    public void HideToTray()
    {
        _renderTimer.Stop();
        _dynamicRenderTimer.Stop();
        _dynamicUiTimer.Stop();
        if (_trayStatusTimer is not null)
            _trayStatusTimer.Interval = TimeSpan.FromSeconds(15);
        AppWindow.Hide();
    }

    public void ShowWindow()
        => _dispatcher.TryEnqueue(() =>
        {
            if (_trayStatusTimer is not null)
                _trayStatusTimer.Interval = TimeSpan.FromSeconds(5);
            if (_currentView == "dynamic" && HasDynamic && !_dynamicUiTimer.IsEnabled)
                _dynamicUiTimer.Start();
            AppWindow.Show();
            Activate();
        });

    public void OpenHomeFromTray()
        => _dispatcher.TryEnqueue(() =>
        {
            ShowWindow();
            ShowView("home");
        });

    /// <summary>Opens the project recorded in currently_deployed metadata.</summary>
    public void OpenEditorFromTray()
    {
        var manifest = LoadManifest();
        string? file = null;
        if (!string.IsNullOrWhiteSpace(manifest?.ProjectFolder))
        {
            var candidate = Path.Combine(
                AppPaths.ProjectsDirectory, manifest!.ProjectFolder!, "project.json");
            if (File.Exists(candidate)) file = candidate;
            else if (!string.IsNullOrWhiteSpace(manifest.ProjectFile)
                && File.Exists(manifest.ProjectFile)) file = manifest.ProjectFile;
        }
        file ??= AppSettingsStore.ActiveProjectFile;

        _dispatcher.TryEnqueue(() =>
        {
            // The app starts hidden in the tray: always reveal the window.
            AppWindow.Show();
            Activate();

            if (!string.IsNullOrWhiteSpace(file) && File.Exists(file))
            {
                OpenProjectFile(file);
            }
            else
            {
                ShowStatus("No project linked to the current deployment.",
                    InfoBarSeverity.Warning);
                ShowView("home");
            }
        });
    }

    public void MarkExiting() => _exitRequested = true;

    public void DisposeTray()
    {
        _trayStatusTimer?.Stop();
        _tray?.Dispose();
        _tray = null;
    }

    private void ToggleLiveFromTray()
    {
        _trayMode = _trayMode == "paused" ? "running" : "paused";
        RustNative.RuntimeSetMode(_trayMode, out _);
        if (_tray is not null)
            _tray.ToggleText = LocalizationService.Get(
                _trayMode == "paused" ? "TrayResume" : "TrayPause");
        UpdateTrayStatus();
    }

    private int CurrentBrightness()
    {
        var raw = RustNative.RuntimeStatus(out _);
        if (raw is null) return AppSettingsStore.TrayBrightness;
        using var document = JsonDocument.Parse(raw);
        return document.RootElement.TryGetProperty("brightness_choice", out var value)
            ? value.GetInt32()
            : AppSettingsStore.TrayBrightness;
    }

    private void ApplyBrightnessFromTray(int choice)
    {
        AppSettingsStore.SetTrayBrightness(choice);
        RustNative.RuntimeSetBrightness(choice, out _);
        UpdateTrayStatus();
    }

    private void UpdateTrayActiveProject()
    {
        if (_tray is null) return;
        var manifest = LoadManifest();
        var text = "*temp^";
        if (manifest is not null
            && string.Equals(manifest.Source, "gallery", StringComparison.OrdinalIgnoreCase)
            && !string.IsNullOrWhiteSpace(manifest.ProjectName))
        {
            text = manifest.ProjectName;
        }
        _tray.SetActiveProject(text);
    }

    private static readonly SolidColorBrush StatusDotDisconnected =
        new(Color.FromArgb(255, 122, 122, 134));
    private static readonly SolidColorBrush StatusDotPaused =
        new(Color.FromArgb(255, 255, 185, 0));
    private static readonly SolidColorBrush StatusDotLive =
        new(Color.FromArgb(255, 56, 200, 96));

    private void UpdateTrayStatus()
    {
        if (_tray is null) return;
        var raw = RustNative.RuntimeStatus(out _);
        var mode = LocalizationService.Get("TrayLive");
        var port = " - ";
        var brightness = "";
        var connected = false;
        var currentMode = "running";
        string? device = null;
        if (raw is not null)
        {
            using var document = JsonDocument.Parse(raw);
            var root = document.RootElement;
            currentMode = root.GetProperty("mode").GetString() ?? "running";
            _trayMode = currentMode;
            mode = currentMode switch
            {
                "paused" => LocalizationService.Get("TrayPaused"),
                "stopped" => LocalizationService.Get("TrayStopped"),
                _ => LocalizationService.Get("TrayLive"),
            };
            connected = root.GetProperty("connected").GetBoolean();
            device = connected ? root.GetProperty("port").GetString() : null;
            port = connected ? $" - {device}" : $" - {LocalizationService.Get("TrayNoScreen")}";
            if (root.TryGetProperty("brightness_choice", out var choice))
            {
                var percent = choice.GetInt32();
                brightness = percent < 0
                    ? $" - {LocalizationService.Get("BrightnessOff")}"
                    : $" - {percent}%";
            }
            if (root.TryGetProperty("brightness_error", out var error)
                && error.ValueKind == JsonValueKind.String)
                brightness += " (!)";
        }
        _tray.SetTooltip($"Rusty Turing Screen: {mode}{port}{brightness}");

        // Mirror live hardware status in the bottom status pill.
        PanelStatusDot.Fill = !connected
            ? StatusDotDisconnected
            : currentMode == "paused" ? StatusDotPaused : StatusDotLive;
        PanelStatusText.Text = connected
            ? $"{device} · {mode}"
            : LocalizationService.Get("TrayNoScreen");
    }

    private void ShowStatus(string message, InfoBarSeverity severity = InfoBarSeverity.Success)
    {
        _statusAutoCloseTimer.Stop();
        StatusInfoBar.Severity = severity;
        StatusInfoBar.Message = message;
        StatusInfoBar.IsOpen = true;
        if (severity is InfoBarSeverity.Success or InfoBarSeverity.Informational)
            _statusAutoCloseTimer.Start();
    }

    private static string FormatOpened(long millis)
    {
        var time = DateTimeOffset.FromUnixTimeMilliseconds(millis).LocalDateTime;
        var today = DateTime.Today;
        if (time.Date == today) return $"Today at {time:HH:mm}";
        if (time.Date == today.AddDays(-1)) return $"Yesterday at {time:HH:mm}";
        var days = (today - time.Date).Days;
        if (days > 0 && days < 7) return $"{days} days ago";
        return time.ToString("d MMM yyyy", CultureInfo.CurrentCulture);
    }

    private void RefreshRecent()
    {
        var raw = RustNative.RecentList(AppPaths.RecentStorePath, out var error);
        var items = new ObservableCollection<RecentProjectView>();

        if (raw is not null)
        {
            using var document = JsonDocument.Parse(raw);
            foreach (var element in document.RootElement.EnumerateArray())
            {
                var file = element.GetProperty("file").GetString() ?? "";
                items.Add(new RecentProjectView
                {
                    Name = element.GetProperty("name").GetString() ?? Path.GetFileName(file),
                    Folder = Path.GetDirectoryName(file) ?? file,
                    File = file,
                    OpenedText = FormatOpened(element.GetProperty("openedAt").GetInt64()),
                });
            }
        }
        else
        {
            ShowStatus(error is null ? "Cannot read recent projects." : error, InfoBarSeverity.Error);
        }

        RecentList.ItemsSource = items;
        RecentEmptyState.Visibility = items.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        RecentList.Visibility = items.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
        ClearRecentButton.IsEnabled = items.Count > 0;
        _selectedRecent = null;
    }

    private int _galleryLoadVersion;

    private async void RefreshProjectGallery()
    {
        var loadVersion = ++_galleryLoadVersion;
        var projects = RustNative.ProjectsList(AppPaths.ProjectsDirectory, out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        _activeDeployedFolder = LoadManifest()?.ProjectFolder;

        var deployLabel = LocalizationService.Get("Deploy");
        var editLabel = LocalizationService.Get("Edit");

        _projectTiles.Clear();
        foreach (var project in projects)
        {
            var isDeployed = string.Equals(project.Folder, _activeDeployedFolder,
                StringComparison.OrdinalIgnoreCase);
            var bundled = string.Equals(project.Folder, "Example",
                StringComparison.OrdinalIgnoreCase);
            var badge = isDeployed
                ? LocalizationService.Get("GalleryDeployedBadge")
                : bundled ? LocalizationService.Get("GalleryBundledBadge") : "";
            _projectTiles.Add(new ProjectTile
            {
                Name = project.Name,
                Folder = project.Folder,
                File = project.File,
                BadgeText = badge,
                BadgeVisibility = badge.Length == 0
                    ? Visibility.Collapsed : Visibility.Visible,
                DeployLabel = deployLabel,
                EditLabel = editLabel,
                IsDeployed = isDeployed,
                IsDeploying = _deployInProgress && isDeployed,
            });
        }
        ProjectsGrid.ItemsSource = _projectTiles;
        GalleryEmptyState.Visibility = _projectTiles.Count == 0
            ? Visibility.Visible : Visibility.Collapsed;
        ProjectsGrid.Visibility = _projectTiles.Count == 0
            ? Visibility.Collapsed : Visibility.Visible;
        GalleryCountText.Text = _projectTiles.Count.ToString(CultureInfo.InvariantCulture);
        GalleryCountBadge.Visibility = _projectTiles.Count > 0
            ? Visibility.Visible : Visibility.Collapsed;

        // Render live thumbnails sequentially with one reusable scratch buffer
        // on a background thread so Home opens instantly and stays low-RAM.
        var snapshot = _projectTiles.ToList();
        var assetsDir = _assetsDir;
        var scratch = new byte[480 * 320 * 4];
        foreach (var tile in snapshot)
        {
            if (loadVersion != _galleryLoadVersion) return;
            var folder = Path.GetDirectoryName(tile.File);
            if (string.IsNullOrEmpty(folder)) continue;

            var rendered = await Task.Run<(bool Ok, int W, int H, string Orientation, string? PreviewPng)>(() =>
            {
                var orientation = "";
                int w = 320, h = 480;
                try
                {
                    var projectJson = File.ReadAllText(tile.File);
                    var hasDynamic = false;
                    using (var doc = JsonDocument.Parse(projectJson))
                    {
                        var isLandscape = doc.RootElement.TryGetProperty("orientation", out var orient)
                            && string.Equals(orient.GetString(), "landscape", StringComparison.OrdinalIgnoreCase);
                        w = isLandscape ? 480 : 320;
                        h = isLandscape ? 320 : 480;
                        orientation = isLandscape ? "480×320" : "320×480";
                        if (doc.RootElement.TryGetProperty("elements", out var elements)
                            && elements.ValueKind == JsonValueKind.Array)
                        {
                            hasDynamic = elements.EnumerateArray().Any(el =>
                                el.TryGetProperty("type", out var t)
                                && t.ValueKind == JsonValueKind.String
                                && t.GetString() == "dynamic");
                        }
                    }

                    var previewPng = Path.Combine(folder, "preview.png");
                    if (File.Exists(previewPng))
                        return (true, w, h, orientation, previewPng);

                    bool ok;
                    if (hasDynamic)
                    {
                        var dynFile = Path.Combine(folder, "dynamic.json");
                        var dynJson = File.Exists(dynFile) ? File.ReadAllText(dynFile) : "{}";
                        ok = RustNative.RenderBgraDynamic(projectJson, dynJson, 0, assetsDir, scratch, out _);
                    }
                    else
                    {
                        ok = RustNative.RenderBgra(projectJson, assetsDir, scratch, out _);
                    }
                    return (ok, w, h, orientation, null);
                }
                catch
                {
                    return (false, w, h, orientation, null);
                }
            });

            if (loadVersion != _galleryLoadVersion) return;
            if (!string.IsNullOrEmpty(rendered.Orientation))
                tile.OrientationText = rendered.Orientation;
            if (!rendered.Ok) continue;

            try
            {
                if (rendered.PreviewPng is not null)
                {
                    var file = await StorageFile.GetFileFromPathAsync(rendered.PreviewPng);
                    using var stream = await file.OpenAsync(FileAccessMode.Read);
                    var bitmap = new BitmapImage();
                    await bitmap.SetSourceAsync(stream);
                    tile.PreviewSource = bitmap;
                }
                else
                {
                    var bitmap = new WriteableBitmap(rendered.W, rendered.H);
                    using var stream = bitmap.PixelBuffer.AsStream();
                    stream.Seek(0, SeekOrigin.Begin);
                    stream.Write(scratch, 0, rendered.W * rendered.H * 4);
                    bitmap.Invalidate();
                    tile.PreviewSource = bitmap;
                }
            }
            catch
            {
                // A broken preview must not break the gallery.
            }
        }
    }

    private void RefreshGallery_Click(object sender, RoutedEventArgs e)
    {
        RefreshRecent();
        RefreshProjectGallery();
        UpdateTrayActiveProject();
        ShowStatus(LocalizationService.Get("GalleryRefreshed"));
    }

    private async Task<bool> ConfirmDiscardUnsavedAsync()
    {
        if (UnsavedDot.Visibility != Visibility.Visible || _projectFile is null) return true;
        UnsavedChangesDialog.XamlRoot = RootGrid.XamlRoot;
        var result = await UnsavedChangesDialog.ShowAsync();
        if (result == ContentDialogResult.Primary)
        {
            SaveButton_Click(this, new RoutedEventArgs());
            return UnsavedDot.Visibility != Visibility.Visible;
        }
        return result == ContentDialogResult.Secondary;
    }

    private async void RecentList_ItemClick(object sender, ItemClickEventArgs e)
    {
        if (e.ClickedItem is not RecentProjectView item) return;
        if (string.Equals(item.File, _projectFile, StringComparison.OrdinalIgnoreCase))
        {
            ShowView("editor");
            return;
        }
        if (!await ConfirmDiscardUnsavedAsync()) return;
        OpenProjectFile(item.File);
    }

    private void RecentList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized) return;
        _selectedRecent = e.AddedItems.FirstOrDefault() as RecentProjectView;
    }

    private void RemoveRecent_Click(object sender, RoutedEventArgs e)
    {
        if (_selectedRecent is null)
        {
            ShowStatus("Select a project in the list first.", InfoBarSeverity.Warning);
            return;
        }

        var removed = RustNative.RecentRemove(AppPaths.RecentStorePath, _selectedRecent.File,
            out var error);
        if (removed is null)
        {
            ShowStatus(error ?? "Cannot remove the recent project.", InfoBarSeverity.Error);
            return;
        }

        var name = _selectedRecent.Name;
        RefreshRecent();
        ShowStatus($"Removed {name} from recent projects.");
    }

    private void ClearRecent_Click(object sender, RoutedEventArgs e)
    {
        var cleared = RustNative.RecentClear(AppPaths.RecentStorePath, out var error);
        if (cleared is null)
        {
            ShowStatus(error ?? "Cannot clear recent projects.", InfoBarSeverity.Error);
            return;
        }
        RefreshRecent();
        ShowStatus("Recent projects cleared.");
    }

    private bool OpenProjectFile(string file, bool showEditor = true)
    {
        var data = RustNative.OpenProject(AppPaths.RecentStorePath, file, out var error);
        if (data is null)
        {
            ShowStatus(error is null ? "Cannot open the project." : error, InfoBarSeverity.Error);
            return false;
        }

        using var document = JsonDocument.Parse(data);
        var project = document.RootElement.GetProperty("project");
        _projectName = project.GetProperty("name").GetString()
            ?? Path.GetFileName(Path.GetDirectoryName(file)) ?? "Untitled";
        _projectFile = file;
        _projectJson = project.GetRawText();
        _undoStack.Clear();
        _redoStack.Clear();
        UnsavedDot.Visibility = Visibility.Collapsed;
        UpdateHistoryButtons();
        // Editor previews use one frozen snapshot: holding a widget must not
        // re-read live sensors or redraw charts from a changing history.
        RustNative.FreezeEditorSnapshot(out _);
        LoadDynamicForProject();
        AppSettingsStore.SetActiveProject(file);
        UpdateTrayActiveProject();
        RefreshProjectGallery();
        _selectedLayerId = null;
        _scaleModeId = null;
        RefreshLayers();
        RefreshRenderImage();
        RefreshHitTargets();
        RefreshInspector();

        ProjectNameText.Text = _projectName;
        EditorNavItem.Visibility = Visibility.Visible;
        UpdateEditorActions();

        RefreshRecent();
        ShowStatus($"Opened project: {_projectName}");
        if (showEditor) ShowView("editor");
        return true;
    }

    private async void NewProject_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        if (!await ConfirmDiscardUnsavedAsync()) return;
        NewNameBox.Text = "";
        NewAuthorBox.Text = "";
        NewProjectDialog.XamlRoot = RootGrid.XamlRoot;

        var result = await NewProjectDialog.ShowAsync();
        if (result != ContentDialogResult.Primary) return;

        var name = NewNameBox.Text.Trim();
        if (name.Length == 0)
            name = "Untitled-" + DateTime.Now.ToString("HHmmss");

        var orientation = NewOrientationCombo.SelectedIndex == 1 ? "landscape" : "portrait";
        var author = string.IsNullOrWhiteSpace(NewAuthorBox.Text)
            ? AppSettingsStore.EffectiveAuthor
            : NewAuthorBox.Text.Trim();
        var projectsRoot = AppPaths.ProjectsDirectory;
        Directory.CreateDirectory(projectsRoot);
        var created = RustNative.CreateProjectIn(
            projectsRoot, name, author, orientation, out var error);
        if (created is null)
        {
            ShowStatus(error ?? "Cannot create the project.", InfoBarSeverity.Error);
            return;
        }

        using var document = JsonDocument.Parse(created);
        var file = document.RootElement.GetProperty("file").GetString()!;
        if (OpenProjectFile(file))
            ShowStatus($"Created project: {name}");
    }

    private async void OpenProject_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        if (!await ConfirmDiscardUnsavedAsync()) return;

        var picker = new FileOpenPicker();
        picker.FileTypeFilter.Add(".json");
        InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        var file = await picker.PickSingleFileAsync();
        if (file is null) return;

        OpenProjectFile(file.Path);
    }

    private bool SaveDynamicForProject(string projectFile, out string? error)
    {
        error = null;
        var element = FindDynamicElement();
        if (element is null) return true;
        var file = element.Value.TryGetProperty("props", out var props)
            && props.TryGetProperty("file", out var value)
            && value.ValueKind == JsonValueKind.String
                ? value.GetString() ?? "dynamic.json" : "dynamic.json";
        var directory = Path.GetDirectoryName(projectFile);
        var path = string.IsNullOrEmpty(directory) ? file : Path.Combine(directory, file);
        _dynamicFile = path;
        return RustNative.DynamicSave(path, _dynamicJson, out error);
    }

    private void SaveButton_Click(object sender, RoutedEventArgs e)
    {
        if (_projectFile is null) return;
        var saved = RustNative.SaveProject(_projectFile, _projectJson, out var error);
        if (saved is not null && !SaveDynamicForProject(_projectFile, out var dynamicError))
        {
            ShowStatus(dynamicError ?? "Cannot save the DYNAMIC widget.", InfoBarSeverity.Error);
            return;
        }
        if (saved is not null)
        {
            UnsavedDot.Visibility = Visibility.Collapsed;
        }
        ShowStatus(saved is null
            ? error ?? "Cannot save the project."
            : $"Saved: {_projectName}",
            saved is null ? InfoBarSeverity.Error : InfoBarSeverity.Success);
    }

    private async void SaveAsButton_Click(object sender, RoutedEventArgs e)
    {
        if (_projectFile is null) return;

        var picker = new FileSavePicker();
        picker.DefaultFileExtension = ".json";
        picker.FileTypeChoices.Add("Project", new List<string> { ".json" });
        picker.SuggestedFileName = _projectName;
        InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        var file = await picker.PickSaveFileAsync();
        if (file is null) return;

        var saved = RustNative.SaveProject(file.Path, _projectJson, out var error);
        if (saved is null)
        {
            ShowStatus(error ?? "Cannot save the project.", InfoBarSeverity.Error);
            return;
        }

        if (!SaveDynamicForProject(file.Path, out var dynamicError))
        {
            ShowStatus(dynamicError ?? "Cannot save the DYNAMIC widget.", InfoBarSeverity.Error);
            return;
        }
        OpenProjectFile(file.Path);
    }

    private async void DeployButton_Click(object sender, RoutedEventArgs e)
        => await DeployProjectSnapshotAsync("editor", null);

    private static readonly JsonSerializerOptions ManifestOptions = new()
    {
        PropertyNamingPolicy = JsonNamingPolicy.CamelCase,
        WriteIndented = true,
    };

    private DeploymentManifest? LoadManifest()
    {
        if (!File.Exists(AppPaths.DeployedManifestFile)) return null;
        try
        {
            return JsonSerializer.Deserialize<DeploymentManifest>(
                File.ReadAllText(AppPaths.DeployedManifestFile), ManifestOptions);
        }
        catch
        {
            return null;
        }
    }

    /// <summary>
    /// Writes a standalone deployment snapshot. The opened project is never
    /// saved here - the panel shows files under currently_deployed only.
    /// </summary>
    private void SetDeploying(bool active, string? folder)
    {
        _deployInProgress = active;
        foreach (var tile in _projectTiles)
            if (string.Equals(tile.Folder, folder, StringComparison.OrdinalIgnoreCase))
                tile.IsDeploying = active;
        UpdateEditorActions();
    }

    private async Task DeployProjectSnapshotAsync(string source, ProjectTile? gallery)
    {
        if (_deployInProgress) return;

        string? json;
        string? sourceFile;
        string name;
        string? folder;

        if (gallery is not null)
        {
            json = RustNative.LoadProject(gallery.File, out var loadError);
            if (json is null)
            {
                ShowStatus(loadError ?? "Cannot load the project.", InfoBarSeverity.Error);
                return;
            }
            sourceFile = gallery.File;
            name = gallery.Name;
            folder = gallery.Folder;
        }
        else
        {
            if (_projectFile is null) return;
            json = _projectJson;
            sourceFile = _projectFile;
            name = _projectName;
            folder = Path.GetFileName(Path.GetDirectoryName(_projectFile));
        }

        var projectJson = json;
        var projectFile = sourceFile;
        var projectName = name;
        var projectFolder = folder;
        SetDeploying(true, projectFolder);
        ShowStatus($"Deploying {projectName}...");

        var result = await Task.Run<(bool Ok, string Result, string Error)>(() =>
        {
            try
            {
                var directory = AppPaths.CurrentlyDeployedDirectory;
                Directory.CreateDirectory(directory);
                foreach (var stale in Directory.GetFiles(directory)) File.Delete(stale);

                if (!string.IsNullOrEmpty(projectFile) && File.Exists(projectFile))
                {
                    var sourceDirectory = Path.GetDirectoryName(projectFile);
                    if (!string.IsNullOrEmpty(sourceDirectory))
                        foreach (var file in Directory.GetFiles(sourceDirectory))
                            File.Copy(file, Path.Combine(directory, Path.GetFileName(file)), true);
                }

                File.WriteAllText(AppPaths.DeployedProjectFile, projectJson);
                var deployedDynamic = Path.Combine(directory, "dynamic.json");
                var hasDynamic = false;
                string? orientation = null;
                using (var parsed = JsonDocument.Parse(projectJson))
                {
                    if (parsed.RootElement.TryGetProperty("orientation", out var orientProp))
                        orientation = orientProp.GetString();
                    if (parsed.RootElement.TryGetProperty("elements", out var elements)
                        && elements.ValueKind == JsonValueKind.Array)
                        hasDynamic = elements.EnumerateArray().Any(element =>
                            element.TryGetProperty("type", out var type)
                            && type.ValueKind == JsonValueKind.String
                            && type.GetString() == "dynamic");
                }
                string dynamicJson = "{}";
                if (hasDynamic)
                {
                    var sourceDynamic = projectFile is null ? null
                        : Path.Combine(Path.GetDirectoryName(projectFile) ?? "", "dynamic.json");
                    dynamicJson = source is "editor" && _dynamicJson.Length > 2
                        ? _dynamicJson
                        : sourceDynamic is not null && File.Exists(sourceDynamic)
                            ? File.ReadAllText(sourceDynamic) : "{}";
                    File.WriteAllText(deployedDynamic, dynamicJson);
                }
                else if (File.Exists(deployedDynamic))
                {
                    File.Delete(deployedDynamic);
                }
                var manifest = new DeploymentManifest
                {
                    Source = source,
                    ProjectName = projectName,
                    ProjectFolder = projectFolder,
                    ProjectFile = projectFile,
                    DeployedAt = DateTimeOffset.Now.ToString("O"),
                    Orientation = orientation,
                };
                File.WriteAllText(AppPaths.DeployedManifestFile,
                    JsonSerializer.Serialize(manifest, ManifestOptions));

                if (!RustNative.RuntimeReleasePort(out var releaseError))
                    return (false, "", releaseError ?? "Cannot release the COM port.");
                if (!RustNative.RuntimeSetProjectFile(
                        AppPaths.DeployedProjectFile, _assetsDir, out var bindError))
                    return (false, "", bindError ?? "Cannot bind the deployed project.");

                string? deployed;
                string? deployError;
                if (hasDynamic)
                {
                    var dynamicPage = _dynamicPage;
                    var stateRaw = RustNative.DynamicState(out _);
                    if (stateRaw is not null)
                    {
                        using var stateDocument = JsonDocument.Parse(stateRaw);
                        if (stateDocument.RootElement.TryGetProperty("activePage", out var active))
                            dynamicPage = active.GetInt32();
                    }
                    deployed = RustNative.DeployDynamic(
                        projectJson, dynamicJson, dynamicPage, _assetsDir, out deployError);
                }
                else
                {
                    deployed = RustNative.Deploy(projectJson, _assetsDir, out deployError);
                }
                if (deployed is null)
                    return (false, "", deployError ?? "Deploy failed.");

                RustNative.RuntimeSetMode("running", out _);
                return (true, deployed, "");
            }
            catch (Exception exception)
            {
                return (false, "", exception.Message);
            }
        });

        if (!result.Ok)
        {
            ShowStatus(result.Error, InfoBarSeverity.Error);
        }
        else
        {
            _activeDeployedFolder = projectFolder;
            RefreshProjectGallery();
            UpdateTrayActiveProject();
            ShowStatus($"Deployed {projectName} to {result.Result}");
        }
        SetDeploying(false, projectFolder);
    }

    private async void ProjectDeploy_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string file }) return;
        var project = _projectTiles.FirstOrDefault(tile => tile.File == file);
        if (project is not null) await DeployProjectSnapshotAsync("gallery", project);
    }

    private async void ProjectEdit_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string file }) return;
        if (string.Equals(file, _projectFile, StringComparison.OrdinalIgnoreCase))
        {
            ShowView("editor");
            return;
        }
        if (!await ConfirmDiscardUnsavedAsync()) return;
        OpenProjectFile(file);
    }

    private void ApplyLocalizedRuntimeTexts()
    {
        var placeholder = LocalizationService.Format("DefaultAuthorPlaceholder",
            Environment.UserName);
        DefaultAuthorBox.PlaceholderText = placeholder;
        NewAuthorBox.PlaceholderText = placeholder;
        PreviewGridToggle.Text = LocalizationService.Get("PreviewGrid");
        DynamicGridToggle.Text = LocalizationService.Get("PreviewGrid");
    }

    private void UpdateEditorActions()
    {
        var enabled = _initialized && _currentView == "editor"
            && _projectFile is not null && !_deployInProgress;
        SaveButton.IsEnabled = enabled;
        SaveAsButton.IsEnabled = enabled;
        DeployButton.IsEnabled = enabled;
    }

    private void ShowView(string view)
    {
        var wasDynamic = _currentView == "dynamic";
        _currentView = view;
        HomeView.Visibility = view == "home" ? Visibility.Visible : Visibility.Collapsed;
        EditorView.Visibility = view == "editor" ? Visibility.Visible : Visibility.Collapsed;
        AssetsView.Visibility = view == "assets" ? Visibility.Visible : Visibility.Collapsed;
        DynamicView.Visibility = view == "dynamic" ? Visibility.Visible : Visibility.Collapsed;
        SettingsView.Visibility = view == "settings" ? Visibility.Visible : Visibility.Collapsed;

        if (!_navigating)
        {
            if (view == "home") NavView.SelectedItem = HomeNavItem;
            if (view == "editor") NavView.SelectedItem = EditorNavItem;
            if (view == "dynamic" && HasDynamic) NavView.SelectedItem = DynamicNavItem;
            if (view == "assets") NavView.SelectedItem = AssetsNavItem;
        }

        if (view == "dynamic")
        {
            RustNative.DynamicSetEditing(true, out _);
            _dynamicUiTimer.Start();
            RefreshDynamicCanvasSize();
            RefreshDynamicGhosts();
            RefreshDynamicRender();
            RefreshDynamicInspector();
            RefreshDynamicStatus();
        }
        else
        {
            _dynamicUiTimer.Stop();
            _dynamicRenderTimer.Stop();
            if (wasDynamic && HasDynamic)
            {
                // Resume normal rotation of currently_deployed without pushing
                // unsaved in-memory edits to the physical panel.
                RustNative.DynamicSetEditing(false, out _);
            }
        }
        if (view != "settings") AppSettingsNavItem.IsSelected = false;

        if (view == "editor")
        {
            // The runner keeps its COM connection; only Deploy restarts it.
            RefreshLayers();
            UpdateEditorCanvas();
            RefreshRenderImage();
            RefreshHitTargets();
            RefreshInspector();
        }

        if (view == "settings")
        {
            LanguageCombo.ItemsSource = LocalizationService.Languages;
            LanguageCombo.SelectedItem = LocalizationService.Current;
        }
        UpdateEditorActions();
    }

    /// <summary>
    /// Sizes the empty canvas to the project orientation. The physical panel is
    /// always 320x480; landscape only changes the editor's visual canvas.
    /// </summary>
    private void SyncCanvasBackgroundUi(string hex)
    {
        var color = ParseColor(hex, 255);
        EditorBgSwatch.Background = new SolidColorBrush(color);
        _loadingBgColor = true;
        try { EditorBgColorPicker.Color = color; }
        finally { _loadingBgColor = false; }
    }

    private void EditorBgColorPicker_ColorChanged(ColorPicker sender, ColorChangedEventArgs args)
    {
        if (!_initialized || _loadingBgColor || _projectFile is null) return;
        var c = args.NewColor;
        var hex = $"#{c.R:X2}{c.G:X2}{c.B:X2}";
        EditorBgSwatch.Background = new SolidColorBrush(c);
        var node = JsonNode.Parse(_projectJson);
        if (node is not JsonObject root) return;
        if (string.Equals(root["background"]?.ToString(), hex, StringComparison.OrdinalIgnoreCase))
            return;
        root["background"] = hex;
        ApplyProject(root.ToJsonString());
    }

    private void UpdateEditorCanvas()
    {
        using var document = JsonDocument.Parse(_projectJson);
        var orientation = document.RootElement.TryGetProperty("orientation", out var value)
            ? value.GetString() ?? "portrait"
            : "portrait";
        var bgHex = document.RootElement.TryGetProperty("background", out var bgProp)
            && bgProp.ValueKind == JsonValueKind.String
                ? bgProp.GetString() ?? "#000000" : "#000000";
        SyncCanvasBackgroundUi(bgHex);
        var landscape = orientation is "landscape" or "reverse_landscape";

        EditorCanvas.Width = landscape ? 480 : 320;
        EditorCanvas.Height = landscape ? 320 : 480;
        // WinUI cannot share one Geometry instance between two elements.
        EditorWidgetCanvas.Clip = new RectangleGeometry
        {
            Rect = new Rect(0, 0, EditorCanvas.Width, EditorCanvas.Height),
        };
        EditorOutlineCanvas.Clip = new RectangleGeometry
        {
            Rect = new Rect(0, 0, EditorCanvas.Width, EditorCanvas.Height),
        };
        EditorHitCanvas.Clip = new RectangleGeometry
        {
            Rect = new Rect(0, 0, EditorCanvas.Width, EditorCanvas.Height),
        };
        EditorGridCanvas.Clip = new RectangleGeometry
        {
            Rect = new Rect(0, 0, EditorCanvas.Width, EditorCanvas.Height),
        };
        EditorSizeText.Text = $"{EditorCanvas.Width:0} x {EditorCanvas.Height:0}";
        EditorOrientationText.Text = orientation;
        BuildGridLines();
        RefreshLayerFrames();
    }

    /// <summary>16 px overlay grid, with every fourth line stronger, as in Rusty-Watch.</summary>
    private void BuildGridLines()
    {
        EditorGridCanvas.Children.Clear();
        var width = (int)EditorCanvas.Width;
        var height = (int)EditorCanvas.Height;
        for (var position = GridStep; position < width; position += GridStep)
        {
            var major = position % (GridStep * 4) == 0;
            var brush = new SolidColorBrush(major
                ? Color.FromArgb(90, 160, 160, 200)
                : Color.FromArgb(45, 160, 160, 200));
            EditorGridCanvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = position, Y1 = 0, X2 = position, Y2 = height,
                Stroke = brush, StrokeThickness = 1,
            });
        }
        for (var position = GridStep; position < height; position += GridStep)
        {
            var major = position % (GridStep * 4) == 0;
            var brush = new SolidColorBrush(major
                ? Color.FromArgb(90, 160, 160, 200)
                : Color.FromArgb(45, 160, 160, 200));
            EditorGridCanvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = 0, Y1 = position, X2 = width, Y2 = position,
                Stroke = brush, StrokeThickness = 1,
            });
        }
    }

    private static int[] GridCandidates(int length)
    {
        var values = new List<int> { 0 };
        for (var position = GridStep; position < length; position += GridStep)
            values.Add(position);
        values.Add(length);
        return values.ToArray();
    }

    private void PreviewGridToggle_Click(object sender, RoutedEventArgs e)
    {
        EditorGridCanvas.Visibility = PreviewGridToggle.IsChecked == true
            ? Visibility.Visible : Visibility.Collapsed;
        RefreshToggleVisuals(PreviewGridToggle);
    }

    /// <summary>The custom flyout template does not switch its check state by itself.</summary>
    private static void RefreshToggleVisuals(ToggleMenuFlyoutItem item)
        => VisualStateManager.GoToState(item,
            item.IsChecked == true ? "Checked" : "Unchecked", false);

    /// <summary>Localized label for an element type shown under the layer name.</summary>
    private static string KindTitle(string kind) => kind switch
    {
        "text" => LocalizationService.Get("WidgetTextTitle"),
        "image" => LocalizationService.Get("WidgetImageTitle"),
        "rect" => LocalizationService.Get("WidgetRectTitle"),
        "line" => LocalizationService.Get("WidgetLineTitle"),
        "progress" => LocalizationService.Get("WidgetProgressTitle"),
        "radial" => LocalizationService.Get("WidgetRadialTitle"),
        "linegraph" => LocalizationService.Get("WidgetGraphTitle"),
        "notifications" => LocalizationService.Get("WidgetNotificationsTitle"),
        "is-live" => LocalizationService.Get("WidgetIsLiveTitle"),
        "placeholder" => LocalizationService.Get("WidgetPlaceholderTitle"),
        _ => kind,
    };

    private static string KindGlyph(string kind) => kind switch
    {
        "image" or "images" => "\uE91B",
        "linegraph" => "\uE9D2",
        "dynamic" => "\uE8AB",
        "notifications" => "\uEA8F",
        "is-live" => "\uE77B",
        "text" => "\uE8D2",
        _ => "\uE8B2",
    };

    private static string SmartLayerName(string kind, JsonElement props)
    {
        if (props.ValueKind != JsonValueKind.Object) return KindTitle(kind);
        if (props.TryGetProperty("name", out var label)
            && label.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(label.GetString()))
            return label.GetString()!;

        if (kind == "text"
            && props.TryGetProperty("text", out var text)
            && text.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(text.GetString()))
            return text.GetString()!;

        if (kind == "image"
            && props.TryGetProperty("path", out var path)
            && path.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(path.GetString()))
            return path.GetString()!;

        if (kind == "linegraph"
            && props.TryGetProperty("bind", out var bind)
            && bind.ValueKind == JsonValueKind.String
            && !string.IsNullOrWhiteSpace(bind.GetString()))
            return bind.GetString()!;

        if (kind is "notifications" or "is-live"
            && props.TryGetProperty("streamers", out var streamers)
            && streamers.ValueKind == JsonValueKind.Array)
        {
            var logins = new List<string>();
            foreach (var item in streamers.EnumerateArray())
            {
                if (item.ValueKind == JsonValueKind.Object
                    && item.TryGetProperty("login", out var login)
                    && login.ValueKind == JsonValueKind.String
                    && !string.IsNullOrWhiteSpace(login.GetString()))
                {
                    logins.Add(login.GetString()!);
                }
            }
            if (logins.Count == 1) return logins[0];
            if (logins.Count > 1) return $"{logins[0]} +{logins.Count - 1}";
        }

        return KindTitle(kind);
    }

    /// <summary>
    /// Rebuilds the layers list from the in-memory project JSON. Rust stores
    /// elements bottom-to-top (by z); the panel shows the topmost layer first.
    /// </summary>
    private void RefreshLayers()
    {
        _refreshingLayers = true;
        try
        {
            using var document = JsonDocument.Parse(_projectJson);
            var root = document.RootElement;
            var elements = root.TryGetProperty("elements", out var array)
                && array.ValueKind == JsonValueKind.Array
                    ? array.EnumerateArray().ToList()
                    : new List<JsonElement>();

            var ordered = elements
                .OrderBy(element => element.TryGetProperty("z", out var z) ? z.GetInt32() : 0)
                .ThenBy(element => element.TryGetProperty("id", out var id)
                    ? id.GetString() ?? "" : "", StringComparer.Ordinal)
                .ToList();

            var rows = ordered.Select((element, z) =>
            {
                var kind = element.TryGetProperty("type", out var type)
                    ? type.GetString() ?? "" : "";
                var props = element.TryGetProperty("props", out var value)
                    && value.ValueKind == JsonValueKind.Object ? value : default;
                var name = SmartLayerName(kind, props);
                if (name.Length > 32) name = name[..32] + "…";

                return new LayerRow
                {
                    Id = element.TryGetProperty("id", out var elementId)
                        ? elementId.GetString() ?? "" : "",
                    Title = name,
                    Subtitle = KindTitle(kind),
                    Glyph = KindGlyph(kind),
                    Visible = !element.TryGetProperty("visible", out var visible)
                        || visible.ValueKind != JsonValueKind.False,
                    Z = z,
                    X = element.TryGetProperty("x", out var x) ? x.GetDouble() : 0,
                    Y = element.TryGetProperty("y", out var y) ? y.GetDouble() : 0,
                    W = element.TryGetProperty("w", out var w) ? w.GetDouble() : 0,
                    H = element.TryGetProperty("h", out var h) ? h.GetDouble() : 0,
                };
            }).Reverse().ToList();

            for (var index = 0; index < rows.Count; index++)
            {
                rows[index].CanMoveUp = index > 0;
                rows[index].CanMoveDown = index < rows.Count - 1;
            }

            _layerRows = rows;
            LayersList.ItemsSource = rows;
            LayersList.SelectedItem = rows.FirstOrDefault(row => row.Id == _selectedLayerId);
            LayersList.Visibility = rows.Count == 0 ? Visibility.Collapsed : Visibility.Visible;
            LayersEmptyText.Visibility = rows.Count == 0 ? Visibility.Visible : Visibility.Collapsed;
        }
        catch (JsonException)
        {
            _layerRows = new List<LayerRow>();
            LayersList.ItemsSource = _layerRows;
        }
        finally
        {
            _refreshingLayers = false;
        }

        RefreshLayerFrames();
    }

    private static string ElementProp(JsonElement element, string key, string fallback)
        => element.TryGetProperty("props", out var props)
            && props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty(key, out var value)
            && value.ValueKind == JsonValueKind.String
                ? value.GetString() ?? fallback
                : fallback;

    private static double ElementNumber(JsonElement element, string key, double fallback)
        => element.TryGetProperty("props", out var props)
            && props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty(key, out var value)
            && value.ValueKind == JsonValueKind.Number
                ? value.GetDouble()
                : fallback;

    private static bool ElementBool(JsonElement element, string key, bool fallback)
        => element.TryGetProperty("props", out var props)
            && props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty(key, out var value)
            && (value.ValueKind == JsonValueKind.True || value.ValueKind == JsonValueKind.False)
                ? value.GetBoolean()
                : fallback;

    private JsonElement? FindElement(string id)
    {
        using var document = JsonDocument.Parse(_projectJson);
        if (!document.RootElement.TryGetProperty("elements", out var array)
            || array.ValueKind != JsonValueKind.Array) return null;
        foreach (var element in array.EnumerateArray())
            if (element.TryGetProperty("id", out var value) && value.GetString() == id)
                return element.Clone();
        return null;
    }

    private bool IsImageLayer(string id)
    {
        var element = FindElement(id);
        return element?.TryGetProperty("type", out var kind) == true
            && kind.GetString() == "image";
    }

    private bool IsChartLayer(string id)
    {
        var element = FindElement(id);
        return element?.TryGetProperty("type", out var kind) == true
            && kind.GetString() == "linegraph";
    }

    /// <summary>
    /// Blue outline for the selected layer; red with four corner handles in
    /// scale mode. With no selection the canvas is empty like the exported frame.
    /// </summary>
    private void RefreshLayerFrames()
    {
        EditorOutlineCanvas.Children.Clear();
        _guideLines.Clear();
        _dragFrame = null;
        _dragHandles.Clear();
        if (_selectedLayerId is null) return;

        var row = _layerRows.FirstOrDefault(layer =>
            layer.Id == _selectedLayerId && layer.Visible);
        if (row is null) return;

        var scaling = _scaleModeId == row.Id;
        var brush = new SolidColorBrush(scaling
            ? Color.FromArgb(255, 255, 59, 48)
            : Color.FromArgb(255, 96, 205, 255));
        var frame = new Border
        {
            Width = Math.Max(1, row.W),
            Height = Math.Max(1, row.H),
            Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
            BorderBrush = brush,
            BorderThickness = new Thickness(2),
            Tag = row.Id,
        };
        Canvas.SetLeft(frame, row.X);
        Canvas.SetTop(frame, row.Y);
        Canvas.SetZIndex(frame, 1);
        frame.PointerPressed += OutlineCanvas_PointerPressed;
        EditorOutlineCanvas.Children.Add(frame);
        _dragFrame = frame;

        // Image widgets are move-only in blue mode; red mode still offers the
        // four corner handles for proportional scaling.
        var isImage = IsImageLayer(row.Id);
        var handles = scaling
            ? new[] { "nw", "ne", "sw", "se" }
            : isImage ? Array.Empty<string>()
                : new[] { "nw", "n", "ne", "e", "se", "s", "sw", "w" };
        foreach (var name in handles)
        {
            var handle = new Border
            {
                Name = name,
                Width = 10,
                Height = 10,
                Tag = row.Id,
                Background = brush,
                BorderBrush = new SolidColorBrush(Color.FromArgb(255, 32, 32, 40)),
                BorderThickness = new Thickness(1),
            };
            var left = row.X + (name.Contains('w') ? -5
                : name.Contains('e') ? row.W - 5 : row.W / 2.0 - 5);
            var top = row.Y + (name.Contains('n') ? -5
                : name.Contains('s') ? row.H - 5 : row.H / 2.0 - 5);
            Canvas.SetLeft(handle, left);
            Canvas.SetTop(handle, top);
            Canvas.SetZIndex(handle, 2);
            handle.PointerPressed += OutlineCanvas_PointerPressed;
            EditorOutlineCanvas.Children.Add(handle);
            _dragHandles.Add(handle);
        }
    }

    /// <summary>
    /// Transparent hit targets in draw order so a click on the canvas can
    /// select a widget, exactly as clicking its row in the layers list.
    /// </summary>
    private void RefreshHitTargets()
    {
        EditorHitCanvas.Children.Clear();
        using var document = JsonDocument.Parse(_projectJson);
        if (!document.RootElement.TryGetProperty("elements", out var array)
            || array.ValueKind != JsonValueKind.Array) return;

        foreach (var element in array.EnumerateArray()
                     .Where(item => !item.TryGetProperty("visible", out var visible)
                         || visible.ValueKind != JsonValueKind.False)
                     .OrderBy(item => item.TryGetProperty("z", out var z) ? z.GetInt32() : 0))
        {
            var id = element.TryGetProperty("id", out var idValue) ? idValue.GetString() ?? "" : "";
            if (id.Length == 0) continue;
            var target = new Border
            {
                Width = Math.Max(1, element.TryGetProperty("w", out var w) ? (int)w.GetUInt32() : 1),
                Height = Math.Max(1, element.TryGetProperty("h", out var h) ? (int)h.GetUInt32() : 1),
                Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
                Tag = id,
            };
            Canvas.SetLeft(target, element.TryGetProperty("x", out var x) ? x.GetInt32() : 0);
            Canvas.SetTop(target, element.TryGetProperty("y", out var y) ? y.GetInt32() : 0);
            target.PointerPressed += EditorHitCanvas_PointerPressed;
            EditorHitCanvas.Children.Add(target);
        }
    }

    private void EditorHitCanvas_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || sender is not FrameworkElement { Tag: string id }) return;
        // Single press+drag immediately selects and begins moving the widget.
        OutlineCanvas_PointerPressed(sender, e);
    }

    private void EditorCanvas_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || e.Handled || _projectFile is null) return;
        ClearSelection();
    }

    private void ClearSelection()
    {
        if (_selectedLayerId is null) return;
        _selectedLayerId = null;
        _scaleModeId = null;
        _refreshingLayers = true;
        try { LayersList.SelectedItem = null; }
        finally { _refreshingLayers = false; }
        RefreshLayerFrames();
        RefreshInspector();
    }

    private void UpdateHistoryButtons()
    {
        var canUndo = _undoStack.Count > 0;
        var canRedo = _redoStack.Count > 0;
        if (EditorUndoButton is not null) EditorUndoButton.IsEnabled = canUndo;
        if (EditorRedoButton is not null) EditorRedoButton.IsEnabled = canRedo;
        if (DynamicUndoButton is not null) DynamicUndoButton.IsEnabled = canUndo;
        if (DynamicRedoButton is not null) DynamicRedoButton.IsEnabled = canRedo;
    }

    private void UndoButton_Click(object sender, RoutedEventArgs e) => PerformUndo();
    private void RedoButton_Click(object sender, RoutedEventArgs e) => PerformRedo();

    private void RecordUndoSnapshot(bool coalesce = true)
    {
        if (_applyingHistory || _projectFile is null) return;
        UnsavedDot.Visibility = Visibility.Visible;
        var now = Environment.TickCount64;
        if (coalesce && _undoStack.Count > 0 && now - _lastUndoTick < 450)
            return;
        _undoStack.Add((_projectJson, _dynamicJson));
        if (_undoStack.Count > MaxUndoSteps) _undoStack.RemoveAt(0);
        _redoStack.Clear();
        _lastUndoTick = now;
        UpdateHistoryButtons();
    }

    private void ApplyHistorySnapshot((string Project, string Dynamic) snapshot, string label)
    {
        _applyingHistory = true;
        try
        {
            _projectJson = snapshot.Project;
            _dynamicJson = snapshot.Dynamic;
            RefreshLayers();
            ScheduleRender();
            RefreshHitTargets();
            RefreshInspector();
            if (HasDynamic)
            {
                RefreshDynamicCanvasSize();
                RefreshDynamicInspector(true);
                ScheduleDynamicRender();
            }
            ShowStatus(label);
        }
        finally
        {
            _applyingHistory = false;
            UpdateHistoryButtons();
        }
    }

    private void PerformUndo()
    {
        if (_undoStack.Count == 0) return;
        var previous = _undoStack[^1];
        _undoStack.RemoveAt(_undoStack.Count - 1);
        _redoStack.Add((_projectJson, _dynamicJson));
        if (_redoStack.Count > MaxUndoSteps) _redoStack.RemoveAt(0);
        ApplyHistorySnapshot(previous, "Undo");
    }

    private void PerformRedo()
    {
        if (_redoStack.Count == 0) return;
        var next = _redoStack[^1];
        _redoStack.RemoveAt(_redoStack.Count - 1);
        _undoStack.Add((_projectJson, _dynamicJson));
        if (_undoStack.Count > MaxUndoSteps) _undoStack.RemoveAt(0);
        ApplyHistorySnapshot(next, "Redo");
    }

    private bool IsTextInputFocused()
    {
        var focused = Microsoft.UI.Xaml.Input.FocusManager.GetFocusedElement(RootGrid.XamlRoot);
        return focused is TextBox or PasswordBox or RichEditBox or NumberBox;
    }

    private void NudgeSelectedWidget(int dx, int dy)
    {
        if (_currentView == "editor" && _selectedLayerId is not null)
        {
            var element = FindElement(_selectedLayerId);
            if (element is null) return;
            var x = element.Value.GetProperty("x").GetInt32() + dx;
            var y = element.Value.GetProperty("y").GetInt32() + dy;
            var patch = JsonSerializer.Serialize(new { x, y });
            var updated = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
            if (updated is not null) ApplyProject(updated);
            else if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        }
        else if (_currentView == "dynamic" && _selectedDynamicId is not null)
        {
            var element = FindDynamicSelected();
            if (element is null) return;
            var x = element.Value.GetProperty("x").GetInt32() + dx;
            var y = element.Value.GetProperty("y").GetInt32() + dy;
            var patch = JsonSerializer.Serialize(new { x, y });
            var updated = RustNative.DynamicSetElement(_dynamicJson, _selectedDynamicId, patch, out var error);
            if (updated is not null) ApplyDynamicJson(updated, rebuildList: false);
            else if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        }
    }

    private void DuplicateSelectedWidget()
    {
        if (_currentView == "editor" && _selectedLayerId is not null)
        {
            var source = FindElement(_selectedLayerId);
            if (source is null) return;
            var data = source.Value;
            var kind = data.TryGetProperty("type", out var t) && t.ValueKind == JsonValueKind.String
                ? t.GetString() ?? "" : "";
            // Only one DYNAMIC widget is allowed per project.
            if (string.IsNullOrEmpty(kind) || kind == "dynamic") return;

            var added = RustNative.AddElement(_projectJson, kind, out var addError);
            if (added is null)
            {
                if (addError is not null) ShowStatus(addError, InfoBarSeverity.Error);
                return;
            }
            var patchObj = new JsonObject
            {
                ["x"] = (data.TryGetProperty("x", out var xv) ? xv.GetInt32() : 0) + 12,
                ["y"] = (data.TryGetProperty("y", out var yv) ? yv.GetInt32() : 0) + 12,
                ["w"] = data.TryGetProperty("w", out var wv) ? wv.GetUInt32() : 96u,
                ["h"] = data.TryGetProperty("h", out var hv) ? hv.GetUInt32() : 24u,
            };
            if (data.TryGetProperty("props", out var propsEl) && propsEl.ValueKind == JsonValueKind.Object)
                patchObj["props"] = JsonNode.Parse(propsEl.GetRawText());

            var updated = RustNative.SetElement(added.Value.Project, added.Value.Id,
                patchObj.ToJsonString(), out var setError);
            if (updated is null)
            {
                if (setError is not null) ShowStatus(setError, InfoBarSeverity.Error);
                return;
            }
            _selectedLayerId = added.Value.Id;
            _scaleModeId = null;
            ApplyProject(updated);
            ShowStatus("Duplicated widget");
        }
        else if (_currentView == "dynamic" && _selectedDynamicId is not null)
        {
            var source = FindDynamicSelected();
            if (source is null) return;
            var data = source.Value;
            var kind = data.TryGetProperty("kind", out var k) && k.ValueKind == JsonValueKind.String
                ? k.GetString() ?? "" : "";
            if (string.IsNullOrEmpty(kind)) return;

            var added = RustNative.DynamicAddElement(_dynamicJson, kind, _dynamicPage, out var addError);
            if (added is null)
            {
                if (addError is not null) ShowStatus(addError, InfoBarSeverity.Error);
                return;
            }
            var patchObj = new JsonObject
            {
                ["x"] = (data.TryGetProperty("x", out var xv) ? xv.GetInt32() : 0) + 12,
                ["y"] = (data.TryGetProperty("y", out var yv) ? yv.GetInt32() : 0) + 12,
                ["w"] = data.TryGetProperty("w", out var wv) ? wv.GetUInt32() : 96u,
                ["h"] = data.TryGetProperty("h", out var hv) ? hv.GetUInt32() : 24u,
            };
            if (data.TryGetProperty("props", out var propsEl) && propsEl.ValueKind == JsonValueKind.Object)
                patchObj["props"] = JsonNode.Parse(propsEl.GetRawText());

            var updated = RustNative.DynamicSetElement(added.Value.Json, added.Value.Id,
                patchObj.ToJsonString(), out var setError);
            if (updated is null)
            {
                if (setError is not null) ShowStatus(setError, InfoBarSeverity.Error);
                return;
            }
            _selectedDynamicId = added.Value.Id;
            _dynamicScaleModeId = null;
            ApplyDynamicJson(updated);
            ShowStatus("Duplicated widget");
        }
    }

    private void RootGrid_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!_initialized || (_currentView != "editor" && _currentView != "dynamic")) return;
        var ctrl = Microsoft.UI.Input.InputKeyboardSource
            .GetKeyStateForCurrentThread(Windows.System.VirtualKey.Control)
            .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);
        var shift = Microsoft.UI.Input.InputKeyboardSource
            .GetKeyStateForCurrentThread(Windows.System.VirtualKey.Shift)
            .HasFlag(Windows.UI.Core.CoreVirtualKeyStates.Down);

        if (ctrl && e.Key == Windows.System.VirtualKey.S)
        {
            SaveButton_Click(sender, e);
            e.Handled = true;
            return;
        }

        if (IsTextInputFocused()) return;

        if (ctrl && e.Key == Windows.System.VirtualKey.Z)
        {
            if (shift) PerformRedo();
            else PerformUndo();
            e.Handled = true;
            return;
        }
        if (ctrl && e.Key == Windows.System.VirtualKey.Y)
        {
            PerformRedo();
            e.Handled = true;
            return;
        }
        if (ctrl && e.Key == Windows.System.VirtualKey.D)
        {
            DuplicateSelectedWidget();
            e.Handled = true;
            return;
        }

        if (e.Key == Windows.System.VirtualKey.Escape)
        {
            if (_currentView == "editor")
            {
                if (_scaleModeId is not null)
                {
                    _scaleModeId = null;
                    RefreshLayerFrames();
                    RefreshInspector();
                }
                else
                {
                    ClearSelection();
                }
                e.Handled = true;
                return;
            }
            if (_currentView == "dynamic")
            {
                if (_dynamicScaleModeId is not null)
                {
                    _dynamicScaleModeId = null;
                    RefreshDynamicFrames();
                }
                else
                {
                    ClearDynamicSelection();
                }
                e.Handled = true;
                return;
            }
        }

        if (e.Key == Windows.System.VirtualKey.Delete)
        {
            if (_currentView == "editor" && _selectedLayerId is not null)
            {
                var id = _selectedLayerId;
                var dynamicElement = FindDynamicElement();
                var wasDynamic = dynamicElement?.TryGetProperty("id", out var dynamicId) == true
                    && dynamicId.ValueKind == JsonValueKind.String
                    && dynamicId.GetString() == id;
                var project = RustNative.RemoveElement(_projectJson, id, out var error);
                if (project is not null)
                {
                    _selectedLayerId = null;
                    _scaleModeId = null;
                }
                ApplyLayerProject(project, error, LocalizationService.Get("LayerRemoved"));
                if (wasDynamic && project is not null) LoadDynamicForProject();
                e.Handled = true;
                return;
            }
            if (_currentView == "dynamic" && _selectedDynamicId is not null)
            {
                RemoveDynamicElement(_selectedDynamicId);
                e.Handled = true;
                return;
            }
        }

        var step = shift ? 10 : 1;
        switch (e.Key)
        {
            case Windows.System.VirtualKey.Left:
                NudgeSelectedWidget(-step, 0);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.Right:
                NudgeSelectedWidget(step, 0);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.Up:
                NudgeSelectedWidget(0, -step);
                e.Handled = true;
                break;
            case Windows.System.VirtualKey.Down:
                NudgeSelectedWidget(0, step);
                e.Handled = true;
                break;
        }
    }

    private void ApplyProject(string project)
    {
        if (project != _projectJson) RecordUndoSnapshot();
        _projectJson = project;
        RefreshLayers();
        ScheduleRender();
        RefreshHitTargets();
        RefreshInspector();
    }

    private JsonElement? FindDynamicElement()
    {
        using var document = JsonDocument.Parse(_projectJson);
        if (!document.RootElement.TryGetProperty("elements", out var elements)
            || elements.ValueKind != JsonValueKind.Array) return null;
        foreach (var element in elements.EnumerateArray())
        {
            if (element.TryGetProperty("type", out var kind)
                && kind.ValueKind == JsonValueKind.String
                && kind.GetString() == "dynamic")
                return element.Clone();
        }
        return null;
    }

    private bool HasDynamic =>
        _projectJson.Contains("\"dynamic\"", StringComparison.Ordinal)
        && FindDynamicElement() is not null;

    private bool ProjectIsLandscape()
    {
        using var document = JsonDocument.Parse(_projectJson);
        var orientation = document.RootElement.TryGetProperty("orientation", out var value)
            && value.ValueKind == JsonValueKind.String ? value.GetString() : null;
        return orientation is "landscape" or "reverse_landscape";
    }

    private void LoadDynamicForProject()
    {
        var element = FindDynamicElement();
        DynamicNavItem.Visibility = element is not null
            ? Visibility.Visible : Visibility.Collapsed;
        if (element is null)
        {
            _dynamicJson = "{}";
            _dynamicFile = null;
            _selectedDynamicId = null;
            RustNative.DynamicSetConfig(_dynamicJson, out _);
            if (_currentView == "dynamic") ShowView("editor");
            return;
        }

        var file = element.Value.TryGetProperty("props", out var props)
            && props.TryGetProperty("file", out var fileValue)
            && fileValue.ValueKind == JsonValueKind.String
                ? fileValue.GetString() ?? "dynamic.json" : "dynamic.json";
        var projectDirectory = Path.GetDirectoryName(_projectFile);
        _dynamicFile = string.IsNullOrEmpty(projectDirectory)
            ? file : Path.Combine(projectDirectory, file);
        var json = RustNative.DynamicLoad(_dynamicFile, out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        var prepared = RustNative.DynamicPrepare(json ?? "{}", ProjectIsLandscape(), out var prepareError);
        if (prepareError is not null) ShowStatus(prepareError, InfoBarSeverity.Error);
        _dynamicJson = prepared ?? json ?? "{}";
        RustNative.DynamicSetConfig(_dynamicJson, out _);
        // Each project owns its own dynamic.json, so start from that project's
        // first non-empty page instead of carrying the previous page over.
        _dynamicPage = FirstNonEmptyDynamicPage();
        RustNative.DynamicSetPage(_dynamicPage, out _);
        _selectedDynamicId = null;
        // The tab repaints itself on entry; rendering while another view is
        // visible would be wasted work.
        if (_currentView == "dynamic")
        {
            RefreshDynamicCanvasSize();
            RefreshDynamicGhosts();
            RefreshDynamicInspector();
            RefreshDynamicRender();
            RefreshDynamicStatus();
        }
    }

    private int FirstNonEmptyDynamicPage()
    {
        using var document = JsonDocument.Parse(_dynamicJson);
        if (document.RootElement.TryGetProperty("pages", out var pages)
            && pages.ValueKind == JsonValueKind.Array)
        {
            var index = 0;
            foreach (var page in pages.EnumerateArray())
            {
                if (page.TryGetProperty("elements", out var elements)
                    && elements.ValueKind == JsonValueKind.Array
                    && elements.GetArrayLength() > 0) return index;
                index++;
            }
        }
        return 0;
    }

    private void ApplyDynamicJson(string json, bool rebuildList = true)
    {
        if (json != _dynamicJson) RecordUndoSnapshot();
        _dynamicJson = json;
        _dynamicInspectorPending |= rebuildList;
        // The runtime copy is refreshed when the tab is left. Pushing it here
        // would clear the editing pause and reset the active page on every
        // keystroke or slider tick.
        RefreshDynamicCanvasSize();
        ScheduleDynamicRender();
    }

    /// <summary>Repaints the DYNAMIC artboard at most once per frame.</summary>
    private void ScheduleDynamicRender()
    {
        if (_currentView != "dynamic") return;
        _pendingDynamicDragPreview = false;
        if (!_dynamicRenderTimer.IsEnabled) _dynamicRenderTimer.Start();
    }

    private void ScheduleDynamicDragRender()
    {
        if (_currentView != "dynamic") return;
        _pendingDynamicDragPreview = true;
        if (!_dynamicRenderTimer.IsEnabled) _dynamicRenderTimer.Start();
    }

    private string PreviewDynamicJsonWithDrag()
    {
        if (_dynamicDrag is null) return _dynamicJson;
        var node = JsonNode.Parse(_dynamicJson);
        if (node is not JsonObject root || root["pages"] is not JsonArray pages)
            return _dynamicJson;
        foreach (var page in pages)
        {
            if (page is not JsonObject pageObj || pageObj["elements"] is not JsonArray elements)
                continue;
            foreach (var item in elements)
            {
                if (item is not JsonObject el || el["id"]?.ToString() != _dynamicDrag.Id)
                    continue;
                el["x"] = _dynamicDrag.X;
                el["y"] = _dynamicDrag.Y;
                el["w"] = (uint)Math.Max(1, _dynamicDrag.W);
                el["h"] = (uint)Math.Max(1, _dynamicDrag.H);
                var kind = el["kind"]?.ToString() ?? "";
                if (kind is not ("image" or "linegraph" or "is-live")
                    && el["props"] is JsonObject props)
                {
                    props["size"] = (int)Math.Clamp(Math.Round(_dynamicDrag.Size), 8, 160);
                }
                return node.ToJsonString();
            }
        }
        return _dynamicJson;
    }

    private void RefreshDynamicStatus()
    {
        DynamicPageText.Text = $"Page {_dynamicPage + 1}/3";
        if (!HasDynamic || _currentView != "dynamic") return;
        var raw = RustNative.DynamicState(out _);
        if (raw is null) return;
        using var document = JsonDocument.Parse(raw);
        var root = document.RootElement;
        var editing = root.TryGetProperty("editing", out var editingValue)
            && editingValue.ValueKind == JsonValueKind.True;
        var page = root.TryGetProperty("activePage", out var activePage)
            ? activePage.GetInt32() : 0;
        // Editing pauses rotation, so the runtime page cannot legitimately
        // change here. Never yank the page out from under the editor.
        if (!editing && page != _dynamicPage)
        {
            _dynamicPage = page;
            RefreshDynamicGhosts();
            RefreshDynamicRender();
            RefreshDynamicInspector();
            DynamicPageText.Text = $"Page {_dynamicPage + 1}/3";
        }
        var rotation = root.TryGetProperty("rotationMs", out var rotationMs)
            ? rotationMs.GetInt64() : 30_000;
        if (editing)
        {
            // The runtime freezes the page while the tab is open, so a running
            // countdown would promise a change that never happens.
            DynamicTimerText.Text = LocalizationService.Get("DynamicRotationPaused");
            return;
        }
        var next = root.TryGetProperty("nextChangeMs", out var nextChange)
            ? nextChange.GetInt64() : 0;
        var seconds = Math.Max(0, (next - DateTimeOffset.Now.ToUnixTimeMilliseconds()) / 1000);
        DynamicTimerText.Text = LocalizationService.Format(
            "DynamicNextChange", seconds, rotation / 1000);
    }

    private void RefreshDynamicCanvasSize()
    {
        var (baseWidth, baseHeight) = DynamicBaseSize();
        // The DYNAMIC artboard is the full logical canvas, so inner elements
        // are edited at the same 1:1 resolution as the main editor.
        DynamicCanvas.Width = baseWidth;
        DynamicCanvas.Height = baseHeight;
        DynamicXSlider.Maximum = baseWidth;
        DynamicYSlider.Maximum = baseHeight;
        DynamicWSlider.Maximum = baseWidth;
        DynamicHSlider.Maximum = baseHeight;
        DynamicSizeText.Text = $"{baseWidth} x {baseHeight}";
        using var document = JsonDocument.Parse(_dynamicJson);
        var mode = document.RootElement.TryGetProperty("mode", out var value)
            && value.ValueKind == JsonValueKind.String ? value.GetString() : "stretch";
        var index = mode == "scale" ? 1 : 0;
        if (DynamicModeCombo.SelectedIndex != index)
        {
            _suppressDynamicMode = true;
            try { DynamicModeCombo.SelectedIndex = index; }
            finally { _suppressDynamicMode = false; }
        }
    }

    /// <summary>
    /// The DYNAMIC artboard is the same size as the logical project canvas, so
    /// design coordinates map to the tab one-to-one. The widget frame on the
    /// main canvas only controls where the finished design is displayed.
    /// </summary>
    private (double Fx, double Fy, double Ox, double Oy) DynamicTransform()
        => (1, 1, 0, 0);

    private (double X, double Y, double W, double H) DynamicDesignToScreen(
        int x, int y, int w, int h)
    {
        var (fx, fy, ox, oy) = DynamicTransform();
        return (ox + x * fx, oy + y * fy, w * fx, h * fy);
    }

    /// <summary>Converts a pointer delta in displayed pixels back to design units.</summary>
    private (double Dx, double Dy) DynamicScreenDeltaToDesign(int dx, int dy)
    {
        var (fx, fy, _, _) = DynamicTransform();
        return (dx / Math.Max(0.0001, fx), dy / Math.Max(0.0001, fy));
    }

    private void RefreshDynamicRender(string? previewDynamicJson = null)
    {
        var dynJson = previewDynamicJson ?? _dynamicJson;
        if (!HasDynamic || string.IsNullOrEmpty(dynJson)) return;
        var (canvasW, canvasH) = DynamicBaseSize();

        // The tab shows the full logical canvas at 1:1. Ghost layers reuse the
        // real project, so the main canvas appears exactly where it deploys,
        // while the active page is drawn opaque on top. The DYNAMIC widget is
        // skipped by the renderer, so its content is never drawn twice.
        if (_dynamicBuffer is null || _dynamicBuffer.Length != canvasW * canvasH * 4)
            _dynamicBuffer = new byte[canvasW * canvasH * 4];
        var layers = DynamicGhostLayersJson();
        var hasPlaceholders = _projectJson.Contains("\"{")
            || dynJson.Contains("\"{");
        var ok = hasPlaceholders
            ? RustNative.RenderBgraSensorsDynamicEdit(
                _projectJson, dynJson, _dynamicPage, layers, _assetsDir,
                _dynamicBuffer, out var error)
            : RustNative.RenderBgraDynamicEdit(
                _projectJson, dynJson, _dynamicPage, layers, _assetsDir,
                _dynamicBuffer, out error);
        if (!ok)
        {
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            return;
        }

        if (_dynamicBitmap is null
            || _dynamicBitmap.PixelWidth != canvasW
            || _dynamicBitmap.PixelHeight != canvasH)
        {
            _dynamicBitmap = new WriteableBitmap(canvasW, canvasH);
            DynamicRenderImage.Source = _dynamicBitmap;
        }
        using var stream = _dynamicBitmap.PixelBuffer.AsStream();
        stream.Seek(0, SeekOrigin.Begin);
        stream.Write(_dynamicBuffer, 0, canvasW * canvasH * 4);
        _dynamicBitmap.Invalidate();
    }

    /// <summary>Layer toggles for the DYNAMIC tab preview, 25% ghosts.</summary>
    private string DynamicGhostLayersJson()
    {
        var pages = string.Join(",", _ghostPages.Select(flag => flag ? "true" : "false"));
        return $"{{\"main\":{(_ghostMainCanvas ? "true" : "false")}," +
            $"\"pages\":[{pages}],\"opacity\":25}}";
    }

    /// <summary>Rebuilds the Layers-style ghost list, eye state included.</summary>
    private void RefreshDynamicGhosts()
    {
        if (DynamicGhostList is null) return;
        var rows = new List<DynamicGhostRow>
        {
            new()
            {
                Kind = "main",
                Title = LocalizationService.Get("DynamicGhostMainCanvas"),
                Glyph = "\uE7F4",
                Subtitle = _ghostMainCanvas
                    ? LocalizationService.Get("DynamicGhostLayer")
                    : LocalizationService.Get("DynamicGhostHidden"),
                EyeGlyph = _ghostMainCanvas ? "\uE7B3" : "\uED1A",
                EyeText = LocalizationService.Get(
                    _ghostMainCanvas ? "DynamicGhostHide" : "DynamicGhostShow"),
            },
        };
        for (var page = 0; page < 3; page++)
        {
            var active = page == _dynamicPage;
            var visible = _ghostPages[page];
            rows.Add(new DynamicGhostRow
            {
                Kind = $"page{page}",
                Title = LocalizationService.Format("DynamicGhostPageTitle", page + 1),
                Glyph = "\uE8A5",
                Subtitle = !visible
                    ? LocalizationService.Get("DynamicGhostHidden")
                    : active
                        ? LocalizationService.Get("DynamicGhostActive")
                        : LocalizationService.Get("DynamicGhostLayer"),
                EyeGlyph = visible ? "\uE7B3" : "\uED1A",
                EyeText = LocalizationService.Get(
                    visible ? "DynamicGhostHide" : "DynamicGhostShow"),
            });
        }
        DynamicGhostList.ItemsSource = rows;
    }

    private void DynamicGhostEye_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || sender is not Button { Tag: string tag }) return;
        if (tag == "main")
        {
            _ghostMainCanvas = !_ghostMainCanvas;
        }
        else if (tag.StartsWith("page", StringComparison.Ordinal)
            && int.TryParse(tag[4..], out var page)
            && page >= 0 && page < 3)
        {
            _ghostPages[page] = !_ghostPages[page];
        }
        else
        {
            return;
        }
        RefreshDynamicGhosts();
        RefreshDynamicRender();
    }

    private (int Width, int Height) DynamicBaseSize()
        => ProjectIsLandscape() ? (480, 320) : (320, 480);

    private JsonElement? FindDynamicSelected()
    {
        using var document = JsonDocument.Parse(_dynamicJson);
        if (!document.RootElement.TryGetProperty("pages", out var pages)
            || pages.ValueKind != JsonValueKind.Array
            || _dynamicPage < 0 || _dynamicPage >= pages.GetArrayLength()) return null;
        var page = pages[_dynamicPage];
        if (!page.TryGetProperty("elements", out var elements)) return null;
        foreach (var element in elements.EnumerateArray())
            if (element.TryGetProperty("id", out var id)
                && id.ValueKind == JsonValueKind.String
                && id.GetString() == _selectedDynamicId)
                return element.Clone();
        return null;
    }

    private static string DynamicRowSubtitle(JsonElement element)
    {
        int Number(string name) => element.TryGetProperty(name, out var value)
            && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : 0;
        return $"{Number("x")}, {Number("y")} - {Number("w")}x{Number("h")}";
    }

    private void RefreshDynamicList()
    {
        _refreshingDynamicList = true;
        try
        {
            _dynamicRows.Clear();
            using var document = JsonDocument.Parse(_dynamicJson);
            if (document.RootElement.TryGetProperty("pages", out var pages)
                && pages.ValueKind == JsonValueKind.Array
                && _dynamicPage >= 0 && _dynamicPage < pages.GetArrayLength())
            {
                var page = pages[_dynamicPage];
                if (page.TryGetProperty("elements", out var elements)
                    && elements.ValueKind == JsonValueKind.Array)
                {
                    var count = elements.GetArrayLength();
                    for (var index = 0; index < count; index++)
                    {
                        var element = elements[index];
                        var id = element.TryGetProperty("id", out var idValue)
                            && idValue.ValueKind == JsonValueKind.String
                                ? idValue.GetString() ?? "" : "";
                        var kind = element.TryGetProperty("type", out var kindValue)
                            && kindValue.ValueKind == JsonValueKind.String
                                ? kindValue.GetString() ?? "" : "";
                        _dynamicRows.Add(new DynamicElementRow
                        {
                            Id = id,
                            Title = DynamicKindTitle(kind),
                            Subtitle = DynamicRowSubtitle(element),
                            CanMoveUp = index > 0,
                            CanMoveDown = index < count - 1,
                            MoveUpText = LocalizationService.Get("MoveUp"),
                            MoveDownText = LocalizationService.Get("MoveDown"),
                            RemoveText = LocalizationService.Get("Remove"),
                        });
                    }
                }
            }
            DynamicElementsList.ItemsSource = _dynamicRows.ToList();
            DynamicElementsList.SelectedItem = _dynamicRows.FirstOrDefault(
                row => row.Id == _selectedDynamicId);
            DynamicEmptyText.Visibility = _dynamicRows.Count == 0
                ? Visibility.Visible : Visibility.Collapsed;
        }
        finally { _refreshingDynamicList = false; }
    }

    private void DynamicElementList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _refreshingDynamicList) return;
        if (e.AddedItems.FirstOrDefault() is not DynamicElementRow row) return;
        _selectedDynamicId = row.Id;
        _dynamicScaleModeId = null;
        RefreshDynamicInspector();
    }

    private void RefreshDynamicInspector(bool rebuildList = true)
    {
        if (rebuildList) RefreshDynamicList();
        var element = FindDynamicSelected();
        var hasSelection = element is not null;
        var kind = hasSelection
            && element!.Value.TryGetProperty("type", out var kindValue)
            && kindValue.ValueKind == JsonValueKind.String
                ? kindValue.GetString() ?? "" : "";
        var isImage = kind == "image";
        var isChart = kind == "linegraph";
        var isNotifications = kind == "notifications";
        var isLive = kind == "is-live";
        var isStreamer = isNotifications || isLive;
        var isText = hasSelection && !isImage && !isChart && !isStreamer;
        DynamicInspectorTitle.Text = hasSelection
            ? DynamicKindTitle(kind)
            : LocalizationService.Get("NoSelection");
        DynamicNoSelectionText.Visibility = hasSelection ? Visibility.Collapsed : Visibility.Visible;
        DynamicTextSettingsPanel.Visibility = isText ? Visibility.Visible : Visibility.Collapsed;
        DynamicImageSettingsPanel.Visibility = isImage ? Visibility.Visible : Visibility.Collapsed;
        DynamicChartSettingsPanel.Visibility = isChart ? Visibility.Visible : Visibility.Collapsed;
        DynamicStreamerSettings.Visibility = isStreamer ? Visibility.Visible : Visibility.Collapsed;
        DynamicCommonPanel.Visibility = hasSelection ? Visibility.Visible : Visibility.Collapsed;
        DynamicCenterPanel.Visibility = hasSelection ? Visibility.Visible : Visibility.Collapsed;
        RefreshDynamicFrames();
        RefreshDynamicHitTargets();
        if (!hasSelection) return;

        var data = element!.Value;
        if (!rebuildList)
        {
            // Position and size edits update one row instead of recreating the
            // ListView, which would drop frames while a slider is dragged.
            var row = _dynamicRows.FirstOrDefault(item => item.Id == _selectedDynamicId);
            if (row is not null) row.Subtitle = DynamicRowSubtitle(data);
        }
        _loadingDynamic = true;
        try
        {
            if (isStreamer) DynamicStreamerSettings.Load(data, isNotifications);
            var props = data.TryGetProperty("props", out var p) ? p : default;
            if (isText)
            {
                DynamicTextInput.IsEnabled = kind == "text";
                DynamicTextInput.Text = props.ValueKind == JsonValueKind.Object
                    && props.TryGetProperty("text", out var text)
                    && text.ValueKind == JsonValueKind.String
                        ? text.GetString() ?? "" : kind == "text" ? "" : DynamicPlaceholder(kind);
                var size = props.ValueKind == JsonValueKind.Object
                    && props.TryGetProperty("size", out var sizeValue)
                    && sizeValue.ValueKind == JsonValueKind.Number ? sizeValue.GetInt32() : 16;
                DynamicSizeValue.Text = size.ToString(CultureInfo.InvariantCulture);
                DynamicSizeSlider.Value = Math.Clamp(size, 8, 160);
                var colour = props.ValueKind == JsonValueKind.Object
                    && props.TryGetProperty("color", out var color)
                    && color.ValueKind == JsonValueKind.String
                        ? color.GetString() ?? "#FFFFFF" : "#FFFFFF";
                DynamicColorValue.Text = colour.ToUpperInvariant();
                DynamicColorSwatch.Background = new SolidColorBrush(ParseColor(colour, 255));
            }
            else if (isImage)
            {
                if (DynamicImageFileCombo.ItemsSource is null) LoadImages();
                var path = ElementProp(data, "path", "");
                if (!string.Equals(DynamicImageFileCombo.SelectedItem as string, path,
                        StringComparison.Ordinal))
                    DynamicImageFileCombo.SelectedItem = path;
                DynamicImageFitStretch.IsChecked =
                    ElementProp(data, "fit", "contain") == "stretch";
                DynamicImageFitContain.IsChecked = !DynamicImageFitStretch.IsChecked;
                var alpha = (int)Math.Clamp(ElementNumber(data, "alpha", 255), 0, 255);
                DynamicImageAlphaSlider.Value = alpha;
                DynamicImageAlphaValue.Text = alpha.ToString(CultureInfo.InvariantCulture);
            }
            else if (isChart)
            {
                if (DynamicChartSensorCombo.ItemsSource is null)
                {
                    LoadChartSensors();
                    DynamicChartSensorCombo.ItemsSource = _chartSensors;
                }
                var bind = ElementProp(data, "bind", "cpu.usage");
                if (DynamicChartSensorCombo.SelectedItem is not ChartSensorChoice selected
                    || !string.Equals(selected.Id, bind, StringComparison.Ordinal))
                    DynamicChartSensorCombo.SelectedItem = _chartSensors.FirstOrDefault(
                        choice => string.Equals(choice.Id, bind, StringComparison.Ordinal));
                DynamicChartShowXCheck.IsChecked = ElementBool(data, "showXAxis", true);
                DynamicChartShowYCheck.IsChecked = ElementBool(data, "showYAxis", true);
                DynamicChartAxisWidthSlider.Value = Math.Clamp(
                    ElementNumber(data, "axisWidth", 1), 1, 8);
                DynamicChartLineWidthSlider.Value = Math.Clamp(
                    ElementNumber(data, "lineWidth", 2), 1, 8);
                DynamicChartAxisWidthValue.Text = Math.Round(DynamicChartAxisWidthSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
                DynamicChartLineWidthValue.Text = Math.Round(DynamicChartLineWidthSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
                ShowSwatch(DynamicChartAxisColorSwatch, DynamicChartAxisColorValue,
                    ElementProp(data, "axisColor", "#00FF9C"),
                    (int)Math.Clamp(ElementNumber(data, "axisAlpha", 255), 0, 255));
                ShowSwatch(DynamicChartLineColorSwatch, DynamicChartLineColorValue,
                    ElementProp(data, "lineColor", "#00FF9C"),
                    (int)Math.Clamp(ElementNumber(data, "lineAlpha", 255), 0, 255));
                var min = ElementNumber(data, "min", 0.0);
                DynamicChartMinValue.Text = min.ToString("0.##", CultureInfo.InvariantCulture);
                DynamicChartMaxValue.Text = props.ValueKind == JsonValueKind.Object
                    && props.TryGetProperty("max", out var max)
                    && max.ValueKind == JsonValueKind.Number
                        ? max.GetDouble().ToString("0.##", CultureInfo.InvariantCulture)
                        : "";
            }

            var x = data.TryGetProperty("x", out var xv) && xv.ValueKind == JsonValueKind.Number ? xv.GetInt32() : 0;
            var y = data.TryGetProperty("y", out var yv) && yv.ValueKind == JsonValueKind.Number ? yv.GetInt32() : 0;
            var w = data.TryGetProperty("w", out var wv) && wv.ValueKind == JsonValueKind.Number ? wv.GetInt32() : 96;
            var h = data.TryGetProperty("h", out var hv) && hv.ValueKind == JsonValueKind.Number ? hv.GetInt32() : 20;
            DynamicXValue.Text = x.ToString(CultureInfo.InvariantCulture);
            DynamicYValue.Text = y.ToString(CultureInfo.InvariantCulture);
            DynamicXSlider.Value = Math.Clamp(x, 0, (int)DynamicXSlider.Maximum);
            DynamicYSlider.Value = Math.Clamp(y, 0, (int)DynamicYSlider.Maximum);
            DynamicWValue.Text = w.ToString(CultureInfo.InvariantCulture);
            DynamicHValue.Text = h.ToString(CultureInfo.InvariantCulture);
            DynamicWSlider.Value = Math.Clamp(w, 8, (int)DynamicWSlider.Maximum);
            DynamicHSlider.Value = Math.Clamp(h, 8, (int)DynamicHSlider.Maximum);
        }
        finally { _loadingDynamic = false; }
    }

    private void BuildDynamicFlyout()
    {
        _dynamicGroups.Clear();
        DynamicFlyoutGroups.Children.Clear();
        var catalog = RustNative.DynamicKindsList(out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        if (catalog.Count == 0) return;

        var template = (DataTemplate?)DynamicFlyoutRoot.Resources["DynamicFlyoutItemTemplate"];
        foreach (var category in catalog.Select(widget => widget.Category).Distinct())
        {
            var items = catalog.Where(widget => widget.Category == category)
                .Select(widget => new WidgetCatalogItem
                {
                    Kind = widget.Kind,
                    Title = LocalizationService.Get("Widget" + CatalogKey(widget.Kind) + "Title"),
                    Description = LocalizationService.Get(
                        "Widget" + CatalogKey(widget.Kind) + "Desc"),
                }).ToList();
            var group = new WidgetCatalogGroup
            {
                Title = LocalizationService.Get("WidgetCategory" + CatalogKey(category)),
                Items = items,
            };
            var list = new ListView
            {
                SelectionMode = ListViewSelectionMode.Single,
                Padding = new Thickness(0),
                ItemTemplate = template,
                ItemsSource = items,
            };
            list.SelectionChanged += DynamicFlyoutList_SelectionChanged;
            ScrollViewer.SetVerticalScrollBarVisibility(list, ScrollBarVisibility.Disabled);
            group.FlyoutList = list;
            group.FlyoutExpander = new Expander
            {
                Header = new TextBlock
                {
                    Text = group.Title, FontSize = 13, FontWeight = FontWeights.SemiBold,
                },
                Content = list,
                IsExpanded = category == "text",
                HorizontalAlignment = HorizontalAlignment.Stretch,
            };
            _dynamicGroups.Add(group);
            DynamicFlyoutGroups.Children.Add(group.FlyoutExpander);
        }
    }

    private void FilterDynamicCatalog(string query)
    {
        var text = query.Trim();
        var total = 0;
        foreach (var group in _dynamicGroups)
        {
            var matches = group.Items.Where(item => text.Length == 0
                || item.Title.Contains(text, StringComparison.OrdinalIgnoreCase)
                || item.Description.Contains(text, StringComparison.OrdinalIgnoreCase)
                || item.Kind.Contains(text, StringComparison.OrdinalIgnoreCase)
                || group.Title.Contains(text, StringComparison.OrdinalIgnoreCase)).ToList();
            total += matches.Count;
            if (group.FlyoutList is not null) group.FlyoutList.ItemsSource = matches;
            if (group.FlyoutExpander is not null)
                group.FlyoutExpander.Visibility = matches.Count == 0
                    ? Visibility.Collapsed : Visibility.Visible;
        }
        DynamicFlyoutEmpty.Visibility = total == 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void DynamicAddButton_Click(object sender, RoutedEventArgs e)
    {
        BuildDynamicFlyout();
        DynamicWidgetSearchBox.Text = "";
        FilterDynamicCatalog("");
    }

    private void DynamicWidgetSearch_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!_initialized) return;
        FilterDynamicCatalog(DynamicWidgetSearchBox.Text);
    }

    private void DynamicFlyoutList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || e.AddedItems.FirstOrDefault() is not WidgetCatalogItem item) return;
        if (sender is ListView list) list.SelectedItem = null;
        DynamicAddInnerElement(item.Kind);
        DynamicAddFlyout.Hide();
    }

    private void DynamicAddInnerElement(string kind)
    {
        var added = RustNative.DynamicAddElement(_dynamicJson, kind, _dynamicPage, out var error);
        if (added is null)
        {
            ShowStatus(error ?? "Cannot add the element.", InfoBarSeverity.Error);
            return;
        }
        _selectedDynamicId = added.Value.Id;
        _dynamicScaleModeId = null;
        ApplyDynamicJson(added.Value.Json);
    }

    /// <summary>Blue outline for the selected inner element; red with corner
    /// handles in scale mode. These are the same gestures as the main canvas.</summary>
    private void RefreshDynamicFrames()
    {
        if (_dynamicDrag is not null) return;
        var row = _selectedDynamicId is null
            ? null : _dynamicRows.FirstOrDefault(item => item.Id == _selectedDynamicId);
        var element = row is null || !HasDynamic ? null : FindDynamicSelected();
        if (row is null || element is null)
        {
            ClearDynamicFrames();
            return;
        }
        var data = element.Value;
        var x = data.TryGetProperty("x", out var xv) && xv.ValueKind == JsonValueKind.Number ? xv.GetInt32() : 0;
        var y = data.TryGetProperty("y", out var yv) && yv.ValueKind == JsonValueKind.Number ? yv.GetInt32() : 0;
        var w = data.TryGetProperty("w", out var wv) && wv.ValueKind == JsonValueKind.Number ? wv.GetInt32() : 96;
        var h = data.TryGetProperty("h", out var hv) && hv.ValueKind == JsonValueKind.Number ? hv.GetInt32() : 20;
        var scaling = _dynamicScaleModeId == row.Id;
        var (frameX, frameY, frameW, frameH) = DynamicDesignToScreen(x, y, w, h);
        if (_dynamicDragFrame is not null && _dynamicFrameId == row.Id
            && _dynamicFrameScaling == scaling)
        {
            // Same selection: move the existing outline instead of rebuilding
            // it, so dragging a slider stays at full frame rate.
            PositionDynamicFrame(frameX, frameY, frameW, frameH);
            return;
        }

        ClearDynamicFrames();
        var brush = new SolidColorBrush(scaling
            ? Color.FromArgb(255, 255, 59, 48)
            : Color.FromArgb(255, 96, 205, 255));
        var frame = new Border
        {
            Width = Math.Max(1, frameW),
            Height = Math.Max(1, frameH),
            Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
            BorderBrush = brush,
            BorderThickness = new Thickness(2),
            Tag = row.Id,
        };
        Canvas.SetLeft(frame, frameX);
        Canvas.SetTop(frame, frameY);
        Canvas.SetZIndex(frame, 1);
        frame.PointerPressed += DynamicOutline_PointerPressed;
        DynamicOutlineCanvas.Children.Add(frame);
        _dynamicDragFrame = frame;

        foreach (var name in scaling
                     ? new[] { "nw", "ne", "sw", "se" }
                     : new[] { "nw", "n", "ne", "e", "se", "s", "sw", "w" })
        {
            var handle = new Border
            {
                Name = name,
                Width = 10,
                Height = 10,
                Tag = row.Id,
                Background = brush,
                BorderBrush = new SolidColorBrush(Color.FromArgb(255, 32, 32, 40)),
                BorderThickness = new Thickness(1),
            };
            Canvas.SetLeft(handle, frameX + (name.Contains('w') ? -5
                : name.Contains('e') ? frameW - 5 : frameW / 2.0 - 5));
            Canvas.SetTop(handle, frameY + (name.Contains('n') ? -5
                : name.Contains('s') ? frameH - 5 : frameH / 2.0 - 5));
            Canvas.SetZIndex(handle, 2);
            handle.PointerPressed += DynamicOutline_PointerPressed;
            DynamicOutlineCanvas.Children.Add(handle);
            _dynamicHandles.Add(handle);
        }
        _dynamicFrameId = row.Id;
        _dynamicFrameScaling = scaling;
    }

    private void ClearDynamicFrames()
    {
        DynamicOutlineCanvas.Children.Clear();
        _dynamicGuides.Clear();
        _dynamicDragFrame = null;
        _dynamicHandles.Clear();
        _dynamicFrameId = null;
        _dynamicFrameScaling = false;
    }

    /// <summary>Moves the existing outline frame and its handles.</summary>
    private void PositionDynamicFrame(double x, double y, double w, double h)
    {
        if (_dynamicDragFrame is not null)
        {
            _dynamicDragFrame.Width = Math.Max(1, w);
            _dynamicDragFrame.Height = Math.Max(1, h);
            Canvas.SetLeft(_dynamicDragFrame, x);
            Canvas.SetTop(_dynamicDragFrame, y);
        }
        foreach (var handle in _dynamicHandles)
        {
            var left = x + (handle.Name.Contains('w') ? -5
                : handle.Name.Contains('e') ? w - 5 : w / 2.0 - 5);
            var top = y + (handle.Name.Contains('n') ? -5
                : handle.Name.Contains('s') ? h - 5 : h / 2.0 - 5);
            Canvas.SetLeft(handle, left);
            Canvas.SetTop(handle, top);
        }
    }

    private void RefreshDynamicHitTargets()
    {
        using var document = JsonDocument.Parse(_dynamicJson);
        if (!document.RootElement.TryGetProperty("pages", out var pages)
            || pages.ValueKind != JsonValueKind.Array
            || _dynamicPage < 0 || _dynamicPage >= pages.GetArrayLength()
            || !pages[_dynamicPage].TryGetProperty("elements", out var elements)
            || elements.ValueKind != JsonValueKind.Array)
        {
            ClearDynamicHitTargets();
            return;
        }
        var live = new HashSet<string>();
        foreach (var element in elements.EnumerateArray())
        {
            var id = element.TryGetProperty("id", out var idValue)
                && idValue.ValueKind == JsonValueKind.String ? idValue.GetString() ?? "" : "";
            if (id.Length == 0) continue;
            live.Add(id);
            int Number(string name) => element.TryGetProperty(name, out var value)
                && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : 0;
            var (targetX, targetY, targetW, targetH) = DynamicDesignToScreen(
                Number("x"), Number("y"), Math.Max(1, Number("w")), Math.Max(1, Number("h")));
            if (!_dynamicHitTargets.TryGetValue(id, out var target))
            {
                target = new Border
                {
                    Background = new SolidColorBrush(Color.FromArgb(0, 0, 0, 0)),
                    Tag = id,
                };
                target.PointerPressed += DynamicHitCanvas_PointerPressed;
                _dynamicHitTargets[id] = target;
                DynamicHitCanvas.Children.Add(target);
            }
            // Reuse the border so a slider tick does not rebuild the canvas.
            target.Width = Math.Max(1, targetW);
            target.Height = Math.Max(1, targetH);
            Canvas.SetLeft(target, targetX);
            Canvas.SetTop(target, targetY);
        }
        foreach (var id in _dynamicHitTargets.Keys.Where(id => !live.Contains(id)).ToList())
        {
            DynamicHitCanvas.Children.Remove(_dynamicHitTargets[id]);
            _dynamicHitTargets.Remove(id);
        }
    }

    private void ClearDynamicHitTargets()
    {
        DynamicHitCanvas.Children.Clear();
        _dynamicHitTargets.Clear();
    }

    private void DynamicHitCanvas_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || sender is not FrameworkElement { Tag: string id }) return;
        // Single press+drag immediately selects and begins moving the element.
        DynamicOutline_PointerPressed(sender, e);
    }

    private void SelectDynamicElement(string id)
    {
        _selectedDynamicId = id;
        _dynamicScaleModeId = null;
        _refreshingDynamicList = true;
        try
        {
            DynamicElementsList.SelectedItem = _dynamicRows.FirstOrDefault(row => row.Id == id);
        }
        finally { _refreshingDynamicList = false; }
        RefreshDynamicInspector();
    }

    private void ClearDynamicSelection()
    {
        if (_selectedDynamicId is null) return;
        _selectedDynamicId = null;
        _dynamicScaleModeId = null;
        _refreshingDynamicList = true;
        try { DynamicElementsList.SelectedItem = null; }
        finally { _refreshingDynamicList = false; }
        RefreshDynamicInspector();
    }

    private void DynamicCanvas_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || e.Handled) return;
        ClearDynamicSelection();
    }

    private void DynamicCanvas_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (!_initialized) return;
        ClearDynamicSelection();
    }

    private void DynamicCanvas_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!_initialized || _selectedDynamicId is null
            || e.Key != Windows.System.VirtualKey.Delete) return;
        e.Handled = true;
        RemoveDynamicElement(_selectedDynamicId);
    }

    private void ClearDynamicGuides()
    {
        foreach (var line in _dynamicGuides) DynamicOutlineCanvas.Children.Remove(line);
        _dynamicGuides.Clear();
    }

    private void UpdateDynamicGuides(int? guideX, int? guideY)
    {
        ClearDynamicGuides();
        var brush = new SolidColorBrush(Color.FromArgb(255, 255, 59, 48));
        if (guideX is int vertical)
        {
            var (screenX, _, _, _) = DynamicDesignToScreen(vertical, 0, 0, 0);
            var line = new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = screenX, Y1 = 0, X2 = screenX, Y2 = DynamicCanvas.Height,
                Stroke = brush, StrokeThickness = 1,
                StrokeDashArray = new DoubleCollection { 4, 3 },
            };
            Canvas.SetZIndex(line, 0);
            DynamicOutlineCanvas.Children.Add(line);
            _dynamicGuides.Add(line);
        }
        if (guideY is int horizontal)
        {
            var (_, screenY, _, _) = DynamicDesignToScreen(0, horizontal, 0, 0);
            var line = new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = 0, Y1 = screenY, X2 = DynamicCanvas.Width, Y2 = screenY,
                Stroke = brush, StrokeThickness = 1,
                StrokeDashArray = new DoubleCollection { 4, 3 },
            };
            Canvas.SetZIndex(line, 0);
            DynamicOutlineCanvas.Children.Add(line);
            _dynamicGuides.Add(line);
        }
    }

    private void DynamicOutline_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || sender is not FrameworkElement element
            || element.Tag is not string id) return;
        e.Handled = true;
        ClearDynamicGuides();
        SelectDynamicElement(id);
        var handle = element.Name is "nw" or "n" or "ne" or "e" or "se" or "s" or "sw" or "w"
            ? element.Name : "move";
        var now = Environment.TickCount64;
        if (_lastDynamicPressId == id && now - _lastDynamicPressAt < 450)
        {
            _lastDynamicPressAt = 0;
            _dynamicScaleModeId = _dynamicScaleModeId == id ? null : id;
            RefreshDynamicFrames();
            ShowStatus(LocalizationService.Get(_dynamicScaleModeId is null
                ? "ScaleModeOff" : "ScaleModeOn"));
            return;
        }
        _lastDynamicPressId = id;
        _lastDynamicPressAt = now;
        var data = FindDynamicSelected();
        if (data is null) return;
        var value = data.Value;
        int Number(string name, int fallback) => value.TryGetProperty(name, out var number)
            && number.ValueKind == JsonValueKind.Number ? number.GetInt32() : fallback;
        var props = value.TryGetProperty("props", out var p) ? p : default;
        var size = props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty("size", out var sizeValue)
            && sizeValue.ValueKind == JsonValueKind.Number ? sizeValue.GetInt32() : 16;
        // Gather every snap target once; pointer moves reuse the cached lists.
        var candidates = DynamicAlignCandidates(id);
        _dynamicDrag = new DynamicDragState
        {
            Id = id,
            Handle = handle,
            StartPointer = e.GetCurrentPoint(DynamicOutlineCanvas).Position,
            StartX = Number("x", 0),
            StartY = Number("y", 0),
            StartW = Math.Max(1, Number("w", 96)),
            StartH = Math.Max(1, Number("h", 20)),
            StartSize = size,
            ScaleMode = _dynamicScaleModeId == id,
            X = Number("x", 0),
            Y = Number("y", 0),
            W = Math.Max(1, Number("w", 96)),
            H = Math.Max(1, Number("h", 20)),
            Size = size,
            AlignX = candidates.X,
            AlignY = candidates.Y,
        };
        DynamicOutlineCanvas.CapturePointer(e.Pointer);
    }

    private string? _lastDynamicPressId;
    private long _lastDynamicPressAt;

    /// <summary>
    /// Snap targets for the DYNAMIC artboard: canvas edges and centre, the main
    /// canvas ghost (without the DYNAMIC widget) and every page whose eye is on.
    /// Hidden layers never attract the dragged element.
    /// </summary>
    private (List<int> X, List<int> Y) DynamicAlignCandidates(string draggedId)
    {
        var (canvasWidth, canvasHeight) = DynamicBaseSize();
        var alignX = new List<int> { 0, canvasWidth / 2, canvasWidth };
        var alignY = new List<int> { 0, canvasHeight / 2, canvasHeight };

        if (_ghostMainCanvas)
        {
            using var project = JsonDocument.Parse(_projectJson);
            if (project.RootElement.TryGetProperty("elements", out var elements)
                && elements.ValueKind == JsonValueKind.Array)
            {
                foreach (var element in elements.EnumerateArray())
                {
                    var type = element.TryGetProperty("type", out var typeValue)
                        && typeValue.ValueKind == JsonValueKind.String
                            ? typeValue.GetString() ?? "" : "";
                    if (type == "dynamic") continue;
                    if (element.TryGetProperty("visible", out var visible)
                        && visible.ValueKind == JsonValueKind.False) continue;
                    AddDynamicCandidate(alignX, alignY, element);
                }
            }
        }

        using var document = JsonDocument.Parse(_dynamicJson);
        if (document.RootElement.TryGetProperty("pages", out var pages)
            && pages.ValueKind == JsonValueKind.Array)
        {
            var count = Math.Min(3, pages.GetArrayLength());
            for (var index = 0; index < count; index++)
            {
                if (!_ghostPages[index]) continue;
                if (!pages[index].TryGetProperty("elements", out var elements)
                    || elements.ValueKind != JsonValueKind.Array) continue;
                foreach (var element in elements.EnumerateArray())
                {
                    var id = element.TryGetProperty("id", out var idValue)
                        && idValue.ValueKind == JsonValueKind.String
                            ? idValue.GetString() ?? "" : "";
                    if (index == _dynamicPage && id == draggedId) continue;
                    AddDynamicCandidate(alignX, alignY, element);
                }
            }
        }
        return (alignX, alignY);
    }

    private static void AddDynamicCandidate(
        List<int> alignX, List<int> alignY, JsonElement element)
    {
        int Number(string name, int fallback) => element.TryGetProperty(name, out var value)
            && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : fallback;
        var x = Number("x", 0);
        var y = Number("y", 0);
        var w = Math.Max(0, Number("w", 0));
        var h = Math.Max(0, Number("h", 0));
        alignX.Add(x);
        alignX.Add(x + w / 2);
        alignX.Add(x + w);
        alignY.Add(y);
        alignY.Add(y + h / 2);
        alignY.Add(y + h);
    }

    private bool DynamicGeometryFromRust(string handle, int dx, int dy,
        out int x, out int y, out int w, out int h, out double size,
        out int? guideX, out int? guideY)
    {
        x = y = 0;
        w = h = 1;
        size = 16;
        guideX = guideY = null;
        var (canvasWidth, canvasHeight) = DynamicBaseSize();
        var (designDx, designDy) = DynamicScreenDeltaToDesign(dx, dy);
        dx = (int)Math.Round(designDx);
        dy = (int)Math.Round(designDy);
        var alignX = _dynamicDrag?.AlignX
            ?? new List<int> { 0, canvasWidth / 2, canvasWidth };
        var alignY = _dynamicDrag?.AlignY
            ?? new List<int> { 0, canvasHeight / 2, canvasHeight };
        var input = new
        {
            x = _dynamicDrag!.StartX,
            y = _dynamicDrag.StartY,
            w = (uint)Math.Max(1, _dynamicDrag.StartW),
            h = (uint)Math.Max(1, _dynamicDrag.StartH),
            dx,
            dy,
            handle,
            grid = GridStep,
            canvas_w = canvasWidth,
            canvas_h = canvasHeight,
            min_w = 8u,
            min_h = 8u,
            snap = DynamicGridToggle.IsChecked == true,
            text_size = (uint)Math.Clamp((int)Math.Round(_dynamicDrag.StartSize), 8, 160),
            auto_scale = false,
            align_x = alignX,
            align_y = alignY,
            clamp_to_canvas = !_dynamicDrag.ScaleMode && _dynamicDrag.Handle != "move",
        };
        var raw = RustNative.FrameGeometry(JsonSerializer.Serialize(input), out _);
        if (raw is null) return false;
        using var document = JsonDocument.Parse(raw);
        var root = document.RootElement;
        x = root.GetProperty("x").GetInt32();
        y = root.GetProperty("y").GetInt32();
        w = (int)root.GetProperty("w").GetUInt32();
        h = (int)root.GetProperty("h").GetUInt32();
        size = root.GetProperty("textSize").GetUInt32();
        if (root.TryGetProperty("guideX", out var gx) && gx.ValueKind == JsonValueKind.Number)
            guideX = gx.GetInt32();
        if (root.TryGetProperty("guideY", out var gy) && gy.ValueKind == JsonValueKind.Number)
            guideY = gy.GetInt32();
        return true;
    }

    private void ApplyDynamicDragVisuals()
    {
        if (_dynamicDrag is null) return;
        var (screenX, screenY, screenW, screenH) = DynamicDesignToScreen(
            _dynamicDrag.X, _dynamicDrag.Y, _dynamicDrag.W, _dynamicDrag.H);
        PositionDynamicFrame(screenX, screenY, screenW, screenH);
        DynamicDragCoordsText.Text =
            $"X: {_dynamicDrag.X}  Y: {_dynamicDrag.Y}  ·  {_dynamicDrag.W}×{_dynamicDrag.H}";
        DynamicDragCoordsText.Visibility = Visibility.Visible;
    }

    private void DynamicOutline_PointerMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_dynamicDrag is null) return;
        var point = e.GetCurrentPoint(DynamicOutlineCanvas).Position;
        var dx = (int)Math.Round(point.X - _dynamicDrag.StartPointer.X);
        var dy = (int)Math.Round(point.Y - _dynamicDrag.StartPointer.Y);
        int x, y, w, h;
        double size;
        int? guideX = null;
        int? guideY = null;
        if (_dynamicDrag.Handle != "move" && _dynamicDrag.ScaleMode)
        {
            var handle = _dynamicDrag.Handle;
            var (designDx, designDy) = DynamicScreenDeltaToDesign(dx, dy);
            var sx = (_dynamicDrag.StartW + (handle.Contains('e') ? designDx : -designDx))
                / Math.Max(1, _dynamicDrag.StartW);
            var sy = (_dynamicDrag.StartH + (handle.Contains('s') ? designDy : -designDy))
                / Math.Max(1, _dynamicDrag.StartH);
            var factor = Math.Abs(designDx * _dynamicDrag.StartH) >= Math.Abs(designDy * _dynamicDrag.StartW)
                ? sx : sy;
            factor = Math.Max(0.05, factor);
            w = Math.Max(8, (int)Math.Round(_dynamicDrag.StartW * factor));
            h = Math.Max(8, (int)Math.Round(_dynamicDrag.StartH * factor));
            x = handle.Contains('w') ? _dynamicDrag.StartX + _dynamicDrag.StartW - w : _dynamicDrag.StartX;
            y = handle.Contains('n') ? _dynamicDrag.StartY + _dynamicDrag.StartH - h : _dynamicDrag.StartY;
            size = Math.Clamp(_dynamicDrag.StartSize * factor, 8, 160);
        }
        else if (!DynamicGeometryFromRust(_dynamicDrag.Handle, dx, dy, out x, out y, out w, out h,
                     out size, out guideX, out guideY)) return;
        UpdateDynamicGuides(guideX, guideY);
        _dynamicDrag.X = x;
        _dynamicDrag.Y = y;
        _dynamicDrag.W = w;
        _dynamicDrag.H = h;
        _dynamicDrag.Size = size;
        ApplyDynamicDragVisuals();
        ScheduleDynamicDragRender();
        e.Handled = true;
    }

    private void DynamicOutline_PointerReleased(object sender, PointerRoutedEventArgs e)
    {
        if (_dynamicDrag is null) return;
        var drag = _dynamicDrag;
        _dynamicDrag = null;
        DynamicDragCoordsText.Visibility = Visibility.Collapsed;
        ClearDynamicGuides();
        DynamicOutlineCanvas.ReleasePointerCapture(e.Pointer);
        if (drag.X == drag.StartX && drag.Y == drag.StartY
            && drag.W == drag.StartW && drag.H == drag.StartH
            && Math.Abs(drag.Size - drag.StartSize) < 0.01) return;
        var selectedKind = FindDynamicSelected() is { } sel
            && sel.TryGetProperty("kind", out var k) && k.ValueKind == JsonValueKind.String
                ? k.GetString() ?? "" : "";
        var patch = selectedKind is "image" or "linegraph" or "is-live"
            ? JsonSerializer.Serialize(new
            {
                x = drag.X,
                y = drag.Y,
                w = (uint)Math.Max(1, drag.W),
                h = (uint)Math.Max(1, drag.H),
            })
            : JsonSerializer.Serialize(new
            {
                x = drag.X,
                y = drag.Y,
                w = (uint)Math.Max(1, drag.W),
                h = (uint)Math.Max(1, drag.H),
                props = new { size = (int)Math.Clamp(Math.Round(drag.Size), 8, 160) },
            });
        var json = RustNative.DynamicSetElement(_dynamicJson, drag.Id, patch, out var error);
        if (json is null)
        {
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            return;
        }
        ApplyDynamicJson(json);
    }

    private void DynamicGridToggle_Click(object sender, RoutedEventArgs e)
    {
        DynamicGridCanvas.Children.Clear();
        var visible = DynamicGridToggle.IsChecked == true;
        DynamicGridCanvas.Visibility = visible ? Visibility.Visible : Visibility.Collapsed;
        if (!visible) return;
        var brush = new SolidColorBrush(Color.FromArgb(40, 255, 255, 255));
        var (baseWidth, baseHeight) = DynamicBaseSize();
        for (var x = 0; x <= baseWidth; x += GridStep)
        {
            var (screenX, _, _, _) = DynamicDesignToScreen(x, 0, 0, 0);
            DynamicGridCanvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = screenX, Y1 = 0, X2 = screenX, Y2 = DynamicCanvas.Height,
                Stroke = brush, StrokeThickness = 1,
            });
        }
        for (var y = 0; y <= baseHeight; y += GridStep)
        {
            var (_, screenY, _, _) = DynamicDesignToScreen(0, y, 0, 0);
            DynamicGridCanvas.Children.Add(new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = 0, Y1 = screenY, X2 = DynamicCanvas.Width, Y2 = screenY,
                Stroke = brush, StrokeThickness = 1,
            });
        }
    }

    private void DynamicMode_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _suppressDynamicMode
            || DynamicModeCombo.SelectedItem is not ComboBoxItem item
            || item.Tag is not string mode) return;
        var node = System.Text.Json.Nodes.JsonNode.Parse(_dynamicJson)?.AsObject();
        if (node is null) return;
        node["mode"] = mode;
        ApplyDynamicJson(node.ToJsonString());
    }

    private void DynamicSizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || sender is not Slider { Tag: string key }) return;
        var patch = key == "size"
            ? JsonSerializer.Serialize(new { props = new { size = (int)e.NewValue } })
            : JsonSerializer.Serialize(new Dictionary<string, object> { [key] = (int)e.NewValue });
        ApplyDynamicPatch(patch);
    }

    private void DynamicPositionSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || sender is not Slider { Tag: string key }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new Dictionary<string, object>
            { [key] = (int)e.NewValue }));
    }

    private void DynamicAlign_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || sender is not Button { Tag: string tag }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new { props = new { align = tag } }));
    }

    private void DynamicVAlign_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || sender is not Button { Tag: string tag }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new { props = new { valign = tag } }));
    }

    private void DynamicCenterCompletelyButton_Click(object sender, RoutedEventArgs e)
        => CenterDynamicWidget(horizontal: true, vertical: true);

    private void DynamicCenterHorizontallyButton_Click(object sender, RoutedEventArgs e)
        => CenterDynamicWidget(horizontal: true, vertical: false);

    private void DynamicCenterVerticallyButton_Click(object sender, RoutedEventArgs e)
        => CenterDynamicWidget(horizontal: false, vertical: true);

    /// <summary>Centres the selected inner element on the DYNAMIC artboard.</summary>
    private void CenterDynamicWidget(bool horizontal, bool vertical)
    {
        if (!_initialized || _selectedDynamicId is null) return;
        var element = FindDynamicSelected();
        if (element is null) return;
        var data = element.Value;
        int Number(string name, int fallback) => data.TryGetProperty(name, out var value)
            && value.ValueKind == JsonValueKind.Number ? value.GetInt32() : fallback;
        var (canvasWidth, canvasHeight) = DynamicBaseSize();
        var w = Math.Max(1, Number("w", 96));
        var h = Math.Max(1, Number("h", 20));
        var patch = new Dictionary<string, object>();
        if (horizontal)
        {
            var max = Math.Max(0, canvasWidth - w);
            patch["x"] = (int)Math.Clamp(Math.Round((canvasWidth - w) / 2.0), 0, max);
        }
        if (vertical)
        {
            var max = Math.Max(0, canvasHeight - h);
            patch["y"] = (int)Math.Clamp(Math.Round((canvasHeight - h) / 2.0), 0, max);
        }
        ApplyDynamicPatch(JsonSerializer.Serialize(patch));
    }

    private void DynamicLayerUp_Click(object sender, RoutedEventArgs e)
        => MoveDynamicLayer(sender, -1);

    private void DynamicLayerDown_Click(object sender, RoutedEventArgs e)
        => MoveDynamicLayer(sender, 1);

    private void MoveDynamicLayer(object sender, int delta)
    {
        if (!_initialized || sender is not Button { Tag: string id }) return;
        var json = RustNative.DynamicMoveElement(_dynamicJson, id, delta, out var error);
        if (json is null)
        {
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            return;
        }
        ApplyDynamicJson(json);
    }

    private void DynamicLayerRemove_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string id }) RemoveDynamicElement(id);
    }

    private void RemoveDynamicElement(string id)
    {
        var json = RustNative.DynamicRemoveElement(_dynamicJson, id, out var error);
        if (json is null)
        {
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            return;
        }
        if (_selectedDynamicId == id) _selectedDynamicId = null;
        _dynamicScaleModeId = null;
        ApplyDynamicJson(json);
    }

    private void DynamicPage_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || sender is not Button { Tag: string tag }
            || !int.TryParse(tag, out var page)) return;
        _dynamicPage = Math.Clamp(page, 0, 2);
        RustNative.DynamicSetPage(_dynamicPage, out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        RefreshDynamicGhosts();
        RefreshDynamicRender();
        RefreshDynamicInspector();
        RefreshDynamicStatus();
    }

    private void DynamicRemove_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _selectedDynamicId is null) return;
        RemoveDynamicElement(_selectedDynamicId);
    }

    private void DynamicText_Changed(object sender, TextChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null) return;
        var patch = JsonSerializer.Serialize(
            new { props = new Dictionary<string, object> { ["text"] = DynamicTextInput.Text ?? "" } });
        ApplyDynamicPatch(patch);
    }

    private void DynamicNumber_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        DynamicNumber_Commit(sender, new RoutedEventArgs());
        e.Handled = true;
    }

    private void DynamicNumber_Commit(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not TextBox box || box.Tag is not string key) return;
        if (!int.TryParse(box.Text.Trim(), out var value)) { RefreshDynamicInspector(); return; }
        var patch = key switch
        {
            "size" => JsonSerializer.Serialize(new { props = new { size = Math.Clamp(value, 1, 160) } }),
            "alpha" => JsonSerializer.Serialize(new { props = new { alpha = Math.Clamp(value, 0, 255) } }),
            "axisWidth" or "lineWidth" => JsonSerializer.Serialize(new
                { props = new Dictionary<string, object> { [key] = Math.Clamp(value, 1, 8) } }),
            "x" or "y" or "w" or "h" => JsonSerializer.Serialize(new Dictionary<string, object>
                { [key] = key is "w" or "h" ? Math.Max(1, value) : value }),
            _ => "{}",
        };
        if (patch != "{}") ApplyDynamicPatch(patch);
    }

    private void DynamicColor_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _selectedDynamicId is null) return;
        var element = FindDynamicSelected();
        if (element is null) return;
        var props = element.Value.GetProperty("props");
        var hex = props.TryGetProperty("color", out var color) && color.ValueKind == JsonValueKind.String
            ? color.GetString() ?? "#FFFFFF" : "#FFFFFF";
        var picker = new ColorPicker { Color = ParseColor(hex, 255) };
        picker.ColorChanged += (_, args) =>
        {
            if (_loadingDynamic || _selectedDynamicId is null) return;
            var chosen = args.NewColor;
            ApplyDynamicPatch(JsonSerializer.Serialize(new
            {
                props = new { color = $"#{chosen.R:X2}{chosen.G:X2}{chosen.B:X2}" }
            }));
        };
        new Flyout { Content = picker }.ShowAt(DynamicColorButton);
    }

    private void DynamicImageFileCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not ComboBox { SelectedItem: string file }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new { props = new { path = file } }));
    }

    private void DynamicImageFit_Checked(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not RadioButton { IsChecked: true, Tag: string fit }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new { props = new { fit } }));
    }

    private void DynamicImageAlphaSlider_ValueChanged(object sender,
        RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new
            { props = new { alpha = (int)Math.Round(e.NewValue) } }));
    }

    private void DynamicChartSensorCombo_SelectionChanged(object sender,
        SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not ComboBox { SelectedItem: ChartSensorChoice choice }) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new { props = new { bind = choice.Id } }));
    }

    private void DynamicChartAxisCheck_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not CheckBox check) return;
        var key = ReferenceEquals(check, DynamicChartShowXCheck) ? "showXAxis" : "showYAxis";
        var patch = JsonSerializer.Serialize(new
            { props = new Dictionary<string, object> { [key] = check.IsChecked == true } });
        ApplyDynamicPatch(patch);
    }

    private void DynamicChartWidthSlider_ValueChanged(object sender,
        RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null) return;
        var key = ReferenceEquals(sender, DynamicChartAxisWidthSlider) ? "axisWidth" : "lineWidth";
        var current = FindDynamicSelected();
        if (current is not null
            && Math.Abs(ElementNumber(current.Value, key, 0) - e.NewValue) < 0.01) return;
        ApplyDynamicPatch(JsonSerializer.Serialize(new
            { props = new Dictionary<string, object> { [key] = (int)Math.Round(e.NewValue) } }));
    }

    private void DynamicChartRange_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        DynamicChartRange_Commit(sender, new RoutedEventArgs());
        e.Handled = true;
    }

    /// <summary>Commits the chart Y range. An empty maximum restores auto scaling.</summary>
    private void DynamicChartRange_Commit(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingDynamic || _selectedDynamicId is null
            || sender is not TextBox box || box.Tag is not string key) return;
        object? value = null;
        if (double.TryParse(box.Text.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture,
                out var number))
            value = number;
        else if (key == "min")
            value = 0.0;
        else if (box.Text.Trim().Length > 0)
        {
            RefreshDynamicInspector();
            return;
        }
        ApplyDynamicPatch(JsonSerializer.Serialize(new
            { props = new Dictionary<string, object?> { [key] = value } }));
    }

    private void DynamicChartAxisColorButton_Click(object sender, RoutedEventArgs e)
        => ShowDynamicColorPicker(DynamicChartAxisColorButton, "axisColor", "axisAlpha");

    private void DynamicChartLineColorButton_Click(object sender, RoutedEventArgs e)
        => ShowDynamicColorPicker(DynamicChartLineColorButton, "lineColor", "lineAlpha");

    /// <summary>Chart colour picker for the DYNAMIC inspector (same UX as the editor).</summary>
    private void ShowDynamicColorPicker(Button anchor, string colorKey, string alphaKey)
    {
        if (!_initialized || _selectedDynamicId is null) return;
        var element = FindDynamicSelected();
        if (element is null) return;
        var hex = ElementProp(element.Value, colorKey, "#00FF9C");
        var alpha = (int)Math.Clamp(ElementNumber(element.Value, alphaKey, 255), 0, 255);
        var picker = new ColorPicker { Color = ParseColor(hex, alpha) };
        picker.ColorChanged += (_, args) =>
        {
            if (_loadingDynamic || _selectedDynamicId is null) return;
            var chosen = args.NewColor;
            var patch = JsonSerializer.Serialize(new
            {
                props = new Dictionary<string, object>
                {
                    [colorKey] = $"#{chosen.R:X2}{chosen.G:X2}{chosen.B:X2}",
                    [alphaKey] = chosen.A,
                },
            });
            ApplyDynamicPatch(patch);
        };
        new Flyout { Content = picker }.ShowAt(anchor);
    }

    private void ApplyDynamicPatch(string patch, bool rebuildList = false)
    {
        var json = RustNative.DynamicSetElement(_dynamicJson, _selectedDynamicId!, patch,
            out var error);
        if (json is null)
        {
            ShowStatus(error ?? "Cannot edit the element.", InfoBarSeverity.Error);
            return;
        }
        ApplyDynamicJson(json, rebuildList);
    }

    private void ApplyLayerProject(string? project, string? error, string success)
    {
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("LayerActionFailed",
                error ?? "unknown error"), InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
        ShowStatus(success);
    }

    /// <summary>
    /// Coalesces rapid geometry changes into at most one render per frame.
    /// The final change always renders because the timer runs on the UI thread.
    /// </summary>
    private void ScheduleRender(string? previewJson = null)
    {
        // The editor preview is only visible in the Editor view. Repainting it
        // while the DYNAMIC tab is open doubles the renderer cost per edit.
        if (_currentView != "editor") return;
        _pendingDragPreview = false;
        _pendingPreviewJson = previewJson;
        if (!_renderTimer.IsEnabled) _renderTimer.Start();
    }

    private void ScheduleDragRender()
    {
        if (_currentView != "editor") return;
        _pendingDragPreview = true;
        _pendingPreviewJson = null;
        if (!_renderTimer.IsEnabled) _renderTimer.Start();
    }

    /// <summary>
    /// Renders the exact frame the panel receives. Using the Rust renderer here
    /// (instead of WinUI TextBlock) guarantees identical alignment and metrics.
    /// </summary>
    private void RefreshRenderImage(string? previewJson = null)
    {
        var width = Math.Max(1, (int)EditorCanvas.Width);
        var height = Math.Max(1, (int)EditorCanvas.Height);
        if (_previewBitmap is null
            || _previewBitmap.PixelWidth != width
            || _previewBitmap.PixelHeight != height)
        {
            _previewBitmap = new WriteableBitmap(width, height);
            _previewBuffer = new byte[width * height * 4];
            EditorRenderImage.Source = _previewBitmap;
        }

        EditorRenderImage.Width = width;
        EditorRenderImage.Height = height;
        Canvas.SetLeft(EditorRenderImage, 0);
        Canvas.SetTop(EditorRenderImage, 0);

        var json = previewJson ?? _projectJson;
        bool rendered;
        string? error;
        if (HasDynamic)
            rendered = json.Contains("\"{") || _dynamicJson.Contains("\"{")
                ? RustNative.RenderBgraSensorsDynamic(
                    json, _dynamicJson, _dynamicPage, _assetsDir, _previewBuffer!, out error)
                : RustNative.RenderBgraDynamic(
                    json, _dynamicJson, _dynamicPage, _assetsDir, _previewBuffer!, out error);
        else
            rendered = json.Contains("\"{")
                ? RustNative.RenderBgraSensors(json, _assetsDir, _previewBuffer!, out error)
                : RustNative.RenderBgra(json, _assetsDir, _previewBuffer!, out error);
        if (!rendered)
        {
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            return;
        }

        using var stream = _previewBitmap.PixelBuffer.AsStream();
        stream.Seek(0, SeekOrigin.Begin);
        stream.Write(_previewBuffer!, 0, _previewBuffer!.Length);
        _previewBitmap.Invalidate();
    }

    /// <summary>Frame with in-flight drag geometry, never written to disk.</summary>
    private string PreviewJsonWithDrag()
    {
        if (_drag is null) return _projectJson;
        var node = JsonNode.Parse(_projectJson);
        if (node is not JsonObject root || root["elements"] is not JsonArray elements)
            return _projectJson;

        foreach (var item in elements)
        {
            if (item is not JsonObject widget
                || widget["id"]?.ToString() != _drag.Id) continue;
            widget["x"] = _drag.X;
            widget["y"] = _drag.Y;
            widget["w"] = (uint)Math.Max(1, _drag.W);
            widget["h"] = (uint)Math.Max(1, _drag.H);
            if (widget["props"] is JsonObject props) props["size"] = _drag.Size;
        }
        return node.ToJsonString();
    }

    private void SelectLayer(string id)
    {
        if (_selectedLayerId == id) return;
        _selectedLayerId = id;
        _scaleModeId = null;
        _refreshingLayers = true;
        try
        {
            LayersList.SelectedItem = _layerRows.FirstOrDefault(row => row.Id == id);
        }
        finally { _refreshingLayers = false; }
        RefreshLayerFrames();
        RefreshInspector();
        EditorCanvas.Focus(FocusState.Programmatic);
    }

    private void RefreshInspector()
    {
        var element = _selectedLayerId is null ? null : FindElement(_selectedLayerId);
        var type = element?.TryGetProperty("type", out var kind) == true
            ? kind.GetString() ?? "" : "";
        var isText = type == "text";
        var isImage = type == "image";
        var isChart = type == "linegraph";
        var isNotifications = type == "notifications";
        var isLive = type == "is-live";
        var isStreamer = isNotifications || isLive;
        var supported = isText || isImage || isChart || isStreamer;
        InspectorTitle.Text = isText
            ? LocalizationService.Get("TextWidget")
            : isImage ? LocalizationService.Get("ImageWidget")
                : isChart ? LocalizationService.Get("ChartWidget")
                    : isNotifications ? LocalizationService.Get("WidgetNotificationsTitle")
                        : isLive ? LocalizationService.Get("WidgetIsLiveTitle")
                            : LocalizationService.Get("NoSelection");
        NoSelectionText.Visibility = supported ? Visibility.Collapsed : Visibility.Visible;
        TextSettingsPanel.Visibility = isText ? Visibility.Visible : Visibility.Collapsed;
        ImageSettingsPanel.Visibility = isImage ? Visibility.Visible : Visibility.Collapsed;
        ChartSettingsPanel.Visibility = isChart ? Visibility.Visible : Visibility.Collapsed;
        StreamerSettings.Visibility = isStreamer ? Visibility.Visible : Visibility.Collapsed;
        ScaleModePanel.Visibility = supported ? Visibility.Visible : Visibility.Collapsed;
        CenterPanel.Visibility = supported ? Visibility.Visible : Visibility.Collapsed;
        if (!supported || element is null) return;

        _loadingInspector = true;
        try
        {
            if (isStreamer) StreamerSettings.Load(element.Value, isNotifications);
            var width = element.Value.TryGetProperty("w", out var w) ? w.GetUInt32() : 1;
            var height = element.Value.TryGetProperty("h", out var h) ? h.GetUInt32() : 1;
            var x = element.Value.TryGetProperty("x", out var xv) ? xv.GetInt32() : 0;
            var y = element.Value.TryGetProperty("y", out var yv) ? yv.GetInt32() : 0;
            var xSlider = isImage ? ImageXSlider : isChart ? ChartXSlider : XPositionSlider;
            var ySlider = isImage ? ImageYSlider : isChart ? ChartYSlider : YPositionSlider;
            xSlider.Maximum = Math.Max(0, EditorCanvas.Width - width);
            ySlider.Maximum = Math.Max(0, EditorCanvas.Height - height);
            xSlider.Value = Math.Clamp(x, xSlider.Minimum, xSlider.Maximum);
            ySlider.Value = Math.Clamp(y, ySlider.Minimum, ySlider.Maximum);
            var xValue = isImage ? ImageXValue : isChart ? ChartXValue : XPositionValue;
            var yValue = isImage ? ImageYValue : isChart ? ChartYValue : YPositionValue;
            xValue.Text = Math.Round(xSlider.Value).ToString(CultureInfo.InvariantCulture);
            yValue.Text = Math.Round(ySlider.Value).ToString(CultureInfo.InvariantCulture);

            if (isText)
            {
                // Only assign when different: reassigning the same value would
                // move the caret while the user is typing.
                var content = ElementProp(element.Value, "text", "");
                if (!string.Equals(WidgetTextInput.Text, content, StringComparison.Ordinal))
                    WidgetTextInput.Text = content;

                var size = Math.Clamp(
                    (int)Math.Round(ElementNumber(element.Value, "size", 20)), 8, 160);
                FontSizeSlider.Value = size;
                FontSizeValue.Text = size.ToString(CultureInfo.InvariantCulture);
                var file = ElementProp(element.Value, "font", "");
                WidgetFontCombo.SelectedItem = _fontChoices
                    .FirstOrDefault(choice => choice.File == file)
                    ?? _fontChoices.FirstOrDefault();
            }
            else if (isImage)
            {
                var path = ElementProp(element.Value, "path", "");
                if (!string.Equals(ImageFileCombo.SelectedItem as string, path, StringComparison.Ordinal))
                    ImageFileCombo.SelectedItem = path;
                ImageFitStretch.IsChecked =
                    ElementProp(element.Value, "fit", "contain") == "stretch";
                ImageFitContain.IsChecked = !ImageFitStretch.IsChecked;
                ImageWidthSlider.Maximum = Math.Max(8, EditorCanvas.Width);
                ImageHeightSlider.Maximum = Math.Max(8, EditorCanvas.Height);
                ImageWidthSlider.Value = Math.Clamp(
                    (double)width, ImageWidthSlider.Minimum, ImageWidthSlider.Maximum);
                ImageHeightSlider.Value = Math.Clamp(
                    (double)height, ImageHeightSlider.Minimum, ImageHeightSlider.Maximum);
                ImageWidthValue.Text = Math.Round(ImageWidthSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
                ImageHeightValue.Text = Math.Round(ImageHeightSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
                var alpha = (int)Math.Clamp(
                    ElementNumber(element.Value, "alpha", 255), 0, 255);
                ImageAlphaSlider.Value = alpha;
                ImageAlphaValue.Text = alpha.ToString(CultureInfo.InvariantCulture);
            }
            else if (isChart)
            {
                LoadChartSensors();
                var bind = ElementProp(element.Value, "bind", "");
                if (ChartSensorCombo.SelectedItem is not ChartSensorChoice selected
                    || !string.Equals(selected.Id, bind, StringComparison.Ordinal))
                    ChartSensorCombo.SelectedItem = _chartSensors.FirstOrDefault(
                        choice => string.Equals(choice.Id, bind, StringComparison.Ordinal));
                ChartShowXCheck.IsChecked = ElementBool(element.Value, "showXAxis", true);
                ChartShowYCheck.IsChecked = ElementBool(element.Value, "showYAxis", true);
                ChartAxisWidthSlider.Value = Math.Clamp(
                    ElementNumber(element.Value, "axisWidth", 1), 1, 8);
                ChartLineWidthSlider.Value = Math.Clamp(
                    ElementNumber(element.Value, "lineWidth", 2), 1, 8);
                ShowSwatch(ChartAxisColorSwatch, ChartAxisColorValue,
                    ElementProp(element.Value, "axisColor", "#00FF9C"),
                    (int)Math.Clamp(ElementNumber(element.Value, "axisAlpha", 255), 0, 255));
                ShowSwatch(ChartLineColorSwatch, ChartLineColorValue,
                    ElementProp(element.Value, "lineColor", "#00FF9C"),
                    (int)Math.Clamp(ElementNumber(element.Value, "lineAlpha", 255), 0, 255));
                ChartWidthPxSlider.Maximum = Math.Max(8, EditorCanvas.Width);
                ChartHeightPxSlider.Maximum = Math.Max(8, EditorCanvas.Height);
                ChartWidthPxSlider.Value = Math.Clamp(
                    (double)width, ChartWidthPxSlider.Minimum, ChartWidthPxSlider.Maximum);
                ChartHeightPxSlider.Value = Math.Clamp(
                    (double)height, ChartHeightPxSlider.Minimum, ChartHeightPxSlider.Maximum);
                ChartWidthPxValue.Text = Math.Round(ChartWidthPxSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
                ChartHeightPxValue.Text = Math.Round(ChartHeightPxSlider.Value)
                    .ToString(CultureInfo.InvariantCulture);
            }
        }
        finally { _loadingInspector = false; }

        if (isText)
        {
            var colour = ElementProp(element.Value, "color", "#000000");
            var alpha = (int)Math.Clamp(ElementNumber(element.Value, "alpha", 255), 0, 255);
            ColorSwatch.Background = new SolidColorBrush(ParseColor(colour, alpha));
            ColorValue.Text = alpha == 255
                ? colour.ToUpperInvariant()
                : $"{colour.ToUpperInvariant()} / {alpha}";
        }

        ScaleModeButtonText.Text = LocalizationService.Get(
            _scaleModeId == _selectedLayerId ? "ScaleModeOn" : "ScaleModeOff");
    }

    private void LayersList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _refreshingLayers) return;
        if (e.AddedItems.FirstOrDefault() is not LayerRow row) return;
        SelectLayer(row.Id);
    }

    private void EditorCanvas_DoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        if (!_initialized || _projectFile is null) return;
        if (Environment.TickCount64 < _suppressClearUntil) return;
        ClearSelection();
    }

    private void EditorCanvas_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (!_initialized || e.Key != Windows.System.VirtualKey.Escape) return;
        if (_scaleModeId is null) return;
        _scaleModeId = null;
        RefreshLayerFrames();
        RefreshInspector();
        e.Handled = true;
    }

    private void ToggleLayerVisibility_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        var row = _layerRows.FirstOrDefault(layer => layer.Id == id);
        if (row is null) return;
        var project = RustNative.SetVisibility(_projectJson, id, !row.Visible, out var error);
        ApplyLayerProject(project, error, LocalizationService.Get(
            row.Visible ? "LayerHidden" : "LayerShown"));
    }

    private void LayerUp_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        ApplyLayerProject(RustNative.MoveLayer(_projectJson, id, 1, out var error), error,
            LocalizationService.Get("LayerMoved"));
    }

    private void LayerDown_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        ApplyLayerProject(RustNative.MoveLayer(_projectJson, id, -1, out var error), error,
            LocalizationService.Get("LayerMoved"));
    }

    private void RemoveLayer_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button { Tag: string id }) return;
        var dynamicElement = FindDynamicElement();
        var wasDynamic = dynamicElement?.TryGetProperty("id", out var dynamicId) == true
            && dynamicId.ValueKind == JsonValueKind.String
            && dynamicId.GetString() == id;
        var project = RustNative.RemoveElement(_projectJson, id, out var error);
        if (project is not null && _selectedLayerId == id)
        {
            _selectedLayerId = null;
            _scaleModeId = null;
        }
        ApplyLayerProject(project, error, LocalizationService.Get("LayerRemoved"));
        if (wasDynamic && project is not null) LoadDynamicForProject();
    }

    // --- Add widget flyout (layout copied from Rusty-Watch) -------------------

    private static string CatalogKey(string value)
        => string.Concat(value.Split('-').Select(part => part.Length == 0
            ? "" : char.ToUpperInvariant(part[0]) + part[1..]));

    private static string DynamicKindTitle(string kind)
    {
        // Legacy dot-style kinds map to their catalogue entry for the title.
        var catalogKind = kind switch
        {
            "gpu.usage" => "sensor-gpu-usage",
            "gpu.temp" => "sensor-gpu-temp",
            "cpu.usage" => "sensor-cpu-usage",
            "cpu.temp" => "sensor-cpu-temp",
            "ram.used_pct" => "sensor-ram-used-pct",
            _ => kind,
        };
        var key = "Widget" + CatalogKey(catalogKind) + "Title";
        var title = LocalizationService.Get(key);
        return title == key ? "TEXT" : title;
    }

    private static string DynamicPlaceholder(string kind) => kind switch
    {
        "gpu.usage" => "{gpu0.usage}",
        "gpu.temp" => "{gpu0.temp}",
        "cpu.usage" => "{cpu.usage}",
        "cpu.temp" => "{cpu.temp}",
        "ram.used_pct" => "{ram.used_pct}",
        _ => "Text",
    };

    private void BuildWidgetFlyout()
    {
        _widgetGroups.Clear();
        WidgetFlyoutGroups.Children.Clear();
        var catalog = RustNative.SupportedWidgetsList(out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        // A project can own only one DYNAMIC widget, so the entry disappears
        // as soon as that instance exists.
        catalog = catalog.Where(widget => widget.Kind != "dynamic" || !HasDynamic).ToList();
        if (catalog.Count == 0) return;

        var template = (DataTemplate?)WidgetFlyoutRoot.Resources["WidgetFlyoutItemTemplate"];
        // Same grouping as Rusty-Watch: one Expander per category from Rust.
        foreach (var category in catalog.Select(widget => widget.Category).Distinct())
        {
            var items = catalog.Where(widget => widget.Category == category)
                .Select(widget => new WidgetCatalogItem
                {
                    Kind = widget.Kind,
                    Title = LocalizationService.Get("Widget" + CatalogKey(widget.Kind) + "Title"),
                    Description = LocalizationService.Get(
                        "Widget" + CatalogKey(widget.Kind) + "Desc"),
                    Glyph = "\uE8B2",
                }).ToList();
            var group = new WidgetCatalogGroup
            {
                Title = LocalizationService.Get("WidgetCategory" + CatalogKey(category)),
                Items = items,
            };
            var list = new ListView
            {
                SelectionMode = ListViewSelectionMode.Single,
                Padding = new Thickness(0),
                ItemTemplate = template,
                ItemsSource = items,
            };
            list.SelectionChanged += WidgetFlyoutList_SelectionChanged;
            ScrollViewer.SetVerticalScrollBarVisibility(list, ScrollBarVisibility.Disabled);
            group.FlyoutList = list;
            group.FlyoutExpander = new Expander
            {
                Header = new TextBlock
                {
                    Text = group.Title, FontSize = 13, FontWeight = FontWeights.SemiBold,
                },
                Content = list,
                IsExpanded = category == "text",
                HorizontalAlignment = HorizontalAlignment.Stretch,
            };
            _widgetGroups.Add(group);
            WidgetFlyoutGroups.Children.Add(group.FlyoutExpander);
        }
    }

    private void FilterWidgetCatalog(string query)
    {
        var text = query.Trim();
        var total = 0;
        foreach (var group in _widgetGroups)
        {
            var matches = group.Items.Where(item =>
                text.Length == 0
                || item.Title.Contains(text, StringComparison.OrdinalIgnoreCase)
                || item.Description.Contains(text, StringComparison.OrdinalIgnoreCase)
                || item.Kind.Contains(text, StringComparison.OrdinalIgnoreCase)
                || group.Title.Contains(text, StringComparison.OrdinalIgnoreCase)).ToList();
            total += matches.Count;
            if (group.FlyoutList is not null) group.FlyoutList.ItemsSource = matches;
            if (group.FlyoutExpander is not null)
                group.FlyoutExpander.Visibility = matches.Count == 0
                    ? Visibility.Collapsed : Visibility.Visible;
        }
        WidgetFlyoutEmpty.Visibility = total == 0 ? Visibility.Visible : Visibility.Collapsed;
    }

    private void AddWidgetButton_Click(object sender, RoutedEventArgs e)
    {
        // Rebuild so the DYNAMIC entry reflects the current project.
        BuildWidgetFlyout();
        WidgetSearchBox.Text = "";
        FilterWidgetCatalog("");
    }

    private void WidgetSearchBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!_initialized) return;
        FilterWidgetCatalog(WidgetSearchBox.Text);
    }

    private void WidgetFlyoutList_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || e.AddedItems.FirstOrDefault() is not WidgetCatalogItem item) return;
        if (sender is ListView list) list.SelectedItem = null;
        AddWidget(item.Kind);
        AddWidgetFlyout.Hide();
    }

    private void AddWidget(string kind)
    {
        if (!_initialized || _projectFile is null) return;
        if (kind == "dynamic" && HasDynamic)
        {
            ShowStatus("Only one DYNAMIC widget is allowed per project.", InfoBarSeverity.Warning);
            return;
        }
        var result = RustNative.AddElement(_projectJson, kind, out var error);
        if (result is null)
        {
            ShowStatus(error ?? LocalizationService.Format("AddWidgetFailed", kind),
                InfoBarSeverity.Error);
            return;
        }

        var project = result.Value.Project;
        if (kind == "image")
            project = InitializeImageElement(project, result.Value.Id);

        _selectedLayerId = result.Value.Id;
        _scaleModeId = null;
        ApplyProject(project);
        if (kind == "dynamic") LoadDynamicForProject();
        ShowStatus(LocalizationService.Format("WidgetAdded", kind, result.Value.Id));
    }

    /// <summary>
    /// A new image widget needs a file and a frame that fits it, otherwise it
    /// would be invisible. Use the first asset and clamp it to the canvas.
    /// </summary>
    private string InitializeImageElement(string project, string id)
    {
        var images = RustNative.ImagesList(out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Warning);
        if (images.Count == 0)
        {
            ShowStatus(LocalizationService.Get("NoImagesAvailable"), InfoBarSeverity.Warning);
            return project;
        }
        var image = images[0];
        var canvasWidth = (uint)Math.Max(1, EditorCanvas.Width);
        var canvasHeight = (uint)Math.Max(1, EditorCanvas.Height);
        var ratio = Math.Min(canvasWidth / (double)Math.Max(1, image.Width),
            canvasHeight / (double)Math.Max(1, image.Height));
        var width = Math.Clamp((uint)Math.Round(image.Width * Math.Min(1.0, ratio)), 8u, canvasWidth);
        var height = Math.Clamp((uint)Math.Round(image.Height * Math.Min(1.0, ratio)), 8u, canvasHeight);
        var patch = JsonSerializer.Serialize(new
        {
            x = (int)Math.Max(0, (canvasWidth - width) / 2),
            y = (int)Math.Max(0, (canvasHeight - height) / 2),
            w = width,
            h = height,
            props = new Dictionary<string, object>
            {
                ["path"] = image.File,
                ["fit"] = "contain",
            },
        });
        var updated = RustNative.SetElement(project, id, patch, out var patchError);
        if (updated is null)
            ShowStatus(LocalizationService.Format("CannotChangeImage", patchError ?? ""),
                InfoBarSeverity.Error);
        return updated ?? project;
    }

    // --- Frame gestures -------------------------------------------------------

    private void OutlineCanvas_PointerPressed(object sender, PointerRoutedEventArgs e)
    {
        if (!_initialized || sender is not FrameworkElement element
            || element.Tag is not string id) return;
        e.Handled = true;
        ClearGuides();
        SelectLayer(id);

        var handle = element.Name is "nw" or "n" or "ne" or "e" or "se" or "s" or "sw" or "w"
            ? element.Name : "move";
        var now = Environment.TickCount64;
        if (_lastFramePressId == id && now - _lastFramePressAt < 450)
        {
            _lastFramePressAt = 0;
            _scaleModeId = _scaleModeId == id ? null : id;
            _suppressClearUntil = now + 600;
            RefreshLayerFrames();
            RefreshInspector();
            ShowStatus(LocalizationService.Get(_scaleModeId is null
                ? "ScaleModeOff" : "ScaleModeOn"));
            return;
        }
        _lastFramePressId = id;
        _lastFramePressAt = now;

        var elementData = FindElement(id);
        if (elementData is null) return;
        var data = elementData.Value;
        _drag = new FrameDragState
        {
            Id = id,
            Handle = handle,
            StartPointer = e.GetCurrentPoint(EditorOutlineCanvas).Position,
            StartX = data.TryGetProperty("x", out var x) ? x.GetInt32() : 0,
            StartY = data.TryGetProperty("y", out var y) ? y.GetInt32() : 0,
            StartW = data.TryGetProperty("w", out var w) ? (int)w.GetUInt32() : 1,
            StartH = data.TryGetProperty("h", out var h) ? (int)h.GetUInt32() : 1,
            StartSize = ElementNumber(data, "size", 20),
            ScaleMode = _scaleModeId == id,
            X = data.TryGetProperty("x", out var fx) ? fx.GetInt32() : 0,
            Y = data.TryGetProperty("y", out var fy) ? fy.GetInt32() : 0,
            W = data.TryGetProperty("w", out var fw) ? (int)fw.GetUInt32() : 1,
            H = data.TryGetProperty("h", out var fh) ? (int)fh.GetUInt32() : 1,
            Size = ElementNumber(data, "size", 20),
        };
        RustNative.RuntimeSetEditing(true, out _);
        EditorOutlineCanvas.CapturePointer(e.Pointer);
    }

    private bool GeometryFromRust(string handle, int dx, int dy,
        out int x, out int y, out int w, out int h, out double size,
        out int? guideX, out int? guideY)
    {
        x = y = 0;
        w = h = 1;
        size = 20;
        guideX = guideY = null;
        var canvasWidth = (int)EditorCanvas.Width;
        var canvasHeight = (int)EditorCanvas.Height;
        var gridOn = PreviewGridToggle.IsChecked == true;
        // Other widgets' left/centre/right and top/centre/bottom edges, plus
        // the canvas edges and centre. Widget snapping is always active; the
        // grid toggle only adds grid lines as extra targets.
        var alignX = new List<int> { 0, canvasWidth / 2, canvasWidth };
        var alignY = new List<int> { 0, canvasHeight / 2, canvasHeight };
        foreach (var row in _layerRows)
        {
            if (row.Id == _drag!.Id || !row.Visible) continue;
            var rx = (int)Math.Round(row.X);
            var ry = (int)Math.Round(row.Y);
            var rw = (int)Math.Round(row.W);
            var rh = (int)Math.Round(row.H);
            alignX.Add(rx);
            alignX.Add(rx + rw / 2);
            alignX.Add(rx + rw);
            alignY.Add(ry);
            alignY.Add(ry + rh / 2);
            alignY.Add(ry + rh);
        }
        if (gridOn)
        {
            alignX.AddRange(GridCandidates(canvasWidth));
            alignY.AddRange(GridCandidates(canvasHeight));
        }
        var input = new
        {
            x = _drag!.StartX,
            y = _drag.StartY,
            w = (uint)Math.Max(1, _drag.StartW),
            h = (uint)Math.Max(1, _drag.StartH),
            dx,
            dy,
            handle,
            grid = GridStep,
            canvas_w = canvasWidth,
            canvas_h = canvasHeight,
            min_w = 8u,
            min_h = 8u,
            snap = gridOn,
            text_size = (uint)Math.Clamp((int)Math.Round(_drag.StartSize), 8, 160),
            auto_scale = false,
            align_x = alignX,
            align_y = alignY,
            clamp_to_canvas = !_drag.ScaleMode && _drag.Handle != "move",
        };
        var raw = RustNative.FrameGeometry(JsonSerializer.Serialize(input), out _);
        if (raw is null) return false;
        using var document = JsonDocument.Parse(raw);
        var root = document.RootElement;
        x = root.GetProperty("x").GetInt32();
        y = root.GetProperty("y").GetInt32();
        w = (int)root.GetProperty("w").GetUInt32();
        h = (int)root.GetProperty("h").GetUInt32();
        size = root.GetProperty("textSize").GetUInt32();
        if (root.TryGetProperty("guideX", out var guideXValue)
            && guideXValue.ValueKind == JsonValueKind.Number)
            guideX = guideXValue.GetInt32();
        if (root.TryGetProperty("guideY", out var guideYValue)
            && guideYValue.ValueKind == JsonValueKind.Number)
            guideY = guideYValue.GetInt32();
        return true;
    }

    private void ClearGuides()
    {
        foreach (var line in _guideLines)
            EditorOutlineCanvas.Children.Remove(line);
        _guideLines.Clear();
    }

    /// <summary>Red dashed alignment guides shown while a widget is dragged.</summary>
    private void UpdateGuides(int? guideX, int? guideY)
    {
        ClearGuides();
        var brush = new SolidColorBrush(Color.FromArgb(255, 255, 59, 48));
        if (guideX is int vertical)
        {
            var line = new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = vertical, Y1 = 0, X2 = vertical, Y2 = EditorCanvas.Height,
                Stroke = brush, StrokeThickness = 1,
                StrokeDashArray = new DoubleCollection { 4, 3 },
            };
            Canvas.SetZIndex(line, 0);
            EditorOutlineCanvas.Children.Add(line);
            _guideLines.Add(line);
        }
        if (guideY is int horizontal)
        {
            var line = new Microsoft.UI.Xaml.Shapes.Line
            {
                X1 = 0, Y1 = horizontal, X2 = EditorCanvas.Width, Y2 = horizontal,
                Stroke = brush, StrokeThickness = 1,
                StrokeDashArray = new DoubleCollection { 4, 3 },
            };
            Canvas.SetZIndex(line, 0);
            EditorOutlineCanvas.Children.Add(line);
            _guideLines.Add(line);
        }
    }

    private void OutlineCanvas_PointerMoved(object sender, PointerRoutedEventArgs e)
    {
        if (_drag is null) return;
        var point = e.GetCurrentPoint(EditorOutlineCanvas).Position;
        var dx = (int)Math.Round(point.X - _drag.StartPointer.X);
        var dy = (int)Math.Round(point.Y - _drag.StartPointer.Y);

        int x, y, w, h;
        double size;
        int? guideX = null;
        int? guideY = null;
        if (_drag.Handle != "move" && _drag.ScaleMode)
        {
            // Red mode: scaling the whole canvas/box with its text, aspect locked.
            var handle = _drag.Handle;
            var sx = (double)(_drag.StartW + (handle.Contains('e') ? dx : -dx))
                / Math.Max(1, _drag.StartW);
            var sy = (double)(_drag.StartH + (handle.Contains('s') ? dy : -dy))
                / Math.Max(1, _drag.StartH);
            var factor = Math.Abs((long)dx * _drag.StartH) >= Math.Abs((long)dy * _drag.StartW)
                ? sx : sy;
            factor = Math.Max(0.05, factor);
            w = Math.Max(8, (int)Math.Round(_drag.StartW * factor));
            h = Math.Max(8, (int)Math.Round(_drag.StartH * factor));
            x = handle.Contains('w') ? _drag.StartX + _drag.StartW - w : _drag.StartX;
            y = handle.Contains('n') ? _drag.StartY + _drag.StartH - h : _drag.StartY;
            size = Math.Clamp(_drag.StartSize * factor, 8, 160);
        }
        else if (!GeometryFromRust(_drag.Handle, dx, dy, out x, out y, out w, out h,
            out size, out guideX, out guideY))
        {
            return;
        }
        UpdateGuides(guideX, guideY);

        _drag.X = x;
        _drag.Y = y;
        _drag.W = w;
        _drag.H = h;
        _drag.Size = size;
        ApplyDragVisuals();
        ScheduleDragRender();
        e.Handled = true;
    }

    private void ApplyDragVisuals()
    {
        if (_drag is null) return;
        EditorDragCoordsText.Text =
            $"X: {_drag.X}  Y: {_drag.Y}  ·  {_drag.W}×{_drag.H}";
        EditorDragCoordsText.Visibility = Visibility.Visible;
        if (_dragFrame is not null)
        {
            _dragFrame.Width = _drag.W;
            _dragFrame.Height = _drag.H;
            Canvas.SetLeft(_dragFrame, _drag.X);
            Canvas.SetTop(_dragFrame, _drag.Y);
        }
        foreach (var handle in _dragHandles)
        {
            var left = _drag.X + (handle.Name.Contains('w') ? -5
                : handle.Name.Contains('e') ? _drag.W - 5 : _drag.W / 2.0 - 5);
            var top = _drag.Y + (handle.Name.Contains('n') ? -5
                : handle.Name.Contains('s') ? _drag.H - 5 : _drag.H / 2.0 - 5);
            Canvas.SetLeft(handle, left);
            Canvas.SetTop(handle, top);
        }
    }

    private void OutlineCanvas_PointerReleased(object sender, PointerRoutedEventArgs e)
    {
        if (_drag is null) return;
        var drag = _drag;
        _drag = null;
        EditorDragCoordsText.Visibility = Visibility.Collapsed;
        ClearGuides();
        RustNative.RuntimeSetEditing(false, out _);
        EditorOutlineCanvas.ReleasePointerCapture(e.Pointer);
        if (drag.X == drag.StartX && drag.Y == drag.StartY
            && drag.W == drag.StartW && drag.H == drag.StartH
            && Math.Abs(drag.Size - drag.StartSize) < 0.01) return;

        var patch = JsonSerializer.Serialize(new
        {
            x = drag.X,
            y = drag.Y,
            w = (uint)Math.Max(1, drag.W),
            h = (uint)Math.Max(1, drag.H),
            props = IsImageLayer(drag.Id) || IsChartLayer(drag.Id)
                ? new Dictionary<string, object>()
                : new Dictionary<string, object> { ["size"] = drag.Size },
        });
        var project = RustNative.SetElement(_projectJson, drag.Id, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("LayerActionFailed",
                error ?? "unknown error"), InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
        e.Handled = true;
    }

    // --- Text inspector -------------------------------------------------------

    /// <summary>
    /// Minimum frame that fits the text, measured by the same Rust renderer that
    /// draws the panel, so editor and exported frame cannot disagree.
    /// </summary>
    private (uint Width, uint Height) MeasureText(string id, double size)
    {
        var element = FindElement(id);
        var measured = RustNative.TextFrameSize(_projectJson, _assetsDir, id,
            (float)size, out var error);
        var width = measured?.Width ?? 1;
        var height = measured?.Height ?? 1;
        if (error is not null) ShowStatus(error, InfoBarSeverity.Warning);

        if (element is not null)
        {
            if (element.Value.TryGetProperty("w", out var w)) width = Math.Max(width, w.GetUInt32());
            if (element.Value.TryGetProperty("h", out var h)) height = Math.Max(height, h.GetUInt32());
        }
        return (
            Math.Min(width, (uint)Math.Max(1, EditorCanvas.Width)),
            Math.Min(height, (uint)Math.Max(1, EditorCanvas.Height)));
    }

    private void ApplyAutoFit(string id, double size)
    {
        var measured = MeasureText(id, size);
        var patch = JsonSerializer.Serialize(new
        {
            w = measured.Width,
            h = measured.Height,
            props = new Dictionary<string, object> { ["size"] = size },
        });
        var project = RustNative.SetElement(_projectJson, id, patch, out var sizeError);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeSize", sizeError ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    private void FontSizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var current = FindElement(_selectedLayerId);
        if (current is not null
            && Math.Abs(ElementNumber(current.Value, "size", 20) - e.NewValue) < 0.01) return;
        var size = Math.Clamp(Math.Round(e.NewValue), 8, 160);
        ApplyAutoFit(_selectedLayerId, size);
    }

    private void PositionSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var key = ReferenceEquals(sender, XPositionSlider)
            || ReferenceEquals(sender, ImageXSlider)
            || ReferenceEquals(sender, ChartXSlider) ? "x" : "y";
        var current = FindElement(_selectedLayerId);
        if (current is not null
            && current.Value.TryGetProperty(key, out var value)
            && Math.Abs(value.GetDouble() - e.NewValue) < 0.01) return;

        var patch = JsonSerializer.Serialize(new Dictionary<string, object>
        {
            [key] = (int)Math.Round(e.NewValue),
        });
        var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("LayerActionFailed", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    private void WidgetFontCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not ComboBox combo
            || combo.SelectedItem is not FontChoice choice) return;
        var id = _selectedLayerId;
        var patch = JsonSerializer.Serialize(new { props = new { font = choice.File } });
        var project = RustNative.SetElement(_projectJson, id, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeFont", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        _projectJson = project;
        var element = FindElement(id);
        ApplyAutoFit(id, element is null ? 20 : ElementNumber(element.Value, "size", 20));
    }

    /// <summary>
    /// Edits the text the widget displays. The Rust renderer draws a single
    /// line, so the TextBox is single-line as well. The frame grows with the
    /// text through the same measurer used by the font-size slider, which
    /// keeps editor preview and deployed frame identical.
    /// </summary>
    private void WidgetTextInput_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var value = WidgetTextInput.Text ?? "";
        var current = FindElement(_selectedLayerId);
        if (current is null
            || string.Equals(ElementProp(current.Value, "text", ""), value, StringComparison.Ordinal)) return;

        var id = _selectedLayerId;
        var size = ElementNumber(current.Value, "size", 20);

        // Patch the text first so the Rust measurer sees the new value.
        var patch = JsonSerializer.Serialize(
            new { props = new Dictionary<string, string> { ["text"] = value } });
        var project = RustNative.SetElement(_projectJson, id, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeText", error ?? ""),
                InfoBarSeverity.Error);
            _loadingInspector = true;
            try { WidgetTextInput.Text = ElementProp(current.Value, "text", ""); }
            finally { _loadingInspector = false; }
            return;
        }
        _projectJson = project;

        // Grow the frame so a longer string is not clipped by the renderer.
        var measured = MeasureText(id, size);
        var fitPatch = JsonSerializer.Serialize(new { w = measured.Width, h = measured.Height });
        var fitted = RustNative.SetElement(_projectJson, id, fitPatch, out var fitError);
        ApplyProject(fitted ?? _projectJson);
        if (fitted is null)
            ShowStatus(fitError ?? LocalizationService.Get("CannotChangeText"), InfoBarSeverity.Warning);
    }

    private void SetTextProp(string key, string value, string errorKey = "CannotChangeAlignment")
        => SetElementProp(key, value, errorKey);

    private void SetElementProp(string key, object value, string errorKey)
    {
        if (_selectedLayerId is null) return;
        var patch = JsonSerializer.Serialize(
            new { props = new Dictionary<string, object> { [key] = value } });
        var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format(errorKey, error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    /// <summary>
    /// Applies a multi-property patch from the shared STREAMERS inspector. The
    /// same control serves the main canvas and the DYNAMIC inner element.
    /// </summary>
    private void SetStreamerProps(Dictionary<string, object> props, bool dynamic)
    {
        if (!_initialized) return;
        var patch = JsonSerializer.Serialize(new { props });
        if (dynamic)
        {
            if (_loadingDynamic || _selectedDynamicId is null) return;
            ApplyDynamicPatch(patch);
            return;
        }
        if (_loadingInspector || _selectedLayerId is null) return;
        var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeStreamers", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    private void ImageFileCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not ComboBox { SelectedItem: string file }) return;
        SetElementProp("path", file, "CannotChangeImage");
    }

    private void ImageFit_Checked(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not RadioButton { Tag: string fit }) return;
        SetElementProp("fit", fit, "CannotChangeImage");
    }

    private void ChartSensorCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not ComboBox { SelectedItem: ChartSensorChoice choice }) return;
        SetElementProp("bind", choice.Id, "CannotChangeChart");
    }

    private void ChartAxisCheck_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not CheckBox check) return;
        var key = ReferenceEquals(check, ChartShowXCheck) ? "showXAxis" : "showYAxis";
        SetElementProp(key, check.IsChecked == true, "CannotChangeChart");
    }

    private void ChartWidthSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var key = ReferenceEquals(sender, ChartAxisWidthSlider) ? "axisWidth" : "lineWidth";
        var current = FindElement(_selectedLayerId);
        if (current is not null
            && Math.Abs(ElementNumber(current.Value, key, 0) - e.NewValue) < 0.01) return;
        SetElementProp(key, (int)Math.Round(e.NewValue), "CannotChangeChart");
    }

    /// <summary>
    /// Image W/H sliders write the element frame. In "keep proportions" mode
    /// the two sliders are linked using the source image's aspect ratio; in
    /// stretch mode they are independent.
    /// </summary>
    private void ImageSizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        ApplyImageSize(ReferenceEquals(sender, ImageWidthSlider), e.NewValue);
    }

    private void ImageAlphaSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        SetElementProp("alpha", (int)Math.Round(e.NewValue), "CannotChangeImage");
    }

    private void ApplyImageSize(bool isWidth, double requested)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var element = FindElement(_selectedLayerId);
        if (element is null) return;
        var currentW = element.Value.TryGetProperty("w", out var wv) ? wv.GetUInt32() : 1;
        var currentH = element.Value.TryGetProperty("h", out var hv) ? hv.GetUInt32() : 1;
        var maxW = Math.Max(8.0, EditorCanvas.Width);
        var maxH = Math.Max(8.0, EditorCanvas.Height);
        var newW = isWidth ? (uint)Math.Clamp(Math.Round(requested), 8.0, maxW) : currentW;
        var newH = isWidth ? currentH : (uint)Math.Clamp(Math.Round(requested), 8.0, maxH);
        if (newW == currentW && newH == currentH) return;

        if (ElementProp(element.Value, "fit", "contain") != "stretch")
        {
            var file = ElementProp(element.Value, "path", "");
            var asset = _images.FirstOrDefault(image => image.File == file);
            if (asset is not null && asset.Width > 0 && asset.Height > 0)
            {
                if (isWidth)
                    newH = (uint)Math.Clamp(
                        Math.Round(newW * (double)asset.Height / asset.Width), 8.0, maxH);
                else
                    newW = (uint)Math.Clamp(
                        Math.Round(newH * (double)asset.Width / asset.Height), 8.0, maxW);
            }
        }

        var x = element.Value.TryGetProperty("x", out var xv) ? xv.GetInt32() : 0;
        var y = element.Value.TryGetProperty("y", out var yv) ? yv.GetInt32() : 0;
        var patch = JsonSerializer.Serialize(new
        {
            x = Math.Clamp(x, 0, Math.Max(0, (int)EditorCanvas.Width - (int)newW)),
            y = Math.Clamp(y, 0, Math.Max(0, (int)EditorCanvas.Height - (int)newH)),
            w = newW,
            h = newH,
        });
        var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeImage", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    /// <summary>Independent W/H in pixels for the chart widget.</summary>
    private void ChartSizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
        => ApplyChartSize(ReferenceEquals(sender, ChartWidthPxSlider), e.NewValue);

    private void ApplyChartSize(bool isWidth, double requested)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null) return;
        var element = FindElement(_selectedLayerId);
        if (element is null) return;
        var currentW = element.Value.TryGetProperty("w", out var wv) ? wv.GetUInt32() : 1;
        var currentH = element.Value.TryGetProperty("h", out var hv) ? hv.GetUInt32() : 1;
        var maxW = Math.Max(8.0, EditorCanvas.Width);
        var maxH = Math.Max(8.0, EditorCanvas.Height);
        var newW = isWidth ? (uint)Math.Clamp(Math.Round(requested), 8.0, maxW) : currentW;
        var newH = isWidth ? currentH : (uint)Math.Clamp(Math.Round(requested), 8.0, maxH);
        if (newW == currentW && newH == currentH) return;

        var x = element.Value.TryGetProperty("x", out var xv) ? xv.GetInt32() : 0;
        var y = element.Value.TryGetProperty("y", out var yv) ? yv.GetInt32() : 0;
        var patch = JsonSerializer.Serialize(new
        {
            x = Math.Clamp(x, 0, Math.Max(0, (int)EditorCanvas.Width - (int)newW)),
            y = Math.Clamp(y, 0, Math.Max(0, (int)EditorCanvas.Height - (int)newH)),
            w = newW,
            h = newH,
        });
        var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch, out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("CannotChangeChart", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    private void NumberBox_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        NumberBox_Commit(sender, new RoutedEventArgs());
        e.Handled = true;
    }

    /// <summary>
    /// Commits a typed number from an inspector field. `Tag` selects the
    /// property; W/H for an image keep the aspect ratio in contain mode.
    /// </summary>
    private void NumberBox_Commit(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _loadingInspector || _selectedLayerId is null
            || sender is not TextBox box || box.Tag is not string key) return;
        if (!int.TryParse(box.Text.Trim(), out var value))
        {
            RefreshInspector();
            return;
        }
        if (key is "w" or "h")
        {
            var element = FindElement(_selectedLayerId);
            var type = element?.TryGetProperty("type", out var kind) == true
                ? kind.GetString() : null;
            if (type == "image") ApplyImageSize(key == "w", value);
            else if (type == "linegraph") ApplyChartSize(key == "w", value);
            else RefreshInspector();
            return;
        }
        if (key is "axisWidth" or "lineWidth")
        {
            SetElementProp(key, Math.Clamp(value, 1, 8), "CannotChangeChart");
        }
        else if (key == "alpha")
        {
            SetElementProp("alpha", Math.Clamp(value, 0, 255), "CannotChangeImage");
        }
        else if (key == "size")
        {
            ApplyAutoFit(_selectedLayerId, Math.Clamp(value, 8, 160));
        }
    }

    private void AlignButton_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string value }) SetTextProp("align", value);
    }

    private void VAlignButton_Click(object sender, RoutedEventArgs e)
    {
        if (sender is Button { Tag: string value }) SetTextProp("valign", value);
    }

    /// <summary>Quick centering of the box on the canvas, as in Rusty-Watch.</summary>
    private void CenterWidget(bool horizontal, bool vertical)
    {
        if (_selectedLayerId is null) return;
        var row = _layerRows.FirstOrDefault(layer => layer.Id == _selectedLayerId);
        if (row is null) return;

        var patch = new Dictionary<string, object>();
        if (horizontal)
        {
            var max = Math.Max(0, EditorCanvas.Width - row.W);
            patch["x"] = (int)Math.Clamp(Math.Round((EditorCanvas.Width - row.W) / 2), 0, max);
        }
        if (vertical)
        {
            var max = Math.Max(0, EditorCanvas.Height - row.H);
            patch["y"] = (int)Math.Clamp(Math.Round((EditorCanvas.Height - row.H) / 2), 0, max);
        }
        var project = RustNative.SetElement(_projectJson, _selectedLayerId,
            JsonSerializer.Serialize(patch), out var error);
        if (project is null)
        {
            ShowStatus(LocalizationService.Format("LayerActionFailed", error ?? ""),
                InfoBarSeverity.Error);
            return;
        }
        ApplyProject(project);
    }

    private void CenterHorizontallyButton_Click(object sender, RoutedEventArgs e)
        => CenterWidget(horizontal: true, vertical: false);

    private void CenterVerticallyButton_Click(object sender, RoutedEventArgs e)
        => CenterWidget(horizontal: false, vertical: true);

    private void CenterCompletelyButton_Click(object sender, RoutedEventArgs e)
        => CenterWidget(horizontal: true, vertical: true);

    private static Color ParseColor(string value, int alpha)
    {
        var text = value.TrimStart('#');
        if (text.Length == 6
            && byte.TryParse(text[..2], System.Globalization.NumberStyles.HexNumber, null, out var r)
            && byte.TryParse(text[2..4], System.Globalization.NumberStyles.HexNumber, null, out var g)
            && byte.TryParse(text[4..6], System.Globalization.NumberStyles.HexNumber, null, out var b))
        {
            return Color.FromArgb((byte)Math.Clamp(alpha, 0, 255), r, g, b);
        }
        return Color.FromArgb(255, 0, 0, 0);
    }

    private void ColorButton_Click(object sender, RoutedEventArgs e)
        => ShowColorPicker(ColorButton, "color", "alpha", "#000000");

    private void ChartAxisColorButton_Click(object sender, RoutedEventArgs e)
        => ShowColorPicker(ChartAxisColorButton, "axisColor", "axisAlpha", "#00FF9C");

    private void ChartLineColorButton_Click(object sender, RoutedEventArgs e)
        => ShowColorPicker(ChartLineColorButton, "lineColor", "lineAlpha", "#00FF9C");

    /// <summary>
    /// The same Rusty-Watch style ColorPicker is used by text and by both
    /// chart colours; only the property names differ.
    /// </summary>
    private static void ShowSwatch(Border swatch, TextBlock label, string hex, int alpha)
    {
        swatch.Background = new SolidColorBrush(ParseColor(hex, alpha));
        label.Text = alpha == 255
            ? hex.ToUpperInvariant()
            : $"{hex.ToUpperInvariant()} / {alpha}";
    }

    private void ShowColorPicker(Button anchor, string colorKey, string alphaKey,
        string fallbackHex)
    {
        if (!_initialized || _selectedLayerId is null) return;
        var element = FindElement(_selectedLayerId);
        if (element is null) return;
        var hex = ElementProp(element.Value, colorKey, fallbackHex);
        var alpha = (int)Math.Clamp(ElementNumber(element.Value, alphaKey, 255), 0, 255);
        var picker = new ColorPicker { Color = ParseColor(hex, alpha) };
        picker.ColorChanged += (_, args) =>
        {
            if (_loadingInspector || _selectedLayerId is null) return;
            var chosen = args.NewColor;
            var patch = JsonSerializer.Serialize(new
            {
                props = new Dictionary<string, object>
                {
                    [colorKey] = $"#{chosen.R:X2}{chosen.G:X2}{chosen.B:X2}",
                    [alphaKey] = chosen.A,
                },
            });
            var project = RustNative.SetElement(_projectJson, _selectedLayerId, patch,
                out var error);
            if (project is null)
            {
                ShowStatus(LocalizationService.Format("CannotChangeColour", error ?? ""),
                    InfoBarSeverity.Error);
                return;
            }
            ApplyProject(project);
        };
        new Flyout { Content = picker }.ShowAt(anchor);
    }

    private void ScaleModeButton_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized || _selectedLayerId is null) return;
        _scaleModeId = _scaleModeId == _selectedLayerId ? null : _selectedLayerId;
        RefreshLayerFrames();
        RefreshInspector();
        ShowStatus(LocalizationService.Get(_scaleModeId is null
            ? "ScaleModeOff" : "ScaleModeOn"));
    }

    private void NavView_SelectionChanged(NavigationView sender,
        NavigationViewSelectionChangedEventArgs args)
    {
        if (!_initialized || _navigating) return;
        if (args.SelectedItem is not NavigationViewItem item) return;
        var tag = item.Tag?.ToString();
        if (tag is null or "none") return;

        AppSettingsNavItem.IsSelected = false;
        if (tag == "editor" && _projectFile is null)
        {
            ShowStatus("Open or create a project first.", InfoBarSeverity.Warning);
            NavView.SelectedItem = HomeNavItem;
            return;
        }
        if (tag == "dynamic" && !HasDynamic)
        {
            ShowStatus("Add the DYNAMIC widget first.", InfoBarSeverity.Warning);
            NavView.SelectedItem = EditorNavItem;
            return;
        }
        _navigating = true;
        try
        {
            ShowView(tag switch
            {
                "home" => "home",
                "editor" => "editor",
                "dynamic" => HasDynamic ? "dynamic" : "editor",
                "assets" => "assets",
                _ => "home",
            });
        }
        finally
        {
            _navigating = false;
        }
    }

    private void LoadFonts()
    {
        // Suppress SelectionChanged while the combo's items are replaced: a
        // native WinUI event during that swap can fault with E_POINTER.
        var loading = _loadingInspector;
        _loadingInspector = true;
        try
        {
            var fonts = RustNative.FontsList(out var error);
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            _fontChoices.Clear();
            _fontChoices.Add(new FontChoice
            {
                Name = LocalizationService.Get("DefaultFontLabel"), File = "",
            });
            _fontChoices.AddRange(fonts.Select(font => new FontChoice
            {
                Name = font.Family, File = font.File,
            }));
            WidgetFontCombo.ItemsSource = _fontChoices;
            if (_initialized)
            {
                StreamerSettings.RefreshFonts();
                DynamicStreamerSettings.RefreshFonts();
            }
            FontsGrid.ItemsSource = fonts.Select(font => new FontAssetView
            {
                File = font.File,
                Family = font.Family,
                BadgeVisibility = font.IsDefault ? Visibility.Visible : Visibility.Collapsed,
                RemoveVisibility = font.IsDefault ? Visibility.Collapsed : Visibility.Visible,
                BadgeText = LocalizationService.Get("DefaultFontBadge"),
                RemoveText = LocalizationService.Get("RemoveFont"),
            }).ToList();
            FontsCountText.Text = fonts.Count.ToString(CultureInfo.InvariantCulture);
            FontsCountBadge.Visibility = fonts.Count > 0 ? Visibility.Visible : Visibility.Collapsed;
        }
        catch (Exception exception)
        {
            ShowStatus($"Cannot refresh fonts: {exception.Message}", InfoBarSeverity.Error);
        }
        finally
        {
            _loadingInspector = loading;
            if (_initialized && _projectFile is not null)
            {
                // The font store is read from disk on every render, so a newly
                // added TTF is usable in the combo and on the canvas at once.
                RefreshInspector();
                RefreshRenderImage();
            }
        }
    }

    /// <summary>
    /// Numeric sensors currently present in the live snapshot, labelled with
    /// the same friendly title used by the Add widget catalogue.
    /// </summary>
    private void LoadChartSensors()
    {
        var raw = RustNative.Sensors(out var error);
        if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
        var available = new HashSet<string>(StringComparer.Ordinal);
        if (raw is not null)
        {
            using var document = JsonDocument.Parse(raw);
            if (document.RootElement.TryGetProperty("values", out var values))
            {
                foreach (var property in values.EnumerateObject())
                {
                    if (property.Value.TryGetProperty("numeric", out var numeric)
                        && numeric.ValueKind == JsonValueKind.Number)
                        available.Add(property.Name);
                }
            }
        }

        _chartSensors.Clear();
        var catalog = RustNative.SupportedWidgetsList(out var catalogError);
        if (catalogError is not null) ShowStatus(catalogError, InfoBarSeverity.Error);
        foreach (var widget in catalog.Where(widget => !string.IsNullOrEmpty(widget.Sensor)))
        {
            if (!available.Contains(widget.Sensor)) continue;
            _chartSensors.Add(new ChartSensorChoice
            {
                Id = widget.Sensor,
                Title = LocalizationService.Get("Widget" + CatalogKey(widget.Kind) + "Title"),
            });
        }
        ChartSensorCombo.ItemsSource = _chartSensors;
        // The DYNAMIC inspector reuses the same sensor list.
        if (_initialized) DynamicChartSensorCombo.ItemsSource = _chartSensors;
    }

    private int _imagesThumbVersion;

    private void LoadImages()
    {
        var loadVersion = ++_imagesThumbVersion;
        var loading = _loadingInspector;
        _loadingInspector = true;
        List<ImageAssetView> imageViews = new();
        try
        {
            var images = RustNative.ImagesList(out var error);
            if (error is not null) ShowStatus(error, InfoBarSeverity.Error);
            _images.Clear();
            _images.AddRange(images);
            ImageFileCombo.ItemsSource = _images.Select(image => image.File).ToList();
            // The DYNAMIC inspector reuses the same image store.
            if (_initialized)
                DynamicImageFileCombo.ItemsSource = _images.Select(image => image.File).ToList();
            imageViews = _images.Select(image => new ImageAssetView
            {
                File = image.File,
                Size = $"{image.Width} × {image.Height}",
                RemoveText = LocalizationService.Get("RemoveImage"),
            }).ToList();
            ImagesGrid.ItemsSource = imageViews;
            ImagesEmptyState.Visibility = _images.Count == 0
                ? Visibility.Visible : Visibility.Collapsed;
            ImagesGrid.Visibility = _images.Count == 0
                ? Visibility.Collapsed : Visibility.Visible;
            ImagesCountText.Text = _images.Count.ToString(CultureInfo.InvariantCulture);
            ImagesCountBadge.Visibility = _images.Count > 0
                ? Visibility.Visible : Visibility.Collapsed;
        }
        catch (Exception exception)
        {
            ShowStatus($"Cannot refresh images: {exception.Message}", InfoBarSeverity.Error);
        }
        finally
        {
            _loadingInspector = loading;
            if (_initialized && _projectFile is not null) RefreshInspector();
        }

        if (imageViews.Count > 0) LoadImageThumbnailsAsync(imageViews, loadVersion);
    }

    private async void LoadImageThumbnailsAsync(List<ImageAssetView> views, int loadVersion)
    {
        var imagesDir = Path.Combine(_assetsDir, "Images");
        foreach (var item in views)
        {
            if (loadVersion != _imagesThumbVersion) return;
            var fullPath = Path.Combine(imagesDir, item.File);
            if (!File.Exists(fullPath)) continue;
            try
            {
                var file = await StorageFile.GetFileFromPathAsync(fullPath);
                using var stream = await file.OpenAsync(FileAccessMode.Read);
                var bitmap = new BitmapImage { DecodePixelWidth = 240 };
                await bitmap.SetSourceAsync(stream);
                if (loadVersion != _imagesThumbVersion) return;
                item.Thumbnail = bitmap;
            }
            catch
            {
                // A broken image must never break the Assets gallery.
            }
        }
    }

    /// <summary>Picks up TTF files dropped into the font store while the app is open.</summary>
    private void StartFontWatcher()
    {
        try
        {
            _fontWatcher = new FileSystemWatcher(AppPaths.FontsDirectory, "*.ttf")
            {
                NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite,
            };
            _fontWatcher.Created += (_, _) => OnFontStoreChanged();
            _fontWatcher.Deleted += (_, _) => OnFontStoreChanged();
            _fontWatcher.Renamed += (_, _) => OnFontStoreChanged();
            _fontWatcher.EnableRaisingEvents = true;
        }
        catch
        {
            // A missing/unwatchable folder must not stop the app.
        }
    }

    private void OnFontStoreChanged()
    {
        // The watcher callback runs on a pool thread, so it has no current
        // DispatcherQueue. Use the one captured on the UI thread at startup.
        _dispatcher.TryEnqueue(LoadFonts);
    }

    /// <summary>Picks up images dropped into the store while the app is open.</summary>
    private void StartImageWatcher()
    {
        try
        {
            _imageWatcher = new FileSystemWatcher(AppPaths.ImagesDirectory)
            {
                NotifyFilter = NotifyFilters.FileName | NotifyFilters.LastWrite,
            };
            foreach (var filter in new[] { "*.png", "*.jpg", "*.jpeg" })
                _imageWatcher.Filters.Add(filter);
            _imageWatcher.Created += (_, _) => OnImageStoreChanged();
            _imageWatcher.Deleted += (_, _) => OnImageStoreChanged();
            _imageWatcher.Renamed += (_, _) => OnImageStoreChanged();
            _imageWatcher.EnableRaisingEvents = true;
        }
        catch
        {
            // A missing/unwatchable folder must not stop the app.
        }
    }

    private void OnImageStoreChanged() => _dispatcher.TryEnqueue(LoadImages);

    private void RefreshFontsButton_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        _dispatcher.TryEnqueue(LoadFonts);
        ShowStatus(LocalizationService.Get("RefreshFonts"));
    }

    private void RefreshImagesButton_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        _dispatcher.TryEnqueue(LoadImages);
        ShowStatus(LocalizationService.Get("RefreshImages"));
    }

    private async void AddFontButton_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        try
        {
            var picker = new FileOpenPicker();
            picker.FileTypeFilter.Add(".ttf");
            InitializeWithWindow.Initialize(
                picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
            var file = await picker.PickSingleFileAsync();
            if (file is null) return;

            var added = RustNative.FontsAdd(file.Path, out var error);
            if (added is null)
            {
                ShowStatus(error ?? "Cannot add the font.", InfoBarSeverity.Error);
                return;
            }
            LoadFonts();
            ShowStatus($"Added font: {added.Family}");
        }
        catch (Exception exception)
        {
            ShowStatus($"Cannot add the font: {exception.Message}", InfoBarSeverity.Error);
        }
    }

    private async void OpenFontsFolderButton_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            await Launcher.LaunchFolderAsync(
                await StorageFolder.GetFolderFromPathAsync(AppPaths.FontsDirectory));
        }
        catch (Exception exception)
        {
            ShowStatus(exception.Message, InfoBarSeverity.Error);
        }
    }

    private void RemoveFont_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button button || button.Tag is not string file) return;
        RustNative.FontsRemove(file, out var error);
        if (error is not null)
        {
            ShowStatus(error, InfoBarSeverity.Error);
            return;
        }
        LoadFonts();
        ShowStatus($"Removed font: {file}");
    }

    private async void AddImageButton_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        try
        {
            var picker = new FileOpenPicker();
            foreach (var extension in new[] { ".png", ".jpg", ".jpeg" })
                picker.FileTypeFilter.Add(extension);
            InitializeWithWindow.Initialize(
                picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
            var file = await picker.PickSingleFileAsync();
            if (file is null) return;

            var added = RustNative.ImagesAdd(file.Path, out var error);
            if (added is null)
            {
                ShowStatus(error ?? "Cannot add the image.", InfoBarSeverity.Error);
                return;
            }
            LoadImages();
            ShowStatus($"Added image: {added.File}");
        }
        catch (Exception exception)
        {
            // WinRT picker/COM failures must surface as a status message, not
            // as a native XAML fault.
            ShowStatus($"Cannot add the image: {exception.Message}", InfoBarSeverity.Error);
        }
    }

    private async void OpenImagesFolderButton_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            await Launcher.LaunchFolderAsync(
                await StorageFolder.GetFolderFromPathAsync(AppPaths.ImagesDirectory));
        }
        catch (Exception exception)
        {
            ShowStatus(exception.Message, InfoBarSeverity.Error);
        }
    }

    private void RemoveImage_Click(object sender, RoutedEventArgs e)
    {
        if (sender is not Button button || button.Tag is not string file) return;
        RustNative.ImagesRemove(file, out var error);
        if (error is not null)
        {
            ShowStatus(error, InfoBarSeverity.Error);
            return;
        }
        LoadImages();
        ShowStatus($"Removed image: {file}");
    }

    private void AssetGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (sender is GridView grid && e.NewSize.Width > 0
            && grid.ItemsPanelRoot is ItemsWrapGrid panel)
        {
            var cols = e.NewSize.Width >= 700 ? 3 : e.NewSize.Width >= 440 ? 2 : 1;
            panel.MaximumRowsOrColumns = cols;
            panel.ItemWidth = Math.Floor(e.NewSize.Width / cols);
            panel.ItemHeight = ReferenceEquals(grid, ImagesGrid) ? 184 : 114;
        }
    }

    private void ProjectGrid_SizeChanged(object sender, SizeChangedEventArgs e)
    {
        if (sender is GridView grid && e.NewSize.Width > 0
            && grid.ItemsPanelRoot is ItemsWrapGrid panel)
        {
            var cols = e.NewSize.Width >= 720 ? 3 : e.NewSize.Width >= 460 ? 2 : 1;
            panel.MaximumRowsOrColumns = cols;
            panel.ItemWidth = Math.Floor(e.NewSize.Width / cols);
            panel.ItemHeight = 278;
        }
    }

    private void FooterItem_Tapped(object sender, TappedRoutedEventArgs e)
    {
        if (!_initialized) return;
        NavView.SelectedItem = BlankNavItem;
        AppSettingsNavItem.IsSelected = true;
        ShowView("settings");
    }

    private void LanguageCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || LanguageCombo.SelectedItem is not StringCatalog catalog) return;
        LocalizationService.SetLanguage(catalog.Code);
        ApplyLocalizedRuntimeTexts();
        StreamerSettings.RefreshLocalization();
        DynamicStreamerSettings.RefreshLocalization();
        RefreshProjectGallery();
        if (_projectFile is not null) RefreshLayers();
    }

    private async void OpenLanguagesFolderButton_Click(object sender, RoutedEventArgs e)
    {
        try
        {
            await Launcher.LaunchFolderAsync(
                await StorageFolder.GetFolderFromPathAsync(AppPaths.LocalizationDirectory));
        }
        catch (Exception exception)
        {
            ShowStatus(exception.Message, InfoBarSeverity.Error);
        }
    }

    private void ReloadLanguagesButton_Click(object sender, RoutedEventArgs e)
    {
        LocalizationService.Reload();
        LanguageCombo.ItemsSource = LocalizationService.Languages;
        LanguageCombo.SelectedItem = LocalizationService.Current;
        ApplyLocalizedRuntimeTexts();
        StreamerSettings.RefreshLocalization();
        DynamicStreamerSettings.RefreshLocalization();
        if (_projectFile is not null) RefreshLayers();
        ShowStatus($"Reloaded {LocalizationService.Languages.Count} language(s).");
    }

    private void StartWithWindowsToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        AppSettingsStore.SetStartWithWindows(StartWithWindowsToggle.IsOn);
    }

    private void InstallAutostart_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        if (!AutostartManager.RequestElevatedInstall(
                true, Environment.ProcessId, restart: false))
        {
            ShowStatus(LocalizationService.Get("AutostartDeclined"), InfoBarSeverity.Warning);
            return;
        }
        AppSettingsStore.SetAutostartSetupDismissed(false);
        ShowStatus(LocalizationService.Get("AutostartInstalling"));
    }

    private void BacklightOffToggle_Toggled(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        AppSettingsStore.SetBacklightOffOnExit(BacklightOffToggle.IsOn);
    }

    private void LiveIntervalCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || sender is not ComboBox combo
            || combo.SelectedItem is not ComboBoxItem item
            || !uint.TryParse(item.Tag?.ToString(), out var ms)) return;
        AppSettingsStore.SetLiveInterval(ms);
        RustNative.RuntimeSetInterval(ms, out _);
    }

    private void DefaultAuthorBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!_initialized) return;
        AppSettingsStore.SetDefaultAuthor(DefaultAuthorBox.Text);
    }

    // --- Streamers -----------------------------------------------------------

    /// <summary>
    /// Pushes the stored credentials for both platforms into Rust at startup
    /// (window and tray modes alike) and refreshes the settings cards.
    /// </summary>
    private void ApplyStreamerSettings()
    {
        RustNative.StreamersConfigure(
            "twitch", AppSettingsStore.TwitchClientId, AppSettingsStore.TwitchClientSecret, out _);
        RustNative.StreamersConfigure(
            "kick", AppSettingsStore.KickClientId, AppSettingsStore.KickClientSecret, out _);
        RustNative.StreamersSetInterval(AppSettingsStore.StreamersPollSeconds * 1000, out _);
        RustNative.StreamersRefresh(out _);
        RefreshStreamerStatusText();
    }

    private void RefreshStreamerStatusText()
    {
        var raw = RustNative.StreamersStatus(out var error);
        if (raw is null)
        {
            TwitchStatusText.Text = error ?? "";
            KickStatusText.Text = error ?? "";
            return;
        }
        try
        {
            using var document = JsonDocument.Parse(raw);
            var root = document.RootElement;
            ApplyPlatformStatus(root, "twitch", TwitchStatusText, TwitchHeaderDot,
                "TwitchStatusNotConfigured", "TwitchStatusOk", "TwitchStatusError");
            ApplyPlatformStatus(root, "kick", KickStatusText, KickHeaderDot,
                "KickStatusNotConfigured", "KickStatusOk", "KickStatusError");
        }
        catch (Exception exception)
        {
            TwitchStatusText.Text = exception.Message;
            KickStatusText.Text = exception.Message;
        }
    }

    private static void ApplyPlatformStatus(JsonElement root, string platform, TextBlock statusText,
        Microsoft.UI.Xaml.Shapes.Ellipse headerDot,
        string notConfiguredKey, string okKey, string errorKey)
    {
        if (!root.TryGetProperty(platform, out var section)
            || section.ValueKind != JsonValueKind.Object)
        {
            statusText.Text = "";
            headerDot.Fill = StatusDotDisconnected;
            return;
        }
        var configured = section.TryGetProperty("configured", out var value)
            && value.ValueKind == JsonValueKind.True;
        var targets = section.TryGetProperty("targets", out var list)
            && list.ValueKind == JsonValueKind.Array ? list.GetArrayLength() : 0;
        var lastError = section.TryGetProperty("last_error", out var failure)
            && failure.ValueKind == JsonValueKind.String ? failure.GetString() : null;
        headerDot.Fill = !configured
            ? StatusDotDisconnected
            : lastError is { Length: > 0 } ? StatusDotPaused : StatusDotLive;
        statusText.Text = !configured
            ? LocalizationService.Get(notConfiguredKey)
            : lastError is { Length: > 0 }
                ? LocalizationService.Format(errorKey, lastError)
                : LocalizationService.Format(okKey, targets);
    }

    private void TwitchCredentials_LostFocus(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        SaveTwitchCredentials();
    }

    private void SaveTwitchCredentials()
    {
        AppSettingsStore.SetTwitchCredentials(
            TwitchClientIdBox.Text, TwitchClientSecretBox.Password);
        RustNative.StreamersConfigure(
            "twitch", AppSettingsStore.TwitchClientId, AppSettingsStore.TwitchClientSecret, out _);
        RefreshStreamerStatusText();
    }

    private void KickCredentials_LostFocus(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        SaveKickCredentials();
    }

    private void SaveKickCredentials()
    {
        AppSettingsStore.SetKickCredentials(
            KickClientIdBox.Text, KickClientSecretBox.Password);
        RustNative.StreamersConfigure(
            "kick", AppSettingsStore.KickClientId, AppSettingsStore.KickClientSecret, out _);
        RefreshStreamerStatusText();
    }

    private void StreamersPollCombo_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (!_initialized || StreamersPollCombo.SelectedItem is not ComboBoxItem item
            || !uint.TryParse(item.Tag?.ToString(), out var seconds)) return;
        AppSettingsStore.SetStreamersPollSeconds(seconds);
        RustNative.StreamersSetInterval(seconds * 1000, out _);
        RefreshStreamerStatusText();
    }

    private async void TwitchSaveCheck_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        SaveTwitchCredentials();
        TwitchStatusText.Text = LocalizationService.Get("TwitchChecking");
        await Task.Run(() => RustNative.StreamersCheck("twitch", out _));
        RefreshStreamerStatusText();
    }

    private async void KickSaveCheck_Click(object sender, RoutedEventArgs e)
    {
        if (!_initialized) return;
        SaveKickCredentials();
        KickStatusText.Text = LocalizationService.Get("KickChecking");
        await Task.Run(() => RustNative.StreamersCheck("kick", out _));
        RefreshStreamerStatusText();
    }

    private void ProjectsFolderBox_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (!_initialized) return;
        try
        {
            AppSettingsStore.SetProjectsDirectory(ProjectsFolderBox.Text);
        }
        catch
        {
            // Ignore partially typed paths while editing.
        }
    }

    private async void BrowseProjectsFolder_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FolderPicker();
        picker.FileTypeFilter.Add("*");
        InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(this));
        var folder = await picker.PickSingleFolderAsync();
        if (folder is null) return;
        ProjectsFolderBox.Text = folder.Path;
    }
}
