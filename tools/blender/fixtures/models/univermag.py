"""The department store "Zarya", closed one New Year's Eve and never opened again: three floors of arcades round a
nave, under a glass vault, after Moscow's GUM.

The nave runs along x. The metro's stairs come up at its west end (a hole of the ground floor: the station is a
module the map places under it), looking down the whole of it: the fountain under the hole of the vault, the two
escalators, the New Year's tree against the great east window, and over it, on the top floor, the control booth. The
main breaker is by the stairs, on a pillar.
Going up crosses the nave on each floor: escalator A lands on the south gallery, escalator B leaves from the north
one. The back stair, in the south-east corner, has lost its first flights: down it is a drop, never a way up.

Shops face the nave (local +z, see `bay`), named by the letters over them. What burns there without the breaker is
a `Signal`, a `Lantern` or a `Flame`; tubes, bulbs and the letters' lamps (`Sodium`) wait for it.
"""

import math
import random

from arch import Opening, _frame, doorway, hang, railing, slab, stairs, wall, window, wall_frame
from kit import Fixture
from models import furniture as fur

# Half the building, half the nave, and where the shops' fronts are, along x and z.
LENGTH, WIDTH, NAVE, FRONT = 30.0, 15.0, 5.0, 7.8
# The floors, how thick they are, and where the vault springs from.
FLOORS = (0.15, 4.9, 9.65)
SLAB, SPRING = 0.35, 14.4
CEILING = FLOORS[1] - FLOORS[0] - SLAB
# The shops' party walls, and the nave's columns in line with them.
PARTY = (-30.0, -21.0, -9.0, 3.0, 15.0, 30.0)
COLUMNS = tuple(-27.0 + 6.0 * k for k in range(9))
# The metro's stairs come up through the ground floor.
STAIRS = (-27.05, -21.0, -2.0, 2.0)
# An escalator's steps, and where the two of them start and end along x.
STEPS, RUN = 24, 0.36
RIDE = STEPS * RUN
FOOT_A, FOOT_B = -4.1, 4.5
LANES = (3.32, 4.96)
# The sections of the vault, and what is gone of it, on the north side.
SECTION = 3.0
HOLE = (-15.0, -9.0)
ARC = 12
TREE = 14.0
# Where the main breaker's back is (the map's script says the same), on a pillar's side.
SWITCHBOARD = (-15.43, 5.3)


def bay(f, x, floor, side):
    """The frame of a shop: its front in the middle of its origin, facing +z, what it sells behind it (-z)."""
    return f.at(x, FLOORS[floor], side * FRONT, math.pi if side > 0 else 0.0)


# --- The building --------------------------------------------------------------------------------------------------


def floors(f):
    """The three floors, their holes, and the marble's pattern along the nave."""
    x0, x1 = -LENGTH, LENGTH
    slab(f, x0, x1, -WIDTH, WIDTH, FLOORS[0], 0.3, top="marble", bottom="concrete", sides="stone", holes=[STAIRS])
    # From the last tread, on the ground, up to the marble: a step here would be one too many for a body still on the
    # stairs, and a lip to whatever is wheeled down them.
    x, rise = -21.9, FLOORS[0]
    run = STAIRS[1] - x
    f.slope((x + run / 2.0, rise / 2.0 - 0.15, 0.0), (run, 0.3, 4.0), 0.0, rise)
    f.box("marble_dark", (x + run / 2.0, rise / 2.0 - 0.15, 0.0), (math.hypot(run, rise), 0.3, 4.0), hide=("bottom",),
          tilt=(0.0, math.atan2(rise, run)))
    f.box("brass", (x + run - 0.03, rise + 0.004, 0.0), (0.06, 0.012, 4.0), hide=("bottom",))
    # The first floor: the nave open but for a footbridge, and the landings of the escalators.
    slab(f, x0, x1, -WIDTH, WIDTH, FLOORS[1], SLAB, top="tile_floor", bottom="whitewash", sides="paint_cream",
         holes=[(-27.0, -18.0, -NAVE, NAVE), (-15.0, 21.0, -NAVE, NAVE), (24.0, 29.6, 10.3, 14.6)])
    slab(f, x0, x1, -WIDTH, WIDTH, FLOORS[2], SLAB, top="parquet", bottom="whitewash", sides="paint_cream",
         holes=[(-27.0, -10.0, -NAVE, NAVE), (-7.0, 21.0, -NAVE, NAVE), (24.0, 29.6, 10.3, 14.6)])
    a, b = FOOT_A + RIDE, FOOT_B - RIDE
    slab(f, a, a + 2.2, LANES[0] - 0.1, NAVE, FLOORS[1], SLAB, top="tile_floor", bottom="whitewash", sides="paint_cream")
    slab(f, FOOT_B, FOOT_B + 2.2, -NAVE, -LANES[0] + 0.1, FLOORS[1], SLAB, top="tile_floor", bottom="whitewash",
         sides="paint_cream")
    slab(f, -7.0, b, -NAVE, -LANES[0] + 0.1, FLOORS[2], SLAB, top="parquet", bottom="whitewash", sides="paint_cream")
    # The roof, either side of the vault, seen from under it alone.
    for z0, z1 in ((-WIDTH, -NAVE - 0.3), (NAVE + 0.3, WIDTH)):
        slab(f, x0, x1, z0, z1, SPRING + SLAB, SLAB, top="soot", bottom="whitewash", sides="paint_cream", hide=("top",))
    y = FLOORS[0]
    for side in (-1, 1):
        for z, w, mat in ((4.55, 0.5, "marble_dark"), (4.15, 0.08, "brass")):
            for p, q in ((-30.0, -27.2), (-20.9, 30.0)) if z < 2.2 else ((-30.0, 30.0),):
                f.box(mat, ((p + q) / 2.0, y + 0.004, side * z), (q - p, 0.008, w), hide=("bottom",))
    for k in range(17):
        x = -19.5 + k * 3.0
        if abs(x + 12.0) < 3.4 or abs(x - TREE) < 5.2:
            continue
        f.box("marble_dark", (x, y + 0.004, 0), (1.35, 0.008, 1.35), yaw=math.pi / 4, hide=("bottom",))
        f.box("marble_red", (x, y + 0.008, 0), (0.6, 0.008, 0.6), yaw=math.pi / 4, hide=("bottom",))
    for x in range(-30, 31, 3):
        for side in (-1, 1):
            f.box("marble_dark", (x, y + 0.004, side * 6.3), (0.1, 0.008, 2.9), hide=("bottom",))


def shell(f):
    """The outer walls, and the party walls between the shops on each floor."""
    for side in (-1, 1):
        f.block("brick", (0, SPRING / 2.0, side * WIDTH), (2 * LENGTH + 0.4, SPRING, 0.4),
                mats={"south" if side < 0 else "north": "paint_cream"}, hide=("top", "bottom"))
    for end in (-1, 1):
        for z0, z1 in ((-WIDTH, -NAVE - 0.2), (NAVE + 0.2, WIDTH)):
            f.block("brick", (end * LENGTH, SPRING / 2.0, (z0 + z1) / 2.0), (0.4, SPRING, z1 - z0),
                    mats={"east" if end < 0 else "west": "paint_cream"}, hide=("top", "bottom"))
    for y in FLOORS:
        for x in PARTY[1:-1]:
            for side in (-1, 1):
                f.block("paint_cream", (x, y + CEILING / 2.0, side * (FRONT + WIDTH - 0.2) / 2.0),
                        (0.2, CEILING, WIDTH - 0.2 - FRONT), hide=("top", "bottom"))


def column(f, y, height):
    """A pillar of the nave, square, on its base, under its capital and a gilt band."""
    f.box("marble_dark", (0, y + 0.18, 0), (0.62, 0.36, 0.62), hide=("bottom",))
    f.box("marble", (0, y + height / 2.0, 0), (0.46, height, 0.46), hide=("bottom", "top"))
    f.box("gilt", (0, y + height - 1.62, 0), (0.52, 0.07, 0.52))
    f.box("whitewash", (0, y + height - 1.48, 0), (0.6, 0.2, 0.6), hide=("top",))


def arch(f, span, spring, rise, top, depth, lights):
    """The arch between two pillars, up to the floor over it, its edge gilt, a string of bulbs along it."""
    n = 10
    curve = [(-span / 2.0 + span * k / n, spring + rise * math.sin(math.pi * k / n) ** 0.7) for k in range(n + 1)]
    for sign in (-1, 1):
        z = sign * depth / 2.0
        for (xa, ya), (xb, yb) in zip(curve, curve[1:]):
            quad = [(xa, ya, z), (xb, yb, z), (xb, top, z), (xa, top, z)]
            f.polygon("whitewash", quad if sign > 0 else quad[::-1])
            edge = [(xa, ya, z * 1.12), (xb, yb, z * 1.12), (xb, yb + 0.1, z * 1.12), (xa, ya + 0.1, z * 1.12)]
            f.polygon("gilt", edge if sign > 0 else edge[::-1])
    for (xa, ya), (xb, yb) in zip(curve, curve[1:]):
        d = depth / 2.0 * 1.12
        f.polygon("whitewash", [(xa, ya, -d), (xb, yb, -d), (xb, yb, d), (xa, ya, d)])
    if lights:
        for k in range(1, 20):
            t = k / 20.0
            x, y = -span / 2.0 + span * t, spring + rise * math.sin(math.pi * t) ** 0.7
            f.box("bulb", (x, y + 0.2, lights * (depth / 2.0 + 0.05)), (0.07, 0.07, 0.07), hide=("bottom",))


def arcade(f):
    """The pillars and arches along the nave, floor by floor."""
    for floor, y in enumerate(FLOORS):
        top = CEILING if floor < 2 else SPRING - FLOORS[2]
        for side in (-1, 1):
            for x in COLUMNS:
                with f.at(x, 0, side * (NAVE + 0.3)):
                    f.shape(column, y, top)
                    f.solid((0, y + top / 2.0, 0), (0.5, top, 0.5))
            for x in COLUMNS[:-1]:
                with f.at(x + 3.0, y, side * (NAVE + 0.3)):
                    f.shape(arch, 5.54, top - 1.4, 1.1, top, 0.34, -side)


def lattice(f, length):
    """A length of the galleries' balustrade: cast iron, a ring in each square, under a wooden rail."""
    f.box("cast_iron", (0, 0.09, 0), (length, 0.06, 0.07))
    f.box("cast_iron", (0, 0.86, 0), (length, 0.05, 0.05))
    f.box("rosewood", (0, 1.06, 0), (length, 0.08, 0.15))
    count = max(1, round(length / 0.95))
    step = length / count
    for k in range(count + 1):
        f.box("cast_iron", (-length / 2.0 + k * step, 0.56, 0), (0.045, 1.0, 0.045), hide=("top", "bottom"))
    for k in range(count):
        x = -length / 2.0 + (k + 0.5) * step
        for a, b in (((-1, 0.12), (1, 0.84)), ((-1, 0.84), (1, 0.12))):
            f.tube("cast_iron", (x + a[0] * step / 2.0, a[1], 0), (x + b[0] * step / 2.0, b[1], 0), 0.016, sides=3,
                   caps=False)
        ring = [(x + 0.17 * math.cos(i * math.tau / 6), 0.48 + 0.17 * math.sin(i * math.tau / 6)) for i in range(6)]
        for (xa, ya), (xb, yb) in zip(ring, ring[1:] + ring[:1]):
            f.tube("gilt", (xa, ya, 0), (xb, yb, 0), 0.022, sides=3, caps=False)


