using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Makhon.Settings.Models;

namespace Makhon.Settings.Services;

/// <summary>One-file backup of everything Makhon keeps: settings.json plus the app theme.
/// Import also accepts a bare settings.json.</summary>
internal static class Backup
{
    public const string Extension = ".json";

    public static string Export(SettingsModel settings, int themeIndex)
    {
        var root = new JsonObject
        {
            ["makhonBackup"] = 1,
            ["exported"] = DateTime.Now.ToString("yyyy-MM-dd HH:mm"),
            ["appearance"] = Appearance.NameOf(themeIndex),
            ["settings"] = JsonNode.Parse(JsonSerializer.Serialize(settings, MakhonJson.Default.SettingsModel)),
        };
        using var stream = new MemoryStream();
        using (var writer = new Utf8JsonWriter(stream, new JsonWriterOptions { Indented = true }))
            root.WriteTo(writer);
        return Encoding.UTF8.GetString(stream.ToArray());
    }

    public sealed record Result(SettingsModel? Settings, int? ThemeIndex, string? Error);

    public static Result Read(string text)
    {
        JsonNode? node;
        try
        {
            node = JsonNode.Parse(text, documentOptions: new JsonDocumentOptions
            {
                AllowTrailingCommas = true,
                CommentHandling = JsonCommentHandling.Skip,
            });
        }
        catch
        {
            return new(null, null, "This file isn't valid JSON.");
        }
        if (node is not JsonObject obj) return new(null, null, "This isn't a Makhon settings file.");

        // A backup holds the settings under "settings"; a plain settings.json is the settings.
        var settingsNode = obj["settings"] as JsonObject
            ?? (obj.ContainsKey("profile") || obj.ContainsKey("apps") || obj.ContainsKey("devices") ? obj : null);
        if (settingsNode is null) return new(null, null, "This isn't a Makhon settings file.");

        SettingsModel? model;
        try { model = settingsNode.Deserialize(MakhonJson.Default.SettingsModel); }
        catch (Exception e) { return new(null, null, $"Some settings in this file couldn't be read. {e.Message}"); }
        if (model is null) return new(null, null, "This isn't a Makhon settings file.");

        int? theme = obj["appearance"] is JsonValue v && v.TryGetValue<string>(out var name) ? Appearance.IndexOf(name) : null;
        return new(model, theme, null);
    }
}
