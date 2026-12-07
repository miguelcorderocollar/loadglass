#!/bin/sh
# Adds or removes the "Loadglass" app-launcher entry.
#
#   launcher-entry.sh install PLUGIN_DIR
#   launcher-entry.sh remove
#
# The entry is a .desktop file in the user's applications folder. This script
# only ever replaces or deletes a file that carries its own marker line, so a
# hand-made entry with the same name is left alone (exit 3).
set -eu

marker="X-Loadglass-Managed=true"
plugin_id="miguelcorderocollar.loadglass"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
file="$apps/loadglass.desktop"
# Before the Loadglass rename (ADR-020) the entry was skills-mcp-visualizer.desktop
# with its own marker. Both install and remove delete that file, and only when
# it still carries the old marker.
legacy_file="$apps/skills-mcp-visualizer.desktop"
legacy_marker="X-Skills-MCP-Visualizer-Managed=true"

ours() { [ -f "$file" ] && grep -qx "$marker" "$file"; }
remove_legacy() {
  if [ -f "$legacy_file" ] && grep -qx "$legacy_marker" "$legacy_file"; then
    rm -f "$legacy_file"
  fi
}

case "${1:-}" in
  install)
    dir="${2:-}"
    case "$dir" in
      /*) ;;
      *) echo "launcher-entry: plugin folder must be an absolute path" >&2; exit 2 ;;
    esac
    # Desktop-entry values are single lines; refuse anything that could break one.
    case "$dir" in
      *"
"*|*"%"*|*"\\"*) echo "launcher-entry: unsupported characters in plugin folder" >&2; exit 2 ;;
    esac
    remove_legacy
    if [ -e "$file" ] && ! ours; then
      echo "launcher-entry: $file exists and was not made by this plugin; leaving it" >&2
      exit 3
    fi
    mkdir -p "$apps"
    tmp=$(mktemp "$apps/.loadglass.XXXXXX")
    chmod 644 "$tmp"
    cat >"$tmp" <<EOF
[Desktop Entry]
Type=Application
Name=Loadglass
GenericName=Agent skills and MCP servers
Comment=See which agent skills, MCP servers, and plugins each AI client loads
Exec=omarchy-shell shell summon $plugin_id
TryExec=omarchy-shell
Icon=$dir/assets/loadglass.svg
Terminal=false
Categories=Development;Utility;
Keywords=skills;mcp;agents;claude;codex;cursor;plugins;
StartupNotify=false
$marker
EOF
    if [ -f "$file" ] && cmp -s "$tmp" "$file"; then
      rm -f "$tmp"
      chmod 644 "$file"
    else
      mv -f "$tmp" "$file"
    fi
    ;;
  remove)
    remove_legacy
    if ours; then rm -f "$file"; fi
    ;;
  *)
    echo "usage: launcher-entry.sh install PLUGIN_DIR | remove" >&2
    exit 2
    ;;
esac