def balustrade(f, a, b, y):
    """The balustrade from `a` to `b` ((x, z) each), in lengths of about three metres."""
    length, yaw = wall_frame(a, b)
    if length < 0.3:
        return
    count = max(1, round(length / 3.0))
    with f.at(a[0], y, a[1], yaw):
        for k in range(count):
            with f.at((k + 0.5) * length / count):
                f.shape(lattice, length / count)
        f.solid((length / 2.0, 0.55, 0), (length, 1.1, 0.1))


def balustrades(f):
    """Round every hole of the galleries, but where the escalators land."""
    n = NAVE - 0.1
    a, b = FOOT_A + RIDE, FOOT_B - RIDE
    inner = LANES[0] - 0.02
    y = FLOORS[1]
    for x0, x1 in ((-27.0, -18.0), (-15.0, a), (a + 2.2, 21.0)):
        balustrade(f, (x0, n), (x1, n), y)
    for x0, x1 in ((-27.0, -18.0), (-15.0, FOOT_B), (FOOT_B + 2.2, 21.0)):
        balustrade(f, (x0, -n), (x1, -n), y)
    for x in (-27.0, -18.0, -15.0, 21.0):
        balustrade(f, (x, -n), (x, n), y)
    # The landings: a balustrade on the nave's side, and at the far end.
    balustrade(f, (a, inner), (a + 2.2, inner), y)
    balustrade(f, (a + 2.15, inner), (a + 2.15, n), y)
    balustrade(f, (FOOT_B, -inner), (FOOT_B + 2.2, -inner), y)
    balustrade(f, (FOOT_B + 2.15, -inner), (FOOT_B + 2.15, -n), y)
    y = FLOORS[2]
    for x0, x1 in ((-27.0, -10.0), (-7.0, 21.0)):
        balustrade(f, (x0, n), (x1, n), y)
    for x0, x1 in ((-27.0, -10.0), (b, 21.0)):
        balustrade(f, (x0, -n), (x1, -n), y)
    for x in (-27.0, -10.0, 21.0):
        balustrade(f, (x, -n), (x, n), y)
    balustrade(f, (-7.0, -inner), (-7.0, n), y)
    balustrade(f, (-7.0, -inner), (b, -inner), y)


def escalator_side(f, rise):
    """The side of an escalator, in its lane's frame: its skirt, its glazed panel's frame, its rubber rail."""
    foot, head = -0.9, RIDE + 0.9
    line = [(foot, 0.0), (0.0, 0.0), (RIDE, rise), (head, rise)]
    for (xa, ya), (xb, yb) in zip(line, line[1:]):
        for z, flip in ((0.05, False), (-0.05, True)):
            quad = [(xa, ya - 0.45, z), (xb, yb - 0.45, z), (xb, yb + 0.32, z), (xa, ya + 0.32, z)]
            f.polygon("metal_grey", quad[::-1] if flip else quad)
            pane = [(xa, ya + 0.32, z * 0.4), (xb, yb + 0.32, z * 0.4), (xb, yb + 0.92, z * 0.4), (xa, ya + 0.92, z * 0.4)]
            f.polygon("rosewood", pane[::-1] if flip else pane)
        f.tube("rubber", (xa, ya + 0.96, 0), (xb, yb + 0.96, 0), 0.05, sides=6)
        f.tube("brass", (xa, ya + 0.32, 0.055), (xb, yb + 0.32, 0.055), 0.018, sides=4)
        f.tube("brass", (xa, ya + 0.32, -0.055), (xb, yb + 0.32, -0.055), 0.018, sides=4)
    for x, y in ((foot, 0.0), (head, rise)):
        f.cylinder("rubber", (x, y + 0.02, 0), 0.08, 0.98, sides=6)


def escalator(f, x, y, z, yaw):
    """An escalator, stopped: going up along its local +x from (x, y, z), its foot in the middle of its lane."""
    rise = FLOORS[1] - FLOORS[0]
    width = LANES[1] - LANES[0]
    with f.at(x, y, z, yaw):
        step = width - 0.34
        for i in range(STEPS):
            top = (i + 1) * rise / STEPS
            f.box("corrugated", ((i + 0.5) * RUN, top - 0.14, 0), (RUN, 0.28, step), hide=("bottom", "west", "north", "south"),
                  mats={"west": "metal_dark"})
            f.box("metal_yellow", (i * RUN + 0.015, top - 0.012, 0), (0.03, 0.026, step), hide=("bottom",))
            f.box("metal_dark", (i * RUN + 0.02, top - 0.12, 0), (0.02, 0.2, step), hide=("bottom", "top", "east", "north", "south"))
        pitch = rise / RIDE
        lip = max(rise / STEPS / 2.0, pitch * 0.42 - 0.2)
        f.slope((RIDE / 2.0, rise / 2.0 + lip - 0.15, 0), (RIDE, 0.3, step), 0.0, rise)
        angle = math.atan2(rise, RIDE)
        f.box("metal_grey", (RIDE / 2.0, rise / 2.0 - 0.42, 0), (math.hypot(RIDE, rise), 0.05, width - 0.1), tilt=(0.0, angle))
        # A strip of light under the truss, over who walks below.
        f.box("tube", (RIDE / 2.0, rise / 2.0 - 0.46, 0), (math.hypot(RIDE, rise) * 0.8, 0.03, 0.1), tilt=(0.0, angle))
        for side in (-1, 1):
            with f.at(0, 0, side * (width / 2.0 - 0.08)):
                f.shape(escalator_side, rise)
            for k in range(8):
                low, high = rise * k / 8.0, rise * (k + 1) / 8.0
                f.solid((RIDE * (k + 0.5) / 8.0, (low + high) / 2.0 + 0.3, side * (width / 2.0 - 0.08)),
                        (RIDE / 8.0, high - low + 1.4, 0.12))
        for x0, y0 in ((-0.45, 0.012), (RIDE + 0.45, rise + 0.012)):
            f.box("metal_grey", (x0, y0, 0), (0.9, 0.024, step), hide=("bottom",))


def rib(f, inner, lights):
    """A rib of the vault, a half ellipse in its own plane, bulbs along it."""
    points = arc()
    for (za, ya), (zb, yb) in zip(points, points[1:]):
        f.tube("metal_green", (0, ya, za), (0, yb, zb), 0.1 if inner else 0.07, sides=4, caps=False)
    if lights:
        for k in range(1, 2 * ARC):
            angle = math.pi * k / (2 * ARC)
            z, y = -(NAVE + 0.15) * math.cos(angle), 4.85 * math.sin(angle)
            f.box("bulb", (0, y, z), (0.09, 0.09, 0.09))


def arc():
    """The vault's curve, from north to south, over its springing: (z, y)."""
    return [(-(NAVE + 0.3) * math.cos(math.pi * k / ARC), 5.0 * math.sin(math.pi * k / ARC)) for k in range(ARC + 1)]


def vault(f):
    """The glass vault: ribs, purlins, panes, some of them gone; what holds the snow and the sky out."""
    points = arc()
    count = round(2 * LENGTH / SECTION)
    y = SPRING + 0.1
    for k in range(count + 1):
        x = -LENGTH + k * SECTION
        with f.at(x, y, 0):
            f.shape(rib, k % 2 == 1, x not in (-12.0,))
    for j, (z, up) in enumerate(points):
        for x0, x1 in ((-LENGTH, HOLE[0]), (HOLE[1], LENGTH)) if j in (8, 9) else ((-LENGTH, LENGTH),):
            f.box("metal_green", ((x0 + x1) / 2.0, y + up, z), (x1 - x0, 0.07, 0.07))
    rng = random.Random(1979)
    for k in range(count):
        x = -LENGTH + k * SECTION
        gone = HOLE[0] - 0.1 < x < HOLE[1] - 0.1
        for j in range(ARC):
            if gone and 5 <= j <= 10:
                continue
            (za, ya), (zb, yb) = points[j], points[j + 1]
            # The snow lies where it can: low on the sides. The rest lets the moon in.
            snowed = j in (1, ARC - 2) or (j in (2, ARC - 3) and rng.random() < 0.55)
            quad = [(x, y + ya, za), (x, y + yb, zb), (x + SECTION, y + yb, zb), (x + SECTION, y + ya, za)]
            f.polygon("snow" if snowed else "glass_clear", quad[::-1])
    # What a body, the snow and the rain can't pass: nobody comes up there but by falling through it.
    for x0, x1, z0, z1 in ((-LENGTH, HOLE[0], -5.4, 5.4), (HOLE[1], LENGTH, -5.4, 5.4), (*HOLE, -5.4, -0.3), (*HOLE, 4.7, 5.4)):
        f.clip(((x0 + x1) / 2.0, y + 5.3, (z0 + z1) / 2.0), (x1 - x0, 0.3, z1 - z0))
    for side in (-1, 1):
        f.box("gilt", (0, y - 0.06, side * (NAVE + 0.16)), (2 * LENGTH, 0.14, 0.16))


def great_window(f, x, doors):
    """The end of the nave, all glass from the floor to the vault: posts, rails, a fan over them."""
    points = arc()
    y = SPRING + 0.1
    inward = -1.0 if x > 0 else 1.0
    for k in range(1, 7):
        z = -NAVE - 0.2 + k * (2 * NAVE + 0.4) / 7.0
        f.box("metal_green", (x, SPRING / 2.0, z), (0.2, SPRING, 0.12), hide=("bottom", "top"))
    for h in (2.75, 4.75, 7.1, 9.5, 12.0, SPRING):
        f.box("metal_green", (x, h, 0), (0.16, 0.12, 2 * NAVE + 0.4))
    quad = [(x, 0.15, -NAVE - 0.2), (x, 0.15, NAVE + 0.2), (x, SPRING, NAVE + 0.2), (x, SPRING, -NAVE - 0.2)]
    f.polygon("glass_clear", quad if inward < 0 else quad[::-1])
    for k in range(2, ARC - 1):
        z, up = points[k]
        f.tube("metal_green", (x, y, 0), (x, y + up, z), 0.05, sides=4, caps=False)
    fan = [(x, y + up, z) for z, up in points]
    f.polygon("glass_clear", fan if inward > 0 else fan[::-1])
    f.solid((x, SPRING / 2.0 + 2.5, 0), (0.3, SPRING + 5.0, 2 * NAVE + 0.4))
    if doors:
        for z in (-2.4, 0.0, 2.4):
            f.box("metal_dark", (x - 0.12, 1.45, z), (0.12, 2.6, 1.9), hide=("east",), mats={"west": "rosewood"})
            f.box("brass", (x - 0.24, 1.25, z), (0.06, 0.9, 0.05))
            for k in range(3):
                f.box("planks", (x - 0.22, 0.7 + 0.75 * k, z), (0.05, 0.2, 2.2), tilt=(0.12 * (k - 1) + 0.05, 0.0))


def rubble(f, rng, count, spread, size):
    """A heap of what came down: plaster, bricks, lengths of iron."""
    for k in range(count):
        angle, away = rng.uniform(0, math.tau), spread * math.sqrt(rng.random())
        s = size * rng.uniform(0.5, 1.2)
        x, z = away * math.cos(angle), away * math.sin(angle)
        y = max(0.0, (1.0 - away / spread)) * size * 1.6
        f.box(rng.choice(("concrete", "whitewash", "brick", "concrete_dark")), (x, y + s * 0.3, z),
              (s * 1.4, s * 0.7, s), yaw=rng.uniform(0, 3), tilt=(rng.uniform(-0.5, 0.5), rng.uniform(-0.5, 0.5)))


