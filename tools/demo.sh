#!/usr/bin/env sh
# Run the CLI (or the TUI with `tui`) against the synthetic demo machine from
# tools/demo-home.sh instead of your real home directory.
#
#   sh tools/demo.sh ls                 # what is installed, grouped by owner
#   sh tools/demo.sh ls skills --for claude
#   sh tools/demo.sh doctor
#   sh tools/demo.sh tui                # browse it in the terminal UI
#
# SMV_DEMO_DIR picks the demo location; SMV_CLI / SMV_TUI pick the binaries.
set -eu

here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
dir=${SMV_DEMO_DIR:-${TMPDIR:-/tmp}/skills-mcp-demo}
# Rebuild when demo-home.sh changed since the demo was made, so an old demo
# directory never shows stale data.
stamp=$(cksum < "$here/demo-home.sh")
if [ ! -d "$dir/home" ] || [ "$(cat "$dir/.stamp" 2>/dev/null)" != "$stamp" ]; then
    sh "$here/demo-home.sh" "$dir" >/dev/null
    printf '%s\n' "$stamp" > "$dir/.stamp"
fi

# Client locations follow these variables; point them into the demo too.
unset CODEX_HOME CLAUDE_CONFIG_DIR COPILOT_HOME GEMINI_CLI_HOME PI_CODING_AGENT_DIR \
    GROK_HOME OPENCODE_CONFIG CRUSH_GLOBAL_CONFIG CLINE_MCP_SETTINGS_PATH XDG_STATE_HOME
export XDG_CONFIG_HOME="$dir/home/.config" XDG_DATA_HOME="$dir/home/.local/share"

if [ "${1:-}" = tui ]; then
    shift
    # The TUI asks the CLI for snapshots; route it through this script.
    exec env SMV_DEMO_DIR="$dir" "${SMV_TUI:-loadglass-tui}" --cli "$here/demo-cli.sh" "$@"
fi
exec env SMV_DEMO_DIR="$dir" sh "$here/demo-cli.sh" "$@"
