# Client identity assets

These SVGs are vendored for offline rendering in the Omarchy plugin. They were
retrieved from the SVGL API/library on 2026-09-04 and are used only to identify
the client associated with an inventory record.

| File | SVGL source | Brand guidance |
| --- | --- | --- |
| `claude.svg` | [`claude-ai-icon.svg`](https://svgl.app/library/claude-ai-icon.svg) | [Claude](https://claude.ai/) |
| `claude-desktop.svg` | `claude.svg` plus a Loadglass-drawn monitor badge, bottom right | [Claude](https://claude.ai/) used for Claude Desktop |
| `codex.svg` | [`codex_dark.svg`](https://svgl.app/library/codex_dark.svg) | [OpenAI Codex](https://openai.com/codex/) |
| `copilot.svg` | [`copilot_dark.svg`](https://svgl.app/library/copilot_dark.svg) | [GitHub Copilot](https://github.com/features/copilot) |
| `microsoft-copilot.svg` | [`microsoft-copilot.svg`](https://api.svgl.app/svg/microsoft-copilot.svg) | [Microsoft Copilot](https://copilot.microsoft.com/) used for Cowork |
| `cursor.svg` | [`cursor_dark.svg`](https://svgl.app/library/cursor_dark.svg) | [Cursor brand](https://cursor.com/brand) |
| `opencode.svg` | [`opencode-dark.svg`](https://svgl.app/library/opencode-dark.svg) | [OpenCode](https://opencode.ai/) |
| `vscode.svg` | [`vscode.svg`](https://svgl.app/library/vscode.svg) | [Visual Studio Code brand](https://code.visualstudio.com/brand) |
| `gemini.svg` | [`gemini.svg`](https://svgl.app/library/gemini.svg) | [Gemini](https://gemini.google.com/) used for Gemini CLI |
| `pi.svg` | [`pi-dark.svg`](https://svgl.app/library/pi-dark.svg) | [Pi](https://pi.dev) |
| `windsurf.svg` | [`windsurf-dark.svg`](https://svgl.app/library/windsurf-dark.svg) | [Windsurf](https://windsurf.com/editor) |
| `grok.svg` | [`grok-dark.svg`](https://svgl.app/library/grok-dark.svg) | [Grok](https://grok.com/) used for Grok Bot |
| `xai.svg` | [`xai_dark.svg`](https://svgl.app/library/xai_dark.svg) | [xAI](https://x.ai/) used for the Grok Build CLI |
| `kiro.svg` | [`kiro.svg`](https://svgl.app/library/kiro.svg) | [Kiro](https://kiro.dev/) |
| `zed.svg` | [`zed-logo_dark.svg`](https://svgl.app/library/zed-logo_dark.svg) | [Zed](https://zed.dev/) |
| `qwen.svg` | [`qwen_dark.svg`](https://svgl.app/library/qwen_dark.svg) | [Qwen](https://qwenlm.github.io/) used for Qwen Code |
| `kilo-code.svg` | [`kilocode-dark.svg`](https://svgl.app/library/kilocode-dark.svg) | [Kilo Code](https://kilocode.ai/) |
| `antigravity.svg` | [`antigravity.svg`](https://svgl.app/library/antigravity.svg) | [Google Antigravity](https://www.google.com/antigravity) |

These were retrieved on 2026-12-07 from each project's own published assets,
because SVGL has no entry for them:

| File | Source | Brand guidance |
| --- | --- | --- |
| `factory.svg` | `https://factory.ai/favicon.svg` | [Factory](https://factory.ai/) used for Factory Droid |
| `cline.svg` | [`assets/branding/logos/cline-icon-white.svg`](https://github.com/cline/cline/blob/main/assets/branding/logos/cline-icon-white.svg) | [Cline](https://cline.bot/) |
| `junie.svg` | `https://resources.jetbrains.com/storage/products/company/brand/logos/Junie_icon.svg` | [JetBrains brand](https://www.jetbrains.com/company/brand/) |

Crush and Roo Code publish no SVG mark (Roo Code ships PNG only), and Amp's
favicon is dark text on a dark tile that is unreadable at chip size, so these
keep the letter chip. Every file was checked for scripts, embedded images, and
external references before it was vendored.

Qt SVG (SVG Tiny 1.2) draws nothing for masks, blur filters, and nested
`<svg>` roots, and black for 4-digit hex colors, so these files were adapted:
`gemini.svg` and `antigravity.svg` are each logo's own outline filled with a
gradient in its brand colors (the originals paint blurred color fields through
a mask); `factory.svg` and `zed.svg` keep only the mark's path; `qwen.svg`,
`xai.svg`, and `zed.svg` spell white as `#ffffff`. `sh
tools/check_client_icons.sh` rejects these features in new icons.

SVGL's repository and API implementation are MIT-licensed, but the individual
logos and names remain the property/trademarks of their respective owners.
This project does not claim to relicense or endorse those marks; review the
linked brand guidance before redistributing a branded build or changing how an
asset is presented.
