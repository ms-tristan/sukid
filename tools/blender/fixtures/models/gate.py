"""The sealed gate of a journey (`game/gate.rs` in the client, `gate.rs` in the crate `shared`) and what it wants:

- `train_fuse.glb`: a fuse, around its middle, upright: a ribbed porcelain barrel between two brass caps, its copper
  knives at both ends, its bail and its plate in front, towards +z;
- `train_fuse_board.glb`: the board it stands on, around its middle, facing +z: slate on angle iron, the jaws that take
  its knives, the shelf that takes its weight, and over it the lamp whose light says it has one;
- `train_gate_leaf.glb`: a leaf of the gate, around its middle, seen from -x: plate steel, its channels and rivets;
- `train_gate_frame.glb`: what the leaves run in, from the middle of the threshold, seen from -x too: a column on each
  side, the girder over them, the winch's motor, the horn of the siren, the feet of the beacons;
- `train_winch.glb`: the shaft that turns on it, along z, its two drums and its wheel;
- `train_cable.glb`: a meter of cable, from its foot up;
- `train_beacon.glb`: what turns in a beacon, from its foot: a mirror behind a bulb, under red glass.

Drawn with shapes.py, as all that is seen from a step away. True meters, y up. Nothing on them says what to do, nor is
painted for the way to be seen: a lamp over what works is all there is.
"""

import math

from shapes import Part

# The colliders (`PropKind::FuseBoard`, `PropKind::GateLeaf`), and where the fuse stands (`gate::JAWS`).
BOARD = (0.7, 2.0, 0.2)
LEAF = (0.2, 2.2, 5.0)
JAWS = (0.0, 0.02, 0.24)
# How far from the middle of a fuse its knives start and end.
KNIFE = (0.27, 0.365)

# From the threshold: the planes the leaves run in, the columns, the drums, the lugs (see `game/gate.rs`).
RUNS = (-0.42, -0.18)
COLUMN = 2.8
WINCH = (-0.8, 6.66)
DRUM = 0.16
CABLES = (-1.9, 1.9)
LUG = 0.9
BEACONS = 4.85


def letters(s, mat, words, at, high, facing="z"):
    """Letters painted on what faces +z, or -x."""
    from kit import Fixture
    f = Fixture("letters")
    f.text("enamel_cream", words, (0.0, 0.0, 0.0), high, depth=0.0)
    points, faces = f.parts["enamel_cream"]
    x, y, z = at
    place = (lambda px, py: (px + x, py + y, z)) if facing == "z" else (lambda px, py: (x, py + y, z + px))
    s.copied(mat, [place(px, py) for px, py, _ in points], faces)


def fuse():
    s = Part("train_fuse")
    up = (0, 1, 0)
    # The barrel: porcelain, a rib every few centimetres, for a spark not to run down it.
    ribs = [(0.0, 0.088)]
    for k in range(6):
        y = 0.028 + 0.062 * k
        ribs += [(y, 0.088), (y + 0.012, 0.102), (y + 0.024, 0.102), (y + 0.036, 0.088)]
    s.lathe("porcelain", (0, -0.19, 0), up, [*ribs, (0.38, 0.088)], sides=20, ends=False)
    for sy in (-1, 1):
        out = (0, sy, 0)
        # Its caps, turned, bolted through, and the knife riveted to each.
        s.lathe("brass", (0, sy * 0.176, 0), out, [(0.0, 0.094), (0.006, 0.108), (0.074, 0.108), (0.086, 0.098), (0.092, 0.06)],
                sides=20)
        for k in range(8):
            a = math.tau * (k + 0.5) / 8
            s.bolt((0.106 * math.cos(a), sy * 0.215, 0.106 * math.sin(a)), (math.cos(a), 0, math.sin(a)), 0.009, washer=False)
        middle = sy * (KNIFE[0] + KNIFE[1]) / 2
        s.box("brass", (0, sy * 0.262, 0), (0.1, 0.022, 0.05), bevel=0.004)
        s.box("copper", (0, middle, 0), (KNIFE[1] - KNIFE[0], 0.13, 0.014), bevel=0.004, along=(0, sy, 0), up=(1, 0, 0))
        # The bail one carries it by, a grip of turned wood round its middle.
        s.lathe("cast_iron", (0, sy * 0.215, 0.1), (0, 0, 1), [(0.0, 0.02), (0.02, 0.018), (0.024, 0.012)], sides=10)
    s.rod("cast_iron", [(0, -0.215, 0.115), (0, -0.2, 0.16), (0, -0.15, 0.178), (0, 0.15, 0.178), (0, 0.2, 0.16), (0, 0.215, 0.115)],
          0.0095, sides=8)
    s.lathe("grip", (0, -0.1, 0.178), up, [(0.0, 0.013), (0.012, 0.019), (0.1, 0.021), (0.188, 0.019), (0.2, 0.013)], sides=12)
    # Its plate, held by a band on each side of it.
    for sy in (-1, 1):
        s.lathe("brass", (0, sy * 0.075 - 0.006, 0), up, [(0.0, 0.104), (0.012, 0.104)], sides=20, ends=False)
    s.box("enamel_cream", (-0.075, 0.0, 0.078), (0.075, 0.13, 0.005), bevel=0.0015, along=(0.72, 0, 0.69), up=(0, 1, 0))
    return s


