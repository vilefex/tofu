#!/usr/bin/env bash
# Builds the Rust core for iOS, packs it as an XCFramework and generates the Xcode project.
# Requires macOS with Xcode, rustup and XcodeGen.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export IPHONEOS_DEPLOYMENT_TARGET="15.0"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
TARGETS=(aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios)

rustup target add "${TARGETS[@]}"
for target in "${TARGETS[@]}"; do
  cargo build --release --locked -p tofu-ffi --target "$target"
done

OUT="ios/Generated"
rm -rf "$OUT"
mkdir -p "$OUT/sim"
lipo -create \
  "$TARGET_DIR/aarch64-apple-ios-sim/release/libtofu.a" \
  "$TARGET_DIR/x86_64-apple-ios/release/libtofu.a" \
  -output "$OUT/sim/libtofu.a"
xcodebuild -create-xcframework \
  -library "$TARGET_DIR/aarch64-apple-ios/release/libtofu.a" \
  -library "$OUT/sim/libtofu.a" \
  -output "$OUT/TofuCore.xcframework"

(cd ios && xcodegen generate)
