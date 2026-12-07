# Repository tools

Tools here orchestrate builds, fixture generation, release staging, and
cross-surface verification. They may invoke the Rust or Swift build systems,
but inventory discovery itself remains inside `inventory-core` and never
executes discovered MCP commands or contacts MCP endpoints.
