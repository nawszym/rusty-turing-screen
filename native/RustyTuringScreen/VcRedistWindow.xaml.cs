using System;
using Microsoft.UI.Xaml;

namespace RustyTuringScreen;

/// <summary>
/// Shown instead of the editor when rts_ffi.dll cannot be loaded, which on a
/// fresh Windows install usually means the VC++ Redistributable is missing.
/// Closing the dialog exits the app.
/// </summary>
public sealed partial class VcRedistWindow : Window
{
    private const string DownloadUrl = "https://aka.ms/vs/17/release/vc_redist.x64.exe";

    public VcRedistWindow()
    {
        InitializeComponent();
        AppWindow.Resize(new Windows.Graphics.SizeInt32(720, 480));

        Title = "Visual C++ Redistributable required";
        MissingDialog.Title = Title;
        MissingDialog.CloseButtonText = "Close";
        MessageText.Text =
            "rts_ffi.dll could not be loaded. Install the Visual C++ Redistributable 2015-2022 (x64) and restart the app.";
        DownloadLink.Content = "Download Visual C++ Redistributable";
        DownloadLink.NavigateUri = new Uri(DownloadUrl);

        // ContentDialog gets its XamlRoot only after the XAML tree is loaded.
        RootGrid.Loaded += OnLoaded;
    }

    private async void OnLoaded(object sender, RoutedEventArgs e)
    {
        RootGrid.Loaded -= OnLoaded;
        try
        {
            MissingDialog.XamlRoot = RootGrid.XamlRoot;
            await MissingDialog.ShowAsync();
        }
        catch
        {
            // Never leave an empty window behind.
        }

        Close();
        Application.Current.Exit();
    }
}
