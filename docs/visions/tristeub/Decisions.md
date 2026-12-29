# Sukid — Log of design decisions

> Register of the choices made for the game, with the statuses of [Marius's log](../marius/Decisions.md).
> - **Validated**: tristeub said it, in their own words. The source is in brackets: *first notes*, *clarification*, *answer* to a question, *decision*, or *project* for a choice written in `CLAUDE.md` before.
> - **Proposal**: in the game without having been discussed, or proposed by Claude: to be confirmed.
> - **Open**: to be settled.

## Validated

### World and story
- The final goal is to reach a distant city. *(First notes)*
- The player is a robot made to kill the zombie robots. *(Clarification)*
- The zombies are robots: outdated, old. *(Answer)*
- The zombies and the bosses get new models, and distorted 8-bit sounds. *(Answer)*
- The merchant is someone from the government. *(Clarification)*
- The introduction explains nothing in words, nor by paint pointing the way: light alone. *(Project)*
- The main menu is animated instead of a still image, in the same style. *(First notes)*

### Game and player
- New players can play the introduction together on the same server. *(Clarification)*
- One server runs for one team, with one save: "someone has a save and friends join him". *(Decision)*
- The whole world is saved, the zombies' positions too: disconnecting together is no way out of a bad situation. *(Decision)*
- Nothing reappears once taken or used. *(Decision)*
- The robot's battery discharges constantly, to make players go back to their train. *(Clarification)*
- It does so from the first step, the introduction included. *(Decision)*
- A robot out of battery goes down. *(Answer)*
- A player can give its battery to another, down or not. A robot without battery must be given some before being revived. *(Decision)*
- One can give everything, as a sacrifice, but not to someone whose battery is full. *(Decision)*
- Nobody is stuck in place while charging or being charged. *(Decision)*
- A player who is down can force its own death. *(First notes)*
- The battery and the health bar are outlined while they fill. *(Decision)*

### Team and train
- **One train per team**, which can get longer if the team adds cars to it. *(Decision)*
- The game begins with a truly pathetic train, "perhaps a mere shell with an engine that requires manual pushing (reminiscent of a Wild West handcar)", for a clear sense of progress as it is upgraded. *(First notes)*
- The train runs on a battery that constantly drains, which forces players to move forward and look for new energy sources. *(First notes)*
- The train has a place where robots recharge, which takes from its battery. *(Clarification)*
- Coming back from the dead takes some of the train's battery too. *(Decision)*
- The train's lights flicker more and more as its battery goes down. *(Decision)*
- Train out of battery + everybody down = game over. *(Answer)*
- A game over resets everything: the game, the map and the train. The team starts again on a new journey. *(Decision)*

### Journey and stations
- The team must sometimes stop to find battery, or because a tunnel is obstructed: it gets off and fetches something from the nearest station. *(Clarification, an idea of tristeub and coworkers)*
- The journey keeps several legs of tunnels. *(Clarification)*
- A map, to be found, says where to go. *(Clarification)*
- Small branches make the tunnels more interesting. *(Clarification)*

### Merchant and currency
- The merchant lives in a separate car, which attaches to the players' train to sell. *(First notes)*
- That car can't be entered. It is highly detailed and animated: the merchant pumps a lever to bring it up and dock it. *(First notes)*
- A merchant who is killed is eventually replaced by someone else. *(First notes)*
- The currency is parts taken from the zombie robots, a new thing to collect. *(Clarification)*

### Zombie robots
- They can climb over small ledges. *(First notes)*

## Proposal (to be confirmed)

### In the game today, never discussed
- The surface is a Siberian winter, with Kedrovy, a mining settlement of 1979.
- The horde comes from the surface alone, and only to stations with stairs up to it.
- Zombies don't break the train's windows, and the train has no health.
- The robot's battery drains at the same rate whatever the robot does.
- Nothing recharges a train's battery: another one is found in a station's technical room, and dragged down.
- A train without power can still be pushed by hand.
- What obstructs a tunnel is a rockfall, which an explosive barrel from the station before it clears.
- Whoever dies comes back without what it carried.
- 32 players at most by default, all in the same team.
- All the figures: durations, costs, waves of the horde.

### Proposed by Claude, waiting for an answer
- **The first train is an open handcar:** small, flat, no roof nor walls, driven by a pump lever, by two players, or more slowly by one. It has a weak lamp, a small battery and a charger. The team leaves the introduction on it, and the metro car is the first big upgrade, found further down the line.
- **The legs are separate networks of tunnels**, one after the other, the city at the end of the last.
- **The horde leaves few parts or none**, or waiting for it would be the best way to get rich.

### Order of work
1. Small fixes, 2. batteries, 3. obstructed tunnels, map and branches: **done**. Then 4. the first train, 5. parts and the merchant, 6. several legs and the city.

## Open

### Story and lore
- What is the city, and why go there?
- Who made the players' robots, and what were the zombie robots made for?
- What does the government want?
- Is the Siberian winter the world of the game?

### Rules and values
- What is the first train, exactly?
- What are the improvements of the train, and what do they cost?
- When does the merchant come, and what do they sell?
- Which bosses?
- How many legs, and what changes from one to the next?
- How to balance solo play?
- Marius's limbs, casino tokens, four types of zombies, missions, battery packs and repairs of the train: none was discussed.
