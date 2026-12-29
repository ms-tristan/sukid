# Comparison with the current game

> Survey of what exists in the code on 27/12/2026, to know what is already there and what is left to do to match [Story and lore](Story_and_lore.md) and [Rules and details of the game](Rules_and_details.md).
>
> *(Translator's note: this survey was made before the merges of 27 and 28 December. The shared train, both batteries and the robot look of the zombies are in the game since. See [the other survey](../tristeub/Comparison_with_the_current_game.md).)*

**Already in place and consistent**
- **Robot players**: robots with coloured plates, one per player, seen in first person.
- **Inventory of 5 slots** (hotbar), plus the ammunition carried.
- **Team members down**: a player without health falls (ragdoll), keeps what it carries, can be helped up by a teammate; otherwise it comes back in its train.
- **The train**: metro cars of the 1970s, bare shells; pushed by hand or by an engine-object with a lever; breakable windows; doors, switches, floor level with the platforms. The car's plan already reserves a place for the **battery** and one for **cargo**.
- **The train as a home**: players respawn in their train; the save keeps what is left there.
- **The stations**: several modules (side platform, abandoned, stairs to the surface), decorated from the seed (rest room, technical room, staff room, kiosk), line colours (Malachite, Ruby, Cobalt, Amber).
- **The silent introduction**: cradles, drawing, tally marks, grave, first robot near an engine, red cross, hoist, barricade to drive through.
- **The zombie robots (base)**: one type of zombie (80 HP, 3 looks), the **Listener** (blind, hunts by noise, leaves its screaming throat), the **horde** that gathers when the train stays at a station, the noise that draws them, the fact that they beat on the train's windows without breaking them.
- **The mood**: PS2, lithograph, one ink per zone, line neon lights in the stations, the surface as a world apart.

**To do or to adapt to match the canon**
- **One train per team**: today each player has its own train, and the trains couple into a block. We must move to a train shared by the team.
- **Surface**: the current game has a Siberian winter of 1979 (Kedrovy) and a snowy plain (outpost) — to be replaced or worked back in through the document's desert surface.
- **Zombie robots**: go from one type to 4 types (Basic, Ranged, Big, Fast) + variants + rising health/damage, and to the futuristic/cyberpsycho look.
- **Origin of the zombie robots**: the current code only brings the horde by the stairs of the stations open to the surface (and never from the tunnels); the canon wants them to be able to appear from everywhere — tunnels, dead ends, corridors, neighbouring stations, surface — at any station.
- **Battery**: the robot's battery (drain depending on actions, recharge in the train) and the train's battery (electric engine, recharge at the stations) — nothing exists yet, although the places are reserved.
- **Damage to the train**: no health points nor repair of the train today (only breakable windows and collisions).
- **Merchant, electronic components, casino tokens, skins per limb (6)**: to be created entirely, with the merchant coming on board between two stations.
- **Improvements and modifications of the train**: only the decorations (armchair, lamp, plant, bear, gnome) exist today.
- **The robot's limbs**: 6 modifiable limbs (skins + customisation with objects found) — today a single plate colour per player.
- **The first two stations**: the current intro leads to the first station; the second is to be defined.
- **Multiplayer**: dedicated server, default limit of 32 players (adjustable) — the documents say "no maximum", to be looked at on the server's side.
