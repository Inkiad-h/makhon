using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;

namespace Makhon.Settings.Services;

/// <summary>Light or dark for this window. "system" (the default) follows Windows' own
/// "Choose your mode" setting live. Kept in its own small file next to settings.json: it's
/// a preference of this window, not something the engine needs to read.</summary>
internal static class Appearance
{
    private static readonly string[] Names = ["system", "light", "dark"];

    private static string FilePath => Path.Combine(SettingsStore.Folder, "appearance.txt");

    public static string NameOf(int index) => Names[Math.Clamp(index, 0, Names.Length - 1)];

    /// <summary>Index of "system", "light" or "dark"; null for anything else.</summary>
    public static int? IndexOf(string? name)
    {
        var i = Array.IndexOf(Names, name?.Trim().ToLowerInvariant());
        return i < 0 ? null : i;
    }

    /// <summary>0 = follow Windows, 1 = light, 2 = dark.</summary>
    public static int Load()
    {
        try
        {
            var index = Array.IndexOf(Names, File.ReadAllText(FilePath).Trim().ToLowerInvariant());
            return index < 0 ? 0 : index;
        }
        catch
        {
            return 0;
        }
    }

    public static void Save(int index)
    {
        try
        {
            Directory.CreateDirectory(SettingsStore.Folder);
            File.WriteAllText(FilePath, Names[Math.Clamp(index, 0, Names.Length - 1)]);
        }
        catch
        {
            // Not worth bothering anyone about; the choice still applies until the window closes.
        }
    }

    public static void Apply(Window window, int index)
    {
        if (window.Content is FrameworkElement root)
        {
            root.RequestedTheme = index switch
            {
                1 => ElementTheme.Light,
                2 => ElementTheme.Dark,
                _ => ElementTheme.Default,
            };
        }
        // The caption buttons (minimise, maximise, close) are drawn by Windows, not XAML.
        window.AppWindow.TitleBar.PreferredTheme = index switch
        {
            1 => TitleBarTheme.Light,
            2 => TitleBarTheme.Dark,
            _ => TitleBarTheme.UseDefaultAppMode,
        };
    }
}
