#!/usr/bin/env sh
# Build the desktop app and install it for the current user only, with an
# app-launcher entry named "Loadglass Desktop" (the Omarchy plugin's entry is
# "Loadglass", so both can live side by side).
#
#   sh apps/desktop/packaging/install-local.sh            # build + install
#   sh apps/desktop/packaging/install-local.sh --uninstall
#
# Writes only these files; no sudo:
#   ~/.local/bin/loadglass-desktop
#   ~/.local/share/applications/loadglass-desktop.desktop
#   ~/.local/share/icons/hicolor/scalable/apps/loadglass-desktop.svg
set -eu
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
app_dir=$(dirname -- "$here")
bin_dir="$HOME/.local/bin"
data_dir="${XDG_DATA_HOME:-$HOME/.local/share}"
bin="$bin_dir/loadglass-desktop"
entry="$data_dir/applications/loadglass-desktop.desktop"
icon="$data_dir/icons/hicolor/scalable/apps/loadglass-desktop.svg"

refresh() {
    command -v update-desktop-database >/dev/null 2>&1 &&
        update-desktop-database -q "$data_dir/applications" 2>/dev/null || true
}

if [ "${1:-}" = "--uninstall" ]; then
    echo "[1/1] Removing the desktop app"
    rm -f "$bin" "$entry" "$icon"
    refresh
    echo "Removed $bin, its launcher entry and icon."
    exit 0
fi

echo "[1/3] Building loadglass-desktop (release, -j 4)"
(cd "$app_dir" && cargo build --release -j 4 --locked) || {
    echo "error: build failed; see the cargo output above" >&2
    exit 1
}

echo "[2/3] Installing the binary to $bin"
mkdir -p "$bin_dir"
install -m 755 "$app_dir/target/release/loadglass-desktop" "$bin"

echo "[3/3] Adding the app-launcher entry \"Loadglass Desktop\""
mkdir -p "$(dirname -- "$entry")" "$(dirname -- "$icon")"
install -m 644 "$here/loadglass-desktop.svg" "$icon"
cat > "$entry" <<DESKTOP
[Desktop Entry]
Type=Application
Name=Loadglass Desktop
GenericName=Agent skills and MCP servers
Comment=See which skills, MCP servers and plugins your AI coding agents load
Exec=$bin
TryExec=$bin
Icon=loadglass-desktop
Terminal=false
Categories=Development;Utility;
Keywords=skills;mcp;agents;claude;codex;cursor;plugins;loadglass;
StartupWMClass=loadglass-desktop
StartupNotify=true
DESKTOP
refresh
echo "Installed. Open \"Loadglass Desktop\" from the app launcher, or run loadglass-desktop."
