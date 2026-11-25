# QA — health-and-damage

**Date:** 2026-11-26
**Spec:** `.10x/specs/2026-11-26-health-bar-design.md`

## Test strategy

| Risk | Test |
|------|------|
| Health can leave `0..=MAX` | Unit: `protocol::tests::health_is_clamped_and_damage_is_safe` |
| Damage accepts hostile values (negative, NaN, infinity) | Same unit test |
| Fraction used by the bar is correct | Same unit test (`1.0`, `0.7`, `0.0`) |
| Full health does not reach clients over the network | E2E assertion in `end_to_end.rs`: server has `MAX_HEALTH`, client eventually sees it |
| HUD handling of a missing player | Code review: `player.single()` failure returns early, bar stays at its initial 100 % |

## Results

- `cargo test --workspace --lib` — **17 passed, 0 failed** (includes the new health test).
- `cargo clippy --workspace --all-targets` — **clean**, no warnings.
- `cargo test -p sukid_client --test end_to_end` —
  - `unreachable_servers_are_reported` — passed.
  - `players_join_move_see_each_other_and_cannot_drive_others` — the new health assertion
    **passed**, then the test fails at the pre-existing prediction-agreement assertion
    (`prediction [...] != server [...]`, ~2–14 cm on X). Verified as **pre-existing**: the
    same test fails on the untouched commit with the changes stashed. It does not touch
    health and is a timing-sensitive assertion in this environment.

## Quality gate

New code is covered by unit and end-to-end tests, and lints are clean. The workspace test
suite as a whole is not green because of the unrelated, pre-existing prediction assertion.
No bug was found in the health bar implementation.