def back_stair(f):
    """The staff's stairs, from the first floor to the second; down to the ground they fell in: a drop onto the heap."""
    x = 22.0
    for floor, y in enumerate(FLOORS):
        door = Opening(1.0, 2.1, y, y + 2.2, True)
        wall(f, (x, 14.8), (x, FRONT), y, y + CEILING, 0.2, [Opening(4.4, 5.5, y, y + 2.2, True)] if floor else [],
             outer="paint_green", inner="paint_green")
        wall(f, (LENGTH, FRONT), (x, FRONT), y, y + CEILING, 0.25, [Opening(5.6, 6.9, y, y + 2.3, True)], outer="paint_cream",
             inner="paint_green", ends=True)
        f.box("metal_dark", (x + 1.75, y + 2.36, FRONT - 0.02), (1.5, 0.1, 0.4))
        # The way out, told as everywhere: letters over the door, lit by their own battery.
        with f.at(x + 1.75, y + 2.5, FRONT - 0.16, math.pi):
            f.box("lacquer", (0, 0.2, 0), (1.2, 0.36, 0.08))
            f.text("red_light", "ВЫХОД", (0, 0.1, 0.05), 0.26, depth=0.02)
            f.box("red_light", (0, 0.03, 0.05), (1.1, 0.03, 0.03))
        f.lamp((x + 1.75, y + 1.6, FRONT - 0.6), "Signal", 90_000.0, 4.5)
        f.lamp((x + 1.6, y + CEILING - 0.35, 9.2), "Tube", 90_000.0, 5.0)
        f.box("tube", (x + 1.6, y + CEILING - 0.1, 9.2), (1.0, 0.06, 0.08))
        del door
    rise = (FLOORS[2] - FLOORS[1]) / 24.0
    y = FLOORS[1]
    stairs(f, (24.0, y, 13.55), 0.0, 1.9, 12, mat="concrete", rise=rise, run=0.3)
    f.block("concrete", (28.6, y + 12 * rise - 0.15, 12.45), (2.0, 0.3, 4.3), mats={"bottom": "whitewash"})
    stairs(f, (27.6, y + 12 * rise, 11.35), math.pi, 1.9, 12, mat="concrete", rise=rise, run=0.3)
    railing(f, (24.1, 12.5), (27.6, 12.5), y, rise=12 * rise, bars=False)
    railing(f, (24.0, 10.35), (29.6, 10.35), y, solid=True)
    # Its first floor's edge, broken: the iron still hangs from it.
    with f.at(25.8, FLOORS[0], 12.6):
        f.shape(rubble, random.Random(7), 46, 2.0, 0.55)
        f.solid((0, 0.45, 0), (2.6, 0.9, 2.6))
    for k in range(5):
        f.tube("rust", (24.05, y - 0.2, 10.8 + 0.7 * k), (24.6 + 0.1 * k, y - 1.1 - 0.2 * (k % 3), 10.9 + 0.7 * k), 0.02, sides=4)


def booth(f):
    """The control booth, over the lobby, level with the tree's star: glass on three sides, the loudspeakers' amplifier
    on its back wall."""
    y = FLOORS[2]
    x0, x1, z = 24.6, 29.8, 3.0
    pane = Opening(0.3, 2 * z - 0.3, y + 1.0, y + 3.2)
    wall(f, (x0, -z), (x0, z), y, y + 3.6, 0.15, [pane], outer="rosewood", inner="rosewood", ends=True, top=True)
    window(f, (x0, -z), (x0, z), pane, 0.15, frame="brass", pane="glass_clear", sill=None, inner_sill="rosewood", mullions=3)
    side = Opening(0.4, x1 - x0 - 0.4, y + 1.0, y + 3.2)
    wall(f, (x0, z), (x1, z), y, y + 3.6, 0.15, [side], outer="rosewood", ends=True, top=True)
    window(f, (x0, z), (x1, z), side, 0.15, frame="brass", pane="glass_clear", sill=None, inner_sill=None, mullions=3)
    way = Opening(x1 - x0 - 1.7, x1 - x0 - 0.6, y, y + 2.2, True)
    wall(f, (x1, -z), (x0, -z), y, y + 3.6, 0.15, [way], outer="rosewood", ends=True, top=True)
    hang(f, (x1, -z), (x0, -z), way, "Glazed", frame="rosewood")
    slab(f, x0 - 0.2, x1, -z - 0.2, z + 0.2, y + 3.85, 0.25, top="lacquer", bottom="whitewash", sides="gilt")
    f.block("metal_grey", (x1 - 0.1, y + 1.8, 0), (0.1, 3.6, 2 * z))
    for cz in (-2.1, 0.0, 2.1):
        with f.at(x1 - 0.45, y, cz, -math.pi / 2):
            f.block("metal_grey", (0, 1.0, 0), (1.1, 2.0, 0.5))
            for k in range(3):
                f.box("metal_dark", (0, 0.5 + 0.55 * k, 0.26), (0.9, 0.4, 0.02))
                f.box("gilt", (-0.25 + 0.25 * k, 1.6, 0.28), (0.1, 0.1, 0.02))
    # The desk at the window: a microphone, the tape recorder whose music the store played.
    with f.at(x0 + 0.55, y, 0, math.pi / 2):
        f.block("rosewood", (0, 0.4, 0), (4.4, 0.8, 0.75))
        f.box("lacquer", (0, 0.86, -0.1), (4.2, 0.14, 0.5), tilt=(0.25, 0))
        for k in range(14):
            f.box("gilt" if k % 3 else "metal_red", (-1.9 + 0.29 * k, 0.95, 0.0), (0.06, 0.06, 0.06))
        f.box("paint_cream", (-1.5, 1.05, -0.12), (0.7, 0.3, 0.45))
        for sx in (-1, 1):
            f.cylinder("metal_dark", (-1.5 + sx * 0.17, 1.2, -0.12), 0.14, 0.03, sides=10)
        f.tube("metal_grey", (0.4, 0.9, 0.1), (0.4, 1.25, 0.0), 0.012, sides=5)
        f.box("metal_dark", (0.4, 1.28, -0.02), (0.07, 0.07, 0.14))
    fur.chair(f, x0 + 1.4, 0.6, -math.pi / 2)
    f.lamp((27.2, y + 3.1, 0.0), "Bulb", 130_000.0, 6.0)
    f.box("bulb", (27.2, y + 3.5, 0.0), (0.2, 0.12, 0.2))


def switchboard(f):
    """What the main breaker hangs on (a prop of the map), on the first pillar who comes up from the metro sees ahead of
    them: a steel panel, its conduits up to the ceiling, and the red lamp that has waited for someone since that night."""
    x, high = SWITCHBOARD[0], 2.3
    with f.at(x, FLOORS[0], SWITCHBOARD[1], -math.pi / 2):
        f.block("metal_grey", (0, high / 2.0, -0.09), (1.16, high, 0.18), hide=("bottom",))
        for side in (-1, 1):
            f.box("metal_dark", (side * 0.55, high / 2.0, 0.01), (0.06, high, 0.03))
            f.tube("metal_dark", (side * 0.36, high, -0.09), (side * 0.36, CEILING, -0.09), 0.035, sides=6)
        f.box("metal_dark", (0, high + 0.05, -0.02), (0.34, 0.1, 0.24))
        f.box("red_light", (0, high + 0.2, 0.0), (0.2, 0.2, 0.14))
        f.lamp((0, high + 0.2, 0.55), "Signal", 330_000.0, 8.0)


# --- What hangs and stands in the nave --------------------------------------------------------------------------------


def chandelier(f, drop, radius, globes):
    """A ring of globes on its chains, brass and opal, hanging `drop` under the vault."""
    for k in range(4):
        angle = k * math.tau / 4 + 0.4
        f.tube("brass", (0, drop, 0), (radius * math.cos(angle), 0, radius * math.sin(angle)), 0.02, sides=4, caps=False)
    for up, r in ((0.0, radius), (0.45, radius * 0.55)):
        ring = [(r * math.cos(i * math.tau / 16), r * math.sin(i * math.tau / 16)) for i in range(16)]
        for (xa, za), (xb, zb) in zip(ring, ring[1:] + ring[:1]):
            f.tube("brass", (xa, up, za), (xb, up, zb), 0.05, sides=4, caps=False)
    for k in range(globes):
        angle = k * math.tau / globes
        x, z = radius * math.cos(angle), radius * math.sin(angle)
        f.cylinder("bulb", (x, -0.34, z), 0.13, 0.13, sides=6, top_radius=0.2, caps=(True, False))
        f.cylinder("bulb", (x, -0.21, z), 0.2, 0.15, sides=6, top_radius=0.1, caps=(False, True))
    f.cylinder("bulb", (0, 0.1, 0), 0.16, 0.22, sides=8, top_radius=0.32, caps=(True, False))
    f.cylinder("bulb", (0, 0.32, 0), 0.32, 0.2, sides=8, top_radius=0.12, caps=(False, True))


def chandeliers(f):
    for x in (-21.0, -4.5, 6.0, 24.0):
        with f.at(x, 13.4, 0):
            f.shape(chandelier, SPRING + 5.0 - 13.4, 1.5, 10)
            f.box("bulb", (0, -0.02, 0), (0.3, 0.22, 0.3), yaw=0.6)
            f.lamp((0, -1.0, 0), "Bulb", 900_000.0, 20.0)
            f.lamp((0, 1.0, 0), "Sodium", 420_000.0, 9.0)


def fountain(f):
    """The fountain under the hole of the vault: a dry basin of red marble, its bronze gone green, the snow of forty
    winters in it."""
    sides = 12
    f.cylinder("marble_dark", (0, 0, 0), 2.7, 0.14, sides=sides)
    f.cylinder("marble_red", (0, 0.14, 0), 2.35, 0.5, sides=sides, caps=(False, False))
    f.cylinder("marble_dark", (0, 0.62, 0), 2.5, 0.12, sides=sides)
    f.cylinder("marble_red", (0, 0.6, 0), 0.5, 1.0, sides=8, top_radius=0.28, caps=(False, False))
    f.cylinder("metal_green", (0, 1.55, 0), 0.3, 0.3, sides=10, top_radius=1.05, caps=(True, True))
    f.cylinder("metal_green", (0, 1.8, 0), 0.16, 0.9, sides=8, top_radius=0.1)
    f.cylinder("metal_green", (0, 2.6, 0), 0.12, 0.16, sides=8, top_radius=0.5, caps=(True, True))
    f.cylinder("gilt", (0, 2.74, 0), 0.07, 0.5, sides=6, top_radius=0.02)
    f.cylinder("snow", (0, 1.84, 0), 0.98, 0.14, sides=10, top_radius=0.3, start=0.1)
    f.cylinder("snow", (0, 2.75, 0), 0.46, 0.09, sides=8, top_radius=0.12)
    f.cylinder("snow", (0.1, 0.7, 0.0), 2.28, 0.34, sides=sides, top_radius=1.1, start=0.2)


def drift(f):
    """The snow fallen on the floor round the fountain, thin at its edge."""
    rng = random.Random(12)
    rings = []
    for r, y in ((0.0, 0.34), (1.6, 0.3), (2.9, 0.19), (4.1, 0.015)):
        rings.append([(r * rng.uniform(0.86, 1.14) * math.cos(i * math.tau / 14) * 1.05, y,
                       r * rng.uniform(0.86, 1.14) * math.sin(i * math.tau / 14)) for i in range(14)])
    points = [p for ring in rings for p in ring]
    faces = []
    for j in range(3):
        for i in range(14):
            k = (i + 1) % 14
            faces.append((14 * j + i, 14 * j + k, 14 * (j + 1) + k, 14 * (j + 1) + i))
    f.mesh("snow", points, faces)


