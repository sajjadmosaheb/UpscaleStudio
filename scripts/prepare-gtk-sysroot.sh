#!/usr/bin/env bash
# prepare-gtk-sysroot.sh — user-space sysroot with WebKitGTK/GTK dev files.
# No sudo: uses `apt-get -s install` to resolve the missing dependency set for
# libwebkit2gtk-4.1-dev + libgtk-3-dev, `apt-get download`s those .debs and
# extracts them into a local sysroot. Nothing on the host system is modified.
set -euo pipefail

DEB_DIR="${DEB_DIR:-/tmp/opencode/debs}"
SYSROOT="${SYSROOT:-/tmp/opencode/gtk-sysroot}"
PACKAGES=("libwebkit2gtk-4.1-dev" "libgtk-3-dev")
# Force-download even when installed on the host: the sysroot must be
# self-contained, otherwise PKG_CONFIG_SYSROOT_DIR points glib/cairo
# Cflags into paths that do not exist inside the sysroot.
FORCE_DL=("libglib2.0-dev" "libcairo2-dev")

APT_OPTS=(-o Acquire::Retries=3)
# Optional proxy support (leave empty when the network is fine).
if [[ -n "${APT_HTTP_PROXY:-}" ]]; then
  APT_OPTS+=(-o "Acquire::http::Proxy=${APT_HTTP_PROXY}" -o "Acquire::https::Proxy=${APT_HTTP_PROXY}")
fi

mkdir -p "$DEB_DIR" "$SYSROOT"

echo "== resolving install set for: ${PACKAGES[*]}"
mapfile -t INST < <(
  apt-get "${APT_OPTS[@]}" -s install "${PACKAGES[@]}" 2>/dev/null \
    | awk '/^Inst /{print $2}' | sort -u
)
if [[ ${#INST[@]} -eq 0 ]]; then
  echo "nothing to download (everything already installed?)" >&2
  exit 1
fi
echo "== ${#INST[@]} packages to fetch from simulation"

cd "$DEB_DIR"
FAILED=()
for p in "${INST[@]}" "${FORCE_DL[@]}"; do
  if ls "${p}"_*.deb >/dev/null 2>&1; then
    continue
  fi
  if ! apt-get "${APT_OPTS[@]}" download "$p" >/dev/null 2>&1; then
    FAILED+=("$p")
  fi
done

if [[ ${#FAILED[@]} -gt 0 ]]; then
  echo "WARN: failed to download: ${FAILED[*]}" >&2
fi

echo "== extracting into $SYSROOT"
shopt -s nullglob
DEBS=("$DEB_DIR"/*.deb)
for d in "${DEBS[@]}"; do
  dpkg -x "$d" "$SYSROOT"
done
echo "== extracting ${#DEBS[@]} debs"

echo "== repairing .so symlinks that point outside the sysroot"
# Dev packages ship libX.so -> libX.so.N, but the runtime libX.so.N lives in a
# (host-installed) runtime package that is not part of the download set. Make
# such links point at the host system libs so the LINKER can resolve them.
repaired=0
while IFS= read -r -d '' link; do
  tgt="$(readlink "$link")"
  if [[ "$tgt" == /* ]]; then tgt_abs="$tgt"; else tgt_abs="$(dirname "$link")/$tgt"; fi
  if [[ ! -e "$tgt_abs" ]]; then
    base="$(basename "$tgt")"
    for sysdir in /usr/lib/x86_64-linux-gnu /usr/lib; do
      if [[ -e "$sysdir/$base" ]]; then
        ln -sfn "$sysdir/$base" "$link"
        repaired=$((repaired + 1))
        break
      fi
    done
  fi
done < <(find "$SYSROOT/usr/lib" -name '*.so' -type l -print0)
echo "== repaired $repaired .so symlinks to host runtime libraries"

echo "== verification"
OK=1
for pc in webkit2gtk-4.1 gtk+-3.0 gdk-pixbuf-2.0 libsoup-3.0 javascriptcoregtk-4.1 glib-2.0 cairo; do
  found=$(find "$SYSROOT/usr/lib" "$SYSROOT/usr/share" -name "$pc.pc" 2>/dev/null | head -1)
  if [[ -n "$found" ]]; then
    echo "  pc OK: $pc -> $found"
  else
    echo "  pc MISSING: $pc" >&2
    OK=0
  fi
done
for hdr in webkitgtk-4.1/webkit2 gtk-3.0/gtk glib-2.0 pango-1.0 gdk-pixbuf-2.0 libsoup-3.0 cairo; do
  if [[ -e "$SYSROOT/usr/include/$hdr" ]]; then
    echo "  include OK: $hdr"
  else
    echo "  include MISSING: $hdr" >&2
    OK=0
  fi
done
if [[ -f "$SYSROOT/usr/lib/x86_64-linux-gnu/glib-2.0/include/glibconfig.h" ]]; then
  echo "  glibconfig.h OK"
else
  echo "  glibconfig.h MISSING" >&2
  OK=0
fi

if [[ $OK -eq 1 ]]; then
  echo "== sysroot ready: $SYSROOT"
else
  echo "== sysroot INCOMPLETE" >&2
  exit 2
fi
