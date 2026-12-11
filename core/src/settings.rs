//! Settings file schema (`%APPDATA%\Makhon\settings.json`), shared with the settings app.
//! Every field has a default so older or hand-edited files still load. See docs/SETTINGS.md.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;

use crate::physics::{Accel, Curve, Delivery, Motion};

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CurveKind {
    #[default]
    Spring,
    Exponential,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Output {
    /// Precise, except for apps on the built-in list that only scroll whole lines.
    #[default]
    Auto,
    Precise,
    Lines,
    Notches,
}

/// How a Shift + wheel notch is delivered. No single way works everywhere: some apps only
/// know the horizontal wheel, others only a normal wheel turned while Shift is down.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SidewaysOutput {
    /// Whichever suits the app (see `sideways_auto`).
    #[default]
    Auto,
    /// Horizontal wheel events.
    Horizontal,
    /// Normal wheel events; the app sees Shift held and scrolls sideways itself.
    Shift,
    /// Move the window's horizontal scroll bar.
    Scrollbar,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeavePolicy {
    /// Drop the rest of the glide.
    #[default]
    Stop,
    /// Keep gliding; the rest scrolls whatever is now under the cursor.
    Continue,
}

/// Everything about how scrolling feels. Apps can override any field.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    /// Preset name the settings app shows ("snappy", "balanced", "glide", "custom").
    pub feel: String,
    /// Distance per notch, % of the Windows wheel setting.
    pub distance: f64,
    /// Time to cover 95% of a notch, ms.
    pub glide_ms: f64,
    pub curve: CurveKind,
    pub acceleration: bool,
    /// Largest acceleration multiplier.
    pub accel_max: f64,
    /// 0 gentle .. 1 aggressive.
    pub accel_sensitivity: f64,
    pub momentum: bool,
    /// 0 long coast .. 1 stops quickly.
    pub momentum_friction: f64,
    pub reverse_vertical: bool,
    pub reverse_horizontal: bool,
    pub horizontal_smoothing: bool,
    pub shift_for_horizontal: bool,
    pub sideways_output: SidewaysOutput,
    pub precision_enabled: bool,
    /// Distance multiplier while the precise keys (`keys.precise`) are held.
    pub precision_factor: f64,
    pub fast_enabled: bool,
    /// Distance multiplier while the fast keys (`keys.fast`) are held.
    pub fast_factor: f64,
    pub output: Output,
}

/// What the keys held during a wheel notch ask for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyMode {
    #[default]
    Normal,
    /// Short exact steps, no acceleration or momentum.
    Precise,
    /// Several notches per notch, no acceleration or momentum.
    Fast,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            feel: "balanced".into(),
            distance: 100.0,
            glide_ms: 220.0,
            curve: CurveKind::Spring,
            acceleration: true,
            accel_max: 3.0,
            accel_sensitivity: 0.5,
            momentum: false,
            momentum_friction: 0.5,
            reverse_vertical: false,
            reverse_horizontal: false,
            horizontal_smoothing: true,
            shift_for_horizontal: true,
            sideways_output: SidewaysOutput::Auto,
            precision_enabled: true,
            precision_factor: 0.25,
            fast_enabled: true,
            fast_factor: 4.0,
            output: Output::Auto,
        }
    }
}

impl Profile {
    /// Clamp everything into the ranges the engine supports.
    pub fn sanitized(mut self) -> Self {
        fn fix(v: f64, lo: f64, hi: f64, default: f64) -> f64 {
            if v.is_finite() {
                v.clamp(lo, hi)
            } else {
                default
            }
        }
        let d = Profile::default();
        self.distance = fix(self.distance, 5.0, 1000.0, d.distance);
        self.glide_ms = fix(self.glide_ms, 16.0, 2000.0, d.glide_ms);
        self.accel_max = fix(self.accel_max, 1.0, 10.0, d.accel_max);
        self.accel_sensitivity = fix(self.accel_sensitivity, 0.0, 1.0, d.accel_sensitivity);
        self.momentum_friction = fix(self.momentum_friction, 0.0, 1.0, d.momentum_friction);
        self.precision_factor = fix(self.precision_factor, 0.05, 1.0, d.precision_factor);
        self.fast_factor = fix(self.fast_factor, 1.5, 20.0, d.fast_factor);
        self
    }

