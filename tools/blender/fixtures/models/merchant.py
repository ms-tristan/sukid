"""The merchant's train: an old tram, the state's, whose side opens onto what it sells.

A car is drawn in its own frame, as in train.py: its front along +x, its windows on its right, along +z, over
the platform. `train_merchant.glb` is what stands still of it, and its rules go to `trains/merchant.ron`: from
the left as customers see it, a freight bay behind a sash window, the booth of the merchant over its tray, a
cabinet of shelves; at each end, behind its dash and its headlamp, where it was driven from. What moves of it is a model of its own, `train_merchant_*.glb`, placed by the client's
`game/merchant.rs`; the merchant and its other automata are in automata.py.
"""

import math
import random

from mathutils import Vector

from kit import Fixture
from shapes import Part
from .train import FLOOR, Car

# The car, in meters: half its body's length, its ends' and its couplers', its back, its front, its roof.
LENGTH = 4.75
END = 6.15
COUPLER = 6.6
BACK = -1.5
FRONT = 1.5
UNDER = 0.45
ROOF = 3.6
# How high its painted panels go, under the windows of its ends and its back.
WAIST = 1.95
# An end of it seen from above, from its body to the middle of its dash: how far along the track, how far aside.
ROUND = ((LENGTH, 1.42), (5.5, 1.42), (5.92, 1.0), (END, 0.4))
# Its roof from its eaves in: how far of the way to its ridge, how high.
VAULT = ((0.0, 3.6), (0.0, 3.64), (0.16, 3.71), (0.48, 3.79), (1.0, 3.83))
# How far from its middle its bogies are.
BOGIES = 3.6
# The number it still has from when it ran in a street.
NUMBER = "7"
# Its windows: how wide each is, their middles, the plane of their glass, and their top.
WIDE = 2.6
BAY, BOOTH, CABINET = -3.1, 0.0, 3.1
GLASS = 1.29
TOP = 3.4
# The foot of each: the bay's is the floor.
SILLS = {BAY: FLOOR + 0.06, BOOTH: 2.2, CABINET: 1.6}
# The opening the merchant gives through, under its window: half its width, its foot, its top, its back.
TRAY = (0.6, 1.72, 2.12, 0.78)
# The pillars between its windows: their middles, and how wide.
PILLARS = ((-4.575, 0.35), (-1.55, 0.5), (1.55, 0.5), (4.575, 0.35))
# Where its bird's cage stands, in the bay.
CAGE = (-2.25, 2.75, 0.55)
# How far out on the platform the bay's carriage leaves what it carries.
APRON = 2.4
# The feet of the goods: the bay's two, then the shelves', from the top one.
SHELVES = ((2.75, 0.45), (2.17, 0.72), (1.64, 0.98))
STANDS = [(-3.85, FLOOR + 0.06, 0.35), (-2.6, FLOOR + 0.06, 0.35),
          (2.45, *SHELVES[0]), (3.7, *SHELVES[0]),
          *((CABINET + dx, *SHELVES[1]) for dx in (-0.82, 0.0, 0.82)),
          *((CABINET + dx, *SHELVES[2]) for dx in (-0.82, 0.0, 0.82))]
# The merchant, for who shoots at it.
KEEPER = ((0.0, 2.7, 0.3), (0.6, 1.1, 0.5))


class Merchant(Car):
    def __init__(self):
        super().__init__("train_merchant", "merchant.ron", (LENGTH - 0.1, 1.4, ROOF), gangway=False)
        self.s = Part("train_merchant")
        vec = lambda p: "({}, {}, {})".format(*(repr(round(float(c), 4)) for c in p))
        stands = ", ".join(vec(at) for at in STANDS)
        self.stall = (f"Some((stands: [{stands}], tray: {vec((0.0, TRAY[1], 1.14))}, apron: {APRON}, "
                      f"keeper: (center: {vec(KEEPER[0])}, size: {vec(KEEPER[1])})))")

    def save(self, layout=True):
        self.s.save()
        self.write_layout()

    def bounds(self):
        return (-COUPLER, 0.0, BACK - 0.05), (COUPLER, 4.0, FRONT + 0.05)


def walls(c):
    """What stops bodies, props and shots: its windows are thin enough for a shot, and never break."""
    span = lambda a, b: c.solid(tuple((p + q) / 2 for p, q in zip(a, b)), tuple(abs(q - p) for p, q in zip(a, b)))
    span((-LENGTH, UNDER, BACK), (LENGTH, FLOOR, FRONT))
    span((-LENGTH, FLOOR, BACK), (LENGTH, ROOF, BACK + 0.1))
    span((-LENGTH, ROOF, BACK), (LENGTH, 3.95, FRONT))
    for e in (-1, 1):
        span((e * LENGTH, FLOOR, BACK), (e * (LENGTH - 0.12), ROOF, FRONT))
        # Its end: the dash, rounded, the windows over it, its roof.
        (_, side), (door, _), (_, _), (_, nose) = ROUND
        span((e * LENGTH, UNDER, -side), (e * door, WAIST, side))
        span((e * door, UNDER, -1.1), (e * (END - 0.18), WAIST, 1.1))
        span((e * (END - 0.18), UNDER, -nose), (e * END, WAIST, nose))
        span((e * (END - 0.22), WAIST, -1.1), (e * (END - 0.18), ROOF, 1.1))
        for z in (-side, side):
            span((e * LENGTH, WAIST, z), (e * (door + 0.2), ROOF, z * 0.97))
        span((e * LENGTH, ROOF, -1.3), (e * (END - 0.1), 3.85, 1.3))
        span((e * END, 0.65, -0.22), (e * COUPLER, 0.95, 0.22))
        # The pillars, and who rings the bells on them.
        span((e * 1.3, FLOOR, 1.2), (e * 1.8, ROOF, FRONT))
        span((e * 4.4, FLOOR, 1.2), (e * LENGTH, ROOF, FRONT))
    half, foot, top, back = TRAY
    span((-1.3, FLOOR, back), (1.3, foot, FRONT))
    span((-1.3, foot, back - 0.08), (1.3, 2.2, back))
    span((-half, top, back), (half, 2.2, FRONT))
    for e in (-1, 1):
        span((e * half, foot, back), (e * 1.3, 2.2, FRONT))
    span((CABINET - 1.3, FLOOR, 1.2), (CABINET + 1.3, SILLS[CABINET], FRONT))
    for middle, sill in SILLS.items():
        span((middle - 1.3, sill if middle != BAY else FLOOR, GLASS - 0.02), (middle + 1.3, TOP, GLASS + 0.02))
        span((middle - 1.3, TOP, 1.2), (middle + 1.3, ROOF, FRONT))


def box(s, mat, low, high, bevel=0.006):
    s.box(mat, tuple((a + b) / 2 for a, b in zip(low, high)), tuple(abs(b - a) for a, b in zip(low, high)), bevel)


