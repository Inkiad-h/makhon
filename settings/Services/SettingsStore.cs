using System.Text.Json;
using Makhon.Settings.Models;
using Microsoft.UI.Dispatching;

namespace Makhon.Settings.Services;

/// <summary>Loads and saves %APPDATA%\Makhon\settings.json. Saves are debounced and atomic
/// (temp file + rename), then the core is told to reload. Changes made elsewhere (the tray
/// menu) are picked up with a file watcher.</summary>
internal sealed class SettingsStore : IDisposable
{
    private readonly DispatcherQueue _ui;
    private readonly DispatcherQueueTimer _saveTimer;
    private readonly FileSystemWatcher? _watcher;
    private string _lastText = "";

    public SettingsModel Current { get; private set; } = new();

    /// <summary>Raised on the UI thread when the file was changed by someone else.</summary>
    public event Action? ChangedExternally;

    public static string Folder
    {
        get
        {
            var overrideDir = Environment.GetEnvironmentVariable("MAKHON_CONFIG_DIR");
            if (!string.IsNullOrEmpty(overrideDir)) return overrideDir;
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "Makhon");
        }
    }

    public static string FilePath => Path.Combine(Folder, "settings.json");

    public SettingsStore(DispatcherQueue ui)
    {
        _ui = ui;
        _saveTimer = ui.CreateTimer();
        _saveTimer.Interval = TimeSpan.FromMilliseconds(250);
        _saveTimer.IsRepeating = false;
        _saveTimer.Tick += (_, _) => SaveNow();

        Directory.CreateDirectory(Folder);
        Current = Read(attempts: 40) ?? StartOver();
        if (!File.Exists(FilePath)) SaveNow();

        try
        {
            _watcher = new FileSystemWatcher(Folder, "settings.json")
            {
                NotifyFilter = NotifyFilters.LastWrite | NotifyFilters.FileName | NotifyFilters.Size,
                EnableRaisingEvents = true,
            };
            _watcher.Changed += OnFileEvent;
            _watcher.Renamed += OnFileEvent;
            _watcher.Created += OnFileEvent;
        }
        catch
        {
            _watcher = null;
        }
    }

    /// <summary>Defaults, because there is no settings file or it can't be read. If there is one,
    /// keep a copy: the next change would write over it.</summary>
    private static SettingsModel StartOver()
    {
        try
        {
            if (File.Exists(FilePath)) File.Copy(FilePath, FilePath + ".unreadable", overwrite: true);
        }
        catch (Exception e)
        {
            CrashLog.Write(e);
        }
        return new SettingsModel();
    }

    private SettingsModel? Read(int attempts = 3)
    {
        for (var attempt = 0; attempt < attempts; attempt++)
        {
            try
            {
                var text = File.ReadAllText(FilePath);
                var model = JsonSerializer.Deserialize(text, MakhonJson.Default.SettingsModel);
                if (model is not null)
                {
                    _lastText = text;
                    return model;
                }
            }
            catch (FileNotFoundException)
            {
                return null;
            }
            catch
            {
                Thread.Sleep(50); // mid-write by the core; try again
            }
        }
        return null;
    }

    private void OnFileEvent(object sender, FileSystemEventArgs e)
    {
        _ui.TryEnqueue(() =>
        {
            string text;
            try { text = File.ReadAllText(FilePath); }
            catch { return; }
            if (text == _lastText || _saveTimer.IsRunning) return;
            var model = Read();
            if (model is null) return;
            Current = model;
            ChangedExternally?.Invoke();
        });
    }

    /// <summary>Swap in a whole new set of settings (import), save, and refresh the window.</summary>
    public void Replace(SettingsModel model)
    {
        Current = model;
        SaveNow();
        ChangedExternally?.Invoke();
    }

    /// <summary>Call after changing <see cref="Current"/>.</summary>
    public void ScheduleSave()
    {
        _saveTimer.Stop();
        _saveTimer.Start();
    }

    public void SaveNow()
    {
        _saveTimer.Stop();
        var text = JsonSerializer.Serialize(Current, MakhonJson.Default.SettingsModel);
        if (text == _lastText) return;
        try
        {
            Directory.CreateDirectory(Folder);
            var tmp = FilePath + ".tmp";
            File.WriteAllText(tmp, text);
            File.Move(tmp, FilePath, overwrite: true);
            _lastText = text;
            Core.Post(Core.ReloadSettings);
        }
        catch
        {
            // Disk full / locked: the next change tries again.
        }
    }

    public void Dispose()
    {
        SaveNow();
        _watcher?.Dispose();
    }
}
