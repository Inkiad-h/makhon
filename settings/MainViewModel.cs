using System.Collections.ObjectModel;
using System.ComponentModel;
using System.Text.Json;
using System.Text.Json.Nodes;
using CommunityToolkit.Mvvm.ComponentModel;
using Makhon.Settings.Models;
using Makhon.Settings.Services;

namespace Makhon.Settings;

/// <summary>Every setting the UI shows. Changing a property writes it into the settings
/// model and schedules a save; the core picks the file up within a moment.</summary>
public sealed partial class MainViewModel : ObservableObject
{
    private readonly SettingsStore _store;
    private bool _loading;
    private bool _applyingPreset;

    internal MainViewModel(SettingsStore store)
    {
        _store = store;
        _store.ChangedExternally += () =>
        {
            Load();
            RefreshLists();
        };
        Load();
        ThemeIndex = Appearance.Load();
        _themeReady = true;
        if (Packaged.IsPackaged) _ = SyncStartupTaskAsync();
    }

    // ---- start with Windows (Store package only) --------------------------------------------

    public const string LaunchAtLoginNormal = "Makhon runs quietly in the background from sign-in.";

    [ObservableProperty] public partial string LaunchAtLoginDescription { get; set; } = LaunchAtLoginNormal;

    /// <summary>In the Store package the switch drives the package's startup task. Once
    /// Windows Settings has turned the task off, only Windows Settings can turn it back on.</summary>
    private async Task SyncStartupTaskAsync()
    {
        var (on, blocked) = await Packaged.SetStartupAsync(LaunchAtLogin);
        LaunchAtLoginDescription = blocked
            ? "Turned off in Windows Settings > Apps > Startup. Turn Makhon on there to start it at sign-in."
            : LaunchAtLoginNormal;
        if (on != LaunchAtLogin) LaunchAtLogin = on;
    }

    // ---- appearance (this window only; not part of settings.json) ---------------------------

    private readonly bool _themeReady;

    /// <summary>0 = follow Windows, 1 = light, 2 = dark.</summary>
    [ObservableProperty] public partial int ThemeIndex { get; set; }

    partial void OnThemeIndexChanged(int value)
    {
        if (!_themeReady) return;
        Appearance.Save(value);
        if (App.Window is { } window) Appearance.Apply(window, value);
    }

    // ---- updates ----------------------------------------------------------------------------

    private static readonly string[] UpdateKeys = ["off", "notify", "auto"];

    public string[] UpdateChoices { get; } = Updates.CanInstall
        ? ["Off", "Tell me", "Install automatically"]
        : ["Off", "Tell me"];

    public string UpdateHeader { get; } = $"Makhon {Updates.Version}";

    public string UpdateChoiceText { get; } = Updates.CanInstall
        ? "Off means Makhon never goes online by itself. Otherwise it asks GitHub once a day, and installs while you're away from the PC."
        : "Off means Makhon never goes online by itself. Otherwise it asks GitHub once a day.";

    [ObservableProperty] public partial int UpdatesIndex { get; set; }
    [ObservableProperty] public partial string UpdateText { get; set; } = "";
    [ObservableProperty] public partial string UpdateAction { get; set; } = "Check for updates";
    [ObservableProperty] public partial bool UpdateBusy { get; set; }
    /// <summary>A newer version is on offer.</summary>
    [ObservableProperty] public partial bool UpdateOffered { get; set; }

    /// <summary>When the last check found this is the newest version (Unix time); 0 if it didn't.</summary>
    [ObservableProperty] public partial long UpToDateAt { get; set; }
    public string UpToDateText { get; } = $"You have the latest version, {Updates.Version}.";

    /// <summary>Show the offer to turn on automatic updates: until it is answered, or the
    /// choice is made in Settings.</summary>
    [ObservableProperty] public partial bool OfferAutoUpdates { get; set; }

