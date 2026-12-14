# Tunnel modules: what ticket 5 (procedural network) builds on

Ticket 3 (#56) made the kit of hand-made tunnel modules. This note is for whoever assembles them
into a network from a seed: what exists, the conventions to follow, and the traps. The README's
*Tunnels* section and CLAUDE.md's *Tunnels are modules* rule say the same more briefly. The
decisions made along the way are in `2026-12-14-tunnel-modules-plan.md`.

## Where things are

| What | Where |
| --- | --- |
| Module files (maps of parts, one per module) | `crates/shared/tunnels/<name>.ron` |
| The catalog: `ModuleKind`, `Course`, `BRANCH_OFFSET` | `crates/shared/src/city/tunnel/catalog.rs` |
| Profile and train constants, `Portal`, `car` | `crates/shared/src/city/tunnel/mod.rs` |
| `Stretch`: a straight line or an arc, the path of a shell or a rail | `city/tunnel/stretch.rs` |
| The shell (drawn faces and colliders, from one function) | `city/tunnel/bore.rs` |
| The drawn track | `city/tunnel/track.rs` |
| The map element placing a module | `crates/shared/src/city/elements/module.rs` (`Element::Module`) |
| Tests of every module, every joint, a train's room | `city/tunnel/tests.rs` |
| The generator that laid the modules out, and the test map | `crates/shared/examples/tunnel_modules.rs`, `maps/tunnels.ron` |
| Walk-through of the test map | `crates/shared/tests/tunnels.rs` |
| End-to-end check (a client rebuilds the same rails and portals) | `crates/client/tests/end_to_end/tunnels.rs` |

## The API a generator uses

```rust
use sukid_shared::city::tunnel::{ModuleKind, Course, Portal, Stretch, BRANCH_OFFSET};
use sukid_shared::city::{Element, Module};

for &kind in ModuleKind::ALL {          // every module, in a fixed order
    kind.course();                      // where its track leads (see below)
    kind.portals();                     // Vec<Portal>, module coordinates: entry first, then exits
    kind.rails();                       // Vec<Stretch>, module coordinates
    kind.extent();                      // (min, max) box around all its parts, module coordinates
}
let next = Module::joined_to(kind, exit_portal);  // placed so its entry meets that exit
next.portals();                                  // in the world: [entry, exit, (branch)]
next.rails();                                    // in the world
map.elements.push(Element::Module(next));
```

- **A network is a `Map` whose elements are `Element::Module`s.** Build it with `LoadMap`, as any
  map. The arena then has `Arena::rails()` (every rail, in map order) and `Arena::portals()`.
  Nothing else is needed for collisions: the shells, platforms and walls come with the modules.
- **`Module` is `{ kind, at: Vec2, height: f32, yaw }`.** The entry portal is at
  `(at.x, height, at.y)`. `height` is absolute, not above the ground. Turning only happens around
  the vertical axis: there are no slopes or grades.
- **Portals** are on the floor, in the middle of the opening. A portal's `yaw` faces *out* of its
  module (`Portal::out()`). A module's entry is at its origin, facing `-x` (yaw π), and its track
  leaves along `+x`. `kind.portals()[0]` is always the entry; the exits follow in file order: for a
  junction, the main line first, then the branch.
- **Yaw convention:** `heading(yaw) = (cos yaw, 0, -sin yaw)`, so a positive yaw or bend turns
  left (from `+x` towards `-z`), as `turn_by` and `Quat::from_rotation_y` do.

## The modules (module coordinates; entry at the origin facing -x)

| Course | Kinds | Exits (position, yaw out) | Length of track |
| --- | --- | --- | --- |
| `Straight` | `StraightShort`, `StraightWorn` | (20, 0, 0), 0 | 20 m |
| `Straight` | `StraightLong`, `StraightBrick` | (40, 0, 0), 0 | 40 m |
| `GentleLeft` | `GentleLeft`, `GentleLeftWorn` | (42.43, 0, -17.57), +45° | 47.1 m (R 60) |
| `GentleRight` | `GentleRight`, `GentleRightWorn` | (42.43, 0, 17.57), -45° | 47.1 m |
| `BendLeft` | `BendLeft`, `BendLeftBrick` | (30, 0, -30), +90° | 47.1 m (R 30) |
| `BendRight` | `BendRight`, `BendRightBrick` | (30, 0, 30), -90° | 47.1 m |
| `JunctionLeft` | `JunctionLeft`, `JunctionLeftWorn` | main (62, 0, 0), 0; branch (62, 0, -9), 0 | 62 m each way |
| `JunctionRight` | `JunctionRight`, `JunctionRightWorn` | main (62, 0, 0), 0; branch (62, 0, 9), 0 | 62 m each way |
| `DeadEnd` | `DeadEndBuffer`, `DeadEndRubble`, `DeadEndBricked` | none: 20 m of shell, then closed | ends before the stop |
| `Station` | `StationSide`, `StationAbandoned` | (80, 0, 0), 0 | 80 m |

Use `Course` to choose a module and pick a variant (same course) from the seed. Don't hard-code
the numbers: read `portals()`, because a module edited in the editor may change length.

### What each kind takes up (for overlap tests)

- **A tunnel's shell** is `HALF_WIDTH + LINING` = 4 m to each side of its track, from 0.5 m below
  its floor to 5.5 m above.
- **A station's hall** reaches 8.5 m to the *right* of its track (`+z` in module coordinates; the
  platform side), and 4 m to the left. It is asymmetric.