    /// Physics parameters for one wheel event.
    /// `quantize`: deliver in whole steps of this many wheel units (lines or notches).
    pub fn motion(&self, mode: KeyMode, device_factor: f64, quantize: Option<f64>) -> Motion {
        let normal = mode == KeyMode::Normal;
        let distance = 120.0 * self.distance / 100.0
            * device_factor
            * match mode {
                KeyMode::Normal => 1.0,
                KeyMode::Precise => self.precision_factor,
                KeyMode::Fast => self.fast_factor,
            };
        let glide_ms = if mode == KeyMode::Precise {
            (self.glide_ms * 0.6).max(16.0)
        } else {
            self.glide_ms
        };
        Motion {
            distance,
            glide: glide_ms / 1000.0,
            curve: match self.curve {
                CurveKind::Spring => Curve::Spring,
                CurveKind::Exponential => Curve::Exponential,
            },
            accel: (self.acceleration && normal && self.accel_max > 1.0)
                .then(|| Accel::new(self.accel_max, self.accel_sensitivity)),
            momentum: (self.momentum && normal)
                .then_some(1.2 + (0.15 - 1.2) * self.momentum_friction),
            delivery: quantize.map_or(Delivery::Precise, Delivery::Quantized),
        }
    }

    /// Set the feel fields to a preset ("snappy", "balanced", "glide"). False if unknown.
    pub fn apply_feel(&mut self, name: &str) -> bool {
        let Some(f) = FEELS.iter().find(|f| f.name == name) else {
            return false;
        };
        self.feel = f.name.into();
        self.glide_ms = f.glide_ms;
        self.curve = f.curve;
        self.acceleration = f.acceleration;
        self.accel_max = f.accel_max;
        self.accel_sensitivity = f.accel_sensitivity;
        self.momentum = f.momentum;
        self.momentum_friction = f.momentum_friction;
        true
    }
}

/// One preset of the "Feel" setting. The settings app has the same table
/// (settings/MainViewModel.cs); keep them in step.
pub struct Feel {
    pub name: &'static str,
    pub label: &'static str,
    glide_ms: f64,
    curve: CurveKind,
    acceleration: bool,
    accel_max: f64,
    accel_sensitivity: f64,
    momentum: bool,
    momentum_friction: f64,
}

pub const FEELS: [Feel; 3] = [
    Feel {
        name: "snappy",
        label: "Snappy",
        glide_ms: 120.0,
        curve: CurveKind::Exponential,
        acceleration: true,
        accel_max: 2.0,
        accel_sensitivity: 0.5,
        momentum: false,
        momentum_friction: 0.5,
    },
    Feel {
        name: "balanced",
        label: "Balanced",
        glide_ms: 220.0,
        curve: CurveKind::Spring,
        acceleration: true,
        accel_max: 3.0,
        accel_sensitivity: 0.5,
        momentum: false,
        momentum_friction: 0.5,
    },
    Feel {
        name: "glide",
        label: "Glide",
        glide_ms: 380.0,
        curve: CurveKind::Spring,
        acceleration: true,
        accel_max: 4.0,
        accel_sensitivity: 0.6,
        momentum: false,
        momentum_friction: 0.4,
    },
];

/// The profile fields a feel sets (what "custom" keeps aside while cycling presets).
const FEEL_FIELDS: [&str; 7] = [
    "glideMs",
    "curve",
    "acceleration",
    "accelMax",
    "accelSensitivity",
    "momentum",
    "momentumFriction",
];

/// Modifier keys, as a bit set.
pub mod mods {
    pub const CTRL: u8 = 1;
    pub const ALT: u8 = 2;
    pub const SHIFT: u8 = 4;
    pub const WIN: u8 = 8;
}

/// "Alt+Shift" -> ALT|SHIFT. None for empty or anything that isn't a modifier.
pub fn parse_mods(s: &str) -> Option<u8> {
    let mut m = 0u8;
    for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
        m |= match part.as_str() {
            "ctrl" | "control" => mods::CTRL,
            "alt" => mods::ALT,
            "shift" => mods::SHIFT,
            "win" | "windows" => mods::WIN,
            "" => 0,
            _ => return None,
        };
    }
    (m != 0).then_some(m)
}

/// Keys held while turning the wheel. Each is a "+"-joined set of Ctrl, Alt, Shift, Win and
/// must match exactly (so Alt+Shift isn't also Alt).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Keys {
    pub precise: String,
    pub fast: String,
    pub sideways: String,
}

