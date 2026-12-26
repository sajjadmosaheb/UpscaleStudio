#!/usr/bin/env bash
# build-linux-deb.sh — build the native Linux .deb package for UpscaleStudio.
#
# Requires:
#   - cargo/rustc in PATH (Rust toolchain)
#   - pkg-config, dpkg-deb, desktop-file-validate (dpkg-dev + desktop-file-utils)
#   - GTK/WebKitGTK dev files: either installed system-wide, or available in a
#     user-space sysroot built by scripts/prepare-gtk-sysroot.sh (no sudo).
#
# Env:
#   GTK_SYSROOT   path to the user-space sysroot (default /tmp/opencode/gtk-sysroot;
#                 set GTK_SYSROOT= to force plain system pkg-config)
#   TOOLS_LINUX_X64  path to bundled tools (default <repo>/../UpscaleStudio/tools/linux-x64)
#   DEPENDS       override the Depends line
# Output:
#   dist/upscalestudio_<version>_amd64.deb   (version from linux/deb/control)
set -euo pipefail

log() { printf '[deb] %s\n' "$*"; }
die() { printf '[deb] ERROR: %s\n' "$*" >&2; exit 1; }

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

SYSROOT="${GTK_SYSROOT-/tmp/opencode/gtk-sysroot}"
TOOLS="${TOOLS_LINUX_X64:-$ROOT/../UpscaleStudio/tools/linux-x64}"
DIST="$ROOT/dist"
STAGE="$DIST/debroot"
VERSION="$(grep -m1 '^Version:' linux/deb/control | awk '{print $2}')"
OUT="$DIST/upscalestudio_${VERSION}_amd64.deb"
# Derived from `objdump -p` NEEDED of the built binary + ldd of the bundled
# realesrgan-ncnn-vulkan (libvulkan1, libgcc_s1, libc6).
# t64 alternatives keep Ubuntu 24.04 (t64 names) and Debian 12/Ubuntu 22.04
# (classic names) both installable.
DEPENDS="${DEPENDS:-libwebkit2gtk-4.1-0, libgtk-3-0t64 | libgtk-3-0, libglib2.0-0t64 | libglib2.0-0, libgdk-pixbuf-2.0-0, libcairo2, libsoup-3.0-0, libjavascriptcoregtk-4.1-0, libdbus-1-3, libwayland-client0, libvulkan1, libc6 (>= 2.34), libgcc-s1}"

command -v cargo >/dev/null || die "cargo not in PATH"
command -v pkg-config >/dev/null || die "pkg-config not found"
command -v dpkg-deb >/dev/null || die "dpkg-deb not found"
command -v desktop-file-validate >/dev/null || die "desktop-file-validate not found (dpkg-dev/desktop-file-utils)"
[[ -d "$TOOLS" ]] || die "linux tools dir not found: $TOOLS"

# --- pkg-config environment (sysroot preferred, system as fallback) ----------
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
pkg-config --modversion webkit2gtk-4.1 gtk+-3.0

# --- build -------------------------------------------------------------------
log "building upscale-app (release, host target)"
cargo build --release -p upscale-app
BIN="target/release/UpscaleStudio"
[[ -f "$BIN" ]] || die "built binary not found: $BIN"

log "NEEDED libs of UpscaleStudio:"
objdump -p "$BIN" | awk '/NEEDED/{print "  " $2}' | tee "$DIST/linux-needed.txt"
log "max GLIBC symbol version required (strong symbols = real floor):"
objdump -T "$BIN" | awk '$2!="w"' | grep -oE 'GLIBC_[0-9.]+' | sort -uV | tail -1 | tee "$DIST/linux-glibc-floor.txt"
WEAK_MAX=$(objdump -T "$BIN" | awk '$2=="w"' | grep -oE 'GLIBC_[0-9.]+' | sort -uV | tail -1)
if [[ -n "$WEAK_MAX" ]]; then
  log "weak-only symbols (graceful fallback on older glibc): up to $WEAK_MAX"
fi

# --- stage -------------------------------------------------------------------
rm -rf "$STAGE"
OPT="$STAGE/opt/UpscaleStudio"
mkdir -p "$OPT" "$STAGE/usr/bin" \
  "$STAGE/usr/share/applications" \
  "$STAGE/usr/share/doc/upscalestudio" \
  "$STAGE/DEBIAN"

