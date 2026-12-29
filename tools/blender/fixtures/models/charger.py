"""What a crew's robots wake in, charge in and come back to: a frame of angle iron on two skids, which carries two
batteries one over the other, and in front of them the cabinet a robot leans its back on.

- `train_charger.glb`: all of it that stands still, from the floor under its middle, its front along x.
- `train_harness.glb`: the bar that comes down over the shoulders, from its hinge, shut: what a robot pushes up
  to get out.
- `train_plate.glb`: the plate it stands on, from its hinge, down: it folds up against the pad to be carried.
- `train_coils.glb`: the coils that run up and down the back of who charges, from the middle between them.
- `train_lens.glb`: the light of one of the lamps on its sides, from its foot, facing z.

Their places are those of the client's `game/charger.rs`, and the size of it that of its prop, in the crate
`shared`. Drawn with shapes.py, as all that is seen from a step away. True meters: x forward, y up.
"""

import math

from shapes import Part

HALF, HIGH, WIDE = 0.55, 1.6, 0.32  # half its length, its height, half its width
FACE = 0.45  # the front of its cabinet, behind the pad
BACK = 0.27  # ...and its back, against the batteries
SHELVES = (0.09, 0.85)  # what each battery stands on
HINGE = (0.44, 1.3)  # that of the harness
PLATE = (0.5, 0.045)  # that of the plate
LAMPS = [0.42 + 0.17 * k for k in range(5)]


def angle(s, x, z, low, high, sx, sz):
    """An upright of angle iron at a corner, opening inwards."""
    middle, long = (low + high) / 2, high - low
    s.box("metal_yellow", (x - sx * 0.025, middle, z), (long, 0.006, 0.05), bevel=0.0015, along=(0, 1, 0), up=(0, 0, 1))
    s.box("metal_yellow", (x, middle, z - sz * 0.025), (long, 0.006, 0.05), bevel=0.0015, along=(0, 1, 0), up=(1, 0, 0))


def charger():
    s = Part("train_charger")
    # Its skids, turned up at both ends, and what ties them.
    for sz in (-1, 1):
        z = sz * 0.265
        s.box("sleeper", (0.0, 0.035, z), (2 * HALF - 0.12, 0.07, 0.09), bevel=0.01, cuts=1, worn=0.002)
        for sx in (-1, 1):
            s.bar("cast_iron", (sx * (HALF - 0.07), 0.012, z), (sx * HALF, 0.06, z), 0.012, 0.094, bevel=0.002)
            s.box("cast_iron", (sx * (HALF - 0.12), 0.074, z), (0.12, 0.008, 0.094), bevel=0.002)
            s.bolt((sx * (HALF - 0.12), 0.078, z), (0, 1, 0), 0.012)
    # The frame, bolted at every corner.
    for sz in (-1, 1):
        for x, sx in ((-HALF + 0.004, -1), (BACK, 1)):
            angle(s, x, sz * WIDE, 0.06, HIGH, sx, sz)
        for y in (0.085, 0.845, HIGH - 0.012):
            s.box("metal_yellow", ((BACK - HALF) / 2, y, sz * (WIDE - 0.004)), (BACK + HALF, 0.05, 0.006), bevel=0.0015)
            for x in (-HALF + 0.03, BACK - 0.026):
                s.bolt((x, y, sz * WIDE), (0, 0, sz), 0.0105, washer=False)
        # A battery slides in between two rails.
        for y in SHELVES:
            s.box("cast_iron", ((BACK - HALF) / 2, y - 0.008, sz * 0.24), (BACK + HALF - 0.02, 0.014, 0.12), bevel=0.002)
        # What it is carried by.
        s.rod("worn_steel", [(-0.42, 0.815, sz * WIDE), (-0.42, 0.815, sz * (WIDE + 0.035)), (-0.36, 0.815, sz * (WIDE + 0.045)),
                             (-0.06, 0.815, sz * (WIDE + 0.045)), (0.0, 0.815, sz * (WIDE + 0.035)), (0.0, 0.815, sz * WIDE)],
              0.011)
    for y in (0.085, HIGH - 0.012):
        s.box("metal_yellow", (-HALF + 0.004, y, 0.0), (2 * WIDE, 0.05, 0.006), bevel=0.0015, along=(0, 0, 1))
    for a, b in ((-1, 1), (1, -1)):
        s.bar("cast_iron", (-HALF + a * 0.004, 0.12, a * 0.29), (-HALF + a * 0.004, HIGH - 0.05, b * 0.29), 0.034, 0.006,
              bevel=0.0015, up=(0, 0, 1))
    s.bolt((-HALF - 0.006, 0.835, 0.0), (-1, 0, 0), 0.014)
    roof(s)
    cabinet(s)
    # The clip that takes each battery by its terminals, its two leads up to the cabinet.
    for y in SHELVES:
        for sz in (-1, 1):
            s.box("cast_iron", (BACK - 0.012, y + 0.56, sz * 0.11), (0.03, 0.06, 0.07), bevel=0.005)
            s.box("brass", (BACK - 0.034, y + 0.56, sz * 0.11), (0.022, 0.036, 0.04), bevel=0.003)
    return s