def framed(s, low, high, z, way=1, mat="enamel_green"):
    """A painted panel and its thin gold line, on a side (`way`: 1 over the platform), between two corners (x, y)."""
    (x0, x1), (y0, y1) = sorted((low[0], high[0])), sorted((low[1], high[1]))
    box(s, mat, (x0, y0, z), (x1, y1, z + way * 0.014), 0.0)
    x0, y0, x1, y1 = x0 + 0.045, y0 + 0.045, x1 - 0.045, y1 - 0.045
    for y in (y0, y1):
        box(s, "gilt", (x0, y - 0.006, z), (x1, y + 0.006, z + way * 0.018), 0.0)
    for x in (x0, x1):
        box(s, "gilt", (x - 0.006, y0, z), (x + 0.006, y1, z + way * 0.018), 0.0)


def corner(s, mat, at, radius, way, thick=0.05):
    """What rounds the upper corner of a window, whose side is at its left (`way` 1) or its right."""
    arc = [(way * radius * (1 - math.sin(a * math.pi / 10)), radius * (math.cos(a * math.pi / 10) - 1)) for a in range(6)]
    s.relief(mat, at, [(0.0, 0.0), *arc], thick)


def letters(s, mat, words, at, high, right=(1.0, 0.0, 0.0)):
    """Words painted on a board, their middle's foot at `at`."""
    drawn = Fixture("letters")
    drawn.text("paint_white", words, (0.0, 0.0, 0.0), high, depth=0.0)
    points, faces = drawn.parts["paint_white"]
    s.copied(mat, [tuple(Vector(at) + Vector(right) * x + Vector((0.0, y, 0.0))) for x, y, _ in points], faces)


def skin(s, mat, rows):
    """A sheet of a roof bent over `rows` of points, as many in each."""
    wide = len(rows[0])
    s.copied(mat, [point for row in rows for point in row],
             [(a * wide + k, a * wide + k + 1, (a + 1) * wide + k + 1, (a + 1) * wide + k)
              for a in range(len(rows) - 1) for k in range(wide - 1)])


def mended(s, at, wide, high, right=(1.0, 0.0, 0.0)):
    """Two boards nailed across a hole, askew."""
    for k, lean in enumerate((0.09, -0.06)):
        along = Vector(right) * math.cos(lean) + Vector((0.0, math.sin(lean), 0.0))
        out = Vector(right).cross(Vector((0.0, 1.0, 0.0)))
        middle = Vector(at) + Vector((0.0, (k - 0.5) * high * 0.52, 0.0)) + out * (0.02 + 0.004 * k)
        s.box("boards", tuple(middle), (wide, high * 0.44, 0.024), 0.004, along=tuple(along))
        for e in (-1, 1):
            s.rivet(tuple(middle + along * (e * (wide / 2 - 0.04)) + out * 0.012), tuple(out), 0.012)


def underneath(s):
    """Its frame, its bogies, the rods it hangs from: what is seen from the track."""
    for sz in (-1, 1):
        box(s, "cast_iron", (-LENGTH, 0.72, sz * 1.2), (LENGTH, 0.98, sz * 1.3), 0.01)
        box(s, "rosewood", (-LENGTH, 0.94, sz * 1.36), (LENGTH, 1.1, sz * 1.46), 0.01)
        for x in (-BOGIES, BOGIES):
            box(s, "cast_iron", (x - 1.25, 0.52, sz * 0.88), (x + 1.25, 0.66, sz * 1.0), 0.012)
            for dx in (-0.9, 0.9):
                box(s, "cast_iron", (x + dx - 0.13, 0.3, sz * 0.88), (x + dx + 0.13, 0.6, sz * 1.05), 0.02)
                s.lathe("worn_steel", (x + dx, 0.46, sz * 1.05), (0, 0, sz), [(0.0, 0.085), (0.02, 0.08), (0.03, 0.04)], sides=10, stands=True)
            for dx in (-0.3, -0.12, 0.12, 0.3):
                s.lathe("worn_steel", (x + dx, 0.64, sz * 0.94), (0, 1, 0), [(0.014 * k, 0.052 if k % 2 else 0.036) for k in range(8)], sides=7, ends=False)
        # The rod that keeps so long a frame from sagging, over its two posts.
        s.rod("worn_steel", [(-2.25, 0.76, sz * 1.25), (-0.95, 0.42, sz * 1.25), (0.95, 0.42, sz * 1.25), (2.25, 0.76, sz * 1.25)], 0.02, sides=6)
        for x in (-0.95, 0.95):
            box(s, "cast_iron", (x - 0.04, 0.42, sz * 1.21), (x + 0.04, 0.74, sz * 1.29), 0.006)
        # What it once ran on, in its box.
        box(s, "timber", (-0.62, 0.46, sz * 0.7), (0.62, 0.74, sz * 1.14), 0.01)
        for x in (-0.4, 0.4):
            box(s, "cast_iron", (x - 0.025, 0.45, sz * 0.69), (x + 0.025, 0.75, sz * 1.155), 0.0)
    for x in (-4.2, -1.6, 0.0, 1.6, 4.2):
        box(s, "cast_iron", (x - 0.06, 0.74, -1.2), (x + 0.06, 0.94, 1.2), 0.0)
    for e in (-1, 1):
        box(s, "cast_iron", (e * LENGTH, 0.74, -0.6), (e * (END - 0.12), 0.94, 0.6), 0.012)
        box(s, "cast_iron", (e * (END - 0.1), 0.66, -0.2), (e * (COUPLER - 0.02), 0.94, 0.2), 0.03)
        s.bolt((e * (END + 0.2), 0.94, 0.0), (0, 1, 0), 0.03)
        # What pushes off the track whoever lies on it.
        for y, x in ((0.2, 0.0), (0.31, 0.05), (0.42, 0.1)):
            box(s, "boards", (e * (END - 0.32 - x), y, -1.12), (e * (END - 0.28 - x), y + 0.07, 1.12), 0.004)
        for z in (-0.9, 0.9):
            s.bar("cast_iron", (e * (END - 0.27), 0.2, z), (e * (END - 0.52), 0.8, z), 0.05, 0.02, up=(0, 0, 1))
        # The steps of its doors.
        for z in (-1.3, 1.3):
            box(s, "boards", (e * 4.9, 0.56, z - 0.13), (e * 5.42, 0.6, z + 0.13), 0.006)
            for x in (4.94, 5.38):
                box(s, "cast_iron", (e * x - 0.02, 0.56, z - 0.02), (e * x + 0.02, 0.98, z + 0.02), 0.0)


def around(e):
    """The sides of its end `e` seen from above, from the platform's door round its dash to the other door."""
    points = [(e * x, z) for x, z in ROUND] + [(e * x, -z) for x, z in reversed(ROUND)]
    return list(zip(points, points[1:]))


