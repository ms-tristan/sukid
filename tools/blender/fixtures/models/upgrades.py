"""What a crew finds for its handcar down the tunnels, on what others left there:

- `train_headlamp.glb`: a locomotive's lamp in its yoke, around its middle, shining along +x;
- `train_side.glb`: a sheet of a car's side cut to stand on a deck's edge, around its middle, its outer
  face along +z;
- `train_flat.glb`: a flat wagon on the handcar's own axles, whose rules go to `trains/flat.ron`.
"""

import math

from mathutils import Vector

from shapes import Part
from .handcar import AXLE, BLOCKS, RAIL
from .train import FLOOR, UNDER, Car

# The flat wagon, in meters: half its deck's length and width, its couplers, its axles.
LENGTH = 3.1
WIDTH = 1.3
COUPLER = 3.5
AXLES = 1.9
ROOM = 2.2


def headlamp():
    """A drum of painted steel, dented, its brass rim hinged, its glass behind three bars; it leans in a
    yoke of flat iron, on a foot of four bolts."""
    s = Part("train_headlamp")
    along = (1, 0, 0)
    drum = Vector((0.0, 0.05, 0.0))
    at = lambda x, y=0.0, z=0.0: drum + Vector((x, y, z))
    s.lathe("paint_chipped", at(-0.17), along, [
        (0.0, 0.0), (0.004, 0.05), (0.022, 0.1), (0.055, 0.142), (0.1, 0.163), (0.2, 0.168), (0.27, 0.168)], sides=22,
        ends=False)
    for x in (-0.055, 0.045):
        s.lathe("paint_chipped", at(x), along, [(0.0, 0.166), (0.004, 0.174), (0.018, 0.174), (0.022, 0.166)], sides=22,
                ends=False)
    # The rim, its hinge and the wing nut that shuts it.
    s.lathe("brass", at(0.095), along, [(0.0, 0.17), (0.006, 0.187), (0.03, 0.189), (0.042, 0.18), (0.044, 0.156),
                                        (0.03, 0.15)], sides=22, ends=False)
    s.lathe("bulb", at(0.108), along, [(0.0, 0.158), (0.01, 0.13), (0.02, 0.08), (0.025, 0.0)], sides=22, ends=False)
    for z in (-0.075, 0.0, 0.075):
        reach = math.sqrt(0.17 ** 2 - z ** 2)
        s.rod("cast_iron", [at(0.13, -reach, z), at(0.15, -reach * 0.6, z), at(0.153, 0.0, z), at(0.15, reach * 0.6, z),
                            at(0.13, reach, z)], 0.0055, sides=5)
    s.lathe("brass", at(0.085, 0.045, -0.188), (0, -1, 0), [(0.0, 0.013), (0.09, 0.013)], sides=8)
    s.lathe("brass", at(0.1, 0.0, 0.185), (0, 0, 1), [(0.0, 0.016), (0.02, 0.014)], sides=8, stands=True)
    s.box("brass", at(0.1, 0.0, 0.212), (0.012, 0.06, 0.014), bevel=0.003)
    # The chimney over it, from when it burnt oil.
    s.lathe("paint_chipped", at(-0.03, 0.155), (0, 1, 0), [(0.0, 0.055), (0.03, 0.05), (0.034, 0.036), (0.05, 0.036)],
            sides=12, stands=True)
    s.lathe("cast_iron", at(-0.03, 0.21), (0, 1, 0), [(0.0, 0.062), (0.008, 0.066), (0.03, 0.03), (0.036, 0.0)], sides=12)
    # The yoke, its two pivots, and the foot.
    low = -0.225
    for side in (-1, 1):
        z = side * 0.2
        s.bar("cast_iron", (0.0, low + 0.012, z), (0.0, 0.085, z), 0.042, 0.01, bevel=0.002, up=(1, 0, 0))
        s.bolt((0.0, 0.05, z + side * 0.005), (0, 0, side), 0.017)
        s.lathe("cast_iron", (0.0, 0.05, side * 0.16), (0, 0, side), [(0.0, 0.026), (0.036, 0.024)], sides=10)
    s.box("cast_iron", (0.0, low + 0.006, 0.0), (0.41, 0.012, 0.05), bevel=0.002, along=(0, 0, 1))
    s.box("cast_iron", (0.0, low - 0.006, 0.0), (0.2, 0.014, 0.24), bevel=0.003)
    for sx in (-1, 1):
        for sz in (-1, 1):
            s.bolt((sx * 0.075, low + 0.001, sz * 0.09), (0, 1, 0), 0.012)
    s.rod("rubber", [at(-0.15, -0.05, 0.05), at(-0.2, -0.09, 0.06), at(-0.19, -0.2, 0.09), at(-0.12, -0.272, 0.13)], 0.009,
          sides=6)
    return s


