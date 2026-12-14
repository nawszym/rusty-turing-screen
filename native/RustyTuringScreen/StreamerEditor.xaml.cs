using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text.Json;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Controls.Primitives;
using Microsoft.UI.Xaml.Input;
using Microsoft.UI.Xaml.Media;
using RustyTuringScreen.Localization;
using Windows.UI;

namespace RustyTuringScreen;

/// <summary>One entry in the streamer layout ComboBox.</summary>
public sealed class StreamerLayoutChoice
{
    public string Id { get; set; } = "";
    public string Title { get; set; } = "";
}

/// <summary>
/// Shared inspector block for the two STREAMERS widgets. The editor preview is
/// static (offline placeholder); only the runtime panel polls Twitch. A patch
/// is raised as a plain props dictionary so the control works for both the main
/// canvas and the DYNAMIC inspector.
/// </summary>
public sealed partial class StreamerEditor : UserControl
{
    private bool _loading;
    private bool _notifications;
    private string _color = "#FFFFFF";
    private int _alpha = 255;
    // Values last loaded from the element. Focus-loss commits compare against
    // these so switching layers cannot push the previous layer's text into the
    // newly selected element.
    private string _loadedStreamers = "";
    private int _loadedSize = 18;
    private int _loadedDuration = 30;
    private readonly List<StreamerRow> _rows = new();

    /// <summary>One editable streamer line: a login, a Kick toggle and remove.</summary>
    private sealed class StreamerRow
    {
        public TextBox Login = null!;
        public CheckBox Kick = null!;
    }

    /// <summary>Raised with one or more element props to patch.</summary>
    public event Action<Dictionary<string, object>>? ApplyRequested;

    public StreamerEditor()
    {
        InitializeComponent();
        RefreshLocalization();
    }

    public void RefreshLocalization()
    {
        LoginsLabel.Text = LocalizationService.Get("StreamersLoginsLabel");
        AddStreamerText.Text = LocalizationService.Get("StreamersAddStreamer");
        LoginsHint.Text = LocalizationService.Format("StreamersLoginsHint",
            _notifications ? 8 : 4);
        LayoutLabel.Text = LocalizationService.Get("StreamersLayoutLabel");
        TemplateLabel.Text = LocalizationService.Get("StreamersTemplateLabel");
        TemplateHint.Text = LocalizationService.Get("StreamersTemplateHint");
        FontLabel.Text = LocalizationService.Get("WidgetFontLabel");
        SizeLabel.Text = LocalizationService.Get("FontSizeLabel");
        DurationLabel.Text = LocalizationService.Get("StreamersDurationLabel");
        ColourLabel.Text = LocalizationService.Get("Color");
        HintText.Text = LocalizationService.Get("StreamersHint");
        foreach (var row in _rows)
        {
            row.Login.PlaceholderText = LocalizationService.Get("StreamersLoginPlaceholder");
            row.Kick.Content = LocalizationService.Get("StreamersKick");
        }
    }

    /// <summary>Reloads the font list after fonts are added or removed in Assets.</summary>
    public void RefreshFonts()
    {
        var wasLoading = _loading;
        _loading = true;
        try
        {
            var selectedFile = (FontCombo.SelectedItem as FontChoice)?.File ?? "";
            FontCombo.ItemsSource = null;
            EnsureFonts();
            FontCombo.SelectedItem = FontCombo.Items.OfType<FontChoice>()
                .FirstOrDefault(choice => choice.File == selectedFile)
                ?? FontCombo.Items.OfType<FontChoice>().FirstOrDefault();
        }
        finally
        {
            _loading = wasLoading;
        }
    }

