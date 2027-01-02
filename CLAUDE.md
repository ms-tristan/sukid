# Sukid

Online first-person 3D game: Rust workspace with Bevy 0.20, Lightyear 0.31 (netcode) and
Avian 0.8 (physics). The server is authoritative; clients predict their own player.

## Crates

- `crates/shared` (`sukid_shared`): everything both sides must agree on: protocol, movement
  rules (`player::step`, with `jump`, `slide` and `climb`), props, items (guns, rounds, reloads),
  inventory, supplies (`pickups`), robots' `upgrades`, explosions, creatures (`npc`), ragdoll skeletons, doors, glass,
  vehicles, trains (`train`, the car's layout in `trains/`, their `decorations`), the map (`map`,
  files in `maps/`) and its `arena`, the fixtures' layouts and parts (`fixtures/`), the metro's
  tunnel modules (`city/tunnel`, files in `tunnels/`), auth wire format, constants.
- `crates/server` (`sukid_server`): headless authoritative server. Library + small `main.rs`.
- `crates/client` (`sukid_client`): game client (menus, rendering, audio, HUD). Library + small
  `main.rs`. `ClientNetworkPlugin` runs headless, which the end-to-end test uses.
- `crates/editor` (`sukid_editor`): the map editor, a third binary (`editor`). It reuses the
  client's drawing of a map through `sukid_client::scene` and edits a `Map`, which it saves as the
  RON the server loads. It only places what the game's code defines (the drawer is
  `catalog.rs`): no gameplay logic lives in it, and nothing in `shared` or `server` depends on it.
- `vendor/lightyear_udp`: patched copy of the dependency, outside the workspace (see
  `vendor/README.md`: reapply or drop the patch when upgrading Lightyear).

## Commands