impl Default for Keys {
    fn default() -> Self {
        // Ctrl is zoom in most apps and browsers read Shift+wheel as sideways, so the
        // modes that should scroll normally use the keys apps ignore: Alt and Win.
        Self {
            precise: "Alt".into(),
            fast: "Win".into(),
            sideways: "Shift".into(),
        }
    }
}

/// `Keys` as bit sets for the hook (0 = not bound).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyMasks {
    pub precise: u8,
    pub fast: u8,
    pub sideways: u8,
}

impl KeyMasks {
    fn new(k: &Keys) -> Self {
        let m = |s: &str| parse_mods(s).unwrap_or(0);
        Self {
            precise: m(&k.precise),
            fast: m(&k.fast),
            sideways: m(&k.sideways),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Behavior {
    /// A mouse click stops a glide (like browsers).
    pub stop_on_click: bool,
    pub on_leave_window: LeavePolicy,
    /// Leave fullscreen games and presentations alone.
    pub auto_off_fullscreen: bool,
    /// Smooth high-resolution / free-spinning wheels too.
    pub smooth_high_res_wheels: bool,
}

impl Default for Behavior {
    fn default() -> Self {
        Self {
            stop_on_click: true,
            on_leave_window: LeavePolicy::Stop,
            auto_off_fullscreen: true,
            smooth_high_res_wheels: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DeviceRule {
    /// Raw Input device path, lower case.
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Distance multiplier for this device, % (100 = unchanged).
    pub distance: f64,
}

impl Default for DeviceRule {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            enabled: true,
            distance: 100.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppRule {
    /// Exe file name ("chrome.exe") or full path, any case.
    pub exe: String,
    pub name: String,
    pub enabled: bool,
    /// Profile fields that differ from the main profile.
    pub overrides: Map<String, Value>,
}

impl Default for AppRule {
    fn default() -> Self {
        Self {
            exe: String::new(),
            name: String::new(),
            enabled: true,
            overrides: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub version: u32,
    pub enabled: bool,
    pub launch_at_login: bool,
    pub show_tray_icon: bool,
    /// Global shortcuts, e.g. "Ctrl+Alt+S"; empty = none.
    pub pause_hotkey: String,
    /// Turn Makhon off (or back on) for the app in front.
    pub toggle_app_hotkey: String,
    /// Switch Snappy -> Balanced -> Glide (-> the custom feel, if there is one).
    pub next_feel_hotkey: String,
    pub keys: Keys,
    pub profile: Profile,
    pub behavior: Behavior,
    pub devices: Vec<DeviceRule>,
    pub apps: Vec<AppRule>,
    /// The custom feel, kept aside while the feel shortcut steps through the presets.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_feel: Option<Map<String, Value>>,
}

impl Settings {
    /// Step to the next feel: Snappy, Balanced, Glide, then the custom feel if there is one.
    /// Leaving a custom feel keeps its values aside so the cycle can come back to it.
    /// Returns the label of the feel now in use.
    pub fn next_feel(&mut self) -> &'static str {
        let current = FEELS.iter().position(|f| f.name == self.profile.feel);
        let next = match current {
            None => {
                // Custom (or unknown): keep it, start the presets.
                self.custom_feel = Some(self.feel_values());
                0
            }
            Some(i) => i + 1,
        };
        if next < FEELS.len() {
            self.profile.apply_feel(FEELS[next].name);
            return FEELS[next].label;
        }
        match self.custom_feel.clone() {
            Some(custom) => {
                let mut v = serde_json::to_value(&self.profile).unwrap_or(Value::Null);
                if let Value::Object(m) = &mut v {
                    m.extend(
                        custom
                            .into_iter()
                            .filter(|(k, _)| FEEL_FIELDS.contains(&k.as_str())),
                    );
                    m.insert("feel".into(), "custom".into());
                }
                self.profile = serde_json::from_value::<Profile>(v)
                    .unwrap_or_default()
                    .sanitized();
                "Custom"
            }
            None => {
                self.profile.apply_feel(FEELS[0].name);
                FEELS[0].label
            }
        }
    }

    fn feel_values(&self) -> Map<String, Value> {
        let Ok(Value::Object(all)) = serde_json::to_value(&self.profile) else {
            return Map::new();
        };
        all.into_iter()
            .filter(|(k, _)| FEEL_FIELDS.contains(&k.as_str()))
            .collect()
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            version: SCHEMA_VERSION,
            enabled: true,
            launch_at_login: true,
            show_tray_icon: true,
            pause_hotkey: String::new(),
            toggle_app_hotkey: String::new(),
            next_feel_hotkey: String::new(),
            keys: Keys::default(),
            profile: Profile::default(),
            behavior: Behavior::default(),
            devices: Vec::new(),
            apps: Vec::new(),
            custom_feel: None,
        }
    }
}

/// Apps that only scroll whole lines, so precise delivery would stutter there.
const LINE_APPS: &[&str] = &[
    "explorer.exe",
    "mmc.exe",
    "regedit.exe",
    "conhost.exe",
    "notepad++.exe",
];

/// Apps that scroll sideways with the horizontal wheel but not with Shift + wheel.
const HORIZONTAL_WHEEL_APPS: &[&str] = &[
    "explorer.exe",
    "excel.exe",
    "winword.exe",
    "powerpnt.exe",
    "outlook.exe",
    "onenote.exe",
    "devenv.exe",
];

/// Window classes whose toolkit handles Shift + wheel itself (or leaves it to the app).
/// Some ignore the horizontal wheel (Java, WPF); GTK even turns it vertical while Shift is
/// held; and web pages that check for Shift expect the vertical delta that goes with it.
const SHIFT_WHEEL_CLASSES: &[&str] = &[
    "Chrome_",
    "Mozilla",
    "gdk",
    "SunAwt",
    "HwndWrapper[",
    "SDL_app",
    "GLFW",
    "GHOST_",
];

/// Window classes whose toolkit scrolls sideways only with the horizontal wheel.
/// (Qt has a version in the name: "Qt6QWindowIcon", "Qt5152QWindowIcon".)
const HORIZONTAL_WHEEL_CLASSES: &[&str] = &["Qt", "ApplicationFrame", "WinUIDesktop"];

/// `SidewaysOutput::Auto` for one window: by app, then by its top-level window class, then
/// the scroll bar if there is one under the cursor. Anything else gets what Windows itself
/// would have sent, Shift + wheel, so nothing that works without Makhon breaks with it.
pub fn sideways_auto(exe: &str, class: &str, has_scrollbar: bool) -> SidewaysOutput {
    let starts = |list: &[&str]| list.iter().any(|p| class.starts_with(p));
    if HORIZONTAL_WHEEL_APPS.contains(&exe) {
        SidewaysOutput::Horizontal
    } else if starts(SHIFT_WHEEL_CLASSES) {
        SidewaysOutput::Shift
    } else if starts(HORIZONTAL_WHEEL_CLASSES) {
        SidewaysOutput::Horizontal
    } else if has_scrollbar {
        SidewaysOutput::Scrollbar
    } else {
        SidewaysOutput::Shift
    }
}

/// Browsers and players where fullscreen usually means reading or video, not a game.
const FULLSCREEN_OK: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "zen.exe",
    "librewolf.exe",
    "waterfox.exe",
    "floorp.exe",
    "thorium.exe",
    "acrobat.exe",
    "acrord32.exe",
    "sumatrapdf.exe",
    "powerpnt.exe",
    "winword.exe",
    "code.exe",
];

/// What to do for one app.
#[derive(Clone, Debug, PartialEq)]
pub struct AppPolicy {
    pub enabled: bool,
    pub profile: Profile,
    /// Explicit rule exists, so fullscreen detection doesn't apply.
    pub explicit: bool,
    pub fullscreen_ok: bool,
    pub line_app: bool,
}

/// Settings prepared for fast lookups by the hook.
#[derive(Clone, Debug)]
pub struct Compiled {
    pub settings: Settings,
    by_path: HashMap<String, AppPolicy>,
    by_exe: HashMap<String, AppPolicy>,
    /// Device id (lower case) -> (enabled, distance factor).
    pub devices: HashMap<String, (bool, f64)>,
    pub keys: KeyMasks,
}

impl Compiled {
    pub fn new(mut settings: Settings) -> Self {
        settings.profile = settings.profile.clone().sanitized();
        let base = serde_json::to_value(&settings.profile).unwrap_or(Value::Null);
        let mut by_path = HashMap::new();
        let mut by_exe = HashMap::new();
        for rule in &settings.apps {
            let key = rule.exe.trim().to_lowercase().replace('/', "\\");
            if key.is_empty() {
                continue;
            }
            let mut merged = base.clone();
            if let Value::Object(m) = &mut merged {
                for (k, v) in &rule.overrides {
                    m.insert(k.clone(), v.clone());
                }
            }
            let profile = serde_json::from_value::<Profile>(merged)
                .unwrap_or_else(|_| settings.profile.clone())
                .sanitized();
            let exe = file_name(&key);
            let policy = AppPolicy {
                enabled: rule.enabled,
                profile,
                explicit: true,
                fullscreen_ok: true,
                line_app: LINE_APPS.contains(&exe.as_str()),
            };
            if key.contains('\\') {
                by_path.insert(key, policy);
            } else {
                by_exe.insert(key, policy);
            }
        }
        let devices = settings
            .devices
            .iter()
            .map(|d| {
                (
                    d.id.to_lowercase(),
                    (d.enabled, (d.distance / 100.0).clamp(0.05, 10.0)),
                )
            })
            .collect();
        let keys = KeyMasks::new(&settings.keys);
        Self {
            settings,
            by_path,
            by_exe,
            devices,
            keys,
        }
    }

    /// Policy for a running app, by its full exe path (any case).
    pub fn policy_for(&self, path: &str) -> AppPolicy {
        let path = path.to_lowercase();
        if let Some(p) = self.by_path.get(&path) {
            return p.clone();
        }
        let exe = file_name(&path);
        if let Some(p) = self.by_exe.get(&exe) {
            return p.clone();
        }
        AppPolicy {
            enabled: true,
            profile: self.settings.profile.clone(),
            explicit: false,
            fullscreen_ok: FULLSCREEN_OK.contains(&exe.as_str()),
            line_app: LINE_APPS.contains(&exe.as_str()),
        }
    }
}

pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/'])
        .next()
        .unwrap_or(path)
        .to_lowercase()
}

/// `%APPDATA%\Makhon`
pub fn config_dir() -> PathBuf {
    // Tests point this somewhere isolated.
    if let Some(dir) = std::env::var_os("MAKHON_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Makhon")
}

/// `%LOCALAPPDATA%\Makhon` (runtime state, logs)
pub fn state_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("MAKHON_CONFIG_DIR") {
        return PathBuf::from(dir);
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Makhon")
}

pub fn settings_path() -> PathBuf {
    config_dir().join("settings.json")
}

/// Read the settings file. `None` if it's missing, mid-write or unreadable.
pub fn try_read() -> Option<Settings> {
    let text = std::fs::read_to_string(settings_path()).ok()?;
    serde_json::from_str::<Settings>(&text).ok()
}

/// Startup load: a missing file gives defaults; a file that is still unreadable after a
/// few retries is kept aside as settings.json.broken (never silently overwritten).
pub fn load() -> Settings {
    let path = settings_path();
    if !path.exists() {
        let s = Settings::default();
        save(&s);
        return s;
    }
    for _ in 0..5 {
        if let Some(s) = try_read() {
            return s;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = std::fs::rename(&path, path.with_extension("json.broken"));
    let s = Settings::default();
    save(&s);
    s
}

/// Write atomically (temp file + rename) so readers never see half a file.
pub fn save(s: &Settings) {
    let dir = config_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(text) = serde_json::to_string_pretty(s) {
        let tmp = dir.join("settings.json.tmp");
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, settings_path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sideways_auto_suits_the_app() {
        use SidewaysOutput::*;
        assert_eq!(
            sideways_auto("chrome.exe", "Chrome_WidgetWin_1", false),
            Shift
        );
        assert_eq!(sideways_auto("gimp.exe", "gdkWindowToplevel", false), Shift);
        assert_eq!(sideways_auto("excel.exe", "XLMAIN", false), Horizontal);
        assert_eq!(
            sideways_auto("krita.exe", "Qt5152QWindowIcon", false),
            Horizontal
        );
        assert_eq!(sideways_auto("old.exe", "TMainForm", true), Scrollbar);
        assert_eq!(sideways_auto("old.exe", "TMainForm", false), Shift);
        // Per-app override, as the settings window writes it.
        let s: Settings = serde_json::from_str(
            r#"{ "apps": [{ "exe": "a.exe", "overrides": { "sidewaysOutput": "scrollbar" } }] }"#,
        )
        .unwrap();
        let c = Compiled::new(s);
        assert_eq!(c.policy_for("c:\\a.exe").profile.sideways_output, Scrollbar);
        assert_eq!(c.policy_for("c:\\b.exe").profile.sideways_output, Auto);
    }

    #[test]
    fn empty_json_gives_defaults() {
        let s: Settings = serde_json::from_str("{}").unwrap();
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn app_overrides_merge_onto_profile() {
        let s: Settings = serde_json::from_str(
            r#"{ "profile": { "glideMs": 300 },
                 "apps": [ { "exe": "Code.exe", "overrides": { "distance": 50, "curve": "exponential" } },
                           { "exe": "C:\\Games\\game.exe", "enabled": false } ] }"#,
        )
        .unwrap();
        let c = Compiled::new(s);
        let code = c.policy_for("C:\\Program Files\\VS Code\\code.exe");
        assert!(code.enabled && code.explicit);
        assert_eq!(code.profile.distance, 50.0);
        assert_eq!(code.profile.glide_ms, 300.0);
        assert_eq!(code.profile.curve, CurveKind::Exponential);
        assert!(!c.policy_for("c:\\games\\GAME.exe").enabled);
        let other = c.policy_for("c:\\x\\notepad.exe");
        assert!(other.enabled && !other.explicit);
        assert!(c.policy_for("c:\\windows\\explorer.exe").line_app);
        assert!(c.policy_for("c:\\x\\chrome.exe").fullscreen_ok);
    }

    #[test]
    fn nonsense_values_are_clamped() {
        let p: Profile = serde_json::from_str(r#"{ "glideMs": -5, "accelMax": 1000 }"#).unwrap();
        let p = p.sanitized();
        assert_eq!(p.glide_ms, 16.0);
        assert_eq!(p.accel_max, 10.0);
    }

    #[test]
    fn precision_motion_is_short_and_unaccelerated() {
        let p = Profile::default();
        let m = p.motion(KeyMode::Precise, 1.0, None);
        assert_eq!(m.distance, 30.0);
        assert!(m.accel.is_none() && m.momentum.is_none());
    }

    #[test]
    fn fast_motion_is_long_and_unaccelerated() {
        let p = Profile {
            momentum: true,
            ..Profile::default()
        };
        let m = p.motion(KeyMode::Fast, 1.0, None);
        assert_eq!(m.distance, 480.0);
        assert_eq!(m.glide, 0.22);
        assert!(m.accel.is_none() && m.momentum.is_none());
        assert!(p.motion(KeyMode::Normal, 1.0, None).momentum.is_some());
    }

    #[test]
    fn key_combos_parse() {
        assert_eq!(parse_mods("Alt"), Some(mods::ALT));
        assert_eq!(parse_mods("win + shift"), Some(mods::WIN | mods::SHIFT));
        assert_eq!(parse_mods("Ctrl+Alt+Shift+Win"), Some(15));
        assert_eq!(parse_mods(""), None, "empty means not bound");
        assert_eq!(parse_mods("Alt+S"), None, "only modifiers");
        let c = Compiled::new(Settings::default());
        assert_eq!(
            c.keys,
            KeyMasks {
                precise: mods::ALT,
                fast: mods::WIN,
                sideways: mods::SHIFT
            }
        );
    }

    #[test]
    fn feel_shortcut_cycles_and_keeps_custom() {
        let mut s = Settings::default();
        assert_eq!(s.next_feel(), "Glide");
        assert_eq!(s.profile.glide_ms, 380.0);
        assert_eq!(s.next_feel(), "Snappy", "no custom feel yet: wrap round");
        assert_eq!(s.profile.curve, CurveKind::Exponential);

        // A custom feel is kept aside and comes back after Glide.
        s.profile.feel = "custom".into();
        s.profile.glide_ms = 500.0;
        s.profile.distance = 150.0;
        assert_eq!(s.next_feel(), "Snappy");
        assert_eq!(s.profile.glide_ms, 120.0);
        assert_eq!(s.next_feel(), "Balanced");
        assert_eq!(s.next_feel(), "Glide");
        assert_eq!(s.next_feel(), "Custom");
        assert_eq!(s.profile.feel, "custom");
        assert_eq!(s.profile.glide_ms, 500.0);
        assert_eq!(s.profile.distance, 150.0, "distance isn't part of a feel");

        // Survives a save and load.
        let s2: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(s2, s);
    }
}
