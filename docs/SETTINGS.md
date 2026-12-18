# The settings file

`%APPDATA%\Makhon\settings.json` is plain JSON that the engine and the settings window
share. You can edit it by hand while Makhon runs. The engine notices the change within
half a second.

- **Missing fields** take their defaults, so a file holding only `{}` is valid.
- **Out-of-range numbers** are clamped to the ranges below.
- **Unknown fields** are kept, so a newer version's settings survive an older one.
- **Invalid files.** If the file can't be read at startup (after a few retries), it is
  renamed to `settings.json.broken`. Everything in it that is still usable is kept; the rest
  takes its defaults. The settings window leaves a copy named `settings.json.unreadable`. While Makhon is running, an
  invalid edit is ignored and the current settings stay in force.
- **Saving.** Both programs save atomically: they write a temporary file, then rename it
  over the real one. Neither ever sees half a file.

Set `MAKHON_CONFIG_DIR` to use another folder instead. Tests and the probe use this.

## Example

```json
{
  "version": 1,
  "enabled": true,
  "launchAtLogin": true,
  "showTrayIcon": true,
  "pauseHotkey": "Ctrl+Alt+S",
  "toggleAppHotkey": "",
  "nextFeelHotkey": "Ctrl+Alt+F",
  "updates": "off",
  "keys": { "precise": "Alt", "fast": "Win", "sideways": "Shift" },
  "profile": {
    "feel": "balanced",
    "distance": 100,
    "glideMs": 220,
    "curve": "spring",
    "acceleration": true,
    "accelMax": 3,
    "accelSensitivity": 0.5,
    "momentum": false,
    "momentumFriction": 0.5,
    "reverseVertical": false,
    "reverseHorizontal": false,
    "horizontalSmoothing": true,
    "shiftForHorizontal": true,
    "precisionEnabled": true,
    "precisionFactor": 0.25,
    "fastEnabled": true,
    "fastFactor": 4,
    "output": "auto"
  },
  "behavior": {
    "stopOnClick": true,
    "onLeaveWindow": "stop",
    "autoOffFullscreen": true,
    "smoothHighResWheels": true
  },
  "devices": [
    { "id": "\\\\?\\hid#vid_046d&pid_c548...", "name": "MX Master 3S", "enabled": true, "distance": 80 }
  ],
  "apps": [
    { "exe": "Code.exe", "name": "Visual Studio Code", "enabled": true,
      "overrides": { "distance": 60, "glideMs": 160 } },
    { "exe": "game.exe", "name": "Some game", "enabled": false, "overrides": {} }
  ]
}
```

## Top level

| Field | Default | |
|---|---|---|
| `version` | `1` | Schema version. |
| `enabled` | `true` | `false` pauses smoothing everywhere. Wheel events then pass through untouched. |
| `launchAtLogin` | `true` | Start with Windows. This is a per-user `HKCU\…\Run` entry named `Makhon`. |
| `showTrayIcon` | `true` | |
| `pauseHotkey` | `""` | Global shortcut to pause smoothing, for example `"Ctrl+Alt+S"`: modifiers (`Ctrl`, `Alt`, `Shift`, `Win`), then one letter, digit or F-key. Empty means none. |
| `toggleAppHotkey` | `""` | Global shortcut to turn Makhon off, or back on, for the app in front. |
| `nextFeelHotkey` | `""` | Global shortcut to switch feel: Snappy → Balanced → Glide (→ Custom). |
| `updates` | `"off"` | `off`: only check when asked. `notify`: check once a day and tell. `auto`: also install while nobody is using the PC. The zip version never installs; the Store version ignores this. |
| `updatesAsked` | `false` | The settings window has had an answer to its offer to turn on automatic updates, so it doesn't ask again. |
| `keys` | see below | Keys held while turning the wheel. |
| `customFeel` | absent | Written by the engine when the feel shortcut moves away from a hand-tuned profile. It holds the seven feel fields so "Custom" can come back. |

### `keys`

Each value is a `+`-joined set of `Ctrl`, `Alt`, `Shift` and `Win`. The held keys must
match it exactly.

| Field | Default | |
|---|---|---|
| `precise` | `"Alt"` | Short, precise steps. Off when `precisionEnabled` is `false`. |
| `fast` | `"Win"` | Long, fast steps. Off when `fastEnabled` is `false`. |
| `sideways` | `"Shift"` | Scroll sideways. Off when `shiftForHorizontal` is `false`. |

Ctrl is a poor choice for any of them, because apps see it and zoom. Putting Shift in
`precise` or `fast` makes browsers scroll sideways.

## `profile`: how scrolling feels

Every field here can also be overridden per app (see `apps`).

