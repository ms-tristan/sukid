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

- Unit: `cargo test --workspace --lib` — 17 passed.
- Lint: `cargo clippy --workspace --all-targets` — clean.
- End-to-end: health replication assertion passes. The suite still fails at a **pre-existing**
  prediction-agreement assertion that also fails on the untouched commit in this environment;
  documented in the QA decision.

## Scope decision

The user approved a life bar with a server-authoritative health model; the damage source is
deferred (no attacks). `Health::damage` is the API a future combat system will call.
