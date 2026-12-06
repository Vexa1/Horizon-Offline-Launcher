# Local patch: macOS 10.15 (Catalina)

Vendored from the `gpui-fast-apple` 0.1.13 crate (MIT, see `LICENSE`).

`build.rs` compiled the bundled Metal shaders with `-mmacosx-version-min=12.0`, so the
prebuilt shader library could not load on macOS 10.15.7 (or 11). It now passes
`-mmacosx-version-min=10.15` and `-std=macos-metal2.1` (iOS: `-std=ios-metal2.1`); the
shaders are plain Metal 2.1, which Catalina supports, and the language pin stops a newer
SDK from raising the library's floor. No other changes beyond those two arguments.

`launcher/Cargo.toml` patches the crates.io dependency to this directory. Building the
launcher on macOS therefore needs Xcode's Metal toolchain (`xcrun metal`). Without it, build
with `--features gpui_platform/runtime_shaders` to compile the shaders at startup instead.