    public string OfferAutoUpdatesText { get; } = "Automatic updates are off, so Makhon never goes online by itself. If you turn them on, it connects only to GitHub, once a day, to "
        + (Updates.CanInstall ? "check for a new version and download it." : "check for a new version.")
        + " You can change this any time in Settings.";

    public void AnswerOffer(bool turnOn)
    {
        _store.Current.UpdatesAsked = true;
        OfferAutoUpdates = false;
        if (turnOn) UpdatesIndex = UpdateChoices.Length - 1;
        Save();
    }

    private string _updateVersion = "";

    private int UpdateIndexOf(string? key) => Math.Min(IndexOf(UpdateKeys, key), UpdateChoices.Length - 1);

    public void RefreshUpdate()
    {
        var u = Updates.Read();
        UpdateBusy = Updates.Busy;
        UpdateOffered = !UpdateBusy && Updates.IsNewer(u.Version);
        _updateVersion = u.Version;
        UpdateAction = !UpdateOffered ? "Check for updates"
            : Updates.CanInstall ? $"Update to {u.Version}"
            : $"Get {u.Version}";
        UpdateText = DescribeUpdate(u);
        // While it checks again, keep what the last check found.
        if (!UpdateBusy) UpToDateAt = u.Status == "current" ? u.CheckedAt : 0;
    }

    private string DescribeUpdate(UpdateModel u)
    {
        if (UpdateBusy)
            return u.Status switch
            {
                "downloading" => $"Downloading {u.Version}: {u.Progress}%",
                "installing" => $"Installing {u.Version}. This window closes and comes back.",
                _ => "Checking GitHub\u2026",
            };
        if (u.Status == "failed" && u.Error.Length > 0) return u.Error;
        if (UpdateOffered)
            return Updates.CanInstall
                ? $"Makhon {u.Version} is available. Updating closes Makhon for a few seconds and keeps all your settings."
                : $"Makhon {u.Version} is available. Download it and unzip it over this copy; your settings are stored elsewhere and stay.";
        if (u.Status == "updated" && u.Version == Updates.Version) return $"Updated from {u.From}. Your settings were kept.";
        if (u.Status is not ("current" or "updated")) return "Not checked for updates yet.";
        var at = DateTimeOffset.FromUnixTimeSeconds(u.CheckedAt).LocalDateTime;
        return $"Last checked {(at.Date == DateTime.Today ? "today" : at.ToString("d MMMM"))} at {at:t}.";
    }

    /// <summary>The button: check, or get the version on offer. Returns a page to open, if any.</summary>
    public Uri? RunUpdate()
    {
        if (UpdateOffered && !Updates.CanInstall) return Updates.PageFor(_updateVersion);
        if (UpdateOffered)
        {
            _store.SaveNow();
            if (!Updates.Run("install", "--reopen")) UpdateText = "Couldn't start the update.";
            else UpdateBusy = true;
        }
        else if (!Updates.Run("check")) UpdateText = "Couldn't start the check.";
        else UpdateBusy = true;
        return null;
    }

    public Uri UpdatePage() => Updates.PageFor(_updateVersion);

    // ---- backup -----------------------------------------------------------------------------

    /// <summary>Everything as one file: settings.json plus the app theme.</summary>
    public string ExportBackup()
    {
        _store.SaveNow();
        return Backup.Export(_store.Current, ThemeIndex);
    }

    /// <summary>Replace all settings from a backup (or a bare settings.json). Returns an error, or null.</summary>
    public string? ImportBackup(string text)
    {
        var result = Backup.Read(text);
        if (result.Settings is null) return result.Error;
        _store.Replace(result.Settings);
        if (result.ThemeIndex is int theme) ThemeIndex = theme;
        return null;
    }

    // ---- presets ----------------------------------------------------------------------------

    public static readonly string[] FeelNames = ["Snappy", "Balanced", "Glide", "Custom"];
    private static readonly string[] FeelKeys = ["snappy", "balanced", "glide", "custom"];