def side():
    """A sheet cut out of a metro car's side with a torch, its blue and its cream line left, in a frame of
    angle iron; a slit to look and shoot through, and two pins under it for a deck's edge."""
    s = Part("train_side")
    long, high = 1.42, 0.98
    thick = 0.006
    # The sheet, in four, around its slit.
    slit = (0.0, 0.2, 0.62, 0.1)
    left, right = slit[0] - slit[2] / 2, slit[0] + slit[2] / 2
    low, top = slit[1] - slit[3] / 2, slit[1] + slit[3] / 2
    for x0, x1, y0, y1 in ((-long / 2, long / 2, -high / 2, low), (-long / 2, long / 2, top, high / 2),
                           (-long / 2, left, low, top), (right, long / 2, low, top)):
        s.box("metal_blue", ((x0 + x1) / 2, (y0 + y1) / 2, 0.0), (x1 - x0, y1 - y0, thick), bevel=0.0)
    s.box("paint_cream", (0.0, -0.06, thick / 2 + 0.0008), (long, 0.07, 0.0016), bevel=0.0)
    s.box("metal_red", (0.0, -0.115, thick / 2 + 0.0008), (long, 0.018, 0.0016), bevel=0.0)
    # A patch over where it was holed, and the holes nobody patched.
    s.box("cast_iron", (0.43, -0.3, 0.007), (0.26, 0.2, 0.005), bevel=0.001, along=(1.0, 0.07, 0.0))
    for dx, dy in ((-0.1, -0.07), (0.1, -0.06), (-0.1, 0.06), (0.1, 0.08)):
        s.rivet((0.43 + dx, -0.3 + dy, 0.009), (0, 0, 1), 0.009)
    for x, y, r in ((-0.38, -0.27, 0.014), (-0.3, -0.33, 0.011), (-0.44, -0.36, 0.012)):
        s.lathe("soot", (x, y, thick / 2 + 0.0004), (0, 0, 1), [(0.0, r), (0.0006, r)], sides=8, stands=True)
        s.lathe("cast_iron", (x, y, thick / 2), (0, 0, 1), [(0.0, r * 1.7), (0.0008, r)], sides=8, ends=False)
    # Its frame inside, riveted through, a brace across.
    for y in (-high / 2 + 0.02, high / 2 - 0.02):
        s.box("cast_iron", (0.0, y, -0.006), (long + 0.02, 0.045, 0.007), bevel=0.0015)
        s.box("cast_iron", (0.0, y + (0.02 if y < 0 else -0.02) * -1, -0.024), (long + 0.02, 0.007, 0.04), bevel=0.0015)
        for k in range(8):
            s.rivet((-long / 2 + 0.06 + k * (long - 0.12) / 7, y, thick / 2), (0, 0, 1), 0.01)
    for x in (-long / 2 + 0.02, 0.0, long / 2 - 0.02):
        s.box("cast_iron", (x, 0.0 if x else -0.17, -0.007), (high - 0.05 if x else 0.58, 0.045, 0.008), bevel=0.0015, along=(0, 1, 0),
              up=(1, 0, 0))
        for y in (-0.36, -0.2, 0.34):
            s.rivet((x, y, thick / 2), (0, 0, 1), 0.01)
    for y in (low - 0.012, top + 0.012):
        s.box("cast_iron", (0.0, y, 0.006), (slit[2] + 0.06, 0.024, 0.008), bevel=0.0015)
    # Its shutter, slid open along its rail, and the handles it is carried by.
    s.box("cast_iron", (-0.36, slit[1], -0.016), (0.3, slit[3] + 0.03, 0.006), bevel=0.0015)
    s.rod("worn_steel", [(-0.27, slit[1], -0.02), (-0.27, slit[1], -0.05)], 0.008, sides=6)
    for x in (-0.5, 0.5):
        y = high / 2 - 0.12
        s.rod("worn_steel", [(x - 0.06, y, -0.01), (x - 0.06, y, -0.05), (x + 0.06, y, -0.05), (x + 0.06, y, -0.01)], 0.008,
              sides=6)
    for x in (-0.52, 0.52):
        s.box("cast_iron", (x, -high / 2 - 0.03, -0.02), (0.16, 0.05, 0.02), bevel=0.003, along=(0, 1, 0), up=(1, 0, 0))
        s.bolt((x, -high / 2 + 0.03, -0.012), (0, 0, -1), 0.012)
    s.stencil("417", (-0.42, 0.33, thick / 2 + 0.001), 0.11, upright=True)
    return s


