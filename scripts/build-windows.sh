#!/usr/bin/env bash
# Build the Windows x64 bundle for UpscaleStudio (Rust/Tauri 2) from Linux.
#
# Requires:
#   - Rust toolchain with the x86_64-pc-windows-msvc target
#   - cargo-xwin (https://github.com/rust-cross/cargo-xwin)
#   - LLVM tools (llvm-rc, llvm-lib, llvm-mt, llvm-dlltool, clang-cl/lld-link)
#   - Windows tools directory from the existing Electron project
#     (UpscaleStudio/tools/win32-x64): ffmpeg.exe, ffprobe.exe,
#     realesrgan-ncnn-vulkan.exe, vcomp140.dll and models/.
#
# Environment overrides:
#   CARGO_HOME / RUSTUP_HOME       (default: ~/.cargo, ~/.rustup)
#   XWIN_BIN                       dir containing the `cargo-xwin` binary (added to PATH)
#   LLVM_BIN                       dir containing llvm-rc/llvm-lib/llvm-mt/clang-cl/lld-link
#   WIN_TOOLS_SRC                  source tools dir (default: ../UpscaleStudio/tools/win32-x64)
#   XWIN_CACHE_DIR                 cargo-xwin cache directory
#   NO_ZIP=1                       skip creating the zip archive
#
# Output:
#   dist/UpscaleStudio-win32-x64/UpscaleStudio.exe
#   dist/UpscaleStudio-win32-x64/WebView2Loader.dll    (when produced by the build)
#   dist/UpscaleStudio-win32-x64/tools/win32-x64/...   (ffmpeg, ffprobe, Real-ESRGAN, models)
#   dist/UpscaleStudio-win32-x64.zip
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
export PATH="$CARGO_HOME/bin:$PATH"
if [ -n "${XWIN_BIN:-}" ]; then export PATH="$XWIN_BIN:$PATH"; fi
if [ -n "${LLVM_BIN:-}" ]; then export PATH="$LLVM_BIN:$PATH"; fi
export XWIN_CACHE_DIR="${XWIN_CACHE_DIR:-$ROOT/.xwin-cache}"

WIN_TOOLS_SRC="${WIN_TOOLS_SRC:-$ROOT/../UpscaleStudio/tools/win32-x64}"
DIST="$ROOT/dist"
OUT="$DIST/UpscaleStudio-win32-x64"
TARGET="x86_64-pc-windows-msvc"

log() { printf '[build-win] %s\n' "$*"; }
die() { printf '[build-win] ERROR: %s\n' "$*" >&2; exit 1; }

command -v cargo >/dev/null 2>&1 || die "cargo not found (set CARGO_HOME/PATH)"
command -v cargo-xwin >/dev/null 2>&1 || die "cargo-xwin not found (install with: cargo install cargo-xwin, or set XWIN_BIN)"

for f in ffmpeg.exe ffprobe.exe realesrgan-ncnn-vulkan.exe vcomp140.dll \
  models/realesr-animevideov3-x2.bin models/realesr-animevideov3-x2.param; do
  [ -f "$WIN_TOOLS_SRC/$f" ] || die "missing Windows tool: $WIN_TOOLS_SRC/$f"
done

log "cargo: $(cargo --version)"
log "rustc: $(rustc --version)"
if ! rustup target list --installed 2>/dev/null | grep -qx "$TARGET"; then
  log "installing rust target $TARGET"
  rustup target add "$TARGET"
fi

log "building upscale-app (release, $TARGET) via cargo-xwin — first run downloads the Windows SDK/CRT into $XWIN_CACHE_DIR"
cargo xwin build --release --target "$TARGET" -p upscale-app

EXE="target/$TARGET/release/UpscaleStudio.exe"
[ -f "$EXE" ] || die "build finished without $EXE"

log "assembling $OUT"
rm -rf "$OUT"
mkdir -p "$OUT/tools/win32-x64"
cp "$EXE" "$OUT/UpscaleStudio.exe"

# WebView2Loader.dll: Tauri's webview2-com-sys may copy it next to the exe or
# link statically. Copy it when a build artifact exists next to the exe.
for cand in "target/$TARGET/release/WebView2Loader.dll" \
            "$CARGO_HOME/registry/src"/*/webview2-com-sys-*/x64/WebView2Loader.dll; do
  if [ -f "$cand" ]; then
    cp "$cand" "$OUT/WebView2Loader.dll"
    log "copied WebView2Loader.dll from $cand"
    break
  fi
done

cp -r "$WIN_TOOLS_SRC/." "$OUT/tools/win32-x64/"
# The x4plus model is intentionally not shipped (removed in v1.0.1).
rm -f "$OUT/tools/win32-x64/models/realesrgan-x4plus.bin" \
      "$OUT/tools/win32-x64/models/realesrgan-x4plus.param"
[ -f "$OUT/tools/win32-x64/models/realesr-animevideov3-x2.bin" ] || die "missing models/realesr-animevideov3-x2.bin in bundle"
[ ! -e "$OUT/tools/win32-x64/models/realesrgan-x4plus.bin" ] || die "x4plus model must not be shipped"
# Never ship debug/test files if any exist in the tools source.
find "$OUT/tools" -type f \( -name '*.pdb' -o -name '*.log' -o -name '*.tmp' \) -delete

# Sanity checks on the staged bundle.
[ -f "$OUT/UpscaleStudio.exe" ] || die "missing UpscaleStudio.exe in bundle"
[ -f "$OUT/tools/win32-x64/ffmpeg.exe" ] || die "missing ffmpeg.exe in bundle"
[ -f "$OUT/tools/win32-x64/ffprobe.exe" ] || die "missing ffprobe.exe in bundle"
[ -f "$OUT/tools/win32-x64/realesrgan-ncnn-vulkan.exe" ] || die "missing realesrgan in bundle"
if command -v file >/dev/null 2>&1; then
  file "$OUT/UpscaleStudio.exe" | sed 's/^/[build-win] /'
fi

du -sh "$OUT" | sed 's/^/[build-win] bundle: /'

if [ "${NO_ZIP:-0}" != "1" ]; then
  ZIP="$DIST/UpscaleStudio-win32-x64.zip"
  rm -f "$ZIP"
  log "creating zip (stored tools already compressed; using zip -6)"
  (cd "$DIST" && zip -r -q -6 "UpscaleStudio-win32-x64.zip" "UpscaleStudio-win32-x64")
  ls -l "$ZIP" | awk '{printf "[build-win] zip size: %d bytes\n", $5}'
  sha256sum "$ZIP" | sed 's/^/[build-win] sha256: /'
  log "entries: $(unzip -Z1 "$ZIP" | wc -l)"
fi

log "done"
