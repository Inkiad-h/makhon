<p align="center">
  <img src="assets/makhon.png" width="96" height="96" alt="Makhon logo">
</p>

<h1 align="center">Makhon</h1>

<p align="center">
  Smooth, buttery mouse-wheel scrolling for every Windows app.<br>
  Free and open source.
</p>

<p align="center">
  <a href="https://github.com/Inkiad-h/makhon/releases/latest"><img src="https://img.shields.io/github/v/release/Inkiad-h/makhon?label=download" alt="Latest release"></a>
  <a href="https://github.com/Inkiad-h/makhon/actions/workflows/ci.yml"><img src="https://github.com/Inkiad-h/makhon/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Inkiad-h/makhon" alt="MIT License"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4" alt="Windows 10 and 11">
</p>

<p align="center">
  <b><a href="https://github.com/Inkiad-h/makhon/releases/latest">Download the latest release</a></b>
</p>

<p align="center">
  <img src="docs/images/scrolling-light.png#gh-light-mode-only" width="760" alt="Makhon settings, Scrolling page">
  <img src="docs/images/scrolling-dark.png#gh-dark-mode-only" width="760" alt="Makhon settings, Scrolling page">
</p>

**মাখন** (makhon) is Bengali for butter. Makhon makes the mouse wheel glide smoothly in every
Windows app.

Each wheel notch starts a short, smooth glide instead of a jump. Spinning faster keeps the
page moving at a steady speed, with no pulsing between notches. Reversing direction stops
the glide at once, and a click stops it where it is.

- **Fast.** The engine is a small native Rust program (about 0.5 MB). The first scroll step
  goes out in under a millisecond after the notch. After that it sends one step per refresh
  of the monitor under the cursor (60, 144, 240 Hz...). When you aren't scrolling it sleeps
  and uses no CPU.
- **Feels right.** A critically damped spring gives each notch an exact distance and a set
  glide time, at any frame rate. Optional acceleration and touchpad-style momentum.
- **Stays out of the way.** These are left alone: Ctrl + wheel (zoom), fullscreen games,
  precision touchpads, and windows running as administrator. Older apps that only scroll
  whole lines (File Explorer, for example) get whole lines, so they don't stutter.
- **Per app and per mouse.** Any app can have its own feel, or have Makhon turned off. Any
  mouse can have its own distance, or have smoothing turned off.
- **A real Windows 11 settings app.** Built with WinUI 3 and Fluent design, light and dark
  mode (follows Windows by default), and a live curve preview with a "Try it" area.

## Installing

Makhon runs on 64-bit Windows 10 (version 2004 or later) and Windows 11. Nothing else needs
to be installed first.

