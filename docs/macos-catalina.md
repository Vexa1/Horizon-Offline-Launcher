# macOS 10.15.7 (Catalina)

The Intel builds of the launcher and the game target macOS 10.15.7. Apple Silicon Macs
start at macOS 11, so an arm64 build cannot run on Catalina: Catalina support means the
`x86_64-apple-darwin` build.

Everything the player runs is Rust. The launcher draws with GPUI (Metal through wgpu); the
game draws with wgpu on Metal. Both need a Metal-capable GPU, which every Mac that runs
Catalina has.

GPUI Fast's build script compiled its bundled Metal shaders with
`-mmacosx-version-min=12.0`, so the library it embeds could not load on 10.15 (or 11).
`launcher/third_party/gpui-fast-apple` patches it to build for 10.15 with the Metal 2.1
macOS standard (`-std=macos-metal2.1`); the shaders use no newer language features, and the
launcher then loads the precompiled library at startup.
Building the launcher on macOS needs Xcode's Metal toolchain (`xcrun metal`); without it, add
`--features gpui_platform/runtime_shaders` to compile the same shaders at startup.

GPUI Fast 0.1.13 also drew drag images with `NSWorkspace.iconForContentType:`, which links
`UniformTypeIdentifiers.framework` (macOS 11). `launcher/third_party/gpui-fast-macos` is a
small copy of that crate (MIT) whose only change is `iconForFileType:` with the same UTI
string. `tools/macos_compat.py` refuses a binary that links `UniformTypeIdentifiers`, so a
regression fails the build rather than reaching a Catalina player.

## What decides whether a build runs on 10.15.7