    private sealed record Preset(double GlideMs, int Curve, bool Accel, double AccelMax, double Sens, bool Momentum, double Friction);

    private static readonly Preset[] Presets =
    [
        new(120, 1, true, 2.0, 0.5, false, 0.5),
        new(220, 0, true, 3.0, 0.5, false, 0.5),
        new(380, 0, true, 4.0, 0.6, false, 0.4),
    ];

    // ---- global -----------------------------------------------------------------------------

    [ObservableProperty] public partial bool Enabled { get; set; }
    [ObservableProperty] public partial bool LaunchAtLogin { get; set; }
    [ObservableProperty] public partial bool ShowTrayIcon { get; set; }
    [ObservableProperty] public partial string PauseHotkey { get; set; } = "";
    [ObservableProperty] public partial string ToggleAppHotkey { get; set; } = "";
    [ObservableProperty] public partial string NextFeelHotkey { get; set; } = "";

    // Keys held with the wheel ("Alt", "Ctrl+Shift"...).
    [ObservableProperty] public partial string PreciseKeys { get; set; } = "Alt";
    [ObservableProperty] public partial string FastKeys { get; set; } = "Win";
    [ObservableProperty] public partial string SidewaysKeys { get; set; } = "Shift";

    // ---- profile ----------------------------------------------------------------------------

    [ObservableProperty] public partial int FeelIndex { get; set; }
    [ObservableProperty] public partial double Distance { get; set; }
    [ObservableProperty] public partial double GlideMs { get; set; }
    [ObservableProperty] public partial int CurveIndex { get; set; }
    [ObservableProperty] public partial bool Acceleration { get; set; }
    [ObservableProperty] public partial double AccelMax { get; set; }
    [ObservableProperty] public partial double AccelSensitivity { get; set; }
    [ObservableProperty] public partial bool Momentum { get; set; }
    [ObservableProperty] public partial double MomentumFriction { get; set; }
    [ObservableProperty] public partial bool ReverseVertical { get; set; }
    [ObservableProperty] public partial bool ReverseHorizontal { get; set; }
    [ObservableProperty] public partial bool HorizontalSmoothing { get; set; }
    [ObservableProperty] public partial bool ShiftForHorizontal { get; set; }
    [ObservableProperty] public partial bool PrecisionEnabled { get; set; }
    [ObservableProperty] public partial double PrecisionPercent { get; set; }
    [ObservableProperty] public partial bool FastEnabled { get; set; }
    [ObservableProperty] public partial double FastFactor { get; set; }
    [ObservableProperty] public partial int OutputIndex { get; set; }

    // ---- behaviour --------------------------------------------------------------------------

    [ObservableProperty] public partial bool StopOnClick { get; set; }
    [ObservableProperty] public partial int LeaveIndex { get; set; }
    [ObservableProperty] public partial bool AutoOffFullscreen { get; set; }
    [ObservableProperty] public partial bool SmoothHighResWheels { get; set; }

    // ---- status -----------------------------------------------------------------------------

    [ObservableProperty] public partial bool CoreRunning { get; set; }
    [ObservableProperty] public partial string ConflictText { get; set; } = "";
    [ObservableProperty] public partial string StatsText { get; set; } = "";
    // A shortcut Windows wouldn't give Makhon (another app, or Windows, already has it).
    [ObservableProperty] public partial bool PauseHotkeyTaken { get; set; }
    [ObservableProperty] public partial bool ToggleAppHotkeyTaken { get; set; }
    [ObservableProperty] public partial bool NextFeelHotkeyTaken { get; set; }

    public ObservableCollection<DeviceItem> Devices { get; } = new();
    public ObservableCollection<AppItem> Apps { get; } = new();
    public List<StateApp> RecentApps { get; private set; } = new();

    internal static readonly string[] OutputKeys = ["auto", "precise", "lines", "notches"];
    internal static readonly string[] SidewaysOutputKeys = ["auto", "horizontal", "shift", "scrollbar"];
    private static readonly string[] CurveKeys = ["spring", "exponential"];
    private static readonly string[] LeaveKeys = ["stop", "continue"];

