# Publishing Makhon on the Microsoft Store

Makhon goes to the Store as an **MSIX package** (`dist\Makhon-<version>.msixbundle`, x64 and
ARM64 in one file). Microsoft signs it when it passes certification, so no code-signing
certificate is needed, and the Store handles installs, updates and clean uninstalls.

| File | What it is |
|---|---|
| `store/Package.appxmanifest` | The package manifest. Holds the identity Partner Center gives you |
| `store/Images/` | Package logos at every scale (made by `assets/make-icons.ps1`) |
| `store/listing/` | Images uploaded to the listing itself |
| `store/listing.md` | Every text field of the listing, ready to paste |
| `build-store.ps1` | Builds the bundle (`-Test` for a signed copy to try on your PC) |
| `tools/smoke-store.ps1` | CI: installs the test package and opens the settings window |
| `PRIVACY.md` | The privacy policy the listing links to |

## How the Store version differs

- **Start with Windows** is the package's startup task, not the `Run` registry key (a
  package can't write that key). The engine leaves the key alone when it runs from the
  package and tells a sign-in start from a normal one by asking Windows
  (`core/src/package.rs`). The switch on the Behaviour page drives the task
  (`settings/Services/Packaged.cs`). If the user turns Makhon off in **Settings > Apps >
  Startup**, the switch says so, because only Windows Settings can turn it back on.
- **Settings files** under `%APPDATA%\Makhon` and `%LOCALAPPDATA%\Makhon` are redirected by
  Windows into the package's own storage and deleted on uninstall. Both programs see the
  same redirected files. "Open the settings folder" points Explorer at the real location.
- The settings window uses the **shared Windows App SDK runtime** from the Store instead of
  bringing its own copy. That makes the download 4.8 MB, against 19 MB for the installer.
- The installer and zip on GitHub are unchanged.

## One-time setup

1. **Developer account.** Sign up at https://storedeveloper.microsoft.com as an
   **individual** (free for individuals; it asks for a government ID and a selfie to verify
   you). A company account costs a fee and needs a registered business. The publisher
   display name is public: "Indiscreet.studio" matches the GitHub releases and the installer.
2. **Reserve the name.** Partner Center > Apps and games > New product > MSIX or PWA app >
   "Makhon".
3. **Copy the identity.** Makhon > Product management > Product identity. Put these into
   `store/Package.appxmanifest`:
   - `Package/Identity/Name` into `Identity Name="..."`
   - `Package/Identity/Publisher` into `Identity Publisher="CN=..."`
   - `Package/Properties/PublisherDisplayName` into `<PublisherDisplayName>`

   Commit it. From then on CI also builds the real package, and publishing a GitHub
   release leaves a `store-bundle` artifact on the Release run, ready to upload.

## Try it on your PC first

```powershell
powershell -ExecutionPolicy Bypass -File build-store.ps1 -Test -Arch x64
```

It prints three steps: quit the installed Makhon, trust the test certificate once (admin
PowerShell), and `Add-AppxPackage`. Things to check:

- Start > Makhon opens the settings window and the tray icon appears.
- Scrolling glides in a few apps.
- Sign out and in: Makhon starts in the tray without opening the settings window.
- Behaviour > Start with Windows off, then sign out and in: Makhon doesn't start.
- Settings > Apps > Startup shows Makhon, and turning it off there shows the note on the
  Behaviour page.
- Settings > Backup export and import, and "Settings file" opens a folder with
  `settings.json` in it.

Remove it with `Get-AppxPackage Makhon.LocalTest | Remove-AppxPackage`. The test package
has its own identity, so it never clashes with the Store one.

Optional: run the **Windows App Certification Kit** (in the Windows SDK, admin) on the test
bundle. It runs many of the checks Store certification runs:
`appcert.exe test -appxpackagepath dist\Makhon-<version>-test.msixbundle -reportoutputpath target\wack.xml`

## Each submission

1. Bump the version in `Cargo.toml`, `core/makhon.rc`, `core/makhon.manifest`,
   `settings/app.manifest` and `settings/Makhon.Settings.csproj` as for any release, and
   update `CHANGELOG.md`. The Store refuses a package whose version isn't higher than the
   last one it accepted.
2. Build the bundle: run `build-store.ps1` (needs the ARM64 build tools on this PC), or
   publish the GitHub release and download the `store-bundle` artifact from the Release run.
3. Partner Center > Makhon > Start submission:
   - **Pricing and availability**, **Properties**, **Age ratings**, **Store listings**: from
     `store/listing.md` (only needed the first time; later submissions copy them).
   - **Packages**: upload `Makhon-<version>.msixbundle`. Device family: Windows 10/11
     Desktop.
   - **Submission options**: paste the certification notes from `store/listing.md`. They
     explain the `runFullTrust` capability (the mouse hook, SendInput, tray icon).
4. Submit. Certification usually takes 1 to 3 business days. Questions from reviewers arrive
   by email and in Partner Center.

## If both versions are installed

The GitHub version and the Store version can be installed side by side, but only one
engine runs at a time (the second one sees the first and exits). Uninstall the GitHub
version before switching, or keep it with Start with Windows turned off.
