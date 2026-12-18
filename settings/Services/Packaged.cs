using System.Runtime.InteropServices;
using Windows.ApplicationModel;

namespace Makhon.Settings.Services;

/// <summary>The Microsoft Store build runs from an MSIX package. Two things differ there:
/// "Start with Windows" is the package's startup task (the core can't use the Run registry
/// key inside a package), and files the app writes under AppData really live in the
/// package's own folder, which Explorer has to be pointed at.</summary>
internal static partial class Packaged
{
    private const int AppModelErrorNoPackage = 15700;

    /// <summary>Must match the TaskId in store\Package.appxmanifest.</summary>
    private const string StartupTaskId = "MakhonStartup";

    [LibraryImport("kernel32.dll")]
    private static partial int GetCurrentPackageFullName(ref uint length, nint buffer);

    public static bool IsPackaged { get; } = Check();

    private static bool Check()
    {
        uint length = 0;
        return GetCurrentPackageFullName(ref length, 0) != AppModelErrorNoPackage;
    }

    /// <summary>Switch the startup task on or off. Returns whether it is on afterwards and
    /// whether Windows Settings (the user or a policy) has turned it off.</summary>
    public static async Task<(bool On, bool BlockedByWindows)> SetStartupAsync(bool on)
    {
        try
        {
            var task = await StartupTask.GetAsync(StartupTaskId);
            var state = task.State;
            if (on && state == StartupTaskState.Disabled)
            {
                state = await task.RequestEnableAsync();
            }
            else if (!on && state == StartupTaskState.Enabled)
            {
                task.Disable();
                state = task.State;
            }
            var isOn = state is StartupTaskState.Enabled or StartupTaskState.EnabledByPolicy;
            var blocked = state is StartupTaskState.DisabledByUser or StartupTaskState.DisabledByPolicy;
            return (isOn, blocked);
        }
        catch
        {
            return (on, false);
        }
    }

    /// <summary>Where a file under %APPDATA% or %LOCALAPPDATA% really is: inside the package
    /// that is LocalCache\Roaming or LocalCache\Local of the package's data folder.</summary>
    public static string RealPath(string path)
    {
        if (!IsPackaged) return path;
        try
        {
            var cache = Windows.Storage.ApplicationData.Current.LocalCacheFolder.Path;
            foreach (var (folder, name) in new[]
            {
                (Environment.SpecialFolder.ApplicationData, "Roaming"),
                (Environment.SpecialFolder.LocalApplicationData, "Local"),
            })
            {
                var root = Environment.GetFolderPath(folder).TrimEnd('\\') + "\\";
                if (!path.StartsWith(root, StringComparison.OrdinalIgnoreCase)) continue;
                var redirected = Path.Combine(cache, name, path[root.Length..]);
                if (File.Exists(redirected) || Directory.Exists(redirected)) return redirected;
            }
        }
        catch
        {
            // fall back to the path as given
        }
        return path;
    }
}