def outward(piece):
    """The middle of a side of an end, and which way is out of it."""
    a, b = (Vector((x, 0.0, z)) for x, z in piece)
    out = (b - a).normalized().cross(Vector((0.0, 1.0, 0.0)))
    middle = (a + b) / 2
    return middle, out if out.dot(middle) > 0 else -out


def facet(s, mat, piece, low, high, thick=0.04, out=0.0, inset=0.0):
    """A board along a side of an end, from `low` to `high`, `out` of it."""
    (ax, az), (bx, bz) = piece
    along = Vector((bx - ax, 0.0, bz - az))
    middle, away = outward(piece)
    middle += away * (out + thick / 2) + Vector((0.0, (low + high) / 2, 0.0))
    s.box(mat, tuple(middle), (along.length - 2 * inset, high - low, thick), 0.0, along=tuple(along))


def end(s, e):
    """Its end `e`, where whoever drove it stood: the dash and its headlamp, the windows over it, a door each side."""
    sides = around(e)
    plan = [(e * x, z) for x, z in ROUND] + [(e * x, -z) for x, z in reversed(ROUND)]
    s.slab("boards", (0.0, 1.04, 0.0), plan, 0.06, 0.0)
    s.slab("boards", (0.0, 3.54, 0.0), plan, 0.03, 0.0)
    for k, side in enumerate(sides):
        is_door = k in (0, len(sides) - 1)
        facet(s, "rosewood" if is_door else "enamel_green", side, 0.98, WAIST)
        facet(s, "cast_iron", side, 0.88, 0.99, 0.05)
        facet(s, "rosewood", side, WAIST, WAIST + 0.06, 0.07, -0.005)
        facet(s, "glass_clear", side, WAIST + 0.06, 3.3, 0.006, 0.012)
        facet(s, "rosewood", side, 3.28, 3.4, 0.045)
        facet(s, "enamel_cream", side, 3.4, ROOF + 0.02)
        for y in (3.44, 3.56):
            facet(s, "gilt", side, y, y + 0.01, 0.004, 0.04)
        middle, out = outward(side)
        if is_door:
            # Two leaves that fold, their panels, and a rail each side to get up by.
            z = math.copysign(1.0, middle.z)
            for x in (4.93, 5.32):
                framed(s, (e * x - 0.15, 1.12), (e * x + 0.15, 1.84), middle.z + 0.04 * z, way=z)
            s.box("rosewood", (e * 5.125, 2.65, middle.z + 0.02 * z), (0.06, 1.36, 0.045), 0.0)
            for x in (4.83, 5.44):
                s.rod("brass", [(e * x, 1.5, z * 1.45), (e * x, 1.53, z * 1.51), (e * x, 2.6, z * 1.51), (e * x, 2.63, z * 1.45)], 0.013, sides=6)
            continue
        for y in (1.07, 1.84):
            facet(s, "gilt", side, y, y + 0.012, 0.004, 0.04, 0.04)
        if k in (2, 4):
            right = Vector((0.0, 1.0, 0.0)).cross(out)
            letters(s, "gilt", NUMBER, tuple(middle + out * 0.045 + Vector((0.0, 1.35, 0.0))), 0.34, tuple(right))
    for x, z in plan[1:-1]:
        s.box("rosewood", (x, 2.62, z), (0.075, 1.4, 0.075), 0.008)
    door(s, e * LENGTH, e)
    # Its headlamp, one for each end, as they had.
    s.lathe("brass", (e * (END + 0.04), 1.47, 0.0), (e, 0, 0), [(0.0, 0.1), (0.05, 0.17), (0.11, 0.195), (0.135, 0.195), (0.12, 0.165)], sides=18)
    s.lathe("bulb", (e * (END + 0.162), 1.47, 0.0), (e, 0, 0), [(0.0, 0.166), (0.02, 0.12), (0.028, 0.0)], sides=16, stands=True)
    # The bar over its dash, the gong under its hood.
    s.rod("brass", [(x + e * 0.05, WAIST + 0.24, z * 1.045) for x, z in plan[1:-1]], 0.012, sides=6)
    s.lathe("brass", (e * 5.98, 3.1, 1.04), (e, 0, 0.8), [(0.0, 0.02), (0.04, 0.02), (0.045, 0.12), (0.075, 0.1), (0.095, 0.05), (0.1, 0.0)], sides=14)
    # Where it was driven from: its controller's column, its brake's crank.
    s.box("cast_iron", (e * 5.74, 1.5, -0.4), (0.24, 0.8, 0.3), 0.03)
    s.lathe("brass", (e * 5.74, 1.9, -0.4), (0, 1, 0), [(0.0, 0.14), (0.04, 0.14), (0.05, 0.03), (0.09, 0.03)], sides=14)
    s.rod("brass", [(e * 5.74, 1.98, -0.4), (e * 5.56, 1.99, -0.34), (e * 5.56, 2.08, -0.34)], [0.014, 0.012, 0.018], sides=6)
    s.rod("worn_steel", [(e * 5.74, 1.1, 0.42), (e * 5.74, 2.12, 0.42)], 0.022, sides=8)
    s.rod("brass", [(e * 5.74, 2.12, 0.42), (e * 5.52, 2.13, 0.5), (e * 5.52, 2.25, 0.5)], [0.02, 0.014, 0.02], sides=6)
    # Its hood, bent down all round, and the board that says whose it is.
    rim = [(LENGTH, 1.55), (5.56, 1.55), (6.05, 1.1), (END + 0.14, 0.42)]
    rim = [(x, z, min(x, 5.4)) for x, z in rim] + [(x, -z, min(x, 5.4)) for x, z in reversed(rim)]
    skin(s, "paint_chipped", [[(e * (x + (ridge - x) * share), y, z * (1 - share)) for x, z, ridge in rim] for share, y in VAULT])
    for (ax, az, _), (bx, bz, _) in zip(rim, rim[1:]):
        s.bar("rosewood", (e * ax, ROOF + 0.015, az), (e * bx, ROOF + 0.015, bz), 0.05, 0.03)
    board(s, (e * (END - 0.02), 3.77, 0.0), 1.05, (0.0, 0.0, -e))


def arch(s, mat, x, way, half, low, spring, thick):
    """A window's shape on the wall at `x`, round over its `spring`."""
    rim = [(half * math.cos(a * math.pi / 8), spring - low + half * math.sin(a * math.pi / 8)) for a in range(9)]
    s.relief(mat, (x, low, 0.0), [(half, 0.0), *rim, (-half, 0.0)], thick, (0.0, 0.0, -way))


