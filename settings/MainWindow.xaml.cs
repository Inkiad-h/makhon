using System.Runtime.InteropServices;
using Makhon.Settings.Pages;
using Makhon.Settings.Services;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media.Animation;

namespace Makhon.Settings;

public sealed partial class MainWindow : Window
{
    public MainViewModel VM => App.VM;
    private readonly DispatcherTimer _statusTimer = new() { Interval = TimeSpan.FromSeconds(1.5) };

    public MainWindow()
    {
        InitializeComponent();
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.SetIcon(Path.Combine(AppContext.BaseDirectory, "Assets", "makhon.ico"));
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
        Appearance.Apply(this, VM.ThemeIndex);

        var scale = GetDpiForWindow(WinRT.Interop.WindowNative.GetWindowHandle(this)) / 96.0;
        AppWindow.Resize(new Windows.Graphics.SizeInt32((int)(1080 * scale), (int)(760 * scale)));
        if (AppWindow.Presenter is OverlappedPresenter p)
        {
            p.PreferredMinimumWidth = (int)(720 * scale);
            p.PreferredMinimumHeight = (int)(520 * scale);
        }
        CenterOnScreen();

        Nav.Loaded += (_, _) => SelectPage(_startPage);
        // Windows hands first focus to a control inside the page (the preset buttons), and the
        // page scrolls to show it, hiding the title. Start focus on the menu instead.
        ContentFrame.GettingFocus += RedirectFirstFocus;
        VM.RefreshStatus();
        VM.RefreshLists();
        _statusTimer.Tick += (_, _) =>
        {
            VM.RefreshStatus();
            Core.Post(Core.WriteState);
        };
        _statusTimer.Start();
        Closed += (_, _) => _statusTimer.Stop();
    }

    private void RedirectFirstFocus(UIElement sender, Microsoft.UI.Xaml.Input.GettingFocusEventArgs args)
    {
        ContentFrame.GettingFocus -= RedirectFirstFocus;
        if (args.OldFocusedElement is null && Nav.SelectedItem is NavigationViewItem item)
            args.TrySetNewFocusedElement(item);
    }

    private string _startPage = "scrolling";

    /// <summary>Show a page by tag. Before the window loads, this picks the page it opens on.</summary>
    internal void ShowPage(string tag)
    {
        if (Nav.IsLoaded) SelectPage(tag);
        else _startPage = tag;
    }

    private void SelectPage(string tag)
    {
        var item = Nav.MenuItems.Concat(Nav.FooterMenuItems).OfType<NavigationViewItem>()
            .FirstOrDefault(i => string.Equals(i.Tag as string, tag, StringComparison.OrdinalIgnoreCase));
        if (item is not null) Nav.SelectedItem = item;
    }

    public static bool PausedAndRunning(bool enabled, bool running) => !enabled && running;
    public static bool HasText(string? s) => !string.IsNullOrEmpty(s);

    private void Nav_SelectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        var tag = (args.SelectedItem as NavigationViewItem)?.Tag as string;
        var page = tag switch
        {
            "behaviour" => typeof(BehaviorPage),
            "devices" => typeof(DevicesPage),
            "apps" => typeof(AppsPage),
            "settings" => typeof(SettingsPage),
            "about" => typeof(AboutPage),
            _ => typeof(ScrollingPage),
        };
        if (ContentFrame.CurrentSourcePageType != page)
        {
            if (page == typeof(DevicesPage) || page == typeof(AppsPage)) VM.RefreshLists();
            // No entrance animation for the very first page.
            NavigationTransitionInfo transition = ContentFrame.Content is null
                ? new SuppressNavigationTransitionInfo()
                : new EntranceNavigationTransitionInfo();
            ContentFrame.Navigate(page, null, transition);
        }
    }

    private void StartCore_Click(object sender, RoutedEventArgs e)
    {
        Core.Start();
        DispatcherQueue.TryEnqueue(async () =>
        {
            await Task.Delay(800);
            VM.RefreshStatus();
        });
    }

    public Uri PrivacyPolicy => Updates.PrivacyPolicy;
    private void AutoUpdatesOn_Click(object sender, RoutedEventArgs e) => VM.AnswerOffer(turnOn: true);
    private void AutoUpdatesNotNow_Click(object sender, RoutedEventArgs e) => VM.AnswerOffer(turnOn: false);

    private void Resume_Click(object sender, RoutedEventArgs e) => VM.Enabled = true;

    internal void BringToFront()
    {
        if (AppWindow.Presenter is OverlappedPresenter p && p.State == OverlappedPresenterState.Minimized) p.Restore();
        Activate();
        SetForegroundWindow(WinRT.Interop.WindowNative.GetWindowHandle(this));
    }

    private void CenterOnScreen()
    {
        var area = DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;
        var size = AppWindow.Size;
        AppWindow.Move(new Windows.Graphics.PointInt32(area.X + (area.Width - size.Width) / 2, area.Y + (area.Height - size.Height) / 2));
    }

    [LibraryImport("user32.dll")]
    private static partial uint GetDpiForWindow(nint hwnd);

    [LibraryImport("user32.dll")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool SetForegroundWindow(nint hwnd);
}