    private static int IndexOf(string[] keys, string? value, int fallback = 0)
    {
        var i = Array.IndexOf(keys, value?.ToLowerInvariant());
        return i < 0 ? fallback : i;
    }

    private void Load()
    {
        _loading = true;
        var s = _store.Current;
        var p = s.Profile;
        Enabled = s.Enabled;
        LaunchAtLogin = s.LaunchAtLogin;
        ShowTrayIcon = s.ShowTrayIcon;
        UpdatesIndex = UpdateIndexOf(s.Updates);
        OfferAutoUpdates = !s.UpdatesAsked && UpdatesIndex == 0 && !Packaged.IsPackaged;
        PauseHotkey = s.PauseHotkey;
        ToggleAppHotkey = s.ToggleAppHotkey;
        NextFeelHotkey = s.NextFeelHotkey;
        PreciseKeys = s.Keys.Precise;
        FastKeys = s.Keys.Fast;
        SidewaysKeys = s.Keys.Sideways;
        FastEnabled = p.FastEnabled;
        FastFactor = p.FastFactor;
        FeelIndex = IndexOf(FeelKeys, p.Feel, 1);
        Distance = p.Distance;
        GlideMs = p.GlideMs;
        CurveIndex = IndexOf(CurveKeys, p.Curve);
        Acceleration = p.Acceleration;
        AccelMax = p.AccelMax;
        AccelSensitivity = p.AccelSensitivity;
        Momentum = p.Momentum;
        MomentumFriction = p.MomentumFriction;
        ReverseVertical = p.ReverseVertical;
        ReverseHorizontal = p.ReverseHorizontal;
        HorizontalSmoothing = p.HorizontalSmoothing;
        ShiftForHorizontal = p.ShiftForHorizontal;
        PrecisionEnabled = p.PrecisionEnabled;
        PrecisionPercent = Math.Round(p.PrecisionFactor * 100);
        OutputIndex = IndexOf(OutputKeys, p.Output);
        StopOnClick = s.Behavior.StopOnClick;
        LeaveIndex = IndexOf(LeaveKeys, s.Behavior.OnLeaveWindow);
        AutoOffFullscreen = s.Behavior.AutoOffFullscreen;
        SmoothHighResWheels = s.Behavior.SmoothHighResWheels;
        _loading = false;
    }

    private static readonly HashSet<string> FeelProps =
        [nameof(GlideMs), nameof(CurveIndex), nameof(Acceleration), nameof(AccelMax), nameof(AccelSensitivity), nameof(Momentum), nameof(MomentumFriction)];

    // Properties that aren't saved into settings.json.
    private static readonly HashSet<string> StatusProps =
    [
        nameof(CoreRunning), nameof(ConflictText), nameof(UpdateText), nameof(UpdateAction), nameof(UpdateBusy),
        nameof(UpdateOffered), nameof(UpToDateAt), nameof(OfferAutoUpdates), nameof(StatsText), nameof(ThemeIndex),
        nameof(PauseHotkeyTaken), nameof(ToggleAppHotkeyTaken), nameof(NextFeelHotkeyTaken),
        nameof(LaunchAtLoginDescription),
    ];

    protected override void OnPropertyChanged(PropertyChangedEventArgs e)
    {
        base.OnPropertyChanged(e);
        if (_loading || e.PropertyName is null || StatusProps.Contains(e.PropertyName)) return;

        if (e.PropertyName == nameof(FeelIndex) && FeelIndex is >= 0 and < 3 && !_applyingPreset)
        {
            var pr = Presets[FeelIndex];
            _applyingPreset = true;
            GlideMs = pr.GlideMs;
            CurveIndex = pr.Curve;
            Acceleration = pr.Accel;
            AccelMax = pr.AccelMax;
            AccelSensitivity = pr.Sens;
            Momentum = pr.Momentum;
            MomentumFriction = pr.Friction;
            _applyingPreset = false;
        }
        else if (FeelProps.Contains(e.PropertyName) && !_applyingPreset)
        {
            _applyingPreset = true;
            FeelIndex = MatchingPreset();
            _applyingPreset = false;
        }
        else if (e.PropertyName == nameof(LaunchAtLogin) && Packaged.IsPackaged)
        {
            _ = SyncStartupTaskAsync();
        }
        Save();
    }