def under_the_hole(f):
    with f.at(-12.0, FLOORS[0], 0):
        f.shape(drift)
        f.shape(fountain)
        for yaw in (0.0, math.pi / 4):
            f.solid((0, 0.37, 0), (4.6, 0.74, 1.95), yaw)
            f.solid((0, 0.37, 0), (1.95, 0.74, 4.6), yaw)
        f.solid((0, 1.5, 0), (0.9, 2.8, 0.9))
    # What is left hanging of the vault, and of the bridge's snow.
    for x, z, down in ((-13.6, 2.2, 1.6), (-11.2, 3.4, 2.3), (-10.1, 1.4, 0.9)):
        f.tube("rust", (x, SPRING + 4.4, z), (x + 0.3, SPRING + 4.4 - down, z - 0.4), 0.035, sides=4)
    f.box("snow", (-9.35, FLOORS[2] + 0.03, 2.2), (1.3, 0.06, 4.6), hide=("bottom",))


def tree(f):
    """The New Year's tree, eleven metres of it: boughs in tiers, garlands of coloured bulbs wound down it."""
    rng = random.Random(1980)
    height = 11.0
    f.cylinder("bark", (0, 0, 0), 0.24, height * 0.96, sides=6, top_radius=0.04, caps=(False, False))
    tiers = 11
    for k in range(tiers):
        t = k / tiers
        y = 0.7 + (height - 1.7) * t
        r = 3.25 * (1.0 - t) ** 0.9 + 0.28
        n = 13
        start = rng.uniform(0, 1)
        points = [(0, y + 1.75 - 0.5 * t, 0)]
        for i in range(2 * n):
            angle = start + i * math.pi / n
            out = r * (1.0 if i % 2 == 0 else 0.68) * rng.uniform(0.93, 1.07)
            points.append((out * math.cos(angle), y - (0.32 if i % 2 == 0 else 0.0) * r / 3.0, out * math.sin(angle)))
        faces = [(0, 1 + (i + 1) % (2 * n), 1 + i) for i in range(2 * n)]
        f.mesh("needles", points, faces)
        f.mesh("needles", points[1:], [tuple(range(2 * n))])
    colours = ("neon_gold", "neon_cyan", "neon_pink", "neon_green", "neon_gold", "neon_red")
    for strand in range(3):
        for k in range(64):
            t = k / 64.0
            angle = strand * math.tau / 3 + t * math.tau * 3.4
            r = 3.3 * (1.0 - t) ** 0.9 + 0.18
            y = 0.95 + (height - 1.5) * t + 0.12 * math.sin(k * 0.9)
            f.box(colours[(k + strand) % len(colours)], (r * math.cos(angle), y, r * math.sin(angle)), (0.1, 0.1, 0.1),
                  yaw=angle)
    for k in range(46):
        t = rng.random() ** 1.3 * 0.9
        angle = rng.uniform(0, math.tau)
        r = 3.2 * (1.0 - t) ** 0.9 + 0.12
        f.cylinder(rng.choice(("gilt", "enamel_red", "gilt", "porcelain")),
                   (r * math.cos(angle), 0.55 + (height - 1.7) * t, r * math.sin(angle)), 0.09, 0.2, sides=6)


def star(f):
    """The five points of the tree's star, a lamp's glass in a gilt edge, facing both ends of the nave."""
    n = 5
    for sign in (-1, 1):
        rim = []
        for i in range(2 * n):
            r = 0.72 if i % 2 == 0 else 0.3
            angle = math.pi / 2 + i * math.pi / n
            rim.append((0.0, r * math.sin(angle), r * math.cos(angle)))
        tip = (sign * 0.16, 0.0, 0.0)
        faces = [(0, 1 + i, 1 + (i + 1) % (2 * n)) for i in range(2 * n)]
        f.mesh("neon_gold", [tip] + rim, faces if sign < 0 else [face[::-1] for face in faces])
    f.cylinder("gilt", (0, -0.95, 0), 0.07, 0.6, sides=6)


def gift(f, w, h, d, paper, ribbon):
    f.box(paper, (0, h / 2.0, 0), (w, h, d), hide=("bottom",))
    f.box(ribbon, (0, h / 2.0, 0), (w * 0.16, h + 0.012, d + 0.012), hide=("bottom",))
    f.box(ribbon, (0, h / 2.0, 0), (w + 0.012, h + 0.012, d * 0.16), hide=("bottom",))


def stage(f):
    """The round stage of the tree, its gifts, and before it the plinth where the store's Grandfather Frost stood."""
    y = FLOORS[0]
    with f.at(TREE, y, 0):
        f.cylinder("marble_red", (0, 0, 0), 4.1, 0.34, sides=16, caps=(False, False))
        f.cylinder("fabric", (0, 0.34, 0), 4.1, 0.05, sides=16, caps=(False, True))
        f.cylinder("gilt", (0, 0.3, 0), 4.14, 0.08, sides=16)
        for yaw in (0.0, math.pi / 4):
            f.solid((0, 0.2, 0), (8.0, 0.4, 3.35), yaw)
            f.solid((0, 0.2, 0), (3.35, 0.4, 8.0), yaw)
        f.solid((0, 2.0, 0), (2.2, 4.0, 2.2))
        f.solid((0, 1.1, 0), (3.9, 1.6, 3.9), math.pi / 4)
        with f.at(0, 0.39, 0):
            f.shape(tree)
        with f.at(0, 11.95, 0):
            f.shape(star)
        rng = random.Random(31)
        wraps = [("enamel_red", "gilt"), ("enamel_green", "gilt"), ("enamel_cream", "enamel_red"), ("serge", "gilt")]
        for k in range(17):
            angle = 0.35 + k * math.tau / 17
            if abs(math.remainder(angle - math.pi, math.tau)) < 0.5:
                continue
            away = rng.uniform(3.1, 3.6)
            w, h, d = (rng.uniform(0.4, 0.85) for _ in range(3))
            with f.at(away * math.cos(angle), 0.39, away * math.sin(angle), rng.uniform(0, 3)):
                f.shape(gift, w, h, d, *wraps[k % 4])
                f.solid((0, h / 2.0, 0), (w, h, d))
        # Four projectors on the stage's edge, turned up on the boughs; the star's own light.
        for k in range(4):
            with f.at(0, 0.39, 0, math.pi / 4 + k * math.pi / 2):
                f.box("metal_dark", (3.75, 0.12, 0), (0.3, 0.24, 0.42))
                f.box(("neon_gold", "neon_pink", "neon_cyan", "neon_gold")[k], (3.72, 0.26, 0), (0.2, 0.05, 0.32))
                f.lamp((3.3, 1.35, 0), "Sodium", 420_000.0, 11.0)
        f.box("neon_gold", (-0.05, 11.95, 0), (0.2, 0.3, 0.3))
        f.lamp((-1.1, 11.75, 0), "Bulb", 420_000.0, 16.0)
    with f.at(TREE - 5.3, y, 0):
        f.block("marble_dark", (0, 0.25, 0), (1.7, 0.5, 1.7), hide=("bottom",))
        f.box("gilt", (0, 0.5, 0), (1.76, 0.05, 1.76))
        with f.at(-0.86, 0.13, 0, -math.pi / 2):
            f.box("gilt", (0, 0.13, 0), (1.35, 0.3, 0.02))
            f.text("lacquer", "С НОВЫМ ГОДОМ!", (0, 0.07, 0.012), 0.16, depth=0.004)
        # Candles at his feet: whoever hid here had their reasons to keep him company. They light his face from under.
        for k, (z, h) in enumerate(((-0.62, 0.16), (-0.48, 0.09), (0.44, 0.12), (0.6, 0.2), (0.7, 0.07))):
            x = -0.68 + 0.06 * (k % 2)
            f.cylinder("porcelain", (x, 0.525, z), 0.035, h, sides=6, caps=(False, True))
            f.box("flame", (x, 0.525 + h + 0.035, z), (0.025, 0.06, 0.025), solid=False)
        f.lamp((-0.8, 0.95, 0.0), "Flame", 95_000.0, 5.5)


def bench(f, x, z, yaw):
    """A bench of the nave: slats on marble feet."""
    with f.at(x, FLOORS[0], z, yaw):
        for side in (-1, 1):
            f.box("marble_dark", (side * 0.8, 0.2, 0), (0.16, 0.4, 0.5))
        for k in range(4):
            f.box("rosewood", (0, 0.43, -0.2 + 0.135 * k), (2.0, 0.05, 0.11))
        f.solid((0, 0.23, 0), (2.0, 0.46, 0.55))


def planter(f, x, z, y=FLOORS[0]):
    with f.at(x, y, z):
        f.block("marble_red", (0, 0.3, 0), (0.8, 0.6, 0.8))
        fur.ficus(f, 0, 0, 1.9)


def banner(f, x, y, words, colour):
    """A banner across the nave, hung for the feast."""
    f.box(colour, (x, y, 0), (0.03, 1.0, 7.6))
    for side in (-1, 1):
        f.tube("metal_dark", (x, y + 0.45, side * 3.8), (x, y + 0.7, side * (NAVE + 0.1)), 0.015, sides=4)
    with f.at(x - 0.02, y - 0.24, 0, -math.pi / 2):
        f.text("gilt", words, (0, 0, 0), 0.66, depth=0.01)
    with f.at(x + 0.02, y - 0.24, 0, math.pi / 2):
        f.text("gilt", words, (0, 0, 0), 0.66, depth=0.01)


def garlands(f):
    """Swags of tinsel and bulbs across the nave, from gallery to gallery."""
    colours = ("neon_gold", "neon_pink", "neon_gold", "neon_cyan")
    for number, (x, y) in enumerate(((-18.0, 9.2), (0.0, 13.6), (3.0, 13.6), (18.0, 13.6))):
        def swag(f, dip):
            n = 18
            points = [(0, -dip * math.sin(math.pi * k / n), -NAVE + 2 * NAVE * k / n) for k in range(n + 1)]
            for a, b in zip(points, points[1:]):
                f.tube("needles", a, b, 0.05, sides=4, caps=False)
            for k, (px, py, pz) in enumerate(points[1:-1]):
                f.box(colours[k % 4], (px, py - 0.09, pz), (0.11, 0.11, 0.11))
        with f.at(x, y, 0):
            f.shape(swag, 1.0 + 0.2 * (number % 2))


def clock(f):
    """The great clock over the metro's stairs, on the first footbridge: five to twelve, that night."""
    with f.at(-14.9, FLOORS[1] + 1.95, 0, math.pi / 2):
        f.cylinder("lacquer", (0, -0.05, 0), 0.01, 0.01, sides=4)
        ring = lambda r, z, mat: f.mesh(mat, [(r * math.cos(i * math.tau / 20), r * math.sin(i * math.tau / 20), z)
                                              for i in range(20)], [tuple(range(20))])
        ring(0.95, 0.06, "gilt")
        ring(0.84, 0.075, "porcelain")
        for k in range(12):
            angle = k * math.tau / 12
            f.box("lacquer", (0.7 * math.sin(angle), 0.7 * math.cos(angle), 0.08), (0.05, 0.05, 0.01))
        f.box("lacquer", (-0.155, 0.31, 0.085), (0.05, 0.66, 0.01), tilt=(0, 0.46))
        f.box("lacquer", (0.0, 0.2, 0.087), (0.07, 0.42, 0.01), tilt=(0, 0.03))
        f.box("gilt", (0, 0, -0.02), (0.2, 2.1, 0.12))


