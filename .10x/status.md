# Status

- **Feature:** `health-and-damage`
- **Phase:** Implementation Complete — verification in progress.
- **Repo:** `sukid` (Rust workspace: `sukid_shared`, `sukid_server`, `sukid_client`)

## Phases

- [x] Discovery (`.10x` created, findings in `decisions/*/_index.md`, tagged `[DISCOVERED]`)
- [x] Brainstorming + spec (`.10x/specs/2026-11-26-health-bar-design.md`)
- [x] Design + ADR (`.10x/adrs/001-server-authoritative-health.md`, `decisions/architect/health-and-damage.md`)
- [x] Implementation (`decisions/sde/health-and-damage.md`)
- [ ] Verification (tests + security review)
- [ ] Delivery (local build/test only — no CI or deployment target exists)

## Scope decision

User approved a life bar with a server-authoritative health model; the damage source is
deferred (no attacks yet). `Health::damage` is the API a future combat system will call.
