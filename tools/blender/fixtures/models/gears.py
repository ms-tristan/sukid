"""What takes a car's pump or engine to its wheels, in front of the slot either stands in: a pinion on the
shaft they turn, and gears down to one keyed on an axle. The client places them and turns them as the car
rolls (`crates/client/src/game/gears.rs`, which has where their middles are, and their teeth).

- `train_gear.glb` and `train_pinion.glb`: a gear and the pinion, turning around z, a tooth along +x.
- `train_drive.glb`: what is bolted on the floor, from the middle of the slot: the slot the first gear rises
  from, and the pinion's bearings.
- `train_hanger.glb`: the bearing under a handcar's deck, around the gear it carries.
"""

import math

from mathutils import Vector

from shapes import Part

MODULE = 0.02  # a gear's radius, in meters, for two of its teeth
TEETH = 32
PINION_TEETH = 12
PLANE = -0.344  # across, from the middle of the slot: between a pump's skid and the pallet's beam
THICK = 0.034
SHAFT = (0.23, 0.155)  # the pinion's middle, from the slot's: the shaft of the pump's gears
# Where the first gear comes out of the floor, along it.
SLOT = (-0.5, 0.195)


def teeth(s, count, inside):
    """`count` teeth of worn steel around a ring `inside` meters in radius."""
    radius = MODULE * count / 2
    step = math.tau / count
    outline = []
    for k in range(count):
        for turn, r in ((-0.34, radius - 1.2 * MODULE), (-0.14, radius + MODULE), (0.14, radius + MODULE),
                        (0.34, radius - 1.2 * MODULE)):
            outline.append(((k + turn) * step, r))
    points, faces, n = [], [], 4 * count
    for z in (THICK / 2, -THICK / 2):
        points += [(r * math.cos(a), r * math.sin(a), z) for a, r in outline]
        points += [(inside * math.cos(a), inside * math.sin(a), z) for a, _ in outline]
    for k in range(n):
        after = (k + 1) % n
        faces += [(k, after, n + after, n + k), (2 * n + k, 3 * n + k, 3 * n + after, 2 * n + after),
                  (k, 2 * n + k, 2 * n + after, after)]
    s.copied("worn_steel", points, faces)


def train_gear():
    """A cast gear, its teeth worn bright: a rim, five spokes, a hub keyed on its shaft."""
    s, paint = Part("train_gear"), "paint_chipped"
    teeth(s, TEETH, 0.276)
    s.lathe(paint, (0.0, 0.0, 0.0), (0, 0, 1), [(-0.012, 0.279), (0.012, 0.279), (0.02, 0.272), (0.02, 0.246), (0.012, 0.238),
                                               (-0.012, 0.238), (-0.02, 0.246), (-0.02, 0.272)], sides=32, closed=True)
    for k in range(5):
        a = math.tau * (k + 0.5) / 5
        way = Vector((math.cos(a), math.sin(a), 0.0))
        s.bar(paint, way * 0.05, way * 0.245, 0.026, 0.066, bevel=0.006, up=(0, 0, 1), taper=0.66)
    s.lathe(paint, (0.0, 0.0, -0.034), (0, 0, 1), [(0.0, 0.058), (0.006, 0.066), (0.062, 0.066), (0.068, 0.058)], sides=16)
    s.rod("worn_steel", [(0.0, 0.0, -0.056), (0.0, 0.0, 0.056)], 0.03, sides=10)
    for side in (-1, 1):
        s.box("cast_iron", (0.034, 0.0, side * 0.036), (0.022, 0.016, 0.012), bevel=0.002)
    return s


def train_pinion():
    """The pinion on its shaft, whose jaws, inside, wait for the dog of a pump or an engine."""
    s = Part("train_pinion")
    teeth(s, PINION_TEETH, 0.05)
    s.lathe("cast_iron", (0.0, 0.0, -0.026), (0, 0, 1), [(0.0, 0.05), (0.005, 0.056), (0.047, 0.056), (0.052, 0.05)], sides=12)
    s.box("cast_iron", (0.036, 0.0, -0.029), (0.022, 0.014, 0.01), bevel=0.002)
    s.rod("worn_steel", [(0.0, 0.0, -0.092), (0.0, 0.0, 0.19)], 0.022, sides=10)
    s.lathe("cast_iron", (0.0, 0.0, 0.186), (0, 0, 1), [(0.0, 0.044), (0.004, 0.05), (0.012, 0.05)], sides=12)
    for side in (-1, 1):
        s.box("cast_iron", (0.0, side * 0.034, 0.205), (0.05, 0.024, 0.018), bevel=0.003)
    return s


def bearing(s, z, thick, out):
    """What carries the pinion's shaft: a cast foot bolted down, its brass facing `out`."""
    x, y = SHAFT
    s.box("cast_iron", (x, 0.01, z), (0.17, 0.02, thick + 0.014), bevel=0.003)
    s.bar("cast_iron", (x, 0.014, z), (x, y, z), thick, 0.1, bevel=0.005, up=(0, 0, 1), taper=0.8)
    s.lathe("cast_iron", (x, y, z - thick / 2 - 0.002), (0, 0, 1), [(0.0, 0.044), (0.004, 0.049), (thick, 0.049), (thick + 0.004, 0.044)],
            sides=14)
    s.lathe("brass", (x, y, z + out * (thick / 2 + 0.002)), (0, 0, out), [(0.0, 0.034), (0.006, 0.03)], sides=12, stands=True)


def train_drive():
    s = Part("train_drive")
    middle, long = sum(SLOT) / 2, SLOT[1] - SLOT[0]
    # Over the line painted round the slot of a metro car.
    s.box("soot", (middle, 0.006, PLANE), (long, 0.012, 0.05), bevel=0.0)
    s.box("cast_iron", (middle, 0.008, PLANE + 0.03), (long + 0.03, 0.016, 0.014), bevel=0.002)
    s.box("cast_iron", (middle, 0.008, PLANE - 0.046), (long + 0.03, 0.016, 0.046), bevel=0.002)
    s.box("cast_iron", (SLOT[0] - 0.008, 0.008, PLANE), (0.016, 0.016, 0.05), bevel=0.002)
    for dx in (-0.31, -0.1, 0.11):
        s.bolt((middle + dx, 0.016, PLANE - 0.046), (0, 1, 0), 0.01, washer=False)
    bearing(s, PLANE - 0.062, 0.036, -1)
    for dx in (-0.066, 0.066):
        s.bolt((SHAFT[0] + dx, 0.02, PLANE - 0.062), (0, 1, 0), 0.011, washer=False)
    bearing(s, -0.166, 0.018, 1)
    return s


def train_hanger():
    """Two straps down from the deck, either side of the gear, and the bushes its shaft turns in."""
    s = Part("train_hanger")
    for side in (-1, 1):
        z = side * 0.043
        s.bar("cast_iron", (0.0, 0.57, z), (0.0, -0.03, z), 0.055, 0.01, bevel=0.002, up=(1, 0, 0))
        s.lathe("cast_iron", (0.0, 0.0, z - 0.012), (0, 0, 1), [(0.0, 0.048), (0.024, 0.048)], sides=14)
        s.lathe("brass", (0.0, 0.0, z + side * 0.012), (0, 0, side), [(0.0, 0.036), (0.006, 0.032)], sides=12, stands=True)
        for y in (0.33, 0.37):
            s.bolt((0.0, y, z + side * 0.005), (0, 0, side), 0.01, washer=False)
    return s


FIXTURES = {
    "train_gear": train_gear,
    "train_pinion": train_pinion,
    "train_drive": train_drive,
    "train_hanger": train_hanger,
}
