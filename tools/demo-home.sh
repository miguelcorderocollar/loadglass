#!/usr/bin/env sh
# Build a realistic, entirely synthetic demo machine for screenshots, talks,
# and trying the tool without exposing a real home directory.
#
#   sh tools/demo-home.sh [DIR]      # default: ${TMPDIR:-/tmp}/skills-mcp-demo
#
# DIR/home and DIR/acme-web (a project) are recreated from scratch. Every value is fake;
# the "secrets" exist only to show that the scanner redacts them.
set -eu

dir=${1:-${TMPDIR:-/tmp}/skills-mcp-demo}
case $dir in
    /*) ;;
    *) dir=$(pwd)/$dir ;;
esac
case $dir in
    / | "$HOME" | "$HOME"/) echo "demo-home: refusing to use $dir" >&2; exit 2 ;;
esac
home=$dir/home
ws=$dir/acme-web
rm -rf "$home" "$ws" "$dir/workspace"
mkdir -p "$home" "$ws"

# skill DIR NAME DESCRIPTION [BODY]
skill() {
    mkdir -p "$1"
    {
        printf -- '---\nname: %s\ndescription: %s\n---\n\n' "$2" "$3"
        printf '# %s\n\n%s\n' "$2" "${4:-Follow the steps below and keep the output short.}"
    } > "$1/SKILL.md"
}

# --- skills CLI (`npx skills add -g`): shared ~/.agents root + lockfile -----
skill "$home/.agents/skills/frontend-design" frontend-design \
    "Build distinctive, production-grade web interfaces with strong typography and motion." \
    "Pick a bold aesthetic direction, then implement it with care for spacing, type, and motion."
skill "$home/.agents/skills/pdf-tools" pdf-tools \
    "Read, merge, split, and fill PDF files from the command line."
skill "$home/.agents/skills/sql-review" sql-review \
    "Review SQL migrations for locking, missing indexes, and unsafe defaults."
cat > "$home/.agents/.skill-lock.json" <<'JSON'
{"version":3,"skills":{
  "frontend-design":{"source":"acme/agent-skills","sourceType":"github","sourceUrl":"https://github.com/acme/agent-skills.git","ref":"main","commit":"4f2a9c1e7b3d","skillPath":"skills/frontend-design/SKILL.md","skillFolderHash":"0","installedAt":"2026-11-02T09:00:00Z","updatedAt":"2026-11-20T09:00:00Z"},
  "pdf-tools":{"source":"acme/agent-skills","sourceType":"github","sourceUrl":"https://github.com/acme/agent-skills.git","ref":"main","commit":"4f2a9c1e7b3d","skillPath":"skills/pdf-tools/SKILL.md","skillFolderHash":"0","installedAt":"2026-11-02T09:00:00Z","updatedAt":"2026-11-02T09:00:00Z"},
  "sql-review":{"source":"dbtools/skills","sourceType":"github","sourceUrl":"https://github.com/dbtools/skills.git","ref":"v2","commit":"9e8d7c6b5a4f","skillPath":"sql-review/SKILL.md","skillFolderHash":"0","installedAt":"2026-10-11T09:00:00Z","updatedAt":"2026-10-11T09:00:00Z"}}}
JSON

# --- Claude Code ------------------------------------------------------------
mkdir -p "$home/.claude/skills"
# Linked into Claude by the skills CLI (one file, two mounts).
ln -s "$home/.agents/skills/frontend-design" "$home/.claude/skills/frontend-design"
# Hand-made skills, one of them a drifted copy of a skills-CLI skill.
skill "$home/.claude/skills/release-notes" release-notes \
    "Draft release notes from merged pull requests, grouped by user impact."
skill "$home/.claude/skills/pdf-tools" pdf-tools \
    "Read, merge, split, and fill PDF files from the command line." \
    "Local edit: also handles scanned PDFs with OCR."
skill "$home/.claude/skills/old-helper" old-helper \
    "Legacy helper kept around but denied in settings."

# Plugins: one enabled, one disabled, one stale cache entry nothing loads.
plugin() { # MARKET NAME VERSION DESCRIPTION
    root=$home/.claude/plugins/cache/$1/$2/$3
    mkdir -p "$root/.claude-plugin"
    printf '{"name":"%s","version":"%s","description":"%s"}\n' "$2" "$3" "$4" \
        > "$root/.claude-plugin/plugin.json"
}
plugin acme-plugins design-kit 1.2.0 "Design handoff and brand voice skills"
skill "$home/.claude/plugins/cache/acme-plugins/design-kit/1.2.0/skills/figma-handoff" figma-handoff \
    "Turn a Figma frame into implementation notes and component tasks."
skill "$home/.claude/plugins/cache/acme-plugins/design-kit/1.2.0/skills/brand-voice" brand-voice \
    "Rewrite copy in the product's brand voice."
plugin acme-plugins legacy-lint 0.9.0 "Old lint rules, disabled"
skill "$home/.claude/plugins/cache/acme-plugins/legacy-lint/0.9.0/skills/lint-rules" lint-rules \
    "Apply the old house lint rules."
plugin acme-plugins scratchpad 0.1.0 "Uninstalled long ago; only the cache remains"
skill "$home/.claude/plugins/cache/acme-plugins/scratchpad/0.1.0/skills/scratch" scratch \
    "Leftover skill from an uninstalled plugin."
cat > "$home/.claude/plugins/installed_plugins.json" <<JSON
{"version":2,"plugins":{
  "design-kit@acme-plugins":[{"scope":"user","installPath":"$home/.claude/plugins/cache/acme-plugins/design-kit/1.2.0","version":"1.2.0"}],
  "legacy-lint@acme-plugins":[{"scope":"user","installPath":"$home/.claude/plugins/cache/acme-plugins/legacy-lint/0.9.0","version":"0.9.0"}]}}
JSON
mkdir -p "$home/.claude/plugins/marketplaces/acme-plugins"
printf '{"name":"acme-plugins"}\n' > "$home/.claude/plugins/marketplaces/acme-plugins/marketplace.json"
cat > "$home/.claude/settings.json" <<'JSON'
{
  "enabledPlugins": {"design-kit@acme-plugins": true, "legacy-lint@acme-plugins": false},
  "permissions": {"deny": ["Skill(old-helper)"]}
}
JSON
cat > "$home/.claude.json" <<'JSON'
{"mcpServers":{
  "github":{"type":"http","url":"https://api.githubcopilot.example/mcp/","headers":{"Authorization":"Bearer ghp_demoTOKEN-REDACT-ME"}},
  "filesystem":{"type":"stdio","command":"npx","args":["-y","@modelcontextprotocol/server-filesystem","~/projects"]}}}
JSON

# --- Codex ------------------------------------------------------------------
skill "$home/.codex/skills/.system/skill-creator" skill-creator \
    "Guide for creating effective skills (ships with Codex)."
skill "$home/.codex/skills/release-notes" release-notes \
    "Draft release notes from merged pull requests, grouped by user impact."
cat > "$home/.codex/config.toml" <<'TOML'
[mcp_servers.linear]
url = "https://mcp.linear.example/sse"

[mcp_servers.postgres]
command = "postgres-mcp"
args = ["--read-only"]
env = { DATABASE_URL = "postgres://demo:hunter2-REDACT-ME@localhost/app" }

[[skills.config]]
name = "pdf-tools"
enabled = false
TOML

# --- Cursor, OpenCode, Gemini CLI --------------------------------------------
mkdir -p "$home/.cursor" "$home/.config/opencode" "$home/.gemini"
cat > "$home/.cursor/mcp.json" <<'JSON'
{"mcpServers":{"sentry":{"url":"https://mcp.sentry.example/mcp","headers":{"Authorization":"Bearer sntrys_demo-REDACT-ME"}}}}
JSON
cat > "$home/.config/opencode/opencode.json" <<'JSON'
{"mcp":{"context7":{"type":"remote","url":"https://mcp.context7.example/mcp","enabled":true},
        "playwright":{"type":"local","command":["npx","@playwright/mcp@latest"],"enabled":false}}}
JSON
cat > "$home/.gemini/settings.json" <<'JSON'
{"mcpServers":{"docs-search":{"httpUrl":"https://docs-search.example/mcp"}}}
JSON
skill "$home/.gemini/skills/sql-review" sql-review \
    "Review SQL migrations for locking, missing indexes, and unsafe defaults." \
    "Gemini copy pinned to the v1 checklist."

# --- A project workspace: overrides and project servers ---------------------
skill "$ws/.claude/skills/release-notes" release-notes \
    "Draft release notes for this repo using its CHANGELOG conventions."
skill "$ws/.agents/skills/api-conventions" api-conventions \
    "This project's REST naming, pagination, and error-shape conventions."
cat > "$ws/.mcp.json" <<'JSON'
{"mcpServers":{"staging-db":{"type":"stdio","command":"db-mcp","args":["--env","staging"],"env":{"DB_PASSWORD":"demo-REDACT-ME"}}}}
JSON

printf '%s\n' "$dir"
