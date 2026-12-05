using System.Diagnostics;
using Makhon.Settings.Services;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;

namespace Makhon.Settings.Pages;

public sealed partial class SettingsPage : Page
{
    public MainViewModel VM => App.VM;

    public SettingsPage()
    {
        InitializeComponent();
    }

    public string EngineText(bool running) =>
        running ? "Running in the background. Quitting stops smoothing until you start it again." : "Not running, so scrolling isn't smoothed.";

    private void Start_Click(object sender, RoutedEventArgs e)
    {
        Core.Start();
        DispatcherQueue.TryEnqueue(async () => { await Task.Delay(800); VM.RefreshStatus(); });
    }

    private void Quit_Click(object sender, RoutedEventArgs e)
    {
        Core.Post(Core.Quit);
        DispatcherQueue.TryEnqueue(async () => { await Task.Delay(800); VM.RefreshStatus(); });
    }

    private void OpenFolder_Click(object sender, RoutedEventArgs e)
    {
        try { Process.Start(new ProcessStartInfo("explorer.exe", $"/select,\"{SettingsStore.FilePath}\"") { UseShellExecute = true }); }
        catch { /* ignore */ }
    }

    // ---- backup -----------------------------------------------------------------------------

    private void Tell(InfoBarSeverity severity, string title, string message)
    {
        BackupInfo.Severity = severity;
        BackupInfo.Title = title;
        BackupInfo.Message = message;
        BackupInfo.IsOpen = true;
    }

    private static IntPtr? Owner() =>
        App.Window is { } w ? (IntPtr)Microsoft.UI.Win32Interop.GetWindowFromWindowId(w.AppWindow.Id) : null;

    private async void Export_Click(object sender, RoutedEventArgs e)
    {
        try { await Export(); }
        catch (Exception ex) { CrashLog.Write(ex); Tell(InfoBarSeverity.Error, "Couldn't export", ex.Message); }
    }

    private async Task Export()
    {
        await Task.Yield(); // open the dialog after the click has finished, not inside it
        if (Owner() is not { } owner) return;
        var path = FileDialog.Save(owner, "Export Makhon settings", $"Makhon settings {DateTime.Now:yyyy-MM-dd}", "Makhon settings", Backup.Extension);
        if (path is null) return;
        try
        {
            await File.WriteAllTextAsync(path, VM.ExportBackup());
            Tell(InfoBarSeverity.Success, "Exported", Path.GetFileName(path));
        }
        catch (Exception ex)
        {
            Tell(InfoBarSeverity.Error, "Couldn't export", ex.Message);
        }
    }

    private async void Import_Click(object sender, RoutedEventArgs e)
    {
        try { await Import(); }
        catch (Exception ex) { CrashLog.Write(ex); Tell(InfoBarSeverity.Error, "Couldn't import", ex.Message); }
    }

    private async Task Import()
    {
        await Task.Yield(); // open the dialog after the click has finished, not inside it
        if (Owner() is not { } owner) return;
        var path = FileDialog.Open(owner, "Import Makhon settings", "Makhon settings", Backup.Extension);
        if (path is null) return;

        var confirm = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "Replace all settings?",
            Content = $"Everything in Makhon will be set from \"{Path.GetFileName(path)}\", including per-app and per-mouse rules. You can't undo this, so export first if you might want your current settings back.",
            PrimaryButtonText = "Import",
            CloseButtonText = "Cancel",
            DefaultButton = ContentDialogButton.Close,
        };
        if (await confirm.ShowAsync() != ContentDialogResult.Primary) return;

        string text;
        try { text = await File.ReadAllTextAsync(path); }
        catch (Exception ex)
        {
            Tell(InfoBarSeverity.Error, "Couldn't import", ex.Message);
            return;
        }
        if (VM.ImportBackup(text) is string error)
            Tell(InfoBarSeverity.Error, "Couldn't import", error);
        else
            Tell(InfoBarSeverity.Success, "Imported", $"Settings from {Path.GetFileName(path)} are now in use.");
    }
}