    /// <summary>Fills every field from the selected element. Never raises a patch.</summary>
    public void Load(JsonElement element, bool notifications)
    {
        _loading = true;
        try
        {
            _notifications = notifications;
            NotificationPanel.Visibility = notifications ? Visibility.Visible : Visibility.Collapsed;
            var props = element.ValueKind == JsonValueKind.Object
                && element.TryGetProperty("props", out var p)
                && p.ValueKind == JsonValueKind.Object
                    ? p : default;

            LoadStreamers(props);
            LoginsHint.Text = LocalizationService.Format("StreamersLoginsHint",
                notifications ? 8 : 4);

            LayoutCombo.ItemsSource = LayoutChoices(notifications);
            var layout = PropString(props, "layout", notifications ? "side" : "auto");
            var match = (LayoutCombo.ItemsSource as IEnumerable<StreamerLayoutChoice>)?
                .FirstOrDefault(choice => choice.Id == layout);
            LayoutCombo.SelectedValue = match?.Id
                ?? (notifications ? "side" : "auto");

            if (!notifications) return;

            if (!string.Equals(TemplateInput.Text, PropString(props, "text", "{nickname} went live"),
                    StringComparison.Ordinal))
                TemplateInput.Text = PropString(props, "text", "{nickname} went live");

            var size = Math.Clamp((int)Math.Round(PropNumber(props, "size", 18)), 8, 160);
            SizeSlider.Value = size;
            SizeValue.Text = size.ToString(CultureInfo.InvariantCulture);
            _loadedSize = size;

            var duration = Math.Clamp((int)Math.Round(PropNumber(props, "duration_s", 30)), 5, 600);
            DurationSlider.Value = duration;
            DurationValue.Text = duration.ToString(CultureInfo.InvariantCulture);
            _loadedDuration = duration;

            EnsureFonts();
            var file = PropString(props, "font", "");
            FontCombo.SelectedItem = FontCombo.Items.OfType<FontChoice>()
                .FirstOrDefault(choice => choice.File == file)
                ?? FontCombo.Items.OfType<FontChoice>().FirstOrDefault();

            _color = PropString(props, "color", "#FFFFFF");
            _alpha = (int)Math.Clamp(PropNumber(props, "alpha", 255), 0, 255);
            ShowSwatch();
        }
        finally
        {
            _loading = false;
        }
    }

    private static List<StreamerLayoutChoice> LayoutChoices(bool notifications) =>
        notifications
            ? new List<StreamerLayoutChoice>
            {
                new() { Id = "side", Title = LocalizationService.Get("StreamersLayoutSide") },
                new() { Id = "below", Title = LocalizationService.Get("StreamersLayoutBelow") },
            }
            : new List<StreamerLayoutChoice>
            {
                new() { Id = "auto", Title = LocalizationService.Get("StreamersLayoutAuto") },
                new() { Id = "row", Title = LocalizationService.Get("StreamersLayoutRow") },
                new() { Id = "column", Title = LocalizationService.Get("StreamersLayoutColumn") },
                new() { Id = "grid", Title = LocalizationService.Get("StreamersLayoutGrid") },
            };

    private void EnsureFonts()
    {
        if (FontCombo.ItemsSource is not null) return;
        var fonts = RustNative.FontsList(out _);
        var choices = new List<FontChoice>
        {
            new() { Name = LocalizationService.Get("DefaultFontLabel"), File = "" },
        };
        choices.AddRange(fonts.Select(font => new FontChoice
        {
            Name = font.Family, File = font.File,
        }));
        FontCombo.ItemsSource = choices;
    }

    private static string PropString(JsonElement props, string key, string fallback)
        => props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty(key, out var value)
            && value.ValueKind == JsonValueKind.String
                ? value.GetString() ?? fallback
                : fallback;

    private static double PropNumber(JsonElement props, string key, double fallback)
        => props.ValueKind == JsonValueKind.Object
            && props.TryGetProperty(key, out var value)
            && value.ValueKind == JsonValueKind.Number
                ? value.GetDouble()
                : fallback;

    /// <summary>
    /// Reads `props.streamers` as platform/login pairs. The older bare string
    /// form is ignored on purpose: the widget is re-added from scratch.
    /// </summary>
    private static List<(string Login, string Platform)> Streamers(JsonElement props)
    {
        if (props.ValueKind != JsonValueKind.Object
            || !props.TryGetProperty("streamers", out var list)
            || list.ValueKind != JsonValueKind.Array)
            return new List<(string, string)>();
        return list.EnumerateArray()
            .Where(item => item.ValueKind == JsonValueKind.Object)
            .Select(item =>
            {
                var login = PropString(item, "login", "").Trim();
                var platform = PropString(item, "platform", "twitch").Trim().ToLowerInvariant();
                return (Login: login, Platform: platform == "kick" ? "kick" : "twitch");
            })
            .Where(entry => entry.Login.Length > 0)
            .ToList();
    }

    private void LoadStreamers(JsonElement props)
    {
        _rows.Clear();
        StreamerRows.Children.Clear();
        var entries = Streamers(props);
        foreach (var entry in entries)
            AddRow(entry.Login, entry.Platform == "kick");
        if (_rows.Count == 0) AddRow("", false);
        _loadedStreamers = Canonical(ReadRows());
    }

