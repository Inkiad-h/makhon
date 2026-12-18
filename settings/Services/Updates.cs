using System.Diagnostics;
using System.Text.Json;
using Makhon.Settings.Models;
using Microsoft.Win32;

namespace Makhon.Settings.Services;

/// <summary>Updates from GitHub. This window never goes online itself: it runs
/// `makhon.exe --update ...` (core/src/update.rs), which does the work and reports in
/// update.json.</summary>
internal static class Updates
{
    private const string Releases = "https://github.com/Inkiad-h/makhon/releases";
    private const string MutexName = @"Local\Makhon.Update";
    private const string UninstallKey =
        @"Software\Microsoft\Windows\CurrentVersion\Uninstall\{6F0C2E7A-8B9B-4C5E-9E2B-4D61A3B7C0F1}_is1";

    public static readonly Uri PrivacyPolicy = new("https://github.com/Inkiad-h/makhon/blob/main/PRIVACY.md");

    public static string Version { get; } = typeof(Updates).Assembly.GetName().Version?.ToString(3) ?? "";

    /// <summary>Put here by the installer, so it can update itself. An unzipped copy only
    /// tells you about updates.</summary>
    public static bool CanInstall { get; } = Installed();

    private static bool Installed()
    {
        try
        {
            using var key = Registry.CurrentUser.OpenSubKey(UninstallKey);
            return Core.CoreExe() is { } exe
                && key?.GetValue("InstallLocation") is string at
                && string.Equals(at.TrimEnd('\\'), Path.GetDirectoryName(exe), StringComparison.OrdinalIgnoreCase);
        }
        catch
        {
            return false;
        }
    }

    /// <summary>A check, download or installation is going on.</summary>
    public static bool Busy
    {
        get
        {
            if (!Mutex.TryOpenExisting(MutexName, out var mutex)) return false;
            mutex.Dispose();
            return true;
        }
    }

    public static UpdateModel Read()
    {
        try
        {
            var text = File.ReadAllText(Path.Combine(Core.StateDir, "update.json"));
            return JsonSerializer.Deserialize(text, MakhonJson.Default.UpdateModel) ?? new();
        }
        catch
        {
            return new();
        }
    }

    public static bool IsNewer(string version) =>
        System.Version.TryParse(version, out var v) && System.Version.TryParse(Version, out var mine) && v > mine;

    public static bool Run(params string[] args)
    {
        if (Core.CoreExe() is not { } exe) return false;
        try
        {
            // Not from the app's own folder: an update has to be able to replace it.
            var start = new ProcessStartInfo(exe) { UseShellExecute = false, WorkingDirectory = Path.GetTempPath() };
            start.ArgumentList.Add("--update");
            foreach (var arg in args) start.ArgumentList.Add(arg);
            Process.Start(start)?.Dispose();
            return true;
        }
        catch
        {
            return false;
        }
    }

    public static Uri PageFor(string version) =>
        new(System.Version.TryParse(version, out _) ? $"{Releases}/tag/v{version}" : $"{Releases}/latest");
}
