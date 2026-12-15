#!/usr/bin/env sh
# Build a realistic, entirely synthetic demo machine for screenshots, talks,
# and trying the tool without exposing a real home directory.
#
#   sh tools/demo-home.sh [DIR]      # default: ${TMPDIR:-/tmp}/skills-mcp-demo
#
# DIR/home and DIR/acme-web (a project) are recreated from scratch. The skills,
# MCP servers, and plugins are real, popular ones (sources: docs/demo-data.md),
# but every value is fake: SKILL.md bodies are short stand-ins, commits and
# hashes are made up, and the "secrets" (all containing DEMO) exist only to
# show that the scanner redacts them.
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
        printf '# %s\n\n%s\n' "$2" "${4:-Demo stand-in. The real skill lives in its source repository.}"
    } > "$1/SKILL.md"
}

# Same SKILL.md text in several places, so identical copies stay identical.
d_find="Helps users discover and install agent skills when they ask \"how do I do X\" or \"find a skill for X\"."
d_frontend="Guidance for distinctive, intentional visual design when building new UI or reshaping an existing one."
d_grill="A relentless interview to sharpen a plan or design."
d_tdd="Test-driven development. Use when the user wants to build features or fix bugs test-first."
d_emil="Emil Kowalski's design-engineering philosophy for UI polish, component design, and animation decisions."
d_webdesign="Review UI code for Web Interface Guidelines compliance."
d_react="React and Next.js performance optimization guidelines from Vercel Engineering."
d_pdf="Use this skill whenever the user wants to do anything with PDF files."
d_supabase="Postgres best practices maintained by Supabase, for Postgres running anywhere."
d_poteto="poteto's agent style for concise, detailed responses, deliberate subagents, and verified work."
d_interrogate="Adversarial, multi-model review that tries to break a change or design before it ships."

# --- skills CLI (`npx skills add -g`): shared ~/.agents root + lockfile -----
skill "$home/.agents/skills/find-skills" find-skills "$d_find"
skill "$home/.agents/skills/frontend-design" frontend-design "$d_frontend" \
    "Pick a bold aesthetic direction, then commit to it in type, color, and motion."
skill "$home/.agents/skills/grill-me" grill-me "$d_grill" \
    "Interview the user one question at a time until the plan has no open branches."
skill "$home/.agents/skills/tdd" tdd "$d_tdd" "Red, green, refactor: one failing test at a time."
skill "$home/.agents/skills/emil-design-eng" emil-design-eng "$d_emil"
skill "$home/.agents/skills/web-design-guidelines" web-design-guidelines "$d_webdesign"
skill "$home/.agents/skills/vercel-react-best-practices" vercel-react-best-practices "$d_react"
lock() { # NAME SOURCE SKILLPATH COMMIT INSTALLED UPDATED
    printf '  "%s":{"source":"%s","sourceType":"github","sourceUrl":"https://github.com/%s.git","ref":"main","commit":"%s","skillPath":"%s","skillFolderHash":"0","installedAt":"%s","updatedAt":"%s"}' \
        "$1" "$2" "$2" "$4" "$3" "$5" "$6"
}
{
    printf '{"version":3,"skills":{\n'
    lock find-skills vercel-labs/skills skills/find-skills/SKILL.md 3e1f0a9c2b7d 2026-09-14T09:00:00Z 2026-11-20T09:00:00Z; printf ',\n'
    lock frontend-design anthropics/skills skills/frontend-design/SKILL.md 8c4d2e1f9a6b 2026-09-14T09:05:00Z 2026-11-20T09:00:00Z; printf ',\n'
    lock grill-me mattpocock/skills skills/productivity/grill-me/SKILL.md 49dd158d0c3e 2026-10-02T18:30:00Z 2026-11-28T08:15:00Z; printf ',\n'
    lock tdd mattpocock/skills skills/engineering/tdd/SKILL.md 49dd158d0c3e 2026-10-02T18:30:00Z 2026-11-28T08:15:00Z; printf ',\n'
    lock emil-design-eng emilkowalski/skills skills/emil-design-eng/SKILL.md 5b7e3a2d1c0f 2026-11-05T21:10:00Z 2026-11-05T21:10:00Z; printf ',\n'
    lock web-design-guidelines vercel-labs/agent-skills skills/web-design-guidelines/SKILL.md a17c9e4b2d05 2026-08-21T10:00:00Z 2026-10-30T10:00:00Z; printf ',\n'
    lock vercel-react-best-practices vercel-labs/agent-skills skills/react-best-practices/SKILL.md a17c9e4b2d05 2026-08-21T10:00:00Z 2026-10-30T10:00:00Z
    printf '}}\n'
} > "$home/.agents/.skill-lock.json"