- **A junction's chamber** reaches from 4 m on the main line's side to 13 m on the branch side.
  Its two exits are parallel, 9 m apart (`BRANCH_OFFSET`), so their shells have 1 m of earth
  between them. **The network must turn them apart**: what is joined to the main exit and what is
  joined to the branch exit must not overlap. A bend *towards* the other line overlaps at once.
- **`kind.extent()`** is an axis-aligned box in module coordinates, loose for bends (a 90° bend's
  box covers the whole quarter square). For a tight overlap test, use each part's
  `Part::bounds()` (a box turned by its yaw). Or sample the rails and keep a 4 m (8.5 m beside a
  station's platform) corridor around them.
- Joining is gap-free by construction: any exit meets any entry (`Module::joined_to`). Colliders
  of bent shells may reach up to about 0.3 m past a portal into the next module, where its own
  shell already is, the same height: that is not an overlap to reject.

## The track (for ticket 10 too)

- A rail is a `Stretch { start, yaw, length, bend }`: an arc of radius `length / bend` (straight
  when `bend` is 0). Use `point(s)`, `yaw_at(s)`, `end()` and `beside(s, side, up)`.
- Rails chain: one rail's `end()` is the next one's start, to a few millimetres, with the same
  yaw. Match ends within 1 cm and compare yaws modulo 2π. `tests.rs`'s `paths()` and
  `tests/tunnels.rs`'s `main_line()` show how to follow them.
- **A junction:** two rails start at the switch, 6 m in. The main line is listed first; the
  branch is three rails (two opposite turns and a straight). How a train chooses is still open.
- **A dead end:** the rail ends where a train's *front* stops at the buffer: the front bogie at
  the rail's end, the car's 3 m overhang beyond it. Drawn-only track goes on to the stop.
- **The rails' top** is `RAIL_TOP` (0.2 m) above the portal's height.

## Rules a generator must keep

1. **Determinism.** Same seed, same `Map`, on every machine. Use the crate's own `city::rng::Rng`,
   seeded, never `rand` with entropy. Iterate in fixed orders (`ModuleKind::ALL`, `Vec`s; no
   `HashMap` iteration). Arcs and turns use `f32` `sin_cos`: the same build on the same platform
   agrees, but Windows and Linux maths libraries might not. If ticket 6 needs bit-identical
   worlds across operating systems, quantize what the generator decides (snap portal positions
   to millimetres, yaws to multiples of 45°), or use `libm`.
2. **Everything at `y ≥ 0`.** Nothing of the world goes below 0. A tunnel under raised ground is
   ticket 4's problem: the terrain is the arena's floor everywhere today, so a tunnel under higher
   terrain would put its floor below the arena's floor. Generate at one level (for example
   `height: 0.0`, or a datum shared with the surface ticket 4 chooses).
3. **The modules are compiled into both binaries** and hashed into `PROTOCOL_ID` (`config.rs`), so
   a client and a server always have the same ones. The seed (ticket 6) is all that needs to
   travel.
4. **Stations with surface access** (ticket 4) don't exist yet: `Course::Station` is the one
   without stairs. Leave room for a new course or a flag on stations.

## Costs to watch

- **Failing lamps** (`PartShape::Lamp { flicker: true }`) aren't baked. Every prelit vertex of the
  map loops over all of them in the shader, with no distance cut-off (`retro.wesl`,
  `failing_light`). The test map has 21 for about 1 km of line. A big network multiplies them:
  measure (`--diagnostics`), and cull by distance or cap the count if it shows.
- **Lamps in the world buffer:** every lamp of the map is in `RetroWorld`'s buffer, and moving
  things loop over all of them. Modules carry a lamp every 10 m or so.
- **What moves underground** (players, props, creatures) is still lit by the sun and the sky
  (`dynamic_light`): only the shells are baked dark. That is a known follow-up, not ticket 5's.

## Adding modules or variants

Make the map in the editor, or extend `examples/tunnel_modules.rs`. The entry portal goes at the
origin facing -x, every exit is a `Portal` part, the shell is `Bore` parts, the path is `Rail` parts.
Then add one line to `modules!` in `catalog.rs` with its `Course`. The tests check it on their
own:
- its portals say its course;
- its track runs from the entry to every exit;
- every portal opens on the standard profile;
- it joins every other module with no gap;
- a car clears it;
- its floor holds a body up.

Then add it to `CHAIN` in the example and run `cargo run -p sukid_shared --example tunnel_modules
-- map`, so the walk-through covers it. The binaries embed the module files: rebuild after
editing one, and only then rewrite the map.

## Commands

```sh
cargo test -p sukid_shared --lib tunnel                   # module, joint and clearance tests
cargo test -p sukid_shared --test tunnels                 # the test map, walked end to end
cargo run -p sukid_server -- --map crates/shared/maps/tunnels.ron
cargo run -p sukid_client --example photo -- crates/shared/maps/tunnels.ron shots.ron out/
cargo run -p sukid_editor -- crates/shared/tunnels/junction_left.ron
```