def door(s, x, way):
    """The door between its body and an end of it, on the face of their wall which looks along `way`: shut for good."""
    right = (0.0, 0.0, -way)

    def plate(mat, half, low, high, out, thick):
        s.relief(mat, (x + way * out, low, 0.0), [(-half, 0.0), (half, 0.0), (half, high - low), (-half, high - low)], thick, right)

    # Its frame, its leaf in it, a panel under its rail and a window over it.
    plate("enamel_cream", 0.51, 1.1, 3.37, 0.0, 0.03)
    plate("soot", 0.425, 1.1, 3.285, 0.03, 0.002)
    plate("rosewood", 0.41, 1.112, 3.27, 0.032, 0.02)
    plate("enamel_green", 0.31, 1.24, 1.84, 0.052, 0.008)
    plate("gilt", 0.268, 1.282, 1.798, 0.06, 0.002)
    plate("enamel_green", 0.256, 1.294, 1.786, 0.062, 0.002)
    arch(s, "brass", x + way * 0.052, way, 0.285, 2.1, 2.83, 0.014)
    arch(s, "glass", x + way * 0.066, way, 0.255, 2.13, 2.83, 0.003)
    # The bars that keep elbows off its glass, its handle on its plate, its hinges.
    for y in (2.26, 2.38):
        s.rod("brass", [(x + way * 0.085, y, -0.3), (x + way * 0.085, y, 0.3)], 0.009, sides=6)
    s.box("brass", (x + way * 0.055, 1.98, -way * 0.35), (0.012, 0.22, 0.055), 0.003)
    s.rod("brass", [(x + way * 0.06, 2.0, -way * 0.35), (x + way * 0.11, 2.0, -way * 0.35), (x + way * 0.112, 1.995, -way * 0.24)], [0.012, 0.012, 0.009], sides=6)
    for y in (1.35, 2.2, 3.05):
        s.lathe("brass", (x + way * 0.05, y - 0.06, way * 0.418), (0, 1, 0), [(0.0, 0.016), (0.12, 0.016)], sides=8)


def board(s, at, wide, right=(1.0, 0.0, 0.0)):
    """The board of whose car it is, over its eaves: the state's trade."""
    out = Vector(right).cross(Vector((0.0, 1.0, 0.0)))
    s.box("rosewood", at, (wide + 0.05, 0.24, 0.03), 0.008, along=right)
    s.box("enamel_cream", tuple(Vector(at) + out * 0.016), (wide, 0.19, 0.012), 0.0, along=right)
    letters(s, "enamel_green", "ГОСТОРГ", tuple(Vector(at) + out * 0.026 + Vector((0.0, -0.062, 0.0))), 0.175, right)


def shell(s):
    """Its floor, its back and its roof: a tram's, whose windows on the side of the track are shut for good."""
    box(s, "boards", (-LENGTH, 0.98, -1.44), (LENGTH, 1.1, 1.44), 0.0)
    box(s, "rosewood", (-LENGTH, 1.1, -1.4), (LENGTH, ROOF, -1.34), 0.0)
    # Its panels, bent in under it as a carriage's, and their two lines.
    s.relief("enamel_green", (-LENGTH, 0.0, 0.0), [(1.3, 1.04), (1.36, 1.04), (1.44, 1.3), (1.47, 1.6), (1.47, WAIST), (1.3, WAIST)], 2 * LENGTH, right=(0, 0, -1))
    for y in (1.62, 1.86):
        box(s, "gilt", (-LENGTH, y, -1.47), (LENGTH, y + 0.012, -1.474), 0.0)
    letters(s, "gilt", NUMBER, (0.0, 1.655, -1.476), 0.24, (-1.0, 0.0, 0.0))
    box(s, "rosewood", (-LENGTH, WAIST, -1.38), (LENGTH, WAIST + 0.06, -1.5), 0.01)
    count, wide = 7, 2 * LENGTH / 7
    for k in range(count + 1):
        x = -LENGTH + k * wide
        box(s, "enamel_cream", (max(x - 0.09, -LENGTH), WAIST + 0.06, -1.38), (min(x + 0.09, LENGTH), 3.36, -1.45), 0.0)
    box(s, "enamel_cream", (-LENGTH, 3.36, -1.38), (LENGTH, ROOF, -1.45), 0.0)
    for y in (3.42, 3.55):
        box(s, "gilt", (-LENGTH, y, -1.45), (LENGTH, y + 0.01, -1.454), 0.0)
    for k in range(count):
        middle = -LENGTH + (k + 0.5) * wide
        half = wide / 2 - 0.09
        box(s, "glass", (middle - half, WAIST + 0.06, -1.4), (middle + half, 3.36, -1.405), 0.0)
        # Its blind, drawn: some of them stuck on the way.
        foot = (2.1, 2.55, 2.1, 2.1, 2.9, 2.1, 2.3)[k]
        box(s, "curtain_dark", (middle - half + 0.03, foot, -1.405), (middle + half - 0.03, 3.36, -1.41), 0.0)
        box(s, "rosewood", (middle - half + 0.03, foot, -1.405), (middle + half - 0.03, foot + 0.03, -1.42), 0.0)
        for way in (-1, 1):
            arc = [(way * 0.2 * (1 - math.sin(a * math.pi / 8)), 0.2 * (math.cos(a * math.pi / 8) - 1)) for a in range(5)]
            s.relief("rosewood", (middle + way * half, 3.36, -1.405), [(0.0, 0.0), *arc], 0.035, right=(-1, 0, 0))
    mended(s, (-1.36, 2.7, -1.455), 1.3, 0.5, right=(-1, 0, 0))
    for e in (-1, 1):
        box(s, "rosewood", (e * (LENGTH - 0.12), 1.1, -1.4), (e * LENGTH, ROOF, 1.4), 0.0)
    # Its roof: a deck of canvas from its eaves up, and over its middle a second one, its small panes along it.
    half = [(z, y) for z, y in ((1.55 * (1 - share), y) for share, y in VAULT)]
    s.relief("paint_chipped", (-LENGTH, 0.0, 0.0), half + [(-z, y) for z, y in reversed(half[:-1])], 2 * LENGTH, right=(0, 0, -1))
    for sz in (-1, 1):
        box(s, "rosewood", (-4.9, 3.76, sz * 0.7), (4.9, 3.94, sz * 0.76), 0.0)
        for k in range(16):
            x = -4.5 + 0.6 * k
            box(s, "glass", (x - 0.24, 3.82, sz * 0.76), (x + 0.24, 3.91, sz * 0.764), 0.0)
        box(s, "rosewood", (-LENGTH, 3.58, sz * 1.36), (LENGTH, 3.64, sz * 1.56), 0.012)
    deck = [(-0.86, 3.93), (-0.86, 3.95), (-0.45, 3.985), (0.0, 3.995), (0.45, 3.985), (0.86, 3.95), (0.86, 3.93)]
    s.relief("paint_chipped", (-4.9, 0.0, 0.0), [(-z, y) for z, y in deck], 9.8, right=(0, 0, -1))
    for e in (-1, 1):
        skin(s, "paint_chipped", [[(e * x, 3.76 + (y - 3.76) * high, z * near) for z, y in ((-0.8, 3.76), *deck[1:-1], (0.8, 3.76))]
                                  for x, high, near in ((4.9, 1.0, 1.0), (5.25, 0.8, 0.86), (5.6, 0.2, 0.6))])
    # Its pole, tied down along its roof: there has been no wire for longer than it remembers.
    s.lathe("cast_iron", (1.9, 3.72, 1.08), (0, 1, 0), [(0.0, 0.14), (0.04, 0.12), (0.09, 0.05), (0.12, 0.05)], sides=10, stands=True)
    s.rod("worn_steel", [(1.9, 3.85, 1.08), (-0.5, 3.86, 1.08), (-4.35, 3.83, 1.08)], [0.03, 0.022, 0.014], sides=6)
    s.lathe("brass", (-4.4, 3.83, 1.06), (0, 0, 1), [(0.0, 0.055), (0.01, 0.055), (0.02, 0.04), (0.03, 0.055), (0.04, 0.055)], sides=12)
    s.box("cast_iron", (-4.0, 3.79, 1.08), (0.04, 0.12, 0.12), 0.004)


