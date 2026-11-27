# Architect — decisions

## [DISCOVERED] Architecture — 2026-11-26

- Server-authoritative: clients send `PlayerInput` every tick; the server simulates `FixedUpdate` at 64 Hz and replicates `Position`/`Heading` at 32 Hz.
- Local player is predicted; remote players are interpolated. Deterministic rules live in `shared::player` and run on both sides.
- Protocol: `app.component::<C>().replicate()` in `shared::protocol::ProtocolPlugin`, plus `.predict()` only for state the client simulates.
- Client: `game/players.rs` copies replicated state into `Transform`; `game/hud.rs` draws overlays; `game/input.rs` writes `PlayerInput`.
- Replicated components (e.g. `PlayerId`, replicated once) appear on the same client entity that presentation queries.

## Features

- [health-and-damage](health-and-damage.md) — server-authoritative `Health` + HUD life bar ([ADR-001](../../adrs/001-server-authoritative-health.md)).
- [gamepad](gamepad.md) — playing with a gamepad: accepted limits and choices.
