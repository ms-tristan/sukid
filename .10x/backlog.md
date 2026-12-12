# Backlog

Ideas kept for later, from the server load and denial-of-service tests of November 2026 (branch
`fix/server-dos`). Nothing here is committed to. Figures come from bots on one laptop (i7-1355U,
turbo on), over localhost: compare them with each other rather than trusting them as capacity.

## Suggested order

1. Open the pull request for `fix/server-dos`, and let CI run what couldn't run locally
   (`cargo-deny`).
2. Play with real people on other machines: how it feels, voice, a real network.
3. Relay fewer voices (set aside for later).
4. Dev switches the server allows (see below).

## Relay fewer voices

Each voice packet goes to every player within earshot, so the cost grows with the square of a
crowd. Total upload measured, IP and UDP headers included, with every bot talking nonstop (an
extreme case):

| Players | Silent | Gathered and talking |
|---|---|---|
| 32 | 6.5 Mbit/s | 39 Mbit/s |
| 64 | 25 Mbit/s | 155 Mbit/s |
| 96 | not measured | 341 Mbit/s |

At 96 gathered and talking, frames were also over the 15.6 ms budget (p99 39 ms).

Idea: send each listener only the 4 to 6 closest voices. The gain is not measured. It changes the
game (some voices go unheard), and who is closest can flicker in a crowd. Worth it for 32 players
or more with voice, mostly on a home connection.

## Dev switches the server allows

Idea from the day and night work (branch `feat/day-night-weather`). Fog, rain and the hour are only
drawn: a modified client can turn them off and see farther, so they must stay cosmetic or the
server must apply their effect (creatures' sight, or not sending far positions at all). We still
want such switches while developing (no fog, frozen hour, forced weather), and players must not
have them. Plan: a server flag (`--dev` / `SUKID_DEV=1`) that the server tells clients on connect;
only then does the client offer the switches. Not done: needs a message or a field in the
handshake, so a `PROTOCOL_REVISION` bump.

## Asked for next (December 2026)

- Respawn on a press of Jump once the death screen's wait is over, instead of automatically.
- Headshots hurt more; a shot in the head kills a zombie.
- Snow that doesn't visibly follow the player: the flakes are a box around the camera.

## Performance, after the first optimization pass

The pass of December 2026 (branch `perf/optimization-pass`) took the easy wins: release profile
and dependencies without debug assertions (wgpu validation), at most 24 bodies, obstacles gathered
once per step, no input written during rollbacks, unchanged transforms left alone, shared character
materials. Left for later, each a bigger change, none measured:

- Send owner-only state (`HorizontalVelocity`, `VerticalVelocity`, `JumpTiming`, `Trigger`) to its
  owner only, then distance-based interest management.
- A bindless `RetroMaterial`: the city's batches are one draw per material and zone.
- Rain and snow as one mesh animated in the shader instead of 1,700 entities, which exist even
  in clear weather (`--diagnostics`' census lists them).
- Bevy's CPU batching (`NoIndirectDrawing` on the camera) roughly halved the frame time in a few
  runs on an Iris Xe, but the runs were disturbed: measure it again before adopting it. Light
  clustering can't be switched off (`ClusterConfig::None` fails the mesh bind group).
- Per-cell lamp lists for `retro.wesl`'s dynamic lighting (it loops over every lamp per vertex).
- Cutting the city's zones past the haze: it stops at 90 %, so far scenery still shows and a cut
  would be seen. The zones have two levels of detail instead (December 2026).
- Lighter characters far away (a decimated `character.glb`), and occlusion culling (needs a depth
  prepass for `RetroMaterial`; 80 m zones are rarely hidden whole).
- At 2560x1600 on an Iris Xe the town square ran at 36 to 43 FPS after the second pass: profile
  (Tracy) before guessing more. Only the last pass (stretching both 448-line pictures, with the
  composite filter) works at the window's size.
- Avian's `parallel` feature on the server, and fewer substeps, once measured with the ragdoll tests.
- Quantized `Heading` and `Orientation`.

## Not planned

- Attacks from many addresses (8 are enough to hold every token handshake) and heavy UDP floods
  (frames over budget from about 10 000 junk datagrams per second, while they last): a public
  server needs protection in front of it (host, firewall, anti-DDoS).
- 96 players: the default limit is 32.

## Not tested yet

Real players, a second machine, the internet, how latency feels (smoothness, position
corrections), sessions longer than 15 minutes.
