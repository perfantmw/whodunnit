#!/usr/bin/env bash
# Build every shippable artifact from a single Linux box.
#
# Prerequisites:
#   1. rustup target add x86_64-unknown-linux-musl aarch64-unknown-linux-musl x86_64-pc-windows-gnu
#   2. A mingw toolchain on PATH. This script assumes llvm-mingw:
#        https://github.com/mstorsjo/llvm-mingw/releases
#        export LLVM_MINGW=/opt/llvm-mingw
#
# macOS is deliberately absent: you cannot cross-compile to darwin without the
# Apple SDK, and shipping one built from a patched SDK is a licensing problem.
# Build it on a Mac (or let .github/workflows/ci.yml do it on a macOS runner).
set -euo pipefail

cd "$(dirname "$0")/.."
OUT="dist"
mkdir -p "$OUT"

build_linux_x86() {
  echo "==> linux x86_64 (static musl)"
  cargo build --release --target x86_64-unknown-linux-musl
  cp target/x86_64-unknown-linux-musl/release/whodunnit "$OUT/whodunnit-linux-x86_64"
}

build_linux_arm() {
  echo "==> linux aarch64 (static musl)"
  # Rust links musl targets with `cc` by default, which is the host compiler and
  # cannot emit aarch64. Point it at a clang that can.
  local clang="${AARCH64_CLANG:-aarch64-linux-musl-clang}"
  if ! command -v "$clang" >/dev/null; then
    echo "!! $clang not found."
    echo "   Create one with:"
    echo "   printf '#!/bin/sh\\nexec $LLVM_MINGW/bin/clang --target=aarch64-unknown-linux-musl -fuse-ld=lld \"\$@\"\\n' > /usr/local/bin/aarch64-linux-musl-clang"
    echo "   chmod +x /usr/local/bin/aarch64-linux-musl-clang"
    return 1
  fi
  CARGO_TARGET_AARCH64_UNKNOWN_LINUX_MUSL_LINKER="$clang" \
    cargo build --release --target aarch64-unknown-linux-musl
  cp target/aarch64-unknown-linux-musl/release/whodunnit "$OUT/whodunnit-linux-aarch64"
}

build_windows() {
  echo "==> windows x86_64 (PE32+, ucrt)"
  : "${LLVM_MINGW:?set LLVM_MINGW to your llvm-mingw checkout}"
  export PATH="$LLVM_MINGW/bin:$PATH"

  # llvm-mingw ships compiler-rt, but rustc's windows-gnu target spec links
  # -lgcc and -lgcc_eh. Alias them into a scratch lib dir.
  local compat="${TMPDIR:-/tmp}/mingw-compat/lib"
  local builtins
  builtins=$(ls "$LLVM_MINGW"/lib/clang/*/lib/windows/libclang_rt.builtins-x86_64.a | head -1)
  mkdir -p "$compat"
  ln -sf "$builtins" "$compat/libgcc.a"
  ln -sf "$LLVM_MINGW/x86_64-w64-mingw32/lib/libunwind.a" "$compat/libgcc_eh.a"

  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="x86_64-w64-mingw32-clang" \
  CARGO_TARGET_X86_64_PC_WINDOWS_GNU_RUSTFLAGS="-L $compat" \
    cargo build --release --target x86_64-pc-windows-gnu

  cp target/x86_64-pc-windows-gnu/release/whodunnit.exe "$OUT/whodunnit-windows-x86_64.exe"
}

build_linux_x86
build_linux_arm
build_windows

echo
echo "==> artifacts"
ls -lh "$OUT"
echo
echo "Windows exe should import only system DLLs:"
"${LLVM_MINGW}/bin/llvm-objdump" -p "$OUT/whodunnit-windows-x86_64.exe" 2>/dev/null \
  | grep -i "DLL Name" | sort -u || true
