# Shared inventory schema package

This directory is reserved for generated DTOs, schema helpers, and fixture
loaders shared by frontend adapters. The source of truth is the JSON Schema in
`schemas/`:

- `inventory-snapshot-v3.schema.json` is the sanitized inventory payload.
- `inventory-progress-event-v1.schema.json` is the optional JSONL progress stream.

Generated language bindings must be reproducible and must never contain raw
configuration values.
