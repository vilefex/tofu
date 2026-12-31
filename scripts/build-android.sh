#!/usr/bin/env bash
# Builds the universal Android APK: Rust core for four ABIs, then Gradle.
#
# Needs JDK 17, the Android SDK and NDK (ANDROID_NDK_HOME), rustup and Gradle 8.9+.
# Release signing (otherwise the debug key is used):
#   TOFU_KEYSTORE, TOFU_KEYSTORE_PASSWORD, TOFU_KEY_ALIAS, TOFU_KEY_PASSWORD
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

NDK="${ANDROID_NDK_HOME:-${ANDROID_NDK_LATEST_HOME:-}}"
[ -d "$NDK" ] || { echo "Set ANDROID_NDK_HOME to an Android NDK" >&2; exit 1; }
HOST="linux-x86_64"
[ "$(uname)" = "Darwin" ] && HOST="darwin-x86_64"
BIN="$NDK/toolchains/llvm/prebuilt/$HOST/bin"
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
JNI="$ROOT/android/app/src/main/jniLibs"
rm -rf "$JNI"

# abi:rust-target:clang-prefix
for spec in \
  "arm64-v8a:aarch64-linux-android:aarch64-linux-android26" \
  "armeabi-v7a:armv7-linux-androideabi:armv7a-linux-androideabi26" \
  "x86_64:x86_64-linux-android:x86_64-linux-android26" \
  "x86:i686-linux-android:i686-linux-android26"; do
  IFS=: read -r abi target clang <<<"$spec"
  echo "==> Rust core for $abi"
  rustup target add "$target" >/dev/null
  env_target="$(echo "$target" | tr '-' '_')"
  upper="$(echo "$env_target" | tr '[:lower:]' '[:upper:]')"
  # 16 KB page alignment is required by newer Android devices.
  env "CC_${env_target}=$BIN/${clang}-clang" \
      "AR_${env_target}=$BIN/llvm-ar" \
      "CARGO_TARGET_${upper}_LINKER=$BIN/${clang}-clang" \
      "CARGO_TARGET_${upper}_RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384" \
      cargo build --release --locked -p tofu-ffi --target "$target"
  mkdir -p "$JNI/$abi"
  cp "$TARGET_DIR/$target/release/libtofu.so" "$JNI/$abi/"
done

echo "==> Gradle"
gradle -p android --no-daemon :app:assembleRelease ${TOFU_GRADLE_ARGS:-}

mkdir -p dist
cp android/app/build/outputs/apk/release/app-release.apk dist/tofu-universal.apk

echo "==> Verify"
APKSIGNER="$(ls "${ANDROID_HOME:-$ANDROID_SDK_ROOT}"/build-tools/*/apksigner | sort -V | tail -1)"
"$APKSIGNER" verify --verbose --print-certs dist/tofu-universal.apk | grep -E "Verified using|DN|SHA-256"
for abi in arm64-v8a armeabi-v7a x86_64 x86; do
  unzip -l dist/tofu-universal.apk "lib/$abi/libtofu.so" >/dev/null || { echo "missing $abi" >&2; exit 1; }
done
ls -l dist/tofu-universal.apk
