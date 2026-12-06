# The macOS launcher: Horizon.app in a .dmg

`package.sh BINARY VERSION OUTDIR [arm64|x64]` (run by `.github/workflows/launcher.yml` for both macOS
builds) makes:

- `Horizon.app`: `Contents/MacOS/horizon-launcher`, `Contents/Info.plist` (this folder's, bundle
  id `dev.horizon.launcher`, macOS 10.15.7 or later on Intel, 11.0 on Apple Silicon),
  `Contents/Resources/horizon.icns`
  (`packaging/icons`, from `cargo run -p xtask -- icons`).
- `horizon-launcher-macos-ARCH.dmg`: the installer. Opening it shows the app and a link to
  Applications over `background.png` / `background@2x.png` (drawn from `background.html`); the
  player drags one onto the other. Built by [dmgbuild](https://github.com/dmgbuild/dmgbuild),
  which writes the Finder layout without a GUI session. ARCH is the build's: `arm64`, or `x64`
  for Intel Macs, Catalina included.
- `horizon-launcher-macos-ARCH.zip`: the same app, zipped with `ditto`. Its name is the release
  asset the launcher updates itself from (`backend.rs`'s `PLATFORMS`) and the one `install.sh`
  downloads: inside Horizon.app it replaces the whole bundle (copied beside it, then swapped in
  by renaming, then restarted); a bare `horizon-launcher` binary, as launchers before the app
  shipped, finds the binary inside the zip and replaces only itself. `install.sh` puts
  Horizon.app in `~/Applications` and starts it through a small `exec` wrapper in `~/.local/bin`:
  macOS reports the path a process started from, so a symlink would hide the app from the
  launcher's own updater.

## macOS 10.15.7 (Catalina)

Intel Macs on Catalina are supported by the x64 build. Two things make that true, and a
release misses them if it is built the usual way on a newer Mac:

- Build with `MACOSX_DEPLOYMENT_TARGET=10.15` (the CI's `macos-15-intel` job and
  `.github/workflows/macos-catalina.yml` set it). Without it, the Mach-O's minimum follows the
  builder's SDK and Catalina refuses to start it.
- `package.sh` sets the Intel app's `LSMinimumSystemVersion` to `10.15.7` (`Info.plist`
  itself says 12.0, which the Apple Silicon app keeps).
- `launcher/third_party/gpui-fast-apple` patches GPUI Fast's build script to compile its
  Metal library for 10.15 (upstream marked it macOS 12), so a Catalina Mac loads the
  precompiled shaders. The build needs Xcode's `xcrun metal`.
- `launcher/third_party/gpui-fast-macos` patches GPUI Fast's drag images to use
  `iconForFileType:` instead of `UTType`, so the app links no `UniformTypeIdentifiers.framework`
  (macOS 11). `package.sh` refuses a binary that links it.

`package.sh` refuses an x64 app that needs a newer system: it runs
`tools/macos_compat.py check … --max 10.15.7 --arch x86_64`, which reads the Mach-O's
`LC_BUILD_VERSION` and the linked frameworks (one from after Catalina, such as
ScreenCaptureKit, would make the app unloadable there).

Preparing the game needs Java 25. Mojang's own macOS Java 25 is built for macOS 11, so on
Catalina install [Liberica JDK 25](https://bell-sw.com/pages/downloads/) (BellSoft builds it
for macOS 10.12 and later) before pressing Prepare; the launcher finds it in
`/Library/Java/JavaVirtualMachines`. The full test guide, including a Catalina VM and a real
Mac, is [docs/macos-catalina.md](../../docs/macos-catalina.md).

## Signing and notarization

Releases are signed with Ludovic's **Developer ID** ("Developer ID Application: Ludovic Marie
(YYJU63HSD4)"), with the hardened runtime and a secure timestamp, then **notarized** by Apple and
**stapled**, so Gatekeeper opens them on any Mac without a warning, offline too:

- the launcher (`package.sh`): Horizon.app is signed, notarized and stapled first, so the zip the
  launcher updates itself from and the .dmg both hold it stapled; then the .dmg is signed,
  notarized and stapled. The script ends with what Gatekeeper says of each, which must read
  `accepted` and `source=Notarized Developer ID`.
- the game (`.github/workflows/release.yml`): `horizon-client`, `horizon-ctl` and
  `horizon-prepare` are signed right after they are built (so the checks and the 1500-frame smoke
  run use them as players will), and the zip is notarized. Programs outside a bundle can't hold a
  ticket: Gatekeeper asks Apple online the first time each one runs.

No entitlements are needed. The launcher checks an update's signature before swapping the new
Horizon.app in, and again where it lands; when it doesn't hold, the old app is put back.

The switch is the repository variable `MACOS_SIGN_IDENTITY`: set to the identity's name, the
builds sign and notarize; empty (as in forks), they are signed **ad hoc** as before. This fork's
`launcher.yml` runs on GitHub's hosted macOS runners, which have no signing keychain, so its
builds are ad hoc and the Gatekeeper flow below applies; the Developer ID steps need a runner
where `keychain.sh unlock` finds the keychain.

### The signing keychain on the Mac mini

The release runner (`ludovics-mac-mini-release`, label `horizon-release`, `MAC_RUNNER`) is a
LaunchAgent whose jobs run in their own security session, where the login keychain is locked.
So signing uses a keychain of its own, `~/Library/Keychains/horizon-signing.keychain-db`,
holding only the Developer ID identity, Apple's "Developer ID Certification Authority" and the
notarytool profile `horizon-notary` (an App Store Connect API key of Horizon's own Apple team,
YYJU63HSD4, the team of the Developer ID above; never a key of another team). Its password is the item "Horizon signing keychain" in the Agents vault.
`keychain.sh unlock` (each job's first macOS step) reads it with the fleet's 1Password service
account, unlocks the keychain, checks the identity and the profile are there and hands both to
the later steps; `keychain.sh lock` ends the job. Nothing secret is in the repository or on
GitHub, and nothing is printed.

Setting it up again (a new Mac, a renewed certificate):

1. `packaging/macos/keychain.sh create`: the keychain, locked after two hours idle and on sleep.
2. In Keychain Access on the Mac (the login keychain, *My Certificates*), right-click
   "Developer ID Application: Ludovic Marie (YYJU63HSD4)", *Export…*, save it as a .p12 with a
   password; then in the Mac's Terminal `packaging/macos/keychain.sh import FILE.p12`. It asks for
   that password, imports the identity and its intermediate, removes any other identity, lets
   `codesign` use the key without a prompt and deletes the .p12. (The login keychain also holds
   other people's Apple Development and Distribution identities: never those.)
3. `packaging/macos/keychain.sh notary`: the notarytool profile, from team YYJU63HSD4's App Store
   Connect API key in the Agents vault (written to a private temporary file and deleted). Name its
   1Password item with `MACOS_NOTARY_ITEM`: the script's default still points at another team's key,
   which Horizon must never use.
4. The repository variable `MACOS_SIGN_IDENTITY`.

The certificate and its intermediate expire on 1 February 2027: renew the certificate in the
Apple Developer account before then and repeat step 2.

Signing by hand, as the workflow does:

```sh
export MACOS_SIGN_IDENTITY="Developer ID Application: Ludovic Marie (YYJU63HSD4)"
export MACOS_SIGN_KEYCHAIN=~/Library/Keychains/horizon-signing.keychain-db MACOS_NOTARY_PROFILE=horizon-notary
packaging/macos/keychain.sh unlock
packaging/macos/package.sh target/release/horizon-launcher 0.0.0 out
packaging/macos/keychain.sh lock
```

### Gatekeeper with an ad hoc build

An ad hoc build (a fork's, or `package.sh` without `MACOS_SIGN_IDENTITY`) is consistent and runs
on Apple Silicon, but Gatekeeper doesn't know the developer. The first time it is opened after
downloading:

- macOS 14 and earlier: right-click (or Control-click) Horizon in Applications, choose **Open**,
  then **Open** in the dialog.
- macOS 15 and later: open it once (it is refused), then **System Settings › Privacy & Security**,
  **Open Anyway** next to "Horizon was blocked", and confirm.

After that it opens normally, and its own updates don't ask again (they aren't downloaded by a
browser, so they carry no quarantine flag).
