# Staff engineer — conventions

## [DISCOVERED] Code conventions — 2026-11-26

- Module-level `//!` docs; comments explain why.
- Protocol types have private fields with constructors/accessors (`Position`, `Heading`, `PlayerInput`).
- Unit tests inline in `#[cfg(test)] mod tests`; end-to-end harness in `crates/client/tests/end_to_end.rs`.
- Networked components are written only on actual change (`set_if_neq`) to avoid resends.
- `unsafe` is forbidden by workspace lint; clippy runs with Bevy-friendly allowances.
- Verification: `cargo test --workspace`.