| Field | Default | Range | |
|---|---|---|---|
| `feel` | `"balanced"` | `snappy`, `balanced`, `glide`, `custom` | Only tells the settings window which preset to show. The engine uses the fields below. |
| `distance` | `100` | 5–1000 | Distance per notch, as a % of the Windows "lines to scroll" setting. |
| `glideMs` | `220` | 16–2000 | Time for a notch to reach 95% of its distance. Precise glides use 60% of this. |
| `curve` | `"spring"` | `spring`, `exponential` | `spring` keeps speed steady while spinning. `exponential` reacts harder to each notch. |
| `acceleration` | `true` | | Fast spins go further. |
| `accelMax` | `3` | 1–10 | Largest multiplier. |
| `accelSensitivity` | `0.5` | 0–1 | How early it starts: 0 starts at 16 notches/s, 1 at 5 notches/s. |
| `momentum` | `false` | | Coast after a fast spin (14+ notches/s). |
| `momentumFriction` | `0.5` | 0–1 | 0 gives a long coast, 1 stops quickly. |
| `reverseVertical` | `false` | | Natural scrolling. |
| `reverseHorizontal` | `false` | | |
| `horizontalSmoothing` | `true` | | Smooth tilt wheels and sideways scrolling. |
| `shiftForHorizontal` | `true` | | The `keys.sideways` keys + wheel scroll sideways. |
| `sidewaysOutput` | `"auto"` | `auto`, `horizontal`, `shift`, `scrollbar` | How Shift + wheel reaches the app. See below. |
| `precisionEnabled` | `true` | | The `keys.precise` keys + wheel give short steps with no acceleration. |
| `precisionFactor` | `0.25` | 0.05–1 | Distance multiplier for precise steps. |
| `fastEnabled` | `true` | | The `keys.fast` keys + wheel give long steps with no acceleration. |
| `fastFactor` | `4` | 1.5–20 | Distance multiplier for fast steps. |
| `output` | `"auto"` | `auto`, `precise`, `lines`, `notches` | Steps sent to apps. See below. |

**`sidewaysOutput` values:**

- `horizontal`: horizontal wheel events, like a tilt wheel.
- `shift`: normal wheel events while Shift is held, so the app scrolls sideways itself. Needs
  `keys.sideways` to be exactly `Shift`; otherwise `horizontal` is used.
- `scrollbar`: moves the standard horizontal scroll bar under the cursor. Falls back to
  `horizontal` if there isn't one.
- `auto`: picks one per app. `shift` for browsers, Electron, GTK, Java and WPF apps;
  `horizontal` for File Explorer, Office, Visual Studio, Qt and WinUI apps; `scrollbar` for
  other windows with a standard scroll bar; `shift` for everything else.

**`output` values:**

- `precise`: fine sub-notch steps, pixel-smooth in modern apps.
- `lines`: whole lines.
- `notches`: whole notches.
- `auto`: `precise`, except `lines` for apps known to scroll only whole lines (File
  Explorer, MMC, Regedit, the console host, Notepad++).

## `behavior`

| Field | Default | |
|---|---|---|
| `stopOnClick` | `true` | A mouse click stops a glide, like in a browser. |
| `onLeaveWindow` | `"stop"` | When the cursor moves to another window mid-glide: `stop` drops the rest; `continue` keeps gliding whatever is now under the cursor. |
| `autoOffFullscreen` | `true` | Leave fullscreen games and presentations alone. Browsers, PDF readers, Office and VS Code stay smooth in fullscreen. |
| `smoothHighResWheels` | `true` | Also smooth high-resolution and free-spinning wheels (MX Master and similar). Precision touchpads are never smoothed. |

## `devices`: per mouse

The settings window fills this list from the mice the engine sees.

| Field | Default | |
|---|---|---|
| `id` | | Raw Input device path, in lower case. |
| `name` | | Display name. |
| `enabled` | `true` | `false` leaves this mouse alone. |
| `distance` | `100` | Extra distance multiplier for this mouse, %. |

## `apps`: per app

| Field | Default | |
|---|---|---|
| `exe` | | `chrome.exe`, or a full path. Case doesn't matter. A full path wins over a bare name. |
| `name` | | Display name. |
| `enabled` | `true` | `false` turns Makhon off in this app. |
| `overrides` | `{}` | Any `profile` fields, which replace the main profile's values in this app. |

## Backup files

**Settings → Backup → Export** writes one JSON file:

```json
{ "makhonBackup": 1, "exported": "2026-12-04 11:30", "appearance": "system", "settings": { … } }
```

`settings` is the whole `settings.json`. **Import** accepts this file or a bare
`settings.json`. It replaces every setting, and `appearance` if the file has one.

## Files the settings window keeps

| File | |
|---|---|
| `%APPDATA%\Makhon\appearance.txt` | The theme of the settings window and the on-screen note: `system` (the default, follows Windows), `light` or `dark`. |
| `%LOCALAPPDATA%\Makhon\state.json` | Written by the engine for the settings window: running or paused, devices, recent apps, counters, and `hotkeysTaken` (shortcuts another app already owns). Read-only from your side. |
| `%LOCALAPPDATA%\Makhon\update.json` | The last update check and its result. Safe to delete. |
| `%LOCALAPPDATA%\Makhon\updates` | A downloaded update until it is installed, and the log of the last install (`setup.log`). |
| `%LOCALAPPDATA%\Makhon\backups` | `settings.json` and `appearance.txt` from before each of the last five updates. |
| `%LOCALAPPDATA%\Makhon\makhon.log` | Only with `MAKHON_LOG=1`. |