# --- The shops ------------------------------------------------------------------------------------------------------


def front(f, w, sign, neon, wide=2.0, glazed=True, hall="linoleum"):
    """A shop's front: its windows either side of the way in, its name in neon over it, its floor and its lamps."""
    t = 0.24
    height = CEILING
    a, b = (-w / 2.0, 0.0), (w / 2.0, 0.0)
    mid = w / 2.0
    ways = [Opening(mid - wide / 2.0, mid + wide / 2.0, 0.0, 2.9, True)]
    panes = []
    if glazed:
        for x0, x1 in ((0.45, mid - wide / 2.0 - 0.35), (mid + wide / 2.0 + 0.35, w - 0.45)):
            count = max(1, round((x1 - x0) / 2.6))
            for k in range(count):
                step = (x1 - x0) / count
                panes.append(Opening(x0 + k * step + 0.06, x0 + (k + 1) * step - 0.06, 0.45, 2.95))
    wall(f, a, b, 0.0, height, t, ways + panes, outer="marble_dark", inner="paint_cream", reveal="rosewood")
    for o in panes:
        window(f, a, b, o, t, frame="brass", pane="glass_clear", sill=None, inner_sill=None, mullions=0, transom=0.84)
    for x in (-wide / 2.0, wide / 2.0):
        f.box("brass", (x, 1.45, 0), (0.08, 2.9, t + 0.06))
    f.box("brass", (0, 2.94, 0), (wide + 0.16, 0.08, t + 0.06))
    f.box("lacquer", (0, 3.55, 0.17), (min(w - 1.2, 0.62 * len(sign) + 1.0), 0.86, 0.1))
    f.text(neon, sign, (0, 3.32, 0.25), 0.62, depth=0.05)
    f.box(neon, (0, 3.2, 0.25), (0.5 * len(sign), 0.03, 0.03))
    f.lamp((0, 2.0, 1.1), "Sodium", 150_000.0, 6.5)
    f.box(hall, (0, 0.006, -(WIDTH - FRONT) / 2.0), (w - 0.2, 0.012, WIDTH - FRONT - 0.3), hide=("bottom",))


def tubes(f, w, kind="Tube", count=None, intensity=170_000.0):
    """The shop's own lamps, in a row over its middle."""
    count = count or max(1, round(w / 6.5))
    for k in range(count):
        fur.tube_light(f, -w / 2.0 + (k + 0.5) * w / count, CEILING - 0.15, -3.2, 0.0, 1.6, intensity, 8.5)


def mannequin(f, coat, trousers, pose, hat):
    """A dummy in its Sunday best, no face to it: seen from a step away, and always from the corner of an eye."""
    skin = "porcelain"
    f.cylinder("metal_grey", (0, 0, 0), 0.24, 0.02, sides=10)
    for side in (-1, 1):
        f.tube(trousers, (side * 0.09, 0.06, 0), (side * 0.1, 0.52, 0.01), 0.06, sides=6)
        f.tube(trousers, (side * 0.1, 0.5, 0.01), (side * 0.09, 0.95, 0), 0.085, sides=6)
        f.box("lacquer", (side * 0.09, 0.05, 0.05), (0.09, 0.07, 0.24))
    f.cylinder(coat, (0, 0.86, 0), 0.21, 0.32, sides=8, top_radius=0.15)
    f.cylinder(coat, (0, 1.16, 0), 0.15, 0.3, sides=8, top_radius=0.2)
    f.cylinder(coat, (0, 1.45, 0), 0.2, 0.06, sides=8, top_radius=0.07)
    f.cylinder(skin, (0, 1.49, 0), 0.055, 0.1, sides=6)
    f.cylinder(skin, (0, 1.57, 0.01), 0.075, 0.12, sides=8, top_radius=0.105)
    f.cylinder(skin, (0, 1.69, 0.01), 0.105, 0.1, sides=8, top_radius=0.05)
    if hat:
        f.cylinder(hat, (0, 1.73, 0.01), 0.125, 0.11, sides=8, top_radius=0.1)
    arms = {
        "rest": (((0.24, 1.16, 0.02), (0.25, 0.86, 0.1)), ((-0.24, 1.16, 0.02), (-0.25, 0.86, 0.1))),
        "wave": (((0.3, 1.2, 0.08), (0.4, 1.5, 0.2)), ((-0.24, 1.16, 0.02), (-0.2, 0.92, 0.18))),
        "hip": (((0.36, 1.2, -0.04), (0.2, 1.0, 0.08)), ((-0.24, 1.16, 0.02), (-0.25, 0.86, 0.1))),
        "reach": (((0.25, 1.24, 0.2), (0.2, 1.3, 0.48)), ((-0.25, 1.24, 0.2), (-0.2, 1.22, 0.46))),
    }[pose]
    for (elbow, hand), side in zip(arms, (1, -1)):
        f.tube(coat, (side * 0.17, 1.42, 0), elbow, 0.06, sides=6)
        f.tube(coat, elbow, hand, 0.05, sides=6)
        reach = [h + 0.28 * (h - e) for h, e in zip(hand, elbow)]
        f.tube(skin, hand, reach, 0.036, sides=5)


COATS = (("serge", "lacquer", None), ("enamel_red", "serge", "fabric"), ("fabric_green", "wood_dark", None),
         ("fabric", "serge", "lacquer"), ("enamel_cream", "fabric", None))


def dummy(f, x, z, yaw, number, y=0.0):
    coat, trousers, hat = COATS[number % len(COATS)]
    with f.at(x, y, z, yaw):
        f.shape(mannequin, coat, trousers, ("rest", "wave", "hip", "reach")[number % 4], hat)
        f.solid((0, 0.9, 0), (0.4, 1.8, 0.4))


def coats(f, length, colours):
    """A rail of coats on its castors."""
    for side in (-1, 1):
        f.tube("metal_grey", (side * length / 2.0, 0.06, 0), (side * length / 2.0, 1.55, 0), 0.02, sides=5)
        f.box("metal_grey", (side * length / 2.0, 0.05, 0), (0.05, 0.05, 0.6))
    f.tube("metal_grey", (-length / 2.0, 1.55, 0), (length / 2.0, 1.55, 0), 0.02, sides=5)
    rng = random.Random(len(colours) * 7 + int(length * 10))
    n = int(length / 0.17)
    for k in range(n):
        if rng.random() < 0.16:
            continue
        x = -length / 2.0 + (k + 0.7) * length / (n + 0.6)
        drop = rng.uniform(0.75, 1.05)
        f.box(rng.choice(colours), (x, 1.47 - drop / 2.0, 0), (0.1, drop, 0.46), hide=("top",),
              tilt=(0.0, rng.uniform(-0.05, 0.05)))


def rack(f, x, z, yaw=0.0, length=1.9, colours=("serge", "fabric", "fabric_green", "wood_dark")):
    with f.at(x, 0, z, yaw):
        f.shape(coats, length, colours)
        f.solid((0, 0.8, 0), (length + 0.05, 1.6, 0.5))


def cabinet(f, length, goods, seed):
    """A glass counter: a wooden plinth, a lit case, what it sells in it."""
    rng = random.Random(seed)
    f.box("rosewood", (0, 0.22, 0), (length, 0.44, 0.7), hide=("bottom",))
    f.box("brass", (0, 0.45, 0), (length + 0.03, 0.04, 0.73))
    f.box("rosewood", (0, 0.98, -0.24), (length, 0.06, 0.25))
    f.box("brass", (0, 1.0, 0.33), (length, 0.035, 0.035))
    for side in (-1, 1):
        f.box("brass", (side * length / 2.0, 0.72, 0.33), (0.035, 0.55, 0.035))
    n = int(length / 0.34)
    for k in range(n):
        s = rng.uniform(0.1, 0.22)
        f.box(rng.choice(goods), (-length / 2.0 + (k + 0.5) * length / n, 0.47 + s / 2.0, rng.uniform(-0.08, 0.14)),
              (rng.uniform(0.1, 0.24), s, rng.uniform(0.1, 0.24)), yaw=rng.uniform(0, 1.5))


def counter(f, x, z, yaw, length, goods, seed=1):
    with f.at(x, 0, z, yaw):
        f.shape(cabinet, length, goods, seed)
        f.box("glass_clear", (0, 0.72, 0.345), (length - 0.04, 0.5, 0.02), solid=False, hide=("top", "bottom", "west", "east"))
        f.solid((0, 0.5, 0), (length, 1.0, 0.72))


def till(f, x, z, yaw):
    """A cashier's booth: who pays there first, comes back with the slip."""
    with f.at(x, 0, z, yaw):
        f.block("rosewood", (0, 0.55, 0.45), (1.3, 1.1, 0.1))
        for side in (-1, 1):
            f.block("rosewood", (side * 0.6, 0.55, 0), (0.1, 1.1, 0.8))
            f.box("brass", (side * 0.6, 1.7, 0.45), (0.05, 1.2, 0.05))
        f.box("lacquer", (0, 2.4, 0.45), (1.4, 0.34, 0.08))
        f.text("neon_gold", "КАССА", (0, 2.3, 0.5), 0.26, depth=0.02)
        f.box("metal_grey", (0, 1.25, 0.2), (0.5, 0.36, 0.42))
        f.box("paper", (0.1, 1.46, 0.12), (0.12, 0.1, 0.02))
        f.box("metal_dark", (0, 1.36, 0.42), (0.42, 0.12, 0.04))


def cans(f, layers):
    """The pyramid of condensed milk every grocer was proud of."""
    for j in range(layers):
        n = layers - j
        for a in range(n):
            for b in range(n):
                f.cylinder("enamel_cream" if (a + b + j) % 2 else "metal_blue",
                           ((a - (n - 1) / 2.0) * 0.17, 0.5 + j * 0.16, (b - (n - 1) / 2.0) * 0.17), 0.078, 0.155, sides=6,
                           caps=(False, True))


def grocer(f, w):
    """Gastronom No. 1: counters of glass, the fridge, the pyramid of cans."""
    front(f, w, "ГАСТРОНОМ", "neon_green", hall="tile_floor")
    tubes(f, w)
    for x, seed in ((-3.6, 1), (3.6, 2)):
        counter(f, x, -4.4, 0.0, 4.2, ("enamel_cream", "metal_red", "fabric", "paper"), seed)
        fur.shelves(f, x, -6.75, 0.0, w=4.2, h=2.4, d=0.45, mat="rosewood", goods=["paint_cream", "metal_red", "needles", "paper"])
    till(f, 0.0, -5.6, 0.0)
    for x in (-3.9, 3.9):
        with f.at(x, 0, -1.6):
            f.block("rosewood", (0, 0.25, 0), (1.1, 0.5, 1.1))
            f.shape(cans, 6)
            f.solid((0, 0.8, 0), (0.7, 0.7, 0.7))
    with f.at(5.4, 0, -2.2, -math.pi / 2):
        f.block("paint_white", (0, 0.5, 0), (2.0, 1.0, 0.8))
        f.box("tube", (0, 0.9, 0), (1.8, 0.03, 0.1))


