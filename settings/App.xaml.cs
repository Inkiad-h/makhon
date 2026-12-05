using Makhon.Settings.Services;
using Microsoft.UI.Xaml;

namespace Makhon.Settings;

public partial class App : Application
{
    private MainWindow? _window;
    private static SettingsStore? _store;
    private static MainViewModel? _vm;

    public static MainViewModel VM => _vm ?? throw new InvalidOperationException("not started");
    public static MainWindow? Window { get; private set; }

    public App()
    {
        InitializeComponent();
        // Keep a note of anything that would otherwise close the window without a trace.
        UnhandledException += (_, e) => CrashLog.Write(e.Exception);
        AppDomain.CurrentDomain.UnhandledException += (_, e) => CrashLog.Write(e.ExceptionObject as Exception);
        TaskScheduler.UnobservedTaskException += (_, e) => CrashLog.Write(e.Exception);
    }

    protected override void OnLaunched(LaunchActivatedEventArgs args)
    {
        var ui = Microsoft.UI.Dispatching.DispatcherQueue.GetForCurrentThread();
        _store = new SettingsStore(ui);
        _vm = new MainViewModel(_store);
        _window = new MainWindow();
        Window = _window;
        _window.Closed += (_, _) => _store?.Dispose();

        // `--page devices` opens straight on a page (scrolling, behaviour, devices, apps, settings, about).
        var argv = Environment.GetCommandLineArgs();
        var at = Array.IndexOf(argv, "--page");
        if (at >= 0 && at + 1 < argv.Length) _window.ShowPage(argv[at + 1]);
        _window.Activate();

        // Settings are only useful with the engine running.
        if (!Core.IsRunning) Core.Start();
    }

    /// <summary>A second launch asked us to come to the front.</summary>
    public static void BringToFront() => Window?.BringToFront();
}
