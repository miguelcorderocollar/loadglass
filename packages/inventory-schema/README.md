# Shared inventory schema package

This directory is reserved for generated DTOs, schema helpers, and fixture
loaders shared by frontend adapters. The source of truth is the JSON Schema in
`schemas/`:

- `inventory-snapshot-v3.schema.json` is the sanitized inventory payload.
- `inventory-progress-event-v1.schema.json` is the optional JSONL progress stream.
- `skill-reader-v1.schema.json` is the output of `loadglass files --json` and
  `loadglass read --json` (one skill's file tree and typed files).

Generated language bindings must be reproducible and must never contain raw
configuration values.
