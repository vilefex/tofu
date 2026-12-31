<sub>[← README](../README.md) · [Features](FEATURES.md) · [Players](PLAYERS.md) · [Architecture](ARCHITECTURE.md) · [Building](BUILDING.md) · [Troubleshooting](TROUBLESHOOTING.md)</sub>

# 🛠 Building and releasing

## Requirements

| Target | Tools |
|---|---|
| Core | rustup (stable); `ffmpeg` for the media tests |
| Android | JDK 17, Android SDK, NDK 27 (`ANDROID_NDK_HOME`), Gradle 8.10 |
| iOS | macOS, Xcode, XcodeGen |

## Core

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked

# against the real YouTube (may be refused from some networks)
cargo test -p tofu-core --test parsers -- --ignored --nocapture
```

## Android

```bash
scripts/build-android.sh     # four ABIs -> dist/tofu-universal.apk
```

Without a release key the APK is signed with the debug key.

## iOS

```bash
scripts/build-ios.sh         # XCFramework and Xcode project
scripts/package-ipa.sh       # dist/tofu.ipa
```

## CI

[`ci.yml`](../.github/workflows/ci.yml) checks formatting, Clippy and tests, then builds both apps. The
APK and IPA are kept as workflow artifacts (`tofu-apk`, `tofu-ipa`).

A `v*` tag publishes a release with `tofu-universal.apk`, `tofu.ipa` and `SHA256SUMS`:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Signing

### Android (required for tags)

Keep this key: updates must be signed with the same one.

```bash
keytool -genkeypair -v -keystore tofu.jks -alias tofu -keyalg RSA -keysize 4096 -validity 10000
base64 -w0 tofu.jks
```

| Secret | Value |
|---|---|
| `TOFU_KEYSTORE_BASE64` | Output of the `base64` command |
| `TOFU_KEYSTORE_PASSWORD` | Keystore password |
| `TOFU_KEY_ALIAS` | Key alias |
| `TOFU_KEY_PASSWORD` | Only if it differs from the keystore password |

Local builds use `TOFU_KEYSTORE` (path to the file) with the same password and alias variables.

### iOS (optional)

Secrets: `IOS_CERTIFICATE_BASE64`, `IOS_CERTIFICATE_PASSWORD`, `IOS_PROFILE_BASE64`,
`IOS_SIGN_IDENTITY`, `IOS_PROFILE_NAME`, `IOS_TEAM_ID`. Variable: `IOS_EXPORT_METHOD` (default `ad-hoc`).