def hunter(f, w):
    """Hunting and fishing: a bear, antlers, a gun rack of what is left, a boat."""
    front(f, w, "ОХОТА", "neon_gold", hall="planks")
    tubes(f, w, count=2, intensity=130_000.0)
    counter(f, -2.6, -4.6, 0.0, 5.0, ("metal_dark", "brass", "metal_green"), 5)
    # The rack behind it: six places, a gun gone from each (what is left lies on the counter, the map's).
    with f.at(-2.6, 0, -6.85):
        f.box("rosewood", (0, 1.5, 0.05), (4.6, 1.8, 0.08))
        for k in range(6):
            f.box("brass", (-1.9 + 0.76 * k, 1.05, 0.14), (0.2, 0.05, 0.12))
            f.box("brass", (-1.9 + 0.76 * k, 1.75, 0.14), (0.16, 0.05, 0.12))
    with f.at(4.0, 0, -5.6, -0.5):
        f.shape(bear)
        f.solid((0, 0.95, 0), (0.95, 1.9, 0.8))
    with f.at(3.2, 0, -1.9, 0.12):
        for side in (-1, 1):
            f.box("metal_green", (0, 0.42, side * 0.5), (3.2, 0.4, 0.05), tilt=(side * 0.25, 0))
        f.box("metal_green", (0, 0.24, 0), (3.1, 0.05, 0.85))
        for sx in (-1.0, 0.4):
            f.box("planks", (sx, 0.5, 0), (0.25, 0.04, 1.1))
        f.solid((0, 0.35, 0), (3.2, 0.62, 1.1))
    fur.crate_stack(f, -5.2, -1.4, 0.3, count=2)


def bear(f):
    """The stuffed bear every such shop had, a tray in its paw."""
    fur_ = "bear"
    f.box("rosewood", (0, 0.08, 0), (1.0, 0.16, 0.9))
    for side in (-1, 1):
        f.cylinder(fur_, (side * 0.2, 0.14, 0), 0.19, 0.55, sides=7, top_radius=0.22)
        f.box(fur_, (side * 0.2, 0.2, 0.14), (0.24, 0.13, 0.36))
    f.cylinder(fur_, (0, 0.6, 0), 0.4, 0.55, sides=8, top_radius=0.45)
    f.cylinder(fur_, (0, 1.13, 0), 0.45, 0.45, sides=8, top_radius=0.26)
    f.cylinder(fur_, (0, 1.52, 0.03), 0.2, 0.2, sides=8, top_radius=0.25)
    f.cylinder(fur_, (0, 1.72, 0.03), 0.25, 0.16, sides=8, top_radius=0.12)
    f.box(fur_, (0, 1.65, 0.28), (0.18, 0.15, 0.24))
    f.box("lacquer", (0, 1.7, 0.41), (0.07, 0.05, 0.04))
    for side in (-1, 1):
        f.box(fur_, (side * 0.19, 1.9, 0.0), (0.1, 0.1, 0.06))
        f.box("lacquer", (side * 0.1, 1.76, 0.24), (0.04, 0.04, 0.04))
    f.tube(fur_, (0.38, 1.35, 0.05), (0.58, 1.1, 0.32), 0.13, sides=6)
    f.tube(fur_, (0.58, 1.1, 0.32), (0.45, 1.2, 0.62), 0.1, sides=6)
    f.tube(fur_, (-0.38, 1.35, 0.05), (-0.62, 1.5, 0.3), 0.13, sides=6)
    f.tube(fur_, (-0.62, 1.5, 0.3), (-0.55, 1.85, 0.5), 0.1, sides=6)
    f.cylinder("brass", (0.42, 1.27, 0.68), 0.24, 0.03, sides=10)


def perfume(f, w):
    """Perfume: rose marble, mirrors, bottles; it lights the nave pink."""
    front(f, w, "ПАРФЮМЕРИЯ", "neon_pink", hall="marble")
    for x in (-3.4, 0.0, 3.4):
        f.lamp((x, CEILING - 0.6, -3.4), "Sodium", 200_000.0, 7.0)
        f.box("neon_pink", (x, CEILING - 0.05, -3.4), (2.6, 0.05, 0.12))
    for x in (-3.8, 3.8):
        counter(f, x, -2.6, math.pi / 2 if x < 0 else -math.pi / 2, 3.0, ("neon_pink", "brass", "glass", "porcelain"), int(x) + 9)
    counter(f, 0.0, -5.0, 0.0, 4.0, ("brass", "porcelain", "glass", "enamel_red"), 3)
    fur.shelves(f, 0.0, -6.75, 0.0, w=6.0, h=2.3, d=0.35, mat="rosewood", goods=["porcelain", "brass", "glass", "enamel_red"])
    dummy(f, -5.0, -0.75, 0.2, 4, 0.0)


