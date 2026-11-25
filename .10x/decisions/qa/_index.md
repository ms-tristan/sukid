# QA — tests

## [DISCOVERED] Test setup — 2026-11-26

- Unit tests inline in `shared` (`player`, `protocol`, `config`).
- End-to-end: real server + headless clients over localhost in `crates/client/tests/end_to_end.rs` (join, movement, prediction agreement, input authorization, disconnect).
- No UI or screenshot tests.
