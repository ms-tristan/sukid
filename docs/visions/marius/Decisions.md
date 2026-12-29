# Sukid — Log of design decisions

> Register of the choices made for the game. It is authoritative in case of doubt.
> - **Validated**: decided, binding on the code and the documents.
> - **Proposal**: written in the documents (often added while writing), to be confirmed.
> - **Open**: to be settled.

## Validated

### World and story
- The surface is unlivable: desert, destroyed and poor cities, extreme heat — even a robot can't live there. *(Original document)*
- The government created a modern city, protected from the misery. *(Original document)*
- Humans created robots; the first prototypes escaped their control and live their lives: these are the players. *(Original document)*
- The prototypes' intelligence is unequalled and can't be made again; the humans want them back. *(Original document)*
- Humans created an army of "zombie robots" to look for the prototypes. *(Original document)*
- The zombie robots have a futuristic and frightening style (cyberpsychosis effect of *Cyberpunk*). *(Original document)*
- The player's robot lives underground, in a metro station; it learns that it is wanted and moves from station to station to survive. *(Original document)*
- The zombie robots can come from anywhere, not only from the surface. *(Clarification)*
- The current graphic style (old-school art direction, horror game, PS2 / lithograph) is perfect and doesn't change. *(Decision)*

### Game and player
- Solo or multiplayer, no maximum number of players. *(Original document)*
- The robot has a battery that empties over time, more or less depending on its actions. *(Original document)*
- The robot is made of 6 modifiable limbs (head, right arm, left arm, body, right leg, left leg): skins and customisation with items found. *(Original document)*
- Inventory: 5 items at most on the robot. *(Original document)*

### Team and train
- **One train per team.** *(Clarification)*
- The train has a health system: it can be damaged. *(Original document)*
- The train has an electric engine that runs on a battery: it must sometimes be charged. *(Original document)*
- The train, empty at the start, is modified and improved as each team likes. *(Original document)*
- The train is the robots' home: the robot is attached to it and can recharge its batteries there. *(Original document)*
- The merchant is built into the train (buying items). *(Original document)*

### Merchant and currencies
- The merchant appears after each end of station, during the move to the next station. *(Original document)*
- They sell items, more or less expensive depending on how useful they are. *(Original document)*
- Electronic components (mainly by killing mobs) → improve the robot, arm it, improve and modify the train. *(Original document)*
- Casino tokens (much rarer) → skins for the robot, one per limb (6). *(Original document)*

### Zombie robots
- 4 types: Basic (slow, little damage, first mobs), Ranged (ranged weapons), Big (very slow, a lot of damage), Fast (small, fast, medium damage). *(Original document)*
- As the game goes on, damage and health increase and variants appear. *(Original document)*
- Their goal: find the members of the team and kill them. *(Original document)*
- They can damage the train. *(Original document)*

### Stations
- All stations respect the mandatory rules, **except the first two (the intro)**. *(Original document + clarification)*
- The missions are each station's own and are a matter of design: they aren't rules. *(Clarification)*

### Examples of missions (ideas, not rules)
- Go out to the surface briefly to activate a mechanism. *(Example given)*
- Go on foot to the next station to allow the train to leave the current one. *(Example given)*

## Proposal (to be confirmed)

Everything in [Story and lore](Story_and_lore.md) and [Rules and details](Rules_and_details.md) that isn't listed above under "Validated" is a **proposal made while writing**. In particular:

- The 10 rules of the stations (good for the user, to be fixed word for word).
- The lists "What must be found there, what can be done there" (mandatory / frequent / sometimes / never).
- The examples of missions beyond the two validated ones.
- The integration of the **Listener** as an elite variant of the zombie robots.
- Being down, being helped up by a teammate, and coming back in the train without what was carried.
- The details of the City, of the old metro, of the lines and of the origins of the currencies.
- The details of the merchant: prices that rise with depth, list of goods, battery packs, hull reinforcements.
- The rules of the battery (shutting down at zero, recharging by a teammate, packs), of damage to the train (repair at the merchant's or in a station) and of improvements to the train.

## Open

### Story and lore
- What does the name **Sukid** mean? (Idea: the name of the humans' City.)
- What is the cause of the unlivable surface?
- Is there a final goal, or only holding on?
- Why can't the prototypes' intelligence be made again?
- Who is the merchant?
- Can several teams meet in the same network? Do they fight?
- Who made the prototypes, and what exactly do the traces of the depot tell (drawing, tally marks, grave, red cross)?

### Rules and values
- Exact content of the first two stations (the intro).
- What happens when the train is destroyed?
- Where exactly are casino tokens found?
- How to balance solo play?
- **All the figures**: health and damage of the 4 types of zombie robots, scaling per station, battery drain of the robot and of the train, capacities, merchant's prices, loot, number of mobs per horde, ranges, rates.
- Multiplayer "without a maximum" against the server's current limit (32 by default).