```sh
cargo run -p sukid_server                     # 0.0.0.0:7777, UDP game + TCP tokens; goes on with the game in ./save, or starts a journey
cargo run -p sukid_client                     # menu; `-- --connect` joins 127.0.0.1:7777
cargo run --release -p sukid_client           # judge FPS only on a release build
cargo run --release -p sukid_client -- --diagnostics  # frame times and a census of what the world holds
cargo run -p sukid_editor                     # map editor; `-- <map>` opens a .sukmap or .ron map
cargo run -p sukid_server -- --map crates/shared/maps/kedrovy.sukmap   # the winter map
cargo run -p sukid_server -- --map crates/shared/maps/mall.sukmap      # the department store
cargo run -p sukid_server -- --map crates/shared/maps/outpost.ron      # a station under a snowfield
cargo run -p sukid_client --example photo -- <map> <shots.ron> <dir>  # look at a map, no input
cargo run -p sukid_client --example play -- <scene.ron> <dir>  # play a scene off screen, pictures of it (`inhabited: true` keeps the map's creatures)
cargo run -p sukid_shared --example break_apart -- <map> [kinds]      # fixtures into parts
cargo run -p sukid_shared --example refit -- <map> <Kind> <x> <z> old.ron [--write]  # a rebuilt fixture, in parts
cargo run -p sukid_shared --example mall              # writes the department store's map, after building its fixture (univermag)
cargo run -p sukid_shared --example tunnel_modules [-- map]  # lays out the tunnel modules, maps/tunnels.ron
cargo run -p sukid_shared --example tunnel_modules -- introduction  # rebuilds the introduction's level (`-- gate`: the sealed gate's chamber)
cargo run -p sukid_shared --example tunnel_network -- <seed> <dir>  # a network from a seed: SVG + map
cargo run -p sukid_server -- --seed 3 --save /tmp/sukid      # a new game's network, Kedrovy and the store over two stations (`--map` saves nothing without `--save`)
blender -b --factory-startup --python tools/blender/fixtures/build.py [-- names]  # fixtures, doors, handles, train_car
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
- **Clients only send inputs** (`PlayerInput`, 8 or 9 bytes, quantized: its buttons are bits, whose
  unknown ones decoding rejects), plus what players say: chat
  text, emote requests and voice packets, as messages. The server validates every input and
  message and decides every action (reach, strength, cooldowns, inventory, who spoke). Never trust
  a value from the client that the server can compute. Messages from clients are rate-limited
  (`server/allowance.rs`): give a new kind its own allowance.
- **Bump `PROTOCOL_REVISION`** in `crates/shared/src/config.rs` whenever the wire format or a
  replicated component changes incompatibly. The `Protocol` workflow fails a PR that changes
  `shared/src/protocol.rs` or `auth.rs` without it, unless labelled `protocol-compatible`.
- **The server never panics outside tests**: `unwrap`/`expect` are denied in `sukid_server`
  (a panic stops the game for every player). Return or log the error instead.
- **Only the server hurts and kills.** `Health` and `Life` (players' and creatures') are written by
  `server/combat.rs` alone: a creature's blow is a `Strike`, a barrel's blast a `Blast`, first aid
  a `Heal`, messages for it to apply.
  Hits against players are lag-compensated there (bounded rewind): keep new hits going through it.
  Anything that stops a dead player belongs in shared code that checks `Life`, which the owner
  predicts for that reason.
- **A downed player is not alive, nor dead.** `Life::Downed` (`combat/downed.rs`) fails `is_alive()`,
  so every rule leaves it alone; what it may still do (talk, look around, give up by holding Jump) checks
  `death()` instead.
  Its `Position` stays where it fell: where it really is, is its body (`ragdolls::Bodies`), which
  players carry. A test that kills a player with another connected puts it down first.
- **Every new gameplay action gets an assertion in the end-to-end test**
  (`crates/client/tests/end_to_end/`, one module per topic, the harness in `harness.rs`): it
  proves the server accepts it and clients see it.
- **No `unsafe`** (`unsafe_code = "forbid"` in the workspace lints).
- **MSRV is `rust-version` in `Cargo.toml` (1.97.1)**: CI checks it, don't use newer std APIs.
- **The terrain is part of the map.** `Map::terrain` is a grid of heights (cm, never below the old
  flat floor at 0, at most `MAX_SAMPLES`; each cell also says what it is painted with).
  Only `Arena` reads it for the rules (`floor`, `ground`, `ground_normal`, `surface_below`), and
  its triangles are the collision shape (`Arena::relief`, a body of its own: a compound can't hold
  a mesh) and the drawn mesh, so they can't disagree. What the city builds stands on the ground
  under its foot (`CityBuilder::stand_on_ground_at`); anything that assumes the floor is at y = 0
  must go through the arena instead.
- **A new map starts from the map bible** (`docs/map-bible.md`): read it whole before designing, building or reworking
  a map. It says what a map needs (one idea, a way through found without being told, something new, its rhythm, a film's
  light, real textures and sounds), the sizes to build with, the choices not to reopen, and the list to go through before
  calling it done. What the user asks for wins over it.
- **The map is data, not a global.** `Map` (RON, `crates/shared/maps/`) is a resource; `LoadMap`
  inserts it with the `Arena` built from it, and editing it rebuilds the arena (and the server's
  city body, the client's scenery). Rules take `&Arena` / `Res<Arena>`; tests use
  `Map::empty` when the city doesn't matter. The server sends its map as a `MapPack` (`pack.rs`: the
  RON plus the assets it brings, deflated) right after the connect token, as a blob: the client
  never loads its own.
- **The editor is an interface, not a rules engine.** A new kind of prop, item, creature or element
  gets its card in `crates/editor/src/catalog.rs` (and a pictogram in `ui/icons.rs` if it isn't a
  prop or a creature), and an element its `footprint.rs` entry; a new `PartShape` its fields in
  `ui/part_fields.rs` (and a `PartCard` if it is placed by hand). What can't be moved, turned or
  scaled says why (`gizmo::limitation`). Things are named by stable `Id`s (`document/identity.rs`), never by their place in a list: the
  ids live with the lists and in the undo history. The selection is a set (`state::Selected`: the last one
  chosen is the primary): anything acting on it takes a slice, and `document/group.rs` does to
  several what `document/items.rs` does to one. Logic lives in plain functions with unit tests (document,
  gizmo `drag`, camera math, brushes, picking, `validate`); the panels in `ui/` only draw. Letter
  shortcuts use logical keys (`ButtonInput<Key>`, see `interaction::letter`) so AZERTY works; keep
  every `.rs` file under 1,000 lines.
- **Fixtures are one source.** A building or piece of furniture of the game is a Blender script in
  `tools/blender/fixtures/models/` (the kit `kit.py`, walls/stairs in `arch.py`): the same call
  draws a box and writes its collider, so never hand-copy collider sizes from a model. The script
  writes the `.glb` (client) and the layout `.ron` (shared), and the same piece by piece
  (`pieces.py`: `<name>.parts.ron`, `<name>.parts.glb`): commit them all, rebuild after a change.
  A shape modelled in Sculta is a mesh (`fixtures/meshes/<name>.obj` and the `.sculta` program
  beside it) that a script draws with the kit (`models/metro.py`), its colliders written there.
  The scripts keep design numbers; the kit builds everything `SCALE` (1.15) times bigger, and
  `city::FIXTURE_SCALE` (the doors' leaves, vehicles, Kedrovy's generator) must say the same. A
  placed fixture doesn't scale. Doors are hung by `arch.hang` or `gate`, which close what the leaf leaves
  open (`tests/kedrovy.rs` looks for gaps); a fire is a box of `flame`, which the client draws as one. Stairs are walked as a `Solid::Slope` (treads shallower than a
  body's radius would catch it); doors, lamps, sounds and clips come from the layout too.
- **Maps are made of parts.** A fixture broken apart (`Fixture::broken_apart`, the editor's *Break
  apart*, `examples/break_apart.rs`) becomes `Element::Part`s: absolute positions (not lifted to
  the ground), groups by path in `Map::groups`. They're data, not entities: the server bakes their
  colliders into the city's, the client merges what they draw into the scenery's batches (glass,
  water and swings apart). A box of a glass `Material` is a pane that breaks; water drowns. Keep the
  test that a fixture broken apart builds the same colliders, doors, lamps and sounds as whole.
- **Tunnels are modules.** A tunnel module is a map of parts (`crates/shared/tunnels/`, listed in
  `city/tunnel/catalog.rs` with its `Course`), placed whole by `Element::Module`, absolute like
  parts. Its shells (`PartShape::Bore`) are drawn and collided from the same code (`tunnel/bore.rs`),
  its rails (`PartShape::Rail`, `Arena::rails`) are what trains follow and collide with nothing,
  its portals sit on the floor in the middle of the standard opening (`tunnel::PROFILE`), facing
  out, the entry at its origin facing `-x`. Every portal opens on that profile; a chamber wider
  than a tunnel gets short shells at its portals. `city/tunnel/tests.rs` joins every module to
  every other and drives a car of `tunnel::car`'s size through each: keep them passing, and
  rewrite `maps/tunnels.ron` (`--example tunnel_modules -- map`) after changing a module, which
  `tests/tunnels.rs` walks end to end. The modules' files are part of `PROTOCOL_ID`. A station
  whose stairs reach the surface has an `Opening` part over where they come out
  (`ModuleKind::reaches_the_surface`): a network picks it for its stations to the surface, under
  its snowfield (`network::SURFACE` up, as high as the stairs rise); it lies under a map listed in
  `tests/stations.rs` (which walks it and checks the ground over it, a grown network's too), and
  adding one follows "Stations" in the README.
- **Stations are dressed from the seed** (`city/tunnel/dressing.rs`): the hall of their line
  (`dressing/hall.rs`), rooms, bins and what hangs on the walls, and the camps of dead ends (`dressing/camp.rs`), are parts built after the map's elements on both sides, so nothing there may depend on
  anything but the map. Props in them are `dressing::finds`, few and where they make sense, spawned
  by the server. A change to it changes the city: bump `PROTOCOL_REVISION`.
- **Networks grow from a seed** (`city/tunnel/network`), deterministically on every machine: no
  `rand`, no `HashMap` iteration, no `std` trigonometry in a decision (headings are eighths of a
  turn through an exact table, arcs `libm`, positions snapped to millimetres). A module joins only
  where it overlaps nothing and leaves room for a dead end at each exit. `network/tests.rs` pins
  three seeds' fingerprints: a changed module or rule changes them; look at the networks
  (`--example tunnel_network`) before writing the new ones. Towns (maps made around one station
  with stairs: Kedrovy, the store) are laid over its stations after it grows (`network/towns.rs`), never in
  its growth: their terrains are `Map::patches` (`relief.rs`), which everything reading the ground
  goes through (`Map::relief`, `Arena`), not `Map::terrain` alone. A patch keeps its town's sky,
which clients see and hear while their camera is in it (`SkyClock`): the server's stays the map's.
  A new game has both (`main.rs`, `TOWNS`): few networks have room for the two, so up to `towns::TRIES` are grown; another town
  makes it fewer (measure it).
  The last `relief::FOG` meters of its ground are fog, which stops whoever walks into it from either side
  (`Arena::slowed_by_fog`) and closes the view: nothing to reach lies there, and a town is left by its station alone.
- **What blocks a journey is cleared from the players' side** (`city/tunnel/network/journey.rs`): a rockfall
  (`PropKind::Rockfall`, a prop which `is_fixed`: nothing moves it, trains stop at it) goes with a barrel's blast
  beside it, and each has a station of its own before it, whose technical room has the barrel. Never one on the way to
  a town (the guns are there) nor to the map of the lines. Only a network that begins with the introduction has any,
  with its spurs and its map (`NetworkParams::JOURNEY`): elsewhere, where players start isn't known. Its test plays
  sixty journeys through: anything new in the way needs the same.
- **The sealed gate says one thing, by light alone** (`shared/src/gate.rs`: its places and what feeds what; `server/gate.rs`: fuses held, the
  rise; `client/game/gate.rs`: what is lit): in the dead line before it, wherever there is light there is a fuse that makes it. So nothing there may
  be lit but by a `Circuit`: a lamp added to one of its six modules gets its own by where it is (`Site::circuit`), scenery that shines the nearest
  lamp's; what moves has its own battery. No text, no paint, no arrow (the user's choice), and all three fuses are needed. Its state is read off
  where its props are (a board without its fuse is `SwitchedOff`), never kept elsewhere. The network lays its six modules at once
  (`gate::COURSES`), as the only way past the second station: what it needs stays before it (a test plays two hundred). Its chamber is built by
  `examples/tunnel_modules/gate.rs`, its machines by `tools/blender/fixtures/models/gate.py`, whose numbers `game/gate.rs` repeats.
- **A flashlight is a lamp someone carries** (`client/game/flashlight.rs`, a `Lamp::beam`), on or off by its `Loaded`: it has no shadow map, so its beam
  stops at the wall it is on, and it never lights the air, which is before the very eyes of who holds it.
- **Trains are cars, each a reference frame** (`shared/src/train/`), of a kind (`CarKind`, in its `CarPlace`: ask
  `place.kind` for a layout, a length, a weight, never the metro's `tunnel::car` alone): a car's colliders, doors,
  lamps, couplers and mounts are laid out in its own frame (`CarPlace`) in `trains/car.ron`, which
  `tools/blender/fixtures/models/train.py` writes with its model (rebuild both; a test keeps it in
  `tunnel::car`'s room, and the file is part of `PROTOCOL_ID`). Nothing of a car is baked into the
  city: it is an obstacle of movement (`blocking_cars`) for players and creatures, a kinematic body
  for props, and stops shots in `combat.rs`; anything that collides with the world must meet it
  too. Its doors (`CarDoors`) are the server's, used with the pick-up press, open or shut while it
  stands or moves, and it moves with them open. What a train hits (a track's end, another
  train, a prop or a creature on the track, which it kills) is a `train::Crash`, told to every client. A map stands trains with
  `Element::Train`, snapped to the nearest rail. A train's motion is the server's
  (`train/motion.rs`): players pull it by hand, grabbing a car as they grab a prop (`grabs.rs`
  starts the grab, `trains.rs` pulls); stations' platform middles are `Arena::stops`. The players
have one train for all of them (`trains::Home`: the car their charger is on),
which stands somewhere clear of the map's as the game starts, and couples to any train it runs into, until its coupler's lever lets
go (`Control::Coupler`, `controls::uncouple`); coupled trains run as one
`Block`, their cars keeping their names (passengers know them by them). A car's end doors (`CarDoors::ends`) are open only onto a car
with walls coupled there, so nobody walks out of a train's ends; a player crossing a gangway rides the next
car at once (`player::move_players`). An engine is a prop (`PropKind::Engine`): set on a car's mount, the server holds it there (`trains::seat_props`) and
it drives the block as its `Lever` says (`motion::driven`); grabbed, it comes off. So does a horn
(`PropKind::Horn`) on the bracket outside its front. What a driver works inside (the brake, the horn's button, an end
door's handle) is a `Control` of the car's layout (`train/controls.rs`), aimed at by the same `used_control` on
both sides, done by `trains/controls.rs` to the whole block and shown by `game/driving.rs`: its counters
(`CarControls`, `Blasts`) say what to show, never when (what moves at a coupler: `game/coupling.rs`). A control aimed at wins over a
prop only beside the line (`PropHit::in_front`). At a junction, the
way on is its switch's (`train/switch.rs`), set by a lever by the track: the server moves trains
on its own track (`trains::Line`), never on `Arena::rails()`, whose switches are all straight on.
- **Players' first train is a bare handcar** (`CarKind::Handcar`), which stands ready in the introduction (`Site::handcar`, the last of
  `Arena::trains`): nobody makes it (the user's choice). What is set on it by hand is the charger and a pump, a prop on its mount as an
  engine is, whose handles push it the way who holds one faces (`shared/src/train/pump.rs`). It has no walls
  (`CarKind::is_closed`): nothing shelters on it. The hoist beside it (`server/trains/hoist.rs`) lifts whatever is under its hooks, for
  the fun of it: nothing on the way may need it. `PropKind::Axle` and `Pallet` are props like any other.
  A pump goes on a metro car's engine mount too: no car has an engine by itself. The gears from there to an axle are the car's,
  drawn only (`game/gears.rs`): a gear moved is moved in its chain, whose test meshes them.
- **What a crew finds for its train is a prop on a mount** (`train::seats`: a car may have several of a kind, each held
  turned as it says). What a journey leaves on its rails is placed by `network/journey.rs` (its test plays sixty of them)
  and dressed by `server/trains/wrecks.rs`: a piece is `Bolted` there, which nobody drags. They're at the ends of side
  branches, the metro car too: never on the way, a crew goes and gets them (the user's choice).
- **The mission's engine is one of the map's** (`server/mission.rs`): a map places engines where one may
  lie, and the server keeps a single one as a game starts, never another; without any, the stations' technical rooms have them.
  What it is dragged over must let it: a lip of a few centimetres stops a flat bottom, so what players
  walk down (the stations' stairs) starts a little under what leads to it. The end-to-end test hauls it
  down Kedrovy's.
- **The crew's charger is where it lives** (`PropKind::Charger`, the only one of a journey): a prop carried from the introduction's depot on, from car
  to car. Players wake and come back in it wherever it is (`Berths::free`), as long as it has power, and charge against it;
  let go of on another car's mount, it takes `Home` there. The way out of it is `Traversal::Undocking` (its clip in
  `wake_clips.py`, its eyes in `game/trains.rs`, its harness in `game/charger.rs`: three timings of one movement, changed together).
- **An item that is hit goes off where it lies** (`server/items.rs`, `set_off`): it gets a `LastUse` of its own, as a player who uses one
  has, which `combat.rs`, `noise.rs` and the client's `held_items.rs` read alike, from its middle, along its `-Z`. So a new `UseStyle` works
  from the ground too: nothing that reads a `LastUse` may count on a hand, a `Stance` or a client behind it. What it does is its striker's (`SetOffBy`).
- **Everything runs on batteries** (`shared/src/battery.rs`: how long; `server/trains/battery.rs`: once a second). They're
  props, never items, clipped on the charger (`Charger::batteries`, two at most), which powers the train it is on: no car has a mount for one. All of a train's give to all of
  it, and what it draws goes with the weight of all its cars (`battery::load`, the user's choice): a longer train drains them faster.
  The server alone writes `Charge`, `Charger`, and `Power` (a player's own: it has one
  from its first step, which drains wherever the map has a car, thus a charger). A flat train is `SwitchedOff` on its cars: whatever a
  car does with power asks that. What its cars have left (`Supply`) is told by their lamps faltering, never by a figure on
  the HUD. `Stranded` keeps its dead dead, and all of them stranded is the end of the game. Every
  other station has a battery to be found, the first one to begin with: its technical room. They are rare on purpose. What drains stops while nobody is alive. Nothing about
  power holds a player in place: it charges, gives and is given (`server/giving.rs`) as it walks.
- **No horde comes for a train that stays** (the user's choice: it was removed). Players take their time at a station.
- **Robots' parts are the money** (`ItemKind::Part`, `server/salvage.rs`): what `NpcDefinition::parts` says a body, in one pile, taken by hand, from zombies and their kin alone. They
  stack without a limit (`Loaded` says how many a prop is), stay with the dead, and the merchant takes them only from who buys: nothing buys
  them back, so what gives more of them changes every price (`stall::price`).
- **Upgrades are a player's own, for good** (`shared/src/upgrades.rs`: `Upgrades`, one of each `Upgrade` at most; the user's choice): a kit is a prop
  the merchant sells, put on with the pick-up press (`uses.rs`, `put_on`), kept by who dies, gone with a game over alone. What each does is
  asked of `Upgrades` by the server where it decides that (`combat.rs`: `Vitals::hurt`, through which all damage goes but what kills at once;
  `grabs.rs`, `trains/battery.rs`, `npcs/senses.rs`), never predicted. Its pieces are drawn on the robot's T-pose (`kits.py`) and hung on its
  bones (`client/src/game/upgrades.rs`), players' and bodies' alike: look at them on both, and from a player's own eyes, after a change.
- **The merchant is a car of its own** (`server/trains/merchant.rs`; what both sides agree on, `train/stall.rs`): no `Block` holds it, nothing couples
  to it, nobody gets in. It is there only while called (a `Telephone`, a fixed prop of every other station's `dressing`), and only its
  `Merchant` is saved: which one it is, how long the line is busy. What is bought becomes a prop once it is handed over
  (`HANDOVER`), and what is heavy waits for who stands where it goes (`Stall::is_waiting`, asked by both sides, whose clocks stop
  alike). Clients play it from its `Stall` (`game/merchant.rs`: one `Show`, whose `place` says where each `Part` is at any time, which a
  test runs through): it hands over nothing the server hasn't sold. Its tune is the game's own (`WALTZ` in `generate_sounds.py`), whose
  `TEMPO` its figures keep. It tells of itself by what it does and by its tickets: no menu. It is a clerk in an old street tram, not
  a circus's (the user's choice): varnished wood, two paints, thin lines.
- **Zombies notice who comes near** (`npcs/zombie.rs`), and only packs
  (`Zombie::hunter`) know where players are. They are faster than who walks, slower than who runs, and the bosses are between the two.
  Their blow lands as they touch, and a pack strikes in turn (`Vitals::is_spared`). One down on a track climbs up the platform's edge, or if a train
  is in the way, goes up by the stairs it finds in the arena: a new station needs stairs from its track (a test
  walks them all). Over a network, the population lives in its towns; the stations no
  town is over have a few zombies of their own (`dressing::left`), most of them `Slumped` until a noise or who doesn't crouch wakes them. Whose prey is shut in
  a train beats on its windows (`npcs/siege.rs`, `Activity::Pound`), which never breaks them, and climbs in by a
  broken one.
- **Zombies climb what stops them** (`npcs/locomotion.rs`, `shamble`), by players' own `climb::find`, up to
  `CLIMBED`, never towards what is well under them: they would end up on the wall round a station's stairs. What
  must keep them out is higher than that, and nothing else climbs.
- **The zombies' kin are zombies** (`NpcKind::{Porter, Leech, Crawler}`, `is_zombie`): one mind, `npcs/zombie.rs`, and what tells them apart in `npcs/kin.rs`
  (server: its `Kin` table and what each does by itself) and `game/npcs/kin.rs` (client). Another is a line there and a figure of `tools/blender/kin.py`. The Leech never takes the last
  fifth of a battery, a robot's or a train's (`LOW`: the user's choice), and what it drank comes back when it dies. A Crawler never gets up on a platform and isn't run over; it lies (`NpcKind::stance`).
  A line shows them one at a time, none in its first station (`dressing::strangers`). What throws a player writes its `Momentum` (`Strike::throw`), which its owner predicts.
- **A hall is a place of its own above the ground** (`shared/src/hall.rs`: the box of a `PartShape::Interior`, `Arena::hall`): its
  air, echo and inks (`game/hall.rs`, `print::HALL_DARK` and `HALL_LIT`), its lamps, which wait for its breaker (`needs_power`: not
  signals, lanterns nor flames, which are all one sees by until then), and its creatures, which sleep until it has power (`Me::asleep`).
  Its power is the server's (`server/store.rs`), read off its breaker's `SwitchedOff`, never kept elsewhere. Rain and snow fall
  only through its `gap`. The population appears in none: who is there is the map's.
- **Creatures walk straight, but in a hall** (`npcs/paths.rs`): there, each keeps a `Route` over the points of its floors, worked out from
  the arena as the map loads. Nothing of it is authored: what a body can't step onto is no way, and a test walks fourteen of them.
- **Grandfather Frost sleeps until there is power** (`npcs/frost.rs`), and is walked past before: nothing else may wake him but a blow, which throws his store's breaker. He is slower than who runs. His
  blow's times (`FROST_BLOW`, `FROST_LANDS`) are shared: the client raises his staff by them (`game/npcs/frost.rs`).
- **A flash is seen, not heard** (`noise::Flash`, `Crowd::dazzles`): `Behavior::DAZZLED` says how long it dazzles a kind, 0 for who has no eyes
  (the Listener). `combat.rs` multiplies shots by `DAZZLED_HURT` meanwhile. A flash of the store or of the camera is one burst, never repeated within a third of a second.
- **Noise is a message** (`npcs/noise.rs`): what is loud writes a `Noise` (where, how far it carries), which
  creatures hear through `Crowd::heard`, on their side of the ground. It gives a place, never a player: a zombie
  that goes and looks isn't a `hunter`. A new loud thing writes one. The Listener (`npcs/listener.rs`) knows of
  players only what they do aloud (`NpcDefinition::toughness` and `size` are its own). Its throat's `Scream` is
  the one sound that is fled (`Crowd::frightened`), by hunters too: a behavior that can be frightened asks first.
- **The introduction tells nothing in words** (`shared/src/introduction.rs`: its places, in its module's frame;
  `server/introduction.rs`: its rules): no text, no prompt but a key, and no paint pointing the way (the user's choice): light alone. Its level is built by
  `examples/tunnel_modules/introduction.rs`, not in the editor: rebuild it after moving a place, and keep
  `crates/shared/tests/introduction.rs` walking it, by what players can do alone. What is only seen, and the lamps, are
  in `introduction/dressing.rs`: a lamp over each step of the way (look at it with `play` after a change); its solid
  boxes alone throw shadows. A map with an
  `Introduction` module wakes its players there, trainless, until a first one rides out on its handcar, which is their
  train from then on: that is why `maps/tunnels.ron` has none.
- **Surprises are quiet without zombies** (`server/surprises.rs`): tests run with `Population::none()`, so
  whatever happens by itself in the streets is gated on zombies. The blackout is `Blackout`, one entity.
- **The console is the server's terminal** (`server/console.rs`), never the network: a command goes through
  what the game has (combat's messages, `GameOver`), and `console::run` takes a line for tests to call.
  `godmode` is a movement (`Traversal::Flying`, through everything, predicted as the others are): `combat::spare` keeps who flies whole.
  `reset` ends the game, as a game over does (`saves::GameOver`).
- **One server, one team, one save** (`server/saves.rs`). The whole game is saved, its map with it, and laid over that
  map's again when the server starts. New state that lasts, of the world, a prop, a car, a creature or a player, goes in
  `Game` or what it holds (`#[serde(default)]`): written by `Scene::game`, put back by `lay`, checked there (the file isn't
  trusted: the physics panics on what isn't a number). **Saves outlive the code**: they hold `PropKind`, `ItemKind`, `AmmoKind`,
  `NpcKind` and `Paint` by name, so renaming or removing one, or a field, needs a new version in `Versioned`; its test's V1 file never changes.
  What a new game places must be there by the end of `Startup`, for `lay` to take away: later, it would be there twice. The game stands still while nobody plays (`players::stand_still` pauses `Time<Virtual>`), so
  leaving is no way out: a new timer counts in that time, never in real time. A game over stops the server with `NEW_GAME`, and `main.rs` starts
  another game in the same process; clients join again by themselves (`connection::Rejoin`).
