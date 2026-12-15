#!/bin/bash
# Cross-compile the Windows tray shell FROM macOS/Linux (needs zig or mingw-w64).
# Usage: bash gahpc-windows/scripts/build-rust-windows.sh [x86_64-pc-windows-gnu|aarch64-pc-windows-gnu]
# Building natively on Windows? Use gahpc-windows/scripts/build-rust-windows.ps1 instead.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_DIR="$(cd "$SCRIPT_DIR/../.." && pwd)"
WINDOWS_DIR="$PROJECT_DIR/gahpc-windows"
TARGET="${1:-x86_64-pc-windows-gnu}"
DEST_DIR="$PROJECT_DIR/build/windows"

export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:/usr/local/bin:$PATH"

# Pick up a locally unpacked zig (e.g. ~/.local/zig-x86_64-macos-0.16.0/zig)
# even when it is not on PATH.
if ! command -v zig >/dev/null 2>&1; then
  for candidate in "$HOME"/.local/zig-*/zig; do
    if [ -x "$candidate" ]; then
      export PATH="$(dirname "$candidate"):$PATH"
      break
    fi
  done
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo not found. Install Rust or add it to PATH." >&2
  exit 1
fi
if [ ! -d "$WINDOWS_DIR" ]; then
  echo "error: gahpc-windows crate is missing" >&2
  exit 1
fi

echo "🔨 Building gahpc-windows ($TARGET)..."

# rustup installs the standard library for the target; cargo-zigbuild supplies
# the linker (and fetches zig on first use) so no MSVC installation is needed.
if ! rustup target list --installed | grep -qx "$TARGET"; then
  rustup target add "$TARGET"
fi

cd "$WINDOWS_DIR"

# Embed the PE icon and version info when a resource compiler is present.
# The tray icons are always embedded via include_bytes! in the Rust source.
RES_FILE=""
mkdir -p "$DEST_DIR/obj"
RES_FILE="$DEST_DIR/obj/version.res"
if command -v x86_64-w64-mingw32-windres >/dev/null 2>&1; then
  x86_64-w64-mingw32-windres -I "$WINDOWS_DIR/resources" -O coff \
    "$WINDOWS_DIR/resources/version.rc" "$RES_FILE"
elif command -v windres >/dev/null 2>&1; then
  windres -I "$WINDOWS_DIR/resources" -O coff \
    "$WINDOWS_DIR/resources/version.rc" "$RES_FILE"
elif command -v zig >/dev/null 2>&1 && zig rc --help >/dev/null 2>&1; then
  # zig >= 0.16 ships a drop-in resource compiler, no mingw-w64 needed.
  # zig rc treats absolute paths as filepaths and stops option parsing,
  # so the input must come after `--`.
  zig rc -i "$WINDOWS_DIR/resources" -fo "$RES_FILE" -- \
    "$WINDOWS_DIR/resources/version.rc"
else
  RES_FILE=""
  echo "⚠️  no resource compiler found: version resource skipped (tray icons still embedded)"
fi
if [ -n "$RES_FILE" ]; then
  # Avoid stacking the same link-arg if this script is sourced/run twice in one shell.
  case "${RUSTFLAGS:-}" in
    *"link-arg=$RES_FILE"*) ;;
    *) export RUSTFLAGS="${RUSTFLAGS:-} -C link-arg=$RES_FILE" ;;
  esac
fi

if command -v cargo-zigbuild >/dev/null 2>&1; then
  if ! command -v zig >/dev/null 2>&1; then
    echo "error: cargo-zigbuild needs zig as the Windows linker." >&2
    echo "  Install with: cargo install ziglang --locked  (or: brew install zig)" >&2
    exit 1
  fi
  cargo zigbuild --release --target "$TARGET"
elif command -v x86_64-w64-mingw32-gcc >/dev/null 2>&1; then
  linker_env="CARGO_TARGET_$(printf '%s' "$TARGET" | tr '[:lower:]-' '[:upper:]_')_LINKER"
  export "${linker_env}=x86_64-w64-mingw32-gcc"
  cargo build --release --target "$TARGET"
else
  echo "error: no Windows linker available. Install cargo-zigbuild + zig, or mingw-w64." >&2
  exit 1
fi

mkdir -p "$DEST_DIR"
cp -f "$WINDOWS_DIR/target/$TARGET/release/gahpc-windows.exe" "$DEST_DIR/gahpc-windows.exe"
cp -f "$WINDOWS_DIR/install-autostart.ps1" "$DEST_DIR/"
cp -f "$WINDOWS_DIR/uninstall-autostart.ps1" "$DEST_DIR/"
cp -f "$WINDOWS_DIR/client.example.json" "$DEST_DIR/"

echo "✅ Built: $DEST_DIR/gahpc-windows.exe"
echo "   Copy client.example.json to client.json in the same folder (portable mode),"
echo "   or place client.json in %APPDATA%\\ahpc\\. Run install-autostart.ps1 for login autostart."