    private int MatchingPreset()
    {
        for (var i = 0; i < Presets.Length; i++)
        {
            var p = Presets[i];
            if (Math.Abs(p.GlideMs - GlideMs) < 0.5 && p.Curve == CurveIndex && p.Accel == Acceleration
                && Math.Abs(p.AccelMax - AccelMax) < 0.05 && Math.Abs(p.Sens - AccelSensitivity) < 0.01
                && p.Momentum == Momentum && (!Momentum || Math.Abs(p.Friction - MomentumFriction) < 0.01))
                return i;
        }
        return 3;
    }

    private void Save()
    {
        var s = _store.Current;
        var p = s.Profile;
        s.Enabled = Enabled;
        s.LaunchAtLogin = LaunchAtLogin;
        s.ShowTrayIcon = ShowTrayIcon;
        s.PauseHotkey = PauseHotkey ?? "";
        s.ToggleAppHotkey = ToggleAppHotkey ?? "";
        s.NextFeelHotkey = NextFeelHotkey ?? "";
        // An unzipped copy offers fewer choices: don't overwrite "auto" just because it isn't one.
        if (UpdateIndexOf(s.Updates) != UpdatesIndex)
        {
            s.Updates = UpdateKeys[Math.Clamp(UpdatesIndex, 0, UpdateKeys.Length - 1)];
            s.UpdatesAsked = true;
            OfferAutoUpdates = false;
        }
        s.Keys.Precise = PreciseKeys ?? "";
        s.Keys.Fast = FastKeys ?? "";
        s.Keys.Sideways = SidewaysKeys ?? "";
        p.FastEnabled = FastEnabled;
        p.FastFactor = Math.Round(FastFactor, 1);
        p.Feel = FeelKeys[Math.Clamp(FeelIndex, 0, 3)];
        p.Distance = Math.Round(Distance);
        p.GlideMs = Math.Round(GlideMs);
        p.Curve = CurveKeys[Math.Clamp(CurveIndex, 0, 1)];
        p.Acceleration = Acceleration;
        p.AccelMax = Math.Round(AccelMax, 1);
        p.AccelSensitivity = Math.Round(AccelSensitivity, 2);
        p.Momentum = Momentum;
        p.MomentumFriction = Math.Round(MomentumFriction, 2);
        p.ReverseVertical = ReverseVertical;
        p.ReverseHorizontal = ReverseHorizontal;
        p.HorizontalSmoothing = HorizontalSmoothing;
        p.ShiftForHorizontal = ShiftForHorizontal;
        p.PrecisionEnabled = PrecisionEnabled;
        p.PrecisionFactor = Math.Round(PrecisionPercent / 100, 2);
        p.Output = OutputKeys[Math.Clamp(OutputIndex, 0, 3)];
        s.Behavior.StopOnClick = StopOnClick;
        s.Behavior.OnLeaveWindow = LeaveKeys[Math.Clamp(LeaveIndex, 0, 1)];
        s.Behavior.AutoOffFullscreen = AutoOffFullscreen;
        s.Behavior.SmoothHighResWheels = SmoothHighResWheels;
        _store.ScheduleSave();
    }

    public void ResetToDefaults()
    {
        var keepApps = _store.Current.Apps;
        var keepDevices = _store.Current.Devices;
        _store.Current.Profile = new ProfileModel();
        _store.Current.Behavior = new BehaviorModel();
        _store.Current.Keys = new KeysModel();
        _store.Current.Apps = keepApps;
        _store.Current.Devices = keepDevices;
        Load();
        Save();
    }

