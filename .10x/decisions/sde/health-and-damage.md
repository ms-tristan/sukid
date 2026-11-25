# SDE — health-and-damage

**Date:** 2026-11-26
**Spec:** `.10x/specs/2026-11-26-health-bar-design.md`
**ADR:** `.10x/adrs/001-server-authoritative-health.md`

## What was built

| File | Change |
|------|--------|
| `crates/shared/src/player.rs` | `MAX_HEALTH = 100.0` |
| `crates/shared/src/protocol.rs` | `Health` component (`full/current/fraction/damage/is_dead`), `.replicate()` registration, unit test |
| `crates/server/src/players.rs` | Players spawn with `Health::full()` |
| `crates/client/src/ui.rs` | `palette::HEALTH` (tailwind green 500) |
| `crates/client/src/game/hud.rs` | Life bar node + `update_health_bar` system |
| `crates/client/tests/end_to_end.rs` | `server_health` / `client_health` helpers and a replication assertion |

## Deviations from the plan

- None. The approved scope has no damage source, so `Health::damage` and `is_dead` are
  currently uncalled by gameplay (intentional; they are the API for future combat).

## Known limitations / debt

- The bar never moves in-game until a damage source is added; the value is full at spawn.
- `update_health_bar` runs every frame while `InGame`; cheap (one component read and one
  `Val` write), and it keeps the initial state correct without change detection.
- Health is not predicted. If local damage feedback ever needs zero latency, it must move
  into shared deterministic code and be registered with `.predict()`.
- Adding the component changes the wire protocol; bump the crate version when releasing if
  old clients must be rejected explicitly.