install -m 755 "$BIN" "$OPT/UpscaleStudio"
strip --strip-unneeded "$OPT/UpscaleStudio"
# Runtime layout the app expects at runtime: <exe_dir>/tools/<platform_key> (linux-x64).
mkdir -p "$OPT/tools"
cp -a "$TOOLS" "$OPT/tools/linux-x64"
# The x4plus model is intentionally not shipped (removed in v1.0.1).
rm -f "$OPT/tools/linux-x64/models/realesrgan-x4plus.bin" \
      "$OPT/tools/linux-x64/models/realesrgan-x4plus.param"
[[ -x "$OPT/tools/linux-x64/ffmpeg" && -f "$OPT/tools/linux-x64/models/realesr-animevideov3-x2.bin" ]] \
  || die "tools layout broken: expected $OPT/tools/linux-x64/{ffmpeg,models/realesr-animevideov3-x2.*}"
[[ ! -e "$OPT/tools/linux-x64/models/realesrgan-x4plus.bin" ]] \
  || die "x4plus model must not be shipped"
chmod -R u+rwX,go+rX,go-w "$OPT"

ln -sfn /opt/UpscaleStudio/UpscaleStudio "$STAGE/usr/bin/upscalestudio"

install -m 644 linux/deb/upscalestudio.desktop "$STAGE/usr/share/applications/upscalestudio.desktop"
desktop-file-validate "$STAGE/usr/share/applications/upscalestudio.desktop" \
  || die "desktop file validation failed"

for s in 16 32 48 64 128 256; do
  d="$STAGE/usr/share/icons/hicolor/${s}x${s}/apps"
  mkdir -p "$d"
  install -m 644 "build/linux/icons/${s}.png" "$d/upscalestudio.png"
done

install -m 644 linux/deb/copyright "$STAGE/usr/share/doc/upscalestudio/copyright"

INSTALLED_KB="$(du -sk --apparent-size "$STAGE" | cut -f1)"
sed -e "s~@DEPENDS@~$DEPENDS~" -e "s~@INSTALLED_SIZE_KB@~$INSTALLED_KB~" \
  linux/deb/control > "$STAGE/DEBIAN/control"

# md5sums for every packaged file (not DEBIAN/, not symlinks)
( cd "$STAGE" && find . -type f ! -path './DEBIAN/*' -print0 \
  | sort -z | xargs -0 md5sum | sed 's|\./||' ) > "$STAGE/DEBIAN/md5sums"
chmod 644 "$STAGE/DEBIAN/"*

# --- build the .deb ----------------------------------------------------------
mkdir -p "$DIST"
rm -f "$OUT"
dpkg-deb --build --root-owner-group -Zxz "$STAGE" "$OUT"

# --- verification ------------------------------------------------------------
log "== dpkg-deb --info"
dpkg-deb --info "$OUT"
log "== files: $(dpkg-deb -c "$OUT" | wc -l) entries, size: $(stat -c%s "$OUT") bytes"
ar t "$OUT" >/dev/null || die "ar: not a valid deb"

# full content + md5 verification in a clean extraction
VDIR="$DIST/.verify-deb"
rm -rf "$VDIR"
dpkg-deb -x "$OUT" "$VDIR"
( cd "$STAGE" && find . -type f ! -path './DEBIAN/*' -print0 | sort -z | xargs -0 md5sum ) > "$DIST/.verify-stage.md5"
( cd "$VDIR" && find . -type f -print0 | sort -z | xargs -0 md5sum ) > "$DIST/.verify-extracted.md5"
if diff -q "$DIST/.verify-stage.md5" "$DIST/.verify-extracted.md5" >/dev/null; then
  log "md5sums verification: OK ($(wc -l < "$DIST/.verify-stage.md5") files)"
else
  diff "$DIST/.verify-stage.md5" "$DIST/.verify-extracted.md5" >&2 || true
  die "md5sums mismatch"
fi
rm -f "$DIST/.verify-stage.md5" "$DIST/.verify-extracted.md5"

log "== extracted smoke: binary = $(file -b "$VDIR/opt/UpscaleStudio/UpscaleStudio" | cut -c1-80)"
log "== symlink: $(readlink "$VDIR/usr/bin/upscalestudio")"

log "== sha256"
sha256sum "$OUT"
log "== done: $OUT"
