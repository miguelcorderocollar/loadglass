# Public readiness audit

Read-only audit of `miguelcorderocollar/loadglass` before the repository goes
public after the 0.1.0 release. Nothing in git history, repository settings,
releases or visibility was changed.

- **Date:** 2026-12-09
- **Base:** `origin/main` at `ace2fd8`
- **Scope:** every ref in the local clone (`git log --all -p`: 562 commits,
  87 local branches, 31 remote branches, archive and checkpoint refs), the
  current tree, 58 issues, 29 pull requests and their comments, and the one
  published release (`v0.1.0-beta.1`).

## Verdict

**No history rewrite is needed.** The history and the current tree contain no
real secrets, no real home paths, no private hostnames and no screenshots of a
real machine. The one real leak is outside git history: the macOS binary
attached to the `v0.1.0-beta.1` release. Fix that, plus a few hygiene items,
before switching visibility.

| # | Severity | Finding | Action before going public |
| --- | --- | --- | --- |
| 1 | **High** | The `v0.1.0-beta.1` release zip contains a macOS binary with a local build path (macOS username and folder layout) embedded 122 times | Delete or replace that release asset |
| 2 | Medium | Personal Gmail address is the author email on 273 commits reachable from the remote | Miguel's choice: accept it, or rewrite authors (see options) |
| 3 | Medium | No `SECURITY.md` and no private vulnerability reporting | Add `SECURITY.md`, enable private vulnerability reporting |
| 4 | Low | 30 non-`main` remote branches, most of them squash-merged, all of which become public | Delete merged or abandoned branches |
| 5 | Low | Synthetic `DEMO` / `REDACTME` tokens look like real token formats and may trigger GitHub secret-scanning alerts | Expect them; close the alerts as "used in tests" |
| 6 | Low | 67 commits on `main` use the author name "Skills MCP Visualizer", the most recent on 2026-12-09 (`858a020`, from the macOS host) | Add a `.mailmap`, fix `user.name` on the macOS host |
| 7 | Info | `AGENTS.md` holds the owner's local install workflow | Optional cleanup |
| 8 | Info | `.codex/environments/environment.toml` is tracked | Optional removal |

## Method

`gitleaks` and `trufflehog` are not installed, so targeted greps over the
added lines of `git log --all -p` (about 487k lines) replaced them:

- Token shapes: `ghp_`, `gho_`, `ghs_`, `github_pat_`, `sk-ant-`, `sk-…`,
  `AKIA…`, `xox?-`, `AIza…`, `glpat-`, `npm_…`, `re_…`, PEM private keys,
  `Bearer …`, and `key/secret/token/password = "<16+ chars>"` assignments.
- High-entropy strings of 40+ mixed-case alphanumeric characters (only path
  hashes, a base64 PNG and Swift identifiers matched).
- Email addresses, `/home/<user>`, `/Users/<user>`, `C:\Users\<user>`, `~/dev`,
  agent worktree and scratch paths, `.local`, `.lan`, `.internal` and `.ts.net`
  hostnames, IPv4 addresses, tunnel and cloud hosts.
- Commit messages and author and co-author trailers.
- **Images:** all 68 PNG versions that ever existed outside icons and logos
  were extracted from history, OCR'd with `tesseract`, grepped, and sampled
  visually. Their PNG metadata was checked as well.
- Issues and PRs: titles, bodies and comments via `gh … --json`, the same
  patterns, plus every embedded image link.
- Release assets: the release zip was downloaded and searched with `strings`.

## 1. Commit history (all branches)

### Secrets

**None real.** Every token-shaped value is a deliberate fake:

| Pattern | Where | Why it is safe |
| --- | --- | --- |
| `ghp_DEMO…REDACTME`, `sbp_DEMO…`, `sk_test_DEMO…` | `tools/demo-home.sh`, `docs/demo-data.md`, `site/demo-data.js` | Documented demo convention: every fake secret contains `DEMO` and `REDACTME` |
| `ghp_demoTOKEN-REDACT-ME`, `sntrys_demo-REDACT-ME` | Redaction tests in `crates/` | Test fixtures for the redactor |
| `https://user:pw@github.com/acme/skills`, `https://token@github.com/a/b` | URL-credential redaction tests | Fake owner and repository names |
| `password@example.test`, `s@mcp.example.test` and similar | Redaction tests | Reserved `.test` and `example.` domains |

### Emails

The only real email address in history is the commit author identity (see
finding 2). No other addresses appear: the rest are `git@github.com`, URL
credential fixtures and `example.test` addresses.

### Absolute local paths

