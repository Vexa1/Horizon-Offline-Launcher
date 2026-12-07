# The macOS launcher: Horizon.app in a .dmg

This fork releases Intel Macs only. `package.sh BINARY VERSION OUTDIR` (run by
`.github/workflows/launcher.yml` on `macos-15-intel`) makes:

- `Horizon.app`: `Contents/MacOS/horizon-launcher`, `Contents/Info.plist` (this folder's, bundle
  id `dev.horizon.launcher`, macOS 10.15.7 or later), `Contents/Resources/horizon.icns`
  (`packaging/icons`, from `cargo run -p xtask -- icons`).
- `horizon-launcher-macos-x64.dmg`: the installer. Opening it shows the app and a link to
  Applications over `background.png` / `background@2x.png` (drawn from `background.html`); the
  player drags one onto the other. Built by [dmgbuild](https://github.com/dmgbuild/dmgbuild),
  which writes the Finder layout without a GUI session.
- `horizon-launcher-macos-x64.zip`: the same app, zipped with `ditto`. Its name is the release
  asset the launcher updates itself from (`backend.rs`'s `PLATFORMS`) and the one `install.sh`
  downloads: inside Horizon.app it replaces the whole bundle (copied beside it, then swapped in
  by renaming, then restarted). `install.sh` puts Horizon.app in `~/Applications` and starts it
  through a small `exec` wrapper in `~/.local/bin`: macOS reports the path a process started
  from, so a symlink would hide the app from the launcher's own updater.

## macOS 10.15.7 (Catalina)

The Intel build targets Catalina. Two things make that true, and a release misses them if it is
built the usual way on a newer Mac:

- Build with `MACOSX_DEPLOYMENT_TARGET=10.15` (`.github/workflows/launcher.yml` sets it). Without
  it, the Mach-O's minimum follows the builder's SDK and Catalina refuses to start it.
- `Info.plist` says `LSMinimumSystemVersion` 10.15.7, and `package.sh` refuses an app that says
  anything else.
- `launcher/third_party/gpui-fast-apple` patches GPUI Fast's build script to compile its
  Metal library for 10.15 (upstream marked it macOS 12), so a Catalina Mac loads the
  precompiled shaders. The build needs Xcode's `xcrun metal`.
- `launcher/third_party/gpui-fast-macos` patches GPUI Fast's drag images to use
  `iconForFileType:` instead of `UTType`, so the app links no `UniformTypeIdentifiers.framework`
  (macOS 11). `package.sh` refuses a binary that links it.

`package.sh` refuses an app that needs a newer system: it runs
`tools/macos_compat.py check … --max 10.15.7 --arch x86_64`, which reads the Mach-O's
`LC_BUILD_VERSION` and the linked frameworks (one from after Catalina, such as
ScreenCaptureKit, would make the app unloadable there).

Preparing the game needs Java 25. Mojang's own macOS Java 25 is built for macOS 11, so on
Catalina install [Liberica JDK 25](https://bell-sw.com/pages/downloads/) (BellSoft builds it
for macOS 10.12 and later) before pressing Prepare; the launcher finds it in
`/Library/Java/JavaVirtualMachines`. The full test guide, including a Catalina VM and a real
Mac, is [docs/macos-catalina.md](../../docs/macos-catalina.md).

## Signing and notarization

`package.sh` signs **ad hoc** (`codesign --sign -`) unless `MACOS_SIGN_IDENTITY` names a
"Developer ID Application: …" identity, in which case it signs with the hardened runtime and a
secure timestamp, and with `MACOS_NOTARY_PROFILE` too, notarizes and staples the app and the
.dmg. No entitlements are needed. The launcher checks an update's signature before swapping the
new Horizon.app in, and again where it lands; when it doesn't hold, the old app is put back.

GitHub's hosted macOS runners have no Developer ID keychain, so `.github/workflows/launcher.yml`
builds ad hoc and the Gatekeeper flow below applies; the Developer ID steps need a runner where
`keychain.sh unlock` finds the keychain (Ludovic's Mac mini, upstream's release runner).

The release checksums are separate from the app's signature: without a `RELEASE_SIGNING_KEY`
secret the releases carry `SHA256SUMS` alone, which the launcher checks every download against.
To sign them, from the repository root:

```sh
cargo run --locked -p horizon-release-sign -- keygen --public-out key.pub \
  | gh secret set RELEASE_SIGNING_KEY --repo Vexa1/Horizon-Offline-Launcher
```

Put `key.pub`'s line in `crates/horizon-release-sign/release-keys.txt`, delete the file, and the
workflow signs every release with `horizon-release-sign sign` (no OpenSSL needed).

### Gatekeeper with an ad hoc build

An ad hoc build is consistent, but Gatekeeper doesn't know the developer. The first time it is
opened after downloading:

- macOS 14 and earlier: right-click (or Control-click) Horizon in Applications, choose **Open**,
  then **Open** in the dialog.
- macOS 15 and later: open it once (it is refused), then **System Settings › Privacy & Security**,
  **Open Anyway** next to "Horizon was blocked", and confirm.

After that it opens normally, and its own updates don't ask again (they aren't downloaded by a
browser, so they carry no quarantine flag).