def jaw(s, y, below):
    """Two leaves of copper on a porcelain foot, sprung apart by the knife of a fuse."""
    x, _, z = JAWS
    s.lathe("porcelain", (x, y, 0.02), (0, 0, 1), [(0.0, 0.062), (0.03, 0.062), (0.038, 0.048), (0.052, 0.048), (0.06, 0.056), (0.085, 0.052)],
            sides=16, stands=True)
    s.box("copper", (x, y, 0.112), (0.17, 0.075, 0.016), bevel=0.003)
    for side in (-1, 1):
        # Each leaf comes out of the bar, flares at its lips and is pressed by a steel spring.
        at = side * 0.019
        s.box("copper", (x, y + at, 0.19), (0.15, 0.007, 0.15), bevel=0.0015)
        s.bar("copper", (x, y + at, 0.262), (x, y + side * 0.034, 0.29), 0.15, 0.006, bevel=0.001, up=(1, 0, 0))
        s.bar("worn_steel", (x, y + side * 0.036, 0.13), (x, y + side * 0.026, 0.25), 0.05, 0.004, bevel=0.001, up=(1, 0, 0))
        s.bolt((x + side * 0.062, y, 0.12), (0, 0, 1), 0.011)
    # Its lead: a cable as thick as a thumb, up to the lamp's conduit or down to the ground.
    end = -0.97 if below else 0.97
    s.lathe("brass", (0.2, y, 0.02), (0, 0, 1), [(0.0, 0.026), (0.05, 0.026), (0.058, 0.016)], sides=8, stands=True)
    s.bar("copper", (0.08, y, 0.105), (0.205, y, 0.066), 0.045, 0.007, bevel=0.0015)
    bend = 0.1 if not below else -0.1
    s.rod("rubber", [(0.2, y + 0.01 * (1 if end > 0 else -1), 0.058), (0.215, y + bend * 0.6, 0.052), (0.24, y + bend * 1.6, 0.046),
                     (0.24, end * 0.86, 0.046), (0.24, end, 0.03)], 0.0165, sides=8)
    for k in (0.55, 0.8):
        s.box("cast_iron", (0.24, y + (end - y) * k, 0.036), (0.07, 0.018, 0.024), bevel=0.003)