def emblem(s, at, radius, right=(1.0, 0.0, 0.0)):
    """The state's: a star in a cogwheel, between two ears of wheat, most of its gold gone."""
    x, up = Vector(right), Vector((0.0, 1.0, 0.0))
    out = x.cross(up)
    place = lambda u, v, w=0.0: tuple(Vector(at) + x * u + up * v + out * w)
    teeth = []
    for k in range(14):
        for share, reach in ((0.0, 0.62), (0.12, 0.74), (0.42, 0.74), (0.54, 0.62)):
            turn = math.tau * (k + share) / 14
            teeth.append((radius * reach * math.cos(turn), radius * reach * math.sin(turn)))
    s.relief("gilt", at, teeth, 0.03, right)
    s.lathe("enamel_red", place(0, 0, 0.028), tuple(out), [(0.0, radius * 0.5), (0.012, radius * 0.48)], sides=18, stands=True)
    star = [(radius * r * math.cos(math.pi / 2 + math.pi * k / 5), radius * r * math.sin(math.pi / 2 + math.pi * k / 5))
            for k, r in enumerate((0.44, 0.17) * 5)]
    s.relief("gilt", place(0, 0, 0.036), star, 0.022, right)
    for side in (-1, 1):
        stalk = [place(side * radius * 0.95 * math.sin(a), -radius * 0.95 * math.cos(a), 0.015) for a in (0.1, 0.5, 0.9, 1.3, 1.7, 2.1, 2.4)]
        s.rod("gilt", stalk, radius * 0.03, sides=4)
        for k in range(7):
            a = 0.75 + 0.25 * k
            for reach, lean in ((0.88, 0.3), (1.03, -0.3)):
                # An ear has lost some of its grains.
                if (k, side) in ((2, -1), (5, 1)) and lean < 0:
                    continue
                long = x * side * math.cos(a + lean) + up * math.sin(a + lean)
                s.relief("gilt", place(side * radius * reach * math.sin(a), -radius * reach * math.cos(a), 0.006),
                         [(-radius * 0.12, 0.0), (0.0, -radius * 0.05), (radius * 0.12, 0.0), (0.0, radius * 0.05)], 0.024,
                         tuple(long), tuple(out.cross(long)))


def front(s):
    """What faces the platform: three windows in their frames, over its panels."""
    for x, wide in PILLARS:
        half = wide / 2
        box(s, "enamel_cream", (x - half, 1.1, 1.2), (x + half, ROOF, 1.34), 0.0)
        framed(s, (x - half + 0.02, 1.14), (x + half - 0.02, 1.62), 1.42)
        box(s, "rosewood", (x - half, 1.1, 1.3), (x + half, 1.64, 1.42), 0.0)
        box(s, "rosewood", (x - half - 0.01, 1.64, 1.3), (x + half + 0.01, 1.71, 1.5), 0.012)
        if wide < 0.4:
            box(s, "enamel_cream", (x - half, 1.71, 1.34), (x + half, ROOF, 1.42), 0.0)
            s.rod("brass", [(x, 1.95, 1.42), (x, 1.98, 1.49), (x, 3.05, 1.49), (x, 3.08, 1.42)], 0.014, sides=6)
            continue
        # The niche of whoever rings its bell, its bracket, and over it a panel of its own.
        for e in (-1, 1):
            box(s, "enamel_cream", (x + e * half, 1.71, 1.34), (x + e * (half - 0.05), 2.42, 1.42), 0.0)
            corner(s, "enamel_cream", (x + e * (half - 0.05), 2.42, 1.34), 0.2, -e, 0.08)
        box(s, "rosewood", (x - half + 0.05, 1.71, 1.335), (x + half - 0.05, 2.42, 1.345), 0.0)
        box(s, "enamel_cream", (x - half, 2.42, 1.34), (x + half, ROOF, 1.42), 0.0)
        s.lathe("brass", (x, 1.755, 1.42), (0, 1, 0), [(0.0, 0.05), (0.03, 0.12), (0.045, 0.12)], sides=12)
        arch = [(0.15 * math.cos(a * math.pi / 8), 0.62 + 0.15 * math.sin(a * math.pi / 8)) for a in range(9)]
        s.relief("gilt", (x, 2.56, 1.42), [(0.15, 0.0), *arch, (-0.15, 0.0)], 0.004)
        s.relief("enamel_green", (x, 2.56, 1.42), [(0.138, 0.012), *((u * 0.92, 0.62 + (v - 0.62) * 0.92) for u, v in arch), (-0.138, 0.012)], 0.008)
    # Each window in its frame, its corners round, over what is under it; the fascia over them all.
    box(s, "enamel_cream", (-LENGTH, TOP + 0.05, 1.3), (LENGTH, ROOF, 1.425), 0.0)
    for y in (3.475, 3.555):
        box(s, "gilt", (-LENGTH, y, 1.425), (LENGTH, y + 0.01, 1.429), 0.0)
    for middle, sill in SILLS.items():
        for e in (-1, 1):
            x = middle + e * WIDE / 2
            box(s, "rosewood", (x - e * 0.045, sill, 1.3), (x + e * 0.01, TOP, 1.445), 0.008)
            corner(s, "rosewood", (x - e * 0.045, TOP - 0.02, 1.36), 0.24, -e)
        box(s, "rosewood", (middle - WIDE / 2, TOP - 0.02, 1.3), (middle + WIDE / 2, TOP + 0.05, 1.46), 0.012)
        if middle != BAY:
            box(s, "rosewood", (middle - WIDE / 2, sill - 0.05, 1.2), (middle + WIDE / 2, sill, 1.5), 0.012)
            s.box("glass_clear", (middle, (sill + TOP) / 2, GLASS), (WIDE, TOP - sill, 0.008), 0.0)
    board(s, (0.0, 3.77, 1.42), 1.9)
    counter(s)
    cylinder(s)
    box(s, "worn_steel", (BAY - WIDE / 2, FLOOR, 1.3), (BAY + WIDE / 2, SILLS[BAY], 1.5), 0.01)