class Flat(Car):
    def __init__(self):
        super().__init__("train_flat", "flat.ron", (LENGTH, WIDTH, FLOOR + ROOM), gangway=False)
        self.s = Part("train_flat")

    def save(self, layout=True):
        self.s.save()
        self.write_layout()

    def bounds(self):
        return (-COUPLER, 0.0, -WIDTH - 0.05), (COUPLER, FLOOR + 1.05, WIDTH + 0.05)


def flat():
    """A works wagon of the metro: a deck of thick boards in a frame of steel, stakes in some of its
    pockets, a wheel at its rear to hold it by, on two axles under leaf springs."""
    c = Flat()
    s = c.s
    c.solid((0.0, (UNDER + FLOOR) / 2, 0.0), (2 * LENGTH, FLOOR - UNDER, 2 * WIDTH))
    count = 20
    wide = 2 * (LENGTH - 0.05) / count
    for i in range(count):
        x = -LENGTH + 0.05 + wide * (i + 0.5)
        low, askew = s.dice.uniform(0.0, 0.004), s.dice.uniform(-0.003, 0.003)
        mat = "boards_new" if i in (6, 7, 15) else "boards"
        s.box(mat, (x, FLOOR - 0.025 - low, 0.0), (2 * WIDTH - 0.13, 0.05, wide - s.dice.uniform(0.006, 0.014)), bevel=0.006,
              along=(askew, 0.0, 1.0), cuts=1, worn=0.002)
        for z in (-WIDTH + 0.13, WIDTH - 0.13):
            s.rivet((x + (0.05 if i % 2 else -0.05), FLOOR - low - 0.001, z), (0, 1, 0), 0.012)
    # The frame: a channel along each side and across each end, painted once.
    paint, deep = "metal_yellow", 0.2
    for sz in (-1, 1):
        z = sz * (WIDTH - 0.03)
        s.box(paint, (0.0, FLOOR - deep / 2 + 0.004, z), (2 * LENGTH, deep, 0.012), bevel=0.002)
        for y in (FLOOR, FLOOR - deep):
            s.box(paint, (0.0, y - 0.002, z - sz * 0.03), (2 * LENGTH, 0.012, 0.07), bevel=0.002)
        # Pockets for stakes, stakes in a few: one bent.
        for k, x in enumerate((-2.6, -1.3, 0.0, 1.3, 2.6)):
            s.box("cast_iron", (x, FLOOR - 0.1, z + sz * 0.03), (0.13, 0.15, 0.06), bevel=0.006)
            for y in (-0.055, 0.055):
                s.bolt((x, FLOOR - 0.1 + y, z + sz * 0.06), (0, 0, sz), 0.01, washer=False)
            if (k, sz) in ((0, 1), (4, 1), (4, -1), (1, -1)):
                lean = 0.12 if (k, sz) == (1, -1) else 0.0
                s.box("timber", (x + lean * 0.4, FLOOR + 0.36, z + sz * 0.03), (0.98, 0.085, 0.05), bevel=0.006,
                      along=(lean, 1.0, 0.0), up=(1, 0, 0), taper=0.94)
                c.solid((x + lean * 0.4, FLOOR + 0.42, z + sz * 0.03), (0.1, 0.84, 0.06))
        for x in (-0.9, 0.9):
            s.box("cast_iron", (x, FLOOR - deep / 2, sz * 0.62), (0.1, 0.14, 1.1), bevel=0.004)
    s.stencil("МЕТРОСТРОЙ  № 12", (0.0, FLOOR - 0.135, WIDTH - 0.0225), 0.1, upright=True)
    for e in (-1, 1):
        s.box(paint, (e * (LENGTH - 0.006), FLOOR - deep / 2 + 0.004, 0.0), (2 * WIDTH - 0.06, deep, 0.012), bevel=0.002, along=(0, 0, 1))
        buffer(c, e)
    for sill in (-BLOCKS, BLOCKS):
        s.box("cast_iron", (0.0, FLOOR - 0.15, sill), (2 * LENGTH - 0.05, 0.16, 0.05), bevel=0.004)
        for x in (-AXLES, AXLES):
            springs(s, x, sill)
    handwheel(c)
    for e in (1, -1):
        c.mount("Headlamp", (e * (LENGTH - 0.22), FLOOR, 0.0), (0.5, 0.75, 0.6))
    c.mount("Battery", (LENGTH - 0.8, FLOOR, -0.85), (1.0, 1.2, 0.74))
    irons(s, LENGTH - 0.8, -0.85)
    return c


