#!/usr/bin/env bash

set -euo pipefail

HERE="$(cd "$(dirname "$(readlink -f "$0")")" && pwd)"
REPO="ryvione/ytm-gui"
ARTIFACT="ytm-gui-linux-x86_64"
BIN_DIR="${HOME}/.local/bin"
DATA="${XDG_DATA_HOME:-$HOME/.local/share}"
APP_DIR="$DATA/applications"
ICON_DIR="$DATA/icons/hicolor/128x128/apps"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

say() { printf '\033[1m%s\033[0m\n' "$*"; }
die() { printf 'Error: %s\n' "$*" >&2; exit 1; }

installed_running() { pgrep -f "^$BIN_DIR/ytm-gui( |\$)" >/dev/null; }

if [[ "${1:-}" == "--uninstall" ]]; then
    pkill -f "^$BIN_DIR/ytm-gui( |\$)" 2>/dev/null || true
    rm -f "$BIN_DIR/ytm-gui" "$APP_DIR/ytm-gui.desktop" "$ICON_DIR/ytm-gui.png"
    command -v update-desktop-database >/dev/null && update-desktop-database "$APP_DIR" 2>/dev/null || true
    say "Removed ytm-gui (settings in ~/.config/ytm-gui and cache in ~/.cache/ytm-gui were kept)."
    exit 0
fi

from_tarball() {
    tar -xzf "$1" -C "$TMP"
    local b
    b="$(find "$TMP" -type f -name ytm-gui -perm -u+x | head -1)"
    [[ -n "$b" ]] || die "no ytm-gui binary inside $1"
    echo "$b"
}

from_github() {
    local which="${1:-dev}" url
    case "$which" in
        dev) url="https://github.com/$REPO/releases/download/dev-latest/$ARTIFACT.tar.gz" ;;
        stable | main) url="https://github.com/$REPO/releases/latest/download/$ARTIFACT.tar.gz" ;;
        *) die "unknown build '$which' (use dev or stable)" ;;
    esac
    command -v curl >/dev/null || die "curl is needed to download builds"
    say "Downloading the $which build" >&2
    curl -fL --progress-bar -o "$TMP/$ARTIFACT.tar.gz" "$url" >&2 || die "download failed: $url"
    from_tarball "$TMP/$ARTIFACT.tar.gz"
}

SRC=""
case "${1:-}" in
    --github) SRC="$(from_github "${2:-dev}")" ;;
    "")
        for c in "$HERE/ytm-gui" "$HERE/target/release/ytm-gui" "$HERE/target/debug/ytm-gui"; do
            [[ -x "$c" && ! -d "$c" ]] || continue
            if [[ -z "$SRC" || "$c" -nt "$SRC" ]]; then SRC="$c"; fi
        done
        [[ -n "$SRC" ]] || SRC="$(from_github dev)"
        ;;
    -h|--help)
        cat <<'USAGE'
Usage:
  ./install.sh                 newest local binary (next to this script, or target/release|debug);
                               if there is none, the latest dev build from GitHub
  ./install.sh --github [B]    download build B from GitHub Releases: dev (default) or stable
  ./install.sh PATH            a specific binary or downloaded ytm-gui-linux-x86_64.tar.gz
  ./install.sh --uninstall     remove it (settings and cache are kept)
USAGE
        exit 0
        ;;
    *)
        [[ -e "$1" ]] || die "$1 does not exist"
        if [[ "$1" == *.tar.gz || "$1" == *.tgz ]]; then SRC="$(from_tarball "$1")"; else SRC="$1"; fi
        ;;
esac

[[ -x "$SRC" ]] || die "$SRC is not an executable"
NEW_VER="$("$SRC" --version 2>/dev/null)" || die "$SRC does not run on this system"
OLD_VER="$("$BIN_DIR/ytm-gui" --version 2>/dev/null || true)"
[[ -x "$BIN_DIR/ytm-gui" && -z "$OLD_VER" ]] && OLD_VER="an older build"

say "Installing $NEW_VER from $SRC"
[[ -n "$OLD_VER" ]] && echo "  replaces $OLD_VER in $BIN_DIR"

mkdir -p "$BIN_DIR" "$APP_DIR" "$ICON_DIR"
install -m 755 "$SRC" "$BIN_DIR/.ytm-gui.new"
mv -f "$BIN_DIR/.ytm-gui.new" "$BIN_DIR/ytm-gui"
"$BIN_DIR/ytm-gui" --write-icon "$ICON_DIR/ytm-gui.png" >/dev/null 2>&1 || true

cat > "$APP_DIR/ytm-gui.desktop" <<DESKTOP
[Desktop Entry]
Type=Application
Name=YouTube Music
GenericName=Music Player
Comment=Lightweight native YouTube Music player
Exec=$BIN_DIR/ytm-gui
Icon=ytm-gui
Terminal=false
Categories=AudioVideo;Audio;Player;
StartupWMClass=ytm-gui
Keywords=music;youtube;ytm;lyrics;
DESKTOP

command -v update-desktop-database >/dev/null && update-desktop-database "$APP_DIR" 2>/dev/null || true
command -v gtk-update-icon-cache >/dev/null && gtk-update-icon-cache -q -t "$DATA/icons/hicolor" 2>/dev/null || true

for dep in mpv yt-dlp; do
    command -v "$dep" >/dev/null || echo "Warning: '$dep' is not installed; playback needs it." >&2
done
command -v notify-send >/dev/null || echo "Note: 'notify-send' (libnotify) is missing, so song-change notifications won't show." >&2
case ":$PATH:" in *":$BIN_DIR:"*) ;; *) echo "Note: $BIN_DIR is not in your PATH (the launcher entry still works)." ;; esac

if installed_running; then
    echo "Restarting the running app..."
    pkill -f "^$BIN_DIR/ytm-gui( |\$)" || true
    for _ in 1 2 3 4 5 6 7 8 9 10; do installed_running || break; sleep 0.3; done
    (setsid "$BIN_DIR/ytm-gui" >/dev/null 2>&1 &)
fi
say "Done. Launch 'YouTube Music' from your app launcher, or run: ytm-gui"
