# DevOps — delivery

## [DISCOVERED] Build & run — 2026-11-26

- No CI config (`.github` absent), no container or deployment files.
- Run: `cargo run -p sukid_server`, `cargo run -p sukid_client`; verify: `cargo test --workspace`.
- Server config: `--bind`, `--max-players`, `--private-key` / `SUKID_PRIVATE_KEY`.
