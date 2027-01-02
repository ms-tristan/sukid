<div align="center">

# Sukid

**An online first-person 3D game with an authoritative server and client-side prediction.**

[![CI](https://github.com/ms-tristan/sukid/actions/workflows/ci.yml/badge.svg)](https://github.com/ms-tristan/sukid/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Rust 1.97.1+](https://img.shields.io/badge/rust-1.97.1%2B-orange.svg)](https://www.rust-lang.org)
[![Bevy 0.20](https://img.shields.io/badge/bevy-0.20-232326.svg)](https://bevyengine.org)

</div>

Sukid is built with [Bevy](https://bevyengine.org) 0.20, [Lightyear](https://github.com/cBournhonesque/lightyear)
0.31 and [Avian](https://github.com/avianphysics/avian) 0.8. Players choose a name and join a server
from the main menu, then share an arena where they move around, drag physical props, pick up and use
items (clubs and guns), blow up barrels, and talk: text chat, emotes and proximity voice. Pigeons,
cats and zombies live in the city.

## Contents

- [Features](#features)
- [Getting started](#getting-started)
- [Playing](#playing)
- [The mission](#the-mission)
- [Robots' parts and the merchant](#robots-parts-and-the-merchant)
- [Noise and surprises](#noise-and-surprises)
- [The introduction](#the-introduction)
- [Kedrovy](#kedrovy)
- [The Zarya](#the-zarya)
- [Tunnels](#tunnels)
- [Trains](#trains)
- [Look and sound](#look-and-sound)
- [Map editor](#map-editor)
- [Configuration](#configuration)
- [Deployment](#deployment)
- [Development](#development)
- [Architecture](#architecture)
- [Security](#security)
- [Extending](#extending)
- [License](#license)

## Features

- **Authoritative multiplayer.** The server simulates everything and validates every input;
  clients predict their own player and roll back on disagreement.
- **Physical props.** Players push light props by walking into them, drag them with the crosshair,
  and climb heavy ones. Strength is limited: the steel block can't be moved by hand.
- **Items and inventory.** A five-slot hotbar, items to pick up, throw and use, with predicted
  cooldowns and animations.
- **A flashlight each**, on the bench of the introduction's first room, one of them left on. In hand, it is held out where one looks and the
  use button turns it on and off, with a click; with something else in hand, it stays on the shoulder and still lights the way. Everyone sees
  whose is on, and one put down stays as it was. It has no battery to change (`client/game/flashlight.rs`).
- **Spray paint.** One of each colour lies on the town square, and others turn up in stations' bins. Held down, it sprays a mist and paints whatever it reaches within 2.5 m, half a meter
  at a time, onto the very surfaces drawn there, round their corners: the city, the ground, a
  train's car (the paint rides it), props, players and zombies (on the limb it hit, which it
  follows). A can holds a minute of spraying, and isn't refilled. Everyone sees the paint,
  newcomers too; a player sprayed in the face, looking at the can, has paint over its screen for a
  few seconds, and comes back from the dead clean.
- **Guns and supplies.** A pistol and an automatic rifle, fed from magazines and reloaded from the
  rounds carried (both predicted), with a muzzle flash that lights the place, a bullet's trail, smoke
  out of the barrel, the case thrown out, and holes where rounds land. Boxes of rounds and first aid kits lie around: what is taken is gone.
- **Down, not out.** While a teammate stands, a player without health goes down instead of dying: a
  ragdoll that keeps what it carries, talks and turns its head to look around. Teammates see its name
  over its body, drag it to safety or hide it like any prop, and revive it by holding the pick-up
  button on it for 3 s: it gets up where it lies, with 40 health points. After 60 s
  (`life::BLEED_OUT`), or once nobody stands, it dies for good; holding the jump button gives up, the 60 s
  running out in two (`life::GIVE_UP_TIME`). Alone, a player dies at once; so does
  who a river takes. Creatures leave the downed alone.
- **Damage and death.** Items hurt players (shots are lag-compensated), so do long falls, heavy
  props falling on them, red barrels, which go off when shot and set each other off, and rivers,
  whose current takes whoever wades in too deep. Whoever is hurt bleeds, or sheds oil and sparks if it is a robot, with a thud: a hit never goes unnoticed. The dead leave a ragdoll that stays in the world as a prop (the 24 latest), see their
  death on a fading screen, and after three seconds come back in their train, or at a spawn point, when they press
  Jump (on its release, so that it doesn't also jump there). A shot in the head
  hurts anybody twice as much. A shot that hurts
  someone shows a hitmarker round the crosshair (red for the shot that kills).
- **Slides and climbs.** Crouching while running slides on, feet first, with a low hitbox; steep
  ramps slide players down on their own. Jumping towards a wall within reach climbs onto it, also
  by catching its ledge during a jump. Both are predicted like the rest of the movement.
- **Doors.** Doors swing open away from whoever uses them, stop players, creatures, props and
  shots, and some are locked: their handle jerks, and they rattle. A gate opening towards its user pushes them aside.
  See [Playing](#playing).
- **Glass, swings and vehicles.** Windows and windscreens, the trains' too, break where shots and
  blows go through them and around blasts, for everyone. A pane cracks from a point: its frame keeps a few teeth of
  it, the rest falls in pieces that lie where they land. A broken window lets through whoever climbs
  onto its sill, props and creatures, unless a curtain hangs or a shut door stands behind it. Shots go
  on through glass, doors and thin walls (under 20 cm: a car's sides, a partition). Swings swing when someone walks into them. Cars and
  lorries are heavy props: a blast moves them, shots and blasts wear them down until they go off
  like a barrel and stay burning wrecks.
- **Kedrovy, a winter night.** A second map: a Siberian mining settlement of 1979 under falling
  snow and a slight fog, its panel block, garages, boiler house, shop, militia post and road
  tunnel to be entered, climbed and crossed by the roofs, a forgotten shelter, and a river fed by a
  waterfall. See [Kedrovy](#kedrovy).
- **The Zarya, a department store.** A third map, whose metro stairs come up inside it: three floors of arcades round a
  nave under a broken glass vault, shut on a New Year's Eve and dark since. Its breaker is by the stairs: thrown, it
  lights everything, opens the strongroom and wakes whoever stood before the tree. See [The Zarya](#the-zarya).
- **Metro tunnels.** Hand-made modules of a metro's tunnels (straights, gentle and tight bends,
  junctions, dead ends, a station with no way up), each in variants, which meet at their portals
  in any order: the kit a network is assembled from. Each holds the path its track takes, for the
  trains, and lamps, some of them failing and flickering. See [Tunnels](#tunnels).
- **Trains.** A metro car of the 1970s, stripped to a bare shell: players walk in and around it,
  open and shut its sliding doors a side at a time, and stand on its floor, level with the
  platforms. Each car is a reference frame of its own, coupled to the next at its couplers; a map
  stands trains on its rails, and the players wake in one of their own, the same for all of them; it couples
  to the trains it runs into, which players walk
  through from car to car, and lets go of them by a lever. Players pull a train by hand along the track, its front leading
  through the bends, and it stops at the middle of a platform; an engine, brought down from the town
  over a station, dragged onto a car's mount drives it by itself as its lever says, a brake stops it in a shower of
  sparks, and a horn set on its front sounds from inside. At a junction,
  they set the switch by a lever beside the track, whose rails slide over; and the
  armchairs, lamps and gnomes of Kedrovy's flats decorate it. Who rides it, inside or on its roof, walks,
  runs, jumps and crouches there as on the ground; who steps off a moving train keeps its speed,
  and a tunnel's mouth smashes who rides its roof. See [Trains](#trains).
- **The mission.** Somewhere in the town over the station lies an engine. Players find it, drag it down
  to their train, a pack of zombies on their heels midway, and set it on its mount. See
  [The mission](#the-mission).
- **Blocked tunnels, and a map.** Past the first stations, rocks may block a tunnel: a train stops there, and its
  players go back to a station for the barrel that clears them. A map of the lines, found on a platform, shows
  where; short side branches end at someone's camp, with something worth the trip. See
  [A journey's lines](#a-journeys-lines).
- **The charger, and its batteries.** A crew carries one charger along from the first depot, from train to train: its robots
  wake in it, come back in it, and charge against it, and whatever train it stands on goes on the batteries clipped to its
  back, which drain. Without power, a train is dark, drives nowhere and nobody comes back: players look for another
  battery in the stations. A teammate can give some of its own. See [Batteries](#batteries).
- **Parts, and the merchant.** Zombies are stripped for parts, which pay a government automaton: called from a station's
  telephone, it pumps its old tram up to the platform, bells ringing, and hands over what is bought from its windows,
  [kits that improve a robot for good](#upgrades) among it. See [Robots' parts and the merchant](#robots-parts-and-the-merchant).
- **Noise.** Shots, broken glass, blasts, trains, what falls and who talks draw the dead: hands and bats
  are quiet. In Kedrovy, something hears better than them. See [Noise and surprises](#noise-and-surprises).
- **The introduction.** On a network, who never played wakes without a train, under an old depot, and leaves it
  on a bare handcar, once they have set a pump and a charger on it. Nothing is explained. See [The introduction](#the-introduction).
- **Creatures.** Pigeons peck around the square and fly up to high edges as soon as anything comes
  close; cats stroll, sit and nap, run from running players, and can be petted; zombies wander, or sit slumped in the stations until a train wakes them, then
  run after the player who comes too near and hit it as soon as they touch it. They're hurt like players, and leave a ragdoll too.
  Further down the line, other machines of their series wait: the Porter, the Leech and the Crawler. See [The zombies' kin](#the-zombies-kin).
- **Seen through the eyes.** The camera is in the head of the player's own body, the one the others
  see: looking down shows its chest, arms, legs and feet, playing the same clips. It moves on a
  small sphere around the head (forward over the chest when looking down), so it never enters the
  body, and the head is hidden in its own view only. *Settings → Gameplay → Head bob* steadies it.
- **Animated robots.** Players are robots of rigid parts (their plates in each player's color) on
  the human character's skeleton; zombies are robots too, of an older series: gaunt, rusted, plates and an eye
  missing, the other a small red light, with three looks. Idle, walk, run, jump, crouch, slide, climb
  and waking clips, with footsteps where the feet land, sounding of what they land on (a car's
  steel, snow, loose ground, concrete), shown 1.44 m tall (`player::SIZE`, 0.8 of the model, so that the
  trains and the city feel roomy; zombies too); items sit in the hand, and the arm aims, raises, swings and reaches over the
  clips. Guns are held in both hands, and reloaded by the other one; aimed, they come up to the eyes,
  just under the crosshair. Players' heads look up and down where they look.
- **Names, chat, emotes and voice.** Names float above heads (nobody's health does), and a list of
  the players, with their latency, shows while Tab is held. A text
  chat, five emotes (wave, cheer, point, shrug, dance) and push-to-talk proximity voice: a voice
  comes from the speaker's mouth, fades with the distance, and moves its head.
- **LAN discovery.** The main menu's *Local network* section lists the servers of the local
  network, with their name and player count: click one to join it, no address to type; *Direct
  connect* takes an address. See [Playing](#playing).
- **Day, night and weather.** A day lasts 20 minutes (`--day-minutes`): the sun crosses the sky and
  sets, the moon takes over, the street lamps come on, and it clouds over, rains, fogs
  over or snows now and then, with the sound of the rain (snow falls in silence). The snow whitens the ground
  that faces up (roofs too, the less steep the whiter), then melts away once the weather turns. The
  server keeps the clock and the weather; a map can set the time it starts at, its weather, and keep
  them for good (a night map, a rainy one), and can keep its ground under snow for good, which never melts.
- **Map editor.** A visual editor in its own binary: place buildings, scenery, props, items,
  supplies and creatures from a content drawer, invisible walls and sounds, set where players
  appear, sculpt the terrain with brushes, and choose the time of day and the weather the map starts
  with. Buildings break apart into their parts (each wall, door, lamp, collider), moved, turned and
  sized one by one or by group. It saves the map the server loads. See [Map editor](#map-editor).
- **PS2-era look and sound.** 448-line picture, small palettized textures, a film's light and colours,
  low-poly models, ADPCM-crunched sounds and an interface printed in the same inks.
  See [Look and sound](#look-and-sound).
- **Gamepad support.** PlayStation, Xbox and Nintendo pads, shown with their own buttons: a
  rebindable layout, an item wheel, vibrations, and prompts in the menus.
  See [Gamepad](#gamepad).
- **Keyboard-friendly menus.** Main menu, pause menu and settings (gameplay, bindings, HUD, video,
  audio), all usable without a mouse, with the keyboard or a gamepad.
- **A game that waits for you.** The server saves the whole game of a team, down to the zombies at its heels, and
  goes on from there. Once it is over, a new one starts, on other tunnels. See [Saves](#saves).
- **Secure by default.** Encrypted, signed transport and server-issued connect tokens.
  See [Security](#security).

## Getting started

### Download

Prebuilt Linux and Windows builds are attached to each
[release](https://github.com/ms-tristan/sukid/releases). Extract the archive, then run `server`
and `client` from it: the client expects the `assets` folder next to its executable.

### Build from source

Requirements:

- [Rust](https://rustup.rs) 1.97.1 or later
- On Linux, the development packages for audio, input and windowing. On Debian or Ubuntu:

  ```sh
  sudo apt install pkg-config libasound2-dev libudev-dev libwayland-dev libxkbcommon-dev \
    libx11-dev libxcursor-dev libxi-dev libxrandr-dev
  ```

Then, from the repository root:

```sh
cargo run --release -p sukid_server     # listens on 0.0.0.0:7777
cargo run --release -p sukid_client     # opens the menu: enter your name, then pick a server or type its address
cargo run --release -p sukid_editor     # the map editor (see "Map editor"); not needed to play
```

Start several clients to see each other (on the same network, the server shows up in the menu's
*Local network* section). The first build compiles Bevy and takes a few minutes. Play the release
build: without `--release` our own crates are barely optimized, which is meant for iterating.

## Playing

Controls are rebindable in **Settings → Bindings**: keys, mouse buttons or the wheel, and a gamepad
button.

| Action | Default |
| --- | --- |
| Move, run, jump, crouch | <kbd>WASD</kbd>/arrows, <kbd>Left Shift</kbd>, <kbd>Space</kbd>, <kbd>Left Ctrl</kbd>/<kbd>C</kbd> |
| Jump higher / hop | Hold <kbd>Space</kbd> longer / tap it |
| Slide | Crouch while running (or on a steep ramp) |
| Climb onto a wall | Move towards it and jump |
| Look | Mouse |
| Aim: face the crosshair, raise what you hold, zoom in | Hold right click |
| Use the held item (fire a gun) | Left click |
| Reload the gun in hand | <kbd>R</kbd> |
| Strike with what is in hand, or bare hands | <kbd>F</kbd> |
| Drag a prop, with empty hands | Hold left click |
| Pet a cat, with empty hands | Left click it |
| Pick up the item aimed at, open or close the door, pull the lever, brake the train, sound its horn, switch the lamp, throw the breaker, call or buy from the merchant / throw the held one | <kbd>E</kbd> / <kbd>Z</kbd> |
| Drop the whole stack held | Crouch and <kbd>Z</kbd> |
| Strip a zombie's body of its part | Hold <kbd>E</kbd> on it |
| Revive a downed teammate | Hold <kbd>E</kbd> on its body |
| Give up, downed | Hold <kbd>Space</kbd> |
| Select a hotbar slot | <kbd>1</kbd> to <kbd>5</kbd>, or the wheel |
| Chat: open the line, send it / close it | <kbd>T</kbd>, then <kbd>Enter</kbd> / <kbd>Esc</kbd> |
| Emotes: open the list, play one | <kbd>G</kbd>, then <kbd>1</kbd> to <kbd>5</kbd> |
| Talk to the players around | Hold <kbd>V</kbd> |
| See the list of players | Hold <kbd>Tab</kbd> |
| Pause (resume, settings, or leave the server) | <kbd>Esc</kbd> |

The main menu finds servers in two sections, under your name: **Local network** lists the servers
that answer on the local network, with their name and players (it scrolls when they don't fit). It
refreshes every 2 s while the menu is open, and a server that stops answering disappears after 6 s.
Clicking one fills the address and port and joins. Servers of another version are greyed out and
can't be joined. **Direct connect** takes an address and a port, for servers elsewhere than on the
LAN. <kbd>Page Up</kbd>/<kbd>Page Down</kbd> switch section, and <kbd>Esc</kbd> gives up a
connection in progress.

Keys are physical: they stay at the same place on every keyboard, and are named after a US layout
(on an AZERTY keyboard, <kbd>WASD</kbd> is ZQSD and <kbd>Z</kbd> is the key labelled W).

Names have 1 to 16 letters, digits, spaces and `_-.'`; two players with the same name are told
apart with a number. In the chat, `/wave`, `/cheer`, `/point`, `/shrug` and `/dance` play an emote,
`/help` lists them. Moving, jumping, aiming or using something ends an emote. Voice carries 40 m, as
far as the other sounds; the microphone is only opened the first time push to talk is held, and
closed when leaving the server. While you talk, a microphone lights up beside your health with your
voice's level (red if the microphone can't be opened). *Settings → Audio* chooses the microphone and its volume, shows its
level while push to talk is held (to test it, nothing is sent from the menu), and *Voice chat* turns
the voice chat off altogether.

Hands are empty when the selected slot is. Players lift light props easily, struggle with barrels,
only drag heavy crates, and can't move the steel block. Aiming higher, they heave up the end they hold
of what they drag, a little over half its weight: over a curb. A prop is held by the point aimed at
when grabbed, not by its middle: held by a corner it hangs from it, dragged by an end it turns,
which is how a long one goes through a doorway (pulled sideways by its top, a heavy one tips
over). Heavy props block players and can be climbed on.

The bat, the hammer, the pistol and the rifle hurt players (25, 45, 20 and 14 health points).

The pistol fires once per press (12 rounds a magazine), the rifle as long as the trigger is held
(30 rounds, about ten a second). The rounds for each are carried apart, up to 96 and 240: the
counter in the top right corner shows those in the magazine and those carried. <kbd>R</kbd>
reloads, and so does pulling the trigger of an empty gun; the rounds go in at the end of the reload
(1.1 s for the pistol, 1.6 s for the rifle), if the gun is still in hand. An empty gun with nothing
to reload it clicks. A gun keeps the rounds left in it when it's thrown or dropped, and a new one
comes loaded. An item lying there goes off when a blow or a shot hits it, the way it lies: a gun fires a round of its own (at
whoever is before it, and it may set off another gun), a flashlight turns off or on, a camera flashes, a throat screams, a can
sprays. **Ammunition** boxes (24 pistol and 60 rifle rounds) and **first aid** kits (50
health points) are picked up like items, but only by who needs them. None comes back: they are looked for further on.

Red **barrels** go off when shot. A blast reaches 6 m: it kills within about a meter, hurts less
and less further away, throws the props around, and sets off the barrels it reaches a moment later.
A wall between it and a player shelters it. It clears a **rockfall** within 2.5 m. Falls of more than
about 4.7 m hurt, from about 10 m they kill; a heavy crate or a steel block falling on a player
kills it too. To try them, climb the **drop tower** on the west of the square: a red step marks
every 3 m, the 12 m platform is deadly, and its props can be pushed onto whoever stands on the dark
stone below. From under its 3.6 m ledge, drag the heavy crate down onto yourself.

Jumps are forgiving: you can still jump for about 0.1 s after walking off an edge, and a press up
to about 0.1 s before landing jumps as soon as you land (holding the button jumps again on landing,
too). The longer the button is held, the higher the jump: letting it go while going up halves the
upward speed, so a tap hops about a quarter as high.

Creatures live in the streets. **Pigeons** (5 health points) forage on the square and take off as
soon as anyone or anything comes within 5 m (3 m when perched): they land on the lamps, the
fountains' rims, the drop tower and the training walls. **Cats** (20) stroll near where they live, sit
and nap; a running player within 7 m, or a zombie, sends them running. Walk up to one with empty
hands and click it to pet it: each click is a pat, which everyone sees. **Zombies** (100, tougher than a player's: six pistol shots, or three in the head) come from the
ends of the avenues and run after the player who comes near; as soon as they touch one, they
strike (15 health points), then every 0.8 s. A pack strikes in turn: for 0.3 s after a blow, no other that isn't harder
hurts the same player. They go and see what makes a noise near them, too. What stops them they climb onto, up to 1.4 m
(`npcs/locomotion.rs`): a platform from its track, a crate, the sill of a broken window, not two crates. They go at 5.5 m/s, faster than a player walks: only who runs outpaces them. Who is shut in a train standing at a platform sees them spread along it and beat on its windows
(`server/npcs/siege.rs`); the glass holds, and they come in if the doors open, or climb in by a window that
players or a blast broke. Items, falls of props and falls hurt creatures like players; the dead
leave a ragdoll, and a creature appears again, out of sight, half a minute later.

Slides and climbs are tried out in the **training yard**, on the east of the square. A slide from a
run covers up to about 9 m on flat ground, longer down a slope, shorter up one; it lasts while
crouch is held, until it slows down: letting go stands up at once, running on if run is held.
Jumping ends it too. Aiming and using items work during it. On a slope steep enough for gravity to beat friction (the yard's 35° ramp, not its 12°
one), crouching slides even from standing still. Walls with a red top can be climbed from the
ground (up to 2.3 m above the feet: the 1, 1.6 and 2.2 m ones); the 3 m wall only by catching its
ledge during a jump; the 4 m one is out of reach. A climb needs room for a standing body on top
(a crouching one's is enough on a broken window's sill),
and can't catch a ledge while falling fast. During a climb, the hands hold the edge of the wall,
whatever its height.

**Doors** open with the pick-up button (<kbd>E</kbd>), aimed at within reach: a door opens away
from you (a garage's gate and a shelter's armoured door only open one way), and the same button
shuts it. Nothing goes through a door: players, creatures, props and blows stop at it (shots go through), and a door
doesn't swing through someone standing in its way, it waits. Its handle turns first, then its latch lets it
go: a lever pressed and let go of, a gate's bar thrown, a shelter's wheel spun. A locked door's handle only
jerks, the leaf shudders and rattles, and it stays shut, as one that something blocks does.
Low doors are crouched through: a crouching or sliding player stays down where there's no room to
stand, and a jump stops under a ceiling instead of going through it.

Menus work with the keyboard alone: <kbd>Tab</kbd>/<kbd>Shift+Tab</kbd> or the up/down arrows move
the focus, left/right adjust values and switch tabs (the bindings are a grid: up/down stay in a
column, left/right in a row), <kbd>Enter</kbd>/<kbd>Space</kbd> activate,
<kbd>Esc</kbd> goes back. In the settings, <kbd>Page Up</kbd>/<kbd>Page Down</kbd> change section.

### Gamepad

A gamepad works as soon as it's plugged in, next to the keyboard and mouse; it's ignored while the
game's window isn't focused. While it's the last
thing you touched, the hotbar becomes a small wheel in its corner and the interface
names its buttons instead of keys. The game tells PlayStation, Xbox and Nintendo pads apart by
their maker, or their name for pads made by others, and shows their symbols or letters; unknown
ones are named like Xbox pads (so are pads emulating one). In the menus, a bar or a line says what
each button does.

The default layout follows most shooting games. Buttons are listed by position:

| Action | Xbox | PlayStation | Nintendo |
| --- | --- | --- | --- |
| Move (tilt further to go faster) / look | Left / right stick | Left / right stick | Left / right stick |
| Jump | A | ✕ | B |
| Crouch (press again to stand up) | B | ○ | A |
| Pick up the item aimed at | X | □ | Y |
| Throw the held item | Y | △ | X |
| Run, until you stop (click the stick) | LS | L3 | LS |
| Aim / use the held item or drag a prop | LT / RT | L2 / R2 | ZL / ZR |
| Previous / next hotbar slot | Tap LB / RB | Tap L1 / R1 | Tap L / R |
| Item wheel: point with the right stick, release to take | Hold LB | Hold L1 | Hold L |
| Emotes: open the list (also closes it) | D-pad right | D-pad right | D-pad right |
| Reload the gun in hand | D-pad left | D-pad left | D-pad left |
| Strike with what is in hand, or bare hands | D-pad up | D-pad up | D-pad up |
| See the list of players | Hold View | Hold Share | Hold − |
| Talk to the players around | Hold RS | Hold R3 | Hold RS |
| Pause or resume | Menu | Start | + |
| Menus: move the focus, adjust values (hold to repeat) | D-pad or left stick | D-pad or left stick | D-pad or left stick |
| Menus: activate / go back | A / B | ✕ / ○ | A / B |
| Bindings: unbind the focused one | Y | △ | X |
| Settings: previous / next section | LB / RB | L1 / R1 | L / R |

In the bindings, the reset button only resets the device in use (*Reset gamepad*, or *Reset
keyboard and mouse*), after asking to confirm.

With a gamepad, crouching is always a toggle (players always respawn standing) and a run ends when
you stop; running stands you up, jumping doesn't, and standing up from a slide runs on (the *Hold or toggle* settings are for the
keyboard). A button still held when a menu closes does nothing in game until pressed again. The
sticks, Start and Select (which shows the players) can't be rebound. While a binding waits for a button, Start (or Escape)
cancels, keeping the previous one, and Select (or Delete) unbinds it. Giving an action a button
another one uses asks for confirmation, then swaps the two: the other action gets the previous one
(none if the slot was unbound). On screen, Start is `☰`, Select is `▭` (PlayStation) or `⧉` (Xbox),
Nintendo's are `⊕` and `⊖`, the D-pad `✚` and the left stick `◉`. Typing (chat, name, server
address) needs a keyboard.

*Settings → Gameplay* sets how fast the right stick turns the camera (*Stick sensitivity*), how much the
view follows the head as the body walks (*Head bob*, 50 % by default, 0 % steadies it), and the
dead zone of both sticks (*Stick dead zone*, 20 % by default: raise it if a stick drifts). While it's
what you use, the gamepad vibrates when you get hurt, die, fire a gun or a blast goes off nearby
(*Gamepad vibration*,
0 % turns it off).

## The mission

A train starts without an engine: players push it by hand, or go and find one. Looking at the empty
mount in a car says where to look.

- **The search.** The map says where an engine may lie, by placing engines (in Kedrovy: garage 6's
  workshop, behind its gate; the boiler house's coal store; the road, by the lorry the rockfall
  stopped). When a game starts, one alone is there, at random (`server/mission.rs`).
- **The haul.** It takes both hands, and is dragged: along the streets, over the curbs by heaving up
  its end, down the station's stairs, through a car's doors and onto the mount. A robot takes it
  to the platform in half a minute to two minutes.
- **The pack.** Once it is 25 m from where it lay, zombies come for whoever drags it, from 30 to 50 m
  around, out of sight: six for a player alone, three more for each teammate (`npcs::Pack`), none
  on a server without zombies (`--npcs zombie=0`).
- **The way back.** A player lost for good wakes in the train, without what it carried, and may walk
  back up to the others at once: only the way costs it.
- **It is the only one.** One sunk in the river stays there.

A map which places no engine has no mission: its stations' technical rooms have them.

## Batteries

Everything runs on batteries (`shared/battery.rs`, `server/trains/battery.rs`), and nothing fills a train's.

- **The charger** (`PropKind::Charger`, 45 kg) is the crew's, the only one that works: a prop, which players carry onto a car's
  mount, or stand anywhere. Its **batteries** (`PropKind::Battery`, 80 kg) aren't set on the train but clipped on it, two at
  most: let go of against its back or its sides, one goes in its place, and the pick-up press takes the emptier out
  (`Charger::clips`, `take_out`). It is where the crew lives: set on another car, that one's train is theirs
  (`trains::Home`).
- **The train's power** is that of all the chargers on its cars, whichever they are on, and it drains with the weight of
  all of them (`battery::load`). A full battery lights a train of one metro car for 20 minutes, and lights and drives it
  at full speed for six; two cars drain it twice as fast. The gauge on
  its front says what is left, and so does looking at the charger. From half a battery down (all those of its cars together), its
  lamps falter: now and then, then more and more often, all the time on the last of it, under three flashes a second
  (`client/game/carried_lamps.rs`, from the `Supply` of each car).
- **The robot's** lasts 12 minutes (16 with a [bigger battery](#upgrades)), twice less running or pumping (`battery::EFFORT`), shown in cells under the health bar, outlined
  while they fill (the charger, or a teammate's gift). It charges by standing against the **charger**, its harness coming down
  on its shoulders and its hands on the bar, one robot at a time: 20 seconds from flat to full, for 6 % of a battery, walking
  off whenever it wants. Coils turn and glow behind it, and arcs run round it (`client/game/charger.rs`). Flat,
  the robot goes down where it is. Back from the dead, it has a fifth of its power at least, enough to go on charging,
  which takes 10 % of a battery each time (`battery::REBIRTH`).
- **Given.** A robot gives another its own power by holding the use button on it (`server/giving.rs`): from full to flat in
  ten seconds, to the last of it if it holds on, and then goes down itself. Both walk meanwhile, within an arm's length
  or so of each other. Nobody can give to who is full. A robot down for lack of power can't be revived until it is given a fifth,
  which the same hold does first. Hands held out, an arc and a hum that rises as the other fills say so, the hum at a
  charger too (`client/game/giving.rs`).
- **Flat**, a charger brings nobody back: the dead stay dead (`battery::Stranded`), and its train is dark, its engine stopped.
  It can still be pushed by hand, or pumped.
- **Another** lies in the technical room of every other station, the first one to begin with, to drag down to the charger
  and clip on it. The merchant has one to sell one time in two. The towns have theirs, and there are no others: five or
  six a journey.
- **Game over.** Once nobody is alive and the charger is flat, players have 12 seconds to read it, and it all starts over:
  a new game, from the introduction, on new tunnels (see [Saves](#saves)).

Trains drain only while somebody is alive in the game, and robots from their first step: the charger found in
[the introduction](#the-introduction) charges them once a battery is on it, and who dies before that comes
back with a full one. A map without any train, thus any charger, runs nobody down.

## Robots' parts and the merchant

A zombie leaves one thing: a **part** of its works (its kin more: two for a Leech, three for a Porter, in one pile). Holding the pick-up button on its body for three seconds strips it (`server/salvage.rs`), which
the others nearby hear, and the part falls out, for whoever takes it. Parts stack in a slot, as many as there are; dropping them lets go
of one, dropping them crouched of the whole pile, and who dies leaves them with its body. Each player has its own: a crew that wants
something dear puts its parts together in one player's hands.

They are the money of the **merchant** (`shared/train/stall.rs`, `server/trains/merchant.rs`, `client/game/merchant.rs`), a very old automaton
that the government runs on the line, in an old street tram made over into a shop and a cabinet of curiosities.

- **It is called** from a government telephone, which every other station has, against its back wall. It rings, someone answers, and the merchant comes up
  the track from the dark, one headlamp lit and its bells ringing, pumping its tram along by a lever, to the end of the players' train that stands there, or to the middle of the
  platform. A busy line is one it can't come by: it is out already, or its way is taken.
- **It sells what is behind its windows**, each thing with its price on a ticket (`stall::price`): ammunition, first aid, spray cans, a hammer, guns on its
  shelves; one time in two a battery, dear, always a pump, an engine or a piece for the train in its bay, and two of the four [upgrades](#upgrades). Aim at one and press the pick-up button. It takes it off its shelf,
  stamps the sale, and puts it down in the tray under its counter; what is heavy is rolled out onto the platform, once nobody stands
  there. It only sells, one thing at a time, and honks at who can't pay. Nobody gets in.
- **It leaves** when nobody has been near it for half a minute, when the players' train goes, or after seven minutes, and answers again a minute later.
- **It can be broken**, shot through its window or blown up. Its goods stay in: its shutters fall, its car goes off by itself, and
  the line is busy for five minutes. The one that comes then isn't quite the same: repaired, or another.

A new game knows no merchant; a save remembers which one it is, and how long its line is busy.

### Upgrades

Kits that a robot puts on for good (`shared/upgrades.rs`): bought, one comes out in the tray as anything does, and the pick-up press puts it on
whoever aims at it (`Usage::PutOn`). Each player has its own, one of each sort: a kit whose like is worn already stays there for a teammate.

| Upgrade | Parts | What it does | On the robot |
| --- | --- | --- | --- |
| **Quiet feet** | 8 | Running wakes sleepers from half as far, and the Listener hears it from half as far | Overshoes, soled with felt |
| **Strong arms** | 10 | Pulls and pushes half as hard again: what is heavy comes faster, trains too, and more can be lifted | Rams along the forearms |
| **Bigger battery** | 12 | Its battery lasts 16 minutes instead of 12, for the same charge | A second pack at the waist, its gauge lit |
| **Armour** | 15 | A quarter less damage, whatever does it; what kills at once still does | A breastplate and shoulders |

They stay on whoever dies or leaves, and are saved with it; a game over takes them, as it does everything. Everybody sees who wears what, bodies
included: their pieces (`tools/blender/fixtures/models/kits.py`) hang on the robot's bones (`client/game/upgrades.rs`).

## Noise and surprises

Whatever is loud is heard (`server/npcs/noise.rs`): a shot 60 m away, the Listener's throat 70, a blast 90, a crash of trains 60, a
broken pane, a rolling train 30, a prop that falls and fists on a train's window 16, a trolley's wheels 15, a voice 14, never from the streets to the tunnels nor
back. A zombie that hears one goes and looks around there, half a minute at most: a bottle thrown leads it away.

- **The Listener** (`server/npcs/listener.rs`) waits in Kedrovy's boiler house. Blind, it hears who runs 18 m
  away and who walks 6 m away, not who crouches or stands still, and every noise half as far again as zombies.
  It charges there at 7 m/s, slower than who runs, strikes for 45, listens a while, and goes back. It takes five times what a zombie does.
  Killed, it leaves its **throat** (`NpcDefinition::drops`), a loudspeaker's horn on its hose, an item that still screams: every zombie within 18 m,
  the hunters of a pack too, runs away for 6 s, and those further off, up to 70 m, come and see.
  It screams with all its breath, which it takes 25 s to catch again while someone carries it.
- **The samovar** it stands by is Kedrovy's other haul: 60 kg of brass, which draws a pack midway as an engine
  does. Standing upright, on the ground or in a train, it gives 2 health points a second to
  who is within 3 m (`server/samovar.rs`): as far as the fire in its stem lights. Hauled into a train, it heals the
  crew between stations; aimed at, it says so, and the health bar is lit and outlined while it heals. Spilt, it is out.
- **In the streets** (`server/surprises.rs`): a parked car pushed or hit sounds its alarm for 20 s, heard 80 m
  away; a field radio left somewhere calls in Morse beside its owner's supplies, until someone moves it; every
  four to seven minutes that players are up there, the power is cut for half a minute, and a few zombies come.
- **In the stations** no town is over (`dressing::left`), three to six zombies were left: one or two wander, the others sit
  slumped against the back wall, their eyes out, until something wakes them (`Zombie::sit`): a train that rolls by, a shot,
  who runs within 10 m or walks within 3 m of them. They take two seconds to get up. A train pushed in by hand, and who
  crouches, wake none. Nothing replaces them. From the second station on, some are of [their kin](#the-zombies-kin).
- **The strongbox** of the shop's back office opens to whoever beats it long enough, or blows it up.

On a server without zombies (`--npcs zombie=0`), there are neither alarms, nor radio, nor blackouts.

### The zombies' kin

Three machines of the zombies' series, each made for a work of the metro. They have a zombie's mind (`server/npcs/zombie.rs`) and what a
table says of each (`server/npcs/kin.rs`). The first station a crew stops at has none; the second has a Crawler, the third a Leech, the fourth a
Porter, the next ones two kinds each (`dressing::strangers`). A town's station has its own zombies, and doesn't count.

- **The Porter** (400) is slower than who walks, and hits for 25. From 3 to 11 m away with nothing in between, it whistles, lets out its steam for 0.9 s,
  then rushes straight on at 10.5 m/s: who it meets is hurt for 10 and thrown several meters, off the platform if it is behind them. It doesn't turn:
  who steps aside sees it go by, and if a wall stops it, it stands dazed for 2.6 s, when shots hurt three times as much.
- **The Leech** (95) hurts nobody: it clamps itself on a robot and drinks its battery, the whole of it in 12 s, which the HUD outlines in red, until
  who runs tears itself off. It leaves a fifth. Once its robot is that low, it goes for the crew's charger, a battery a minute, and leaves
  a fifth there too: it stops no train. Killed, what it drank goes back to the robots within 12 m, then to the charger.
- **The Crawler** (60) has no legs and lies on the track, its lamp out until something wakes it. It goes under trains, never up onto the platform, but
  it catches by the ankles whoever stands at the edge, and pulls them down to it. A train that rolls over it doesn't kill it: it holds
  on, hauls itself to the end of the car and onto a handcar's deck, and lets go when it stands.

## The introduction

A journey (a network grown from a seed) begins with a level of its own, the only linear one
(`crates/shared/tunnels/introduction.ron`), at the end of its first station's line. Players wake there until they have a train, all together: who joins
later wakes in that one. **It never explains anything in words**, nor paints the way:
light and what lies around show it, a red cross where not to go.

- **Waking.** Each hangs in an old charger, slumped in its harness, until a jolt from its coils starts it: it lifts its head, looks
  round, takes hold of the bar and throws the harness up over it (`Traversal::Undocking`). That is how anyone wakes in a charger, from then on.
- **Up.** Players climb out of a shelter, through a window to break, under a fallen pipe, up a well from ledge to ledge.
  A lever behind bars opens the stairs to the depot.
- **The handcar** stands on the depot's track, wheels and deck, with nothing to drive it: what goes on it is set there
  by hand. Its first roll screeches, and brings down the door of what the red cross was about (one zombie and one more
  for each player, none with `--npcs zombie=0`).
- **The hoist** over the track isn't needed: it is there to play with. Its lever, up the gallery's stairs, sends its hooks down for
  whatever is under them, a prop or a [handcar](#trains) with who stands on it, and up again with it; pulled back, it sets that down, never
  on a player. With nothing there, the lever springs back (`server/trains/hoist.rs`).
- **The charger** they take along stands by the track in the depot, a battery near it to clip on its back: from then on, they
  come back there. It goes on the deck.
- **The pump** waits further on, where the first robot fell. Players push the handcar to the platform by
  hand, set it on, and pump their way out through a barricade. Off the platform, the pump comes back up by the
  ramp at its end.
- **Its story** is in what is left there: a drawing, tallies, a grave, four old chargers.
- **Its light** says where to go: each lamp has its reason and its pool, over a ledge, a lever, the picture on
  the depot's wall, with the dark in between, and red over the one door to leave shut. A stopped fan, lit from its
  duct, throws its blades across the machine room.

Who dies there comes back at the last of its four camps anyone reached, or in the next of the old chargers before the first,
until the crew's own has power. The handcar is the players' train
once one of them rides it out. The places are in `shared/introduction.rs`, the
rules in `server/introduction.rs`.

## Kedrovy

```sh
cargo run -p sukid_server -- --map crates/shared/maps/kedrovy.sukmap
```

A closed mining settlement in the taiga, a January night of 1979. The only road comes from the
west, where the militia has closed it for the blizzard, crosses the settlement and goes into the
mountain through a tunnel, closed by a rockfall. In between:

- **The panel block** (1962): entrance 1's stairwell climbs four floors to the roof exit; three of
  its flats are open: a grandmother's on the first floor (the radio is on in the kitchen), one
  being redone on the third (its balcony over the road), a hunter's room on the fourth.
- **The courtyard**: a hockey box, the rocket and the swings of the playground, laundry frozen on
  its line, a snowman.
- **The garages**, built into the slope, their roofs a runway level with the ground behind them;
  garage 6 is a workshop; garage 3, its pit, and what is under the slope.
- **The boiler house** and its 40 m chimney (red lights for the aeroplanes): the hall, its catwalk,
  the operator's booth, the coal store (its roof from the coal heap), a fire escape to the roof.
- **The shop** "Produkty" under its red neon, its counters and back store; its roof from the
  dumpster in the yard, and from its front, the heating pipes over the road.
- The bus stop and its mosaic, the newspaper kiosk, the telephone, the war memorial and its flame,
  the humming substation.
- **The metro station** under the town: its entrance by the bus stop, a flight of 40 steps down to
  the platform, 7 m under the street, and a short line closed by a buffer stop to the east and a
  bricked-up tunnel to the west. Players wake in their trains there (see [Stations](#stations)).
- **The river** to the south, open and fast, fed by a waterfall down the mountain: its current
  takes whoever wades in, so nobody crosses it (no invisible wall on that side).
- A Zhiguli out of garage 3, another in the courtyard and one on the road, the lorry stopped by the
  rockfall in the tunnel: vehicles, which a barrel beside them wrecks.

Weapons and supplies lie where they would be: the pistol and its rounds in the militia's post, a
hammer on the workshop's bench and another in the flat being redone, rounds in the hunter's room,
first aid in the booth, the shop's office and the post. The rest is for whoever finds the shelter.

Everything in it is built 15% bigger than it was designed (`FIXTURE_SCALE`), the player excepted.
Its buildings and street furniture are broken apart into parts (trees, rocks and the far scenery
stay whole), for the editor to fix what clips or stands wrong piece by piece.

The map was laid out by an example program (`cargo run -p sukid_shared --example kedrovy`), then
broken apart (`--example break_apart`), and its river, swings and vehicles added by programs run
once; the editor is its source since, and running the first again would overwrite all of that.
The design is in `.10x/specs/2026-12-01-kedrovy-map.md`.

## The Zarya

```sh
cargo run -p sukid_server -- --map crates/shared/maps/mall.sukmap
```

The *Univermag "Zarya"*, a department store after Moscow's GUM: 69 m of arcades on three floors, footbridges and two
dead escalators round a nave, under a glass vault. It shut on a New Year's Eve, its tree up, and nobody opened it
again. The metro's stairs come up inside, at one end of the nave; part of the vault fell in, and the moon and the snow
come down through it on a dry fountain. By the stairs, on the first pillar ahead, one red lamp: the main breaker.

- **In the dark**, zombies stand among the dummies of the shop windows, their eyes out. They sleep until
  somebody brushes past them or a noise calls them. The big figure one walks past on the way in, on its plinth, candles at
  its feet, sleeps deeper: a blow or power alone wakes it, and a blow brings the power.
- **The way up** is on foot: the first escalator to the first floor, a footbridge across the nave, the second one
  to the top floor and round it to the control booth. The service stairs in the corner have lost their first flights: a way down alone. The shops on the way have what they sold:
  a rifle and rounds at the hunter's, a hammer, first aid at the café, the camera at the photographer's.
- **The breaker** (`PropKind::Breaker`, the pick-up press, or the first blow Grandfather Frost takes) gives the store its power, for good: the lamps come on from the stairs to the
  far end, the loudspeakers play the tree's song off a forty-year-old tape, the shutter of the *Beryozka* rolls up on a battery, a rifle, rounds and
  first aid, and everybody wakes.
- **Grandfather Frost** (`server/npcs/frost.rs`) goes round the three floors, and charges at 6.5 m/s, slower than who runs, at
  whoever it sees within 26 m or hears. Its staff takes 1 s to come down, hits for 45 and throws. The cold round it
  empties a full battery in 40 s within 6 m, on its floor. It takes twelve times what a zombie does, shut doors open before it, and it finds its
  way by the escalators, the stairs and the bridges (`server/npcs/paths.rs`). It leaves the battery it ran on.
- **The camera** (`ItemKind::Camera`) flashes: within 11 m, whoever has eyes and is in the picture is dazzled, a zombie for 4 s,
  Grandfather Frost for 5 (`Activity::Dazzled`), stands there with its hands before its eyes, and is hurt three times as much by shots. Its
  capacitor takes 6 s to charge again.
- **Trolleys** (`PropKind::Trolley`) roll: what is laid in one is brought back in one go, down to the metro. They
  rattle, which is heard 15 m away.

A **hall** (`PartShape::Interior`, `shared/hall.rs`) is what makes it a place of its own: a box above the ground, with the hole
of its roof. In it, no rain nor snow falls but through the hole; the camera sees its zone's inks and hears its echo; its
lamps wait for its breaker, but signals, lanterns and flames; and creatures sleep until it has power, or find their ways in it once it has.
The building is a fixture (`tools/blender/fixtures/models/univermag.py`, its shops' goods in `store.py`), and
`cargo run -p sukid_shared --example mall` writes the map: the fixture broken apart, the station under it, props and
creatures. Run it again after building the fixture. `tests/mall.rs` checks what lies in it, `tests/stations.rs` its stairs, `npcs/paths.rs` its ways.

## Tunnels

```sh
cargo run -p sukid_server -- --map crates/shared/maps/tunnels.ron   # every module, end to end
cargo run -p sukid_server -- --seed 3                                # a network grown from a seed
cargo run -p sukid_shared --example tunnel_network -- 3 out/         # its picture from above, its map, with its towns
cargo run -p sukid_editor -- crates/shared/tunnels/bend_left.ron    # edit a module
```

The metro's tunnels are made of **modules** (`crates/shared/tunnels/*.ron`, listed in
`city/tunnel/catalog.rs`): straights (20 and 40 m), gentle bends (45° on a 60 m radius) and
tight ones (90° on 30 m), left and right, junctions whose branch leaves to one side and goes on
beside the main line, 9 m aside, dead ends (a buffer stop, a cave-in, a bricked-up line),
stations with no way up (a platform, stairs down to the track at its ends) and stations whose
stairs lead up to the surface (see [Stations](#stations)). Each comes in variants: plain, worn and
wet, old brick, tiled or abandoned.

A module is a map made of parts, so the map editor opens and edits it like any other. Three parts
make it a module:

- a **tunnel shell**: the standard profile (7 m wide, a flat floor, upright walls, chamfers, the
  ceiling 5 m up, 0.5 m of lining) swept along a straight line or an arc. The same code gives
  what is drawn and the boxes that collide, a few per 5° of a bend, so they can't disagree;
- a **rail**: the path a train follows, a straight line or an arc from where the part stands,
  drawn as a track (sleepers and rails, which nothing collides with). A junction's rails part at
  its switch; a dead end's track ends at the face of what closes it (a buffer stop, a barrier,
  the rubble), which a train's front coupler meets;
- a **portal**: where the module meets the next, on the floor in the middle of the opening,
  facing out. The entry is at the module's origin, facing `-x`: its track leaves along `+x`.

Every portal opens on the same profile, so any exit meets any entry. Chambers wider than a
tunnel (a junction's, a station's hall) are built of blocks between short shells at their
portals. A map places a module whole (`Element::Module`: its entry where it says, at its own
height whatever the ground, below 0 if it must); what a module builds under the ground is
underground: the sun and the sky hardly light it, and its lamps burn day and night.

The room a train needs is fixed ahead of it (`tunnel::car`): a car 20 m long, 3.1 m wide and
4 m high above the rails, on bogies 14 m apart; a platform is level with its floor (1.3 m) and a
car's width and a gap from the track. Tests drive such a car through every module (cutting
inside the bends at its middle and overhanging at its ends), join every module to every other,
check the opening on both sides of each joint, walk a player through
`maps/tunnels.ron`, which chains them all, and send that map to a client in the end-to-end test.

The modules were laid out by an example program (`cargo run -p sukid_shared --example
tunnel_modules`, which also writes `maps/tunnels.ron`; `-- map` rewrites the map alone, run it
again once the modules changed, as the binaries embed them). The editor is their source since.

### Networks from a seed

`city/tunnel/network` grows a **network** out of the modules from a seed (`generate`): the same
seed gives the same network on every machine. It is a tree, grown from a station at the origin:
lines of straights and bends, junctions whose two lines are turned apart, stations along them,
and a dead end at every end. Each exit nothing is joined to yet keeps a dead end reserved, so a
module is placed only where it overlaps no other tunnel (circles of a shell's radius along its
shells and track, and over the box of a chamber: a station's hall, a junction's) and leaves room
to close each of its exits; once the
track is long enough, every exit gets its dead end. A network that boxes itself in early is grown
again from a seed derived from the first. The decisions are made with headings in whole eighths
of a turn turned by an exact table, positions snapped to millimetres and arcs sampled with `libm`,
so another processor or system's maths library can't change them; a test pins the networks of
three seeds, which CI regrows.

`NetworkParams` tunes it: the length of track (2 km), the junctions (4), the track between
stations along a line (350 m, a quarter more or less), the share of stations with stairs to the
surface (half), and the limits it stays in (500 m around the origin). The first station always
leads to the surface; each `Station` says how far along the track it is from it, a measure of
how deep into the network a mission sends players. A network's map lies under a snowfield
8 m up (`network::SURFACE`, as high as the stairs rise): its stations to the surface are those
whose stairs come up onto it (`ModuleKind::reaches_the_surface`), picked before they are placed
so that their stairs take room too, and players appear in front of the first one's entrance. There are no loops: the modules' lengths don't close a circuit
on eighths of a turn without a module of adjustable length. Tests grow hundreds of networks and
check that no two tunnels overlap, every portal meets another, one track reaches every rail and
station, and every network has stations to the surface; the end-to-end test sends one to a
client. The server grows one for every new game not given a map, from `--seed` or at random; clients receive
it as any map.

#### A journey's lines

A new game's network (`NetworkParams::JOURNEY`: longer than the default, seven junctions, and a kilometre between stations, a quarter more
or less: over a minute by train, nearly four on foot) has more to it than
its lines and stations (`network/journey.rs`). Another network only has the camps:

- **Side branches.** Four of its junctions have a **spur** on their second way: a module or two, no station, a dead
  end. Every dead end is a **camp** (`dressing/camp.rs`): a bunk, crates, a lantern left on, a box of rounds or a first aid
  kit, and one find: a barrel, a gun, or something for the train.
- **Rockfalls.** Two at most (`PropKind::Rockfall`), each in a straight module on the way to a station. It is a prop that
  nothing moves, saved with the others: trains stop at it (hard, if they were fast), players and creatures
  too. A barrel going off within 2.5 m of its rocks clears it (`explosions::clears`), for good. Every
  station's technical room has a barrel, and each rockfall has a station of its own right before it, so what clears it
  is always on the players' side; none is on the way to the town, whose guns set barrels off, nor to the map. A
  test plays sixty journeys through to check it.
- **The sealed gate.** Once a journey, right after its second station, two leaves of steel shut the only way on (`shared/gate.rs`,
  `server/gate.rs`, `client/game/gate.rs`): all that lies further is behind them, and trains stop there. Beside them, three boards wait for
  a **fuse** each (25 kg, dragged by hand or brought by train). There are three in the world, and each already feeds something: the keeper's hut
  by the gate, whose light on the roof shows it; the camp down the junction before it, at the end of a string of bulbs; and the station before that. Nothing says
  so. In that stretch the line is dead, so wherever there is light, there is a fuse that makes it, on the same board under the same
  lamp, humming. Pulled off, what it fed goes out, lamp after lamp, back to whoever holds it; the station's stops every machine at once,
  which wakes whoever sleeps there. With the third, a siren runs up, two red beacons turn, and the gate rises in fifteen
  seconds, for good, on light and on the legs of what waited behind. Its fuses can be taken back then. A test plays two hundred journeys to
  check that all it needs is on the players' side, and that nothing else is in their way there.
- **The map of the lines** (`DecorationKind::LineMap`) stands on a platform of the nearest station without a town over it.
  It is a decoration, to drag aboard: a client draws on its sheet (`client/game/line_map.rs`) the tracks, the
  stations in their line's colour (a white dot where stairs lead up), the towns, a red cross on every rockfall still
  standing, and a pin where the map itself is, which goes along with the train.

**Towns over stations.** The network is the world; towns are maps laid over some of its stations
(`Network::map_with`, `network/towns.rs`). A town is made around one station with stairs to the
surface (Kedrovy around its `StationExit`, the Zarya around its `StationExitEnd`): turned and moved so that this station is one of the
network's of the same kind, which takes its place, its tunnels and flat ground left out, what
stands beyond its terrain (its horizon) too. Its terrain keeps its own fine grid, laid over the
snowfield as a **patch** (`relief.rs`, `Map::patches`): a coarse grid can span the kilometre of a
network, a fine one only a town, and inside a patch's bounds the ground is the patch's, cut out of
the snowfield as at an opening, its edge hanging a metre down over the seam. The snowfield climbs
or falls to meet its edges over 40 m, and what of the town's ground lies outside where it is played
rises from its edge at 45° at most (the back of its horizon faces the snowfield now). A town fits over a station where nothing of the tunnels
comes up through its ground where it is played (the river's bed is lower than a tunnel's roof),
outside of which the ground is raised into an embankment over any tunnel passing under, and where
it overlaps no other town, nor another station's stairs up; among those, the seed chooses. A town that fits over no station of a
network is left out: only one network in four has room for Kedrovy, one in seven for the Zarya too. The server lays both, built into
it, over its network, grown again from seeds derived from it until they fit
(`network::generate_under`). A patch keeps its town's sky
(`Patch::sky`): a client whose camera is over or under the town sees its hour and weather instead
of the server's, easing in and out over 4 s (`SkyClock`), and hears its ambience. Players wake at
the town's platform, its stairs leading into it, and the train waiting at the network's first
station waits at another when a town is over that one.

**A fog closes each town** over the last 60 m of its ground, its horizon, where nothing is played
(`relief::FOG`, so a town needs that much ground around where it is played). It slows whoever goes
into it, to a stop halfway through (`Arena::slowed_by_fog`, in `player::step`), from the town as from
the snowfield, and lets them back out as fast as ever: a town is left by its station, never on foot
over the surface. The view closes with it, down to 6 m (`Atmosphere::in_fog`), before the end of the
town's ground can be seen, and creatures appear on the town's side of it. Kedrovy played alone
(`--map`) has none: its edge stops players as any map's does.

### Stations

A station with stairs to the surface is a module like the others, under a map with a terrain,
and the surface over it is that map: platform, stairs and street are one world, walked with no
loading in between. Kedrovy has one under the town, the Zarya one under its floor; `maps/outpost.ron`, a bare snowfield, has
the other, to show a station is added without touching the system:

```sh
cargo run -p sukid_server -- --map crates/shared/maps/outpost.ron
```

**The ground over the underground.** The terrain is the floor of the surface. Inside a tunnel
module's box, under the terrain, it isn't (`Arena::is_underground`): what is down there stands
on the module's own floors, and the terrain is the ground over its roof, drawn and collided as
everywhere else. So a module goes as deep as it must, below 0 if the ground is low, and nothing
is dug. Its stairs come up through an **opening** (`PartShape::Opening`): a box where there is
no ground: the terrain's triangles are cut along its sides (`Terrain::mesh`), drawn and
collided so, on any grid. Everything goes through those two rules, players, creatures, props,
sounds (hardly any carries through the ground) and the camera's air alike.

**Creatures** walk straight at what they follow; when one of them is underground and the other
isn't, they head for the nearest opening instead (`Arena::way`): in front of its top end, down
its stairs and on, or up them from their foot. A pack chasing players back to their train
follows them down.

**What is in a station.** The modules only have benches, lamps and a name board. The rest is
`city/tunnel/dressing.rs`, which furnishes each station a map places from the map's seed and where
it stands, so that no two look alike and both sides build the same one. Between the benches,
against the back wall, up to three **rooms**: a restroom, a technical room (humming cabinets, a train's
horn, a battery in every other station, a barrel, and an engine if the map places none, see [The mission](#the-mission)), the staff's (a table at the window, a bunk, a radio or a television left on), each behind
a door that opens, or a newspaper kiosk; their walls' materials, side and furniture change. Around
the benches, bins, line maps, posters, stopped clocks and fire cabinets. Few things are to be
found there: one bin in three holds a can of paint, rounds or a first aid kit, and there may be a
kit on the staff's table. Every station has a technical room, for its barrel. The furniture is
taken out of Kedrovy's fixtures, group by group (`Dressing::furniture`). A new kind of room is a
`Room` and the method that builds it: tests check that it stays clear of the track and of the
modules, opens, and has room inside.

**Trains.** On a map with stations, the players' train waits at a platform, if one is free
(`trains::stops`).

**A new station**, step by step (`station_exit_end` is `station_exit` with its stairs moved to
the platform's east end and a canopy over its entrance):

1. In the editor, open a station with stairs (`crates/shared/tunnels/station_exit.ron`) and save
   it under a new name in the same folder. Keep its portals, track and platform; move or change
   its passage, stairs and entrance. Its stairs rise to the surface over its floor (8 m for both
   stations): its roof must stay under that, its passage more than a meter under the ground
   until the opening, and a body walks a `Slope` part as stairs, under drawn steps.
2. Keep an *Opening in the ground* part over where the stairs come out, as long as the open part
   of the stairs and as wide as the passage, its length pointing up the stairs, its box from
   under them to well over the ground. Pave around it, a little over the ground, its top the
   stairs' top.
3. Add a line for it to the `modules!` list of `city/tunnel/catalog.rs` (course `Station`), and
   to the `CHAIN` of `examples/tunnel_modules.rs`; rewrite `maps/tunnels.ron` (`-- map`).
4. Place it under a map with a terrain (the editor's *Tunnels* tab): its height is the ground's
   minus how far its stairs rise, the ground flat over its entrance; join tunnels and dead ends
   at its portals, inside the map's limits, and keep it clear of anything else underground. The
   surface it opens onto is that map.
5. List that map in `MAPS` of `crates/shared/tests/stations.rs` and run it: it checks that
   nothing underground pokes through the ground but at the opening, that the ground is whole
   around the opening and open over it, and that a creature goes down to the platform and back
   up. Then look at it in the game.

The end-to-end test wakes two players at the outpost, their train at the platform; one then walks up to the street and back, its client agreeing
with the server.

## Trains

```sh
cargo run -p sukid_server -- --map crates/shared/maps/tunnels.ron   # a train in the side station
blender -b --factory-startup --python tools/blender/fixtures/build.py -- train_car train_door train_brake train_button train_handle
blender -b --factory-startup --python tools/blender/fixtures/build.py -- train_pallet train_axle train_blocks train_pump train_beam train_rod train_flat train_headlamp train_side
```

A train is one or more **cars** (`crates/shared/src/train/`), each an entity of its own and a
**reference frame** of its own: a `CarPlace` (its origin on the rail tops under its middle, its
front along its yaw) that everything of the car is laid out in. That layout,
`crates/shared/trains/car.ron`, is written with the model by `tools/blender/fixtures/models/train.py`
from the same calls: the walls, floor and roof that collide, the doorways, the lamps, the inner
room, the couplers at both ends, the gangway in each end wall, and the marked places where parts go
(a pump until there is an engine, the crew's charger, what it brings back), against its sides, clear of the lane between
its gangways (a test keeps them there), the bracket of a horn outside, on its front, and at each end a
driver's brake lever and horn button. Its bogies and couplers are modelled in Sculta
(`meshes/train_*.sculta`). The car fits the room the tunnels leave a train (`tunnel::car`): 20 m
over its couplers, 3.1 m wide, its roof 4 m and its floor 1.1 m over the rails, level with a
platform; a test checks it.

**The handcar.** A car is of a **kind** (`CarKind`), which its `CarPlace` says: its layout, its length, its weight.
The metro's is the one above; the other is the first train, which waits in the introduction: a pallet on two axles,
3.2 m long, open to everything, which players can already push by hand. A **pump**
(46 kg) set on its deck, as an engine on its mount, drives it (`train/pump.rs`): whoever stands at an end of it holds
the use button on its handle, and pushes the car the way they face, at 6.5 m/s, or 9 with a second one across from
them: harder work than walking, for a robot's battery. Set in a metro car, it drives that, twelve times as heavy, as fast once it is going. An engine set there instead does without
them. The crew's charger stands beside it. In front of the slot where either goes, on both cars, **gears** take it to
the wheels (`client/game/gears.rs`, `models/gears.py`): a pinion on its shaft, one half out of the floor, down to the one keyed on an axle,
all meshed, turning as the car rolls whatever moves it. Its parts are drawn by `client/game/handcar.rs`, from `tools/blender/fixtures/models/handcar.py`:
each has texture coordinates of its own, a board cut from another place of its photograph than the next.

**What others left on the rails** (`network/journey.rs`, `server/trains/wrecks.rs`). A journey has, besides, three
trains that nobody runs any more, for a crew to make its own better, in the order it finds them:

- **A flat wagon** (`CarKind::Flat`), at the end of the nearest side branch, its **headlamp** still shining back up the
  tunnel. Run into, it couples, and carries what a crew hauls.
- **Another crew's handcar**, at the end of the next one, with four **steel sides** and a **horn**: a rockfall may stand on
  the way to it, never on the way to the others.
- **A metro car**, dead, at the end of a side branch further on, never on the way: dark, some windows broken, nothing on its
  mounts. Coupled to a train that has power, it shares it, and lights up. A crew that moves its charger and its pump into it
  lives there from then on, and can let go of the handcar.

A piece still **bolted** (`train::Bolted`) can't be dragged: the pick-up button held on it for 4 s unbolts it, faster by
two, heard by creatures 28 m away. Then it goes on its mount as an engine does: a car has one for a headlamp and a horn on
its front, a handcar four for the sides, a wagon a headlamp's at each end (`train::seats`). A headlamp shines with its
train's power and falters with it (`wrecks::light`), and a horn is worked itself where a car has no button for it.

Nothing of a car is baked into the city, so it can stand anywhere: it meets bodies as obstacles of
their movement (`blocking_cars`), as the doors do, on the server and in prediction alike; the
server also makes it a kinematic body, so props bump into it and lie on its floor, and its walls
stop shots and creatures. It stands on the track by its two bogies, 14 m apart
(`train/rail.rs`): its middle between them, turned from the rear one to the front one, so its
middle cuts inside a bend. A place on the track is a stretch of the map's rails and a distance
along it, and going on along the track carries on into the stretch that starts where one ends.

Its doors slide, two leaves per doorway riding outside the side, and a side's doors open together
(`CarDoors`): a player opens or shuts them with the pick-up button, aiming at a leaf (the nearest
of an item, a door of the city and a car's door wins). The server slides them in 1.5 s, never
shutting them on a body in the doorway, whether the train stands or moves, and a train moves with
them open. Its lamps ride with
it, one of them failing: the client puts them in the light every material reads. Nothing reaches through its walls: no shot, no
hand picking up or dragging what lies in a shut car.

Each end wall has a gangway onto the next car: an opening 1.3 m wide, a floor plate and bellows out
to the coupler's face. Its end door is shut while nothing is coupled there and open while a car is
(`CarDoors::ends`, which the server sets for the cars of each block), so a player walks from car
to car of a moving train but never out of its ends. A car holds whoever is in its gangway, a
little past its coupler's face (two coupled cars' faces part by 0.17 m on the tightest bend), and
a player leaving one car through it rides the next at once, without a tick in the world.

A map stands a train with `Element::Train` (`ParkedTrain`: its middle on the track nearest where
it is put, up to 4 m away, and from 1 to 4 cars); the server spawns its cars when the map loads,
the editor shows them where they'll stand and says so when one is too far from any rail.
`maps/tunnels.ron` has a train of two cars in its side station, and a network grown from a seed
one at its first platform, a short walk from where players appear, unless it begins with the introduction.

**Waking.** Players who join a map with track wake in the same train, one in its charger, the others side by side on the floor around
it (`trains::Berths`): one bare metro car (but in [the introduction](#the-introduction)), which the server stands where it fits whole
on the track, clear of the other trains and of the spawn points: at a station's platform if one
is free (under a town first: `trains::wake_place`), else the farthest from them of a few random
places (`trains::free_place`). A player gets up from the floor, 1.6 s in which it doesn't move
(`Traversal::Waking`), or out of the charger, 3.1 s (`Traversal::Undocking`), playing a clip everyone sees, its own eyes going with it
(`client/game/trains.rs`), and the car creaks. The world comes
out of the black, then out of the grey, a few seconds longer than that. Until it is out of the black, creatures
neither notice it nor hurt it. A car rolls louder and higher the faster it goes, its
wheels clacking over each joint of the rails, an engine whose lever is set hums, its flywheel turning,
and side doors hiss open and slide shut, their handles turned. A train braking hard squeals and
throws sparks under its wheels (a client sees it by how fast the car goes, faster than hands push
one). Two cars coupling clank, jolt back, throw sparks and shake the camera of whoever stands near; the lock then drops with its lever,
and the brakes' hoses come up to meet, or a handcar's hook is thrown over on its chain; let go, all of it goes the other way
(`client/game/coupling.rs`, from `CarControls::coupled`). A train stopped dead, by the end of the track or
another train, booms, throws sparks and dust and shakes whoever is near, harder the faster it went
(`train::Crash`); so does one running into a prop on the track, or over a creature, which dies of it, or into a player, thrown and hurt
as much as it is fast (a train pushed by hand only pushes). Its windows break
like any (`CarDoors::broken`), for good. A player who dies comes back in the charger, or gets up from the floor beside it if another is in it. Without track, or room on it, a
player appears at a spawn point, and comes back there.

**Moving.** A train's place is its middle on the track and a speed along it, which only the server
knows (`train/motion.rs`); it stands its cars where that puts them, every tick, and clients
interpolate them. Until a train has an engine, players move it by hand, as they drag a heavy prop:
on foot, empty-handed, a player holds the use button on a car to grab it by the point it aims at,
and pulls that point towards where it aims (`trains::hand_force`): walking along keeps the train
at its pace, standing still brakes it to rest where it is held. Only what goes along the track
counts, within a player's strength, against 3 t a metro car (250 kg the handcar) and its rolling resistance: alone, a player
gets a car going slowly and a train of four hardly at all, and a train never goes faster than
1.5 m/s by hand. One player holds a car at a time; a passenger can't pull its own train. Left
alone it rolls on and slows down, unless it rolls within 3 m of a station's platform middle
(`Arena::stops`), and no other train is in the way there: then it eases onto it and stops there. It never runs off the track: its leading
coupler stops where the rail ends. At a junction it goes the way the switch is set (see below). A car's
kinematic body moves by its velocity, so a crate on its floor rides along. Coupled trains run as
one block (`trains::Block`, its trains front first, each car keeping its name): pulled by a hand
on any of its cars, as heavy as all of them, every car following the bends on its own. A train
running into another stops at its coupler (`trains::bumps`). If one of them is the players', they couple, up to
four trains in a block, which goes on whichever engines it has, and drains the batteries of all of them. The pick-up press on their
coupling, from beside the track, lets go of it: each half rolls a little apart (`trains::controls::uncouple`). An end door
only opens onto a car with walls.

**Junctions.** Players choose their way by hand: they stop before a junction, step off and pull the
lever of its switch, with the pick-up press, on a stand by the wall a meter before the track
parts. It clunks over, and the switch's two blades (the first 5 m of the rails between those of the
other way, which the client draws apart from the track: `game/switches.rs`) slide across and
strike home, against one way's rail and clear of the other's. It is set straight on in a new
game. A switch (`train/switch.rs`) is found in the rails wherever a
stretch goes on into two, so a map needs nothing more; `rail::Track` is the rails and where each goes
on. The arena's has every switch straight on; the server's own (`trains::Line`) is as players set
it, which clients only see (`Points`, one component for all). A switch doesn't move under a train,
whose bogies would part; a train coming back out of a way its switch isn't set to pushes
it over. A train only stops at another by its coupler: one left
standing where the ways part is brushed by those that pass on the other.

**Engines.** An engine (`PropKind::Engine`, 100 kg) is a prop, which players look for up in the town
(see [The mission](#the-mission)); on a map without a town, one lies in every technical room of the
stations. Players drag it as they drag a heavy crate, into a car through its doors (pulled by an end, it goes in end first).
Set down on the car's engine mount (`train::is_seated`), the server holds it there,
turned as the car and riding it (`trains::seat_props`), one a car. Its `Lever` stands at reverse, stop, slow or full ahead
(-5, 0, 5 or 13 m/s): the pick-up press on the engine moves it a notch towards the end of it aimed
at, front or rear, and clients lean it and clunk. While a lever is off stop, the block is driven
(`motion::driven`): pulled towards the average of its engines' levers, 1 m/s² a car alone and
the slower the more cars, braked at 2 m/s² however long it is, never easing onto a platform (its
driver stops it there). At stop, the engines hold the block still, unless players push it by
hand. Grabbed, an engine comes off its mount in the hands
of who grabs it, its lever back at stop; a train faster than a hand that loses its last engine
brakes down to a walking pace. It draws on the train's [batteries](#batteries): flat, its lever falls back
to stop, and stays there.

**Brake and horn.** At each end of a car, right of the gangway, a driver finds a red lever and a green button, worked
with the pick-up press (`train::used_control`, for both sides). The **brake** locks the wheels of the whole
block (`CarControls::brake`), whatever its engines do: it stops at 4 m/s², twice as hard as an engine lets
it, and holds until a lever is pulled again, so nobody pulls it by hand meanwhile. A red lamp says it is on.
Its wheels squeal and throw sparks behind them, away from where the train goes, which light the tunnel. The
**horn** (`PropKind::Horn`, 8 kg) is a prop: one lies in every technical room.
Held up to the bracket outside, over the right marker lamp of a car's front, it stays on it, as an engine on its mount.
Any button of the block sounds all its horns (`Blasts`), once every 2 s: heard far down the tunnels, by creatures
too (110 m). Without one, the button only clicks, and says where the horn goes. The handles of an end door which
nothing is coupled to turn for nothing (`server/trains/controls.rs`, `client/game/driving.rs`).

**Decorations.** Players decorate their trains with props (`decorations::DecorationKind`): an
armchair, a standing lamp, a potted plant, a teddy bear, a garden gnome, and [the map of the lines](#a-journeys-lines),
which isn't Kedrovy's. One of each of the others is at
home in Kedrovy (the flats, the shop's office, beside the snowman) and on the town square; players
drag them into a car as any
prop, where they ride its floor and everyone sees them. They give nothing in missions.

**What can be used.** Some props do something, with the pick-up press: an engine's lever, a standing lamp's
switch (it lights what is around it). `PropKind::usage` (`shared/uses.rs`) says which, for
both sides: the server's `uses.rs` does it, and the client turns the crosshair into a ring over what can be used and
says what the press would do, as the thing stands.

**Riding.** A player in a car moves in the car's frame (`FramePosition`: the car it rides and its
feet there, or no car and its feet in the world). The same `player::step` runs there
(`player::step_aboard`), against nothing but the car's own walls, floor and leaves (and the props in
it), and its client sends its direction in the car's frame; the aim stays in the world, so shooting
or using things from a moving car works as anywhere. A car carries whoever is in it or on it
(`train::carries`): its middle in the car, or its feet over it from its floor up, past a jump over
its roof, so a player rides a roof, or a doorway, as the inside. Its `Position` stays in the world
for every other rule, worked out from the car's place. Players are drawn where they stand in their
frame, wherever the car is that frame, and the view turns with the car. Creatures don't ride (they
meet the car as a wall). A player walking through a gangway, or jumping from roof to roof, rides
the next car as soon as it leaves its own.

Getting off a moving car, through an open door or off its roof, a player keeps its speed (each
car's place carries its speed for that): its `Momentum`, on top of its own steps, kept in the air
and worn down on the ground (off a train at full speed, it slides about 3 m). Getting on one, the
car's speed comes off it. What it runs into stops what goes into it at once, and that hurts
(`combat::hurt_by_smashes`): nothing at a hand's pace, death at full speed. On a roof or in a
doorway, the world reaches the player: where it has no room for it (the mouth of a tunnel, whose
ceiling is too low over a roof), it is knocked off where it stood, at the car's speed, and smashes
into it. The client works out getting on or off a moving car from where it shows the car, a little
in the past: the server's word corrects it then, a small jump.

## Saves

A server runs the game of one team, and saves all of it (`server/saves.rs`): someone has a save, friends join it. In
the `--save` folder, `map.sukmap` is the map it is played on, written once as the game starts, and `world.ron` what players changed
of it: the trains and their doors, every prop and what is left in it, the paint, the map's doors, broken panes and
switches, the creatures (where they are, how hurt, and whether they are after somebody), which merchant is on the line and how long it is busy, the hour
and the weather, and each player, there or away, with its upgrades.

- **It saves itself**, every 10 s if something changed, and as the server stops. The server started again goes on from
  there: it only looks at `--map` and `--seed` for a new game. The bodies of the dead aren't saved.
- **It stands still while nobody plays** (`players::stand_still`): leaving together saves nobody from what is coming.
- **Who leaves** goes with what it carries, and is back where it was, or in the train if that went on
  without it, more than 60 m away. Who leaves down or dead comes back dead, what it carried on the ground.
- **Nothing comes back** once taken, broken or blown up. Only creatures do.
- **A game over**, or `reset` in the console, ends it: the save is set aside (`.over`, in place of the one
  before), and the server starts a new game, on another map if it grows them. Clients
  join it again by themselves, as they do for a minute when they lose the server (`client/connection.rs`).

`world.ron` keeps the one before beside it (`.bak`), used if the file is damaged; what can't be read is set aside
(`.unreadable`), never written over. A map that can't be read stops the server, rather than starting another game over it.
The format has versions (`saves::Versioned`): a new field needs none, but renaming or removing a kind of prop, item, creature or paint does, or the
saves holding one can't be read any more. There are no accounts yet: whoever joins under a name is that player; one whose name is taken gets a number
after it, and is another.

## Look and sound

The game keeps the frame of a PS2-era open-world game (448 lines, small textures, low-poly models) and
lights it like a film: one rule of light for everything, shadows that agree with each other, and a
palette of its own for every zone.

- **Resolution.** The world and the interface are drawn 448 lines high (the console's usual
  output), then stretched smoothly over the window (`screen.rs`), through an optional composite-video
  filter. *Video → Resolution* can draw them at the window's
  resolution instead.
- **Interface.** It's laid out on a 448-line canvas, so it's as big as on a TV, in the style of
  the world it covers: plates of ink the picture shows through, text the colour of paper, thin lines, one
  amber accent (a lamp's) for what matters, red for what warns, a bold display font for titles and
  figures (`ui/style.rs`). It isn't drawn in the window, so the mouse reaches it through a virtual
  pointer.
- **The main menu** opens on the game itself (`game/title.rs`): a car of the players' train running for
  ever round a ring of tunnels, nobody aboard, its bulbs swaying. The cold lamps of the ways out light it as
  they pass: a shaft through the windows and the mist (`game/beam.rs`, `beam_at` in `retro.wesl`). It has its own
  ambience, which swells with that light. It is a map of the client's own, drawn as a server's is, thirty times a
  second: no server runs, and it is gone once one's map is there.
- **One light for everything.** One material draws the world, still or moving (`game/render.rs`,
  `retro.wesl`), lit per pixel by the same rule: the sky's light, the sun or the moon with its shadow
  map (Bevy's cascades, 70 m), and the lamps, each shaped by its kind (a cone, a tube's wide one, a
  lantern's all around). A lamp's shadows are rays cast once when the map loads, kept in a 48-pixel tile of
  one atlas (`game/lamp_shadows.rs`, about 0.6 ms a lamp): any number of them casts shadows. Who moves
  stops every light as a soft capsule (`render::Stands`), so a player's shadow stretches away from
  each lamp and there is no blob under it. The ground is divided in cells of 6 m that list the twelve
  lamps that light them most. Surfaces shine as their texture says (`Texture::finish`: gloss, relief), the
  years dirty them, the rain wets the ground and leaves puddles, and the air glows around the lamps.
- **The zones' inks** (`game/print.rs`, `print.wesl`). The world is drawn in HDR, its bulbs bloom, then it is
  printed like a lithograph: polished floors and puddles mirror what stands over them, corners darken, a film's
  curve, the zone's three inks (for its dark, its middle and its light), bands of light with a grain
  between two, a dark line around things. Every zone has a `Mood`: its inks, its air, and the colours of its
  lamps, two of them set against each other: petrol and sodium in the tunnels, indigo and candles in the
  brick ones, cyan and magenta in the abandoned station, ultramarine and pink in Kedrovy's night, the blue of the moon in the Zarya, then gold and red once it is lit. The mood
  eases from one to the next as the camera goes (`print::Zone`).
- **Mirrors are windows** (`game/mirrors.rs`): the material `Mirror` shows the world as a second camera sees it, from
  where the eye is mirrored, out through the glass and fitted to it: no bigger a picture than the glass is. It says how
  far things are as the world's own picture does, so they are inked in it too, and is drawn for the nearest mirror in
  sight alone, no further than 40 m (2 or 3 ms on an Iris Xe, in front of one). A player's own head, hidden from its eyes, is drawn there on a copy of
  its body. The fixture `Mirror` hangs in the introduction's shelter, beside the window, and in the hall of Kedrovy's
  first flat. It is glass: it breaks.
- **Windows reflect** (`game/reflections.rs`, `before_glass` in `retro.wesl`): all glass shows the sky, the ground and
  the sun, the more the lower one looks at it. Within 12 m, the two planes of glass nearest to the camera (a side of a
  train, a shop's front) show the world itself, players included, up to 40 m: a second camera draws one of them every
  other frame, a picture of 360 by 225 that is placed on the glass by where each point of it is, so it stays right as a
  train moves. It costs 3 or 4 ms on an Iris Xe, one frame out of two, and nothing away from windows or before a mirror.
- **Broken glass** (`game/glass.rs`, `game/effects/shards.rs`): a pane is cut in triangles, the teeth its frame holds and the pieces.
  Its mesh becomes its teeth's, for whoever comes later too; the pieces, all one mesh stretched, fall, in the car if it
  is a car's, and the 1,500 last ones (about four windows of a train) stay on the ground.
- **Stations have a line** (`shared/src/city/tunnel/dressing/hall.rs`): Malachite, Ruby, Cobalt or Amber, in
  turn along the map. Its stone's name is on the walls and on the signs, its colour on the panels, in the
  lamps hidden behind the cornices and in the mood. The hall's beams, pillars, marble floor, signals and clocks are drawn, never
  collided.
- **Atmosphere.** The sky, the haze, the sun, the ambient light and the lamps are one table of values
  per moment of the day (`game/atmosphere.rs`), mixed with the weather: the sun goes down, the
  moon lights the night from the same place, lamps come on, clouds, rain, fog and snow thicken the haze (fog
  shrinks the view to a few dozen meters). Lamps are of a kind: lanterns, sodium street lamps, bulbs,
  fluorescent tubes, flames, signals, each its colour. A failing one stutters now and then
  (`render::flicker`). What a tunnel module builds under the ground is marked in its vertices' alpha (0 in the
  open, 1 under a roof, 2 underground): there, the light and the air are the zone's, whatever the hour. The camera
  passes from one to the other as it goes down (`atmosphere::Depth`). Rain is streaks and snow is flakes in
  a box around the camera (`game/rain.rs`, one mesh each, rewritten every frame), each falling where it is in the
  world (walking doesn't carry them along), each with a loop whose volume follows it; none falls under a roof.
  Underground, dust hangs in the air the same way. What floats takes the light of the lamps around it
  (`Lighting::Airborne`): flakes shine under a street lamp and are dark away from it, as smoke is.
  The snow on the ground is a value of the atmosphere that the shader reads: it whitens the surfaces facing up
  in the open, slowly settling and melting (`SkyClock::cover`), or staying for good on a map that keeps its
  snow, like Kedrovy's winter night.
- **Textures** are small, tiling and limited to 256 colors, filtered bilinearly with the nearest mip
  level. The city's are projected on its surfaces by position, so its models need no UVs. Every
  surface a material covers (concrete, tiles, bricks, plaster, stone, asphalt, planks, wood,
  painted and corrugated metal, the train's paint and linoleum, fabrics, wallpapers, carpet,
  snow, bark, leaves, earth, Kedrovy's ground) is a public-domain photograph
  (`tools/textures/sources/`), shrunk and graded to the colour of the drawn texture each replaces,
  so that the materials tinting them keep their look. Only what has no such photograph is drawn:
  water and rapids, clouds, fur, feathers, the lit windows, and the effects' sprites (glow,
  smoke, flash, fire, blood and oil, scorch, the hand).
- **Models** are low-poly: about 5,000 triangles for the players' robot (`tools/blender/robot.py`),
  the zombies (`tools/blender/zombie.py`), their kin (`tools/blender/kin.py`) and the Listener (`tools/blender/listener.py`), 7,000 for Grandfather Frost
  (`tools/blender/frost.py`), the only one of its kind, all
  modelled on the skeleton of the original character, which is only drawn from for its clips. Their materials
  are zones, which `game/outfits.rs` colours; how deep a fold is, is in their vertices. What is worn out has
  one red light left, which fails now and then (`outfits::fail`): a player's visor is a bar of amber.
  Cats and pigeons are a few hundred triangles of simple shapes, cut along their skeleton: code
  poses the parts (walk, trot, sit, nap, peck, flap), and their ragdoll is made of the same parts.
- **Petting** is the "pet the cat" meme: at each pat, a cartoon hand (a sprite) comes down on the
  cat's head, which squashes and widens under it over the GIF's ten 20 ms frames.
- **Sound** is 22 kHz, passed through the console's 4-bit ADPCM compression, with a touch of street
  reverb on the world's sounds. Every sound, the interface's included, is made of public-domain
  recordings (`tools/sounds/sources/`) but Kedrovy's winter night (a dead calm, a dog, a far horn),
  synthesized as the recordings of one were a roar of wind, all given that grain by `tools/generate_sounds.py`; footsteps play where the feet land in the walk and run clips; other players' sounds are panned from where they are, and the
  map's ambience loops in the background (a town at night, or a winter night on a map that keeps
  its snow; a town laid over a network brings its own, heard there), with the rain's as loud as it
  rains. Down a tunnel these fade for the tunnels' own (a great hall's room tone, steel
  groaning, a train far off), and the world's sounds play from their variant in
  `sounds/tunnel/`, through a tunnel's longer, darker reverb (voices echo more too); places that make a sound of their own (a
  transformer, a boiler house, a radio, dripping water, a tunnel's draught, a fire) loop it where
  they are, louder the closer one stands. Between the street and the tunnels, through the ground,
  hardly anything carries (`THROUGH_THE_GROUND`). Doors' handles click, a shelter's wheel grinds, and doors creak open, shut, and rattle when locked. Props knock, clank or thud when they hit something:
  the client hears it from how they move (`game/impact_sounds.rs`), the server sends nothing more;
  one grabbed and dragged over the ground scrapes on it, louder and higher the faster it slides.
  Creatures are heard the same way, from what they do: pigeons coo and clatter off, cats meow,
  hiss and purr under pats, zombies groan, drag their feet, snarl as they strike and beat on trains' windows, a Porter whistles as a
  locomotive before it rushes, a Leech crackles as it drinks and a Crawler's castors rattle over the sleepers.
  Zombies and the Listener are machines whose voices fail: recordings crushed to a few bits, spoken on a single
  one, stuttering out of a torn loudspeaker (`crushed`, `one_bit`, `glitched` and `torn_speaker` in the script).
- **Gunfire and explosions.** Effects of the time, in `game/effects.rs`: sprites turned to the
  camera that fade in steps (muzzle flashes, smoke out of the barrel, fire, sparks), a pale trail
  racing from the muzzle to what was hit, spent cases, dust and chips off a wall, sparks off metal, debris and a
  scorch mark. A flash and a blast are lamps of a moment (`Blink`), which light what is around with its shadows; a
  burst's burns steadily, for photosensitive players.
  Bullets leave holes (`game/marks.rs`): a ray looks for what is drawn where the shot stopped, and the hole goes
  where that goes, a car or a barrel. Guns are recorded shots with the slapback of the street; a blast shakes the
  camera.
- **Blows** (`game/melee.rs`). Clubs swing across and back, a hammer comes down, fists take turns, a gun's
  butt goes forward: the wrists follow a few places seen from the eyes, by inverse kinematics. The air
  whistles, lower for what is heavy; where the blow lands, wood knocks, metal clangs, a wall gives dust,
  and the camera and the gamepad shake a little.
- **Fires.** A barrel's, the memorial's, a boiler's: fixtures say where with boxes of the `flame`
  material, which `game/flames.rs` draws as a looping sprite standing up to the camera (flat, in a
  hole), embers flying off it.
- **Interface in game.** What is read at a glance is in the bottom corners, one margin from the edges
  (`game/hud.rs`): health on the left, under the chat; on the right the slots, and over them the gun in
  hand, whose name gives way to what to do about it (reload, find rounds). What a blow took stays red
  on the health for a moment before it goes; low, it is all red, and amber while it mends. What can be done with
  what the player looks at is written under the crosshair, its key in amber. All of it goes while the game
  is paused. The ammunition counter bounces when a shot or a reload changes it, blinks
  red when the gun is empty, and counts picked-up rounds into the total; the list of players is a
  panel like the menus'.
- **Wounds.** Whoever loses health sheds what it is made of: a robot (a player, a zombie, the Listener) drops of
  oil and sparks, a cat or a pigeon a mist and drops of blood (and feathers). They spurt away from the camera and
  stain the ground for a while, and a creature's the wall behind; a pool spreads under who dies, and a blow is
  heard, a dull clank on a robot, a wet thud on an animal.
  The client sees it from the replicated `Health` (`game/wounds.rs`).
- **Voice** is what a PS2 headset gave: 8 kHz, compressed with the console's 4-bit PS-ADPCM. It's
  played from the speaker's mouth with the street's reverb, like the world's sounds, and the
  speaker's head bobs with it: players see who talks, without an icon.

Every asset is generated by a script, so it can be regenerated or replaced (the sounds and
textures from the public-domain recordings and photographs under `tools/`, credited in their
`SOURCES.md`):

```sh
python3 tools/generate_textures.py   # assets/textures/*.png
python3 tools/generate_sounds.py     # assets/sounds/*.wav
# The character, from its high-poly source (in the history, before the low-poly commit):
blender -b --factory-startup --python tools/blender/lowpoly_character.py -- source.glb \
    crates/client/assets/models/characters/character.glb
# Then its crouching clips, made from its standing ones (feet planted by inverse kinematics):
blender -b --factory-startup --python tools/blender/crouch_clips.py -- \
    crates/client/assets/models/characters/character.glb crates/client/assets/models/characters/character.glb
# Then its slide and climb clips, key poses made from its idle one:
blender -b --factory-startup --python tools/blender/traversal_clips.py -- \
    crates/client/assets/models/characters/character.glb crates/client/assets/models/characters/character.glb
# Then its waking clips, from the floor, out of a charger, and a zombie off its wall, the same way:
blender -b --factory-startup --python tools/blender/wake_clips.py -- \
    crates/client/assets/models/characters/character.glb crates/client/assets/models/characters/character.glb
# Then the players' robot, on its skeleton:
blender -b --factory-startup --python tools/blender/robot.py
# And the zombies, their kin (all or some: `-- crawler`), the Listener and Grandfather Frost, on it too:
blender -b --factory-startup --python tools/blender/zombie.py
blender -b --factory-startup --python tools/blender/kin.py
blender -b --factory-startup --python tools/blender/listener.py
blender -b --factory-startup --python tools/blender/frost.py
# What players hold and take (weapons, the camera, the ammunition tin, the first aid case), the trains' engine, battery and horn, all or some:
blender -b --factory-startup --python tools/blender/items.py -- rifle ammo
# The fixtures (buildings, street furniture, trees), the doors' leaves and their handles, all or some of them:
blender -b --factory-startup --python tools/blender/fixtures/build.py -- panel_block garages
# A map as players see it, from places listed in a file, without playing it:
cargo run -p sukid_client --example photo -- crates/shared/maps/kedrovy.sukmap shots.ron out/
# The game itself, its interface included, played by a scene from a file, without a window:
cargo run -p sukid_client --example play -- scene.ron out/
```

A **fixture** is a model and its layout written by the same script (`tools/blender/fixtures/`):
the script that draws a wall writes its collider, so the walls players bump into are the walls
they see. Its layout (`crates/shared/fixtures/<name>.ron`) also lists its doors, lamps, perches,
sounds, the clips its stairs need and the slopes bodies walk its stairs on (steps shallower than a
body is wide would catch it). Its materials are named after the client's palette
(`game/materials.rs`, and `Material` in `shared/city/material.rs`), and a test checks every name.
The scripts keep the numbers things were designed with; the kit builds them `SCALE` (1.15) times
bigger, models and layouts alike, and the doors' leaves follow (`FIXTURE_SCALE`). A door is hung
by `arch.hang` (`doorway`, `gate`), which frames what its leaf leaves open. Shapes the kit
can't make well are modelled in Sculta (a modeller driven by short programs) and kept as meshes
(`tools/blender/fixtures/meshes/<name>.obj`, beside the `.sculta` program that made them), which
a fixture script draws with the kit and gives its colliders: the tunnels' lamps, signals and
buffer stops (`models/metro.py`, true to size).

The same script writes the fixture **piece by piece** (`pieces.py`): `<name>.parts.ron` lists a
part for each call of the kit (a box and its material, solid or not, a collider, a clip, a flight
of stairs, a door, a lamp, a perch, a sound, a swing, or a model of what isn't a box, kept in
`models/fixtures/<name>.parts.glb`), in the group of the model's functions that made it
(`flat 2/sofa`). A map breaks a fixture apart into these parts; a test checks that every fixture
broken apart builds the very colliders, doors, lamps and sounds it did whole.

## Map editor

```sh
cargo run -p sukid_editor                                   # a new map
cargo run -p sukid_editor -- crates/shared/maps/town_square.ron   # an existing one
cargo run -p sukid_server -- --map crates/shared/maps/my_map.ron  # play what you saved
```

The editor places what the game's code already defines: it creates no logic. Its content drawer
lists the elements of the city (house rows, rooftops, the town hall, trees, lamps, benches,
stalls, fountains, the landmarks of the town square), the props, items and supplies, the
creatures, and the places players appear. The terrain is shaped with brushes. The scene is drawn
by the game's own scenery, so what is on screen is what players will see; the file it writes is
the `Map` the server loads (see [Netcode](#netcode)). `F1` lists every control in the editor.

| Input | Action |
| --- | --- |
| Middle button drag (or `Alt` + left) | Orbit around the point under the mouse; with `Shift`, pan |
| `Space` + left button drag | Look around, as the right button does (for a pad without one) |
| Wheel | Zoom towards the mouse |
| Right button held + `W` `A` `S` `D` | Fly (`Q` down, `E` up, `Shift` faster, wheel: speed) |
| Arrow keys | Pan along the ground |
| `F` / `Home` / `T` | Frame the selection / the whole map / look straight down |
| Click | Select (the list on the right works too; double-click goes there) |
| `Shift`+click, drag a box | Add or remove one thing, or select everything inside a box (`Shift` adds to the selection) |
| `Ctrl+A`, `Esc` | Select everything, select nothing |
| `Q` / `W` / `E` / `R` | Select (the default: nothing moves) / Move / Rotate / Scale handles on the selection |
| Click a card of the drawer | Arm it: click on the map to place, `Q` `E` turn it, `F` flips a row's street side, `Esc` stops |
| `2`, then left button held | Paint the terrain: raise, lower, smooth or flatten; `[` `]` resize the brush; `Ctrl`+click picks a height |
| `Delete`, `Ctrl+D` | Delete, duplicate the selection |
| `Ctrl+C`, `Ctrl+V` | Copy, paste the selection (each paste lands a step further aside) |
| `Ctrl+Z`, `Ctrl+Y` (or `Ctrl+Shift+Z`) | Undo, redo |
| `Ctrl+N`, `Ctrl+O`, `Ctrl+S` (`Shift` to choose a file) | New, open, save |

The letter shortcuts follow the letters printed on your keys, so they work on AZERTY and QWERTY
alike; the flying keys follow the position of `W` `A` `S` `D`.

Things worth knowing:

- **Several things at once:** the handles sit at the middle of the group, and everything in it moves
  (and, for props and creatures, turns round that middle) together. Dragging any selected thing
  drags them all; delete, duplicate and *Drop the props on the ground* act on all of them. A group
  can't be scaled.
- **Move, Rotate, Scale** show handles only where they mean something. Props and creatures turn
  freely, and so does every element placed in one spot (monuments, stalls, fountains, trees,
  lanterns, benches): its model and its colliders turn together around its middle, whatever the
  angle, and scales as a whole (a handle at its east edge, or the Transform panel) from 0.05 to 50
  times. Rows of houses turn by quarters (houses are lined up along the axes) and resize by their
  ends; blocks of rooftops resize by their edges. Everything with a place (buildings, rows, props, places to appear) can be put at any height: the
  Position row has `y` and an arrow goes up, and what floats is solid from where it floats. Props
  also turn about all three axes (three rings) and scale like the rest, their collider and
  mass with them. Creatures keep the size their behavior is made for, and the editor says so.
- **Imported assets.** *File > Import asset* brings a `.glb` model or a `.png` texture (at most
  512 x 512) into the map. A model is a static object: solid from the box measured at import, drawn
  with the colors of its file (or covered with an imported texture). A texture paints the ground
  (the *Paint* terrain brush, ten at most) or covers a model. The drawer's *Imported* tab lists them;
  the Map section removes the ones nothing uses. Props, creatures and places to appear are described by the same pose; maps written before poses
  still open. A map is saved as a `.sukmap` pack: its RON and
  its assets, deflated. The server sends the pack after the connect token, so assets can be big
  (at most 48 MiB packed).
- **Terrain** is a grid of heights (at most 16,384 samples) and, for each cell, what it is painted
  with (grass, dirt, sand, rock, cobbles, flagstones, or an imported texture). Buildings, trees and lamps stand on the ground under their foot: select one
  and use *Level the ground under it* first. After sculpting, *Drop props on the ground* rests the
  props on the new relief. The drop tower and the training yard are laid out along the axes: they
  can be moved (and stand on the ground under their foot) but not turned or sized. The ground, the
  plaza, the avenue ends and the horizon cover the whole map: they are added or removed, not
  placed.
- **Problems** lists what a player would run into (a place to appear inside a wall, a prop under
  the ground, no ground element, a terrain that doesn't reach the map's limits). The map is checked
  on save, on open, and when asked; clicking a problem goes to it.
- **Fixtures** (the drawer's buildings and street furniture of the game, by kind) turn freely but
  keep their size: their stairs and doors are made for a player's. *Break apart* (in the
  inspector) makes each of its walls, windows, doors, lamps, colliders and stairs a **part** of its
  own, in the place of the fixture, in a group named after it.
- **Parts** are where they say in the world, whatever the ground under them (the shelter's are
  under it). A click picks the part under the mouse in space, inside a building too; a drawn part
  inside a collider wins over the collider. `G` selects the group of the selected parts (a
  window), again the group above (the wall, then the building); the inspector's breadcrumbs do the
  same. *Scale* gives a part a handle on each face: dragging one sizes it along that axis, the
  opposite face staying put. The inspector sets a part's size, material, whether it is solid or
  stops bodies only, a door's style, a lamp's light (and whether it is failing), a water's drop
  and speed, a tunnel shell's or a rail's length and bend. Colliders without a drawing show blue,
  stairs as walked green, invisible walls orange, tunnels' portals magenta. The drawer's *Parts*
  tab places blocks, colliders, stairs, doors, lamps, perches, flowing water, tunnel shells, rails
  and portals; its *Tunnels* tab places whole tunnel modules (see [Tunnels](#tunnels)). Glass breaks in the
  game, whatever box is made of it. *Invisible walls* stop players
  and creatures (not props nor shots) and are only drawn in the editor, orange; place them where
  the terrain could be climbed out. They mark the end of play: the population never brings a
  creature in where every way to a place to appear crosses one. *Sounds* loop where they stand. Doors are shown closed.
- **Sky.** The Map section sets the time of day and the weather the server starts with, shown in
  the view as they will be (the rain's streaks and the snow's flakes are only drawn in the game, but the white ground is), and whether to keep
  them, and the snow on the ground for good (a map made for the snow): otherwise the day goes by and the weather changes from there. A map written before skies
  existed starts in the late afternoon.
- **Creatures** placed on the map stand where it says when the server starts, besides those the
  server's population adds (`--npcs zombie=0,cat=0,pigeon=0` leaves only yours). Nothing replaces
  them when they die.
- Saving writes beside the file, then replaces it, so a crash can't leave half a map; closing the
  window, `New` and `Open` ask first when there are unsaved changes.
- The editor never runs the game's rules. To try a map, save it and start a server with `--map`.

## Configuration

### Server

| Flag | Environment variable | Default | Description |
| --- | --- | --- | --- |
| `--bind` | `SUKID_BIND` | `0.0.0.0:7777` | Address to listen on (UDP and TCP) |
| `--max-players` | `SUKID_MAX_PLAYERS` | `32` | Maximum number of connected players |
| `--name` | `SUKID_NAME` | `Sukid server` | Name shown in clients' LAN server list (32 bytes at most) |
| `--no-lan` | `SUKID_NO_LAN` | off | Don't answer LAN discovery probes |
| `--day-minutes` | `SUKID_DAY_MINUTES` | `20` | How long a day lasts, from one noon to the next (0.1 to 1440); a map that keeps its sky ignores it |
| `--npcs` | `SUKID_NPCS` | 18 pigeons, 6 cats, 30 zombies | Creatures of the city, changing the default: `kind=count` pairs, such as `zombie=0,cat=10` |
| `--map` | `SUKID_MAP` | none: a journey | The map of a new game, instead of a network grown from a seed: a map file (`.sukmap` pack, or RON: see `crates/shared/maps/`, such as `kedrovy.sukmap`): clients receive it when they join |
| `--seed` | `SUKID_SEED` | random | The seed of a new game's network of metro tunnels, Kedrovy and the Zarya over two of its stations and [the introduction](#the-introduction) at its start (see [Tunnels](#tunnels)) |
| `--save` | `SUKID_SAVE` | `save`, in the current folder; nowhere with `--map` | The folder the game is saved in, one server at a time: the game there goes on, whatever `--map` and `--seed` say (see [Saves](#saves)) |
| — | `SUKID_PRIVATE_KEY` | random per process | 64 hex characters, shared with a token backend |

The server needs **UDP and TCP on the same port**: TCP is only used to hand out connect tokens.

**The console.** The server obeys what is typed in its terminal (nothing of it goes through the
network). `help` lists the commands, `help give` explains one:

| Command | What it does |
| --- | --- |
| `players` | List who plays (state, health, place, latency), and who is away |
| `info ada` | Everything about a player: where it is, its health, its train, what it carries |
| `reset` | End the game for everyone, and start a new one (see [Saves](#saves)) |
| `kill ada`, `heal ada` | Kill a player (with others standing it goes down first: again finishes it), or give it its health back |
| `godmode ada` | Let a player fly through everything, hurt by nothing, its battery always full, where it looks (Jump goes up, Crouch down, Run faster); again puts it back on its feet |
| `give ada rifle`, `give ada engine` | Put an item in its hands, or a prop in front of it, up to 20 at once (`give ada crate 5`); `give` alone lists them |
| `tp ada bob`, `tp ada 10 4 -20` | Move a player to another, or to a place |
| `set time 22`, `set weather fog`, `set zombie 0` | Change the hour, the weather, the length of a day, when the next blackout comes, how many of each creature live there; `set` alone lists them with their values |
| `merchant ada` | Call the merchant to the station nearest a player, even while its line is busy |
| `stop` | Save the game and stop |

A player goes by the beginning of its name, in "quotes" if it has spaces. In the background of a shell, start the server with `< /dev/null`.

LAN discovery also needs **UDP 7778** (the game's port plus one) open in the firewall. It binds the
`--bind` IP on that port; if the port is busy (a second server on the same machine, say), the server
logs a warning and runs without discovery, which never stops the game. A server on another port
than 7777 is still found, since the answer carries the game's port.

In the game, the **?** of the menu's LAN panel explains how to host on Windows, Linux (firewalld,
or ufw and iptables) and macOS, with commands to copy: they open the ports for the time of a game
where the system allows it. The game itself never changes a firewall.

A client needs no open port to *join*, but to *find* servers it must accept their answers: they
come from the server's own address, not the broadcast address the probe went to, so a stateful
firewall (NixOS's, for one) sees new traffic and drops it. Accept UDP from source port 7778 on the
local network, for instance on NixOS:

```nix
networking.firewall.extraInputRules = ''
  ip saddr 192.168.0.0/16 udp sport 7778 accept
'';
```

### Client

```sh
cargo run -p sukid_client -- --host 192.168.1.10 --port 7777 --connect   # join directly
cargo run -p sukid_client -- --connect --simulate-network poor           # test under lag and loss
cargo run --release -p sukid_client -- --diagnostics                      # log frame times, a census
cargo run --release -p sukid_client --features profile                    # record a trace-*.json
```

`--help` lists every flag. Settings are saved in `~/.config/sukid/settings.ron` (the OS config
directory elsewhere). *Settings → Video* has the vertical sync and a frame rate limit (30 to 144).

`--diagnostics` logs every 2 s how long frames take (median, 95 %, worst, refreshes missed at
60 Hz), and every 10 s a census: entities by kind and the assets made while playing. A game that
slows down the longer it runs shows there what it keeps. `--diagnostics passes` also times every
render pass on the CPU and the GPU, which itself costs frames. The `profile` feature records every
system's spans into a trace for https://ui.perfetto.dev (some 200 MB a second: keep it short).

The client loads its assets from the `assets` folder next to its executable (or from
`BEVY_ASSET_ROOT`), and otherwise from `crates/client/assets`, so it can be started from any
directory during development.

## Deployment

Each push to `main` publishes a server image, and each release a versioned one:

```sh
docker run -d --name sukid -p 7777:7777/udp -p 7777:7777/tcp \
  -v sukid-saves:/saves ghcr.io/ms-tristan/sukid-server:latest
```

The `sukid-saves` volume keeps the game when the container is replaced.

Docker's bridge network doesn't forward LAN broadcasts: for the container to show up in clients'
*Local network* list, run it with `--network host` (and no `-p`) instead.

The image runs as an unprivileged user and stops gracefully on `docker stop` (SIGTERM). Pass
`-e SUKID_PRIVATE_KEY=...` to share the key with a token backend.

To publish a release with Linux and Windows archives and a versioned image:

```sh
git tag v0.1.0 && git push origin v0.1.0
```

## Development

```sh
cargo test --workspace                                  # unit tests and the end-to-end test
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all
```

The end-to-end test starts a real server and headless clients over localhost sockets.

Continuous integration ([`ci.yml`](.github/workflows/ci.yml)):

| Trigger | Jobs |
| --- | --- |
| Pull request | Format, Clippy, Test, cargo-deny (vulnerabilities, licenses, sources) |
| Push to `main` | The above, plus MSRV check, Linux release build, server image on GHCR |
| `v*` tag | The above, plus Windows build and GitHub Release |

Changes touching only documentation, `.claude/`, `.10x/` or `tools/` skip the CI. A separate
[`protocol.yml`](.github/workflows/protocol.yml) check fails a PR that changes `protocol.rs` or
`auth.rs` without bumping `PROTOCOL_REVISION` (label `protocol-compatible` to skip it).

Dependabot opens grouped weekly updates for Cargo and GitHub Actions. Bevy, Lightyear and Avian
only receive patch updates: their minor versions break the API and are upgraded by hand.

### Contributing

- Branch from `main` and open a pull request; the [template](.github/pull_request_template.md)
  lists what to check (tests, playtest with two clients, protocol, server validation).
- Commit messages and PR titles follow [Conventional Commits](https://www.conventionalcommits.org)
  (`feat(client): ...`, `fix(server): ...`).
- The server denies `unwrap`/`expect` outside tests: a panic would stop the game for everyone.
- [Claude Code](https://claude.com/claude-code) users get the project's guidance
  ([`CLAUDE.md`](CLAUDE.md)), Rust and Bevy 0.20 skills, and a hook that formats edited Rust files
  (`.claude/`, needs `jq`).

## Architecture

```
crates/
├── shared/     what both sides must agree on
│   ├── config.rs     tick rate, default port, protocol version
│   ├── protocol.rs   replicated components, input type, their registration
│   ├── player.rs     movement rules, run by the server and by client-side prediction
│   ├── jump.rs       jumps: coyote time, buffered presses, variable height
│   ├── slide.rs      slides: starting one, friction and slopes, part of the movement rules
│   ├── climb.rs      climbs: finding a ledge within reach, the path onto it
│   ├── obstacles.rs  collisions of players with heavy props, part of the movement rules
│   ├── aim.rs        where players aim, as sent in inputs
│   ├── props.rs      kinds of props (shape, weight...), and finding the one aimed at
│   ├── items.rs      kinds of items, using them: guns' magazines, reloads
│   ├── pickups.rs    supplies lying around: ammunition and first aid
│   ├── decorations.rs what trains are decorated with: armchairs, lamps, plants, a gnome, the map of the lines
│   ├── explosions.rs blasts of the red barrels: reach, damage, the rockfalls they clear, the message telling
│   │                 clients
│   ├── hits.rs       the message telling a shooter that a shot hurt someone (the hitmarker)
│   ├── sky.rs        the time of day and the weather, and the map's starting sky
│   ├── inventory.rs  hotbar slots and what they contain, rounds carried
│   ├── npc.rs        kinds of creatures (body, health, looks), what they do, finding them on a line
│   ├── life.rs       alive, downed or dead, causes of death, how much falls and impacts hurt
│   ├── ragdoll/      the parts and joints of the bodies the dead leave: human, cat, pigeon
│   ├── map.rs        the map as data (RON): the city's elements, spawn points, limits, props,
│   │                 creatures, terrain, sky; loading it, and keeping the arena in step with it
│   ├── doors.rs      doors: their styles, where a leaf is at a swing, which way it opens, which
│   │                 door a player uses
│   ├── blackout.rs   whether the power is cut
│   ├── hall.rs       great rooms above the ground, with their own air and power: the Zarya
│   ├── gate.rs       the sealed gate: its places, its fuses and boards, what each feeds, how it rises
│   ├── introduction.rs  the introduction's places (old chargers, camps, levers, props, marks) and its levers
│   ├── samovar.rs    how far a samovar warms, and when
│   ├── battery.rs    the crew's charger, its batteries and the robots' own: how long they last, charging
│   ├── glass.rs      panes of glass, which break: which are broken, one component for all
│   ├── paint.rs      spray cans' colours, splats (an entity each, on what they're painted on),
│   │                 paint in the eyes
│   ├── uses.rs       what props do when used: levers, switches
│   ├── upgrades.rs   the kits robots are improved with, and what each does
│   ├── vehicles.rs   kinds of vehicles (size, mass, what they take), wrecks
│   ├── train/        the trains' cars: their frames, their kinds and layouts (`trains/*.ron`), their doors,
│   │                 how they collide and stop shots; `rail.rs` where a car stands on the track,
│   │                 `motion.rs` how a train moves along it, pulled by hand, `pump.rs` who pumps a
│   │                 handcar, and which way, `switch.rs` the
│   │                 junctions' switches, set by hand, `controls.rs` what a driver works: the brake,
│   │                 the horn's button, the end doors' handles, `stall.rs` what the merchant sells, its
│   │                 prices, where it hands things over
│   ├── terrain.rs    the relief: a grid of heights (centimeters) and what each cell is painted with
│   ├── relief.rs     the whole ground: the terrain and the towns' finer terrains laid over it
│   ├── pose.rs       how a thing of the map stands (position, yaw, pitch, roll, scale) and
│   │                 which of that it is free to change
│   ├── pack.rs       the map file: the RON map and its assets, deflated (`.sukmap`)
│   ├── model.rs      reads the `.glb` models a map brings (triangles, colors, bounds)
│   ├── arena.rs      the map as the rules see it (a resource): obstacles, ground (flat or the
│   │                 terrain), limits, the colliders stopping props and shots, spawn points,
│   │                 perches
│   ├── names.rs      player names, and the characters the interface can show
│   ├── chat.rs       chat messages and lines, cleaning them
│   ├── emotes.rs     kinds of emotes, what interrupts them
│   ├── voice.rs      voice packets, PS-ADPCM codec
│   ├── discovery.rs  LAN discovery packets (probe and announce), their wire format
│   ├── city/         the elements a map lists (houses, monuments, street furniture, the drop
│   │                 tower, the training yard, fixtures, invisible walls, sounds, parts, tunnel
│   │                 modules),
│   │                 building them into colliders (boxes, cylinders, blocks, ramps, slopes),
│   │                 clips, doorways, perches of birds and what a canvas draws; `fixture.rs`
│   │                 reads the fixtures' layouts and parts (`fixtures/`, written by
│   │                 `tools/blender/fixtures`) and breaks a fixture apart; `material.rs` the
│   │                 materials parts are made of; `water.rs` flowing water; `swing.rs` swings;
│   │                 `tunnel/` the metro's modules (`tunnels/`), their shells, tracks, rails and
│   │                 portals, the room a train needs, what dresses them (`dressing/`), and the networks
│   │                 grown of them (`network/`)
│   ├── auth.rs       connect-token handshake (wire format)
│   ├── maps/         map files: town_square.ron, the default, built into both binaries;
│   │                 kedrovy.sukmap and the textures of its ground (kedrovy_assets/);
│   │                 mall.sukmap, the Zarya;
│   │                 tunnels.ron, every tunnel module end to end; outpost.ron, a
│   │                 snowfield over a station
│   ├── tunnels/      the tunnel modules, maps of parts built into both binaries
│   ├── trains/       car.ron, handcar.ron, flat.ron and merchant.ron, the layouts of the trains' cars, written by tools/blender/fixtures
│   └── examples/     kedrovy.rs, which laid Kedrovy out; mall.rs, which writes the Zarya; break_apart.rs, which breaks a map's
│                     fixtures into parts; refit.rs, which brings a rebuilt fixture to a map where
│                     it was broken apart; tunnel_modules.rs, which laid the tunnel modules out, and
│                     still builds the introduction (`tunnel_modules/introduction.rs`: its
│                     rooms, and `introduction/dressing.rs`: its lamps and what it is dressed with) and the gate's
│                     chamber (`tunnel_modules/gate.rs`)
├── server/     headless, authoritative server
│   ├── network.rs    netcode server, token endpoint, links, graceful shutdown
│   ├── netcode_log.rs  why connections fail, reported at a bounded rate
│   ├── auth.rs       connect-token issuer
│   ├── players.rs    spawns players, authorizes inputs, measures their latencies
│   ├── physics.rs    physics simulation of the props
│   ├── props.rs      spawns props, players pushing them
│   ├── grabs.rs      players dragging props
│   ├── giving.rs     players giving each other their battery
│   ├── items.rs      picking up and throwing items, what sets them off as they lie, taking supplies
│   ├── explosions.rs barrels and worn-out vehicles going off, one setting off the next, props
│   │                 blown away
│   ├── console.rs    the commands typed in the server's terminal: players, gifts, the sky, a new game
│   ├── sky.rs        the clock and the weather, told to clients when they join and now and then
│   ├── doors.rs      hangs the map's doors, swings them, never through a body it can't push aside
│   ├── trains.rs     puts the map's trains' cars on the rails, moves them as players pull them,
│   │                 opens their doors for who uses them, slides them, never shut on a body, sets
│   │                 the junctions' switches; trains/controls.rs: their brakes and horns; trains/battery.rs:
│   │                 what drains their batteries and the robots', and the end of the game;
│   │                 trains/hoist.rs: the introduction's hoist, and what hangs from it;
│   │                 trains/wrecks.rs: what others left on the rails, unbolted, brought back to life;
│   │                 trains/merchant.rs: the merchant's telephones, its visits, its sales and its end
│   ├── saves.rs      the whole game, saved to a file and laid over its map again, and its end
│   ├── glass.rs      the broken panes, and which panes a shot or a blast breaks
│   ├── paint.rs      the splats of spray cans, in the frame of what they land on, paint in the eyes
│   ├── combat.rs     hits (lag-compensated), falls, impacts, creatures' blows, blasts, drowning,
│   │                 first aid, deaths and respawns, with combat/: reviving the downed, or losing them
│   ├── npcs/         creatures: senses, noises, behaviors (pigeon, cat, zombie and what tells its kin
│   │                 apart (kin), listener, frost, and how the last three hunt, and the siege of a train), locomotion, the ways inside a hall
│   │                 (paths), population, petting
│   ├── ragdolls.rs   the bodies of the dead: jointed props, put to sleep once still
│   ├── salvage.rs    stripping a zombie's body of its parts
│   ├── level.rs      spawns the props the map lists, and what lies in its stations (`dressing::finds`)
│   ├── mission.rs    the engine to find in the town, and the pack it draws midway
│   ├── surprises.rs  car alarms, a radio calling, blackouts, what a strongbox keeps
│   ├── gate.rs       the sealed gate: the fuses its boards hold, its rise
│   ├── introduction.rs  the introduction: its camps, its levers, what the handcar's first roll wakes
│   ├── samovar.rs    the samovars' warmth
│   ├── store.rs      which halls have power, and the shutters which roll up once they do
│   ├── uses.rs       what a player uses: an engine's lever, a lamp's switch
│   ├── chat.rs       relays chat lines, announces arrivals and departures
│   ├── emotes.rs     starts and ends emotes
│   ├── voice.rs      forwards voices to the players within earshot
│   ├── allowance.rs  how often each client may chat, emote and send voice
│   ├── discovery.rs  answers LAN discovery probes (tests in `tests/discovery.rs`)
│   └── settings.rs   configuration, private key
├── editor/     the map editor (a binary of its own, `editor`)
│   ├── document/     the map being edited: changes, undo, atomic saving (`mod`), what is on it
│   │                 one thing at a time (`items`), and a selection at a time (`group`); parts,
│   │                 their groups, breaking a fixture apart (`parts`)
│   ├── catalog.rs    what the content drawer lists (every kind the game defines)
│   ├── interaction.rs  the tools: select, place, terrain brush; the keyboard shortcuts
│   ├── gizmo/        the move, rotate and scale handles: their layout (`layout`), what dragging
│   │                 one changes (`drag`, plain functions with tests) and their drawing
│   ├── camera.rs     orbit, pan, zoom, fly and framing, with their math as pure functions
│   ├── brush.rs      what a stroke does to the terrain's heights, levelling under a building
│   ├── picking.rs    what the mouse points at: the ground, props, parts and fixtures in space,
│   │                 elements
│   ├── footprint.rs  where elements stand, for outlines and clicks
│   ├── validate.rs   what is wrong with a map: spawns in walls, props under the ground...
│   ├── sync.rs       keeps the drawn city, props and creatures in step with the document
│   ├── overlay.rs    outlines, the brush, spawn points and the grid, drawn over the scene
│   ├── ui/           egui panels, one file each: toolbar, content drawer (with `icons`),
│   │                 inspector (a part's fields in `part_fields`), dialogs (and the controls
│   │                 window), status bar, theme
│   └── files.rs      the maps folder, names to paths
└── client/     game client
    ├── connection.rs connection lifecycle (token request, connect, disconnect)
    ├── menu.rs       main menu: the name, then the local network or a direct connection
    ├── host_help.rs  the LAN panel's "?": how to host a game, per system
    ├── menu_prompts.rs   with a gamepad, the line saying which buttons do what in the menus
    ├── gamepad.rs    gamepads, with gamepad/: pad styles and button names, which device is in
    │                 use, sticks, menus (typed as keys), ignored without focus
    ├── discovery.rs  looks for servers on the local network while in the menu
    ├── settings.rs   player settings and key bindings, saved to a RON file
    ├── settings_menu.rs  the settings screen and its sections, with settings_menu/: controls,
    │                     bindings, their navigation, confirmation dialogs, microphone
    ├── audio.rs      sound effects: files, volumes, playback
    ├── microphone.rs records the chosen microphone, lists the devices
    ├── ui.rs         the interface (Bevy's headless widgets), with ui/: style (palette,
    │                 fonts), widgets, gamepad symbols in text, navigation, feedback (looks, sounds)
    ├── screen.rs     the 448-line picture, composite-video pass, death and hurt
    ├── game/scene.rs what the editor borrows: the game's drawing of a map, models of props and
    │                 creatures, thumbnails of them
    ├── game/         the main menu's scene (title) and the light that passes it (beam), city (and the fixtures' materials), doors, their handles, rain and snow, the spray of
    │                 waterfalls, glass, what it reflects (reflections), mirrors, swings, vehicles, trains, what drives them (driving), their couplings and gears, the crew's charger, the air, the light and the moon of a hall (hall), its breaker and trolleys (store), the merchant and its telephones, what robots are improved with (upgrades), the sealed gate and what its fuses light (gate), the flashlight, the blackout, the streets' surprises, the map of the lines (line_map), players, creatures
    │                 (npcs/: looks, posed parts, zombies, what their kin show, sounds, petting), props and held items
    │                 (posed arms, reloads), bodies of the dead,
    │                 wounds, hitmarker, effects (gunfire, explosions, pieces of glass), marks (bullet holes, blood and oil on walls), flames, blows (melee), decals, paint (splats,
    │                 paint in the eyes), death screen, camera, own body
    │                 seen in first person (first_person), aiming,
    │                 input, HUD, ammunition counter, player list, item wheel, vibrations, hands
    │                 holding ledges (grips), rendering (render, lamp_shadows, print, textures, atmosphere, rain, coronas, carried_lamps,
    │                 draw distances), impact sounds, name tags, chat, emotes and gestures, voice
    │                 (microphone, playback)
    └── assets/
        ├── textures/   world textures, fur and feathers, the petting hand, blood, smoke, flashes,
        │               scorch marks, generated by tools/generate_textures.py (from the photos
        │               of tools/textures/sources/ for the main surfaces)
        ├── sounds/     WAV sounds and ambience, generated by tools/generate_sounds.py from the
        │               recordings of tools/sounds/sources/, `tunnel/`
        │               the world's sounds as heard down a tunnel
        ├── models/     glTF models (the character is lightened by tools/blender/lowpoly_character.py,
        │               its crouching clips made by tools/blender/crouch_clips.py, its slide and
        │               climb clips by tools/blender/traversal_clips.py, its waking clips by
        │               tools/blender/wake_clips.py; the players' robot, on its skeleton, by
        │               tools/blender/robot.py, zombies by tools/blender/zombie.py, their kin by tools/blender/kin.py, the Listener by
        │               tools/blender/listener.py, and Grandfather Frost by tools/blender/frost.py; weapons, supplies, the flashlight, the engine, the battery and the horn, in items/, by tools/blender/items.py)
        ├── shaders/    the world's material (retro.wesl) and the screen pass (screen.wesl)
        └── fonts/      the interface's fonts (SIL Open Font License, see the OFL files), and the
                        gamepad symbols, made by tools/generate_button_font.py
```

The client and server crates are libraries with a small `main.rs`: `ServerPlugin` and
`ClientNetworkPlugin` run headless, which is what the end-to-end test uses (and what bots would).
[`vendor/`](vendor/README.md) holds patched copies of dependencies.

### Netcode

- **Fixed timestep.** Both sides simulate at 64 Hz in `FixedUpdate`. Movement (walking, running,
  jumping, crouching, sliding, climbing) is a pure function of the input and the player's state
  ([`player::step`](crates/shared/src/player.rs)), shared by both sides.
- **Inputs only.** Each tick, a client records a [`PlayerInput`](crates/shared/src/protocol.rs)
  (8 or 9 bytes: direction, held buttons, hotbar slot and aim) that Lightyear sends with redundancy
  against packet loss. Clients never replicate state.
- **Talking.** Besides inputs, clients send messages: chat text and emote requests (reliable,
  ordered), and voice packets (unreliable). The server sends chat lines to everyone, replicates
  emotes (`Emote`) like any state, and forwards each voice packet to the players within 40 m. A
  name travels in the connect token and is replicated once (`PlayerName`).
- **One map on both sides.** The server loads the map and sends it with the connect token, so the
  client builds the same arena (`Arena`, from the `Map` resource) before its first tick, whatever
  files it has. The city is deterministic: elements in order, random details seeded by the map.
- **Authoritative server.** The server applies inputs and replicates `Position`, `FramePosition`,
  `Heading`, `VerticalVelocity`, `HorizontalVelocity`, `Stance`, `Traversal` and `JumpTiming` at
  32 Hz, as well as health, inventories and props.
- **Jump timing.** Coyote time, the jump buffer and variable height are counted in ticks by
  `player::step` (`JumpTiming`: ticks left for each, and whether the button was held the tick
  before, to tell a press and a release). The owner predicts them, and a rollback replays them.
- **Slides and climbs.** They are part of the movement, so prediction and rollbacks cover them. A
  slide keeps the speed it started with in `HorizontalVelocity` (a run that just ended still
  slides, as when a gamepad's crouch ends the run), and its low body is `Stance::Sliding`, which
  hits and aims use like the other stances. A climb is a path decided when it starts
  (`Traversal::Climb`: from, to, ticks so far): the server finds the ledge itself, from the
  position and the inputs, and others see the climb switch in step with the interpolated position.
  Waking is one too (`Traversal::Waking`, ticks so far), predicted to its end.
- **Prediction.** A client simulates its own player immediately; when the server's state for a
  past tick disagrees, Lightyear rolls back and replays the newer inputs, and the visual error is
  smoothed out over a few frames (correction). Frame interpolation smooths rendering between ticks.
  Where a player stands is checked in its frame (`FramePosition`), never as its `Position`: a
  passenger's feet in its car don't depend on where its client sees the car, so walking in a moving
  train is never corrected (the end-to-end test walks one under a poor network and counts no
  rollback).
- **Interpolation.** Other players are displayed slightly in the past, between two server updates.
- **Props.** Only the server simulates physics; clients interpolate the result, so a dragged prop
  follows the crosshair with the latency of the connection. Props at rest sleep, and aren't re-sent.
  A heavy prop blocks players as part of `player::step`, which clients predict: they agree with the
  server unless the prop is moving. Light props never slow players down, so they can't cause
  mispredictions.
- **Items.** Selecting a slot and using an item (cooldown, animation, sound) are predicted, and so
  are the rounds a gun spends and its reloads: the magazine and the rounds carried are part of the
  predicted `Inventory`, and `Trigger` remembers whether the trigger was let go, for a rollback to
  replay presses (a pistol fires once per press). What the use does to the world, picking up,
  throwing and taking supplies are decided by the server.
- **Doors.** The server hangs one entity per doorway the arena lists (`Door`, its place there),
  swings it (`DoorSwing`, interpolated by every client like a prop) once its latch has let it go, and
  counts how many times it was tried while shut (`DoorTries`): clients turn its handle each time, and jerk it
  if it stays shut. Where a leaf is follows from its doorway and its swing, so the owner's
  prediction collides with the door it sees; a moving door may be mispredicted, like a prop.
- **Trains.** The server spawns one entity per car of every train the arena stands on its rails,
  and of every player's own (`Car`, its train and its place in it), places it (`CarPlace`, its frame) and slides its doors
  (`CarDoors`, its end doors too), both interpolated by every client; what a driver worked in it is `CarControls`,
  shown as it comes. Where its walls and leaves are follows from
  them and the car's layout, which both sides embed, so the owner's prediction collides with the
  car it sees. A train's motion is the server's alone: a player pulls it by grabbing a car as it
  grabs a prop (`Grabbed`, on the car), so it may be mispredicted against a moving one, like against
  a moving prop. A client may hear of a passenger before its car: the passenger waits for it,
  and only the server puts a rider of a car gone back in the world.
- **Explosions.** The server decides when a barrel goes off and what the blast does, and tells every
  client where it happened (`Explosion`, reliable but unordered, on its own channel) for them to
  show and hear it. The rest is replicated as usual: the barrel gone, props flying, health lost.
- **Hit confirmations.** A shot that hurts a player or a creature is told to the shooter alone
  (`HitConfirmed`, on the same channel as explosions), for the client to show the hitmarker: the
  target's health shows up later and says nothing of who caused it.
- **Sky.** The server owns the time of day and the weather. It tells every client (`Sky`, reliable,
  on the explosions' channel) when it joins, when the weather changes and every 15 s; in between,
  each client runs the clock by itself, which costs no bandwidth. The map's starting sky and
  whether it stays frozen travel with the map.
- **Latencies.** The server writes how long each client's messages take to come back (`Latency`),
  every 2 s, for the list of players.
- **Aiming.** The crosshair belongs to the client's camera. Inputs only carry the direction from the
  player's eyes to what is under it (a prop, a player or the city), and the server looks for a
  target along it, within reach. Players face their aim at once (predicted), except feet first in a
  slide and against a wall they climb; others see where they aim through the replicated `Aiming`,
  and their head look up and down through `Gaze` (one byte, sent only when it changes).
- **Lag compensation.** Clients report their interpolation delay with their inputs. The server
  keeps the last quarter second of every player's position, and judges a hit against where the
  shooter saw its target, never further back than that.
- **Damage and death.** Only the server changes `Health` and `Life`. `Life` is also predicted by
  the owner: it stops its predicted movement and uses, and a rollback replays each tick with the
  life the player had then. A downed player (`Life::Downed`) isn't alive to any rule: only its aim
  still goes out (`Aiming`), for others to see its head turn, and the server takes its voice from
  its body. When it dies and since when it is being revived are ticks in `Life`: nothing is sent as
  they count. Others see deaths and respawns interpolated, in step with the player's
  position. A respawn cuts the owner's view to the spawn point instead of smoothing the jump.
- **LAN discovery.** Outside the game connection, while in the menu a client sends a probe every
  2 s, broadcast to `255.255.255.255:7778`, to the broadcast address of each local network (like
  `192.168.1.255:7778`: a VPN routes `255.255.255.255` into its tunnel, not this one) and to
  `127.0.0.1:7778`, for a server on the same machine. A server answers the sender with its name,
  players, game port and protocol id; the client takes the server's IP from the packet, and lists a
  server on its own machine once, as `127.0.0.1`. The format has its own magic and version, so it
  isn't part of `PROTOCOL_REVISION`: a change to it bumps its own version.
- **Creatures.** Only the server simulates them, every tick: they sense who is around, decide what
  to do, and move under the same rules as players' bodies (zombies with `player::step` itself).
  Clients interpolate `Position`, `Heading` and `Activity` (what they do, which switches like a
  stance), and animate and voice them from it. Their health and life are the players' components,
  written by combat alone. A pat is a player's input: the server finds the cat aimed at, and
  replicates a count of pats (`Pats`) that every client plays.
- **Bodies.** A ragdoll is props held by joints (eleven for a human, seven for a cat, four for a
  pigeon), simulated on the server and interpolated like the others; the client drives the
  character's bones with a human one, and draws an animal's parts where they are. The joints and the ground
  never quite agree, so the server puts a body to sleep once it stops moving: at rest, bodies cost
  neither simulation nor bandwidth. Past 24 bodies the oldest goes (never one whose dead or downed
  player still looks from it): kept for good, they slowed the server and the clients in a long session.

## Security

- **Encrypted, authenticated transport.** Lightyear's netcode.io layer encrypts and signs every
  packet. Clients can only connect with a *connect token* signed with the server's private key.
- **The private key never leaves the server.** The server issues tokens itself (no key shipped in
  the client) and picks each client's id, so clients can't impersonate each other. The key is random
  per process unless provided through `SUKID_PRIVATE_KEY`.
- **Clients only control their own player.** Lightyear doesn't check input targets by default: the
  server registers `authorize_controlled_targets`, so inputs for entities the sender doesn't own are
  dropped (covered by the end-to-end test).
- **Inputs can't cheat.** Inputs are quantized integers (no NaN/infinity), decoded to at most unit
  length; inputs with unknown hotbar slots or buttons are rejected; jumps only start from the
  floor or a prop; climbs only onto a ledge the server finds within reach, and slides only from
  the speed the server simulated; and the server clamps positions to the arena: no speed hack, no
  flying, no teleport.
- **Names are sealed in the session.** The token issuer checks the name and writes it in the
  token's encrypted user data, which netcode hands back on connection: a client can't change its
  name nor take another's. Names and chat lines only keep characters the font draws safely (no
  control or bidirectional characters).
- **Talk is checked and bounded.** The server cleans chat messages and decides who said them,
  starts an emote only for a living player standing still, and forwards voice packets only of whole
  blocks, from the living and the downed, to those within earshot. Each client's chat lines, emotes and voice
  packets are rate-limited (`allowance.rs`).
- **Actions are checked by the server.** It finds what players aim at (and pet, and open) itself, and enforces reach,
  strength, cooldowns, inventory sizes and damage, the rounds in magazines and carried, and who
  needs supplies; it alone decides what a blast reaches. The interpolation delay a client reports for lag
  compensation is capped at 250 ms. An item is only picked up once, even when two players go
  for it on the same tick.
- **Bounded handshake.** The token endpoint caps message sizes (4 KiB requests; the client takes
  responses up to 64 KiB, for the map, and refuses a broken map), concurrent handshakes (64, of
  which one IPv4 address or IPv6 /64 may hold 8) and their duration. Lightyear bounds how far
  input ticks may be from the server's.
- **Strangers don't pile up.** Any datagram from a new address makes Lightyear create a link: the
  server drops those not authenticated within 5 s, and silences the lines they would log (new
  addresses, malformed packets). What an operator needs to know (a full server, a token already in
  use, rejected packets) is reported at most once every 10 s per kind. A patched `lightyear_udp`
  ([`vendor/`](vendor/README.md)) then forgets the address. A heavy flood still costs while it
  lasts: nothing limits the rate of datagrams.
- **Discovery can't be used to amplify.** Probes are padded to 64 bytes and an answer is never
  larger, so a spoofed probe can't make a server send more traffic at a victim than it received.
  Packets are parsed by hand (no allocation from their content, nothing trusted), and a server
  handles at most 16 probes per frame, so a flood only delays the next ones. `--no-lan` turns it off.
- **Versioning.** Clients and servers of different versions refuse each other explicitly.

Before going to production:

- A connect token contains the session keys, so it must not cross untrusted networks in clear
  text: serve the token endpoint over TLS, or issue tokens from your HTTPS backend (accounts,
  matchmaking) sharing `SUKID_PRIVATE_KEY` with the game servers. `TokenResponse::Denied` is the
  place to refuse banned or unauthenticated players; a backend writes the account's name in the
  token's user data (`PlayerName::to_user_data`).
- Players are known by their name alone: without accounts, anyone can join under a name and be who left
  under it.
- Add per-IP rate limiting in front of the token endpoint if it is exposed to the internet: the
  built-in limits don't stop an attack from many addresses, and the UDP port has no rate limit.
- Inventories are replicated to every client, to show what players hold: a modified client can read
  what is in the other slots. Hide them with a visibility filter if that matters.

## Extending

- **New gameplay state:** add a component in `protocol.rs`, register it (`replicate`, and `predict`
  if the client simulates it), and update it in shared `FixedUpdate` systems. Bump
  `PROTOCOL_REVISION` in `config.rs` if the change is incompatible.
- **New actions:** add fields to `PlayerInput`. Keep them compact and validate them on the server.
- **New props:** add a `PropKind` and its `PropDefinition` in `props.rs`, its model in
  `game/models.rs`, and place it in the map (`props` in `maps/town_square.ron`).
- **New vehicles:** a `VehicleKind` in `vehicles.rs` (its size, mass and toughness) and its model,
  a function of `tools/blender/fixtures/models/vehicles.py` (`SIZES` says the same size): the
  client draws `models/fixtures/vehicle_<name>.glb`, burnt and without glass for a wreck.
- **Trains:** the car is `train_car` in `tools/blender/fixtures/models/train.py`, which writes its
  model and its layout (`crates/shared/trains/car.ron`): rebuild both after a change, and keep it in
  `tunnel::car`'s room (a test checks). The layout is part of `PROTOCOL_ID`.
- **What the merchant sells:** a price in `stall::price`, and its place in what it brings (`stock`, `server/trains/merchant.rs`). Its car is
  `tools/blender/fixtures/models/merchant.py`, what moves in it `automata.py`: a new figure is a `Part` of `game/merchant.rs`, with its
  model's name in `FIGURES`.
- **New upgrades:** an `Upgrade` and its field in `Upgrades` (`upgrades.rs`, saved: `#[serde(default)]`), its price, what it does where the server
  decides it, its pieces in `kits.py`, drawn on the robot with its arms out, and the bones they hang on (`worn`, `client/game/upgrades.rs`).
- **New creatures:** add an `NpcKind` and its `NpcDefinition` in `npc.rs` (and a skeleton in
  `ragdoll/` if none fits), implement `Behavior` for its state of mind in the server's `npcs/` and
  register it with `add_behavior`, then give it a look on the client: shapes in
  `game/npcs/looks.rs` and a posture in `game/npcs/motion.rs`, or an `Outfit` of the character.
- **New items:** likewise, with an `ItemKind` and its `ItemDefinition` in `items.rs` (a gun has a
  `Magazine`, and its places for the hands and its muzzle in `game/held_items.rs`), and how one
  strikes with it in `game/melee.rs`. Its icon is
  rendered from its model: only choose how it's turned, in `game/item_icons.rs`.
- **New supplies:** a `PickupKind` and what it gives in `pickups.rs`, its model, and its place in
  the map, or in what stations hold (`dressing::finds`).
- **New decorations:** a `DecorationKind` and its definition in `decorations.rs` (small enough for
  a car's doorway), its model in `game/models.rs` (`decoration_parts`), and its place on the square
  (`maps/town_square.ron`) or in Kedrovy.
- **New uses of props:** the prop in `PropKind::usage` (`uses.rs`). For another kind of use, a `Usage`,
  a system reading `Used` in the server's `uses.rs`, and what the press does in `game/aiming.rs` (`Use`) and
  `game/crosshair.rs`. A prop with a lamp has it in `game/carried_lamps.rs`.
- **New fixtures:** a function in `tools/blender/fixtures/models/` building it with the kit
  (`kit.py`, `arch.py`), registered in its module's `FIXTURES`; then a line in the `fixtures!` list
  of `city/fixture.rs`. Every collider, door, lamp and sound comes from the script; the editor
  lists it at once, and breaks it apart (its parts come from the same script). A new material
  needs its line in `game/materials.rs` and in `Material` (`city/material.rs`).
- **New kinds of parts:** a `PartShape` variant (`city/elements/part.rs`): what it builds, its
  bounds, its fields in the editor (`ui/part_fields.rs`) and, if it is placed by hand, its card
  (`PartCard` in `catalog.rs`). If the kit should write it, a method of `kit.py` and its record in
  `pieces.py`.
- **New tunnel modules:** a map of parts in `crates/shared/tunnels/` (made in the editor: a tunnel
  shell, rails and portals, its entry at the origin facing `-x`), and a line in the `modules!`
  list of `city/tunnel/catalog.rs` saying where its track leads (its `Course`). The tests check
  its portals, its track, its openings, every joint and a train's room; add it to the `CHAIN` of
  `examples/tunnel_modules.rs` and rewrite `maps/tunnels.ron` (`-- map`) so the walk-through
  covers it. Its files travel in the binaries: a changed module changes the wire format. A
  station with stairs to the surface follows [the steps of its own](#stations). The introduction and the gate's chamber are built by their
  scripts alone (`--example tunnel_modules -- introduction`, `-- gate`), and `tests/introduction.rs` walks the first. A network picks
  it by its `Course` (one with stairs where it wants a way up); a changed module changes the networks too, so check a few
  with the `tunnel_network` example and update the pinned fingerprints of `network/tests.rs`.
- **Maps:** design one with the [map bible](docs/map-bible.md) first. A map is a RON file listing elements, spawn points, limits, props, creatures and an
  optional terrain (`map.rs`); an editor changes the `Map` resource and the arena, the server's
  city body and the client's scenery follow. The [map editor](#map-editor) writes these files:
  a new kind of prop, item, creature or element shows up in its drawer once it is listed in
  `crates/editor/src/catalog.rs` (props and creatures are listed from the game's own `PropKind`
  and `NpcKind`, an element needs its `Entry` and its footprint in `footprint.rs`). New kinds of scenery are an `Element` variant in `city/elements/`, built by the
  `CityBuilder`: colliders and perches never depend on the canvas. The elements and props travel
  in the token response, so changing them changes the wire format (`PROTOCOL_REVISION`).
- **Predicted physics:** [`lightyear_avian3d`](https://github.com/cBournhonesque/lightyear/tree/main/examples/avian_3d)
  integrates Avian with prediction and rollback, at the cost of simulating it on every client.
- **Interest management:** Lightyear's rooms and visibility only replicate relevant entities.

## License

Sukid is released under the [MIT License](LICENSE).
