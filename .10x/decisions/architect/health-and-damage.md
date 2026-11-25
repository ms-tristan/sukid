# Architect — health-and-damage

**Date:** 2026-11-26
**Spec:** `.10x/specs/2026-11-26-health-bar-design.md`
**ADR:** `.10x/adrs/001-server-authoritative-health.md` (Accepted)

## Components

| Unit | Responsibility | Depends on |
|------|----------------|------------|
| `shared::player::MAX_HEALTH` | Single source of truth for the maximum | — |
| `shared::protocol::Health` | Value object with invariants (clamped `0..=MAX`); replicated component | `player`, serde, Bevy |
| `ProtocolPlugin` | Registers `Health` once on both sides | Lightyear |
| `server::players::spawn_player` | Spawns players at full health | `Health::full()` |
| `client::game::hud` | Draws the local health bar and maps `Health::fraction()` to width | protocol, palette |
| `ui::palette::HEALTH` | The bar fill colour | Bevy palette |

## Data flow

```
input tick ──► server FixedUpdate (future damage: Health::damage)
                     │
                     ▼
          replication (32 Hz, OnChange) ──► client entity (predicted or interpolated)
                                                     │
                                                     ▼
                                      HUD system: width = fraction * 100 %
```

Health is a plain replicated scalar: no prediction, no rollback, no interpolation. The HUD
reads the value already stored on the local player entity each frame, so it updates whenever
a replication packet arrives.

## Boundaries and invariants

- Only the server constructs/mutates health during gameplay. The HUD never writes it.
- `Health` is private-fielded so out-of-range values are unrepresentable (same pattern as
  `Heading`).
- The HUD must not assume a local player exists: on the first frames after `InGame`, or
  while health is in flight, it leaves the bar full.

## Failure modes

| Failure | Behaviour |
|---------|-----------|
| Client connects but health not replicated yet | Bar stays at its initial 100 % |
| Local player entity not found | HUD system skips the frame |
| HUD not spawned (menu / left server) | `DespawnOnExit` removes it; system is state-gated |
| Future damage applied on the server | Next replication update moves the bar; latency ≤ ~31 ms + RTT |
| A client tries to write health | Impossible: no client→server component messages, only inputs |

## Implementation plan (ordered)

1. `shared/src/player.rs`: add `MAX_HEALTH`.
2. `shared/src/protocol.rs`: add `Health`, register `.replicate()`, unit tests.
3. `server/src/players.rs`: spawn `Health::full()`.
4. `client/src/ui.rs`: add the `HEALTH` palette colour.
5. `client/src/game/hud.rs`: bar node + `update_health_bar` system.
6. `client/tests/end_to_end.rs`: assert health replication for a joined client.
7. Run `cargo test --workspace`.

Files not touched: movement, input, camera, menu, auth, networking, settings.