def fuse_board():
    s = Part("train_fuse_board")
    wide, high, deep = BOARD
    # Its stand: two uprights of angle iron on a sill, tied across and stayed back to the wall.
    for sx in (-1, 1):
        x = sx * (wide / 2 - 0.028)
        s.box("cast_iron", (x, 0, -0.03), (high, 0.056, 0.007), bevel=0.0015, along=(0, 1, 0), up=(1, 0, 0))
        s.box("cast_iron", (sx * (wide / 2 - 0.0035), 0, -0.065), (high, 0.007, 0.07), bevel=0.0015, along=(0, 1, 0), up=(1, 0, 0))
        s.box("cast_iron", (x, -high / 2 + 0.012, 0.0), (0.12, 0.024, 0.2), bevel=0.004)
        for z in (-0.06, 0.07):
            s.bolt((x, -high / 2 + 0.024, z), (0, 1, 0), 0.013)
    for y in (-0.9, -0.62, 0.7, 0.97):
        s.box("cast_iron", (0, y, -0.04), (wide - 0.02, 0.05, 0.007), bevel=0.0015)
    # The slate, its corners bolted, and a brass strip round the jaws of it.
    s.box("marble_dark", (0, 0.04, -0.005), (wide - 0.04, 1.26, 0.045), bevel=0.007)
    front = 0.0175
    for sx in (-1, 1):
        for y in (-0.545, 0.625):
            s.lathe("brass", (sx * 0.285, y, front), (0, 0, 1), [(0.0, 0.024), (0.004, 0.022)], sides=12, stands=True)
            s.bolt((sx * 0.285, y, front + 0.003), (0, 0, 1), 0.012, washer=False)
    y = JAWS[1]
    jaw(s, y + (KNIFE[0] + KNIFE[1]) / 2, False)
    jaw(s, y - (KNIFE[0] + KNIFE[1]) / 2, True)
    # The shelf under it: cast iron on two gussets, worn where fuses were set down.
    low = y - 0.37 - 0.02
    s.box("cast_iron", (0, low, 0.19), (0.36, 0.022, 0.34), bevel=0.004)
    s.box("worn_steel", (0, low + 0.012, 0.215), (0.2, 0.003, 0.22), bevel=0.001)
    for sx in (-1, 1):
        s.profile("cast_iron", (sx * 0.15, low - 0.01, 0.02), [(0.0, 0.0), (0.0, -0.17), (0.02, -0.17), (0.025, 0.0)], 0.012, bevel=0.002)
        s.bar("cast_iron", (sx * 0.15, low - 0.15, 0.03), (sx * 0.15, low - 0.012, 0.32), 0.012, 0.026, bevel=0.002)
        s.box("cast_iron", (sx * 0.15, low - 0.09, 0.024), (0.05, 0.17, 0.012), bevel=0.002)
        for dy in (-0.05, -0.14):
            s.bolt((sx * 0.15, low + dy, 0.03), (0, 0, 1), 0.009, washer=False)
    # A dial that reads what goes through it, a porcelain button, a row of terminals.
    dial = (-0.2, 0.5, front)
    s.lathe("lacquer", dial, (0, 0, 1), [(0.0, 0.082), (0.036, 0.082), (0.046, 0.072), (0.042, 0.066)], sides=20, stands=True, ends=False)
    s.lathe("enamel_cream", (dial[0], dial[1], front + 0.032), (0, 0, 1), [(0.0, 0.068), (0.002, 0.0)], sides=20, stands=True)
    for k in range(7):
        a = math.radians(210 - 40 * k)
        s.box("lacquer", (dial[0] + 0.054 * math.cos(a), dial[1] + 0.054 * math.sin(a), front + 0.035), (0.012, 0.0035, 0.002), bevel=0.0,
              along=(math.cos(a), math.sin(a), 0))
    a = math.radians(74)
    s.box("lacquer", (dial[0] + 0.024 * math.cos(a), dial[1] + 0.024 * math.sin(a), front + 0.036), (0.062, 0.004, 0.002), bevel=0.0,
          along=(math.cos(a), math.sin(a), 0))
    for k in range(4):
        x = -0.24 + 0.055 * k
        s.lathe("brass", (x, -0.5, front), (0, 0, 1), [(0.0, 0.018), (0.012, 0.018), (0.016, 0.009), (0.03, 0.009)], sides=10, stands=True)
    # Its lamp: an enamelled hood on a swan neck, over the fuse, its bulb seen from a tunnel away.
    s.rod("cast_iron", [(0, 0.7, -0.03), (0, 0.86, -0.03), (0, 0.94, 0.02), (0, 0.965, 0.1), (0, 0.95, 0.18), (0, 0.9, 0.2)], 0.0115, sides=8)
    s.box("cast_iron", (0, 0.72, -0.03), (0.06, 0.09, 0.02), bevel=0.003)
    hood = [(0.0, 0.022), (0.03, 0.026), (0.045, 0.034), (0.085, 0.095), (0.112, 0.135), (0.118, 0.137)]
    s.lathe("enamel_green", (0, 0.92, 0.2), (0, -1, 0), hood, sides=20, ends=False)
    s.lathe("enamel_cream", (0, 0.92, 0.2), (0, -1, 0), [(0.118, 0.135), (0.112, 0.131), (0.085, 0.09), (0.05, 0.03)], sides=20, ends=False)
    s.lathe("porcelain", (0, 0.875, 0.2), (0, -1, 0), [(0.0, 0.021), (0.03, 0.021)], sides=10)
    s.ball("bulb", (0, 0.812, 0.2), (0.036, 0.042, 0.036), sides=12, rings=8)
    return s


