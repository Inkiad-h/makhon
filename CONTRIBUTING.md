# Contributing to Makhon

Thanks for helping make scrolling smoother! Bug reports, ideas and pull requests are all
welcome.

## Reporting bugs

Open an issue with the **Bug report** form. The most useful details are the app you were
scrolling in, your mouse, your monitor's refresh rate, and exact steps. A log helps a lot:
start Makhon with `MAKHON_LOG=1` set and attach the end of `%LOCALAPPDATA%\Makhon\makhon.log`.

Security problems go through [private reporting](SECURITY.md), not public issues.

## Building

See [Building](README.md#building) in the README. In short: Rust (stable, MSVC), the .NET 10
SDK, the Visual Studio C++ build tools, and optionally Inno Setup 6 for the installer. Then:

```powershell
powershell -ExecutionPolicy Bypass -File build.ps1
```

## Before you open a pull request

- For anything bigger than a small fix, open an issue first so we can agree on the approach.
- `cargo test --workspace`, `cargo fmt --all --check` and `cargo clippy --workspace` should
  all pass. CI runs them on every pull request.
- UI changes must look right in both light and dark mode, and follow the Windows setting by
  default.
- Keep the engine lean. It runs a low-level mouse hook, so the hook thread must never block,
  allocate in the hot path, or wait on I/O. [docs/ENGINE.md](docs/ENGINE.md) explains why.
- New settings need a sensible default, a line in [docs/SETTINGS.md](docs/SETTINGS.md), and
  must keep loading older `settings.json` files.
- Update [CHANGELOG.md](CHANGELOG.md) under **Unreleased**.

## The end-to-end probe

`tools/probe` drives the real engine with synthetic wheel events to measure latency and
smoothness. It briefly takes over the wheel, so only run it when you aren't using the mouse.

## Releasing (maintainer)

Publishing a GitHub release builds the installers from its tag and attaches them. The last file
it adds is `makhon-update.txt`, signed by `tools/sign-update.ps1`; installed copies only update
to a release that has it. Pre-releases are never offered.

The signing key is the repository secret `MAKHON_UPDATE_KEY`, and its public half is
`core/update-key.txt`. Keep a backup of the private key somewhere safe: GitHub doesn't show
secrets again, and installed copies trust no other key. If it is lost, make a new pair with
`tools/sign-update.ps1 -NewKey <file>`; everyone then has to install one version by hand.

## License

By contributing, you agree that your contributions are licensed under the [MIT License](LICENSE).
