#!/usr/bin/env bash
# Builds DiagCraft-<version>-x86_64.AppImage on Debian 13 (trixie) / x86_64.
#
#   packaging/linux/package.sh [--deps] [--src DIR] [--work DIR] [--dist DIR]
#
#   --deps        install the build dependencies first (apt-get, needs root or sudo; rustup for
#                 the current user when cargo is missing)
#   --deps-only   only install the dependencies, then exit
#   --src DIR     source tree (default: the repository containing this script)
#   --work DIR    build area on a Linux file system (default: ~/diagcraft-appimage); the source is
#                 copied there because building on /mnt/<drive> (WSL drvfs) is very slow
#   --dist DIR    where the AppImage goes (default: <src>/dist)
#
# Steps: copy source -> cargo build --release -> AppDir (usr/bin, usr/share/diagcraft/{libs,scripts,
# docs}, desktop file, MIME type, metainfo, icons) -> linuxdeploy -> AppImage -> smoke test.
#
# FUSE is usually missing in WSL and containers: linuxdeploy and the result run with
# APPIMAGE_EXTRACT_AND_RUN=1.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SRC="$(cd "$SCRIPT_DIR/../.." && pwd)"
WORK="${HOME}/diagcraft-appimage"
DIST=""
DEPS=0
while [[ $# -gt 0 ]]; do
    case "$1" in
        --deps) DEPS=1 ;;
        --deps-only) DEPS=2 ;;
        --src) SRC="$(cd "$2" && pwd)"; shift ;;
        --work) WORK="$2"; shift ;;
        --dist) DIST="$2"; shift ;;
        -h|--help) sed -n '2,18p' "$0"; exit 0 ;;
        *) echo "unknown option $1" >&2; exit 2 ;;
    esac
    shift
done
DIST="${DIST:-$SRC/dist}"

step() { printf '\033[1;36m==> %s\033[0m\n' "$*"; }

if [[ $DEPS != 0 ]]; then
    step "installing build dependencies"
    SUDO=""; [[ $(id -u) == 0 ]] || SUDO=sudo
    export DEBIAN_FRONTEND=noninteractive
    $SUDO apt-get update -q
    $SUDO apt-get install -y -q --no-install-recommends \
        build-essential pkg-config git curl ca-certificates file xz-utils patchelf \
        desktop-file-utils squashfs-tools python3 python3-markdown libxkbcommon-dev libwayland-dev libgl1-mesa-dev \
        libx11-dev libxcursor-dev libxrandr-dev libxi-dev libfontconfig-dev libdbus-1-dev
    if ! command -v cargo >/dev/null && [[ ! -x "$HOME/.cargo/bin/cargo" ]]; then
        step "installing rustup"
        curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none
    fi
    [[ $DEPS == 2 ]] && exit 0
fi
export PATH="$HOME/.cargo/bin:$PATH"

