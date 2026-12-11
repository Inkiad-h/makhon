# How the engine works

`makhon.exe` runs three threads. Each one does one job and never blocks the others.

```
 wheel ──► hook thread ──(lock-free queue + event)──► engine thread ──► SendInput
             │  decide: smooth or pass?                  │  physics, once per refresh
             │                                           │
 main thread: tray, Raw Input, settings reload, shortcuts, on-screen note, fullscreen check
```

## 1. The hook thread: decide fast, then get out of the way

A `WH_MOUSE_LL` hook sees every wheel event before any app does. Windows silently removes
a low-level hook that takes too long (about 300 ms, or less under load). That is the main
way smoothers "stop working after a while". So the hook does no I/O, takes no locks, and
never calls anything that sends a window message.

For each wheel event the hook:

1. **Skips its own output.** Events Makhon injects carry the tag `0x4D4B4E01` ("MKN") in
   `dwExtraInfo`. Windows truncates `dwExtraInfo` to 32 bits in low-level hooks, so the
   tag is 32 bits too.
2. **Applies the modifier rules.**
   - The held keys (Ctrl, Alt, Shift, Win) must match a binding exactly. The defaults are
     Alt for precise, Win for fast and Shift for sideways; `keys` changes them. If two
     bindings are the same, precise wins, then fast, then sideways.
   - Any other combination (Ctrl, for zoom) passes untouched and stops a running glide.
     So does a held right or middle button.
   - Precise: distance × `precisionFactor`, 60% glide, no acceleration or momentum.
     Fast: distance × `fastFactor`, no acceleration or momentum.
   - Injected wheel events carry whatever keys are held. That is why Ctrl (zoom) and Shift
     (sideways in browsers) make poor defaults.
   - If a wheel event is swallowed while Alt or Win is held, the engine thread sends a
     down/up of the unassigned key `0xE8`. Windows then doesn't see the release as Alt
     alone (which opens the menu bar) or Win alone (which opens Start).
3. **Finds the window under the cursor.**
   - It walks the z-order with `GetTopWindow` and `GetWindow`. It skips windows that are
     hidden, minimised, cloaked (DWM) or click-through. Bounds come from the DWM extended
     frame.
   - It deliberately avoids `WindowFromPoint`, which sends `WM_NCHITTEST` to the target
     and can hang the hook on a frozen app.
   - The window's process is looked up once and cached for 30 s: exe path, plus whether
     it runs at a higher integrity level. Windows (UIPI) would block injected input into an
     elevated window, so those pass through unsmoothed rather than being swallowed.
4. **Applies per-app and per-device rules**, plus fullscreen and touchpad checks.
5. **Hands off.** It pushes an event into a fixed-size single-producer/single-consumer
   ring buffer, signals an auto-reset event, and swallows the original wheel event.

Settings reach the hook as an `ArcSwap` snapshot: a pointer load, with no lock.

**Self-healing.**
- Raw Input on the main thread also sees every wheel event. If Raw Input reports wheel
  activity but the hook saw none for 2 s, Windows must have removed the hook, so it is
  reinstalled.
- The hook is also reinstalled after sleep or resume.

## 2. The engine thread: physics on the display's clock

