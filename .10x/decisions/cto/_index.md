# CTO — decisions

## [DISCOVERED] Project direction — 2026-11-26

- Bevy 0.20 + Lightyear 0.31 template for an authoritative online 3D game.
- Three crates: `shared` (protocol + deterministic rules), `server` (headless authority), `client` (3D, menu, HUD).
- No database, no CI config, no deployment target. Verification is `cargo test --workspace`.
- Extend the template; health/damage needs no new dependency.