    /// <summary>Creates one row control. The checkbox is set before its handlers
    /// are attached so loading never raises a patch.</summary>
    private StreamerRow AddRow(string login, bool kick)
    {
        var row = new StreamerRow();
        var grid = new Grid { ColumnSpacing = 6 };
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = new GridLength(1, GridUnitType.Star) });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });
        grid.ColumnDefinitions.Add(new ColumnDefinition { Width = GridLength.Auto });

        row.Login = new TextBox
        {
            Text = login,
            PlaceholderText = LocalizationService.Get("StreamersLoginPlaceholder"),
            HorizontalAlignment = HorizontalAlignment.Stretch,
            TextWrapping = TextWrapping.NoWrap,
        };
        row.Login.LostFocus += (_, _) => CommitRows();
        row.Login.KeyDown += Login_KeyDown;
        Grid.SetColumn(row.Login, 0);
        grid.Children.Add(row.Login);

        row.Kick = new CheckBox
        {
            Content = LocalizationService.Get("StreamersKick"),
            IsChecked = kick,
            MinWidth = 0,
            VerticalAlignment = VerticalAlignment.Center,
        };
        row.Kick.Checked += (_, _) => CommitRowsSoon();
        row.Kick.Unchecked += (_, _) => CommitRowsSoon();
        Grid.SetColumn(row.Kick, 1);
        grid.Children.Add(row.Kick);

        var remove = new Button
        {
            Content = new FontIcon { Glyph = "\uE711", FontSize = 12 },
            Padding = new Thickness(6, 4, 6, 4),
            VerticalAlignment = VerticalAlignment.Center,
        };
        ToolTipService.SetToolTip(remove, LocalizationService.Get("StreamersRemove"));
        remove.Click += (_, _) => RemoveRow(row);
        Grid.SetColumn(remove, 2);
        grid.Children.Add(remove);

        _rows.Add(row);
        StreamerRows.Children.Add(grid);
        return row;
    }

    private void AddStreamer_Click(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        var row = AddRow("", false);
        row.Login.Focus(FocusState.Programmatic);
    }

    private void RemoveRow(StreamerRow row)
    {
        if (_loading) return;
        _rows.Remove(row);
        var index = StreamerRows.Children
            .OfType<Grid>()
            .ToList()
            .FindIndex(grid => grid.Children.Contains(row.Login));
        if (index >= 0) StreamerRows.Children.RemoveAt(index);
        // Always keep one editable line so the widget can be configured again.
        if (_rows.Count == 0) AddRow("", false);
        CommitRowsSoon();
    }

    private void Login_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        CommitRows();
        e.Handled = true;
    }

    /// <summary>
    /// Turns the rows into `{ "login", "platform" }` objects, trimming blanks
    /// and dropping duplicate platform/login pairs. The limit matches the
    /// widget: 4 for IS LIVE?, 8 for NOTIFICATIONS.
    /// </summary>
    private List<Dictionary<string, object>> ReadRows()
    {
        var limit = _notifications ? 8 : 4;
        var entries = new List<Dictionary<string, object>>();
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var row in _rows)
        {
            var login = row.Login.Text.Trim();
            if (login.Length == 0) continue;
            var platform = row.Kick.IsChecked == true ? "kick" : "twitch";
            if (!seen.Add($"{platform}:{login.ToLowerInvariant()}")) continue;
            entries.Add(new Dictionary<string, object>
            {
                ["login"] = login,
                ["platform"] = platform,
            });
            if (entries.Count >= limit) break;
        }
        return entries;
    }

    private static string Canonical(List<Dictionary<string, object>> entries)
        => string.Join("\n", entries.Select(entry =>
            $"{entry["platform"]}:{entry["login"].ToString()!.ToLowerInvariant()}"));

    private void CommitRows()
    {
        if (_loading) return;
        var entries = ReadRows();
        var canonical = Canonical(entries);
        if (string.Equals(canonical, _loadedStreamers, StringComparison.Ordinal)) return;
        _loadedStreamers = canonical;
        Apply(new Dictionary<string, object> { ["streamers"] = entries });
    }

    /// <summary>
    /// Defers a commit to the next dispatcher turn. A checkbox toggle or a
    /// remove click rebuilds the whole inspector when the patch lands, so the
    /// control that raised the event must not be torn down inside its own
    /// handler.
    /// </summary>
    private void CommitRowsSoon()
    {
        if (_loading) return;
        DispatcherQueue.TryEnqueue(CommitRows);
    }

    private void Layout_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading || LayoutCombo.SelectedValue is not string layout) return;
        Apply(new Dictionary<string, object> { ["layout"] = layout });
    }

    private void Template_TextChanged(object sender, TextChangedEventArgs e)
    {
        if (_loading) return;
        Apply(new Dictionary<string, object> { ["text"] = TemplateInput.Text ?? "" });
    }

    private void Font_SelectionChanged(object sender, SelectionChangedEventArgs e)
    {
        if (_loading || FontCombo.SelectedItem is not FontChoice choice) return;
        Apply(new Dictionary<string, object> { ["font"] = choice.File });
    }

    private void SizeSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_loading) return;
        var size = Math.Clamp((int)Math.Round(e.NewValue), 8, 160);
        if (size.ToString(CultureInfo.InvariantCulture) == SizeValue.Text && e.NewValue == e.OldValue)
            return;
        SizeValue.Text = size.ToString(CultureInfo.InvariantCulture);
        if (size == _loadedSize) return;
        _loadedSize = size;
        Apply(new Dictionary<string, object> { ["size"] = size });
    }

    private void Size_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        Size_Commit(sender, new RoutedEventArgs());
        e.Handled = true;
    }

    private void Size_Commit(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        if (!int.TryParse(SizeValue.Text.Trim(), out var value)) return;
        var size = Math.Clamp(value, 8, 160);
        var changed = size != _loadedSize;
        _loadedSize = size;
        SizeValue.Text = size.ToString(CultureInfo.InvariantCulture);
        SizeSlider.Value = size;
        if (!changed) return;
        Apply(new Dictionary<string, object> { ["size"] = size });
    }

    private void DurationSlider_ValueChanged(object sender, RangeBaseValueChangedEventArgs e)
    {
        if (_loading) return;
        var seconds = Math.Clamp((int)Math.Round(e.NewValue), 5, 600);
        DurationValue.Text = seconds.ToString(CultureInfo.InvariantCulture);
        if (seconds == _loadedDuration) return;
        _loadedDuration = seconds;
        Apply(new Dictionary<string, object> { ["duration_s"] = seconds });
    }

    private void Duration_KeyDown(object sender, KeyRoutedEventArgs e)
    {
        if (e.Key != Windows.System.VirtualKey.Enter) return;
        Duration_Commit(sender, new RoutedEventArgs());
        e.Handled = true;
    }

    private void Duration_Commit(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        if (!int.TryParse(DurationValue.Text.Trim(), out var value)) return;
        var seconds = Math.Clamp(value, 5, 600);
        var changed = seconds != _loadedDuration;
        _loadedDuration = seconds;
        DurationValue.Text = seconds.ToString(CultureInfo.InvariantCulture);
        DurationSlider.Value = seconds;
        if (!changed) return;
        Apply(new Dictionary<string, object> { ["duration_s"] = seconds });
    }

    private void Color_Click(object sender, RoutedEventArgs e)
    {
        if (_loading) return;
        var picker = new ColorPicker { Color = ParseColor(_color, _alpha) };
        picker.ColorChanged += (_, args) =>
        {
            if (_loading) return;
            var chosen = args.NewColor;
            _color = $"#{chosen.R:X2}{chosen.G:X2}{chosen.B:X2}";
            _alpha = chosen.A;
            ShowSwatch();
            Apply(new Dictionary<string, object>
            {
                ["color"] = _color,
                ["alpha"] = chosen.A,
            });
        };
        new Flyout { Content = picker }.ShowAt(ColorButton);
    }

    private void ShowSwatch()
    {
        ColorSwatch.Background = new SolidColorBrush(ParseColor(_color, _alpha));
        ColorValue.Text = _alpha == 255
            ? _color.ToUpperInvariant()
            : $"{_color.ToUpperInvariant()} / {_alpha}";
    }

    private void Apply(Dictionary<string, object> props)
    {
        if (_loading) return;
        ApplyRequested?.Invoke(props);
    }

    private static Color ParseColor(string hex, int alpha)
    {
        var text = (hex ?? "").Trim().TrimStart('#');
        if (text.Length == 6
            && byte.TryParse(text[..2], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var r)
            && byte.TryParse(text[2..4], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var g)
            && byte.TryParse(text[4..], NumberStyles.HexNumber, CultureInfo.InvariantCulture, out var b))
            return Color.FromArgb((byte)Math.Clamp(alpha, 0, 255), r, g, b);
        return Color.FromArgb((byte)Math.Clamp(alpha, 0, 255), 255, 255, 255);
    }
}
