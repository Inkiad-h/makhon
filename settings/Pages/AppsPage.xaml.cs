using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Windows.Storage.Pickers;

namespace Makhon.Settings.Pages;

public sealed partial class AppsPage : Page
{
    public MainViewModel VM => App.VM;

    public AppsPage()
    {
        InitializeComponent();
    }

    public Visibility NoApps(int count) => count == 0 ? Visibility.Visible : Visibility.Collapsed;

    private void AddMenu_Opening(object sender, object e)
    {
        AddMenu.Items.Clear();
        var recent = VM.RecentApps
            .Where(r => !string.IsNullOrEmpty(r.Exe) && !VM.Apps.Any(a => string.Equals(a.Exe, r.Exe, StringComparison.OrdinalIgnoreCase)))
            .Take(12)
            .ToList();
        if (recent.Count > 0)
        {
            AddMenu.Items.Add(new MenuFlyoutItem { Text = "Recently scrolled", IsEnabled = false });
            foreach (var r in recent)
            {
                var item = new MenuFlyoutItem { Text = Makhon.Settings.AppItem.DisplayName(r.Exe), Tag = r.Path };
                ToolTipService.SetToolTip(item, r.Path);
                item.Click += (_, _) => VM.AddApp(r.Path);
                AddMenu.Items.Add(item);
            }
            AddMenu.Items.Add(new MenuFlyoutSeparator());
        }
        var browse = new MenuFlyoutItem { Text = "Browse for an app…", Icon = new FontIcon { Glyph = "" } };
        browse.Click += Browse_Click;
        AddMenu.Items.Add(browse);
    }

    private async void Browse_Click(object sender, RoutedEventArgs e)
    {
        var picker = new FileOpenPicker { SuggestedStartLocation = PickerLocationId.ComputerFolder };
        picker.FileTypeFilter.Add(".exe");
        WinRT.Interop.InitializeWithWindow.Initialize(picker, WinRT.Interop.WindowNative.GetWindowHandle(App.Window!));
        var file = await picker.PickSingleFileAsync();
        if (file is not null) VM.AddApp(file.Path);
    }

    private void Remove_Click(object sender, RoutedEventArgs e)
    {
        if ((sender as FrameworkElement)?.Tag is Makhon.Settings.AppItem item) VM.RemoveApp(item);
    }
}
