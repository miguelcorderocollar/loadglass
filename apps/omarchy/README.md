# Omarchy surface boundary

The Omarchy Quattro plugin is a Linux/QML frontend. It consumes the versioned
sanitized snapshot produced by `skills-mcp-visualizer` and owns only its bar/panel UI and
Omarchy-specific filesystem integration.

Omarchy installs a plugin from a repository whose `manifest.json` is at the
repository root. The canonical source remains this monorepo; release tooling
will stage `apps/omarchy/` into a root-manifest archive (or a dedicated mirror
repository) so the monorepo layout does not become a runtime requirement.

The plugin must never import Rust internals or duplicate discovery logic.