def gate_leaf():
    s = Part("train_gate_leaf")
    thick, high, wide = LEAF
    face, back = -thick / 2 + 0.05, thick / 2 - 0.02
    # Its skin, in five plates whose seams are covered by a riveted strap.
    plate = wide / 5
    for k in range(5):
        z = -wide / 2 + plate * (k + 0.5)
        s.box("paint_chipped", (face + 0.008, 0, z), (plate - 0.004, high - 0.02, 0.016), bevel=0.003, along=(0, 0, 1))
        s.box("cast_iron", (back, 0, z), (plate - 0.004, high - 0.02, 0.012), bevel=0.002, along=(0, 0, 1))
    for k in range(1, 5):
        z = -wide / 2 + plate * k
        s.box("cast_iron", (face - 0.005, 0, z), (high - 0.2, 0.012, 0.13), bevel=0.003, along=(0, 1, 0), up=(1, 0, 0))
        for j in range(9):
            y = -high / 2 + 0.24 + j * 0.215
            for side in (-1, 1):
                s.rivet((face - 0.011, y, z + side * 0.042), (-1, 0, 0), 0.0155)
    # The channels across it, a lip above and below, and the rivets that hold them.
    for y in (-high / 2 + 0.09, -0.36, 0.36, high / 2 - 0.09):
        s.box("cast_iron", (face - 0.026, y, 0), (wide - 0.02, 0.15, 0.03), bevel=0.004, along=(0, 0, 1))
        for lip in (-1, 1):
            s.box("cast_iron", (face - 0.02, y + lip * 0.077, 0), (wide - 0.02, 0.014, 0.056), bevel=0.003, along=(0, 0, 1))
        for j in range(20):
            z = -wide / 2 + 0.125 + j * 0.25
            s.rivet((face - 0.041, y, z), (-1, 0, 0), 0.018, mat="worn_steel" if j % 7 == 3 else "cast_iron")
    # Its sill, worn bright on the ground, and the strip of rubber that made it tight.
    s.box("worn_steel", (0, -high / 2 + 0.012, 0), (wide, 0.024, thick - 0.03), bevel=0.004, along=(0, 0, 1))
    s.box("rubber", (0.0, high / 2 - 0.012, 0), (wide - 0.02, 0.024, thick - 0.06), bevel=0.004, along=(0, 0, 1))
    for sz in (-1, 1):
        s.box("cast_iron", (0, 0, sz * (wide / 2 - 0.012)), (high - 0.05, 0.024, thick - 0.04), bevel=0.003, along=(0, 1, 0), up=(0, 0, 1))
        # Its runners, bronze, in the channel of the column.
        for y in (-0.8, 0.8):
            s.box("brass", (0, y, sz * (wide / 2 + 0.006)), (0.24, 0.03, 0.12), bevel=0.004, along=(0, 1, 0), up=(0, 0, 1))
    # The lugs the cables pull, each a plate, a pin, two gussets.
    for z in CABLES:
        out = WINCH[0] + DRUM - RUNS[0]
        s.box("cast_iron", (face - 0.03, LUG - 0.1, z), (0.3, 0.02, 0.2), bevel=0.004, along=(0, 1, 0), up=(1, 0, 0))
        for side in (-1, 1):
            s.box("cast_iron", ((face + out) / 2 - 0.02, LUG - 0.06, z + side * 0.032), (abs(out - face) + 0.05, 0.13, 0.014), bevel=0.004)
        s.lathe("worn_steel", (out, LUG - 0.02, z - 0.055), (0, 0, 1), [(0.0, 0.026), (0.008, 0.03), (0.102, 0.03), (0.11, 0.026)], sides=12)
        s.lathe("cast_iron", (out, LUG - 0.045, z), (0, 1, 0), [(0.0, 0.03), (0.05, 0.034), (0.1, 0.024)], sides=10)
    # Its name, in the letters its makers had, half of it gone with the paint.
    for k, word in enumerate(("ГЕРМО", "ЗАТВОР", "№ 2")):
        letters(s, "stencil", word, (face - 0.0015, -0.09, k - 1.0), 0.18, facing="x")
    return s


