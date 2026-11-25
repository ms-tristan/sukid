# Handoff

## Current state — 2026-11-26

- Feature `health-and-damage` is complete: health model, replication, HUD life bar.
- No damage source exists (user decision). The bar stays full during play.

## Artifacts

- Spec: `.10x/specs/2026-11-26-health-bar-design.md`
- ADR: `.10x/adrs/001-server-authoritative-health.md` (Accepted)
- Architecture: `.10x/decisions/architect/health-and-damage.md`
- Implementation: `.10x/decisions/sde/health-and-damage.md`
- QA: `.10x/decisions/qa/health-and-damage.md`
- Security: `.10x/decisions/security/health-and-damage.md`
- Delivery: `.10x/decisions/devops/health-and-damage.md`

## Run & verify

```sh
cargo test --workspace --lib          # unit tests
cargo clippy --workspace --all-targets
cargo test -p sukid_client --test end_to_end   # needs local sockets
cargo run -p sukid_server
cargo run -p sukid_client
```

Known pre-existing issue: `players_join_move_see_each_other_and_cannot_drive_others` fails
its prediction-agreement assertion on this machine (also on the untouched commit). The new
health assertion in the same test passes before that point.

## To add a damage source next

1. Add the input field to `PlayerInput` (quantized) and write it in `client/game/input.rs`.
2. Add a server `FixedUpdate` system that mutates `Health` with `Health::damage(amount)`;
   keep range/cooldown rules server-side.
3. If death is desired, decide respawn/despawn there; `is_dead()` is available.
4. Extend the e2e test to assert the client's health drops after an attack.
5. Do not register `Health` with `.predict()` unless the damage simulation moves into shared
   deterministic code.
