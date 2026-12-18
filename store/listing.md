# Store listing: text to paste into Partner Center

Makhon > Store listings > English (United States). Each heading is a field. Character
limits are Partner Center's.

## Product name

Makhon

(Reserved under Product management > Product identity. If "Makhon" is taken, try
"Makhon Smooth Scrolling".)

## Short description (1,000 max; shown at the top of the listing)

Smooth, buttery mouse-wheel scrolling for every Windows app. Each wheel notch becomes a short
glide instead of a jump. Free and open source, with no ads, no account and no internet use.

## Description (10,000 max)

Makhon makes the mouse wheel glide in every Windows app. মাখন (makhon) is Bengali for butter.

Each wheel notch starts a short, smooth glide instead of a jump. Spinning faster keeps the
page moving at a steady speed, with no pulsing between notches. Reversing direction stops
the glide at once, and a click stops it where it is.

FAST
The engine is a small native program. The first scroll step goes out in under a millisecond
after the notch, then one step per refresh of the monitor under the cursor (60, 144, 240 Hz
and more). When you aren't scrolling it sleeps and uses no CPU.

FEELS RIGHT
Pick Snappy, Balanced or Glide, or tune your own distance, glide time, acceleration and
touchpad-style momentum, with a live curve preview and a "Try it" area.

STAYS OUT OF THE WAY
Ctrl + wheel (zoom), fullscreen games, precision touchpads and windows running as
administrator are left alone. Older apps that scroll whole lines get whole lines, so they
don't stutter.

PER APP AND PER MOUSE
Give any app its own feel, or turn Makhon off for it. Give any mouse its own distance, or
turn smoothing off for it.

KEYS WHILE SCROLLING
Alt + wheel for short, precise steps. Win + wheel for fast scrolling through long pages.
Shift + wheel to scroll sideways. You can change them.

A REAL WINDOWS 11 SETTINGS APP
Built with WinUI 3 and Fluent design, in light and dark mode (it follows Windows by default).

PRIVATE
Makhon never connects to the internet: no telemetry, no analytics, no account. It reads the
mouse wheel only and has no keyboard hook.

Free and open source under the MIT License: https://github.com/Inkiad-h/makhon

## What's new in this version

First release on the Microsoft Store: the same Makhon as on GitHub, now with automatic
updates through the Store.

## Product features (up to 20, 200 characters each)

1. Smooth glide for every wheel notch, in every Windows app
2. First scroll step in under a millisecond, then one step per monitor refresh
3. Snappy, Balanced and Glide feels, or tune your own
4. Optional acceleration and touchpad-style momentum
5. Per-app and per-mouse settings
6. Alt + wheel for precise steps, Win + wheel for fast, Shift + wheel for sideways
7. Leaves zoom, fullscreen games, touchpads and admin windows alone
8. Global shortcuts to pause, turn off for one app, or switch feel
9. Light and dark mode, Fluent design
10. No internet use, no telemetry, free and open source

## Screenshots (Windows desktop: 1366 x 768 or larger, PNG, up to 10)

Already in the repo, 1620 x 1140:

- `docs/images/scrolling-light.png`: "Pick a feel, or tune distance, glide time and acceleration."
- `docs/images/scrolling-dark.png`: "Light and dark mode, following Windows."

Worth adding (CI saves every settings page as `screenshots-x64` on each run):

- Behaviour page: "Keys while scrolling and global shortcuts."
- Apps page: "Turn Makhon off, or give an app its own feel."
- Devices page: "Each mouse can have its own distance."

## Store logos

- 1:1 App tile icon, 300 x 300: `store/listing/AppTileIcon-300x300.png`
  (Windows 11's Store shows this one; without it, the package logo is used.)

## Search terms (up to 7)

smooth scrolling, mouse wheel, smooth scroll, scroll, mouse, wheel, butter

## Additional information

- Copyright and trademark info: Copyright (c) 2026 Inkiad Haider. MIT License.
- Website: https://github.com/Inkiad-h/makhon (switch to the website once it has its domain)
- Support contact info: https://github.com/Inkiad-h/makhon/issues
- Privacy policy URL: https://github.com/Inkiad-h/makhon/blob/main/PRIVACY.md

## Properties

- Category: Utilities & tools
- Privacy policy: "Yes, this product accesses, collects or transmits personal information"
  is **No**. Give the URL above anyway: certification reviewers tend to ask about the mouse
  hook.
- Product declarations: none apply. Leave "This product has been tested to meet
  accessibility guidelines" unticked unless you test it.
- System requirements: Minimum hardware > Input > Mouse.

## Age ratings (IARC questionnaire)

Category: Utility, productivity, communication or other. Answer **No** to everything: no
violence, sexual content, gambling, user-to-user communication, sharing of location or
personal information, purchases, or unrestricted internet access. Expected rating: 3+ /
Everyone.

## Pricing and availability

- Base price: Free
- Markets: all
- Visibility: Public audience, discoverable in the Store

## Submission options > Notes for certification

```
Makhon is a desktop (Win32) app packaged as MSIX: a Rust engine (makhon.exe) that lives in
the notification area, and a WinUI 3 settings window (Makhon.Settings.exe).

How to test: start Makhon from Start. The settings window opens on first run and the Makhon
icon (a yellow tile) appears in the notification area. Scroll with a mouse wheel in any app (Edge, Notepad,
File Explorer): each notch glides instead of jumping. The Scrolling page has a "Try it" area.
Right-click the tray icon for Pause, Turn off for the app in front, and Quit.

A mouse with a wheel is needed; precision touchpads are deliberately left alone.

Restricted capability runFullTrust: Makhon is a full-trust desktop app. It installs a
low-level mouse hook (WH_MOUSE_LL) to receive wheel events, sends the smoothed scrolling
with SendInput, and shows a notification-area icon. It has no keyboard hook, makes no
network connections and collects no data.

Startup task: "Start with Windows" (on by default, switch on the Behaviour page) uses the
package's windows.startupTask extension, so users can also turn it off in Settings > Apps >
Startup.

Source code: https://github.com/Inkiad-h/makhon
```