- **Nothing comes back** (the user's choice): what is taken, broken or used up is gone, creatures excepted. Never write a respawn of props.
- **Players move in their frame.** `FramePosition` (the car ridden and the feet in it, or the world)
  is what the owner predicts and rollbacks compare, and what players are drawn from; `Position`
  stays in the world for every other rule and never triggers a rollback. Anything on the server
  that moves a player into another frame (a respawn) writes `FramePosition` too; writing
  `Position` alone is enough on foot. A passenger's input direction is in its car's frame, its aim
  in the world. A car carries whoever is in it or on it, its roof included (`train::carries`);
  getting off, a player keeps the car's speed as its `Momentum` (predicted: kept in the air, worn
  down on the ground, stopped by walls, what it `struck` hurting it in `combat.rs`), and one on a
  roof or in a doorway where the world has no room for it (a tunnel's mouth) is knocked off.
- **Doors** are server entities (`server/doors.rs`) indexed by the arena's doorways; they're
  obstacles of every body's movement (players and creatures) and stop blows and paint, not shots. Using one is the
  pick-up press (`doors::used`; nearest of an item and a door wins). Locked doors never swing; a
  swinging leaf stops at creatures and at players it would pin to a wall, and pushes other players.
  Each try of a shut door is counted (`DoorTries`), and the leaf waits for its latch (`DoorStyle::latch`): clients
  turn the handle meanwhile (`game/handles.rs`), and jerk it if the door stays shut. A handle is a model of its
  own, `handle_<style>`, built around its spindle, which `game/doors.rs` (`handle`) hangs on the leaf.
- **Paint is the server's, kept on what it's on.** A spray can's use is aimed like any item's
  (`combat.rs`, lag-compensated) and made a `Splat` there by `server/paint.rs`: an entity of its
  own, replicated once, in the frame of what it's on (a car, a prop, a body, or the `Canvas` for
  the world), going away with it. Never a list in one component (it would be resent whole). It
  says where the spray landed and which way it went: clients paint it onto what they draw there
  (`game/paint/surface.rs`), never onto colliders, which aren't what is drawn.