def springs(s, x, z):
    """Over an axle: its bearing, a leaf spring in its buckle, hung from the sill by two shackles."""
    out = 1 if z > 0 else -1
    s.box("cast_iron", (x, AXLE + 0.02, z), (0.2, 0.2, 0.13), bevel=0.018)
    s.lathe("cast_iron", (x, AXLE, z + out * 0.06), (0, 0, out), [(0.0, 0.07), (0.03, 0.06)], sides=10, stands=True)
    for leaf in range(5):
        half = 0.42 - 0.07 * leaf
        y = AXLE + 0.15 + 0.014 * (4 - leaf)
        rise = 0.085 * (half / 0.42) ** 2
        points = [(-half, rise), (-half / 2, rise / 4), (0.0, 0.0), (half / 2, rise / 4), (half, rise)]
        for (xa, ya), (xb, yb) in zip(points, points[1:]):
            s.bar("cast_iron", (x + xa, y + ya, z), (x + xb, y + yb, z), 0.0125, 0.075, bevel=0.0)
    s.box("cast_iron", (x, AXLE + 0.18, z), (0.09, 0.12, 0.1), bevel=0.006)
    for e in (-1, 1):
        s.rod("cast_iron", [(x + e * 0.42, AXLE + 0.28, z - 0.05), (x + e * 0.42, AXLE + 0.28, z + 0.05)], 0.018, sides=8)
        s.bar("cast_iron", (x + e * 0.42, AXLE + 0.28, z + out * 0.045), (x + e * 0.44, FLOOR - 0.2, z + out * 0.045), 0.04, 0.012)
        # The guides the bearing slides between.
        s.bar("cast_iron", (x + e * 0.13, AXLE - 0.09, z), (x + e * 0.2, FLOOR - 0.2, z), 0.035, 0.05)


