#!/usr/bin/env bash
# Setup notes/helper used in the isolated build environment (no system changes).
#
# This environment already has:
#   - rustup-init installed under /tmp/opencode/{cargo,rustup}
#   - cargo-xwin binary at /tmp/opencode/xwin-bin/cargo-xwin
#   - LLVM 18 tools extracted from Ubuntu packages at
#     /tmp/opencode/llvm-extra/usr/lib/llvm-18/bin (llvm-rc, llvm-lib, llvm-mt, ...)
#
# To reproduce on a fresh Linux machine without touching /opt or /usr:
#   1. bash <(curl -sSf https://sh.rustup.rs) -y --no-modify-path --profile minimal
#   2. cargo install cargo-xwin   (or download a release binary into ~/.local/bin)
#   3. install clang/lld/llvm (apt-get download + dpkg-deb -x into a prefix) and
#      add the bin dir to LLVM_BIN
#   4. rustup target add x86_64-pc-windows-msvc
#
# This script only prints the detected toolchain, it does not modify the system.
set -euo pipefail

echo "CARGO_HOME=${CARGO_HOME:-$HOME/.cargo}"
echo "RUSTUP_HOME=${RUSTUP_HOME:-$HOME/.rustup}"
for tool in cargo rustc rustup cargo-xwin clang clang-cl lld-link llvm-rc llvm-lib llvm-mt llvm-dlltool; do
  if p=$(command -v "$tool" 2>/dev/null); then
    echo "  found  $tool -> $p"
  else
    echo "  MISSING $tool"
  fi
done
if command -v rustup >/dev/null 2>&1; then
  rustup target list --installed || true
fi
