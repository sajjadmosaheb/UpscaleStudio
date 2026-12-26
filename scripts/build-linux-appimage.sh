#!/usr/bin/env bash
# build-linux-appimage.sh — build an AppImage (type 2) for UpscaleStudio.
#
# Reuses the same host-built binary as build-linux-deb.sh (same GTK_SYSROOT
# logic). The AppImage relies on the SYSTEM WebKitGTK 4.1 libraries — it does
# NOT bundle WebKitGTK (same compatibility floor as the .deb: Ubuntu 22.04+ /
# Debian 12+). On systems without FUSE2 it can still run with
# `--appimage-extract-and-run`.
#
# Env:
#   GTK_SYSROOT   user-space sysroot (default /tmp/opencode/gtk-sysroot; empty = system dev files)
#   TOOLS_LINUX_X64  default <repo>/../UpscaleStudio/tools/linux-x64
#   APPIMAGE_RUNTIME  path to a pre-downloaded AppImageKit runtime-x86_64
#                     (otherwise downloaded from GitHub)
# Output:
#   dist/UpscaleStudio-<version>-x86_64.AppImage
set -euo pipefail

log() { printf '[appimage] %s\n' "$*"; }
die() { printf '[appimage] ERROR: %s\n' "$*" >&2; exit 1; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

VERSION="$(grep -m1 '^Version:' linux/deb/control | awk '{print $2}')"
SYSROOT="${GTK_SYSROOT-/tmp/opencode/gtk-sysroot}"
TOOLS="${TOOLS_LINUX_X64:-$ROOT/../UpscaleStudio/tools/linux-x64}"
DIST="$ROOT/dist"
APPDIR="$DIST/AppImage.AppDir"
OUT="$DIST/UpscaleStudio-${VERSION}-x86_64.AppImage"

command -v cargo >/dev/null || die "cargo not in PATH"
command -v pkg-config >/dev/null || die "pkg-config not found"
command -v mksquashfs >/dev/null || die "mksquashfs not found (squashfs-tools)"

# --- pkg-config environment (same as deb build) ------------------------------
if [[ -n "$SYSROOT" && -f "$SYSROOT/usr/lib/x86_64-linux-gnu/pkgconfig/webkit2gtk-4.1.pc" ]]; then
  export PKG_CONFIG_PATH="$SYSROOT/usr/lib/x86_64-linux-gnu/pkgconfig:$SYSROOT/usr/share/pkgconfig"
  export PKG_CONFIG_SYSROOT_DIR="$SYSROOT"
  log "using sysroot: $SYSROOT"
elif pkg-config --exists webkit2gtk-4.1; then
  unset PKG_CONFIG_SYSROOT_DIR
  log "using system webkit2gtk-4.1 dev files"
else
  die "webkit2gtk-4.1 dev files not found (run scripts/prepare-gtk-sysroot.sh)"
fi

# --- build -------------------------------------------------------------------
log "building upscale-app (release, host target)"
cargo build --release -p upscale-app
BIN="target/release/UpscaleStudio"
[[ -f "$BIN" ]] || die "built binary not found: $BIN"

# --- AppDir ------------------------------------------------------------------
rm -rf "$APPDIR"
APP_USR="$APPDIR/usr/opt/UpscaleStudio"
mkdir -p "$APP_USR" "$APPDIR/usr/share/applications"

install -m 755 "$BIN" "$APP_USR/UpscaleStudio"
strip --strip-unneeded "$APP_USR/UpscaleStudio"
# Runtime layout: <exe_dir>/tools/<platform_key> (linux-x64).
mkdir -p "$APP_USR/tools"
cp -a "$TOOLS" "$APP_USR/tools/linux-x64"
# The x4plus model is intentionally not shipped (removed in v1.0.1).
rm -f "$APP_USR/tools/linux-x64/models/realesrgan-x4plus.bin" \
      "$APP_USR/tools/linux-x64/models/realesrgan-x4plus.param"
[[ -x "$APP_USR/tools/linux-x64/ffmpeg" && -f "$APP_USR/tools/linux-x64/models/realesr-animevideov3-x2.bin" ]] \
  || die "tools layout broken: expected $APP_USR/tools/linux-x64/{ffmpeg,models/realesr-animevideov3-x2.*}"
[[ ! -e "$APP_USR/tools/linux-x64/models/realesrgan-x4plus.bin" ]] \
  || die "x4plus model must not be shipped"
chmod -R u+rwX,go+rX,go-w "$APP_USR"

install -m 644 linux/deb/upscalestudio.desktop "$APPDIR/usr/share/applications/upscalestudio.desktop"
cp "$APPDIR/usr/share/applications/upscalestudio.desktop" "$APPDIR/upscalestudio.desktop"
sed -i 's|^Exec=/usr/bin/upscalestudio|Exec=AppRun|; s|^TryExec=/usr/bin/upscalestudio||' \
  "$APPDIR/upscalestudio.desktop"
desktop-file-validate "$APPDIR/upscalestudio.desktop" || die "desktop file validation failed"

install -m 644 build/linux/icons/256.png "$APPDIR/upscalestudio.png"
ln -sfn upscalestudio.png "$APPDIR/.DirIcon"
for s in 16 32 48 64 128 256; do
  d="$APPDIR/usr/share/icons/hicolor/${s}x${s}/apps"
  mkdir -p "$d"
  install -m 644 "build/linux/icons/${s}.png" "$d/upscalestudio.png"
done

cat > "$APPDIR/AppRun" << 'EOF'
#!/bin/sh
# AppRun for UpscaleStudio — resolves the real location through symlinks and
# executes the bundled binary (tools are found next to it via /proc/self/exe).
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/opt/UpscaleStudio/UpscaleStudio" "$@"
EOF
chmod 755 "$APPDIR/AppRun"

# --- runtime (AppImageKit type 2) --------------------------------------------
RT_DIR="/tmp/opencode/appimage-runtime"
mkdir -p "$RT_DIR"
RT="${APPIMAGE_RUNTIME:-$RT_DIR/runtime-x86_64}"
if [[ ! -f "$RT" ]]; then
  log "downloading AppImageKit runtime-x86_64"
  URL="https://github.com/AppImage/AppImageKit/releases/download/continuous/runtime-x86_64"
  curl -fL --retry 3 -o "$RT" "$URL" || die "runtime download failed"
fi
EXPECTED_TYPE="ELF"
head -c 4 "$RT" | grep -q "$EXPECTED_TYPE" || die "downloaded runtime is not an ELF"

# --- pack --------------------------------------------------------------------
mkdir -p "$DIST"
rm -f "$OUT"
SQ="$DIST/.squashfs.img"
rm -f "$SQ"
mksquashfs "$APPDIR" "$SQ" -all-root -noappend -comp xz -b 256K -quiet -no-progress
cat "$RT" "$SQ" > "$OUT"
chmod 755 "$OUT"
rm -f "$SQ"

# --- verification ------------------------------------------------------------
log "== file: $(file -b "$OUT" | cut -c1-90)"
log "== size: $(stat -c%s "$OUT") bytes"
# --appimage-extract always extracts into ./squashfs-root (relative to CWD).
XDIR="$DIST/squashfs-root"
rm -rf "$XDIR"
( cd "$DIST" && "$OUT" --appimage-extract >/dev/null ) || die "--appimage-extract failed"
[[ -f "$XDIR/usr/opt/UpscaleStudio/UpscaleStudio" ]] || die "extracted binary missing"
[[ -x "$XDIR/AppRun" ]] || die "extracted AppRun missing/not executable"
[[ -f "$XDIR/usr/opt/UpscaleStudio/tools/linux-x64/ffmpeg" ]] || die "extracted tools layout missing"
[[ -f "$XDIR/usr/opt/UpscaleStudio/tools/linux-x64/models/realesr-animevideov3-x2.bin" ]] || die "extracted models missing"
[[ ! -e "$XDIR/usr/opt/UpscaleStudio/tools/linux-x64/models/realesrgan-x4plus.bin" ]] || die "x4plus must not be shipped"
log "== extracted layout OK ($(du -sh "$XDIR" | cut -f1))"
rm -rf "$XDIR"

log "== sha256"
sha256sum "$OUT"
log "== done: $OUT"