Download `Makhon-<version>-Setup.exe` from the
[latest release](https://github.com/Inkiad-h/makhon/releases/latest) and run it. It installs
for your user only, into `%LOCALAPPDATA%\Programs\Makhon`, so it needs no admin rights. It
adds a Start menu entry and an entry in **Settings → Apps** for uninstalling. Running a newer
setup upgrades in place and keeps your settings.

**Windows on ARM** (Snapdragon PCs): download `Makhon-<version>-arm64-Setup.exe` instead. The
ARM64 version is in beta: it's tested on ARM64 virtual machines, but not yet on a real ARM PC.
If something feels off, please [open an issue](https://github.com/Inkiad-h/makhon/issues). On
Windows 11 the regular setup also works, through emulation.

Prefer no installer? Unzip `Makhon-<version>-x64.zip` (or `-arm64.zip`) to a folder that will stay put, and
run `makhon.exe` from there.

**"Windows protected your PC"?** Makhon isn't code-signed yet, so SmartScreen may warn about
it the first time. Click **More info → Run anyway**. Each release lists SHA-256 checksums in
`SHA256SUMS.txt`, so you can check your download with
`Get-FileHash Makhon-<version>-Setup.exe`.

### Updates

**Settings → Updates** has a **Check for updates** button, and a switch for checking by itself.
The switch is off until you change it, and Makhon asks once, the first time you open it:

- **Off**: Makhon only goes online when you press the button.
- **Tell me**: it asks GitHub once a day and tells you about a new version.
- **Install automatically**: it also downloads the new version and installs it once you've been
  away from the PC for a few minutes, with nothing in fullscreen.

An update keeps all your settings. Makhon backs them up first (the last five backups are in
`%LOCALAPPDATA%\Makhon\backups`), and if the new version doesn't start properly or the update is
interrupted, it puts the old version back. Only updates signed with Makhon's own key are
installed.

The zip version tells you about a new version but never changes its own folder. The Microsoft
Store version is updated by the Store. Makhon 0.1.1 and older can't update themselves, so
install the next version by hand.

### Privacy

No telemetry, no analytics, no account. Makhon stays offline unless you check for updates or
turn on automatic updates; then it only downloads from its GitHub releases page. It watches the
mouse wheel only, and has no keyboard hook. See [SECURITY.md](SECURITY.md) for exactly what it
reads and writes.

## Using it

Run Makhon. The settings window opens the first time and Makhon starts smoothing.
After that it lives in the tray:

| In the tray | |
|---|---|
| Click the icon | Open settings |
| Right-click | Open settings, Pause, Turn off for the app in front, Quit |

Keys while scrolling. You can change the precise and fast keys under
**Behaviour → Keys while scrolling**:

| | |
|---|---|
| Alt + wheel | Short, precise steps |
| Win + wheel | Fast: about 4× the distance, for long pages |
| Shift + wheel | Scroll sideways |
| Ctrl + wheel | Untouched, so apps can zoom |
| Any other keys, or with a mouse button held | Untouched |

Alt and Win are the defaults because apps ignore them on the wheel. With Ctrl held the page
would zoom, and with Shift it would scroll sideways. Makhon also stops a released Alt from
opening the app's menu, and a released Win from opening Start.

Global shortcuts work from any app. They start blank; set them under
**Behaviour → Shortcuts**:

- **Pause smoothing** everywhere.
- **Turn Makhon off for the app in front**, or back on.
- **Switch feel** between Snappy, Balanced and Glide, plus your own tuning if you had one.

Each one shows a short note at the bottom of the screen saying what changed.

**Settings → Backup** exports everything (per-app and per-mouse rules and the theme
included) as one file, and imports it again on another PC or after a reinstall.

Makhon starts with Windows by default (**Behaviour → Startup**). It adds a per-user entry
only, so it needs no admin rights and installs no services or drivers.

### Removing it

If you used the installer, uninstall Makhon from **Settings → Apps**. It quits Makhon,
removes the startup entry, and asks whether to keep your settings.

For the zip version:

1. Turn off **Start with Windows** in settings. This removes the startup entry.
2. Right-click the tray icon and choose **Quit**, or run `makhon.exe --quit`.
3. Delete the Makhon folder, `%APPDATA%\Makhon` (settings) and `%LOCALAPPDATA%\Makhon`
   (status file and log).

## Building

You need:

- [Rust](https://rustup.rs) (stable, MSVC)
- the .NET 10 SDK: `winget install Microsoft.DotNet.SDK.10`
- Visual Studio 2022 Build Tools with the C++ workload. The settings window is compiled
  ahead of time, and that step uses the MSVC linker.
- [Inno Setup 6](https://jrsoftware.org/isinfo.php) for the installer (optional):
  `winget install JRSoftware.InnoSetup`

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

The build creates:

```
dist\Makhon\makhon.exe        the engine: run this
dist\Makhon\settings\         the settings window (self-contained, no .NET install needed)
dist\Makhon-<version>-x64.zip
dist\Makhon-<version>-Setup.exe   the installer (when Inno Setup is installed)
```

Add `-Arch arm64` for the ARM64 version. It goes to `dist\arm64\Makhon`, and needs the
"MSVC ARM64/ARM64EC build tools" component of the Build Tools.

Publishing a GitHub release runs `.github/workflows/release.yml`, which builds that tag and
attaches the x64 and ARM64 installers and zips, and `SHA256SUMS.txt`. Each one is first
installed and tried out on a matching Windows machine (`tools/smoke.ps1`).

For development:

```powershell
cargo test --workspace            # engine unit tests (physics, ring buffer, settings)
cargo run -p makhon-core          # run the engine from source
dotnet build settings -p:Platform=x64
```

`MAKHON_LOG=1` writes a log to `%LOCALAPPDATA%\Makhon\makhon.log`. `MAKHON_CONFIG_DIR`
points both programs at another settings folder, which is useful for tests.

### End-to-end probe

`tools/probe` measures the real engine: latency, glide time, frame pacing and steady-spin
ripple. It does this by sending tagged synthetic wheel events and recording what comes
out.

**Warning:** it puts a nearly invisible window under the cursor and briefly takes over the
wheel, so only run it while you aren't using the mouse:

```powershell
cargo run -p makhon-probe --release
```

## Layout

| Path | What it is |
|---|---|
| `core/` | The engine, `makhon.exe` (Rust, Win32 via `windows-sys`) |
| `settings/` | The settings window, `Makhon.Settings.exe` (C#, WinUI 3, Native AOT) |
| `tools/probe/` | End-to-end timing probe |
| `installer/` | The Inno Setup script for `Makhon-<version>-Setup.exe`, and its window (`window.iss`) |
| `store/` | The Microsoft Store package and listing (`build-store.ps1`; see `store/README.md`) |
| `.github/` | CI, release workflow, issue and pull request templates |
| `assets/` | Icon sources (`make-icons.ps1`) |
| `docs/ENGINE.md` | How the engine works and why |
| `docs/SETTINGS.md` | The settings file, field by field |

## Contributing

Bug reports, ideas and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) to
get started, and [CHANGELOG.md](CHANGELOG.md) for what changed in each release.

## Credits

Makhon is developed by [Inkiad Haider](https://inkiadh.studio/) from
[Indiscreet.studio](https://indiscreet.studio/).

## License

Makhon is free and open source under the [MIT License](LICENSE). The components it ships
with are listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
