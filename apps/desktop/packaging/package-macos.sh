#!/usr/bin/env bash
set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
    echo "Run this script on macOS with Rust and Xcode installed." >&2
    exit 1
fi

# "--release" builds the app optimised (smaller and faster) for daily use.
profile=debug
flags=()
if [[ "${1:-}" == --release ]]; then
    profile=release
    flags=(--release)
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
desktop="$root/apps/desktop"
dist="$root/dist"
name="Loadglass Desktop"
destination="$dist/$name.app"

echo "[1/3] Building Loadglass Desktop"
cargo build --manifest-path "$desktop/Cargo.toml" --target-dir "$desktop/target" \
    --locked --features gpui/runtime_shaders ${flags[@]+"${flags[@]}"} || {
    echo "Desktop build failed. See the Cargo output above." >&2
    exit 1
}
echo "[2/3] Building the bundled Loadglass CLI"
cargo build --manifest-path "$root/Cargo.toml" --target-dir "$root/target" \
    --locked --release -p loadglass-cli || {
    echo "CLI build failed. See the Cargo output above." >&2
    exit 1
}

echo "[3/3] Assembling and verifying the app bundle"
mkdir -p "$dist"
stage="$(mktemp -d "$dist/.loadglass-desktop.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
contents="$stage/$name.app/Contents"
mkdir -p "$contents/"{MacOS,Helpers,Resources}
install -m 755 "$desktop/target/$profile/loadglass-desktop" "$contents/MacOS/loadglass-desktop"
install -m 755 "$root/target/release/loadglass" "$contents/Helpers/loadglass"
install -m 644 "$root/apps/desktop/packaging/AppIcon.icns" \
    "$contents/Resources/AppIcon.icns"
cat > "$contents/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key>
    <string>loadglass-desktop</string>
    <key>CFBundleIdentifier</key>
    <string>com.miguelcorderocollar.loadglass-desktop</string>
    <key>CFBundleName</key>
    <string>Loadglass Desktop</string>
    <key>CFBundleDisplayName</key>
    <string>Loadglass Desktop</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST

plutil -lint "$contents/Info.plist"
codesign --force --sign - "$contents/Helpers/loadglass"
codesign --force --sign - "$stage/$name.app"
codesign --verify --deep --strict "$stage/$name.app"
rm -rf "$destination"
mv "$stage/$name.app" "$destination"
echo "Packaged $destination"
