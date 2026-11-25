# Health bar — design spec

**Date:** 2026-11-26
**Feature:** `health-and-damage` (phase 1: health model + life bar)
**Status:** Approved by the user. Damage source deliberately deferred.

## Problem

Players have no notion of health, and the HUD shows no life bar. Combat cannot be added
later without an authoritative place to store health.

## Scope

- A server-authoritative `Health` value per player, replicated to clients.
- A damage API on `Health` for future gameplay systems.
- A life bar in the local player's HUD, fed by replicated health.
- **No damage source yet**: nothing in gameplay reduces health (user decision).

## Design

### Shared (`sukid_shared`)

- `player::MAX_HEALTH: f32 = 100.0` next to the other player rules.
- `protocol::Health`, a tuple struct with a private `f32`:
  - `full()` → `MAX_HEALTH`
  - `current()` → health points
  - `fraction()` → `0.0..=1.0`, for the bar
  - `damage(amount)` → subtracts `max(amount, 0)` and clamps to `[0, MAX_HEALTH]`
  - `is_dead()` → `current() <= 0.0`
- Registered in `ProtocolPlugin` with `.replicate()` only. Not predicted: clients never
  simulate damage, and a client must not be able to author health.

### Server (`sukid_server`)

- Each spawned player starts with `Health::full()`.
- No system mutates health yet.

### Client (`sukid_client`)

- `game::hud` gains a 220×14 px bar below the controls/network row (top-left): rounded
  dark track with a green fill.
- A system reads the local player's replicated `Health` (`With<PlayerId>, With<Controlled>`)
  each frame and sets the fill width to `fraction() * 100%`.
- The fill starts at 100 %: if health has not replicated yet, or there is no local player
  for a frame, the system leaves the bar unchanged.

## Edge cases

- Health below 0 or above the maximum is unrepresentable through the API (clamped).
- Non-finite or negative damage is a no-op (`f32::max` maps NaN to 0, and the subtraction
  then clamps).
- Leaving the game despawns the HUD (`DespawnOnExit`); the update system is state-gated.

## Testing

- Unit tests in `shared::protocol`: full health, damage, clamping at 0, negative damage,
  `is_dead`, `fraction`.
- End-to-end (`crates/client/tests/end_to_end.rs`): after a client connects, the full
  health replicated on the server is the health the client sees.
- `cargo test --workspace` must pass.

## Out of scope

- Attacks, projectiles, or any damage source.
- Death and respawn behaviour.
- Health bars above other players.
- Client-side prediction of health.
- Damage numbers, sounds, or hit feedback.

## Acceptance criteria

1. The server spawns every player with full health.
2. Clients receive the health value over replication.
3. The HUD draws a bar reflecting the local player's health fraction.
4. All workspace tests pass.