    // ---- status, devices, apps --------------------------------------------------------------

    public void RefreshStatus()
    {
        RefreshUpdate();
        CoreRunning = Core.IsRunning;
        var conflicts = Core.Conflicts();
        ConflictText = conflicts.Count == 0
            ? ""
            : $"{string.Join(", ", conflicts)} is also running. Two smoothers on one wheel feel worse than one: quit it while you use Makhon.";
        var state = Core.ReadState();
        var taken = CoreRunning ? state?.HotkeysTaken ?? new() : new();
        PauseHotkeyTaken = taken.Contains("pause");
        ToggleAppHotkeyTaken = taken.Contains("app");
        NextFeelHotkeyTaken = taken.Contains("feel");
        if (state?.Stats is { } st)
        {
            long V(string k) => st[k]?.GetValue<long>() ?? 0;
            StatsText = $"{V("smoothed"):N0} wheel events smoothed · {V("passedThrough"):N0} passed through · {V("frames"):N0} frames · worst frame lateness {V("worstLateUs") / 1000.0:0.0} ms · hook reinstalled {V("hookReinstalls")}×";
        }
        else
        {
            StatsText = "";
        }
    }

    public void RefreshLists()
    {
        var state = Core.ReadState();
        RecentApps = state?.RecentApps ?? new();

        // Devices: everything the core sees, plus rules for devices that are unplugged now.
        var rules = _store.Current.Devices;
        var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        Devices.Clear();
        foreach (var d in state?.Devices ?? new())
        {
            if (!seen.Add(d.Id)) continue;
            var rule = rules.FirstOrDefault(r => string.Equals(r.Id, d.Id, StringComparison.OrdinalIgnoreCase));
            Devices.Add(new DeviceItem(this, d.Id, d.Name, d.WheelSeen, connected: true, rule?.Enabled ?? true, rule?.Distance ?? 100));
        }
        foreach (var r in rules)
        {
            if (!seen.Add(r.Id)) continue;
            Devices.Add(new DeviceItem(this, r.Id, r.Name, false, connected: false, r.Enabled, r.Distance));
        }

        Apps.Clear();
        foreach (var a in _store.Current.Apps)
        {
            Apps.Add(AppItem.From(this, a));
        }
    }

    internal void SaveDevices()
    {
        var old = _store.Current.Devices;
        _store.Current.Devices = Devices
            .Where(d => !d.Enabled || Math.Abs(d.Distance - 100) > 0.5)
            .Select(d => new DeviceRuleModel { Id = d.Id, Name = d.Name, Enabled = d.Enabled, Distance = Math.Round(d.Distance), Extra = old.FirstOrDefault(r => r.Id == d.Id)?.Extra })
            .ToList();
        _store.ScheduleSave();
    }

    internal void SaveApps()
    {
        _store.Current.Apps = Apps.Select(a => a.ToModel()).ToList();
        _store.ScheduleSave();
    }

    public bool AddApp(string pathOrExe)
    {
        var exe = Path.GetFileName(pathOrExe).ToLowerInvariant();
        if (string.IsNullOrEmpty(exe) || Apps.Any(a => string.Equals(a.Exe, exe, StringComparison.OrdinalIgnoreCase)))
            return false;
        Apps.Insert(0, AppItem.From(this, new AppRuleModel { Exe = exe, Name = AppItem.DisplayName(exe), Enabled = true }));
        SaveApps();
        return true;
    }

    public void RemoveApp(AppItem item)
    {
        Apps.Remove(item);
        SaveApps();
    }

    internal Preview.Params PreviewParams() =>
        new(120 * Distance / 100, GlideMs, CurveIndex == 0, Acceleration, AccelMax, AccelSensitivity);
}

public sealed partial class DeviceItem : ObservableObject
{
    private readonly MainViewModel _vm;