def roof(s):
    """Over the upper battery: a sheet, a transformer's ribs on it, the leads that go down in the cabinet."""
    s.box("paint_chipped", ((BACK - HALF) / 2, HIGH - 0.006, 0.0), (BACK + HALF - 0.012, 0.012, 2 * WIDE - 0.012), bevel=0.003)
    for sz in (-1, 1):
        s.lathe("brass", (-0.3, HIGH, sz * 0.14), (0, 1, 0), [(0.0, 0.03), (0.01, 0.03), (0.014, 0.017), (0.05, 0.015)], sides=10,
                stands=True)
        s.rod("rubber", [(-0.3, HIGH + 0.045, sz * 0.14), (-0.27, HIGH + 0.075, sz * 0.14), (-0.1, HIGH + 0.06, sz * 0.15),
                         (0.1, HIGH + 0.03, sz * 0.13), (0.22, HIGH + 0.035, sz * 0.12), (0.31, HIGH + 0.03, sz * 0.11),
                         (0.335, HIGH - 0.02, sz * 0.11)], 0.0125)
        s.box("cast_iron", (0.1, HIGH + 0.026, sz * 0.13), (0.03, 0.036, 0.05), bevel=0.004)


def cabinet(s):
    """What a robot leans on: a sheet-steel cabinet, louvred, its row of lamps on both sides, the pad down
    its front between the rails of the coils, a hood over the head."""
    paint, middle, deep = "paint_chipped", (BACK + FACE) / 2, FACE - BACK
    s.box(paint, (middle, 0.83, 0.0), (deep, 1.52, 2 * WIDE - 0.05), bevel=0.014)
    for y in (0.11, 1.55):
        s.box("metal_yellow", (middle + 0.002, y, 0.0), (deep + 0.006, 0.045, 2 * WIDE - 0.044), bevel=0.004)
    side = WIDE - 0.025
    for sz in (-1, 1):
        # Its lamps, each in its brass ring, on a dark plate.
        s.box("metal_dark", (middle, 0.76, sz * side), (0.8, 0.066, 0.01), bevel=0.003, along=(0, 1, 0), up=(1, 0, 0))
        for y in LAMPS:
            s.lathe("brass", (middle, y, sz * (side + 0.004)), (0, 0, sz), [(0.0, 0.03), (0.012, 0.028), (0.014, 0.021), (0.004, 0.02)],
                    sides=14, ends=False)
            s.lathe("soot", (middle, y, sz * (side + 0.0055)), (0, 0, sz), [(0.0, 0.021), (0.001, 0.021)], sides=14, stands=True)
        # Louvres under them, and what its number was painted on.
        for k in range(4):
            s.box("metal_dark", (middle, 0.17 + 0.042 * k, sz * (side + 0.002)), (0.12, 0.02, 0.012), bevel=0.003)
        s.box("brass", (middle, 1.37, sz * (side + 0.002)), (0.11, 0.05, 0.004), bevel=0.001)
        # The bearings of the harness.
        z = sz * 0.2
        s.box("cast_iron", (HINGE[0] - 0.015, HINGE[1], z), (0.09, 0.11, 0.07), bevel=0.01)
        s.lathe("cast_iron", (*HINGE, z - 0.04), (0, 0, 1), [(0.0, 0.034), (0.006, 0.04), (0.074, 0.04), (0.08, 0.034)], sides=14)
        # The rails the coils run on, and the cable that hangs from them.
        rail = sz * 0.155
        s.rod("worn_steel", [(FACE + 0.035, 0.17, rail), (FACE + 0.035, 1.5, rail)], 0.009)
        for y in (0.18, 1.49):
            s.box("cast_iron", (FACE + 0.02, y, rail), (0.045, 0.03, 0.034), bevel=0.005)
    # The pad, stitched in ribs, and the headrest.
    for k in range(6):
        y = 0.5 + 0.098 * k
        s.box("leather", (FACE + 0.045, y, 0.0), (0.09, 0.092, 0.225), bevel=0.02)
    s.box("cast_iron", (FACE + 0.004, 0.75, 0.0), (0.012, 0.64, 0.25), bevel=0.003)
    s.box("leather", (FACE + 0.045, 1.235, 0.0), (0.085, 0.13, 0.2), bevel=0.024)
    # The hood, its lamp under it.
    s.box(paint, (FACE + 0.06, 1.555, 0.0), (0.18, 0.05, 0.36), bevel=0.012)
    s.lathe("brass", (FACE + 0.08, 1.53, 0.0), (0, -1, 0), [(0.0, 0.05), (0.012, 0.056), (0.03, 0.06), (0.026, 0.05)], sides=14, ends=False)
    s.lathe("bulb", (FACE + 0.08, 1.524, 0.0), (0, -1, 0), [(0.0, 0.046), (0.012, 0.04), (0.02, 0.02)], sides=12, stands=True)
    # The hinge of the plate.
    s.rod("cast_iron", [(*PLATE, -0.25), (*PLATE, 0.25)], 0.014)
    for sz in (-1, 1):
        s.box("cast_iron", (PLATE[0] - 0.03, PLATE[1], sz * 0.2), (0.07, 0.05, 0.05), bevel=0.006)


