# Changelog

All notable changes to Makhon are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.2] - 2026-12-19

### Changed

- The installer is now a single window that looks like the Windows 11 App Installer: it uses
  your accent colour, follows light and dark mode, and can start Makhon when it's done. It no
  longer asks for a folder; run the setup with `/DIR="C:\path"` to pick one.

### Added

- Updates, in Settings: check with a button, or let Makhon check once a day and either tell you
  or install while you're away from the PC. Automatic checks are off until you turn them on;
  a banner offers that once and links to the privacy policy. Your settings are backed up
  first, a version that doesn't work is undone, and only updates signed with Makhon's own key
  are installed. The zip version only tells you.
- Microsoft Store package (MSIX, x64 and ARM64), built by `build-store.ps1`. In the Store
  version, Start with Windows is the package's startup task, so it also shows up in
  Settings > Apps > Startup.
- Privacy policy (PRIVACY.md).

### Fixed

- One bad value in `settings.json` no longer resets every setting, and settings from a newer
  version are kept instead of dropped.

## [0.1.1] - 2026-12-11

### Changed

- Momentum is now off in every feel, including Glide. Turn it on with the Momentum switch
  on the Scrolling page if you want it.

### Fixed

- Shift + scroll now scrolls sideways in apps that ignored it or scrolled vertically while
  Makhon was running. Each app can pick another way under Apps -> Shift + scroll.

### Added

- Native ARM64 build (beta) for Windows on ARM, with its own installer and zip. It is tested
  on ARM64 virtual machines but not yet on a real ARM PC, so reports are very welcome.
- About page: the Donate button now opens Buy Me a Coffee, and a new banner links to the
  GitHub repository so you can star it.

## [0.1.0] - 2026-12-05

The first public release.

### Smooth scrolling

- Every wheel notch starts a short glide driven by a critically damped spring, sent once per
  refresh of the monitor under the cursor (60, 144, 240 Hz...). The first step goes out in
  under a millisecond.
- Steady speed while spinning, instant stop on reversing, and a click stops the glide.
- Three feels (Snappy, Balanced, Glide) or your own distance, glide time, acceleration and
  touchpad-style momentum, with a live curve preview and a "Try it" area.
- Smooth sideways scrolling for tilt wheels and Shift + wheel.
- Leaves alone: Ctrl + wheel (zoom), fullscreen games, precision touchpads, and windows
  running as administrator. Apps that only scroll whole lines get whole lines.

### Keys and shortcuts

- Alt + wheel for short, precise steps; Win + wheel for fast, long-page scrolling. Both keys
  can be changed.
- Optional global shortcuts to pause smoothing, turn Makhon off for the app in front, and
  switch feel, each with a small on-screen note.

### Per app and per mouse

- Give any app its own feel, or turn Makhon off for it.
- Give any mouse its own distance, or turn smoothing off for it.

### Settings app

- Windows 11 settings window (WinUI 3, Fluent design) with light and dark mode that follows
  Windows by default.
- Export and import all settings as one backup file.
- Tray icon with pause, turn off for the app in front, and quit.
- Starts with Windows by default, through a per-user entry: no admin rights, services or
  drivers.

### Install

- Per-user installer (`Makhon-0.1.0-Setup.exe`) that needs no admin rights, and a portable zip.

[Unreleased]: https://github.com/Inkiad-h/makhon/compare/v0.1.2...HEAD
[0.1.2]: https://github.com/Inkiad-h/makhon/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/Inkiad-h/makhon/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Inkiad-h/makhon/releases/tag/v0.1.0
