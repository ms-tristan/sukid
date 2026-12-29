# Sukid — Rules and details of the game

> Design document, being written, with the headings of [Marius's](../marius/Rules_and_details.md).
> What is decided and what isn't is in the [Decision log](Decisions.md). *In the game today* describes what is built, which isn't always a decision.

This document says **how the game is played**. The world and its history are in [Story and lore](Story_and_lore.md).

---

## 1. Game loop

1. **The awakening.** The whole team plays the introduction together, once per journey, and leaves it with the train that will be theirs. Whoever joins later wakes in that train.
2. **Going on.** The train's battery and the robots' own drain all the time: staying is losing.
3. **Having to stop.** To find a battery, or because a tunnel is obstructed: the team gets off and fetches what clears it from the nearest station.
4. **Finding the way.** A map, to be found, says where to go. Small side branches are worth the detour.
5. **Trading.** Parts taken from the zombie robots pay the merchant, whose car comes and couples to the train.
6. **Arriving.** After several legs, the distant city.
7. **Losing.** The train is flat and everybody is down: the game is over. Everything starts again, on a new journey with new tunnels.

**Solo or multiplayer**: one server runs for one team and one saved game: "someone has a save, and friends join". It is still a separate server until the infrastructure is decided. Balancing solo play: *not discussed*.

---

## 2. The robot (player)

- **Battery system.** The robot's battery drains constantly, from its very first step, to make players come back to their train rather than linger. Flat, the robot goes down. It recharges at a place made for it in the train, which takes from the train's battery.
- **Giving battery.** A player gives some of its own to another by holding the use key on it, with an animation, even if the other is down. A robot that is down for lack of battery must be given some before it can be revived. One can give to the last of it, as a sacrifice, but not to someone whose battery is full.
- **Never stuck.** Nobody is held in place while charging, giving or being given.
- **Limbs and customisation.** *Not discussed.*
- **Inventory system.** *Not discussed. In the game today:* 5 slots, and the ammunition carried.
- **Being down.** A player who is down can force its own death rather than wait. *In the game today:* a teammate has 60 seconds to revive it, holding the jump button gives up, and who dies comes back in the train without what it carried.

*Figures in the game today:* a robot's battery lasts 12 minutes, and recharges in 20 seconds for 6 % of the train's.

---

## 3. The train

**One train per team**, which gets longer if the team adds cars to it.

- **A pathetic start.** The first train must be truly pathetic: "perhaps a mere shell with an engine that requires manual pushing (reminiscent of a Wild West handcar)". What it is exactly is still to be settled.
- **Improving it.** It is upgraded little by little, and the progress must be felt. What the improvements are and what they cost: *not discussed*.
- **Its battery.** It drains constantly, and forces players to go on and look for new sources of energy. Robots recharge from it, and each return from the dead takes some of it.
- **Its lamps tell.** The lower its battery, the more its lights flicker.
- **Flat.** Nobody comes back from the dead until it has power again. *In the game today:* its engine stops, its lights go out, and it can still be pushed by hand.
- **Damage and repairs.** *Not discussed. In the game today:* its windows break, by players' shots and blows, and nothing else of it does.
- **Decorations.** *Not discussed. In the game today:* armchairs, lamps, plants, a bear and gnomes, carried aboard.

*Figures in the game today:* a full battery lights a car for 40 minutes, or drives an engine at full speed for 12. A return from the dead costs 1.2 % of it.

---

## 4. The merchant

- **Who.** Someone from the government.
- **Where.** In a car of their own, which couples to the players' train to sell. Players can't get into it. It is highly detailed and animated: the merchant is seen making an effort, pumping a lever, to bring the car up and dock it.
- **When.** *Not discussed.*
- **If killed**, someone else eventually takes their place.
- **Currency.** Parts, a new thing to collect, taken from the zombie robots. A second currency: *not discussed*.
- **What they sell, and prices.** *Not discussed.*

---

## 5. The zombie robots (enemies and mobs)

- **Style.** Old, outdated robots, with distorted 8-bit sounds. Zombies and bosses alike.
- **They climb** over small ledges.
- **What they leave.** Parts, the currency.
- **Types, and rising power.** *Not discussed. In the game today:* one zombie, with three looks, and the Listener, which is blind and hunts by ear. The horde grows with each wave and with the number of players, not with distance.
- **Damaging the train.** *Not discussed. In the game today:* they beat on its windows without breaking them, and climb in by an open door or a window already broken.
- **Where they come from.** *Not discussed. In the game today:* the horde comes from the surface alone, down the stairs of the station where the train stays. At a station without such stairs, none comes.

---

## 6. The stations

### The rules

No rule was decided for every station, but one: **nothing that is taken, broken or used up ever comes back**, there or anywhere. Here is what holds in the game today, in the order of [Marius's ten rules](../marius/Rules_and_details.md#6-the-stations):

1. **A platform and a track.** Yes.
2. **A way on foot.** Yes: rooms, corridors, sometimes stairs up to the surface.
3. **Something to take and something to fear.** To take, yes: every station has a technical room, with a battery and a barrel. To fear, no: some stations are safe.
4. **Zombie robots from everywhere.** No: from the surface alone.
5. **The train is exposed.** Partly: whoever is in it can be reached, the train itself isn't damaged.
6. **The merchant doesn't stay there.** Nothing is built yet.
7. **Sometimes, current.** No: no station recharges anything. The train's battery is replaced by another one, dragged down to it.
8. **Each has its own face.** Yes: its line's colours, and rooms that vary.
9. **Difficulty rises with distance.** No.
10. **After it, there is another.** No: lines have ends, and the journey has one, the city.

### The missions

The team has two reasons to stop: **no battery left**, or **an obstructed tunnel**, for which something must be fetched from the nearest station. Missions of each station's own: *not discussed*.

*In the game today:* rocks block some tunnels, and an explosive barrel from the station before them clears them for good. In the town, an engine is to be dragged down to the train.

---

## To be settled

- **The first train**: a bare shell pushed by hand, or an open handcar with a pump? See the proposal in the [Decision log](Decisions.md#proposal-to-be-confirmed).
- **Improvements of the train**: which, found or bought, at what price?
- **The merchant**: how often, where, and what do they sell?
- **The bosses**: which, where, and how many?
- **The legs**: how many before the city, and what changes from one to the next?
