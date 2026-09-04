# Skills & MCP Visualizer design principles

The visualizer is an inventory and explanation tool, not a dashboard and not a
management console. Every surface should help a user answer “what is installed,
where did it come from, and what can use it?” in a few keystrokes.

## Product rules

- **List first, detail on demand.** Keep the primary list compact and put
  provenance, paths, summaries, and diagnostics in the selected-item inspector.
- **No redundant totals.** Counts are useful when they drive a filter or an
  explicit comparison; decorative “N records” labels are noise and should not
  compete with the current scan state.
- **Keyboard parity.** Search, selection, refresh, filtering, clear, and close
  must have visible key hints and pointer equivalents where the host permits.
- **Evidence over inference.** Show client, scope, origin, status, transport,
  workspace, and source path as separate evidence fields. Never imply runtime
  connectivity from a configuration file alone.
- **Safe by default.** Scans are read-only, bounded, offline, and redacted.
  Future actions such as opening a path, comparing duplicates, or reviewing a
  diagnostic must preserve that boundary and require an explicit user action.
- **Fast failure, useful recovery.** Keep the last complete snapshot visible,
  show progress while scanning, and make partial/error states actionable.
- **Identity without dependency drag.** Graphical surfaces may use small,
  vendored client marks for fast recognition; terminal surfaces use stable
  two-letter monograms and color so the same cue works over ANSI, SSH, and
  tmux without an image protocol or network fetch.

## Surface decisions

The macOS app uses a native sidebar because it has room for persistent
navigation and an inspector. The Omarchy plugin keeps a single list plus an
inspector: it works both as a centered window and as a constrained bar popup,
avoids duplicated navigation state, and keeps the common path fast. A future
sidebar is justified only if it improves cross-client comparison without making
the popup or keyboard flow heavier.

The Omarchy window allocates its list height from the measured header,
inspector, and key-help heights. This keeps the selected record visible by
default while still allowing the list to scroll when a user chooses a small
window or a verbose summary is present.

Known client marks used by Omarchy are vendored under
`apps/omarchy/assets/clients/` for offline rendering. Source and trademark
guidance are recorded beside the files; the assets identify records and do not
imply endorsement or relicense the underlying marks.

## Deliberate follow-ups

These are useful extensions, not prerequisites for the read-only browse slice:

1. Open the selected source path through a host-approved file/editor action.
2. Add duplicate/conflict views backed by normalized identity and occurrence
   evidence, rather than by string matching in the UI.
3. Add a diagnostics-focused view with safe remediation guidance.
4. Re-evaluate a persistent sidebar after the list/inspector workflow has been
   used on real Omarchy and macOS inventories.
