# Ticket 3 (#56): tunnel modules

Status: implemented, not committed. README "Tunnels" and CLAUDE.md "Tunnels are modules" describe
the result; this keeps the decisions and what is left for the next tickets.

## Decisions

- A module is a map of parts (`crates/shared/tunnels/<name>.ron`), edited in the map editor. It
  is listed in `city/tunnel/catalog.rs` with its `Course`, and placed whole by `Element::Module`
  (absolute, at its own height).
- New parts:
  - `Bore` (the shell: the standard profile swept along a stretch, drawn and collided from the
    same code);
  - `Rail` (a stretch, drawn as a track, collides with nothing, in `Arena::rails`);
  - `Portal` (the floor in the middle of the opening, facing out; the entry is at the origin,
    facing -x).
- Lamps can be failing: `flicker`. They aren't baked: the shader adds them and their coronas follow
  the same flicker.
- What a module builds is underground: the sun and the sky hardly light it, and the time of day
  changes nothing of it. The baked alpha gets +4 over the existing +2 of the shelter flag.
- Profile: 7 m wide, crown 5 m, chamfers from 3.8 m, 0.5 m lining. Track centred, rail top 0.2 m
  above the floor.
- Train room (`tunnel::car`): 20 m long, 3.1 m wide, 4 m high, bogies 14 m apart. The platform is
  1.3 m high, its edge 1.65 m from the track.
- Bends: gentle 45° at R 60, tight 90° at R 30.
- Junction: the branch leaves by two opposite turnouts and goes on parallel to the main line,
  9 m aside, out of a rectangular chamber. This replaces the 45° branch of the draft: a
  rectangle floors, ceils and collides exactly. Short shells at a chamber's portals keep every
  opening a tunnel's.
- Dead ends: the rail ends where a train's front stops at the buffer, and drawn-only track goes on
  to the stop.
- Modules are compiled into the binaries, and their files are hashed into `PROTOCOL_ID`.
- Details modelled in Sculta (the lamp, the signal, the buffer stop) are meshes in
  `tools/blender/fixtures/meshes/`, made fixtures by `models/metro.py`, true to size.

## Left for later tickets

- **Ticket 5:**
  - A junction's two exits face the same way, 1 m of earth apart. The network must turn them
    apart and keep what it joins to them from overlapping. The tests join modules in pairs only.
  - The cost of failing lamps grows with the network: every prelit vertex loops over them, with
    no culling by distance. The test map has 21.
- **Ticket 10:** how a train picks its way at a junction.
- **Tickets 5 and 6:** shells and arcs use f32 `sin_cos`. The same build on the same platform
  agrees, but other operating systems' maths libraries might not.
- **Ticket 4 (underground and surface in one world):**
  - What moves (players, props, creatures) is still lit by the sun and the sky in a tunnel.
  - The terrain is the arena's floor everywhere: a tunnel under raised ground needs ticket 4.
- **Editor:** no portal snapping. Modules are placed by typing their pose, or with the
  generator's chain.
