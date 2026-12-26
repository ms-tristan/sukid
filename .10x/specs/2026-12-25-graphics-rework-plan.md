# Graphics rework: the plan

Status (2026-12-26): phase 0 is merged and played. Of phase 1, the robot, the zombies, the weapons and the supplies are
done; the Listener, the cat and the pigeon are left. Of phase 6, the interface and the effects of gunfire, blood and
snow are done; the sky, fire and water are left. Phases 2 to 5 wait for a go-ahead.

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

1. **Hands, players, creatures.** The robot, the zombie, the Listener, the cat and the pigeon, the held items (bat, hammer,
   pistol, rifle, spray can) and the arms seen in first person. Same skeletons and clips: only the meshes and their
   materials change.
2. **The tunnels and what furnishes them.** First the lamps that are there, module by module: moved to where something
   holds them, or taken away, so that light and dark alternate. Then the bench, the tunnel lamp, the kiosk, bins,
   signals, switches, buffer stops, cables; printed posters; one lit scene per module (a workers' camp, a flooded
   niche, a shrine), so that no two stretches feel the same. Trains stop the lamps' light.
3. **Props.** The seventeen kinds: crates, barrels, the engine, the lamp, the samovar, and a light in each that can have one.
4. **Kedrovy.** First its 116 lamps, gone over in the editor: a pool where something happens (a door, a stop, a bench), dark
   between them. Then the panel block, the shop, the garages, the boiler house, the trees, the vehicles; shop windows, a
   cinema's neon, chimney smoke lit from below. The snowfield over a grown network is bare: drifts, pylons, tracks.
5. **The town square.** First its 25 lamps, too few for its size at night. Then the fifteen houses, the trees, the stalls;
   strings of bulbs over the market, lit shop windows.
6. **The sky, the effects, the interface.** Stars, a moon, an aurora over Kedrovy, and the seam in the clouds closed; fire,
   smoke, water and rain in the same light; menus and HUD in the zone's inks.

## What a remade model must be

The train's car sets the standard: edges cut so that they catch the light, parts that hold other parts (frames, hinges,
bolts, brackets), one worn place that says how it is used, two finishes at least (dull and shining). Nothing is a bare box.

| Family | Triangles now | Aimed at | What must be there | Made with |
|---|---|---|---|---|
| Characters | robot 728, zombie 2,788, Listener 2,266 | 2,500 to 3,000 | Hands with fingers, a face that reads at 10 m, painted metal and cloth that shine differently | Blender scripts, on the same skeleton |
| Held items | | 400 to 800 | They fill the screen: grips, screws, engraved marks, worn edges, real gloss | Sculta, then the kit |
| Station and tunnel furniture | bench 36, bins 138, kiosk 445, signal 248 | 300 to 1,000 | Cast feet, slats, glass, lettering | The fixtures' kit |
| Props | crate 72, barrel 144 | 200 to 600 | Planks and nails, hoops and dents, stencilled labels | The kit; Sculta for the engine and the samovar |
| Trees | birch 272, pine 210, fir 248 | 400 to 700 | Trunks that taper, branches in layers, snow lying on them | Blender script |
| Buildings | house 1,128 to 2,876, shop 5,344, block 25,231 | houses 3,000 to 4,000, the others no more than now | Depth in windows, sills, gutters, doorsteps; glass that mirrors | The fixtures' kit |
| Vehicles | car 1,458, lorry 1,592 | 2,500 | Wheel arches, lamps, mirrors, seats behind the glass | Sculta, then the kit |

Textures stay photographs of 256 px and 256 colours, each with its gloss and relief; a model that needs lettering gets a
small sheet of its own.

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

Lamps' shadows are cast when a map loads: 20 ms for the town's 25 lamps, up to 150 ms for the tunnels' 240, 0.5 s for a grown network's
421 (four seeds hold 403 to 440; there is room for 1,024, and past that a lamp doesn't light). The train's car went
from 2,716 triangles to 12,092.

Sixteen zombies around the player took the world's pass from 7.6 to 19 ms, every lamp asking every body for its shadow
in every pixel. Bodies are ruled out four at a time and not at all looked for in light too faint to show it: 13 ms.

Still to measure: frame times of a release build in a window.

## What constrains it

- Kedrovy is broken apart into parts that name pieces of a fixture by their number: a rebuilt fixture must keep the
  order of its pieces, or the map is broken apart again.
- What only players see (beams, signs, cornices) is drawn and never collided: the rules, the bots' ways and the
  end-to-end test don't change. Colliders change only where a model's outline does.
- A change to the car, to a tunnel module or to how stations are dressed changes the protocol: client and server ship
  together.
- The introduction tells its story with paint and light: walk it after every phase.
- A train doesn't stop the lamps' light yet (bodies and walls do): to do with phase 2.
