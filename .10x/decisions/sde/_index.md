# SDE — built so far

## [DISCOVERED] Current game — 2026-11-26

- Menu → connect token over TCP → netcode over UDP → arena.
- WASD/arrows move, mouse look, wheel zoom, Esc pause; server clamps players to the 50×50 m floor.
- HUD shows a controls reminder and online count / ping.
- No health, damage, combat, death or scoring exists.

## Features

- [health-and-damage](health-and-damage.md) — `Health` replicated from the server, local HUD life bar; no damage source yet.
