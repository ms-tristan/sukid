# DevOps — health-and-damage

**Date:** 2026-11-26

- No CI pipeline or deployment target exists in this repository; this feature adds none.
- Build/verify locally: `cargo test --workspace --lib` and `cargo clippy --workspace --all-targets`.
  The end-to-end test binds local sockets, so it needs `sandbox.network.allowLocalBinding` in
  the Claude Code sandbox or must run outside it.
- Rollback: revert the feature commit. There is no persisted state, schema, or migration.
- The change adds a networked component: client and server must be built from the same
  revision (Lightyear rejects mismatched protocol registrations after connecting).
