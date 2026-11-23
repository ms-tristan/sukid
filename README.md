# Sukid

A template for an online 3D third-person game, built with [Bevy](https://bevyengine.org) 0.20 and
[Lightyear](https://github.com/cBournhonesque/lightyear) 0.31: a main menu to join a server, then
an arena where every connected player moves around. The server is authoritative.

## Running

```sh
cargo run -p sukid_server                  # listens on 0.0.0.0:7777
cargo run -p sukid_client                  # opens the menu: enter the address and port, Join
```

Start several clients to see each other. Useful flags (`--help` lists them all):

```sh
cargo run -p sukid_server -- --bind 0.0.0.0:7777 --max-players 32
cargo run -p sukid_client -- --host 192.168.1.10 --port 7777 --connect
cargo run -p sukid_client -- --connect --simulate-network poor   # test the netcode under lag and loss
```

Controls: <kbd>WASD</kbd>/arrows to move, mouse to look, wheel to zoom, <kbd>Esc</kbd> for the
pause menu (resume or leave the server).

The server needs **UDP and TCP on the same port** (TCP is only used to hand out connect tokens).
Server options can also be set with environment variables (`SUKID_BIND`, `SUKID_MAX_PLAYERS`).

```sh
cargo test --workspace     # unit tests, and an end-to-end test of a server with two clients
```

## Layout

```
crates/
├── shared/     what both sides must agree on
│   ├── config.rs     tick rate, default port, protocol version
│   ├── protocol.rs   replicated components, input type, their registration
│   ├── player.rs     movement rules, run by the server and by client-side prediction
│   ├── arena.rs      size and boundaries of the play area
│   └── auth.rs       connect-token handshake (wire format)
├── server/     headless, authoritative server
│   ├── network.rs    netcode server, token endpoint, links, graceful shutdown
│   ├── auth.rs       connect-token issuer
│   ├── players.rs    spawns players, authorizes inputs
│   └── settings.rs   configuration, private key
└── client/     game client
    ├── connection.rs connection lifecycle (token request, connect, disconnect)
    ├── menu.rs       main menu
    ├── ui.rs         palette and widgets (Bevy's headless widgets)
    └── game/         arena visuals, players, camera, input, HUD and pause menu
```

The client and server crates are libraries with a small `main.rs`: `ServerPlugin` and
`ClientNetworkPlugin` run headless, which is what the end-to-end test uses (and what bots would).

## How the netcode works

- **Fixed timestep.** Both sides simulate at 64 Hz in `FixedUpdate`. Movement is a pure function
  of the input ([`player::step`](crates/shared/src/player.rs)), shared by both sides.
- **Inputs only.** Each tick, a client records a [`PlayerInput`](crates/shared/src/protocol.rs)
  (2 bytes) that Lightyear sends with redundancy against packet loss. Clients never replicate state.
- **Authoritative server.** The server applies inputs and replicates `Position`/`Heading` at 32 Hz.
- **Prediction.** A client simulates its own player immediately; when the server's state for a
  past tick disagrees, Lightyear rolls back and replays the newer inputs, and the visual error is
  smoothed out over a few frames (correction). Frame interpolation smooths rendering between ticks.
- **Interpolation.** Other players are displayed slightly in the past, between two server updates.

## Security

- **Encrypted, authenticated transport.** Lightyear's netcode.io layer encrypts and signs every
  packet. Clients can only connect with a *connect token* signed with the server's private key.
- **The private key never leaves the server.** The server issues tokens itself (no key shipped in
  the client) and picks each client's id, so clients can't impersonate each other. The key is random
  per process unless provided through `SUKID_PRIVATE_KEY` (64 hex characters).
- **Clients only control their own player.** Lightyear doesn't check input targets by default: the
  server registers `authorize_controlled_targets`, so inputs for entities the sender doesn't own are
  dropped (covered by the end-to-end test).
- **Inputs can't cheat.** Inputs are quantized integers (no NaN/infinity), decoded to at most unit
  length, and the server clamps positions to the arena: no speed hack, no teleport.
- **Bounded handshake.** The token endpoint caps message sizes, concurrent handshakes and their
  duration. Lightyear bounds how far input ticks may be from the server's.
- **Versioning.** Clients and servers of different versions refuse each other explicitly.

Before going to production:

- A connect token contains the session keys, so it must not cross untrusted networks in clear
  text: serve the token endpoint over TLS, or issue tokens from your HTTPS backend (accounts,
  matchmaking) sharing `SUKID_PRIVATE_KEY` with the game servers. `TokenResponse::Denied` is the
  place to refuse banned or unauthenticated players.
- Add per-IP rate limiting in front of the token endpoint if it is exposed to the internet.

## Extending

- **New gameplay state:** add a component in `protocol.rs`, register it (`replicate`, and `predict`
  if the client simulates it), and update it in shared `FixedUpdate` systems.
- **New actions:** add fields to `PlayerInput`. Keep them compact and validate them on the server.
- **Physics:** [`lightyear_avian3d`](https://github.com/cBournhonesque/lightyear/tree/main/examples/avian_3d)
  integrates Avian with prediction and rollback.
- **Interest management:** Lightyear's rooms and visibility only replicate relevant entities.