- **Glass, water and vehicles are the server's.** Broken panes are one replicated `BrokenPanes` on
  one entity (`server/glass.rs`): a system on both sides copies them into the
  arena (`glass::open_windows`, before players move), which cuts a window out of its wall
  (`glass::cut_windows`) and opens it once broken: movement is predicted through it. Bars across it go
  with it; what is `Pane::backed` (a curtain, a shut door, a mirror's board) stays shut. A car's are bits of its own
  `CarDoors::broken`, whose panes `car.ron` lists. Shots ask `Arena::stops_shot` and
  `train::stops_shot` (through glass and what is thinner than `obstacles::PIERCED`); everything else,
  `raycast` and `nearest`. How a pane breaks is each client's: what sets its `Glass` broken (`game/glass.rs`) leaves
  its teeth in its frame, and `Effects::shatter` drops the rest. Its pieces, teeth and whole panes have the same
  vertex attributes and kind of `DrawDistance`, or the first to break waits for its pipeline. Drowning is a death of `combat.rs`. A vehicle's wear is the server's (`Wear`);
  it goes off through `explosions::detonate`, as barrels do, and stays `Wrecked`. Swings are the
  clients' alone (no rule depends on them).
- **The terrain is the surface's floor, not the underground's.** Inside a tunnel module's box and
  under the terrain (`Arena::is_underground`), bodies stand on the module's floors, and modules
  may go below y = 0; an `Opening` is where there is no ground (its terrain triangles are neither
  drawn nor collided: `Terrain::mesh(holes)`, holes from `city::openings`). Creatures cross
  between the two through openings (`Arena::way`), and the tunnels' air follows the same rule.
  Elsewhere the terrain is never below 0 and is a floor everywhere: Kedrovy's shelter and pits
  are dug into it, every dug slope hidden under a floor or in solid earth (see the garages'
  docstrings).
- **Players are smaller than their model** (`player::SIZE`): what is measured on the character
  (the ragdoll's parts, the camera's sphere, the hand) is scaled by it, and the model is drawn at
  that scale (players, zombies, bodies); speeds, jumps and climbs are not.
- **Bodies stop at ceilings** (`Arena::ceiling`), and a crouching or sliding player stays down
  where a standing body has no room (`player::has_room`). Clips stop bodies only.
- **What a prop does when used is in `PropKind::usage`** (`shared/uses.rs`), and nowhere else: the pick-up press
  writes a `Used`, which a system of the server's `uses.rs` answers, and the client's ring and prompt read the
  same list. No `if kind == ...` in `items.rs`. State that lasts (`SwitchedOff`) goes in `Save`.
- New replicated state: component in `shared/src/protocol.rs`, registered with `replicate` (and
  `predict` if the client simulates it). New props/items/creatures: see "Extending" in the README.
- **Creatures placed by the map** (`Map::creatures`) are spawned once by the server at start
  (`npcs/population.rs`), on top of the population, and aren't replaced when they die.
- **Creatures are server-side behaviors** (`server/npcs/`): a `Behavior` per kind, registered with
  `add_behavior`, sharing senses, locomotion and population. Clients only show them. The end-to-end
  harness starts with `Population::none()`: tests that need creatures ask for them.

## Look and feel: a PS2-era frame, lit like a film

The game keeps a PS2-era open-world game's frame (448 lines, small textures, low-poly models; San Andreas is
the reference for the feel, not for assets) and has a look of its own in it: a lithograph, each zone printed
with its own inks, under a film's lamps. Every visual, audio or UI change must keep that style. See "Look
and sound" in the README.

