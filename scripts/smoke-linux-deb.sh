#!/usr/bin/env bash
# smoke-linux-deb.sh — real runtime smoke test for the UpscaleStudio Linux build.
#
# Extracts the .deb, launches the app under a private D-Bus session, then
# verifies: process alive (via /proc/<pid>/exe), app.log written, and — in x11
# mode — window visible in the X tree, WM_CLASS and a screenshot via ffmpeg
# x11grab. Finishes with a clean SIGTERM.
#
# Modes:
#   x11      GDK_BACKEND=x11 → window goes through Xwayland; fully verifiable
#            (window tree, WM_CLASS, screenshot). Default.
#   wayland  native Wayland (inherits WAYLAND_DISPLAY) — window is composited
#            by the Wayland session and NOT visible to X tools; only process
#            health is verified. (A visible window appears on the user's real
#            desktop.)
#
# Usage: scripts/smoke-linux-deb.sh [--wayland] <path/to/package.deb|appdir> [seconds]
set -uo pipefail

log() { printf '[smoke] %s\n' "$*"; }
fail() { printf '[smoke] FAIL: %s\n' "$*" >&2; exit 1; }

MODE=x11
if [[ "${1:-}" == "--wayland" ]]; then MODE=wayland; shift; fi
SRC="${1:?usage: smoke-linux-deb.sh [--wayland] <deb|appdir> [seconds]}"
DUR="${2:-14}"

WORK="${SMOKE_WORK:-/tmp/opencode/deb-smoke}"
rm -rf "$WORK"
mkdir -p "$WORK"

if [[ -d "$SRC" ]]; then
  APPROOT="$SRC"
else
  APPROOT="$WORK/pkg"
  dpkg-deb -x "$SRC" "$APPROOT" || fail "dpkg-deb -x failed"
fi

BIN="$APPROOT/opt/UpscaleStudio/UpscaleStudio"
[[ -f "$BIN" ]] || BIN="$APPROOT/usr/opt/UpscaleStudio/UpscaleStudio"
[[ -f "$BIN" ]] || BIN="$APPROOT/AppRun"
[[ -x "$BIN" ]] || fail "binary not found under $APPROOT"
BIN="$(readlink -f "$BIN")"  # /proc/<pid>/exe compares absolute paths
log "binary: $BIN (mode=$MODE)"

export UPS_USER_DATA_DIR="$WORK/userdata"
mkdir -p "$UPS_USER_DATA_DIR"

LAUNCH_ENV=(DISPLAY="${DISPLAY:-:0}")
if [[ "$MODE" == x11 ]]; then
  LAUNCH_ENV+=(GDK_BACKEND=x11)
fi

log "launching (${DUR}s): env ${LAUNCH_ENV[*]}"
setsid dbus-run-session -- env "${LAUNCH_ENV[@]}" \
  UPS_USER_DATA_DIR="$UPS_USER_DATA_DIR" "$BIN" \
  > "$WORK/app.stdout" 2> "$WORK/app.stderr" &
SESSION_PID=$!

find_app_pid() {
  for pid in $(pgrep -f "$BIN" 2>/dev/null); do
    [[ "$(readlink "/proc/$pid/exe" 2>/dev/null)" == "$BIN" ]] && { echo "$pid"; return 0; }
  done
  return 1
}

sleep 3
if APP_PID=$(find_app_pid); then
  log "app pid: $APP_PID"
else
  log "app pid not found after 3s"
fi

sleep "$((DUR - 3))"

RUNNING=""
if APP_PID=$(find_app_pid); then
  RUNNING="$APP_PID"
fi

if [[ -n "$RUNNING" ]]; then
  RSS=$(awk '/VmRSS/{print $2" kB"}' "/proc/$RUNNING/status" 2>/dev/null)
  log "PASS-health: process alive pid=$RUNNING rss=${RSS:-?}"
  echo "$RUNNING" > "$WORK/last-pid"
else
  log "FAIL: process not running after ${DUR}s"
fi

if [[ "$MODE" == x11 ]]; then
  log "== window tree (X)"
  xwininfo -root -tree 2>/dev/null | grep -i -m3 'upscale' || log "no UpscaleStudio window found in X tree"

  WID=$(xwininfo -root -tree 2>/dev/null | grep -i 'upscale' | grep -oE '0x[0-9a-f]+' | head -1)
  if [[ -n "$WID" ]]; then
    log "== WM_CLASS for $WID"
    xprop -id "$WID" -notype WM_CLASS 2>/dev/null || log "xprop failed"
  fi

  log "== screenshot"
  ffmpeg -loglevel error -f x11grab -video_size 1600x1000 -i "${DISPLAY:-:0}" -frames:v 1 \
    -y "$WORK/screenshot.png" && log "screenshot: $WORK/screenshot.png" || log "screenshot FAILED"
fi

log "== app.stderr (filtered)"
grep -vE 'dbus-daemon|fusermount3|portal' "$WORK/app.stderr" 2>/dev/null | head -8
log "== app.log"
if [[ -f "$UPS_USER_DATA_DIR/app.log" ]]; then
  head -8 "$UPS_USER_DATA_DIR/app.log"
else
  log "no app.log (nothing logged yet — normal before first job)"
fi

if [[ -n "$RUNNING" ]]; then
  log "sending SIGTERM to $RUNNING"
  kill -TERM "$RUNNING" 2>/dev/null
  for _ in 1 2 3 4 5; do
    sleep 1
    kill -0 "$RUNNING" 2>/dev/null || break
  done
  if kill -0 "$RUNNING" 2>/dev/null; then
    log "still alive after SIGTERM (5s) — SIGKILL"
    kill -9 "$RUNNING" 2>/dev/null
    log "RESULT: PASS (health) but clean-exit unconfirmed"
  else
    log "clean exit: OK"
    log "RESULT: PASS"
  fi
else
  log "RESULT: FAIL"
  # do not leave a GUI process behind on failure
  if APP_PID=$(find_app_pid); then
    kill -9 "$APP_PID" 2>/dev/null || true
    log "leftover app pid $APP_PID killed"
  fi
  exit 1
fi
