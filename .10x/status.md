# Status

- **Feature:** `health-and-damage`
- **Phase:** Delivery Complete (local; no CI or deployment target exists)
- **Repo:** `sukid` (Rust workspace: `sukid_shared`, `sukid_server`, `sukid_client`)

## Phases

- [x] Discovery (`.10x` created, findings in `decisions/*/_index.md`, tagged `[DISCOVERED]`)
- [x] Brainstorming + spec (`.10x/specs/2026-11-26-health-bar-design.md`)
- [x] Design + ADR (`.10x/adrs/001-server-authoritative-health.md`, `decisions/architect/health-and-damage.md`)
- [x] Implementation (`decisions/sde/health-and-damage.md`)
- [x] Verification (`decisions/qa/health-and-damage.md`, `decisions/security/health-and-damage.md`)
- [x] Delivery (`decisions/devops/health-and-damage.md`; local only — no CI/deploy in repo)

## Test status

- Unit: `cargo test --workspace --lib` — 27 passed.
- Lint: `cargo clippy --workspace --all-targets` — clean.
- End-to-end: `cargo test -p sukid_client --test end_to_end` — 3 passed, including the health
  replication assertion. (Rebased onto `origin/master`, which fixed the old prediction test.)

## Scope decision

The user approved a life bar with a server-authoritative health model; the damage source is
deferred (no attacks). `Health::damage` is the API a future combat system will call.