**None real.** All `/home/…` hits are synthetic (`/home/tester`, `/home/u`,
`/home/user2`, `/home/me`, `/home/testerx`, `/home/a`, or `/home/` joined with a
dotfile in tests). No `/Users/<name>` path, worktree path or scratch path is
committed. The `~/.local/state/omarchy/...` references are the documented
theme location, not a dump.

### Private hostnames and URLs

**None.** The only first-party domain is the public site
`loadglass.miguelcorderocollar.com`. Hostname-like matches (`self.home`,
`settings.local` and so on) are Rust identifiers. The IPv4-like matches are
SVG coordinates, plus `127.0.0.1` in a demo Figma MCP entry.

### Personal configuration dumps

**None.** The demo inventory is generated by `tools/demo-home.sh` (documented
in `docs/demo-data.md`). It uses real public skill and MCP names with stand-in
bodies and fake hashes. The older `fixtures/inventory/fake-home` world
(`acme-web`, `api-conventions`, `sql-review`) is also synthetic.

### Screenshots

**Clean.** All 68 historical screenshot versions (`docs/images/**`,
`site/assets/**`, `apps/omarchy/assets/omarchy.png`) show either the synthetic
demo home, the `fake-home` fixture, or a sandbox under `/tmp/lg-*`, such as
`/tmp/lg-dedupe/home/...` in the dedupe screenshots. Every capture is cropped
to the app window (the largest is 2176×1376): there are no full-desktop
captures, bars, hostnames or wallpapers. PNG metadata holds only timestamps and,
in one image, a Display P3 ICC profile.

### Local-only refs

284 commits exist only locally (`refs/archive/*`, `refs/codex/*`, T3
checkpoint commits, unpushed branches). They were scanned too and are clean.
They will not be published unless pushed.

## 2. Current tree

Same result as history: no secrets, no real paths, no real emails. Fixtures are
synthetic (`fixtures/golden/*`, `fixtures/inventory/*`,
`fixtures/hidden-agents/*`). Test homes are `/h/...`, `/home/u`, or `{HOME}`
templates. `.gitignore` already excludes `.env*`, `target/`, `dist/` and
`.vercel`.

## 3. Repository hygiene

| Item | Status |
| --- | --- |
| `LICENSE` | Present, Apache-2.0, matching `Cargo.toml` (`license = "Apache-2.0"`, inherited by crates) |
| Bundled fonts | Inter and IBM Plex Sans ship with their `LICENSE.txt` (OFL) |
| `README.md` | Present |
| `CONTRIBUTING.md` | Present, with a sanitization rule for evidence |
| Issue templates | 4 templates and `config.yml` in `.github/ISSUE_TEMPLATE/` |
| `SECURITY.md` | **Missing** (finding 3) |
| `CODE_OF_CONDUCT.md` | Missing (optional) |
| Workflows | `ci.yml` and `release.yml` reference no repository secrets |
| Issues (58) and PRs (29) | **Clean**: no tokens, real paths, emails or IPs. Every embedded image links to `docs/images/**` blobs in this repo, which were audited above. |
| Wiki and Discussions | Both disabled |

## 4. Large binaries in history

No problem. The packed repository is 12.6 MiB. The largest blobs are:

| Size | Path |
| --- | --- |
| 650 KB | `apps/macos/Sources/SkillsMCPVisualizer/Resources/AppIcon.icns` |
| 410 KB each | `apps/desktop/assets/fonts/inter/Inter-{Regular,SemiBold}.ttf` |
| 300–340 KB each | `docs/images/**` screenshots (about 68 versions in total) |

No archives, builds or videos were ever committed.

## 5. Findings and recommendation

### Finding 1: release binary leaks a local build path (high)

- **Where:** release `v0.1.0-beta.1`, asset
  `SkillsMCPVisualizer-macOS-universal-0.1.0-beta.1.zip`, file
  `SkillsMCPVisualizer.app/Contents/MacOS/SkillsMCPVisualizer`.
- **What:** 122 embedded absolute source paths of the form
  `/Users/<redacted macOS username>/Developer/apple-dev/...`. Swift compiler
  paths reveal a local username that differs from the GitHub handle, plus the
  folder layout. The zip also carries `__MACOSX/` resource-fork entries.
- **Why it matters:** release assets become public together with the
  repository. This is not git history, so no history rewrite fixes it.
- **Fix:** delete the asset or the whole `v0.1.0-beta.1` pre-release, or
  replace the asset with a CI-built binary. For future local Swift builds, pass
  `-file-prefix-map`/`-debug-prefix-map`, and zip with `ditto -c -k
  --norsrc --keepParent` so no `__MACOSX` entries are added.

