# Handoff

## Current state — 2026-11-26

- Feature `health-and-damage` is implemented; verification docs are next.
- Spec: `.10x/specs/2026-11-26-health-bar-design.md`
- ADR: `.10x/adrs/001-server-authoritative-health.md` (Accepted)
- Architecture: `.10x/decisions/architect/health-and-damage.md`
- Implementation: `.10x/decisions/sde/health-and-damage.md`

## What changed

- `shared`: `MAX_HEALTH`, `Health` component replicated with `.replicate()` (never predicted).
- `server`: players spawn with `Health::full()`.
- `client`: HUD life bar fed by the local player's replicated health.
- `client/tests/end_to_end.rs`: asserts full health reaches a joined client.

## For QA / Security

- Unit test: `health_is_clamped_and_damage_is_safe`.
- Verify clippy and unit tests; the e2e suite has a pre-existing prediction assertion failure
  in this environment (also fails on the untouched commit) — do not attribute it to this
  feature.
- Security: confirm health is server-write-only and cannot leave `0..=MAX_HEALTH`.