- **One world material, one light.** Everything in the world is drawn with `RetroMaterial`
  (`game/render.rs`, `retro.wesl`), lit per pixel by one rule: ambient, the sun's shadow map, lamps with
  their own shadows. Nothing bakes light nor fakes a shadow on the side: what moves gets `Stands`, what can be
  seen through casts none. Light sources are `Fullbright` (near a lamp, they take its colour and go out with
  it), glows `Glow`, a mirror `Mirror` (`game/mirrors.rs`: a camera behind the glass, on `RenderLayers` 0 and its own,
  without `Viewer` nor the print; what only mirrors show, the player's own head, is on that layer). Glass is
  `RetroWorld::glass`, whose gloss of 1 makes it reflect (`game/reflections.rs`: at most one picture drawn, every other
  frame, for the two nearest planes of glass). Don't add `StandardMaterial` lighting, Bevy lights, nor a second kind of shadow.
- **The look is `print.rs`.** A zone's inks, air, exposure and lamps' colours are its `Mood`, two colours set
  against each other: tune them there, not in materials. What the picture does after the world is drawn
  (mirrors, corners, inks, bands, lines) is `print.wesl`, one pass; the picture's alpha says how far each pixel is
  (`retro.wesl`'s `FILM`), which a new opaque world shader must write. Red signals and flames keep their colour in
  every zone: they mean something.
- **Light a place as a film would.** A lamp has a reason to be there (a bulb, a sign, a machine, a tube
  hidden behind a ledge), a cone, and dark between it and the next. A station gets its line's colours
  (`dressing/hall.rs`), drawn only: what bodies meet stays the module's.
- **Effects are sprites** of `game/effects.rs` (smoke, flashes, fire, sparks, tracers), fading in
  steps through a few `RetroMaterial`s, marks on the ground are `game/decals.rs`, and those on what is drawn
  (holes, blood and oil on a wall) `game/marks.rs`: no particle systems nor alpha animation per entity. What floats
  (smoke, snow, dust) is `Lighting::Airborne`; a light of a moment is `Effects::light`.
- **Time of day:** `Atmosphere` gives the sun, the sky, the haze and the lamps' hours; nothing is baked for a
  moment. A vertex's alpha says where it is: 0 in the open, 1 under a roof (`render::shelter`), 2 underground
  (`render::below_ground`: what a tunnel module builds under the ground, which the time of day doesn't change).
  Underground the camera sees its zone's air (`atmosphere::Depth`). The weather is the server's (`Sky` message). Snow on the ground is
  `Atmosphere::snow_cover`, rain on it `Atmosphere::rain`: the shader whitens or wets what faces up in the open; a
  map's `permanent_snow` keeps the snow for good. Rain and snow don't fall under a roof (`Arena::is_open_sky`).
- **Lamps go through `Canvas::light`**: their shadows are rays cast from there when the map loads
  (`game/lamp_shadows.rs`), so a lamp inside a solid lights nothing (but the post it stands on). A lamp's
  light comes from its bulb (`render::city_lamps`), and shines towards where the fixture puts its light (`Lamp::aim`); its glow is on the nearest thing that shines
  (`Canvas::glow`, `Material::shines`, `FixtureKind::shining_model`) within 2 m, and without one it has none: a
  lamp needs its bulb, which a test of `render.rs` checks for every fixture, tunnel module and map. What moves
  carries its lamps (`game/carried_lamps.rs`: a train's cars, a standing lamp, a samovar).
- **Draw distances.** A new kind of thing that moves gets a `DrawDistance` of its size on the entity its
  meshes are spawned under (`VISIBILITY_RANGE_DITHER`: keep it in a new world shader).
- **The sky's colors and light come from `game/atmosphere.rs`**, not from individual materials.
- **Textures:** small (64 to 256 px), tiling, at most 256 colors, each with its gloss and relief
  (`Texture::finish`), made by
  `tools/generate_textures.py` (deterministic, standard library only; every material's surface
  from a photograph, graded to its drawn version's colour; drawn only what has none: water,
  clouds, fur, feathers, lit windows, effects' sprites) and loaded through `TextureLibrary`. The city's are projected by position: its models need no UVs.
  What is seen from a step away brings its own (`tools/blender/fixtures/shapes.py`): each board or iron cut from
  another place of its photograph, edges broken, looked at in the game before it is done.
- **Models are low-poly:** 3,000 to 5,500 triangles for a character (7,000 for Grandfather Frost, who is alone), a few thousand for a building, twelve
  for the train's car, where players live, and twenty-four for the merchant's, which stands alone and is looked at closely.
  Lighten heavy models with a script in `tools/blender/`, not by hand.
- **The picture is 448 lines** (`screen.rs`), world and interface alike, stretched smoothly with
  an optional composite filter. Keep the authentic resolution the default.
- **Interface:** laid out on a 448-line canvas (sizes in `px` are lines of that picture), printed as the
  world is: plates of ink, text the colour of paper, thin lines, square corners. Use the `ui.rs` helpers
  (`flat`, `panel`, `sheet` for a menu that is a screen of its own) and the `palette` alone: amber (`ACCENT`)
  is for the one thing that matters, red (`ERROR`) only warns. Colours blend in linear light: a wash of paper is
  a few percent. `DISPLAY_FONT` for titles and big figures. No bevels, gradients, rounded "web" widgets nor blurred
  shadows. Text stays readable at 448 lines (body 14 to 17 px, captions 11 to 12), over snow as in a tunnel: in
  game, it sits on a `PLATE`.
- **The HUD keeps to the bottom corners** (`hud.rs`: `MARGIN`, `Hud`): health and chat on the left, what is in hand
  on the right, the middle and the top for the world. A new part goes with one of those, has `Hud` (it goes while
  paused), and is looked at on snow, in a tunnel, with a gamepad and in 16:9 and 16:10 (`play`). The death screen
  (`death.rs`) is as the user wants it: leave it alone.
- **The main menu's scene is a map of the client's own** (`game/title.rs`): a car on a ring of tunnels, whose
  `Title` lasts while the menu waits (`title::keep`) and goes before the game starts. What it needs drawn that only
  runs `in_state(InGame)` runs with `resource_exists::<Title>` too, and must bear its city going the frame after it
  is built (`try_insert`). Nothing of it is a rule, and nothing red flashes in it. Its key light is the `Beam` that passes
  (`game/beam.rs`), the only light with a visible shaft, black in game: its bulbs stay weak, or the shaft is lost. Its
  ambience (`title_ambience` in `tools/generate_sounds.py`) peaks under full scale at the default volumes: measure it
  again after a change.
- **Loops of the world are a `WorldLoop`** (`audio.rs`), whose volume is set as it should be heard: it has a
  player only while it can be. Never a looping `AudioPlayer` by hand: the audio thread mixes silent and paused
  ones too, and dozens make it late (`Buffer underrun`). A spatial one has a `SpatialAudioSink`, not an `AudioSink`.
- **Sound:** recordings only (no synthesized sound, but Kedrovy's winter ambience, by the user's
  choice; zombies' and the Listener's voices are recordings crushed to an 8-bit chip's), 22 kHz, through the PS-ADPCM round trip and,
  for world sounds, the short reverb of `tools/generate_sounds.py` (voice: 8 kHz, PS-ADPCM on the wire, the same reverb at playback). World sounds are positioned (`PlaySound::at`) and fade with
  `distance_volume`. Underground, the ambience is the tunnels' and the world's sounds play from
  their `sounds/tunnel/` variant (the script writes one for each, the interface's excepted: a new
  world sound needs it). Keep the scripts deterministic and the assets free of third-party licences
  (fonts excepted, under the OFL with their licence files): a recording or photograph is used only
  if public domain (CC0), cut once into `tools/sounds/sources/` or `tools/textures/sources/` and
  listed in its `SOURCES.md`.
- **Check it by eye:** run a server and a client and look at the result (and listen) before
  reporting a visual or audio change as done.

## Style

- `cargo fmt` and `clippy -D warnings` must pass; CI uses the latest stable Rust, whose new lints
  can fail on code that was clean locally.
- Doc comments explain *why*, in full sentences. Keep the existing tone: short, precise, no filler.
- Commits follow Conventional Commits: `feat(client): ...`, `fix(server): ...`, `ci: ...`.
- Dependencies: add them to `[workspace.dependencies]` when shared. `cargo-deny` (`deny.toml`)
  rejects unknown licenses, sources and known vulnerabilities.

## Keep the docs in sync

In the same PR as the change, update what it makes wrong:

- `README.md`: a module, crate or asset folder added, renamed or removed (Architecture), a
  control, flag, env var or setting (Playing, Configuration), a CI job or workflow (Development),
  a gameplay or netcode rule (Features, Netcode, Security, Extending).
- `CLAUDE.md` (this file): a command, crate, invariant, CI behaviour, skill or `.claude/` setting.

Before opening a PR, check the diff against both files. Fix any drift you notice, even if your
change didn't cause it. Keep the existing tone, and don't duplicate the README here.

## CI (`.github/workflows/ci.yml`)

- PRs: fmt, clippy, tests, cargo-deny. main: + MSRV, Linux release build, server image on
  `ghcr.io/ms-tristan/sukid-server`. `v*` tags: + Windows build and a GitHub Release.
- Only main saves Rust caches (they are large); PRs restore them.
- Windows minutes cost double on this private repo: don't add Windows or macOS jobs to PRs.
- Changes touching only docs, `.claude/`, `.10x/`, `tools/` and repo metadata skip the CI
  (`paths-ignore` in `ci.yml`): add a path there only if it never affects the build.
- `protocol.yml`: see the `PROTOCOL_REVISION` rule above.

## Claude Code setup (`.claude/settings.json`)

- A hook runs `rustfmt` on every `.rs` file Claude edits (`.claude/hooks/rustfmt.sh`, needs `jq`).
- Cargo build/test/lint and read-only git/gh commands are pre-approved; force pushes and pushes to
  main are denied. Personal overrides go in `.claude/settings.local.json` (git-ignored).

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

- `.10x/`: specs, ADRs and decision logs from earlier feature work (status in `.10x/status.md`),
  and ideas kept for later (`.10x/backlog.md`).
- `docs/map-bible.md`: the brief to paste when asking for a map, and what whoever makes it must think of.
- `tools/generate_sounds.py`: regenerates the WAV files in `crates/client/assets/sounds`.
- `tools/generate_textures.py`: regenerates the PNG files in `crates/client/assets/textures`.
- `tools/generate_button_font.py`: regenerates `SukidButtons.ttf`, the gamepad symbols. Text that
  names gamepad buttons is written through `ui::GlyphText`.
- `tools/blender/fixtures/shapes.py`: bevelled boards, castings, rods and bolts with texture coordinates of their own, for
  what is seen from a step away (`models/handcar.py`, `models/upgrades.py`, `models/charger.py`, `models/coupling.py`, `models/gears.py`, `models/gate.py`,
  `models/merchant.py`, `models/automata.py`, `models/kits.py`).
- `tools/blender/fixtures/`: builds the fixtures, the doors' leaves and their handles (see the rule above), the trains' cars,
  the handcar's parts, the charger, the merchant's car and its automata, the sealed gate's machines and its fuses, the robots' upgrades.
- `crates/shared/examples/tunnel_modules.rs`: laid the tunnel modules out once (the editor is their
  source since, but the introduction's and the gate's, which it still builds) and writes `maps/tunnels.ron`, which `crates/shared/tests/tunnels.rs` walks.
- `crates/shared/examples/kedrovy.rs`: laid Kedrovy out once, before it was broken apart and its
  river, swings and vehicles were added; the editor is its source since.
  `crates/shared/tests/kedrovy.rs` checks it as players meet it (spawns, props, doors' swings,
  the stairwell, the way into the shelter, every door used from both sides, the river taking who
  wades in before the map's edge, the metro station's stairs up to the street and back), and
  `tests/stations.rs` its station with the outpost's: run them after editing the map.
- `crates/shared/examples/mall.rs`: writes the store's map (`maps/mall.sukmap`), its source with `tools/blender/fixtures/models/univermag.py` (the
  building) and `store.py` (what its shops sell): never the editor. Run it after either. `tests/mall.rs` checks what lies in it, `tests/stations.rs` its stairs.
- `tools/generate_textures.py` also writes Kedrovy's ground textures (`maps/kedrovy_assets/`).
- `tools/blender/lowpoly_character.py`: lightens the character (`blender -b --python ...`).
- `tools/blender/crouch_clips.py`: adds the crouching clips to the character (run it after the
  low-poly script).
- `tools/blender/traversal_clips.py`: adds the slide and climb clips to the character (run it after
  the crouch script).
- `tools/blender/wake_clips.py`: adds the waking clips (up from the floor, out of a charger, a zombie off its wall) to the character (run it after the traversal
  script, whose helpers it imports).
- `tools/blender/listener.py`: builds the Listener (`listener.glb`) on the character's skeleton (run it
  after the character's scripts).
- `tools/blender/frost.py`: builds Grandfather Frost (`frost.glb`) the same way.
- `tools/blender/robot.py`: builds the players' robot (`robot.glb`) on the character's skeleton
  (run it after the character's scripts), `tools/blender/zombie.py` the zombies (`zombie.glb`), `kin.py` their kin
  (`porter.glb`, `leech.glb`, `crawler.glb`), `bodies.py` what they all share. Their materials are zones, coloured in `client/src/game/outfits.rs`: the character itself
  (`character.glb`) is only the source of the clips.
- `tools/blender/items.py`: builds the weapons, the supplies, the camera, the flashlight, the engine, the battery and the horn (`models/items/*.glb`; what moves
  on one is a model of its own, a `Piece` of `models.rs`), each at the size of its
  collider, its zones listed in `client/src/game/models.rs` (`modelled`), where hands go in `held_items.rs`.
- `crates/server/Dockerfile`: packages a prebuilt `server` binary (CI passes it as the context).
