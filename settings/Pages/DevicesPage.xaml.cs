using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Makhon.Settings.Pages;

public sealed partial class DevicesPage : Page
{
    public MainViewModel VM => App.VM;

    public DevicesPage()
    {
        InitializeComponent();
    }

    public Visibility NoDevices(int count) => count == 0 ? Visibility.Visible : Visibility.Collapsed;
}
