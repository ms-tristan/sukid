# Security — health-and-damage

**Date:** 2026-11-26
**ADR:** `.10x/adrs/001-server-authoritative-health.md`

## Threat model delta

- New networked state: `Health` (server → clients only).
- No new client → server message or input field.
- No new file, network, or credential surface.

## Review

| Check | Result |
|-------|--------|
| Can a client write health? | No. The protocol registers no client-authored component messages; clients only send `PlayerInput`. |
| Is health predicted/rolled back? | No. Registered with `.replicate()` only; the client just receives the server value. |
| Can health leave `0..=MAX_HEALTH`? | No through the API: private field, `damage` clamps, negative/NaN/infinite amounts are no-ops. |
| Could health reveal other players' data? | Health is replicated to all clients, like position; it is public game state by design. |
| Any deserialization risk? | Same serde/postcard path as existing replicated components; value is a single `f32`. |
| Does it weaken input authorization? | No. `authorize_controlled_targets` is untouched. |
| Version skew | A client/server with a different protocol registration is rejected by Lightyear. Release a version bump if explicit rejection of older builds is required. |

## Findings

None. No security sign-off blockers.