def column(s, side):
    z = side * COLUMN
    tall = 6.84
    middle = tall / 2
    # A box of plates, its channel towards the leaves: a flange before them, one between them, the wall behind.
    s.box("cast_iron", (-0.625, middle, side * 2.73), (tall, 0.026, 0.7), bevel=0.004, along=(0, 1, 0), up=(1, 0, 0))
    s.box("cast_iron", (-0.33, middle, side * 2.83), (tall, 0.6, 0.5), bevel=0.004, along=(0, 1, 0), up=(1, 0, 0))
    s.box("worn_steel", (-0.3, middle, side * 2.52), (tall, 0.03, 0.16), bevel=0.003, along=(0, 1, 0), up=(1, 0, 0))
    s.box("worn_steel", (-0.61, middle, side * 2.41), (tall, 0.012, 0.05), bevel=0.002, along=(0, 1, 0), up=(1, 0, 0))
    for k in range(17):
        y = 0.3 + k * 0.4
        for at in (2.5, 2.98):
            s.rivet((-0.638, y, side * at), (-1, 0, 0), 0.02)
    # Its foot, and the plates that stiffen it.
    s.box("cast_iron", (-0.36, 0.02, z), (0.76, 0.04, 0.72), bevel=0.006)
    for at in (2.56, 3.0):
        s.profile("cast_iron", (-0.64, 0.04, side * at), [(0.0, 0.0), (-0.1, 0.0), (-0.1, 0.03), (-0.012, 0.42), (0.0, 0.42)], 0.018, bevel=0.002)
        s.bolt((-0.71, 0.04, side * (at + 0.09)), (0, 1, 0), 0.02)
    # The foot of its beacon: an arm, a cup, the cage over the glass.
    x, y = -0.86, BEACONS
    s.box("cast_iron", (-0.7, y - 0.05, z), (0.13, 0.05, 0.09), bevel=0.006)
    s.lathe("cast_iron", (x, y - 0.075, z), (0, 1, 0), [(0.0, 0.06), (0.012, 0.095), (0.05, 0.1), (0.062, 0.1), (0.066, 0.088)], sides=16)
    for k in range(6):
        a = math.tau * k / 6
        out = lambda r, up: (x + r * math.cos(a), y + up, z + r * math.sin(a))
        s.rod("worn_steel", [out(0.094, -0.02), out(0.1, 0.09), out(0.085, 0.17), out(0.035, 0.212)], 0.0045, sides=5)
    s.lathe("worn_steel", (x, y + 0.205, z), (0, 1, 0), [(0.0, 0.04), (0.012, 0.036), (0.016, 0.0)], sides=10)
    s.lathe("worn_steel", (x, y + 0.085, z), (0, 1, 0), [(0.0, 0.1), (0.003, 0.105), (0.009, 0.105), (0.012, 0.1)], sides=16, closed=True)


def gate_frame():
    s = Part("train_gate_frame")
    for side in (-1, 1):
        column(s, side)
    # The girder over the leaves, the plate it stands on at the wall, the braces from the columns.
    s.box("cast_iron", (-0.3, 6.73, 0), (5.2, 0.2, 0.5), bevel=0.006, along=(0, 0, 1))
    for y in (6.62, 6.84):
        s.box("cast_iron", (-0.3, y, 0), (5.3, 0.02, 0.6), bevel=0.003, along=(0, 0, 1))
    for k in range(14):
        s.rivet((-0.552, 6.73, -2.4 + k * 0.37), (-1, 0, 0), 0.02)
    # The sill the lower leaf comes down on, between the rails and beside them.
    for a, b in ((-2.5, -0.86), (-0.64, 0.64), (0.86, 2.5)):
        s.box("worn_steel", (-0.3, 0.006, (a + b) / 2), (b - a, 0.012, 0.56), bevel=0.003, along=(0, 0, 1))
    # The bearings of its shaft, on brackets off the girder.
    x, y = WINCH
    for z in (-2.55, 0.0, 2.55):
        s.box("cast_iron", (x + 0.1, y - 0.0, z), (0.4, 0.12, 0.05), bevel=0.006)
        s.lathe("cast_iron", (x, y, z - 0.06), (0, 0, 1), [(0.0, 0.07), (0.01, 0.082), (0.11, 0.082), (0.12, 0.07)], sides=14)
        s.lathe("brass", (x, y, z - 0.066), (0, 0, 1), [(0.0, 0.05), (0.132, 0.05)], sides=12)
        s.lathe("brass", (x, y + 0.08, z), (0, 1, 0), [(0.0, 0.014), (0.03, 0.02), (0.044, 0.018)], sides=8)
    motor(s)
    siren(s)
    return s


