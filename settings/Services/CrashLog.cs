namespace Makhon.Settings.Services;

/// <summary>Appends unhandled exceptions to %LOCALAPPDATA%\Makhon\settings-crash.log.</summary>
internal static class CrashLog
{
    public static void Write(Exception? e)
    {
        if (e is null) return;
        try
        {
            var dir = Environment.GetEnvironmentVariable("MAKHON_CONFIG_DIR") is { Length: > 0 } d
                ? d
                : Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Makhon");
            Directory.CreateDirectory(dir);
            File.AppendAllText(Path.Combine(dir, "settings-crash.log"), $"{DateTime.Now:yyyy-MM-dd HH:mm:ss}  {e}\n\n");
        }
        catch
        {
            // Nowhere left to report it.
        }
    }
}