# --- Claude Code ------------------------------------------------------------
mkdir -p "$home/.claude/skills"
# Linked into Claude by the skills CLI (one file, two mounts).
ln -s "$home/.agents/skills/frontend-design" "$home/.claude/skills/frontend-design"
# A hand-made copy of a skills-CLI skill that has since drifted.
skill "$home/.claude/skills/grill-me" grill-me "$d_grill" \
    "Local edit: also write each answer into PLAN.md as we go."
# Downloaded by hand from anthropics/skills (also copied into Codex below).
skill "$home/.claude/skills/pdf" pdf "$d_pdf" "Extract text and tables, merge, split, rotate, and fill forms."
# Kept on disk but denied in settings: the Playwright MCP server covers it.
skill "$home/.claude/skills/webapp-testing" webapp-testing \
    "Toolkit for interacting with and testing local web applications using Playwright."
# A fuller folder for the skill reader: scripts, references, an image, and a
# (fake) token the reader masks until clicked.
wt=$home/.claude/skills/webapp-testing
mkdir -p "$wt/scripts" "$wt/reference" "$wt/assets"
cat > "$wt/SKILL.md" <<'MD'
---
name: webapp-testing
description: Toolkit for interacting with and testing local web applications using Playwright.
version: 1.2.0
---

# Web application testing

Test local web apps with **Playwright** scripts. Start the server first,
then drive the page. See [the server helper](scripts/with_server.py) and
[selector tips](reference/selectors.md).

## Steps

1. Run `scripts/with_server.py --help` to see the options.
2. Write a script that opens the page and waits for `networkidle`.
3. Take a screenshot and check the console for errors.

- [x] Server helper
- [ ] Visual diffs

> Never test against production. Use a local or staging server.

```sh
PLAYWRIGHT_TOKEN=ghp_DEMO1234567890abcdefDEMO1234567890ab python3 scripts/with_server.py \
    --server "npm run dev" --port 5173 -- python3 scripts/check_page.py
```

| Option | What it does |
| --- | --- |
| `--server` | The command that starts the app |
| `--port` | Where to wait for it |

More on Playwright: <https://playwright.dev/python/>.
MD
cat > "$wt/scripts/with_server.py" <<'PY'
#!/usr/bin/env python3
"""Start a server, wait for its port, run a command, then stop the server."""
import argparse
import socket
import subprocess
import sys
import time


def wait_for(port: int, timeout: float = 30.0) -> None:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        with socket.socket() as sock:
            if sock.connect_ex(("127.0.0.1", port)) == 0:
                return
        time.sleep(0.25)
    raise TimeoutError(f"nothing listening on {port} after {timeout:.0f}s")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--server", required=True)
    parser.add_argument("--port", type=int, default=5173)
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    server = subprocess.Popen(args.server, shell=True)
    try:
        wait_for(args.port)
        return subprocess.call(args.command[1:])
    finally:
        server.terminate()


if __name__ == "__main__":
    sys.exit(main())
PY
cat > "$wt/scripts/check_page.py" <<'PY'
from playwright.sync_api import sync_playwright

with sync_playwright() as p:
    page = p.chromium.launch().new_page()
    page.goto("http://localhost:5173")
    page.wait_for_load_state("networkidle")
    page.screenshot(path="page.png", full_page=True)
PY
cat > "$wt/reference/selectors.md" <<'MD'
# Selector tips