VERSION="$(sed -nE '/^\[workspace\.package\]/,/^\[/ s/^version[[:space:]]*=[[:space:]]*"([^"]+)".*/\1/p' "$SRC/Cargo.toml" | head -n1)"
[[ -n "$VERSION" ]] || { echo "cannot read the workspace version from Cargo.toml" >&2; exit 1; }
step "DiagCraft $VERSION (source $SRC)"

# --- copy the source to a Linux file system ---------------------------------------------------------
mkdir -p "$WORK"
step "copying source to $WORK/src"
mkdir -p "$WORK/src"
# rsync-like refresh that keeps $WORK/src/target between runs
find "$WORK/src" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
tar -C "$SRC" --exclude=./target --exclude=./dist --exclude=./.git -cf - . | tar -C "$WORK/src" -xmf -

# --- build ------------------------------------------------------------------------------------------
step "cargo build --release"
(cd "$WORK/src" && cargo build --release --locked -p diagcraft -p diagcraft-cli)
BIN="$WORK/src/target/release"

# --- AppDir -----------------------------------------------------------------------------------------
APPDIR="$WORK/AppDir"
step "AppDir $APPDIR"
rm -rf "$APPDIR"
install -Dm755 "$BIN/diagcraft" "$APPDIR/usr/bin/diagcraft"
install -Dm755 "$BIN/diagcraft-cli" "$APPDIR/usr/bin/diagcraft-cli"
SHARE="$APPDIR/usr/share/diagcraft"
mkdir -p "$SHARE"
cp -r "$WORK/src/libs" "$SHARE/libs"
rm -rf "$SHARE/libs/_src"
cp -r "$WORK/src/scripts" "$SHARE/scripts"
python3 "$WORK/src/docs/manual/build_manual.py"
mkdir -p "$SHARE/docs/manual"
cp "$WORK/src/docs/manual/"*.md "$WORK/src/docs/manual/DiagCraft-User-Manual.html" "$SHARE/docs/manual/"
install -Dm644 "$WORK/src/README.md" "$APPDIR/usr/share/doc/diagcraft/README.md"
install -Dm644 "$WORK/src/LICENSE-MIT" "$APPDIR/usr/share/doc/diagcraft/LICENSE-MIT"
install -Dm644 "$WORK/src/LICENSE-APACHE" "$APPDIR/usr/share/doc/diagcraft/LICENSE-APACHE"
PKG="$WORK/src/packaging"
install -Dm644 "$PKG/linux/diagcraft.desktop" "$APPDIR/usr/share/applications/diagcraft.desktop"
install -Dm644 "$PKG/linux/diagcraft-mime.xml" "$APPDIR/usr/share/mime/packages/diagcraft.xml"
install -Dm644 "$PKG/linux/diagcraft.metainfo.xml" "$APPDIR/usr/share/metainfo/diagcraft.metainfo.xml"
install -Dm644 "$PKG/icons/diagcraft.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/diagcraft.svg"
for size in 16 32 48 64 128 256; do
    install -Dm644 "$PKG/icons/diagcraft-$size.png" "$APPDIR/usr/share/icons/hicolor/${size}x${size}/apps/diagcraft.png"
done
desktop-file-validate "$APPDIR/usr/share/applications/diagcraft.desktop"

# --- linuxdeploy ------------------------------------------------------------------------------------
TOOLS="$WORK/tools"
mkdir -p "$TOOLS"
LINUXDEPLOY="$TOOLS/linuxdeploy-x86_64.AppImage"
if [[ ! -s "$LINUXDEPLOY" ]]; then
    step "downloading linuxdeploy"
    curl -fsSL -o "$LINUXDEPLOY" https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-x86_64.AppImage
    chmod +x "$LINUXDEPLOY"
fi
export APPIMAGE_EXTRACT_AND_RUN=1
export LINUXDEPLOY_OUTPUT_VERSION="$VERSION"
OUT="DiagCraft-$VERSION-x86_64.AppImage"
export OUTPUT="$OUT"

step "linuxdeploy"
cd "$WORK"
rm -f "$WORK/$OUT"
"$LINUXDEPLOY" --appdir "$APPDIR" \
    --executable "$APPDIR/usr/bin/diagcraft" \
    --executable "$APPDIR/usr/bin/diagcraft-cli" \
    --desktop-file "$APPDIR/usr/share/applications/diagcraft.desktop" \
    --icon-file "$APPDIR/usr/share/icons/hicolor/256x256/apps/diagcraft.png" \
    --output appimage

# --- smoke test ---------------------------------------------------------------------------------------
step "smoke test"
chmod +x "$WORK/$OUT"
"$APPDIR/usr/bin/diagcraft-cli" ldlib validate "$SHARE/libs" | tail -n1
probe="$(mktemp --suffix=.rhai)"
cat > "$probe" <<'RHAI'
let found = ld.search_symbols("resistor");
print(`symbols matching resistor: ${found.len()}`);
if found.len() == 0 { throw "bundled libs/ not found"; }
RHAI
"$APPDIR/usr/bin/diagcraft-cli" script "$probe"
rm -f "$probe"

mkdir -p "$DIST"
cp -f "$WORK/$OUT" "$DIST/$OUT"
step "done: $DIST/$OUT ($(du -h "$DIST/$OUT" | cut -f1))"
