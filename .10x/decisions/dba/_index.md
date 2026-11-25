# DBA — data model

## [DISCOVERED] No database — 2026-11-26

- State is in-memory ECS on the server; nothing is persisted.
- The "schema" is the networked component registry in `shared::protocol`; changing it is a wire-protocol change.
- `PROTOCOL_ID` derives from the crate version; Lightyear also compares the registered protocol after connecting.
