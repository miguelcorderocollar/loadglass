#!/usr/bin/env bash
set -euo pipefail

MODE="${1:-run}"
APP_NAME="SkillsMCPVisualizer"
BUNDLE_ID="com.skillsmcpvisualizer.app"
MIN_SYSTEM_VERSION="14.0"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MACOS_PACKAGE_DIR="$ROOT_DIR/apps/macos"
DIST_DIR="$ROOT_DIR/dist"
APP_BUNDLE="$DIST_DIR/$APP_NAME.app"
APP_CONTENTS="$APP_BUNDLE/Contents"
APP_MACOS="$APP_CONTENTS/MacOS"
APP_HELPERS="$APP_CONTENTS/Helpers"
APP_RESOURCES="$APP_CONTENTS/Resources"
APP_BINARY="$APP_MACOS/$APP_NAME"
CLI_NAME="loadglass"
CLI_BINARY="$APP_HELPERS/$CLI_NAME"
INFO_PLIST="$APP_CONTENTS/Info.plist"
ICON_SOURCE="$MACOS_PACKAGE_DIR/Sources/SkillsMCPVisualizer/Resources/AppIcon.icns"

pkill -x "$APP_NAME" >/dev/null 2>&1 || true

cd "$ROOT_DIR"
swift build --package-path "$MACOS_PACKAGE_DIR"
BUILD_BINARY="$(swift build --package-path "$MACOS_PACKAGE_DIR" --show-bin-path)/$APP_NAME"
BUILD_RESOURCE_BUNDLE="$(swift build --package-path "$MACOS_PACKAGE_DIR" --show-bin-path)/${APP_NAME}_${APP_NAME}.bundle"
if [[ -n "${LOADGLASS_CLI_PATH:-${SKILLS_MCP_VISUALIZER_CLI_PATH:-}}" ]]; then
  CLI_BUILD_BINARY="${LOADGLASS_CLI_PATH:-$SKILLS_MCP_VISUALIZER_CLI_PATH}"
else
  command -v cargo >/dev/null 2>&1 || {
    echo "cargo is required to build the bundled $CLI_NAME binary" >&2
    exit 1
  }
  cargo build --release -p loadglass-cli
  CLI_BUILD_BINARY="$ROOT_DIR/target/release/$CLI_NAME"
fi
[[ -x "$CLI_BUILD_BINARY" ]] || {
  echo "CLI binary is missing or not executable: $CLI_BUILD_BINARY" >&2
  exit 1
}

rm -rf "$APP_BUNDLE"
mkdir -p "$APP_MACOS" "$APP_HELPERS" "$APP_RESOURCES"
cp "$BUILD_BINARY" "$APP_BINARY"
chmod +x "$APP_BINARY"
cp "$CLI_BUILD_BINARY" "$CLI_BINARY"
chmod +x "$CLI_BINARY"
cp "$ICON_SOURCE" "$APP_RESOURCES/AppIcon.icns"
cp -R "$BUILD_RESOURCE_BUNDLE" "$APP_RESOURCES/"

cat >"$INFO_PLIST" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleExecutable</key>
  <string>$APP_NAME</string>
  <key>CFBundleIdentifier</key>
  <string>$BUNDLE_ID</string>
  <key>CFBundleName</key>
  <string>Loadglass</string>
  <key>CFBundleDisplayName</key>
  <string>Loadglass</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon</string>
  <key>CFBundlePackageType</key>
  <string>APPL</string>
  <key>LSMinimumSystemVersion</key>
  <string>$MIN_SYSTEM_VERSION</string>
  <key>NSPrincipalClass</key>
  <string>NSApplication</string>
</dict>
</plist>
PLIST

open_app() {
  /usr/bin/open -n "$APP_BUNDLE"
}

case "$MODE" in
  run)
    open_app
    ;;
  --debug|debug)
    lldb -- "$APP_BINARY"
    ;;
  --logs|logs)
    open_app
    /usr/bin/log stream --info --style compact --predicate "process == \"$APP_NAME\""
    ;;
  --telemetry|telemetry)
    open_app
    /usr/bin/log stream --info --style compact --predicate "subsystem == \"$BUNDLE_ID\""
    ;;
  --verify|verify)
    open_app
    sleep 1
    pgrep -x "$APP_NAME" >/dev/null
    ;;
  *)
    echo "usage: $0 [run|--debug|--logs|--telemetry|--verify]" >&2
    exit 2
    ;;
esac
