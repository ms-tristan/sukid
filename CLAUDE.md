# Sukid

Online third-person 3D game: Rust workspace with Bevy 0.20, Lightyear 0.31 (netcode) and
Avian 0.8 (physics). The server is authoritative; clients predict their own player.

## Crates

- `crates/shared` (`sukid_shared`): everything both sides must agree on: protocol, movement
  rules (`player::step`), props, items, inventory, arena, auth wire format, constants.
- `crates/server` (`sukid_server`): headless authoritative server. Library + small `main.rs`.
- `crates/client` (`sukid_client`): game client (menus, rendering, audio, HUD). Library + small
  `main.rs`. `ClientNetworkPlugin` runs headless, which the end-to-end test uses.

## Commands

```sh
cargo run -p sukid_server                     # 0.0.0.0:7777, UDP game + TCP tokens
cargo run -p sukid_client                     # menu; `-- --connect` joins 127.0.0.1:7777
cargo test --workspace                        # unit + end-to-end (real sockets on localhost)
cargo test -p sukid_client --test end_to_end  # end-to-end only
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

A cold build compiles Bevy and takes several minutes; prefer `-p <crate>` and `--lib` while
iterating. On Linux the client needs ALSA, udev, Wayland/X11 and xkbcommon dev packages (see the
README).

## Rules that must hold

- **The server stays headless.** Each crate enables only the Bevy/Lightyear features it needs
  (workspace deps use `default-features = false`). Never add rendering, windowing or audio
  features to `sukid_server` or `sukid_shared`.
- **Gameplay rules live in `shared` and run in `FixedUpdate`** (64 Hz), deterministically: the
  client replays them for prediction. Movement is the pure function `player::step`.
- **Clients only send inputs** (`PlayerInput`, 8 bytes, quantized). The server validates every
  input and decides every action (reach, strength, cooldowns, inventory). Never trust a value from
  the client that the server can compute.
- **Bump `PROTOCOL_REVISION`** in `crates/shared/src/config.rs` whenever the wire format or a
  replicated component changes incompatibly. The `Protocol` workflow fails a PR that changes
  `shared/src/protocol.rs` or `auth.rs` without it, unless labelled `protocol-compatible`.
- **The server never panics outside tests**: `unwrap`/`expect` are denied in `sukid_server`
  (a panic stops the game for every player). Return or log the error instead.
- **Every new gameplay action gets an assertion in the end-to-end test**
  (`crates/client/tests/end_to_end.rs`): it proves the server accepts it and clients see it.
- **No `unsafe`** (`unsafe_code = "forbid"` in the workspace lints).
- **MSRV is `rust-version` in `Cargo.toml` (1.97.1)**: CI checks it, don't use newer std APIs.
- New replicated state: component in `shared/src/protocol.rs`, registered with `replicate` (and
  `predict` if the client simulates it). New props/items: see "Extending" in the README.

## Style

- `cargo fmt` and `clippy -D warnings` must pass; CI uses the latest stable Rust, whose new lints
  can fail on code that was clean locally.
- Doc comments explain *why*, in full sentences. Keep the existing tone: short, precise, no filler.
- Commits follow Conventional Commits: `feat(client): ...`, `fix(server): ...`, `ci: ...`.
- Dependencies: add them to `[workspace.dependencies]` when shared. `cargo-deny` (`deny.toml`)
  rejects unknown licenses, sources and known vulnerabilities.

## CI (`.github/workflows/ci.yml`)

- PRs: fmt, clippy, tests, cargo-deny. master: + MSRV, Linux release build, server image on
  `ghcr.io/ms-tristan/sukid-server`. `v*` tags: + Windows build and a GitHub Release.
- Only master saves Rust caches (they are large); PRs restore them.
- Windows minutes cost double on this private repo: don't add Windows or macOS jobs to PRs.
- Changes touching only docs, `.claude/`, `.10x/`, `tools/` and repo metadata skip the CI
  (`paths-ignore` in `ci.yml`): add a path there only if it never affects the build.
- Releases: Release Please keeps a release PR from the Conventional Commits merged into master
  (version, `CHANGELOG.md`). Merging it tags `vX.Y.Z` and runs the CI on the tag, which attaches
  the archives. PR titles become changelog entries: keep them Conventional.
- `protocol.yml`: see the `PROTOCOL_REVISION` rule above.

## Claude Code setup (`.claude/settings.json`)

- A hook runs `rustfmt` on every `.rs` file Claude edits (`.claude/hooks/rustfmt.sh`, needs `jq`).
- Cargo build/test/lint and read-only git/gh commands are pre-approved; force pushes and pushes to
  master are denied. Personal overrides go in `.claude/settings.local.json` (git-ignored).

## Skills (`.claude/skills/`)

- `ponytail`: smallest complete change.
- `rust-best-practices`, `rust-review` (from [BeautifulRust](https://github.com/morganlinton/BeautifulRust)):
  idiomatic Rust and reviews; `rust-best-practices/references/bevy.md` lists Bevy bugs that compile.
- `bevy` and `bevy-*` (from [bevy-skills](https://github.com/chrisgliddon/bevy-skills)), for
  Bevy 0.20. Read `bevy` first. Its table also names skills not vendored here (physics is Rapier,
  not Avian: ignore it). The `bevy-migration-*` skills catch pre-0.20 APIs from training data.
- Vendored copies, MIT (each folder keeps its `LICENSE`). Update by copying again from upstream.
- None covers Lightyear or Avian: follow this file and the README's Netcode section.

## Other files

- `.10x/`: specs, ADRs and decision logs from earlier feature work (status in `.10x/status.md`).
- `tools/generate_sounds.py`: regenerates the WAV files in `crates/client/assets/sounds`.
- `crates/server/Dockerfile`: packages a prebuilt `server` binary (CI passes it as the context).