def motor(s):
    """What turns the shaft: a motor on a shelf off the wall, geared down to the wheel at the end of it."""
    x, y = WINCH
    low = y - 0.68
    s.box("cast_iron", (-0.52, low, 3.72), (0.98, 0.03, 0.96), bevel=0.005)
    for z in (3.32, 4.12):
        s.bar("cast_iron", (-0.02, low - 0.6, z), (-0.92, low - 0.02, z), 0.06, 0.05, bevel=0.004)
        s.box("cast_iron", (-0.02, low - 0.3, z), (0.62, 0.04, 0.09), bevel=0.004, along=(0, 1, 0), up=(1, 0, 0))
    at = low + 0.25
    s.lathe("paint_chipped", (-0.5, at, 3.52), (0, 0, 1), [(0.0, 0.1), (0.02, 0.19), (0.06, 0.205), (0.5, 0.205), (0.54, 0.19), (0.58, 0.09)],
            sides=20)
    for k in range(10):
        a = math.tau * k / 10
        s.box("paint_chipped", (-0.5 + 0.215 * math.cos(a), at + 0.215 * math.sin(a), 3.8), (0.4, 0.034, 0.012), bevel=0.002,
              along=(0, 0, 1), up=(math.cos(a), math.sin(a), 0))
    for sx in (-1, 1):
        s.box("cast_iron", (-0.5 + sx * 0.17, low + 0.05, 3.8), (0.1, 0.09, 0.4), bevel=0.008)
    s.box("lacquer", (-0.5, at + 0.235, 3.75), (0.16, 0.07, 0.2), bevel=0.006)
    s.rod("rubber", [(-0.5, at + 0.27, 3.84), (-0.46, at + 0.34, 3.98), (-0.25, at + 0.3, 4.06), (-0.05, at + 0.1, 4.08), (-0.03, low - 1.4, 4.08)],
          0.018, sides=8)
    # Its pinion, down on the wheel's rim, under a guard of sheet.
    s.lathe("worn_steel", (-0.5, at, 3.4), (0, 0, 1), [(0.0, 0.03), (0.13, 0.03)], sides=10)
    toothed(s, "worn_steel", (-0.5, at, 3.2), 0.095, 0.09, 12)


def toothed(s, mat, at, radius, thick, teeth):
    """A wheel with teeth, around z, `thick` from `at` on."""
    x, y, z = at
    outline = []
    for k in range(teeth):
        for part, r in ((0.0, 0.0), (0.22, 0.0), (0.32, 0.02), (0.66, 0.02), (0.78, 0.0)):
            a = math.tau * (k + part) / teeth
            outline.append(((radius + r) * math.cos(a), (radius + r) * math.sin(a)))
    s.relief(mat, (x, y, z), outline, thick)


def siren(s):
    """Two horns back to back on the siren's drum, on the right-hand column."""
    x, y, z = -0.66, 5.62, COLUMN
    s.box("cast_iron", (x + 0.02, y, z), (0.08, 0.3, 0.26), bevel=0.006)
    s.lathe("paint_chipped", (x - 0.02, y, z), (-1, 0, 0), [(0.0, 0.13), (0.02, 0.15), (0.16, 0.15), (0.18, 0.12)], sides=18)
    for k in range(10):
        a = math.tau * k / 10
        s.box("soot", (x - 0.11, y + 0.147 * math.sin(a), z + 0.147 * math.cos(a)), (0.09, 0.012, 0.05), bevel=0.0,
              up=(0, math.sin(a), math.cos(a)))
    bell = [(0.0, 0.05), (0.06, 0.056), (0.16, 0.08), (0.25, 0.125), (0.3, 0.17), (0.31, 0.176)]
    s.lathe("paint_chipped", (x - 0.19, y, z), (-1, 0, 0), bell, sides=20, ends=False)
    s.lathe("soot", (x - 0.19, y, z), (-1, 0, 0), [(a, r - 0.006) for a, r in reversed(bell)], sides=20, ends=False)
    s.lathe("soot", (x - 0.24, y, z), (-1, 0, 0), [(0.0, 0.05), (0.002, 0.0)], sides=12, stands=True)
    s.rod("rubber", [(x, y - 0.13, z), (x + 0.0, y - 0.3, z + 0.05), (x + 0.02, y - 0.5, z + 0.2), (x + 0.02, y - 1.4, z + 0.27)], 0.014, sides=6)


