using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Text.Json;
using Makhon.Settings.Models;

namespace Makhon.Settings.Services;

/// <summary>Talks to the running core (makhon.exe): find it, start it, post it messages,
/// read the state file it writes.</summary>
internal static partial class Core
{
    private const string WindowClass = "Makhon.Core";
    private const uint WM_APP = 0x8000;
    public const uint ReloadSettings = WM_APP + 0x100;
    public const uint Quit = WM_APP + 0x102;
    public const uint TogglePause = WM_APP + 0x103;
    public const uint WriteState = WM_APP + 0x104;

    [LibraryImport("user32.dll", EntryPoint = "FindWindowW", StringMarshalling = StringMarshalling.Utf16)]
    private static partial nint FindWindow(string? className, string? windowName);

    [LibraryImport("user32.dll", EntryPoint = "PostMessageW")]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static partial bool PostMessage(nint hwnd, uint msg, nint wparam, nint lparam);

    public static bool IsRunning => FindWindow(WindowClass, null) != 0;

    public static bool Post(uint message)
    {
        var hwnd = FindWindow(WindowClass, null);
        return hwnd != 0 && PostMessage(hwnd, message, 0, 0);
    }

    /// <summary>makhon.exe next to this app (or one folder up when the settings app lives in
    /// a "settings" subfolder).</summary>
    public static string? CoreExe()
    {
        var dir = AppContext.BaseDirectory;
        foreach (var candidate in new[] { Path.Combine(dir, "makhon.exe"), Path.Combine(dir, "..", "makhon.exe") })
        {
            if (File.Exists(candidate)) return Path.GetFullPath(candidate);
        }
        return null;
    }

    public static bool Start()
    {
        var exe = CoreExe();
        if (exe is null) return false;
        try
        {
            Process.Start(new ProcessStartInfo(exe, "--background") { UseShellExecute = false });
            return true;
        }
        catch
        {
            return false;
        }
    }

    public static string StateDir
    {
        get
        {
            var overrideDir = Environment.GetEnvironmentVariable("MAKHON_CONFIG_DIR");
            if (!string.IsNullOrEmpty(overrideDir)) return overrideDir;
            return Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Makhon");
        }
    }

    public static StateModel? ReadState()
    {
        try
        {
            var text = File.ReadAllText(Path.Combine(StateDir, "state.json"));
            return JsonSerializer.Deserialize(text, MakhonJson.Default.StateModel);
        }
        catch
        {
            return null;
        }
    }

    private static readonly string[] OtherSmoothers = ["SmoothScroll", "smooth-scroller", "SmoothScrollGUI"];

    /// <summary>Other scroll smoothers that are running (they would smooth twice).</summary>
    public static IReadOnlyList<string> Conflicts()
    {
        var found = new List<string>();
        foreach (var name in OtherSmoothers)
        {
            try
            {
                var procs = Process.GetProcessesByName(name);
                if (procs.Length > 0) found.Add(name + ".exe");
                foreach (var p in procs) p.Dispose();
            }
            catch
            {
                // ignore
            }
        }
        return found;
    }
}