### Finding 2: personal author email in history (medium, Miguel decides)

- 273 commits on the remote use `miguelcorderocollar@gmail.com` (202 as
  "Miguel Cordero Collar" and 71 as "Skills MCP Visualizer"). The other 22 use
  the GitHub noreply address.
- Once the repository is public, anyone can read the address from `git log` or
  from `.patch` URLs. This is not a secret, but it is a spam and privacy
  surface.
- **Options:**
  1. **Accept it** (no rewrite). This makes sense if the address is already
     public, for example on the site or other public repositories.
  2. **Rewrite authors only:** `git filter-repo --mailmap` mapping the Gmail
     address to `32981734+miguelcorderocollar@users.noreply.github.com`, then
     force-push every branch and tag. All SHAs change, and the merged PR pages
     keep the old commits.
  3. **Fresh squashed history** for the public repository. This loses
     per-commit history and PR linkage. It is not justified by anything this
     audit found.
- In every case, set `user.email` to the noreply address on all hosts and
  enable "Block command line pushes that expose my email" in GitHub settings.

### Finding 3: no security policy (medium)

Add `SECURITY.md` (supported versions and how to report privately). Enable
**private vulnerability reporting** in repository settings once the repository
is public. This matters because Loadglass reads agent configs that hold
secrets.

### Finding 4: stale remote branches (low)

These 30 non-`main` branches on `origin` become public:
`codex/macos-cli-provider`, `design/ui-simplification`, `feat/agent-toggles`,
`feat/baseline-diff`, `feat/claude-desktop-badge`, `feat/cli-agent-registry`,
`feat/context-cost`, `feat/desktop-themes`, `feat/first-run-welcome`,
`feat/fix-duplicates`, `feat/hide-agents`, `feat/omarchy-polish-pass-1`,
`feat/one-command-install`, `feat/plugin-manage`, `feat/remove-from`,
`feat/site-main-agents`, `feat/tui-parity`, `feat/ui-simplification-tui`,
`fix/diagnostics-gaps`, `t3/cover-remaining-main-harnesses`,
`t3/golden-snapshot-client-fixtures`, `t3/m3-delegated-manage-cli`,
`t3/tui-interview-polish`, `t3/tui-omarchy-theme`, and 6 branches fully merged
into `main`. They are clean, but deleting merged and abandoned branches keeps
the public view tidy.

### Finding 5: fake tokens and secret scanning (low)

`ghp_DEMO0000…REDACTME` matches GitHub's token format. Push protection and
secret scanning on a public repository may raise alerts for
`tools/demo-home.sh`, `docs/demo-data.md`, `site/demo-data.js` and the
redaction tests. They are false positives: close them as "used in tests".

### Finding 6: author name (low)

67 commits on `main` carry the author name "Skills MCP Visualizer", the old
project name. They range from 2026-07-22 (`4ca65a6`) to 2026-12-09 (`858a020`,
committed from the macOS host). A `.mailmap` line fixes how they display
without a rewrite:

```
Miguel Cordero Collar <miguelcorderocollar@gmail.com> Skills MCP Visualizer <miguelcorderocollar@gmail.com>
```

Also set `git config user.name` on the macOS host.

### Findings 7 and 8: optional cleanup (info)

- `AGENTS.md` describes the owner's local install refresh (`~/.local/bin`,
  the Omarchy plugin path, macOS relaunch). It reveals nothing sensitive, but
  it reads as a personal workflow. Consider moving those parts to a personal
  file and keeping only the contributor rules.
- `.codex/environments/environment.toml` is an autogenerated Codex app file
  with a single `Run` action. It is harmless.

### History rewrite: offending commits and files

**None.** No commit needs to be removed or rewritten for secrets, paths or
private data. The only history-level question is the author email (finding 2),
which affects author metadata only, not file content. Rewrite it only if Miguel
does not want the Gmail address public.

## Pre-flip checklist

- [ ] Delete or replace the `v0.1.0-beta.1` macOS zip (finding 1)
- [ ] Decide on the author email (finding 2); set the noreply email on all hosts
- [ ] Add `SECURITY.md` and enable private vulnerability reporting (finding 3)
- [ ] Prune stale remote branches (finding 4)
- [ ] Add `.mailmap` (finding 6)
- [ ] Optional: `CODE_OF_CONDUCT.md`, trim `AGENTS.md`
- [ ] After the flip, check that the install link and `raw.githubusercontent`
      URLs in `README.md` and on the site resolve