    public DeviceItem(MainViewModel vm, string id, string name, bool wheelSeen, bool connected, bool enabled, double distance)
    {
        _vm = vm;
        Id = id;
        Name = name;
        Detail = connected ? (wheelSeen ? "Connected · wheel used this session" : "Connected") : "Not connected";
        Enabled = enabled;
        Distance = distance;
        _ready = true;
    }

    private readonly bool _ready;
    public string Id { get; }
    public string Name { get; }
    public string Detail { get; }

    [ObservableProperty] public partial bool Enabled { get; set; }
    [ObservableProperty] public partial double Distance { get; set; }

    protected override void OnPropertyChanged(PropertyChangedEventArgs e)
    {
        base.OnPropertyChanged(e);
        if (_ready) _vm.SaveDevices();
    }
}

public sealed partial class AppItem : ObservableObject
{
    private MainViewModel? _vm;
    private JsonObject _otherOverrides = new();
    private Dictionary<string, JsonElement>? _extra;

    public string Exe { get; private init; } = "";
    public string Name { get; private init; } = "";

    [ObservableProperty] public partial bool Enabled { get; set; }
    [ObservableProperty] public partial int OutputIndex { get; set; }
    [ObservableProperty] public partial int SidewaysIndex { get; set; }
    [ObservableProperty] public partial bool OwnDistance { get; set; }
    [ObservableProperty] public partial double Distance { get; set; }
    [ObservableProperty] public partial bool OwnGlide { get; set; }
    [ObservableProperty] public partial double GlideMs { get; set; }

    public static string DisplayName(string exe)
    {
        var stem = exe.EndsWith(".exe", StringComparison.OrdinalIgnoreCase) ? exe[..^4] : exe;
        return stem.Length == 0 ? exe : char.ToUpperInvariant(stem[0]) + stem[1..];
    }

    internal static AppItem From(MainViewModel vm, AppRuleModel m)
    {
        var o = m.Overrides;
        var item = new AppItem
        {
            Exe = m.Exe,
            Name = string.IsNullOrWhiteSpace(m.Name) ? DisplayName(m.Exe) : m.Name,
            Enabled = m.Enabled,
            OutputIndex = Math.Max(0, Array.IndexOf(MainViewModel.OutputKeys, o["output"]?.GetValue<string>() ?? "auto")),
            SidewaysIndex = Math.Max(0, Array.IndexOf(MainViewModel.SidewaysOutputKeys, o["sidewaysOutput"]?.GetValue<string>() ?? "auto")),
            OwnDistance = o["distance"] is not null,
            Distance = o["distance"]?.GetValue<double>() ?? vm.Distance,
            OwnGlide = o["glideMs"] is not null,
            GlideMs = o["glideMs"]?.GetValue<double>() ?? vm.GlideMs,
        };
        item._otherOverrides = (JsonObject)o.DeepClone();
        item._otherOverrides.Remove("output");
        item._otherOverrides.Remove("sidewaysOutput");
        item._otherOverrides.Remove("distance");
        item._otherOverrides.Remove("glideMs");
        item._extra = m.Extra;
        item._vm = vm;
        return item;
    }

    internal AppRuleModel ToModel()
    {
        var o = (JsonObject)_otherOverrides.DeepClone();
        if (OutputIndex > 0) o["output"] = MainViewModel.OutputKeys[OutputIndex];
        if (SidewaysIndex > 0) o["sidewaysOutput"] = MainViewModel.SidewaysOutputKeys[SidewaysIndex];
        if (OwnDistance) o["distance"] = Math.Round(Distance);
        if (OwnGlide) o["glideMs"] = Math.Round(GlideMs);
        return new AppRuleModel { Exe = Exe, Name = Name, Enabled = Enabled, Overrides = o, Extra = _extra };
    }

    protected override void OnPropertyChanged(PropertyChangedEventArgs e)
    {
        base.OnPropertyChanged(e);
        _vm?.SaveApps();
    }
}