Prefer roles and text over CSS: `page.get_by_role("button", name="Save")`.
Back to [the skill](../SKILL.md).
MD
cp "$(dirname "$0")/../site/assets/icon-192.png" "$wt/assets/screenshot.png" 2>/dev/null || true

# Plugins: two enabled, one disabled, one stale cache entry nothing loads.
plugin() { # MARKET NAME VERSION DESCRIPTION AUTHOR
    root=$home/.claude/plugins/cache/$1/$2/$3
    mkdir -p "$root/.claude-plugin"
    printf '{"name":"%s","version":"%s","description":"%s","author":{"name":"%s"}}\n' "$2" "$3" "$4" "$5" \
        > "$root/.claude-plugin/plugin.json"
}
cache=$home/.claude/plugins/cache
plugin claude-plugins-official superpowers 7.0.2 \
    "Core skills library for Claude Code: TDD, debugging, collaboration patterns, and proven techniques" "Jesse Vincent"
skill "$cache/claude-plugins-official/superpowers/7.0.2/skills/brainstorming" brainstorming \
    "You MUST use this before any creative work: creating features, building components, or planning anything new."
skill "$cache/claude-plugins-official/superpowers/7.0.2/skills/systematic-debugging" systematic-debugging \
    "Use when encountering any bug, test failure, or unexpected behavior, before proposing fixes."
skill "$cache/claude-plugins-official/superpowers/7.0.2/skills/writing-plans" writing-plans \
    "Use when you have a spec or requirements for a multi-step task, before touching code."
# xAI's bridge to the Grok Build CLI: commands and an agent, no skills.
plugin xai-grok-build grok-build 0.2.1 \
    "Grok Build <-> Claude Code bridge for review, critique, and delegation." "xAI"
mkdir -p "$cache/xai-grok-build/grok-build/0.2.1/commands" "$cache/xai-grok-build/grok-build/0.2.1/agents"
printf -- '---\ndescription: Ask Grok Build to review the current diff\n---\n' \
    > "$cache/xai-grok-build/grok-build/0.2.1/commands/review.md"
printf -- '---\nname: grok-delegate\ndescription: Hand a task to the Grok Build CLI\n---\n' \
    > "$cache/xai-grok-build/grok-build/0.2.1/agents/grok-delegate.md"
# pstack from Cursor's marketplace: tried in Claude, now turned off here.
plugin cursor-plugins pstack 0.15.51 \
    "if you want to go fast, go deep first. rigorous agent workflows you can parallelize with confidence." "Lauren Tan"
skill "$cache/cursor-plugins/pstack/0.15.51/skills/poteto-mode" poteto-mode "$d_poteto"
skill "$cache/cursor-plugins/pstack/0.15.51/skills/interrogate" interrogate "$d_interrogate"
# Uninstalled long ago; only the cache remains.
plugin claude-plugins-official code-review 1.0.1 \
    "Automated code review for pull requests using multiple specialized agents with confidence-based scoring" "Anthropic"
mkdir -p "$cache/claude-plugins-official/code-review/1.0.1/commands"
printf -- '---\ndescription: Code review a pull request\n---\n' \
    > "$cache/claude-plugins-official/code-review/1.0.1/commands/code-review.md"
cat > "$home/.claude/plugins/installed_plugins.json" <<JSON
{"version":2,"plugins":{
  "superpowers@claude-plugins-official":[{"scope":"user","installPath":"$cache/claude-plugins-official/superpowers/7.0.2","version":"7.0.2"}],
  "grok-build@xai-grok-build":[{"scope":"user","installPath":"$cache/xai-grok-build/grok-build/0.2.1","version":"0.2.1"}],
  "pstack@cursor-plugins":[{"scope":"user","installPath":"$cache/cursor-plugins/pstack/0.15.51","version":"0.15.51"}]}}
JSON
for market in claude-plugins-official xai-grok-build cursor-plugins; do
    mkdir -p "$home/.claude/plugins/marketplaces/$market"
    printf '{"name":"%s"}\n' "$market" > "$home/.claude/plugins/marketplaces/$market/marketplace.json"
