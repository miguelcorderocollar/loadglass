# Demo machine data

`tools/demo-home.sh` builds the synthetic machine behind `tools/demo.sh`, the
screenshots, and the promo site's panel (`tools/site-demo-data.sh` →
`site/demo-data.js`). It is stocked with real, popular skills, MCP servers, and
plugins, so the demo looks like a real setup. Every value is still fake:

- Names, one-line descriptions (quoted or shortened from each skill's
  `description:` frontmatter), install commands, MCP endpoints, package names,
  and env var names are real.
- `SKILL.md` bodies are one-line stand-ins, not copies of the real skills.
- Commits, lockfile hashes, and timestamps are made up. The project-lock
  `computedHash` is computed from the stand-in file, so it matches.
- Every secret contains `DEMO` and `REDACTME` (`ghp_DEMO…`, `sbp_DEMO…`,
  `sk_test_DEMO…`). Remote servers that use OAuth (Linear, Sentry, Notion,
  Figma, Vercel, Cloudflare) carry no secret, as in a real config.

Research snapshot: 2026-12-07. Star counts are rounded GitHub stargazer
counts on that date.

## Skills

| Skill | Source | What it is | Where it lives in the demo | Scenario it carries |
| --- | --- | --- | --- | --- |
| find-skills | [vercel-labs/skills](https://github.com/vercel-labs/skills) (43k★) | Finds and installs skills; the most-installed skill on [skills.sh](https://skills.sh) | `~/.agents` (skills CLI), symlinked into `~/.grok/skills` | Shared root + lockfile; one file read by several clients |
| frontend-design | [anthropics/skills](https://github.com/anthropics/skills) (205k★) | Anthropic's design-direction skill | `~/.agents`, symlinked into `~/.claude/skills` | Symlinked skill (`×2`), global lockfile provenance |
| grill-me | [mattpocock/skills](https://github.com/mattpocock/skills) (342k★) | Relentless interview to sharpen a plan | `~/.agents` + a hand-edited copy in `~/.claude/skills` | Drifted copy (`2 copies (differ)`), shadowing |
| tdd | [mattpocock/skills](https://github.com/mattpocock/skills) | Red-green-refactor test-first loop | `~/.agents` | Shared root |
| emil-design-eng | [emilkowalski/skills](https://github.com/emilkowalski/skills) (63k★) | Emil Kowalski's design-engineering and animation philosophy | `~/.agents` | Shared root, skills-CLI ownership in the inspector |
| review-animations | [emilkowalski/skills](https://github.com/emilkowalski/skills) | Reviews motion code against Emil's craft bar | `~/.cursor/skills` | Cursor-only hand-made skill |
| web-design-guidelines | [vercel-labs/agent-skills](https://github.com/vercel-labs/agent-skills) (36k★) | Reviews UI code against Vercel's Web Interface Guidelines | `~/.agents` | Shared root |
| vercel-react-best-practices | [vercel-labs/agent-skills](https://github.com/vercel-labs/agent-skills) | React/Next.js performance rules from Vercel | `~/.agents` + pinned copy in `~/.gemini/skills` | Drifted Gemini CLI copy |
| pdf | [anthropics/skills](https://github.com/anthropics/skills) | Anthropic's PDF skill | Hand copies in `~/.claude/skills` and `~/.codex/skills`, project override in `acme-web/.claude/skills` | Workspace overrides global (3 copies); Codex copy disabled in `config.toml` |
| webapp-testing | [anthropics/skills](https://github.com/anthropics/skills) | Playwright toolkit for testing local web apps | `~/.claude/skills` | Denied in `~/.claude/settings.json` (`Skill(webapp-testing)`) |
| supabase-postgres-best-practices | [supabase/agent-skills](https://github.com/supabase/agent-skills) (3k★) | Supabase's Postgres rules | `acme-web/.agents/skills` + `acme-web/skills-lock.json` | Project install with a v2 project lockfile (hash `match`) |
| skill-creator, skill-installer | [openai/codex](https://github.com/openai/codex/tree/main/codex-rs/skills/src/assets/samples) | Skills that ship inside Codex | `~/.codex/skills/.system` | Built into a client |
| brainstorming, systematic-debugging, writing-plans | [obra/superpowers](https://github.com/obra/superpowers) (334k★) | Jesse Vincent's skills framework, via the official marketplace | Claude plugin `superpowers@claude-plugins-official` | Plugin-provided skills, enabled plugin |
| poteto-mode, interrogate, unslop | [cursor/plugins → pstack](https://github.com/cursor/plugins/tree/main/pstack) (22k★ repo) | Lauren Tan's ("poteto") workflow skills from Cursor's official plugins repo | Cursor plugin `~/.cursor/plugins/pstack` (3 skills); Claude plugin `pstack@cursor-plugins` (2 skills) | Same plugin in two harnesses; disabled in Claude |

The real pstack ships about 60 skills and superpowers about 14; the demo keeps a
few of each so the list stays readable.

## MCP servers

| Server | Client (config) | Install form in the demo | Source |
| --- | --- | --- | --- |
| github | Claude Code (`~/.claude.json`) | HTTP `https://api.githubcopilot.com/mcp/`, `Authorization: Bearer ghp_DEMO…` (**literal secret**) | [github/github-mcp-server](https://github.com/github/github-mcp-server) |
| context7 | Claude Code; OpenCode | `npx -y @upstash/context7-mcp`; remote `https://mcp.context7.com/mcp` | [upstash/context7](https://github.com/upstash/context7) |
| playwright | Claude Code; OpenCode (disabled) | `npx @playwright/mcp@latest` | [microsoft/playwright-mcp](https://github.com/microsoft/playwright-mcp) |
| linear | Codex (`config.toml`) | HTTP `https://mcp.linear.app/mcp` (OAuth) | [Linear MCP docs](https://linear.app/docs/mcp) |
| supabase | Codex | `npx -y @supabase/mcp-server-supabase@latest --read-only --project-ref=…`, env `SUPABASE_ACCESS_TOKEN` (**literal secret**) | [supabase-community/supabase-mcp](https://github.com/supabase-community/supabase-mcp) |
| sentry | Cursor (`~/.cursor/mcp.json`) | HTTP `https://mcp.sentry.dev/mcp` (OAuth) | [getsentry/sentry-mcp](https://github.com/getsentry/sentry-mcp) |
| figma-desktop | Cursor | HTTP `http://127.0.0.1:3845/mcp` (Figma desktop app) | [Figma MCP server docs](https://developers.figma.com/docs/figma-mcp-server/) |
| figma | VS Code (`Code/User/mcp.json`) | HTTP `https://mcp.figma.com/mcp` (remote) | [Figma MCP server docs](https://developers.figma.com/docs/figma-mcp-server/) |
| notion | VS Code | HTTP `https://mcp.notion.com/mcp` (OAuth) | [makenotion/notion-mcp-server](https://github.com/makenotion/notion-mcp-server) |
| chrome-devtools | Gemini CLI (`~/.gemini/settings.json`) | `npx -y chrome-devtools-mcp@latest` | [ChromeDevTools/chrome-devtools-mcp](https://github.com/ChromeDevTools/chrome-devtools-mcp) |
| vercel | Grok Build (`~/.grok/config.toml`) | HTTP `https://mcp.vercel.com` (OAuth) | [Vercel MCP docs](https://vercel.com/docs/agent-resources/vercel-mcp) |
| stripe | Project `acme-web/.mcp.json` | `npx -y @stripe/mcp --tools=all`, env `STRIPE_SECRET_KEY` (**literal secret**) | [stripe/ai](https://github.com/stripe/ai) |
| cloudflare-docs | Project `acme-web/.mcp.json` | HTTP `https://docs.mcp.cloudflare.com/mcp` | [cloudflare/mcp-server-cloudflare](https://github.com/cloudflare/mcp-server-cloudflare) |

The project `.mcp.json` is read by both Claude Code and Copilot, so the scan
lists 17 MCP entries for 13 servers.

## Plugins

| Plugin | Client | State | Source | Scenario |
| --- | --- | --- | --- | --- |
| superpowers 7.0.2 | Claude Code, `claude-plugins-official` | Enabled | [obra/superpowers](https://github.com/obra/superpowers), listed in [anthropics/claude-plugins-official](https://github.com/anthropics/claude-plugins-official) | Plugin that bundles skills |
| grok-build 0.2.1 | Claude Code, `xai-grok-build` | Enabled | [xai-org/grok-build-plugin-cc](https://github.com/xai-org/grok-build-plugin-cc) | Plugin with commands and agents but no skills |
| pstack 0.15.51 | Claude Code, `cursor-plugins` | Disabled in `enabledPlugins` | [cursor/plugins](https://github.com/cursor/plugins/tree/main/pstack) | Disabled plugin; its skills show as disabled |
| pstack 0.15.51 | Cursor, `~/.cursor/plugins` | Installed | [cursor/plugins](https://github.com/cursor/plugins/tree/main/pstack) | Same plugin in another harness |
| figma | Cursor marketplace cache, `cursor-public` | Installed (7 skills, 1 MCP server) | Figma's plugin from Cursor's public marketplace | A plugin Cursor can only remove or switch off in its own Settings, so Loadglass shows steps instead of buttons |
| linear | Codex, `openai-curated` | Enabled in `config.toml` | Linear's plugin from the [Codex plugin directory](https://developers.openai.com/codex/plugins) | A Codex plugin that `codex plugin remove` can uninstall but no command can switch off |
| code-review 1.0.1 | Claude Code cache only | Not installed | [anthropics/claude-plugins-official](https://github.com/anthropics/claude-plugins-official/tree/main/plugins/code-review) | Stale cache entry (`doctor` note) |

## Names resolved from the request

- **"Potato from Cursor"** is **pstack** by Lauren Tan, who goes by *poteto*
  (React core team, Cursor). It lives in Cursor's official plugin repo,
  [cursor/plugins/pstack](https://github.com/cursor/plugins/tree/main/pstack),
  and its main skill is `poteto-mode`.
- **"From SpaceX"** is read as **xAI**, which now ships under the SpaceX
  name: the `xai-org` GitHub org calls itself "SpaceXAI" (for example,
  [xai-org/grok-build](https://github.com/xai-org/grok-build) is "SpaceXAI's
  coding agent harness"). xAI publishes no standalone skills repo. Its
  agent-facing pieces are the Grok Build CLI, the
  [xai-org/plugin-marketplace](https://github.com/xai-org/plugin-marketplace)
  for Grok Build, and the Claude Code plugin
  [xai-org/grok-build-plugin-cc](https://github.com/xai-org/grok-build-plugin-cc).
  The demo uses Grok Build as a client (a skills-CLI link and the Vercel MCP
  server) and the `grok-build` plugin in Claude Code.

## Popularity signals used

- GitHub stars, read from the GitHub API on the snapshot date.
- The skills.sh install leaderboard, as reported by third-party trackers:
  find-skills, frontend-design, and Matt Pocock's skills (grill-me and others)
  lead it ([Skillselion leaderboard](https://skillselion.com/leaderboard),
  [DEV analysis](https://dev.to/skillselion/the-entire-claude-code-skills-top-10-belongs-to-three-authors-anthropic-holds-one-slot-27jc)).
- Presence in the official Claude Code marketplace
  ([anthropics/claude-plugins-official](https://github.com/anthropics/claude-plugins-official)),
  which lists superpowers, mattpocock-skills, frontend-design, context7, github,
  linear, playwright, sentry, figma, notion, supabase, stripe, vercel, expo,
  cloudflare, and the Chrome DevTools MCP server.