def counter(s):
    """Under the merchant's window: the mouth it gives through, in its panels."""
    half, foot, top, back = TRAY
    box(s, "rosewood", (-1.3, FLOOR, 1.4), (-half, 2.15, 1.44), 0.0)
    box(s, "rosewood", (half, FLOOR, 1.4), (1.3, 2.15, 1.44), 0.0)
    box(s, "rosewood", (-half, FLOOR, 1.4), (half, foot, 1.44), 0.0)
    for e in (-1, 1):
        framed(s, (e * 1.24, 1.14), (e * (half + 0.08), 2.1), 1.44)
    framed(s, (-half + 0.02, 1.14), (half - 0.02, foot - 0.08), 1.44)
    emblem(s, (0.0, 1.38, 1.455), 0.2)
    for y0, y1 in ((foot - 0.05, foot), (top, top + 0.045)):
        box(s, "rosewood", (-half - 0.05, y0, 1.4), (half + 0.05, y1, 1.51), 0.012)
    for e in (-1, 1):
        box(s, "rosewood", (e * half, foot - 0.02, 1.4), (e * (half + 0.045), top + 0.02, 1.506), 0.012)
        box(s, "rosewood", (e * half, foot, back), (e * (half + 0.02), top, 1.42), 0.0)
    box(s, "brass", (-half, foot - 0.03, back), (half, foot, 1.42), 0.0)
    box(s, "rosewood", (-half, top, back), (half, top + 0.03, 1.42), 0.0)
    # The strips of leather at the back of it, which what is sold comes through.
    for k in range(9):
        x = -half + 0.07 + 0.1325 * k
        s.box("leather", (x, (foot + top) / 2, back + 0.03 + 0.012 * (k % 2)), (0.13, top - foot, 0.008), 0.0)
    # The counter over it, and the lamps along its edge, behind a rail: they light its face alone.
    box(s, "rosewood", (-1.3, 2.13, 0.62), (1.3, 2.2, 1.3), 0.01)
    box(s, "rosewood", (-1.3, 1.1, 0.58), (1.3, 2.13, 0.64), 0.0)
    # The trap what is sold goes down by.
    for a, b in (((-0.56, 0.7), (0.56, 0.73)), ((-0.56, 1.1), (0.56, 1.13)), ((-0.59, 0.7), (-0.56, 1.13)), ((0.56, 0.7), (0.59, 1.13))):
        box(s, "brass", (a[0], 2.195, a[1]), (b[0], 2.21, b[1]), 0.0)
    box(s, "soot", (-0.56, 2.2, 0.73), (0.56, 2.203, 1.1), 0.0)
    box(s, "brass", (-1.05, 2.2, 1.21), (1.05, 2.262, 1.225), 0.004)
    for k in range(5):
        x = -0.84 + 0.42 * k
        s.lathe("bulb", (x, 2.225, 1.175), (0, 1, 0), [(-0.02, 0.014), (0.012, 0.022), (0.03, 0.012)], sides=8)


def cylinder(s):
    """Under the cabinet's window: the slot the organ's pinned barrel turns in."""
    x0, x1, y0, y1 = CABINET - WIDE / 2, CABINET + WIDE / 2, FLOOR, SILLS[CABINET] - 0.05
    box(s, "rosewood", (x0, y0, 1.3), (x1, 1.2, 1.46), 0.0)
    box(s, "rosewood", (x0, 1.5, 1.3), (x1, y1, 1.46), 0.0)
    for e in (-1, 1):
        box(s, "rosewood", (CABINET + e * 0.82, 1.2, 1.3), (CABINET + e * WIDE / 2, 1.5, 1.44), 0.0)
        framed(s, (CABINET + e * 0.88, 1.16), (CABINET + e * 1.27, 1.53), 1.455)
    box(s, "soot", (CABINET - 0.82, 1.18, 1.18), (CABINET + 0.82, 1.52, 1.2), 0.0)
    for y in (1.19, 1.51):
        box(s, "brass", (CABINET - 0.85, y - 0.012, 1.4), (CABINET + 0.85, y + 0.012, 1.48), 0.006)


def booth(s):
    """Where the merchant is: a clerk's office, the state's arms behind its head, a curtain drawn each side."""
    dice = random.Random("papers")
    box(s, "rosewood", (-1.3, 1.95, -0.34), (1.3, ROOF, -0.3), 0.0)
    for k in range(14):
        x = -1.235 + 0.19 * k
        s.box("rosewood", (x, 2.75, -0.298), (0.02, 1.6, 0.012), 0.0)
    emblem(s, (0.0, 3.0, -0.29), 0.42)
    for e in (-1, 1):
        box(s, "rosewood", (e * 1.3, 1.1, -1.38), (e * 1.4, ROOF, 0.2), 0.0)
        s.lathe("rosewood", (e * 1.35, 2.2, 0.24), (0, 1, 0), [(0.0, 0.07), (0.04, 0.045), (0.2, 0.045), (0.24, 0.06), (0.28, 0.04), (1.3, 0.036), (1.4, 0.07)], sides=8)
        for k in range(3):
            x, tied = e * (1.22 - 0.075 * k), e * (1.24 - 0.03 * k)
            s.rod("fabric_green", [(x, 3.4, 1.08), (x, 3.05, 1.08), (tied, 2.62, 1.1), (x, 2.3, 1.09), (x, 2.2, 1.09)],
                  [0.05, 0.05, 0.03, 0.045, 0.05], sides=6)
        s.lathe("leather", (e * 1.21, 2.6, 1.1), (1, 0, 0), [(-0.07, 0.036), (0.07, 0.036)], sides=8)
        # Its papers, rolled up in their holes, fewer than there were.
        x0, x1, y0, y1 = 0.52, 1.18, 2.3, 3.2
        box(s, "soot", (e * x0, y0, -0.29), (e * x1, y1, -0.285), 0.0)
        for k in range(4):
            x = x0 + (x1 - x0) * k / 3
            s.box("rosewood", (e * x, (y0 + y1) / 2, -0.23), (0.02, y1 - y0, 0.13), 0.0)
        for k in range(5):
            y = y0 + (y1 - y0) * k / 4
            s.box("rosewood", (e * (x0 + x1) / 2, y, -0.23), (x1 - x0 + 0.02, 0.02, 0.13), 0.0)
        for column in range(3):
            for row in range(4):
                for roll in range(dice.randrange(4)):
                    x = x0 + (x1 - x0) * column / 3 + 0.055 + 0.05 * roll
                    y = y0 + (y1 - y0) * row / 4 + 0.034
                    s.lathe("paper", (e * x, y, -0.27), (0, dice.uniform(0.0, 0.12), 1), [(0.0, 0.021), (dice.uniform(0.1, 0.16), 0.021)], sides=6, stands=True)
    s.rod("brass", [(-1.28, 3.38, 1.08), (1.28, 3.38, 1.08)], 0.012, sides=5)