done
cat > "$home/.claude/settings.json" <<'JSON'
{
  "enabledPlugins": {
    "superpowers@claude-plugins-official": true,
    "grok-build@xai-grok-build": true,
    "pstack@cursor-plugins": false
  },
  "permissions": {"deny": ["Skill(webapp-testing)"]}
}
JSON
cat > "$home/.claude.json" <<'JSON'
{"mcpServers":{
  "github":{"type":"http","url":"https://api.githubcopilot.com/mcp/","headers":{"Authorization":"Bearer ghp_DEMO0000000000000000000000000000REDACTME"}},
  "context7":{"type":"stdio","command":"npx","args":["-y","@upstash/context7-mcp"]},
  "playwright":{"type":"stdio","command":"npx","args":["@playwright/mcp@latest"]}}}
JSON

# --- Codex ------------------------------------------------------------------
# Codex reads ~/.agents/skills directly; these are its own skills.
skill "$home/.codex/skills/.system/skill-creator" skill-creator \
    "Guide for creating effective skills (ships with Codex)."
skill "$home/.codex/skills/.system/skill-installer" skill-installer \
    "Install Codex skills from a curated list or a GitHub repo (ships with Codex)."
skill "$home/.codex/skills/pdf" pdf "$d_pdf" "Extract text and tables, merge, split, rotate, and fill forms."
cat > "$home/.codex/config.toml" <<'TOML'
[mcp_servers.linear]
url = "https://mcp.linear.app/mcp"

[mcp_servers.supabase]
command = "npx"
args = ["-y", "@supabase/mcp-server-supabase@latest", "--read-only", "--project-ref=acmewebdemo"]
env = { SUPABASE_ACCESS_TOKEN = "sbp_DEMO0000000000000000000000REDACTME" }

[[skills.config]]
name = "pdf"
enabled = false

[plugins."linear@openai-curated"]
enabled = true
TOML
# Linear from Codex's curated marketplace: `codex plugin remove` uninstalls
# it, but turning it off is only possible in /plugins or config.toml.
linear=$home/.codex/plugins/cache/openai-curated/linear/5e0b7d21
mkdir -p "$linear/.codex-plugin"
printf '{"name":"linear","version":"1.4.0","description":"Find, create, and update Linear issues and projects from Codex.","author":{"name":"Linear"}}\n' \
    > "$linear/.codex-plugin/plugin.json"
skill "$linear/skills/linear-triage" linear-triage "Triage new Linear issues: label, prioritize, and assign."
printf '{"mcpServers":{"linear":{"url":"https://mcp.linear.app/mcp"}}}\n' > "$linear/.mcp.json"

