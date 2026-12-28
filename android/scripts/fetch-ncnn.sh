#!/usr/bin/env bash
# Fetches Tencent's official prebuilt NCNN Android Vulkan library into
# android/app/src/main/cpp/ncnn-android-vulkan (ignored in git).
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ANDROID_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
NCNN_TAG="${NCNN_TAG:-20250916}"
DEST="$ANDROID_DIR/app/src/main/cpp/ncnn-android-vulkan"

if [ -f "$DEST/arm64-v8a/lib/cmake/ncnn/ncnnConfig.cmake" ]; then
  echo "[ncnn] Already present at $DEST"
  exit 0
fi

TMP_ZIP="$(mktemp /tmp/ncnn-android-vulkan-XXXXXX.zip)"
trap 'rm -f "$TMP_ZIP"' EXIT

URL="https://github.com/Tencent/ncnn/releases/download/${NCNN_TAG}/ncnn-${NCNN_TAG}-android-vulkan.zip"
echo "[ncnn] Downloading $URL ..."
curl -fsSL "$URL" -o "$TMP_ZIP"

TMP_EXTRACT="$(mktemp -d /tmp/ncnn-extract-XXXXXX)"
trap 'rm -rf "$TMP_ZIP" "$TMP_EXTRACT"' EXIT

unzip -q "$TMP_ZIP" -d "$TMP_EXTRACT"
SRC_DIR="$(find "$TMP_EXTRACT" -maxdepth 2 -type d -name 'ncnn-*-android-vulkan' | head -n 1)"
if [ -z "$SRC_DIR" ]; then
  echo "[ncnn] ERROR: unexpected archive layout" >&2
  exit 1
fi

rm -rf "$DEST"
mkdir -p "$(dirname "$DEST")"
mv "$SRC_DIR" "$DEST"
echo "[ncnn] Ready at $DEST"
