#!/usr/bin/env bash
set -euo pipefail

APP_NAME="SkillsMCPVisualizer"
BUNDLE_ID="com.skillsmcpvisualizer.app"
MIN_SYSTEM_VERSION="14.0"
VERSION="${1:-0.1.0-beta.1}"
MARKETING_VERSION="${VERSION%%-*}"

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
MACOS_PACKAGE_DIR="$ROOT_DIR/apps/macos"
DIST_DIR="$ROOT_DIR/dist"
STAGING_DIR="$DIST_DIR/.release-staging"
APP_BUNDLE="$STAGING_DIR/$APP_NAME.app"
PAYLOAD_DIR="$STAGING_DIR/$APP_NAME-$VERSION"
APP_CONTENTS="$APP_BUNDLE/Contents"
APP_MACOS="$APP_CONTENTS/MacOS"
APP_HELPERS="$APP_CONTENTS/Helpers"
APP_RESOURCES="$APP_CONTENTS/Resources"
APP_BINARY="$APP_MACOS/$APP_NAME"
CLI_NAME="loadglass"
INFO_PLIST="$APP_CONTENTS/Info.plist"
ICON_SOURCE="$MACOS_PACKAGE_DIR/Sources/SkillsMCPVisualizer/Resources/AppIcon.icns"
ZIP_NAME="$APP_NAME-macOS-universal-$VERSION.zip"
ZIP_PATH="$DIST_DIR/$ZIP_NAME"
CHECKSUM_PATH="$ZIP_PATH.sha256"

# Keep local paths (the home folder, the checkout location) out of the shipped
# binaries: Rust panic locations and Swift #file literals embed them otherwise.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$ROOT_DIR=. --remap-path-prefix=$HOME=~"
export CARGO_PROFILE_RELEASE_STRIP=true
SWIFT_PATH_FLAGS=(-Xswiftc -file-prefix-map -Xswiftc "$ROOT_DIR=." -Xswiftc -file-prefix-map -Xswiftc "$HOME=~")

ARM64_BIN=""
X86_64_BIN=""
RESOURCE_BUNDLE=""
CLI_ARM64_BIN=""
CLI_X86_64_BIN=""

build_cli_for_arch() {
  local arch="$1"
  local target=""
  local override=""
  if [[ "$arch" == "arm64" ]]; then
    target="aarch64-apple-darwin"
    override="${LOADGLASS_CLI_ARM64_PATH:-${SKILLS_MCP_VISUALIZER_CLI_ARM64_PATH:-}}"
  else
    target="x86_64-apple-darwin"
    override="${LOADGLASS_CLI_X86_64_PATH:-${SKILLS_MCP_VISUALIZER_CLI_X86_64_PATH:-}}"
  fi

  if [[ -n "$override" ]]; then
    [[ -x "$override" ]] || { echo "CLI override is missing or not executable: $override" >&2; exit 1; }
    printf '%s' "$override"
    return
  fi

  command -v cargo >/dev/null 2>&1 || {
    echo "cargo is required to package the bundled $CLI_NAME binary" >&2
    exit 1
  }
  local host_target
  host_target="$(rustc -vV | awk '/^host:/ {print $2}')"
  if [[ "$host_target" == "$target" ]]; then
    cargo build --release -p loadglass-cli >/dev/null
    printf '%s/target/release/%s' "$ROOT_DIR" "$CLI_NAME"
    return
  fi
  if ! command -v rustup >/dev/null 2>&1 || ! rustup target list --installed | grep -qx "$target"; then
    local arch_upper
    arch_upper="$(printf '%s' "$arch" | tr '[:lower:]' '[:upper:]')"
    echo "Rust target $target is required for the universal release. Install it with rustup or set LOADGLASS_CLI_${arch_upper}_PATH." >&2
    exit 1
  fi
  cargo build --release --target "$target" -p loadglass-cli >/dev/null
  printf '%s/target/%s/release/%s' "$ROOT_DIR" "$target" "$CLI_NAME"
}

cd "$ROOT_DIR"
mkdir -p "$DIST_DIR"
rm -rf "$STAGING_DIR" "$ZIP_PATH" "$CHECKSUM_PATH"

for ARCH in arm64 x86_64; do
  swift build --package-path "$MACOS_PACKAGE_DIR" -c release --arch "$ARCH" "${SWIFT_PATH_FLAGS[@]}"
  BIN_PATH="$(swift build --package-path "$MACOS_PACKAGE_DIR" -c release --arch "$ARCH" "${SWIFT_PATH_FLAGS[@]}" --show-bin-path)/$APP_NAME"
  RESOURCE_PATH="$(swift build --package-path "$MACOS_PACKAGE_DIR" -c release --arch "$ARCH" "${SWIFT_PATH_FLAGS[@]}" --show-bin-path)/${APP_NAME}_${APP_NAME}.bundle"

  if [[ "$ARCH" == "arm64" ]]; then
    ARM64_BIN="$BIN_PATH"
    RESOURCE_BUNDLE="$RESOURCE_PATH"
  else
    X86_64_BIN="$BIN_PATH"
  fi
done

CLI_ARM64_BIN="$(build_cli_for_arch arm64)"
CLI_X86_64_BIN="$(build_cli_for_arch x86_64)"

mkdir -p "$APP_MACOS" "$APP_HELPERS" "$APP_RESOURCES"
lipo -create "$ARM64_BIN" "$X86_64_BIN" -output "$APP_BINARY"
chmod +x "$APP_BINARY"
lipo -create "$CLI_ARM64_BIN" "$CLI_X86_64_BIN" -output "$APP_HELPERS/$CLI_NAME"
chmod +x "$APP_HELPERS/$CLI_NAME"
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
  <string>Loadglass</string>
  <key>CFBundleDisplayName</key>
  <string>Loadglass</string>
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

strip -S -x "$APP_BINARY" "$APP_HELPERS/$CLI_NAME"
for shipped in "$APP_BINARY" "$APP_HELPERS/$CLI_NAME"; do
  if grep -aqF -- "$HOME" "$shipped"; then
    echo "error: $(basename "$shipped") still contains your home folder path; refusing to package it" >&2
    exit 1
  fi
done

codesign --force --deep --sign - "$APP_BUNDLE" >/dev/null
codesign --verify --deep --strict "$APP_BUNDLE"

cat > "$STAGING_DIR/README.txt" <<'README'
Loadglass — beta

Requirements: macOS 14 or later.

Install:
1. Drag SkillsMCPVisualizer.app (shown as Loadglass) to your Applications folder.
2. Open it from Applications.

This beta is not signed or notarized with an Apple Developer ID. If macOS
blocks the first launch, Control-click the app, choose Open, and confirm.
The app reads local AI-client configuration and skill metadata. It does not
execute plugin or MCP code. Marketplace refresh is optional and read-only.

Please report beta feedback at:
https://github.com/miguelcorderocollar/loadglass/issues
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
