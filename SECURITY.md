# Security

Makhon installs a low-level mouse hook, so security problems matter. Thank you
for reporting them responsibly.

## Reporting a vulnerability

Please **don't open a public issue**. Report it privately through
[GitHub's private vulnerability reporting](https://github.com/Inkiad-h/makhon/security/advisories/new).
You'll get a reply within a week. Fixed issues are credited in the release notes unless you
prefer otherwise.

## Supported versions

Only the latest release gets security fixes.

## What Makhon does and doesn't do

- It has no telemetry or analytics. It goes online only to update: when you press **Check for
  updates**, or once a day if you turn on automatic updates (off by default). The engine itself
  never does; a separate, short-lived `makhon.exe --update` process downloads from this
  repository's releases over HTTPS. The Microsoft Store version never goes online.
- It installs an update only if it is newer, and its size and SHA-256 match a list signed with
  Makhon's own ECDSA P-256 key. The public key is in [core/update-key.txt](core/update-key.txt);
  the private key isn't in this repository. A changed release file or a hijacked download is
  discarded.
- It reads mouse wheel events and which modifier keys are held. It has no keyboard hook:
  shortcuts use the standard `RegisterHotKey`, so it never sees or stores your typing.
- It writes only to `%APPDATA%\Makhon` (settings), `%LOCALAPPDATA%\Makhon` (status,
  downloaded updates, settings backups and an opt-in log), and its own `Run` entry under `HKEY_CURRENT_USER` when "Start with Windows"
  is on. While an update installs there is also a `RunOnce` entry, which undoes the update if
  the PC loses power. The Microsoft Store version writes the same files into its package storage and uses
  the package's startup task instead of the `Run` entry.
- It runs without admin rights and leaves windows running as administrator alone.
