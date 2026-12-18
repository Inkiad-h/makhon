using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.Json.Serialization;

namespace Makhon.Settings.Models;

// Mirrors core/src/settings.rs. Unknown fields are kept (JsonExtensionData) so a newer
// core's settings survive a round trip through an older settings app and vice versa.

public sealed class ProfileModel
{
    public string Feel { get; set; } = "balanced";
    public double Distance { get; set; } = 100;
    public double GlideMs { get; set; } = 220;
    public string Curve { get; set; } = "spring";
    public bool Acceleration { get; set; } = true;
    public double AccelMax { get; set; } = 3;
    public double AccelSensitivity { get; set; } = 0.5;
    public bool Momentum { get; set; }
    public double MomentumFriction { get; set; } = 0.5;
    public bool ReverseVertical { get; set; }
    public bool ReverseHorizontal { get; set; }
    public bool HorizontalSmoothing { get; set; } = true;
    public bool ShiftForHorizontal { get; set; } = true;
    public bool PrecisionEnabled { get; set; } = true;
    public double PrecisionFactor { get; set; } = 0.25;
    public bool FastEnabled { get; set; } = true;
    public double FastFactor { get; set; } = 4;
    public string Output { get; set; } = "auto";

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

public sealed class BehaviorModel
{
    public bool StopOnClick { get; set; } = true;
    public string OnLeaveWindow { get; set; } = "stop";
    public bool AutoOffFullscreen { get; set; } = true;
    public bool SmoothHighResWheels { get; set; } = true;

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

/// <summary>Keys held while turning the wheel, e.g. "Alt" or "Ctrl+Shift". Exact match.</summary>
public sealed class KeysModel
{
    public string Precise { get; set; } = "Alt";
    public string Fast { get; set; } = "Win";
    public string Sideways { get; set; } = "Shift";

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

public sealed class DeviceRuleModel
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    public bool Enabled { get; set; } = true;
    public double Distance { get; set; } = 100;

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

public sealed class AppRuleModel
{
    public string Exe { get; set; } = "";
    public string Name { get; set; } = "";
    public bool Enabled { get; set; } = true;
    public JsonObject Overrides { get; set; } = new();

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

public sealed class SettingsModel
{
    public int Version { get; set; } = 1;
    public bool Enabled { get; set; } = true;
    public bool LaunchAtLogin { get; set; } = true;
    public bool ShowTrayIcon { get; set; } = true;
    public string PauseHotkey { get; set; } = "";
    public string ToggleAppHotkey { get; set; } = "";
    public string NextFeelHotkey { get; set; } = "";
    /// <summary>"off" (never goes online), "notify" or "auto".</summary>
    public string Updates { get; set; } = "off";
    /// <summary>The offer to turn on automatic updates has been answered.</summary>
    public bool UpdatesAsked { get; set; }
    public KeysModel Keys { get; set; } = new();
    public ProfileModel Profile { get; set; } = new();
    public BehaviorModel Behavior { get; set; } = new();
    public List<DeviceRuleModel> Devices { get; set; } = new();
    public List<AppRuleModel> Apps { get; set; } = new();

    [JsonExtensionData] public Dictionary<string, JsonElement>? Extra { get; set; }
}

// state.json, written by the core for this app to read.
public sealed class StateDevice
{
    public string Id { get; set; } = "";
    public string Name { get; set; } = "";
    public bool WheelSeen { get; set; }
}

public sealed class StateApp
{
    public string Exe { get; set; } = "";
    public string Path { get; set; } = "";
}

public sealed class StateModel
{
    public int Version { get; set; }
    public string CoreVersion { get; set; } = "";
    public int Pid { get; set; }
    public bool Enabled { get; set; }
    public List<StateDevice> Devices { get; set; } = new();
    public List<StateApp> RecentApps { get; set; } = new();
    /// <summary>Shortcuts Windows refused because something else has them: "pause", "app", "feel".</summary>
    public List<string> HotkeysTaken { get; set; } = new();
    public JsonObject? Stats { get; set; }
}

/// <summary>update.json, written by `makhon.exe --update` (core/src/update.rs).</summary>
public sealed class UpdateModel
{
    public string Status { get; set; } = "";
    public string Version { get; set; } = "";
    public string From { get; set; } = "";
    public int Progress { get; set; }
    public string Error { get; set; } = "";
    public long CheckedAt { get; set; }
}

[JsonSourceGenerationOptions(
    PropertyNamingPolicy = JsonKnownNamingPolicy.CamelCase,
    WriteIndented = true,
    ReadCommentHandling = JsonCommentHandling.Skip,
    AllowTrailingCommas = true,
    NumberHandling = JsonNumberHandling.AllowReadingFromString)]
[JsonSerializable(typeof(SettingsModel))]
[JsonSerializable(typeof(StateModel))]
[JsonSerializable(typeof(UpdateModel))]
internal partial class MakhonJson : JsonSerializerContext;
