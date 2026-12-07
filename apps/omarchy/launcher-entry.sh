#!/bin/sh
# Adds or removes the "Skills & MCP" app-launcher entry.
#
#   launcher-entry.sh install PLUGIN_DIR
#   launcher-entry.sh remove
#
# The entry is a .desktop file in the user's applications folder. This script
# only ever replaces or deletes a file that carries its own marker line, so a
# hand-made entry with the same name is left alone (exit 3).
set -eu

marker="X-Skills-MCP-Visualizer-Managed=true"
plugin_id="miguelcorderocollar.skills-mcp-visualizer"
apps="${XDG_DATA_HOME:-$HOME/.local/share}/applications"
file="$apps/skills-mcp-visualizer.desktop"

ours() { [ -f "$file" ] && grep -qx "$marker" "$file"; }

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
    if [ -e "$file" ] && ! ours; then
      echo "launcher-entry: $file exists and was not made by this plugin; leaving it" >&2
      exit 3
    fi
    mkdir -p "$apps"
    tmp=$(mktemp "$apps/.skills-mcp-visualizer.XXXXXX")
    chmod 644 "$tmp"
    cat >"$tmp" <<EOF
[Desktop Entry]
Type=Application
Name=Skills & MCP
GenericName=Agent skills and MCP servers
Comment=See which agent skills, MCP servers, and plugins each AI client loads
Exec=omarchy-shell shell summon $plugin_id
TryExec=omarchy-shell
Icon=$dir/assets/skills-mcp-visualizer.svg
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
    if ours; then rm -f "$file"; fi
    ;;
  *)
    echo "usage: launcher-entry.sh install PLUGIN_DIR | remove" >&2
    exit 2
    ;;
esac
