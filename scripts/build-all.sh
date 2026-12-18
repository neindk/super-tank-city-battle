#!/usr/bin/env bash
# Build release binaries for macOS (universal: arm64 + x86_64) and Windows
# (x86_64) and package them into dist/.
#
# Requirements:
#   - Rust toolchain via rustup (https://rustup.rs)
#   - macOS host for the universal macOS binary (uses `lipo`)
#   - For the Windows cross-build (optional):
#       brew install zig
#       cargo install cargo-zigbuild --locked
#       rustup target add x86_64-pc-windows-gnu
#     Without zig/cargo-zigbuild the script still builds macOS and skips Windows.
#
# On Windows itself, or in CI, the same crate builds natively with MSVC:
#   cargo build --release --target x86_64-pc-windows-msvc
set -euo pipefail

cd "$(dirname "$0")/.."
NAME="super-tank-city-battle"
DIST="dist"
mkdir -p "$DIST"

echo "==> macOS universal (arm64 + x86_64)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null 2>&1 || true
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin
lipo -create \
  "target/aarch64-apple-darwin/release/$NAME" \
  "target/x86_64-apple-darwin/release/$NAME" \
  -output "$DIST/SuperTankCityBattle-macos-universal"
chmod +x "$DIST/SuperTankCityBattle-macos-universal"
lipo -info "$DIST/SuperTankCityBattle-macos-universal"
( cd "$DIST" && rm -f SuperTankCityBattle-macos-universal.zip && zip -q SuperTankCityBattle-macos-universal.zip SuperTankCityBattle-macos-universal )

if command -v zig >/dev/null 2>&1 && command -v cargo-zigbuild >/dev/null 2>&1; then
  echo "==> Windows x86_64 (cross-compiled with cargo-zigbuild)"
  rustup target add x86_64-pc-windows-gnu >/dev/null 2>&1 || true
  cargo zigbuild --release --target x86_64-pc-windows-gnu
  cp "target/x86_64-pc-windows-gnu/release/$NAME.exe" "$DIST/SuperTankCityBattle-windows-x86_64.exe"
  ( cd "$DIST" && rm -f SuperTankCityBattle-windows-x86_64.zip && zip -q SuperTankCityBattle-windows-x86_64.zip SuperTankCityBattle-windows-x86_64.exe )
else
  echo "!! Skipping Windows build: install zig + cargo-zigbuild (see README) or let GitHub Actions build it."
fi

echo "==> Done:"
ls -lh "$DIST"
