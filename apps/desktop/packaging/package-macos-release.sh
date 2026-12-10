#!/usr/bin/env bash
# Builds the release zip of Loadglass Desktop for macOS: one universal
# (Apple silicon + Intel) app that bundles the matching CLI, ad-hoc signed.
#
#   apps/desktop/packaging/package-macos-release.sh VERSION
#
# Output in dist/: Loadglass-Desktop-macOS-universal-VERSION.zip and its
# .sha256. The release workflow runs this on a macOS runner; it also works
# on a Mac with Rust (both Apple targets) and Xcode command-line tools.
# For a quick local debug bundle, use package-macos.sh instead.
set -euo pipefail

if [[ "$(uname -s)" != Darwin ]]; then
    echo "Run this script on macOS." >&2
    exit 1
fi
version="${1:?usage: package-macos-release.sh VERSION}"
version="${version#v}"

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)"
desktop="$root/apps/desktop"
dist="$root/dist"
name="Loadglass Desktop"
folder="Loadglass-Desktop-$version"
zip="Loadglass-Desktop-macOS-universal-$version.zip"
targets=(aarch64-apple-darwin x86_64-apple-darwin)

# Keep build paths and the builder's home folder out of the binaries.
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$root=. --remap-path-prefix=$HOME=~"
export CARGO_PROFILE_RELEASE_STRIP=true
export MACOSX_DEPLOYMENT_TARGET=14.0

echo "[1/4] Building the desktop app and CLI for ${targets[*]}"
for target in "${targets[@]}"; do
    cargo build --manifest-path "$desktop/Cargo.toml" --target-dir "$desktop/target" \
        --locked --release --target "$target" --features gpui/runtime_shaders
    cargo build --manifest-path "$root/Cargo.toml" --target-dir "$root/target" \
        --locked --release --target "$target" -p loadglass-cli
done

echo "[2/4] Assembling the universal app bundle"
mkdir -p "$dist"
stage="$(mktemp -d "$dist/.loadglass-desktop.XXXXXXXX")"
trap 'rm -rf "$stage"' EXIT
app="$stage/$folder/$name.app"
contents="$app/Contents"
mkdir -p "$contents/"{MacOS,Helpers,Resources}
lipo -create -output "$contents/MacOS/loadglass-desktop" \
    "$desktop/target/aarch64-apple-darwin/release/loadglass-desktop" \
    "$desktop/target/x86_64-apple-darwin/release/loadglass-desktop"
lipo -create -output "$contents/Helpers/loadglass" \
    "$root/target/aarch64-apple-darwin/release/loadglass" \
    "$root/target/x86_64-apple-darwin/release/loadglass"
chmod 755 "$contents/MacOS/loadglass-desktop" "$contents/Helpers/loadglass"
install -m 644 "$root/apps/macos/Sources/SkillsMCPVisualizer/Resources/AppIcon.icns" \
    "$contents/Resources/AppIcon.icns"
cat > "$contents/Info.plist" <<PLIST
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
    <key>CFBundleShortVersionString</key>
    <string>$version</string>
    <key>CFBundleVersion</key>
    <string>$version</string>
    <key>LSMinimumSystemVersion</key>
    <string>14.0</string>
    <key>CFBundleIconFile</key>
    <string>AppIcon</string>
    <key>NSHighResolutionCapable</key>
    <true/>
</dict>
</plist>
PLIST
plutil -lint "$contents/Info.plist"
cp "$root/LICENSE" "$stage/$folder/LICENSE"
cat > "$stage/$folder/README.txt" <<README
Loadglass Desktop $version

Requires macOS 14 or later on Apple silicon or Intel.

Move Loadglass Desktop.app to /Applications and open it there.
The app bundles the matching Loadglass CLI. The app is ad-hoc signed and
not notarized: if macOS blocks it, open System Settings > Privacy & Security
and click Open Anyway.
README

echo "[3/4] Checking architectures, paths and signature"
for bin in "$contents/MacOS/loadglass-desktop" "$contents/Helpers/loadglass"; do
    archs="$(lipo -archs "$bin")"
    [[ "$archs" == *arm64* && "$archs" == *x86_64* ]] || {
        echo "error: $bin is not universal ($archs)" >&2
        exit 1
    }
    if grep -aqF -- "$HOME" "$bin" || grep -aqF -- "$root" "$bin"; then
        echo "error: $bin still contains a build machine path; refusing to package it" >&2
        exit 1
    fi
done
codesign --force --sign - "$contents/Helpers/loadglass"
codesign --force --sign - "$app"
codesign --verify --deep --strict "$app"

echo "[4/4] Zipping"
rm -f "$dist/$zip" "$dist/$zip.sha256"
(cd "$stage" && ditto -c -k --norsrc --keepParent "$folder" "$dist/$zip")
(cd "$dist" && shasum -a 256 "$zip" > "$zip.sha256")
echo "Packaged dist/$zip"
