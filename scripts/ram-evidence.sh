#!/usr/bin/env bash
# RAM evidence: realesrgan on lavapipe/llvmpipe (forced software Vulkan, like a
# machine with no discrete GPU), auto defaults vs the app's resource profiles.
set -euo pipefail
export VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
export VK_ICD_FILENAMES=/usr/share/vulkan/icd.d/lvp_icd.json
SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
TOOLS="${TOOLS_LINUX_X64:-${UPS_TOOLS_DIR:-$ROOT/../UpscaleStudio/tools/linux-x64}}"
WORK="${RAM_EVIDENCE_WORK:-/tmp/upscalestudio-ram-evidence}"
rm -rf "$WORK"
mkdir -p "$WORK/in" "$WORK/out-auto" "$WORK/out-eco" "$WORK/out-light"

"$TOOLS/ffmpeg" -hide_banner -loglevel error -y \
  -f lavfi -i "testsrc2=size=1920x1080:rate=1:duration=2" -frames:v 2 "$WORK/in/f%03d.png"
echo "input: 2 frames 1920x1080 PNG"

run_case() {
  local label="$1" outdir="$2" lp="$3"; shift 3
  local maxrss=0 rss pid start end
  start=$(date +%s)
  if [[ -n "$lp" ]]; then
    LP_NUM_THREADS="$lp" "$TOOLS/realesrgan-ncnn-vulkan" \
      -i "$WORK/in" -o "$WORK/$outdir" -n realesr-animevideov3 -s 2 -f png "$@" &
  else
    "$TOOLS/realesrgan-ncnn-vulkan" \
      -i "$WORK/in" -o "$WORK/$outdir" -n realesr-animevideov3 -s 2 -f png "$@" &
  fi
  pid=$!
  cpu_prev=0
  while kill -0 "$pid" 2>/dev/null; do
    rss=$(awk '/VmRSS/{print $2}' "/proc/$pid/status" 2>/dev/null || echo 0)
    (( rss > maxrss )) && maxrss=$rss
    read -r _ _ _ _ _ _ _ _ _ _ _ _ _ ut st _ < "/proc/$pid/stat" 2>/dev/null && cpu=$(( (ut + st) / 100 )) || cpu=0
    (( cpu > cpu_prev )) && cpu_prev=$cpu
    sleep 0.1
  done
  wait "$pid" || true
  end=$(date +%s)
  printf '%-34s max RSS: %4d MB   wall: %3ds   CPU: %4ds   frames out: %d\n' \
    "$label" "$((maxrss / 1024))" "$((end - start))" "$cpu_prev" "$(ls "$WORK/$outdir" | wc -l)"
}

run_case "auto  (بدون -t، -j 2:2:4)"  out-auto  ""  -j 2:2:4
run_case "light (-t 192، -j 1:1:2)"  out-light 4   -t 192 -j 1:1:2
run_case "eco   (-t 128، -j 1:1:1)"  out-eco   2   -t 128 -j 1:1:1
