# Privacy policy

*Makhon, by Inkiad Haider (Indiscreet.studio). Last updated 18 December 2026.*

Makhon collects no personal information. Nothing about you or what you do leaves your PC.

## What Makhon reads

To smooth scrolling, Makhon watches mouse wheel movement and checks which modifier keys
(Ctrl, Alt, Shift, Win) are held at that moment. It does not record your typing: it has no
keyboard hook, and its global shortcuts use the standard Windows hotkey API, which only
reports the shortcuts Makhon registered.

It also notes which app is under the cursor, so per-app settings work, and which mouse sent
the wheel event, so per-mouse settings work. A short list of recently used apps and the
connected mice is kept on your PC for the settings window to show.

## What Makhon stores

Only on your PC, in your own user folders:

- your settings (`settings.json`);
- a status file the settings window reads (running state, connected mice, recent apps,
  scroll counters);
- if you check for updates: when it last checked, the result, a downloaded update until it is
  installed, and backups of your settings from before the last five updates;
- a diagnostic log, only if you turn it on with `MAKHON_LOG=1`.

The Microsoft Store version keeps these files in the app's own storage, and Windows deletes
them when you uninstall Makhon.

## What Makhon sends

Nothing about you. There is no telemetry, analytics, crash reporting or advertising.

Makhon stays offline unless you use updates, which are off by default. When you press **Check
for updates**, or once a day if you turn on automatic updates, it downloads a small file from
Makhon's releases on GitHub, and the installer if there is a new version. These are ordinary
downloads: Makhon adds no identifier, not even the version you have. Like any website, GitHub
sees your IP address; see
[GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
The Microsoft Store version has no update check, because the Store updates it, and never
connects to the internet.

Links to GitHub and Buy Me a Coffee open in your browser only when you click them.

The Microsoft Store may collect its own data about installs and crashes under
[Microsoft's privacy statement](https://privacy.microsoft.com/privacystatement). Makhon does
not add anything to it.

## Children

Makhon collects no information from anyone, including children.

## Changes

Changes to this policy are listed in this file's history on GitHub.

## Contact

Questions: [open an issue](https://github.com/Inkiad-h/makhon/issues). Security problems:
see [SECURITY.md](SECURITY.md).
