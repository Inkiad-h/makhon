using Makhon.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Makhon.Settings.Pages;

public sealed partial class AboutPage : Page
{
    /// <summary>Where the Donate button goes. Empty disables the button.</summary>
    public const string DonateUrl = "https://buymeacoffee.com/inkiadh";

    private const string RepoUrl = "https://github.com/Inkiad-h/makhon";

    public MainViewModel VM => App.VM;

    public bool CanDonate => DonateUrl.Length > 0;

    public AboutPage()
    {
        InitializeComponent();
        var state = Core.ReadState();
        var version = typeof(App).Assembly.GetName().Version?.ToString(3) ?? "0.1.1";
        VersionText.Text = state is null ? $"Settings {version}" : $"Settings {version} · Engine {state.CoreVersion}";
    }

    private async void Donate_Click(object sender, RoutedEventArgs e)
    {
        if (CanDonate) await Windows.System.Launcher.LaunchUriAsync(new Uri(DonateUrl));
    }

    private async void Star_Click(object sender, RoutedEventArgs e)
    {
        await Windows.System.Launcher.LaunchUriAsync(new Uri(RepoUrl));
    }
}