def cabinet(s):
    """The shelves of what it sells, drawers up their steps, and what isn't for sale over them."""
    x0, x1 = 1.4, LENGTH - 0.12
    box(s, "rosewood", (x0, 1.1, 0.05), (x1, ROOF, 0.11), 0.0)
    (top, _), (middle, _), (low, _) = SHELVES
    for y, z0, z1, foot in ((low, 0.76, 1.22, 1.1), (middle, 0.5, 0.92, low), (top, 0.1, 0.66, middle)):
        box(s, "rosewood", (x0, y - 0.04, z0), (x1, y, z1), 0.0)
        box(s, "brass", (x0, y - 0.045, z1 - 0.004), (x1, y + 0.004, z1 + 0.012), 0.004)
        box(s, "rosewood", (x0, foot, z1 - 0.1), (x1, y - 0.04, z1 - 0.06), 0.0)
        if foot > 1.2:
            for k in range(6):
                x = x0 + 0.29 + 0.53 * k
                box(s, "wood_dark", (x - 0.24, foot + 0.06, z1 - 0.07), (x + 0.24, y - 0.09, z1 - 0.045), 0.008)
                s.ball("brass", (x, (foot + y) / 2, z1 - 0.03), (0.02, 0.02, 0.02), 6, 4)
                box(s, "enamel_cream", (x - 0.06, y - 0.16, z1 - 0.046), (x + 0.06, y - 0.115, z1 - 0.04), 0.0)
    # What is framed on the back wall: small cogs, pinned as moths are.
    for x in (2.2, 4.1):
        box(s, "enamel_cream", (x - 0.24, 2.98, 0.11), (x + 0.24, 3.34, 0.12), 0.0)
        for a, b in (((x - 0.27, 2.95), (x + 0.27, 2.99)), ((x - 0.27, 3.33), (x + 0.27, 3.37)),
                     ((x - 0.27, 2.95), (x - 0.23, 3.37)), ((x + 0.23, 2.95), (x + 0.27, 3.37))):
            box(s, "brass", (*a, 0.11), (*b, 0.15), 0.008)
        for k in range(5):
            cog(s, "brass" if k % 2 else "worn_steel", (x - 0.13 + 0.13 * (k % 3), 3.08 + 0.16 * (k // 3), 0.125), 0.05 - 0.007 * (k % 2), 6, 0.012)
    # A clock, whose pendulum is its own.
    s.lathe("rosewood", (3.1, 3.2, 0.11), (0, 0, 1), [(0.0, 0.21), (0.06, 0.2), (0.07, 0.17)], sides=18, stands=True)
    s.lathe("enamel_cream", (3.1, 3.2, 0.175), (0, 0, 1), [(0.0, 0.17), (0.004, 0.17)], sides=18, stands=True)
    for k in range(12):
        turn = math.tau * k / 12
        s.box("lacquer", (3.1 + 0.14 * math.cos(turn), 3.2 + 0.14 * math.sin(turn), 0.181), (0.04, 0.014, 0.004), 0.0,
              along=(math.cos(turn), math.sin(turn), 0), up=(-math.sin(turn), math.cos(turn), 0))
    # Two jars: an eye that was somebody's, and a hand.
    for x in (2.69, 3.51):
        s.lathe("rosewood", (x, middle, 0.62), (0, 1, 0), [(0.0, 0.085), (0.02, 0.085), (0.028, 0.07)], sides=12, stands=True)
        s.lathe("glass_clear", (x, middle + 0.028, 0.62), (0, 1, 0), [(0.0, 0.068), (0.17, 0.068), (0.21, 0.045), (0.225, 0.0)], sides=12, stands=True)
        s.ball("brass", (x, middle + 0.265, 0.62), (0.014, 0.014, 0.014), 6, 4)
    s.rod("worn_steel", [(3.51, middle + 0.03, 0.62), (3.51, middle + 0.09, 0.62)], 0.014, sides=6)
    s.box("worn_steel", (3.51, middle + 0.115, 0.62), (0.05, 0.05, 0.022), 0.006)
    for k in range(4):
        x = 3.489 + 0.014 * k
        s.rod("worn_steel", [(x, middle + 0.135, 0.62), (x + 0.003 * (k - 1), middle + 0.17, 0.622), (x + 0.004 * (k - 1), middle + 0.19, 0.636)], 0.006, sides=4)
    shade(s, (CABINET, 3.4, 0.95))


def shade(s, at):
    """A bulb under its enamelled shade, from its ceiling at `at`."""
    x, y, z = at
    s.rod("cast_iron", [(x, ROOF, z), (x, y - 0.02, z)], 0.01, sides=5)
    s.lathe("enamel_green", (x, y, z), (0, -1, 0), [(0.0, 0.02), (0.03, 0.03), (0.075, 0.13), (0.085, 0.13), (0.045, 0.03)], sides=14, ends=False)
    s.lathe("bulb", (x, y - 0.05, z), (0, -1, 0), [(0.0, 0.018), (0.04, 0.034), (0.07, 0.022), (0.078, 0.0)], sides=10, stands=True)


def cog(s, mat, at, radius, teeth, thick, right=(1.0, 0.0, 0.0), hole=True):
    """A small wheel, flat on a wall."""
    outline = []
    for k in range(teeth):
        for share, reach in ((0.0, 0.8), (0.15, 1.0), (0.4, 1.0), (0.55, 0.8)):
            turn = math.tau * (k + share) / teeth
            outline.append((radius * reach * math.cos(turn), radius * reach * math.sin(turn)))
    s.relief(mat, at, outline, thick, right)
    if hole:
        out = tuple(Vector(right).cross(Vector((0, 1, 0))))
        s.lathe("soot", tuple(Vector(at) + Vector(out) * thick), out, [(0.0, radius * 0.22), (0.001, radius * 0.22)], sides=6, stands=True)


def bay(s):
    """The freight: its rails to the edge, and behind it all that years on the line gather."""
    x0, x1 = -LENGTH + 0.12, -1.4
    box(s, "planks", (x0, FLOOR, -1.38), (x1, FLOOR + 0.03, 1.3), 0.0)
    for foot in (-3.85, -2.6):
        for dx in (-0.3, 0.3):
            box(s, "worn_steel", (foot + dx - 0.02, FLOOR + 0.03, -0.6), (foot + dx + 0.02, FLOOR + 0.058, 1.5), 0.004)
    box(s, "rosewood", (x0, 1.13, -0.98), (x1, ROOF, -0.94), 0.0)
    for y in (1.9, 2.6):
        box(s, "rosewood", (x0, y - 0.04, -0.94), (x1, y, -0.5), 0.0)
        box(s, "brass", (x0, y - 0.045, -0.505), (x1, y + 0.004, -0.49), 0.004)
    # Boxes, tins and books on its shelves.
    dice = random.Random("wares")
    for y, spans in ((1.9, ((-4.55, -3.1),)), (2.6, ((-3.5, -3.05), (-1.95, -1.45)))):
        for left, right in spans:
            x = left
            while x < right - 0.1:
                wide, high = dice.uniform(0.08, 0.24), dice.uniform(0.14, 0.42)
                mat = dice.choice(("boards_new", "enamel_red", "enamel_green", "wood_dark", "enamel_cream", "leather"))
                if dice.random() < 0.35:
                    s.lathe(mat, (x + wide / 2, y, -0.72), (0, 1, 0), [(0.0, wide / 2), (high, wide / 2), (high + 0.01, wide / 2.3)], sides=10, stands=True)
                else:
                    s.box(mat, (x + wide / 2, y + high / 2, -0.72 + dice.uniform(-0.03, 0.03)), (wide, high, dice.uniform(0.18, 0.3)), 0.008)
                x += wide + dice.uniform(0.01, 0.05)
    # The horn everything it says and plays comes out of.
    s.lathe("brass", (-2.62, 2.3, -0.6), (0.12, 0.1, 1), [(0.0, 0.03), (0.2, 0.04), (0.4, 0.08), (0.52, 0.15), (0.6, 0.27), (0.61, 0.28), (0.58, 0.25), (0.42, 0.09), (0.2, 0.03)], sides=14)
    box(s, "rosewood", (-2.8, 1.9, -0.9), (-2.44, 2.2, -0.55), 0.012)
    # The cage of its bird, hung from the ceiling.
    x, y, z = CAGE
    s.rod("brass", [(x, ROOF, z), (x, y + 0.42, z)], 0.006, sides=4)
    s.lathe("brass", (x, y, z), (0, 1, 0), [(0.0, 0.15), (0.03, 0.15), (0.03, 0.14)], sides=14)
    for k in range(12):
        turn = math.tau * k / 12
        c, d = math.cos(turn), math.sin(turn)
        s.rod("brass", [(x + 0.14 * c, y + 0.02, z + 0.14 * d), (x + 0.14 * c, y + 0.24, z + 0.14 * d), (x + 0.1 * c, y + 0.34, z + 0.1 * d), (x, y + 0.42, z)], 0.0045, sides=3)
    s.rod("rosewood", [(x - 0.13, y + 0.11, z), (x + 0.13, y + 0.11, z)], 0.007, sides=5)
    door(s, x0, 1)
    shade(s, (BAY, 3.4, 0.6))


def merchant():
    c = Merchant()
    walls(c)
    c.lamp((BAY, 3.3, 0.6), 90000, 4.5, kind="Bulb")
    # From its counter: a face lit from under.
    c.lamp((BOOTH, 2.28, 1.13), 60000, 4.0, kind="Bulb")
    c.lamp((CABINET, 3.3, 0.95), 90000, 4.5, kind="Bulb")
    # Under its counter, over what it hands over.
    c.lamp((BOOTH, 2.08, 1.2), 26000, 1.6, kind="Bulb")
    # Its headlamps, the last two: what is seen first of it, down a tunnel.
    for e in (-1, 1):
        c.lamp((e * (END + 0.3), 1.47, 0.0), 260000, 13.0, kind="Bulb")
    c.couplers = [(-COUPLER, 0.8, 0.0), (COUPLER, 0.8, 0.0)]
    for draw in (underneath, shell, front, booth, cabinet, bay):
        draw(c.s)
    for e in (-1, 1):
        end(c.s, e)
    return c


def shutter(name, wide, high):
    """Half a shutter, hung from the middle of its upper edge: slats in their frame, two of which fold."""

    def drawn():
        s = Part(f"train_merchant_shutter_{name}")
        half = wide / 2 - 0.01
        for y in (-0.035, -high + 0.035):
            s.box("rosewood", (0.0, y, 0.0), (2 * half, 0.065, 0.045), 0.01)
        for x in (-half + 0.035, 0.0, half - 0.035):
            s.box("rosewood", (x, -high / 2, 0.0), (0.07, high - 0.08, 0.042), 0.01)
        count = round((high - 0.14) / 0.075)
        for k in range(count):
            y = -0.07 - (high - 0.14) * (k + 0.5) / count
            for e in (-1, 1):
                s.box("grip", (e * half / 2, y, 0.0), (half - 0.09, 0.085, 0.012), 0.0, up=(0.0, 1.0, -0.5))
        for x in (-half * 0.7, half * 0.7):
            s.rod("cast_iron", [(x - 0.06, 0.0, 0.0), (x + 0.06, 0.0, 0.0)], 0.014, sides=6)
        return s

    return drawn


def panes():
    """The light behind its small panes and its doors' windows, which goes out with it."""
    s = Part("train_merchant_panes")
    for sz in (-1, 1):
        for k in range(16):
            x = -4.5 + 0.6 * k
            box(s, "curtain_lit", (x - 0.24, 3.82, sz * 0.764), (x + 0.24, 3.91, sz * 0.768), 0.0)
    for x, way in ((-LENGTH, -1), (LENGTH, 1), (0.12 - LENGTH, 1)):
        arch(s, "curtain_lit", x + way * 0.069, way, 0.255, 2.13, 2.83, 0.003)
    return s


def sash():
    """One of the three panes of the bay's window, from the middle of its foot."""
    s = Part("train_merchant_sash")
    high = (TOP - SILLS[BAY]) / 3
    for y in (0.02, high - 0.02):
        s.box("rosewood", (0.0, y, 0.0), (WIDE - 0.06, 0.04, 0.03), 0.008)
    for x in (-WIDE / 2 + 0.05, 0.0, WIDE / 2 - 0.05):
        s.box("rosewood", (x, high / 2, 0.0), (0.03, high, 0.026), 0.006)
    s.box("glass_clear", (0.0, high / 2, 0.0), (WIDE - 0.08, high - 0.04, 0.006), 0.0)
    return s


def trolley():
    """What brings the freight out, on its small wheels, from the middle of its top."""
    s = Part("train_merchant_trolley")
    s.box("boards", (0.0, -0.014, 0.0), (0.78, 0.028, 0.7), 0.004)
    for x in (-0.39, 0.39):
        s.box("brass", (x, -0.014, 0.0), (0.012, 0.034, 0.7), 0.002)
    return s


FIXTURES = {"train_merchant": merchant, "train_merchant_panes": panes, "train_merchant_sash": sash, "train_merchant_trolley": trolley,
            **{f"train_merchant_shutter_{name}": shutter(name, WIDE, (TOP - sill) / 2)
               for name, sill in (("bay", SILLS[BAY]), ("booth", SILLS[BOOTH]), ("shop", SILLS[CABINET]))}}
