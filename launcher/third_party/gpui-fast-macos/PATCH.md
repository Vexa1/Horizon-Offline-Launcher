# Local patch: macOS 10.15 (Catalina)

Vendored from the `gpui-fast-macos` 0.1.13 crate (MIT, see `LICENSE`).

`window.rs` drew drag images with `NSWorkspace.iconForContentType:`, which takes a `UTType`
and makes the crate link `UniformTypeIdentifiers.framework`. That framework was introduced
in macOS 11, so a launcher built with it cannot start on macOS 10.15.7. The same block now
uses `NSWorkspace.iconForFileType:` with the same UTI as a string (`public.folder`,
`public.data`, or the extension), which macOS 10.15 has.

`Cargo.toml` no longer enables the `objc2-uniform-type-identifiers` feature or depends on
`objc2-uniform-type-identifiers`; nothing else in the crate used them. No other changes.

`launcher/Cargo.toml` patches the crates.io dependency to this directory. Remove the patch
when upstream stops using `UniformTypeIdentifiers` (or supports macOS 10.15 itself).
