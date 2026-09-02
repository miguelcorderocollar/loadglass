#!/usr/bin/env bash
set -euo pipefail

APP_NAME="SkillsMCPVisualizer"
BUNDLE_ID="com.skillsmcpvisualizer.app"
MIN_SYSTEM_VERSION="14.0"
VERSION="${1:-0.1.0-beta.1}"
MARKETING_VERSION="${VERSION%%-*}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
DIST_DIR="$ROOT_DIR/dist"
STAGING_DIR="$DIST_DIR/.release-staging"
APP_BUNDLE="$STAGING_DIR/$APP_NAME.app"
PAYLOAD_DIR="$STAGING_DIR/$APP_NAME-$VERSION"
APP_CONTENTS="$APP_BUNDLE/Contents"
APP_MACOS="$APP_CONTENTS/MacOS"
APP_RESOURCES="$APP_CONTENTS/Resources"
APP_BINARY="$APP_MACOS/$APP_NAME"
INFO_PLIST="$APP_CONTENTS/Info.plist"
ICON_SOURCE="$ROOT_DIR/Sources/SkillsMCPVisualizer/Resources/AppIcon.icns"
ZIP_NAME="$APP_NAME-macOS-universal-$VERSION.zip"
ZIP_PATH="$DIST_DIR/$ZIP_NAME"
CHECKSUM_PATH="$ZIP_PATH.sha256"

ARM64_BIN=""
X86_64_BIN=""
RESOURCE_BUNDLE=""

cd "$ROOT_DIR"
mkdir -p "$DIST_DIR"
rm -rf "$STAGING_DIR" "$ZIP_PATH" "$CHECKSUM_PATH"

for ARCH in arm64 x86_64; do
  swift build -c release --arch "$ARCH"
  BIN_PATH="$(swift build -c release --arch "$ARCH" --show-bin-path)/$APP_NAME"
  RESOURCE_PATH="$(swift build -c release --arch "$ARCH" --show-bin-path)/${APP_NAME}_${APP_NAME}.bundle"

  if [[ "$ARCH" == "arm64" ]]; then
    ARM64_BIN="$BIN_PATH"
    RESOURCE_BUNDLE="$RESOURCE_PATH"
  else
    X86_64_BIN="$BIN_PATH"
  fi
done

mkdir -p "$APP_MACOS" "$APP_RESOURCES"
lipo -create "$ARM64_BIN" "$X86_64_BIN" -output "$APP_BINARY"
chmod +x "$APP_BINARY"
cp "$ICON_SOURCE" "$APP_RESOURCES/AppIcon.icns"
cp -R "$RESOURCE_BUNDLE" "$APP_RESOURCES/"

cat > "$INFO_PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>$APP_NAME</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleName</key>
  <string>$APP_NAME</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>CFBundleShortVersionString</key>
  <string>$MARKETING_VERSION</string>
  <key>CFBundleVersion</key>
  <string>1</string>
  <key>LSMinimumSystemVersion</key>
  <string>$MIN_SYSTEM_VERSION</string>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
</dict>
</plist>
PLIST

codesign --force --deep --sign - "$APP_BUNDLE" >/dev/null
codesign --verify --deep --strict "$APP_BUNDLE"

cat > "$STAGING_DIR/README.txt" <<'README'
Skills MCP Visualizer — beta

Requirements: macOS 14 or later.

Install:
1. Drag SkillsMCPVisualizer.app to your Applications folder.
2. Open it from Applications.

This beta is not signed or notarized with an Apple Developer ID. If macOS
blocks the first launch, Control-click the app, choose Open, and confirm.
The app reads local AI-client configuration and skill metadata. It does not
execute plugin or MCP code. Marketplace refresh is optional and read-only.

Please report beta feedback at:
https://github.com/miguelcorderocollar/skills-mcp-visualizer/issues
README

mkdir -p "$PAYLOAD_DIR"
mv "$APP_BUNDLE" "$PAYLOAD_DIR/"
mv "$STAGING_DIR/README.txt" "$PAYLOAD_DIR/"
(cd "$STAGING_DIR" && ditto -c -k --sequesterRsrc --keepParent "$APP_NAME-$VERSION" "$ZIP_NAME")
mv "$STAGING_DIR/$ZIP_NAME" "$ZIP_PATH"
shasum -a 256 "$ZIP_PATH" > "$CHECKSUM_PATH"

rm -rf "$STAGING_DIR"

printf 'Created %s\n' "$ZIP_PATH"
printf 'Created %s\n' "$CHECKSUM_PATH"