def clocks(f, w):
    """Clocks: dozens of them, all stopped at the same minute."""
    front(f, w, "ЧАСЫ", "neon_cyan", hall="parquet")
    tubes(f, w)
    rng = random.Random(2355)
    for k in range(26):
        x = -5.3 + 10.6 * (k % 13) / 12.0
        y = 1.55 + 0.95 * (k // 13) + rng.uniform(-0.15, 0.15)
        with f.at(x, y, -6.85):
            f.shape(dial, rng.choice((0.22, 0.28, 0.34)), ("gilt", "rosewood", "brass")[k % 3])
    for x in (-4.4, 4.4):
        with f.at(x, 0, -6.4):
            f.shape(longcase)
            f.solid((0, 1.1, 0), (0.55, 2.2, 0.4))
    counter(f, 0.0, -4.3, 0.0, 6.0, ("brass", "gilt", "porcelain"), 8)


def dial(f, r, rim):
    points = lambda s, z: [(s * math.cos(i * math.tau / 12), s * math.sin(i * math.tau / 12), z) for i in range(12)]
    f.mesh(rim, points(r, 0.03), [tuple(range(12))])
    f.mesh("porcelain", points(r * 0.84, 0.036), [tuple(range(12))])
    f.box("lacquer", (-0.16 * r, 0.32 * r, 0.042), (0.05 * r + 0.01, 0.7 * r, 0.006), tilt=(0, 0.46))
    f.box("lacquer", (0, 0.2 * r, 0.044), (0.07 * r + 0.012, 0.42 * r, 0.006))


def longcase(f):
    f.box("rosewood", (0, 0.35, 0), (0.55, 0.7, 0.36))
    f.box("rosewood", (0, 1.05, 0), (0.42, 0.8, 0.3))
    f.box("rosewood", (0, 1.75, 0), (0.56, 0.66, 0.36))
    f.box("gilt", (0, 1.05, 0.155), (0.24, 0.6, 0.01))
    f.box("lacquer", (0, 1.05, 0.162), (0.2, 0.56, 0.01))
    f.cylinder("brass", (0, 0.86, 0.17), 0.09, 0.02, sides=10)
    f.mesh("porcelain", [(0.2 * math.cos(i * math.tau / 12), 1.77 + 0.2 * math.sin(i * math.tau / 12), 0.185) for i in range(12)],
           [tuple(range(12))])
    f.box("lacquer", (-0.03, 1.83, 0.19), (0.02, 0.15, 0.006), tilt=(0, 0.46))
    f.box("lacquer", (0, 1.81, 0.192), (0.025, 0.09, 0.006))


def cloakroom(f, w):
    """The cloakroom and the trolleys' bay beside the metro: coats nobody came back for."""
    front(f, w, "ГАРДЕРОБ", "neon_gold", wide=5.0, glazed=False, hall="tile_floor")
    tubes(f, w, count=1)
    with f.at(1.2, 0, -3.0):
        f.block("rosewood", (0, 0.5, 0), (5.6, 1.0, 0.6))
        f.box("brass", (0, 1.02, 0), (5.7, 0.05, 0.66))
    for z in (-4.4, -5.6, -6.5):
        rack(f, 1.4, z, 0.0, 4.6, ("serge", "fabric", "fabric_green", "wood_dark", "lacquer"))
    # Rails for the trolleys, along the west wall (the trolleys are props).
    for z in (-0.9, -1.9):
        f.tube("metal_grey", (-4.2, 0.5, z), (-1.9, 0.5, z), 0.03, sides=6)
        for x in (-4.2, -1.9):
            f.box("metal_grey", (x, 0.25, z), (0.06, 0.5, 0.06))


def buffet(f, w):
    """A stand-up buffet by the station's stairs: tall tables, glasses left on them."""
    front(f, w, "БУФЕТ", "neon_gold", hall="tile_floor")
    tubes(f, w, count=1)
    counter(f, 0.0, -5.0, 0.0, 6.0, ("enamel_cream", "fabric", "porcelain"), 14)
    fur.shelves(f, 0.0, -6.75, 0.0, w=6.0, h=2.0, d=0.35, mat="rosewood", goods=["glass", "paint_cream", "metal_red"])
    for x, z in ((-2.8, -2.4), (0.0, -2.0), (2.8, -2.6)):
        with f.at(x, 0, z):
            f.cylinder("marble", (0, 1.02, 0), 0.42, 0.05, sides=10)
            f.cylinder("metal_dark", (0, 0, 0), 0.06, 1.02, sides=6)
            f.cylinder("metal_dark", (0, 0, 0), 0.28, 0.04, sides=8)
            f.cylinder("glass_clear", (0.12, 1.07, 0.1), 0.035, 0.12, sides=6)
            f.solid((0, 0.55, 0), (0.6, 1.1, 0.6))


def shoes(f, w):
    front(f, w, "ОБУВЬ", "neon_cyan", hall="carpet")
    tubes(f, w)
    def pairs(f):
        rng = random.Random(41)
        for j in range(4):
            f.box("rosewood", (0, 0.35 + 0.5 * j, 0), (4.4, 0.04, 0.34))
            for k in range(11):
                for s in (-0.06, 0.06):
                    if rng.random() < 0.85:
                        mat = rng.choice(("lacquer", "wood_dark", "enamel_red", "fabric"))
                        x = -2.05 + 0.41 * k + s
                        f.box(mat, (x, 0.41 + 0.5 * j, 0.0), (0.08, 0.06, 0.24))
                        f.box(mat, (x, 0.47 + 0.5 * j, -0.07), (0.08, 0.1, 0.1))
        for side in (-1, 1):
            f.box("rosewood", (side * 2.2, 1.05, 0), (0.05, 2.1, 0.36))
    for x in (-3.0, 3.0):
        with f.at(x, 0, -6.7):
            f.shape(pairs)
            f.solid((0, 1.05, 0), (4.5, 2.1, 0.4))
    for x in (-2.4, 0.0, 2.4):
        f.block("leather", (x, 0.22, -3.2), (1.6, 0.44, 0.6))
    till(f, 0.0, -5.4, 0.0)


def beryozka(f, w):
    """The "Beryozka", for who had foreign money: walls of marble instead of windows, a steel shutter in its door (a
    prop the breaker raises), and behind it everything the rest of the store never had."""
    t = 0.4
    height = CEILING
    a, b = (-w / 2.0, 0.0), (w / 2.0, 0.0)
    mid = w / 2.0
    way = Opening(mid - 1.5, mid + 1.5, 0.0, 2.95, True)
    slits = [Opening(mid + side * 4.2 - 0.9, mid + side * 4.2 + 0.9, 1.5, 2.4) for side in (-1, 1)]
    wall(f, a, b, 0.0, height, t, [way] + slits, outer="marble_red", inner="paint_cream", reveal="brass")
    for o in slits:
        # Barred, and thick: nobody comes in that way.
        x = (o.x0 + o.x1) / 2.0 - mid
        f.polygon("glass_clear", [(x - 0.9, 1.5, 0.05), (x + 0.9, 1.5, 0.05), (x + 0.9, 2.4, 0.05), (x - 0.9, 2.4, 0.05)])
        for k in range(7):
            f.tube("brass", (x - 0.78 + 0.26 * k, 1.48, 0.1), (x - 0.78 + 0.26 * k, 2.42, 0.1), 0.022, sides=5)
    f.box("lacquer", (0, 3.62, 0.26), (5.6, 0.9, 0.1))
    f.text("neon_green", "БЕРЁЗКА", (0, 3.38, 0.34), 0.72, depth=0.06)
    f.box("neon_green", (0, 3.26, 0.34), (4.0, 0.03, 0.03))
    f.lamp((0, 2.0, 1.2), "Sodium", 170_000.0, 7.0)
    f.box("brass", (0, 3.02, 0.16), (3.4, 0.14, 0.24))
    for side in (-1, 1):
        f.box("metal_dark", (side * 1.52, 1.48, 0.12), (0.1, 2.96, 0.28))
    # Its lock, which kept its own battery: red, for who looks for a way in.
    f.box("metal_dark", (1.86, 1.35, 0.1), (0.22, 0.34, 0.1))
    f.box("red_light", (1.86, 1.44, 0.155), (0.07, 0.07, 0.02))
    f.lamp((1.8, 1.44, 0.6), "Signal", 60_000.0, 4.0)
    f.box("carpet", (0, 0.008, -3.4), (w - 0.2, 0.016, 6.6), hide=("bottom",))
    for x in (-4.6, 0.0, 4.6):
        f.lamp((x, CEILING - 0.65, -3.6), "Bulb", 260_000.0, 7.5)
        f.box("bulb", (x, CEILING - 0.06, -3.6), (0.7, 0.1, 0.7))
    # A night light on the prize, for who looks through the bars.
    f.lamp((0.0, 2.2, -4.6), "Lantern", 60_000.0, 5.0)
    f.box("sodium", (0.0, 2.45, -4.75), (0.16, 0.2, 0.16))
    for x in (-5.0, 5.0):
        fur.shelves(f, x, -6.6, 0.0, w=4.4, h=2.6, d=0.45, mat="rosewood", goods=["enamel_red", "gilt", "porcelain", "glass"])
    counter(f, -4.6, -3.4, math.pi / 2, 3.2, ("gilt", "porcelain", "brass"), 22)
    counter(f, 4.6, -3.4, -math.pi / 2, 3.2, ("gilt", "porcelain", "brass"), 23)
    # The dais of the prize.
    f.block("marble_red", (0, 0.2, -5.3), (3.4, 0.4, 1.8))
    f.box("gilt", (0, 0.41, -5.3), (3.44, 0.03, 1.84))


def hardware(f, w):
    front(f, w, "ХОЗТОВАРЫ", "neon_gold", hall="linoleum")
    tubes(f, w)
    for x in (-3.4, 3.4):
        for z in (-2.4, -4.6):
            with f.at(x, 0, z):
                fur.shelves(f, 0, 0, 0.0, w=4.0, h=1.7, d=0.6, mat="metal_grey", goods=["metal_blue", "metal_red", "paint_white"])
    def basins(f):
        for k in range(6):
            f.cylinder("enamel_cream" if k % 2 else "metal_blue", (0, 0.13 * k, 0), 0.26, 0.2, sides=10, top_radius=0.36,
                       caps=(True, False))
    for x in (-5.2, 5.2):
        with f.at(x, 0, -6.2):
            f.shape(basins)
            f.solid((0, 0.45, 0), (0.65, 0.9, 0.65))


def fashion(f, w, sign, neon, first):
    """Clothes: a crowd of dummies in the windows, and between the rails. In the dark, one counts them twice."""
    front(f, w, sign, neon, hall="parquet")
    tubes(f, w)
    for side in (-1, 1):
        f.block("rosewood", (side * (w / 4.0 + 0.6), 0.16, -0.95), (w / 2.0 - 2.2, 0.32, 1.3))
        for k in range(3):
            dummy(f, side * (w / 4.0 - 0.9 + 1.5 * k), -0.95, side * 0.2 * (k - 1), first + k + side, 0.32)
    for x in (-3.6, 0.6, 4.2):
        rack(f, x, -3.4, 0.12 * x / 4.0, 2.2, ("serge", "enamel_red", "fabric", "enamel_cream") if first % 2 else
             ("serge", "lacquer", "fabric_green", "wood_dark"))
        rack(f, x + 0.5, -5.2, 0.0, 2.6)
    for k, (x, z, yaw) in enumerate(((-1.6, -2.6, 0.6), (2.5, -4.3, -0.7), (-5.0, -4.4, 1.2))):
        dummy(f, x, z, yaw, first + 3 * k + 1)
    till(f, w / 2.0 - 1.4, -6.0, 0.0)


def furniture(f, w):
    """Furniture: a whole flat set out for show, its table laid for a New Year's supper that never came."""
    front(f, w, "МЕБЕЛЬ", "neon_gold", hall="parquet")
    f.box("carpet", (0, 0.02, -3.6), (4.6, 0.02, 3.4), hide=("bottom",))
    fur.table(f, 0.0, -3.6, 0.0, w=2.2, d=1.1, cloth="paper")
    for x in (-0.6, 0.6):
        fur.chair(f, x, -4.5, 0.0)
        fur.chair(f, x, -2.7, math.pi)
    for k in range(6):
        f.cylinder("porcelain", (-0.8 + 0.32 * k, 0.76, -3.6 + 0.25 * (-1) ** k), 0.1, 0.02, sides=8)
        f.cylinder("glass", (-0.7 + 0.32 * k, 0.76, -3.5 + 0.2 * (-1) ** k), 0.03, 0.13, sides=6)
    fur.sofa(f, -4.4, -5.8, 0.0)
    fur.wall_carpet(f, -4.4, 1.9, -6.94, 0.0)
    fur.sideboard(f, 3.0, -6.55, 0.0)
    fur.armchair(f, 4.6, -3.2, -math.pi / 2)
    fur.tv(f, -4.6, -2.4, 0.6, on=False)
    fur.lamp_shade(f, 0.0, CEILING - 0.9, -3.6, kind="Bulb", intensity=190_000.0, range_=8.0, mat="fabric")
    fur.lamp_shade(f, -4.4, CEILING - 1.1, -4.6, kind="Bulb", intensity=110_000.0, range_=5.0, mat="fabric_green")
    planter(f, 5.2, -5.8, 0.0)


def carpets(f, w):
    """Carpets, hung one behind another: a maze one parts by hand."""
    front(f, w, "КОВРЫ", "neon_pink", hall="planks")
    tubes(f, w, count=2, intensity=130_000.0)
    for k in range(6):
        x = -4.8 + 1.9 * k
        with f.at(x, 0, -3.0 - 1.4 * (k % 2), math.pi / 2):
            f.box("rosewood", (0, 2.75, 0), (2.8, 0.08, 0.08))
            f.block(("carpet", "wallpaper_b", "fabric", "carpet", "fabric_green", "carpet")[k], (0, 1.5, 0), (2.6, 2.4, 0.05))
    for x in (-4.5, 4.5):
        for k in range(4):
            f.tube("carpet", (x - 0.9, 0.2 + 0.32 * (k // 2), -6.4 + 0.36 * (k % 2)), (x + 0.9, 0.2 + 0.32 * (k // 2), -6.4 + 0.36 * (k % 2)),
                   0.18, sides=8)
        f.solid((x, 0.4, -6.2), (1.8, 0.8, 0.8))


def crockery(f, w):
    """Glass and china: noise waiting to happen."""
    front(f, w, "ПОСУДА", "neon_cyan", hall="linoleum")
    tubes(f, w)
    for x in (-3.2, 3.2):
        fur.shelves(f, x, -6.7, 0.0, w=4.4, h=2.4, d=0.4, mat="rosewood", goods=["porcelain", "glass", "porcelain"])
        counter(f, x, -3.4, 0.0, 4.0, ("porcelain", "glass", "gilt"), int(x) + 40)


def toys(f, w):
    """The children's world: bricks as big as chairs, a rocking horse, a rocket, a tower of bears."""
    front(f, w, "ДЕТСКИЙ МИР", "neon_pink", hall="carpet")
    tubes(f, w)
    rng = random.Random(5)
    for k in range(9):
        s = rng.uniform(0.5, 0.75)
        x, z = -4.6 + rng.uniform(-0.9, 0.9), -4.9 + rng.uniform(-1.2, 1.2)
        y = 0.0 if k < 5 else 0.62
        f.block(("enamel_red", "enamel_green", "metal_yellow", "metal_blue")[k % 4], (x, y + s / 2.0, z), (s, s, s), rng.uniform(0, 1.5))
    def horse(f):
        for side in (-1, 1):
            f.tube("enamel_red", (-0.6, 0.12, side * 0.2), (0.0, 0.03, side * 0.2), 0.03, sides=4)
            f.tube("enamel_red", (0.0, 0.03, side * 0.2), (0.6, 0.12, side * 0.2), 0.03, sides=4)
            for sx in (-0.28, 0.28):
                f.tube("enamel_cream", (sx * 1.3, 0.08, side * 0.2), (sx, 0.55, side * 0.1), 0.045, sides=5)
        f.box("enamel_cream", (0, 0.65, 0), (0.8, 0.28, 0.26))
        f.box("enamel_red", (0, 0.81, 0), (0.32, 0.06, 0.29))
        f.tube("enamel_cream", (0.34, 0.7, 0), (0.55, 1.08, 0), 0.1, sides=6)
        f.box("enamel_cream", (0.68, 1.1, 0), (0.34, 0.16, 0.14), tilt=(0, -0.3))
    for x, z, yaw in ((0.4, -2.4, 0.5), (1.9, -3.4, 2.4)):
        with f.at(x, 0, z, yaw):
            f.shape(horse)
            f.solid((0.05, 0.5, 0), (1.1, 1.0, 0.42))
    def rocket(f):
        f.cylinder("enamel_cream", (0, 0.35, 0), 0.42, 1.7, sides=10, top_radius=0.36)
        f.cylinder("enamel_red", (0, 2.05, 0), 0.36, 0.7, sides=10, top_radius=0.02)
        f.cylinder("enamel_red", (0, 0.35, 0), 0.44, 0.18, sides=10)
        for k in range(4):
            angle = k * math.tau / 4
            f.box("enamel_red", (0.55 * math.cos(angle), 0.45, -0.55 * math.sin(angle)), (0.42, 0.9, 0.05), yaw=angle)
        f.cylinder("neon_cyan", (0, 1.5, 0), 0.4, 0.2, sides=10)
    with f.at(4.6, 0, -2.6):
        f.shape(rocket)
        f.solid((0, 1.2, 0), (0.95, 2.4, 0.95))
    for x in (0.0, 4.4):
        fur.shelves(f, x, -6.75, 0.0, w=3.8, h=2.1, d=0.4, mat="paint_blue", goods=["enamel_red", "metal_yellow", "enamel_green", "metal_blue"])


def radio(f, w):
    """Radio, television and cameras: a wall of screens that all light at once, showing nothing."""
    front(f, w, "РАДИО · ФОТО", "neon_cyan", hall="linoleum")
    def screens(f):
        for j in range(4):
            for k in range(8):
                x, y = -3.35 + 0.96 * k, 0.75 + 0.76 * j
                f.box("rosewood", (x, y, 0), (0.9, 0.7, 0.5), hide=("north",))
                f.box("screen", (x - 0.1, y, 0.255), (0.58, 0.5, 0.02), hide=("north",))
                f.box("brass", (x + 0.32, y + 0.12, 0.26), (0.1, 0.1, 0.03))
    with f.at(-1.2, 0, -6.5):
        f.shape(screens)
        f.solid((0, 1.7, 0), (7.8, 3.4, 0.6))
        for x in (-2.2, 2.2):
            f.box("tube", (x, 3.62, 0.2), (3.0, 0.05, 0.06))
            f.lamp((x, 2.6, 1.4), "Tube", 260_000.0, 8.0)
    counter(f, -3.6, -3.0, 0.0, 3.6, ("metal_dark", "brass", "lacquer"), 51)
    counter(f, 3.6, -3.0, 0.0, 3.6, ("metal_dark", "metal_grey", "lacquer"), 52)
    # A lantern left burning by the camera (the map's): whoever lived here had it out to look at.
    f.box("metal_dark", (4.75, 1.05, -3.15), (0.18, 0.06, 0.18))
    f.box("sodium", (4.75, 1.17, -3.15), (0.1, 0.18, 0.1))
    f.box("metal_dark", (4.75, 1.29, -3.15), (0.16, 0.05, 0.16))
    f.lamp((4.6, 1.5, -2.6), "Lantern", 90_000.0, 5.5)
    for k in range(3):
        f.block("rosewood", (4.7, 0.35 + 0.62 * k, -6.4), (1.1, 0.6, 0.6))
        f.box("fabric", (4.6, 0.35 + 0.62 * k, -6.09), (0.6, 0.42, 0.02))


def cafe(f, w):
    """The milk bar of the top floor, open onto the nave: round tables, a counter, a plastic palm."""
    front(f, w, "КАФЕ", "neon_green", wide=5.0, glazed=False, hall="tile_floor")
    tubes(f, w, count=1, intensity=140_000.0)
    f.lamp((0, CEILING - 0.7, -5.4), "Sodium", 180_000.0, 6.0)
    f.box("neon_pink", (0, CEILING - 0.1, -5.4), (5.0, 0.05, 0.1))
    counter(f, 0.0, -5.4, 0.0, 5.0, ("porcelain", "enamel_cream", "glass"), 61)
    for x, z in ((-2.9, -1.9), (-0.9, -3.2), (1.4, -2.0), (3.0, -3.3)):
        with f.at(x, 0, z):
            f.cylinder("porcelain", (0, 0.74, 0), 0.45, 0.04, sides=12)
            f.cylinder("metal_grey", (0, 0, 0), 0.05, 0.74, sides=6)
            f.solid((0, 0.38, 0), (0.6, 0.76, 0.6))
        for angle in (0.4, 0.4 + math.tau / 3, 0.4 + 2 * math.tau / 3):
            fur.stool(f, x + 0.75 * math.cos(angle), z + 0.75 * math.sin(angle), "enamel_red")


def sport(f, w):
    front(f, w, "СПОРТ", "neon_green", hall="parquet")
    tubes(f, w)
    def skis(f):
        for k in range(12):
            x = -1.6 + 0.29 * k
            f.box(("enamel_red", "rosewood", "enamel_cream", "serge")[k % 4], (x, 1.05, 0.1), (0.07, 2.1, 0.025), tilt=(-0.09, 0))
        f.box("rosewood", (0, 1.5, 0.0), (3.8, 0.08, 0.1))
        f.box("rosewood", (0, 0.1, 0.2), (3.8, 0.16, 0.3))
    for x in (-3.4, 3.4):
        with f.at(x, 0, -6.75):
            f.shape(skis)
            f.solid((0, 1.05, 0.1), (3.8, 2.1, 0.4))
    # A vaulting horse and the parallel bars.
    with f.at(-2.6, 0, -3.4, 0.4):
        f.block("leather", (0, 0.95, 0), (1.6, 0.36, 0.4))
        for sx in (-0.55, 0.55):
            for sz in (-0.16, 0.16):
                f.tube("wood_dark", (sx * 1.15, 0, sz * 1.8), (sx, 0.8, sz), 0.03, sides=5)
    with f.at(2.8, 0, -3.2):
        for z in (-0.3, 0.3):
            f.tube("rosewood", (-1.4, 1.5, z), (1.4, 1.5, z), 0.035, sides=6)
            for x in (-1.0, 1.0):
                f.tube("metal_grey", (x, 0, z), (x, 1.5, z), 0.03, sides=6)
        f.box("metal_grey", (0, 0.04, 0), (2.4, 0.06, 0.9))


def fabrics(f, w):
    front(f, w, "ТКАНИ", "neon_pink", hall="planks")
    tubes(f, w)
    def bolts(f):
        for j in range(5):
            f.box("rosewood", (0, 0.3 + 0.48 * j, 0), (4.2, 0.04, 0.5))
            for k in range(13):
                mat = ("serge", "enamel_red", "fabric", "fabric_green", "enamel_cream", "curtain_dark")[(k * 5 + j * 3) % 6]
                f.cylinder(mat, (-1.92 + 0.32 * k, 0.32 + 0.48 * j, 0.05), 0.12, 0.36, sides=6)
    for x in (-3.1, 3.1):
        with f.at(x, 0, -6.6):
            f.shape(bolts)
            f.solid((0, 1.2, 0), (4.3, 2.4, 0.5))
    for x in (-2.6, 2.6):
        f.block("rosewood", (x, 0.45, -3.4), (3.4, 0.9, 1.1))
        f.box("enamel_red" if x < 0 else "serge", (x + 0.3, 0.93, -3.4), (1.6, 0.06, 1.16))
    dummy(f, -5.1, -1.2, 0.3, 1)
    dummy(f, 5.1, -1.2, -0.3, 3)


def shops(f):
    """Which shop is where: (floor, side) to what each stretch between two party walls holds."""
    plan = {
        (0, -1): (buffet, grocer, shoes, hunter, beryozka),
        (0, 1): (cloakroom, perfume, clocks, hardware, None),
        (1, -1): (crockery, (fashion, "ЖЕНСКАЯ ОДЕЖДА", "neon_pink", 0), (fashion, "МУЖСКАЯ ОДЕЖДА", "neon_cyan", 3), fabrics, None),
        (1, 1): (crockery, furniture, carpets, shoes, None),
        (2, -1): (sport, toys, toys, sport, None),
        (2, 1): (cafe, radio, radio, cafe, None),
    }
    # What is on both sides of a floor would read as a mistake: each of these is there once.
    plan[(1, 1)] = (None, furniture, carpets, crockery, None)
    plan[(2, -1)] = (None, toys, sport, None, None)
    plan[(2, 1)] = (None, cafe, radio, None, None)
    plan[(1, -1)] = (None, plan[(1, -1)][1], plan[(1, -1)][2], fabrics, None)
    for (floor, side), row in plan.items():
        for shop, x0, x1 in zip(row, PARTY, PARTY[1:]):
            with bay(f, (x0 + x1) / 2.0, floor, side):
                w = x1 - x0
                if shop is None:
                    if not (side > 0 and x1 == LENGTH):
                        closed(f, w)
                elif isinstance(shop, tuple):
                    shop[0](f, w, *shop[1:])
                else:
                    shop(f, w)


def closed(f, w):
    """A front boarded up before the end: nothing behind it."""
    f.block("marble_dark", (0, CEILING / 2.0, 0), (w, CEILING, 0.24), hide=("top", "bottom", "west", "east"))
    f.box("corrugated", (0, 1.5, 0.13), (w - 1.6, 2.9, 0.04))
    f.box("brass", (0, 2.98, 0.14), (w - 1.4, 0.1, 0.1))
    f.box("paper", (0.4, 1.7, 0.16), (0.7, 0.5, 0.01), tilt=(0, 0.06))


def gallery_lamps(f):
    """Over the galleries' walks: opal globes, one in two pillars, warm on one side and cool on the other."""
    for floor, y in enumerate(FLOORS):
        top = CEILING if floor < 2 else SPRING - FLOORS[2]
        for side in (-1, 1):
            for k in range(5):
                x = -24.0 + 12.0 * k
                with f.at(x, y + top, side * 6.55):
                    f.shape(globe)
                    f.box("bulb", (0, -0.5, 0), (0.12, 0.1, 0.12))
                f.lamp((x, y + top - 1.0, side * 6.55), "Bulb", 190_000.0, 8.5)


def globe(f):
    f.cylinder("brass", (0, -0.2, 0), 0.05, 0.2, sides=4, caps=(False, False))
    f.cylinder("bulb", (0, -0.52, 0), 0.12, 0.14, sides=8, top_radius=0.22, caps=(True, False))
    f.cylinder("bulb", (0, -0.38, 0), 0.22, 0.18, sides=8, top_radius=0.1, caps=(False, True))


def camp(f):
    """Someone lived here, on the first footbridge's end: a fire in a bucket, a mattress, a lantern left on."""
    with f.at(-24.4, FLOORS[1], 6.3):
        f.box("fabric_green", (0, 0.09, 0), (1.9, 0.16, 0.8))
        f.box("fabric", (-0.7, 0.2, 0), (0.4, 0.12, 0.6))
        f.box("sodium", (1.4, 0.2, -0.3), (0.1, 0.18, 0.1))
        f.box("metal_dark", (1.4, 0.04, -0.3), (0.2, 0.08, 0.2))
        f.box("metal_dark", (1.4, 0.33, -0.3), (0.18, 0.05, 0.18))
        f.lamp((1.4, 0.22, -0.3), "Lantern", 110_000.0, 7.0)


def outside(f):
    """What is seen of the street through the great window: snow, two lamps, the letters over the doors, backwards."""
    with f.at(LENGTH + 0.6, 5.6, 0, math.pi / 2):
        f.text("neon_red", "УНИВЕРМАГ", (0, 0, 0), 1.5, depth=0.1)
        f.box("metal_dark", (0, -0.1, -0.05), (9.0, 0.1, 0.1))
        f.box("metal_dark", (0, 1.25, -0.05), (9.0, 0.1, 0.1))
    f.box("snow", (LENGTH + 1.6, 0.45, 0), (2.4, 0.9, 9.0), hide=("bottom",), tilt=(0.0, -0.3))
    for z in (-3.4, 4.2):
        with f.at(LENGTH + 9.0, 0, z):
            f.tube("metal_dark", (0, 0, 0), (0, 6.0, 0), 0.08, sides=6)
            f.box("sodium", (0, 6.1, 0), (0.3, 0.3, 0.3))
            f.lamp((0, 6.1, 0), "Lantern", 420_000.0, 14.0)


def sounds(f):
    """The draught in the vault, the water that drips by the fountain, the last fridge."""
    f.sound((-12.0, SPRING, 0), "Draught")
    f.sound((-9.5, 1.0, 1.5), "Drip")


def univermag():
    f = Fixture("univermag")
    floors(f)
    shell(f)
    arcade(f)
    balustrades(f)
    middle = (LANES[0] + LANES[1]) / 2.0
    escalator(f, FOOT_A, FLOORS[0], middle, 0.0)
    escalator(f, FOOT_B, FLOORS[1], -middle, math.pi)
    vault(f)
    great_window(f, LENGTH, True)
    great_window(f, -LENGTH, False)
    back_stair(f)
    booth(f)
    switchboard(f)
    chandeliers(f)
    under_the_hole(f)
    stage(f)
    for x, z, yaw in ((-17.0, 3.4, math.pi), (-17.0, -3.4, 0.0), (1.0, 1.5, math.pi), (1.0, -1.5, 0.0)):
        bench(f, x, z, yaw)
    for x, z in ((-19.6, 4.0), (-19.6, -4.0), (8.0, 4.0), (8.0, -4.0), (20.4, 4.2), (20.4, -4.2)):
        planter(f, x, z)
    banner(f, -6.0, 12.6, "С НОВЫМ 1980 ГОДОМ!", "enamel_red")
    garlands(f)
    clock(f)
    shops(f)
    gallery_lamps(f)
    camp(f)
    outside(f)
    sounds(f)
    return f


FIXTURES = {"univermag": univermag}
