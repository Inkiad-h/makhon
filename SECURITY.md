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

- It never connects to the network. There is no telemetry, update check or analytics.
- It reads mouse wheel events and which modifier keys are held. It has no keyboard hook:
  shortcuts use the standard `RegisterHotKey`, so it never sees or stores your typing.
- It writes only to `%APPDATA%\Makhon` (settings), `%LOCALAPPDATA%\Makhon` (status and an
  opt-in log), and its own `Run` entry under `HKEY_CURRENT_USER` when "Start with Windows"
  is on.
- It runs without admin rights and leaves windows running as administrator alone.