# --- Cursor: pstack installed as a Cursor plugin, plus a hand-made skill ----
pstack=$home/.cursor/plugins/pstack
mkdir -p "$pstack/.cursor-plugin"
cat > "$pstack/.cursor-plugin/plugin.json" <<'JSON'
{"name":"pstack","displayName":"pstack","version":"0.15.51","description":"if you want to go fast, go deep first. pstack helps you write less, but higher quality code.","author":{"name":"Lauren Tan"},"homepage":"https://github.com/cursor/plugins/tree/main/pstack","skills":"./skills/"}
JSON
skill "$pstack/skills/poteto-mode" poteto-mode "$d_poteto"
skill "$pstack/skills/interrogate" interrogate "$d_interrogate"
skill "$pstack/skills/unslop" unslop "Cut AI tells from any writing."
# Figma from Cursor's marketplace: Cursor keeps it in a cache folder and
# offers no command to remove it (only Settings → Plugins).
figma=$home/.cursor/plugins/cache/cursor-public/figma/3c1f0a9e
mkdir -p "$figma/.cursor-plugin"
cat > "$figma/.cursor-plugin/plugin.json" <<'JSON'
{"name":"figma","displayName":"Figma","version":"2.1.0","description":"Bring Figma designs into code: implement designs, generate libraries, and keep design systems in sync.","author":{"name":"Figma"},"repository":"https://github.com/figma/mcp-server-guide","skills":"./skills/"}
JSON
for s in figma-use figma-implement-design figma-generate-library figma-generate-design \
    figma-create-new-file figma-create-design-system-rules figma-code-connect; do
    skill "$figma/skills/$s" "$s" "Figma workflow: $(printf '%s' "${s#figma-}" | tr '-' ' ')."
done
printf '{"mcpServers":{"figma":{"url":"https://mcp.figma.com/mcp"}}}\n' > "$figma/.mcp.json"
skill "$home/.cursor/skills/review-animations" review-animations \
    "Reviews animation and motion code against a high craft bar derived from Emil Kowalski's design engineering philosophy."
cat > "$home/.cursor/mcp.json" <<'JSON'
{"mcpServers":{
  "sentry":{"url":"https://mcp.sentry.dev/mcp"},
  "figma-desktop":{"url":"http://127.0.0.1:3845/mcp"}}}
JSON

# --- OpenCode, Gemini CLI, Grok Build, VS Code ------------------------------
mkdir -p "$home/.config/opencode" "$home/.gemini" "$home/.grok/skills" "$home/.config/Code/User"
cat > "$home/.config/opencode/opencode.json" <<'JSON'
{"$schema":"https://opencode.ai/config.json",
 "mcp":{"context7":{"type":"remote","url":"https://mcp.context7.com/mcp","enabled":true},
        "playwright":{"type":"local","command":["npx","@playwright/mcp@latest"],"enabled":false}}}
JSON
cat > "$home/.gemini/settings.json" <<'JSON'
{"mcpServers":{"chrome-devtools":{"command":"npx","args":["-y","chrome-devtools-mcp@latest"]}}}
JSON
# A Gemini copy pinned before the last upstream update.
skill "$home/.gemini/skills/vercel-react-best-practices" vercel-react-best-practices "$d_react" \
    "Gemini copy pinned to the October rule set."
# Linked into Grok Build by the skills CLI (`npx skills add -a grok`).
ln -s "$home/.agents/skills/find-skills" "$home/.grok/skills/find-skills"
cat > "$home/.grok/config.toml" <<'TOML'
[mcp_servers.vercel]
url = "https://mcp.vercel.com"
TOML
cat > "$home/.config/Code/User/mcp.json" <<'JSON'
{"servers":{
  "figma":{"type":"http","url":"https://mcp.figma.com/mcp"},
  "notion":{"type":"http","url":"https://mcp.notion.com/mcp"}}}
JSON

# --- A project workspace: overrides, a project lockfile, project servers -----
skill "$ws/.claude/skills/pdf" pdf \
    "Fill and validate acme-web's invoice PDF templates." \
    "Project override: use templates/invoices and the brand fonts."
# `npx skills add supabase/agent-skills` in the project: .agents + skills-lock.json.
skill "$ws/.agents/skills/supabase-postgres-best-practices" supabase-postgres-best-practices "$d_supabase"
skill_hash() { # computedHash of a folder holding only SKILL.md (skills CLI v2)
    f=$1/SKILL.md
    { printf 'SKILL.md\000%s\000' "$(wc -c < "$f" | tr -d ' ')"; cat "$f"; } |
        { if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi; } | cut -d' ' -f1
}
cat > "$ws/skills-lock.json" <<JSON
{"version":2,"skills":{
  "supabase-postgres-best-practices":{"source":"supabase/agent-skills","sourceType":"github","sourceUrl":"https://github.com/supabase/agent-skills.git","ref":"main","commit":"d41f7c2a9e10","skillPath":"skills/supabase-postgres-best-practices/SKILL.md","computedHash":"$(skill_hash "$ws/.agents/skills/supabase-postgres-best-practices")"}}}
JSON
cat > "$ws/.mcp.json" <<'JSON'
{"mcpServers":{
  "stripe":{"type":"stdio","command":"npx","args":["-y","@stripe/mcp","--tools=all"],"env":{"STRIPE_SECRET_KEY":"sk_test_DEMO000000000000000000REDACTME"}},
  "cloudflare-docs":{"type":"http","url":"https://docs.mcp.cloudflare.com/mcp"}}}
JSON

printf '%s\n' "$dir"