The engine thread sleeps on the wake event until there is work. While a glide is running
it wakes once per refresh of the monitor under the cursor. It uses a high-resolution
waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`) and runs in the MMCSS "Games"
class, so it wakes on time under load.

- **Refresh rates** are measured on the main thread with `EnumDisplaySettingsW`. That
  happens at startup and on `WM_DISPLAYCHANGE`, and the result goes into a shared table.
  The engine only reads the table, so a slow display driver can never stall a frame.
- **The first step goes out immediately.** A fresh glide starts with a small lead (60% of
  a frame, between 2 and 12 ms), so the first frame already moves. The measured time from
  notch to first output is under 1 ms.
- **Output** is `SendInput` with `MOUSEEVENTF_WHEEL` or `MOUSEEVENTF_HWHEEL`. Fractions
  are carried over, so nothing is lost to rounding. Over a glide the steps add up to
  exactly the notch distance.

- **Sideways glides** go out one of three ways, because apps disagree: horizontal wheel
  events, normal wheel events while Shift is held, or `WM_HSCROLL` posted to the window with
  the scroll bar. `sidewaysOutput` picks; `auto` goes by app and window class. If Shift is
  released mid-glide, the rest goes out as horizontal wheel so it can't turn vertical.

### The glide: a critically damped spring

Each notch moves a **goal**. The scroll position chases the goal with a critically
damped spring. Critically damped means it is as fast as possible with no overshoot.

The engine uses the exact closed-form solution rather than stepping a simulation. So the
result is identical at 60 Hz, 144 Hz or with a dropped frame:

```
e  = pos − goal                        (error)
ω  = 4.7439 / T95                      (T95 = time to cover 95%: the "Glide time" setting)
k  = exp(−ω·dt)
a  = vel + ω·e
e' = (e + a·dt)·k
v' = (vel − ω·a·dt)·k
pos = goal + e'
```

Why a spring rather than the usual ease-out curve per notch:

- **No pulsing.** Spinning the wheel keeps moving the goal. The spring carries its
  velocity across notches, so speed stays steady instead of surging and dropping with
  every notch. (The probe measures this as "ripple".)
- **Snappy alternative.** An exponential curve (`τ = T95 / 2.9957`) reacts harder to each
  notch. It is the "Snappy" option.

**Reversing** resets the goal to the current position and starts from rest in the new
direction. There is no fighting against the old glide.

### Acceleration

The engine keeps an exponential moving average of the spin rate in notches per second:
`rate = 0.6·rate + 0.4·(1/gap)`. It resets after a 350 ms pause.

The multiplier rises along a smoothstep from 1 to the **Strength** setting, between two
rates set by **Kicks in** (sensitivity `s`):

```
start = lerp(16, 5, s)       notches/s where the boost begins
full  = start + lerp(30, 12, s)
```

Slow, deliberate scrolling stays exact. Only a real spin goes further.

### Momentum

Momentum is optional. It applies only after a spin of at least 14 notches/s. When the
spin stops, the goal is pushed ahead by `speed × τ`, so the page coasts and settles. The
coast time `τ` comes from the **Friction** setting (`1.2 s` for a long coast, down to
`0.15 s`). Each spin coasts once, and a click or a reversal cancels it.

### Delivery: fine steps or whole lines

Modern apps (browsers, Office, VS Code, most UWP and WinUI apps) handle wheel deltas
smaller than 120 and scroll by pixels. Older apps round each event to whole lines, so
fine steps would make them stutter. For those, Makhon groups the glide into whole lines
(`120 / lines-per-notch` units) or whole notches. In **Automatic** mode a built-in list
decides: File Explorer, MMC, Regedit, the console host, Notepad++. Each app can override
this.

## 3. The main thread

A hidden window (class `Makhon.Core`) owns:

- **The tray icon.** It is re-added when Explorer restarts (`TaskbarCreated`). The menu
  follows Windows light or dark mode.
- **Raw Input** (`RIDEV_INPUTSINK`).
  - Device attribution, for per-mouse rules.
  - The hook watchdog.
  - Telling high-resolution wheels apart from touchpads, which are never smoothed.
- **Settings reload.** The file's modification time is polled every 500 ms, and the
  settings app also posts a `RELOAD` message after each save. If a file is half-written
  or invalid, the current settings are kept; it is never treated as empty.
- **Fullscreen detection.** `SHQueryUserNotificationState` plus the foreground process.
  Browsers, readers and Office stay smooth in fullscreen.
- **Global shortcuts** (`RegisterHotKey`): pause, turn off for the app in front, and
  switch feel. If another app already owns one, its name goes in `hotkeysTaken` in
  `state.json` and the settings window says so.
  - "The app in front" is the foreground process. If that is the settings window, the
    last app scrolled in is used instead. Toggling adds a disabled `apps` rule. Toggling
    again re-enables the rule, or removes it if it has no overrides.
  - Switching feel cycles Snappy → Balanced → Glide. If the profile was hand-tuned, its
    seven feel fields are kept in `customFeel` and become a fourth stop, "Custom".
- **The on-screen note** (`osd.rs`).
  - A layered, topmost, click-through popup that never takes focus. It sits at the bottom
    centre of the monitor under the cursor.
  - It fades in over 0.1 s, holds for 1.2 s and fades out over 0.3 s.
  - Its theme follows `appearance.txt`, then Windows.
  - It is skipped while a game runs in exclusive fullscreen.
- **Start with Windows** (an HKCU Run entry), and `state.json` for the settings window:
  running, paused, devices, recent apps, counters and taken shortcuts.

Messages the settings window can post (`WM_APP` + n): `0x100` reload settings,
`0x101` open settings, `0x102` quit, `0x103` toggle pause, `0x104` write `state.json` now.

## Measuring it

`tools/probe` runs the real engine against synthetic, tagged wheel events and records what
comes out. It checks:

- **One notch:** exactly 120 units delivered, first output within 4 ms, 95% reached
  between 180 and 280 ms (at Glide 220 ms), and even frame spacing.
- **Steady spin at 12 notches/s:** the total is exact, and ripple stays under 15%.
- **Reversal, acceleration and paused pass-through.**

Typical results on a 60 Hz display:
- first output about 0.7 ms after the notch;
- 95% reached at 221 ms;
- frames 16.97 ± 0.3 ms apart;
- steady-spin ripple 6–8%.