def winch():
    s = Part("train_winch")
    along = (0, 0, 1)
    s.lathe("worn_steel", (0, 0, -2.75), along, [(0.0, 0.04), (0.01, 0.05), (6.0, 0.05), (6.02, 0.04)], sides=12)
    for z in CABLES:
        # A drum, its cable wound on it, a turn beside the other.
        wound = [(-0.14, DRUM + 0.06), (-0.12, DRUM + 0.06), (-0.12, DRUM - 0.02)]
        for k in range(8):
            w = -0.112 + 0.028 * k
            wound += [(w, DRUM - 0.018), (w + 0.007, DRUM), (w + 0.021, DRUM), (w + 0.028, DRUM - 0.018)]
        wound += [(0.12, DRUM - 0.02), (0.12, DRUM + 0.06), (0.14, DRUM + 0.06)]
        s.lathe("cast_iron", (0, 0, z), along, wound, sides=20)
        for k in range(5):
            a = math.tau * k / 5
            for side in (-1, 1):
                s.bolt(((DRUM - 0.03) * math.cos(a), (DRUM - 0.03) * math.sin(a), z + side * 0.14), (0, 0, side), 0.014)
    # Its wheel, spoked, that the motor's pinion drives.
    radius = 0.37
    toothed(s, "cast_iron", (0, 0, 3.2), radius, 0.09, 40)
    for side, z in ((-1, 3.2), (1, 3.29)):
        s.lathe("cast_iron", (0, 0, z), (0, 0, side), [(0.0, 0.09), (0.035, 0.085)], sides=14, stands=True)
        for k in range(6):
            a = math.tau * k / 6
            s.lathe("soot", (0.22 * math.cos(a), 0.22 * math.sin(a), z), (0, 0, side), [(0.0, 0.075), (0.002, 0.075)], sides=12, stands=True)
            s.lathe("cast_iron", (0.22 * math.cos(a), 0.22 * math.sin(a), z), (0, 0, side), [(0.0, 0.088), (0.012, 0.084), (0.012, 0.075), (0.0, 0.074)],
                    sides=12, ends=False)
    return s


def cable():
    s = Part("train_cable")
    s.lathe("cast_iron", (0, 0, 0), (0, 1, 0), [(0.0, 0.017), (1.0, 0.017)], sides=8, ends=False)
    return s


def beacon():
    s = Part("train_beacon")
    s.lathe("worn_steel", (0, -0.01, 0), (0, 1, 0), [(0.0, 0.03), (0.03, 0.03), (0.034, 0.02), (0.05, 0.02)], sides=10)
    # The mirror behind its bulb: it throws its light along x.
    for k in range(5):
        a = math.pi + (k - 2) * 0.55
        s.box("worn_steel", (0.05 * math.cos(a), 0.09, 0.05 * math.sin(a)), (0.1, 0.004, 0.03), bevel=0.0, along=(0, 1, 0),
              up=(math.cos(a), 0, math.sin(a)))
    s.lathe("red_light", (0, -0.005, 0), (0, 1, 0), [(0.0, 0.078), (0.1, 0.08), (0.15, 0.066), (0.182, 0.036), (0.19, 0.0)], sides=16, stands=True)
    return s


FIXTURES = {
    "train_fuse": fuse,
    "train_fuse_board": fuse_board,
    "train_gate_leaf": gate_leaf,
    "train_gate_frame": gate_frame,
    "train_winch": winch,
    "train_cable": cable,
    "train_beacon": beacon,
}