| Piece | Limit | Why it is not the problem |
|---|---|---|
| Rust | macOS 10.12 on x86-64 | [`*-apple-darwin`](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html) |
| winit 0.30 (the game's window) | macOS 10.11 | [winit's macOS platform docs](https://github.com/rust-windowing/winit/blob/v0.30.x/src/platform/macos.rs) |
| wgpu 30 / Metal | macOS 10.13 | `third_party/wgpu-hal/src/metal/mod.rs` states 10.13, and its 10.15 paths are guarded with `available!(macos = 10.15)` |
| GPUI Fast's bundled Metal library | was macOS 12 | `launcher/third_party/gpui-fast-apple` builds it for 10.15; the precompiled shaders load at startup |
| The Mach-O minimum of the build | must be ≤ 10.15 | Set with `MACOSX_DEPLOYMENT_TARGET=10.15`; the SDK's default is newer |
| `Info.plist` (Horizon.app) | must be ≤ 10.15.7 | `Info.plist` says 10.15.7 and `package.sh` refuses anything else; the zip and DMG hold it, and `install.sh` installs it |
| Java 25, for Prepare | **macOS 11 from Mojang**; 10.15 from BellSoft | Checked from Mojang's `java-runtime-epsilon` manifest: its `bin/java` and `libjvm.dylib` have `minos 11.0` |
| The CPUs of Catalina Macs | x86-64 with SSE2; LZCNT only from Haswell (2013) | `tools/check_cpu_baseline.py`, run by the release job: no POPCNT/LZCNT in the launcher, the client or the preparer |

The Intel release assets, `horizon-launcher-macos-x64.zip` (the archive launchers update
themselves from) and `horizon-launcher-macos-x64.dmg` (the installer), both hold
`Horizon.app`, whose `LSMinimumSystemVersion` is 10.15.7; `install.sh` installs the app in
`~/Applications`. `packaging/macos/package.sh` builds and signs it, and refuses an Intel app
whose Mach-O minimum is newer than 10.15.7. Both assets come from the same 10.15 build.

Java is the one dependency that cannot be lowered. Preparing the game runs Mojang's own
exporters on Java 25. Eclipse Temurin and the other usual JDKs dropped Catalina with Java
21 ([Adoptium #980](https://github.com/adoptium/adoptium-support/issues/980)), and Mojang's
own macOS runtime is built for 11.0. [BellSoft Liberica JDK
25](https://bell-sw.com/pages/supported-configurations) is built for macOS 10.12 and later,
including 10.15, so the launcher uses it when it is installed.

For the game's Java (17 and later), the launcher never downloads Mojang's Java on Catalina:
it stops with that explanation instead of installing a runtime that cannot start. Once
Liberica JDK 25 is installed, it is found in
`/Library/Java/JavaVirtualMachines` (through `/usr/libexec/java_home -v 25`), and Prepare
works normally. Java 8, which the oldest Java instances use, is built for macOS 10.7 and is
still downloaded as before.

## Building for Catalina

On an Intel Mac (or any Mac, cross-linking the Intel target):

```sh
cd launcher
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release
python3 ../tools/macos_compat.py check \
  target/release/horizon-launcher --max 10.15.7 --arch x86_64
```

For the game and its preparer:

```sh
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release -p horizon-client --bin horizon-client
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release -p horizon-prepare --bin horizon-prepare
python3 tools/macos_compat.py check \
  target/release/horizon-client --max 10.15.7 --arch x86_64
python3 tools/macos_compat.py check \
  target/release/horizon-prepare --max 10.15.7 --arch x86_64
```

The game release (`.github/workflows/launcher.yml`) ships this tree's `horizon-prepare` beside
`horizon-client`, so Prepare uses a 10.15 build of this fork's preparer on Catalina; the
version's own resource lock still drives what it prepares.

`tools/macos_compat.py` reads the Mach-O's `LC_BUILD_VERSION`/`LC_VERSION_MIN_MACOSX`
minimum with `otool`, and refuses a binary that links a framework introduced after
Catalina (ScreenCaptureKit, for example). It is the same check the release jobs run. A
minimum of 10.15 is what macOS reports for 10.15.0 through 10.15.7; `Info.plist` carries
the more precise `LSMinimumSystemVersion` 10.15.7.

The minimum macOS says nothing about the instructions inside: Catalina Macs go back to
2012, and an Ivy Bridge CPU (2012–2013) has no LZCNT, so one unguarded `lzcnt` in any of
the three binaries is a crash before `main` — the failure an unguarded POPCNT caused on a
Core 2 (#7264). Nothing in this tree asks for `-march=native`, `target-cpu=native`, or a `target_feature`
that adds an x86 instruction (mimalloc's C is compiled with the SDK's x86-64 default, and the
only `#[target_feature]` code is aarch64's AES), but the C and assembly in dependencies can
change with a `cargo update`, so the release job checks the built binaries with
`tools/check_cpu_baseline.py` and publishes nothing if POPCNT or LZCNT is found.

Packaging the launcher:

```sh
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release --manifest-path launcher/Cargo.toml
packaging/macos/package.sh launcher/target/release/horizon-launcher 0.0.0 out
```

`package.sh` refuses an Intel app whose minimum is newer than 10.15.7. Its
`Info.plist` says `LSMinimumSystemVersion` 10.15.7.

## Testing it

### 1. A real Intel Mac on 10.15.7 (the only complete test)

This is the only place the launcher window and the game's rendering can be confirmed,
because a virtual machine cannot give a macOS guest Metal. On the Mac:

```sh
sw_vers                         # 10.15.7
uname -m                        # x86_64
# Install the build, then:
xattr -dr com.apple.quarantine "$HOME/Applications/Horizon.app"
"$HOME/Applications/Horizon.app/Contents/MacOS/horizon-launcher" --version
```

Then, in the launcher: it installs the game build by itself, install Liberica JDK 25, press
Prepare, press Play. Check the log in `~/Library/Application Support/horizon-launcher` (or the
data folder shown in Settings) and the game's log in the game folder.

Useful checks on any binary:

```sh
otool -l horizon-launcher | grep -A4 -E 'LC_BUILD_VERSION|LC_VERSION_MIN_MACOSX'
otool -L horizon-launcher | grep -i framework
codesign --verify --strict --verbose=2 Horizon.app
```

### 2. A Catalina virtual machine (install, Prepare and the server)

VMware Fusion Pro can run a macOS 10.15 guest on an **Intel** Mac
([Broadcom's supported guest list](https://techdocs.broadcom.com/us/en/vmware-cis/desktop-hypervisors/fusion-pro/26H1/using-vmware-fusion/creating-virtual-machines/create-a-virtual-machine/creating-a-mac-os-x-virtual-machine-in-vmware-fusion.html)).
It does **not** provide 3D acceleration to a macOS guest, so `MTLCreateSystemDefaultDevice`
returns nil there: the launcher window and the game cannot render in that VM, and that is
not a bug in either program.

What the VM can still test, and is worth testing:

- the `.app` starts far enough to print `--version`, the installer script picks the Intel
  asset, and Gatekeeper's first-open flow works;
- `horizon-launcher prepare` with Liberica JDK 25 (the exporters are CPU-only);
- the dedicated server (`horizon-client --dedicated --game-dir …`) if a prepared version is
  copied in, since it needs no window;
- that `LSMinimumSystemVersion` and the Mach-O minimum let macOS 10.15 launch the bundle.

Other hypervisors on Intel Macs (VirtualBox 6.1) have the same limitation. QEMU on Apple
Silicon emulates x86 without Metal, and Apple's licence only allows macOS guests on Apple
hardware, so neither is a useful Catalina test.

### 3. GitHub Actions (build and static checks, no Catalina machine needed)

The [`launcher`](../.github/workflows/launcher.yml) workflow runs on every push to main and by
hand (**Actions → launcher → Run workflow**). On `macos-15-intel` it:

1. builds the launcher and the game (client and macOS preparer) with
   `MACOSX_DEPLOYMENT_TARGET=10.15`, runs the release checks (`horizon-release-sign`'s tests and
   the launcher's checksum and asset-list tests), and checks all three binaries with
   `tools/macos_compat.py` and `--version`/`--help`;
2. packages the Intel build with `packaging/macos/package.sh` into `Horizon.app`, `horizon-launcher-macos-x64.zip` (the archive launchers update themselves from) and `horizon-launcher-macos-x64.dmg`, refusing a zip that does not hold the app or a dmg that `hdiutil` will not verify;
3. publishes `launcher@X.Y.Z` (the launcher, GitHub's latest) and `vX.Y.Z` (the game zip the launcher installs), with `SHA256SUMS` and, when the repository has a signing key, its signature.

GitHub retired `macos-13` in December 2025 and keeps `macos-15-intel` until August 2027. This
proves the binaries are *targeted* at Catalina and that the code links without newer
frameworks; it cannot prove a GPU path on a real Catalina Mac.

## When something fails

- **"Horizon needs macOS 10.15.7 or later"** from `install.sh`: `sw_vers` is older than
  10.15.7 (`10.15.0` through `10.15.6` included), or `uname -m` is not `x86_64`.
- **"needs macOS 11.0, newer than 10.15.7"** from `tools/macos_compat.py`: the build did not
  get `MACOSX_DEPLOYMENT_TARGET=10.15`. Rebuild; packaging alone cannot fix it.
- **Prepare says Minecraft's Java needs macOS 11**: install Liberica JDK 25, then check
  `/usr/libexec/java_home -v 25` prints its home. Preparing on another Mac or PC and copying
  the prepared version folder also works; Java is only needed to prepare.
- **The launcher crashes at start with a Metal error in a VM**: expected without 3D
  acceleration; use real hardware.
