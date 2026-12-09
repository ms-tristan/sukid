# Kedrovy: a winter night in a Siberian settlement

## Brief

A closed mining settlement in the taiga, at the foot of the mountains, a January night of 1979.
The only road comes from the west, crosses the settlement and goes into the mountain through a
tunnel, towards the mine. A blizzard has closed it at the militia checkpoint. Sodium lamps carve
orange pools out of the blue dark, lit windows say people are home, snow falls, the wind blows.

Small and dense: 176 x 124 m of play, every building can be entered but the substation (locked), nothing
is copied.

## Pillars

1. **Mood first.** Cold blue night, warm light where people live. Light guides the player: a lit
   doorway is a way in.
2. **Verticality for the parkour.** Roofs connect: garages, pipes, the boiler house, the shop, the
   panel block's roof. Every height is chosen from the movement rules (below).
3. **Places to enter.** Stairwell and flats, shop, boiler house, garages, militia post, tunnel,
   and the secret shelter.
4. **Nothing generic.** Each building is its own model, each yard has its own story (a car with
   its bonnet open and a toolbox in the snow, laundry frozen on the line, a snowman).

## Numbers the layout is built on

| Rule | Value | Consequence |
| --- | --- | --- |
| Player | 0.4 m radius, 1.8 m tall | Doors 1.0 x 2.15 m, corridors 1.4 m or more |
| Step up | 0.25 m | Stair risers 0.17 m, treads 0.3 m |
| Jump | 1.33 m | Ceilings bump the head (new ceiling rule), rooms stay 2.7 m or more |
| Climb from standing | 2.3 m | Dumpster (1.4) to shop roof (3.3): yes |
| Climb catching a ledge | about 3.3 m | Garage fronts (3.0): yes; boiler hall (8 m): no |
| Terrain | 16,384 samples | 2.5 m cells over 300 x 240 m: 121 x 97 = 11,737 samples |
| Underground | Nothing below y = 0 | The settlement stands on a **datum of 3.5 m**; the shelter and the pits are dug below it |

## Layout (x east, z south, meters; datum 3.5 m)

```
 z -62 ┌──────────────────── forest edge, rising slope (clip) ────────────────────┐
       │  pines   GARAGES ▤▤▤▤▤▤▤▤ (built into the slope)        BOILER HOUSE ▣  │
       │          [shelter below them]          coal  ═══pipes═══▣    CHIMNEY ●  │
 z -40 │                                                                         │
       │           COURTYARD: hockey box, playground, benches, laundry, Lada    ▲│
       │   pines   ═══════pipes══════════════════════════════════╗              ▲│
 z -24 │           PANEL BLOCK ▥▥▥▥▥ (4 floors, entrances north)  ║            ▲▲│
       │ GAI ▯                                                   ║ pipe arch   ▲▲│ MOUNTAIN
 z   0 │═▮═══ROAD══════bus stop═══════════════════════════════════╬══════════ ◖TUNNEL
       │ barrier          kiosk ▫ phone ▫                       ║          ▲▲▲│
 z  12 │           SHOP ▦ (glass front)   memorial ▲   substation ▪ BARRACK ▦  ▲▲│
       │   dumpster                                                         ▲▲│
 z  40 │   sheds          birches            snow field                         │
       │ ~~~~~~~~~~~~~~~ frozen river (bank, clip on the ice) ~~~~~~~~~~~~~~~~~~ │
 z  62 └─────────────────────────────────────────────────────────────────────────┘
      x -88                                0                                  +88
```

| Place | Where (x, z) | What it gives |
| --- | --- | --- |
| Road | z -5..5, x -150 to the portal at 62.5 | The spine: a long, lit, exposed crossing |
| Militia post (GAI) | (-75, -10.5) | Glazed lookout, barrier, closed road; pistol, rounds, first aid |
| Bus stop, kiosk, phone | (-30..-19.5, 8.5) | Cover by the road, the meeting point |
| Panel block | (-2.5, -20) | Stairwell to the roof, three flats open; the highest walkable roof |
| Courtyard | (-12.5..15, -45..-29) | Open space with low cover: hockey box, playground, laundry |
| Garages | (-47.5, -45), on the 2.5 m grid | Roof runway level with the slope behind; garage 3's pit |
| Shelter (secret) | under the slope behind the garages | Blast door, bunks, radio room, armoury (rifle, rounds), escape |
| Boiler house | (37.5, -32.5) | Hall, catwalk, booth, coal store, fire escape; chimney landmark |
| Heating pipes | x 33.5, over the road at z 0.5 | A walkway 5.2 m up across the road, from the shop's roof |
| Shop "Produkty" | (22.5, 7.5), facing the road | Glass front, counters, back store; roof from the dumpster |
| Memorial | (-7.5, 16) | Obelisk with an eternal flame: a light and a landmark |
| Substation | (46, 14) | Humming brick box, locked |
| Tunnel | portal at x 62.5, 30 m in | Lamps into the dark, an abandoned lorry, a rockfall |
| River | z 45..80 | Frozen, a natural edge |