def harness():
    """Over each shoulder and down in front of the chest: a tube in leather, joined by the bar a robot holds, the
    contacts that feed it on its inside."""
    s = Part("train_harness")
    ways = lambda z: [(0.0, 0.0, z * 1.15), (0.1, 0.045, z * 1.02), (0.28, 0.055, z), (0.45, 0.035, z), (0.56, -0.03, z),
                      (0.61, -0.13, z), (0.615, -0.32, z * 1.05)]
    for sz in (-1, 1):
        points = ways(sz * 0.16)
        s.rod("worn_steel", points, 0.0165, sides=10)
        s.lathe("cast_iron", (0.0, 0.0, sz * 0.184 - 0.02), (0, 0, 1), [(0.0, 0.026), (0.04, 0.026)], sides=12)
        s.rod("leather", points[1:4], 0.036, sides=10)
        s.box("leather", (0.6, -0.21, sz * 0.163), (0.17, 0.07, 0.085), bevel=0.018, along=(0.05, -1, 0), up=(1, 0, 0))
        s.box("cast_iron", (0.562, -0.21, sz * 0.163), (0.1, 0.012, 0.06), bevel=0.003, along=(0.05, -1, 0), up=(1, 0, 0))
        s.box("brass", (0.552, -0.21, sz * 0.163), (0.07, 0.014, 0.04), bevel=0.004, along=(0.05, -1, 0), up=(1, 0, 0))
        # The lead to its contact, tied along it.
        s.rod("rubber", [(x + 0.002, y + 0.021, z + sz * 0.018) for x, y, z in points[:5]] + [(0.6, -0.13, sz * 0.19), (0.575, -0.19, sz * 0.19)],
              0.0065, sides=6)
    s.rod("worn_steel", [(0.615, -0.31, -0.2), (0.615, -0.31, 0.2)], 0.0155, sides=10)
    for sz in (-1, 1):
        s.lathe("grip", (0.615, -0.31, sz * 0.03), (0, 0, sz), [(0.0, 0.018), (0.008, 0.025), (0.05, 0.026), (0.098, 0.025), (0.106, 0.018)],
                sides=12)
        s.lathe("brass", (0.615, -0.31, sz * 0.196), (0, 0, sz), [(0.0, 0.023), (0.016, 0.023), (0.022, 0.012)], sides=10)
    s.box("metal_yellow", (0.627, -0.31, 0.0), (0.008, 0.045, 0.05), bevel=0.002)
    return s


def plate():
    s = Part("train_plate")
    long, half = 0.68, 0.26
    s.box("cast_iron", (long / 2 + 0.01, -0.028, 0.0), (long, 0.014, 2 * half), bevel=0.003)
    for sz in (-1, 1):
        s.box("metal_yellow", (long / 2 + 0.01, -0.022, sz * half), (long, 0.024, 0.035), bevel=0.004)
        # Where each foot goes: brass, under studs.
        s.box("brass", (0.4, -0.02, sz * 0.105), (0.3, 0.006, 0.13), bevel=0.0015)
        for i in range(4):
            for j in range(2):
                s.rivet((0.3 + 0.066 * i, -0.0175, sz * 0.105 + 0.06 * (j - 0.5)), (0, 1, 0), 0.012, "worn_steel")
        s.lathe("cast_iron", (0.0, 0.0, sz * 0.12 - 0.05), (0, 0, 1), [(0.0, 0.02), (0.1, 0.02)], sides=10)
        s.box("cast_iron", (0.03, -0.014, sz * 0.12), (0.07, 0.024, 0.1), bevel=0.004)
    s.box("metal_yellow", (long, -0.022, 0.0), (2 * half, 0.024, 0.035), bevel=0.004, along=(0, 0, 1))
    return s


def coils():
    """The carriage on its two rails: a copper coil on each, wound on its core, and what joins them behind the pad's
    edges."""
    s = Part("train_coils")
    for sz in (-1, 1):
        z = sz * 0.155
        s.box("cast_iron", (0.0, 0.0, z), (0.05, 0.09, 0.046), bevel=0.008)
        for k in range(5):
            s.lathe("brass", (0.012, -0.036 + 0.018 * k, z), (0, 1, 0), [(-0.007, 0.03), (0.0, 0.037), (0.007, 0.03)], sides=12, ends=False)
        s.lathe("bulb", (0.03, 0.0, z), (1, 0, 0), [(0.0, 0.017), (0.012, 0.015), (0.018, 0.006)], sides=10, stands=True)
    s.box("cast_iron", (-0.012, 0.0, 0.0), (0.012, 0.03, 0.29), bevel=0.003)
    return s


def lens():
    s = Part("train_lens")
    s.lathe("bulb", (0.0, 0.0, 0.0), (0, 0, 1), [(0.0, 0.0205), (0.006, 0.018), (0.011, 0.009)], sides=12, stands=True)
    return s


FIXTURES = {
    "train_charger": charger,
    "train_harness": harness,
    "train_plate": plate,
    "train_coils": coils,
    "train_lens": lens,
}
