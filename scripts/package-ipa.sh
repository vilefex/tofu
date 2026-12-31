#!/usr/bin/env bash
# Builds the device app and packs dist/tofu.ipa. Run scripts/build-ios.sh first.
#
# Without signing material the IPA is unsigned: install it with AltStore, SideStore,
# Sideloadly or TrollStore, which sign it for your device. To sign here, set
# IOS_SIGN_IDENTITY, IOS_PROFILE_NAME and IOS_TEAM_ID (certificate and profile installed).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
mkdir -p build dist
rm -rf build/ipa build/Tofu.xcarchive dist/tofu.ipa

common=(-project ios/Tofu.xcodeproj -scheme Tofu -configuration Release -sdk iphoneos
  -destination 'generic/platform=iOS' -derivedDataPath build/DerivedData
  MARKETING_VERSION="${TOFU_VERSION_NAME:-0.1.0}" CURRENT_PROJECT_VERSION="${TOFU_VERSION_CODE:-1}")

if [ -n "${IOS_SIGN_IDENTITY:-}" ]; then
  xcodebuild archive "${common[@]}" -archivePath build/Tofu.xcarchive \
    CODE_SIGN_STYLE=Manual CODE_SIGN_IDENTITY="$IOS_SIGN_IDENTITY" \
    PROVISIONING_PROFILE_SPECIFIER="$IOS_PROFILE_NAME" DEVELOPMENT_TEAM="$IOS_TEAM_ID"
  cat > build/export.plist <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>method</key><string>${IOS_EXPORT_METHOD:-ad-hoc}</string>
  <key>teamID</key><string>${IOS_TEAM_ID}</string>
  <key>signingStyle</key><string>manual</string>
  <key>provisioningProfiles</key><dict><key>app.tofu</key><string>${IOS_PROFILE_NAME}</string></dict>
</dict></plist>
PLIST
  xcodebuild -exportArchive -archivePath build/Tofu.xcarchive -exportPath build/ipa \
    -exportOptionsPlist build/export.plist
  cp build/ipa/*.ipa dist/tofu.ipa
else
  xcodebuild build "${common[@]}" CODE_SIGNING_ALLOWED=NO
  mkdir -p build/ipa/Payload
  cp -R build/DerivedData/Build/Products/Release-iphoneos/Tofu.app build/ipa/Payload/
  (cd build/ipa && zip -qry ../../dist/tofu.ipa Payload)
fi
unzip -l dist/tofu.ipa | grep -q "Payload/Tofu.app/Tofu" || { echo "IPA has no executable" >&2; exit 1; }
ls -l dist/tofu.ipa
