# Handoff

## Current state — 2026-11-26

- Feature: `health-and-damage`, phase 1 only (health model + HUD bar; no damage source).
- Spec: `.10x/specs/2026-11-26-health-bar-design.md`
- ADR: `.10x/adrs/001-server-authoritative-health.md` (Accepted)
- Design: `.10x/decisions/architect/health-and-damage.md`

## For the SDE

Implement in this order:

1. `shared/src/player.rs`: `MAX_HEALTH = 100.0`.
2. `shared/src/protocol.rs`: `Health` (private `f32`, `full/current/fraction/damage/is_dead`), register `.replicate()`, unit tests.
3. `server/src/players.rs`: spawn `Health::full()`.
4. `client/src/ui.rs`: `palette::HEALTH`.
5. `client/src/game/hud.rs`: bar + update system.
6. `client/tests/end_to_end.rs`: health replication assertion.
7. `cargo test --workspace`.

Constraints:

- Health is never predicted and never written by a client.
- The HUD must tolerate a missing local player and missing health.
- Keep changes confined to the files listed in the architect decision.
