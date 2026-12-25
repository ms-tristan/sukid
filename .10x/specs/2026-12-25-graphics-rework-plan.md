# Graphics rework: the plan

Status: phase 0 is built, on its branch. The rest waits for a go-ahead.

## Where it goes

Keep the PS2-era frame (448 lines, small textures, low-poly models) and light it like a film, then print it like a
lithograph: every zone has three inks and lamps of its own colour, two hues set against each other. One rule
of light for everything, so that shadows agree.

## Phase 0: the base (done)

| What was wrong | What replaces it |
|---|---|
| Three kinds of shadow: baked in vertices, discs under bodies, none for lamps | One rule per pixel. The sun and the moon have a shadow map, each lamp has a tile of rays cast when the map loads, bodies stop every light as soft capsules |
| Lamps as glowing spheres | Cones by kind of lamp, a bulb in the colour of its light, air that glows around it, hidden lamps washing ceilings |
| One colour filter for the whole game | A mood per zone (`game/print.rs`): eleven of them, eased from one to the next |
| Flat surfaces | Gloss and relief per texture, mirrors on polished floors, puddles when it rains, dirt |
| Textures of 64 to 128 px | The same photographs at 256 px, and glazed tiles and marble |
| Stations all alike | Four lines (Malachite, Ruby, Cobalt, Amber), each with its name, stone and lamps; kiosks and soda machines that light the platform |
| A train car of bare boxes | The same car with frames, straps, plafonds, advertisements, a line map |

## What is left, in order

Order: what players look at the most, first. Each phase ends with pictures before and after, the tests, and frame
times on a release build.

1. **Hands, players, creatures.** The robot (728 triangles), the zombie (2,788), the Listener (2,266), the cat and the
   pigeon, the held items (bat, hammer, pistol, rifle, spray can) and the arms seen in first person. Same skeletons and
   clips: only the meshes and their materials change.
2. **The tunnels and what furnishes them.** The bench (36 triangles), the tunnel lamp, the kiosk, bins, signals, switches,
   buffer stops, cables; printed posters; one lit scene per module (a workers' camp, a flooded niche, a shrine),
   so that no two stretches feel the same.
3. **Props.** The seventeen kinds: crates (72 triangles), barrels (144), the engine, the lamp, the samovar. Bevels, labels, wear, and
   a light in each that can have one.
4. **Kedrovy.** The panel block, the shop, the garages, the boiler house, the trees (about 250 triangles each), the vehicles.
   Shop windows, a cinema's neon, chimney smoke lit from below.
5. **The town square.** Fifteen houses, the trees, the stalls: strings of bulbs over the market, lit shop windows.
6. **The sky, the effects, the interface.** Stars, a moon, an aurora over Kedrovy; fire, smoke, water and rain in the same light;
   menus and HUD in the zone's inks.

## What it takes

Working time of the assistant, judged from phase 0 (about 1 h 15): phase 1, 1 h 15; phase 2, 1 h; phase 3, 45 min; phase 4,
1 h 30 (its parts have to keep their order); phase 5, 1 h; phase 6, 1 h. About six hours and a half in all.

What phase 0 costs, on an Iris Xe (GPU time of a frame, off screen, development build; the old renderer wasn't measured):

| | 448 lines (the default) | 1600 lines (the display's own) |
|---|---|---|
| Stations | 6.1 to 6.8 ms | |
| Brick tunnel | 7.9 ms | |
| Kedrovy | 5.5 to 11.7 ms | |
| Town | 7.0 to 10.8 ms | |
| All of them | 5.5 to 11.7 ms | 19 to 49 ms, most of it the world's pass |

Lamps' shadows are cast when a map loads: 20 ms for the town's 25 lamps, up to 150 ms for the tunnels' 240. The train's car went
from 2,716 triangles to 12,092.

Still to measure: frame times of a release build in a window, with other players and a horde.

## What constrains it

- Kedrovy is broken apart into parts that name pieces of a fixture by their number: a rebuilt fixture must keep the
  order of its pieces, or the map is broken apart again.
- What only players see (beams, signs, cornices) is drawn and never collided: the rules, the bots' ways and the
  end-to-end test don't change. Colliders change only where a model's outline does.
- A change to the car, to a tunnel module or to how stations are dressed changes the protocol: client and server ship
  together.
- The introduction tells its story with paint and light: walk it after every phase.
- A train doesn't stop the lamps' light yet (bodies and walls do): to do with phase 2.