The barrack of the first sketch was left out: the south side is the memorial's square, gardens
behind wooden fences and the river bank, rather than a building nobody could enter.

## Routes and loops

- **Street loop:** road, bus stop, shop, memorial, substation, pipe arch, boiler house, courtyard,
  panel block, back to the road.
- **Roof loop (parkour):** dumpster to shop roof, shop roof to the pipe arch support, along the
  pipes over the road, down to the coal store roof, along the courtyard pipes to the garages, up
  the slope.
- **Inside the block:** stairwell to every floor, a flat with a balcony over the road, the roof
  hatch; jumping down from the roof onto the pipes.
- **Secret:** a garage with its door ajar, a pit, a steel hatch in the pit, the shelter, an
  emergency exit shaft coming up in the forest: a loop back to the surface.

## Landmarks and sightlines

- The chimney (40 m, red lights) and the tunnel portal's lamps can be seen from everywhere.
- The road is a 140 m sightline: risky to cross, the pipe arch and the bus stop break it.
- The panel block screens the courtyard from the road; the garages screen the forest.

## Lighting

Sodium street lamps (orange) along the road and the yard, incandescent bulbs inside (warm),
fluorescent tubes in the shop and the boiler house (cold). Lit windows on the backdrop blocks only;
the windows of reachable buildings are real openings with glass, some lit from inside.

## Sound

Wind everywhere (the map's ambience), the boiler house's drone, the substation's hum, the tunnel's
draught, a radio in the militia post, water dripping in the shelter, dogs far away.

## Borders

Forest and a slope to the north, the river to the south, the mountain to the east, the closed
road to the west. Invisible walls (player clips) where the terrain could be climbed, set back so
that they're never felt in the open.

## Items, placed where they would be

Pistol and rounds in the militia post, the rifle and rounds in the shelter's armory, the hammer on
the garage bench and in the flat being redone, the bat in a garage, first aid kits on the wall of
the boiler house and in the shelter, a box of rounds in a hunter's flat.

## Technical notes

- Buildings are **fixtures**: Blender models whose collision, doors, lights and sounds are written
  by the same script (one source, no drift). Fixtures turn but don't scale.
- Doors are entities: the server swings them, every body collides with them.
- The `.sukmap` is generated once by an example program, then the editor is its source of truth.

## Polish (2026-12-02), after a first playtest

- **Size.** Everything was felt a little small: the fixtures, the terrain and the layout are built
  1.15 times bigger than the numbers above (the kit's `SCALE`, `FIXTURE_SCALE`); the player and
  the props keep theirs. The coal heap was raised so that the store's roof stays within a climb;
  the garage fronts (3.45 m) are now out of a standing ledge's catch, but a running jump still
  reaches them.
- **Weather.** Snow didn't fall in a joined game (the client got the map before the game started);
  the haze, nearly black, is a cold grey fog now.
- **Sky.** Brought onto main's day and night cycle: the map's own climate (a fixed winter-night
  atmosphere, and a snowfall of its own) gave way to its `MapSky`: 23:00, snowing, kept so
  (`frozen`), the snow staying on the ground (`permanent_snow`). The night, the haze and the flakes
  are main's; what's under a roof stays bare and dry. Unfreeze it in the editor to let the day go by.
- **Doors.** The gates and the blast door opened towards their user and stopped against them: a
  leaf now pushes players aside unless it would pin them to a wall.
- **Pieces.** The buildings and street furniture are broken apart into parts (5,880, in 508
  groups), so that what clips or stands wrong is fixed in the editor piece by piece; trees, rocks
  and the far scenery stay fixtures.
- **The river** is open water, fast, fed by a 22 m waterfall down a gully of the mountain, where the
  river's ice was painted up its side. It takes whoever wades in: the south needs no invisible
  wall.
- **Glass and swings.** Windows break (shots, blows, blasts); a broken window stays as solid as its
  wall. The swings' seats swing when someone walks into them, and only their A-frames stop bodies.
- **Vehicles.** The Zhiguli of garage 3 and the tunnel's lorry are props (remade models), with two
  more cars parked; a blast moves them, and wears them down until they go off and burn.
