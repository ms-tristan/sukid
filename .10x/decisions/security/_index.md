# Security — model

## [DISCOVERED] Security posture — 2026-11-26

- Netcode.io links are encrypted/authenticated; connect tokens are signed with the server private key.
- Server validates inputs: quantized integers, unit-length clamp, arena clamp, `authorize_controlled_targets`.
- New input fields must be bounded/validated and new gameplay state must stay server-authoritative.

## Features

- [health-and-damage](health-and-damage.md) — replicated read-only health; no new attack surface.
