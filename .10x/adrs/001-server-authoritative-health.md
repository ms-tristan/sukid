# ADR-001: Server-authoritative, replicated health

**Status:** Accepted
**Date:** 2026-11-26
**Feature:** `health-and-damage`
**Author:** 10x-Team (Architect + Staff Engineer)

## Context

The game needs a life bar, and therefore a health value per player. The template is
server-authoritative: clients send only `PlayerInput`, predict only their own `Position` and
`Heading`, and receive all other state by replication. No damage source exists yet, but the
health model must not block adding one later.

## Decision

Add a `Health(f32)` component to `shared::protocol`, registered with `.replicate()` but
**not** `.predict()`. The server spawns players with full health and is the only writer.
Clients display the replicated value in the local HUD.

## Alternatives Considered

| Alternative | Pros | Cons | Why Not |
|-------------|------|------|---------|
| Client-only health in the HUD | No protocol change | Pure decoration; a future damage system would need a rewrite; each client could disagree | Health must be game state, not presentation state |
| Predicted health | Zero visible latency on damage | Client cannot simulate other players' attacks or authoritative hit detection; prediction would roll back to server value anyway | Impossible to predict correctly in this architecture |
| Server-only health, replicated (chosen) | Simple, cheating-resistant, one writer, matches existing `Position` flow | Bar updates at the replication rate (32 Hz) and lags by network latency | Correct model; the lag is invisible for a bar |
| Resource + per-entity damage messages | More general eventing | Extra protocol machinery for a single scalar with no damage source | YAGNI |

## Consequences

### Positive

- A future combat system only needs to mutate `Health` on the server; replication and the
  HUD update automatically.
- Clients cannot forge health, matching the existing input-validation model.
- No rollback/prediction history is stored for health.

### Negative

- Health changes arrive with replication latency; acceptable for a life bar.
- `Health::damage` may go unused until a damage source exists, which is intentional.

### Risks

- Adding a networked component changes the protocol. `PROTOCOL_ID` derives from the crate
  version, and Lightyear rejects mismatched registered protocols after connecting; bump the
  crate version if a release must reject older clients explicitly.
- If health later needs prediction (e.g. local damage feedback), it must be registered with
  `.predict()` and the damage simulation must move into shared deterministic code.

## Dependencies

- Depends on `shared::protocol::ProtocolPlugin` registration order staying identical on both
  sides (already required by the template).
- Constrains future combat code to run on the server and mutate `Health` directly.
