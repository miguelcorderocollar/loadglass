#!/usr/bin/env sh
# CLI shim for the demo machine: adds --home/--workspace to commands that
# scan, and passes everything else (including `--input` reads) through. Point
# the TUI's --cli or the Omarchy plugin's cliPath at it for screenshots.
set -eu

dir=${SMV_DEMO_DIR:-${TMPDIR:-/tmp}/skills-mcp-demo}
cli=${SMV_CLI:-loadglass}
export XDG_CONFIG_HOME="$dir/home/.config" XDG_DATA_HOME="$dir/home/.local/share"
unset CODEX_HOME CLAUDE_CONFIG_DIR COPILOT_HOME GEMINI_CLI_HOME PI_CODING_AGENT_DIR \
    GROK_HOME OPENCODE_CONFIG CRUSH_GLOBAL_CONFIG CLINE_MCP_SETTINGS_PATH XDG_STATE_HOME

case " $* " in
    *" --input "* | *" --help "* | *" -h "* | *" --version "* | " schema "*) exec "$cli" "$@" ;;
esac
case ${1:-} in
    scan | ls | show | doctor | query | diff | manage) exec "$cli" "$@" --home "$dir/home" --workspace "$dir/acme-web" ;;
    # `agents hide|unhide` only edit the (demo) config; listing scans.
    agents) case ${2:-} in
        hide | unhide) exec "$cli" "$@" ;;
        *) exec "$cli" "$@" --home "$dir/home" --workspace "$dir/acme-web" ;;
    esac ;;
    *) exec "$cli" "$@" ;;
esac