def buffer(c, e):
    """The end of the wagon: the metro's coupler, a claw on its shank, and a step at each corner."""
    s = c.s
    at = lambda x, y, z: (e * (COUPLER + x), 0.8 + y, e * z)
    s.box("cast_iron", at(-0.34, 0.0, 0.0), (0.4, 0.13, 0.13), bevel=0.012)
    s.box("cast_iron", at(-0.385, 0.0, 0.0), (0.03, 0.26, 0.34), bevel=0.006)
    for y in (-0.09, 0.09):
        for z in (-0.12, 0.12):
            s.bolt(at(-0.37, y, z), (e, 0, 0), 0.014)
    claw = [(-0.24, -0.075), (-0.17, -0.17), (-0.02, -0.2), (0.03, -0.17), (0.02, -0.1), (-0.09, -0.07), (-0.1, 0.03),
            (-0.015, 0.075), (0.0, 0.15), (-0.06, 0.185), (-0.16, 0.16), (-0.24, 0.075)]
    s.slab("cast_iron", at(0.0, 0.0, 0.0), claw, 0.25, bevel=0.014, turn=e)
    s.box("metal_dark", at(-0.075, -0.01, -0.025), (0.06, 0.15, 0.07), bevel=0.01)
    s.rod("cast_iron", [at(-0.13, 0.125, 0.06), at(-0.13, 0.17, 0.06), at(-0.16, 0.185, 0.16), at(-0.17, 0.12, 0.5),
                        at(-0.17, -0.03, 0.53)], 0.011, sides=6)
    hose = [at(-0.36, 0.0, -0.32), at(-0.24, -0.02, -0.32), at(-0.14, -0.14, -0.31), at(-0.1, -0.3, -0.28),
            at(-0.04, -0.37, -0.24)]
    s.rod("rubber", hose, 0.022, sides=7)
    s.lathe("brass", hose[-1], (e * 0.9, -0.2, e * 0.3), [(-0.02, 0.028), (0.03, 0.03), (0.05, 0.02)], sides=8)
    for sz in (-1, 1):
        x, z = e * (LENGTH - 0.25), sz * (WIDTH - 0.03)
        s.rod("cast_iron", [(x - 0.16, FLOOR - 0.18, z), (x - 0.16, 0.56, z), (x - 0.13, 0.52, z), (x + 0.13, 0.52, z),
                            (x + 0.16, 0.56, z), (x + 0.16, FLOOR - 0.18, z)], 0.013, sides=6)
    c.solid((e * (COUPLER - 0.2), 0.8, 0.0), (0.4, 0.3, 0.45))
    c.couplers.append((e * COUPLER, 0.8, 0.0))


def handwheel(c):
    """The wheel that holds it still, on its post by the rear left corner: rusted fast."""
    s = c.s
    x, z, high = -LENGTH + 0.2, -WIDTH + 0.28, 0.92
    s.lathe("cast_iron", (x, FLOOR, z), (0, 1, 0), [(0.0, 0.08), (0.016, 0.078), (0.024, 0.036), (0.05, 0.028)], sides=12, stands=True)
    for k in range(4):
        a = math.tau * (k + 0.5) / 4
        s.bolt((x + 0.058 * math.cos(a), FLOOR + 0.015, z + 0.058 * math.sin(a)), (0, 1, 0), 0.009, washer=False)
    s.rod("cast_iron", [(x, FLOOR, z), (x, FLOOR + high, z)], 0.022, sides=8)
    ring = [(x + 0.2 * math.cos(math.tau * k / 18), FLOOR + high, z + 0.2 * math.sin(math.tau * k / 18)) for k in range(19)]
    s.rod("cast_iron", ring, 0.015, sides=7)
    for k in range(4):
        a = math.tau * k / 4 + 0.3
        s.rod("cast_iron", [(x, FLOOR + high - 0.035, z), (x + 0.1 * math.cos(a), FLOOR + high - 0.02, z + 0.1 * math.sin(a)),
                            (x + 0.195 * math.cos(a), FLOOR + high, z + 0.195 * math.sin(a))], 0.011, sides=6)
    s.lathe("cast_iron", (x, FLOOR + high - 0.055, z), (0, 1, 0), [(0.0, 0.034), (0.05, 0.034), (0.062, 0.02)], sides=10)
    c.solid((x, FLOOR + high / 2, z), (0.1, high, 0.1))


def irons(s, x, z):
    """The four angle irons a battery stands between."""
    for sx in (-1, 1):
        for sz in (-1, 1):
            cx, cz = x + sx * 0.44, z + sz * 0.31
            s.box("cast_iron", (cx - sx * 0.055, FLOOR + 0.032, cz), (0.11, 0.064, 0.008), bevel=0.002)
            s.box("cast_iron", (cx, FLOOR + 0.032, cz - sz * 0.055), (0.11, 0.064, 0.008), bevel=0.002, along=(0, 0, 1))
            s.bolt((cx - sx * 0.06, FLOOR + 0.002, cz - sz * 0.06), (0, 1, 0), 0.011)


FIXTURES = {
    "train_headlamp": headlamp,
    "train_side": side,
    "train_flat": flat,
}
