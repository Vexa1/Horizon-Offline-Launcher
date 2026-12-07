#!/bin/sh
# Installs Horizon Offline Launcher for Intel Macs on macOS 10.15.7 (Catalina) or later, for this
# user only: Horizon.app in ~/Applications, `horizon-offline-launcher` in ~/.local/bin.
#   curl -fsSL https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/install.sh | sh
set -eu

REPO="Vexa1/Horizon-Offline-Launcher"
BASE="https://github.com/$REPO/releases/latest/download"
ASSET="horizon-launcher-macos-x64.zip"

if [ "$(uname -s)" != Darwin ]; then
  echo "Horizon Offline Launcher is built for macOS only; this system is $(uname -s)." >&2
  exit 1
fi
if [ "$(uname -m)" != x86_64 ]; then
  echo "This build is for Intel Macs (x86_64); this Mac is $(uname -m)." >&2
  exit 1
fi
# Catalina is the oldest macOS the build supports: the app's Info.plist asks for 10.15.7, so
# 10.15.0 through 10.15.6 are refused here rather than after the download.
os_version=$(sw_vers -productVersion 2>/dev/null || echo unknown)
case "$os_version" in
  10.15.7*|10.16.*|1[1-9].*|2[0-9].*) ;;
  *)
    echo "Horizon needs macOS 10.15.7 or later (this Mac runs $os_version)." >&2
    exit 1
    ;;
esac

echo "Horizon Offline Launcher"
echo "  Downloading $ASSET"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
curl -fL --progress-bar "$BASE/$ASSET" -o "$TMP/$ASSET"
(cd "$TMP" && unzip -q "$ASSET")
if [ ! -d "$TMP/Horizon.app" ]; then
  echo "The download has no Horizon.app." >&2
  exit 1
fi

# The release archive is the app (packaging/macos/package.sh): the Dock, Cmd+Tab and the
# launcher's own whole-bundle updates need it. Copy it beside first, then swap: a failed
# copy leaves the installed app as it was.
mkdir -p "$HOME/Applications"
stage="$HOME/Applications/.Horizon.app.new-$$"
rm -rf "$stage"
ditto "$TMP/Horizon.app" "$stage" || { rm -rf "$stage"; exit 1; }
old="$HOME/Applications/.Horizon.app.old-$$"
rm -rf "$old"
if [ -e "$HOME/Applications/Horizon.app" ]; then mv "$HOME/Applications/Horizon.app" "$old"; fi
if ! mv "$stage" "$HOME/Applications/Horizon.app"; then
  rm -rf "$stage"
  if [ -e "$old" ]; then mv "$old" "$HOME/Applications/Horizon.app"; fi
  exit 1
fi
rm -rf "$old"
chmod +x "$HOME/Applications/Horizon.app/Contents/MacOS/horizon-launcher"
WHERE="$HOME/Applications/Horizon.app"
BIN="$WHERE/Contents/MacOS/horizon-launcher"
# macOS asks before opening downloaded programs that aren't notarized.
xattr -dr com.apple.quarantine "$WHERE" 2>/dev/null || true

mkdir -p "$HOME/.local/bin"
entry="$HOME/.local/bin/horizon-offline-launcher"
# A wrapper that execs the app binary, not a symlink: macOS reports the path a process was
# started from, so a launcher started through a symlink would not find its Horizon.app and
# would update the link instead of the bundle (backend::app_bundle). An earlier install left
# a symlink here, and `>` would write through it into the old binary: replace it first.
rm -f "$entry"
quoted=$(printf '%s' "$BIN" | sed "s/'/'\\\\''/g")
{
  printf '%s\n' '#!/bin/sh'
  printf "exec '%s' \"\$@\"\n" "$quoted"
} > "$entry"
chmod +x "$entry"
echo "  Installed in $WHERE"
echo "  Start it with: horizon-offline-launcher"
case ":$PATH:" in
  *":$HOME/.local/bin:"*) ;;
  *) echo "  (~/.local/bin is not on your PATH: add it, or run $BIN)" ;;
esac
echo "  Next: open the launcher, press Prepare (it uses your Minecraft 26.3), then Play."
