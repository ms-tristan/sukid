## What changes

<!-- One or two sentences: what the player or the developer sees now. -->

## How it was tested

- [ ] `cargo test --workspace` passes locally
- [ ] Played it: server + at least two clients (`--simulate-network poor` for netcode changes)
- [ ] New gameplay action: assertion added to `crates/client/tests/end_to_end.rs`

## Checklist

- [ ] Protocol or replicated components changed → `PROTOCOL_REVISION` bumped (or label `protocol-compatible`)
- [ ] The server validates every new input; nothing from the client is trusted
- [ ] No `unwrap`/`expect` in server code
- [ ] PR title follows Conventional Commits (`feat(client): ...`): it becomes the changelog entry

## AI assistance

<!-- Which parts were generated, and which ones you reviewed line by line. -->
