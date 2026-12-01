"""The settlement's works: the boiler house and its chimney, the heating pipes, the tunnel."""

import math
import random

from arch import Opening, doorway, railing, slab, stairs, wall, window
from kit import Fixture
from models import furniture as fur

# --- The boiler house -------------------------------------------------------------------------
# Origin: the middle of its south front, on the ground. The hall is 14 x 14 m, 8 m high; the
# coal store leans on its east side; the chimney stands behind, joined by the flue.
HX0, HX1, HZ0, HZ1 = -11.0, 3.0, -14.0, 0.0
H_ROOF = 8.0
H_FLOOR = 0.15
BRICK_T = 0.4


def boiler_house():
    f = Fixture("boiler_house")
    rng = random.Random(1971)
    hall(f, rng)
    boilers(f)
    booth(f)
    coal_store(f)
    fire_escape(f)
    chimney(f, -4.0, -20.5)
    return f


def hall(f, rng):
    t = BRICK_T
    south, north, west, east = [], [], [], []
    # Tall windows of many small panes, high up; some panes broken.
    for x in (-9.0, -6.0, -3.0):
        south.append(Opening(x - 1.0 - HX0, x + 1.0 - HX0, 3.2, 6.8))
    for z in (-3.0, -7.0, -11.0):
        u = z - (HZ0 + t)
        west.append(Opening(u - 1.0, u + 1.0, 3.2, 6.8))
        u = (HZ1 - t) - z
        east.append(Opening(u - 1.0, u + 1.0, 4.6, 6.8))
    for x in (-8.0, -1.0):
        north.append(Opening(HX1 - x - 1.0, HX1 - x + 1.0, 4.8, 6.8))
    # The coal gate in the south front, and the door of the men.
    gate = Opening(-2.5 - HX0 - 1.45, -2.5 - HX0 + 1.45, H_FLOOR, H_FLOOR + 2.5, True)
    door = Opening(1.5 - HX0 - 0.55, 1.5 - HX0 + 0.55, H_FLOOR, H_FLOOR + 2.2, True)
    south += [gate, door]
    flue = Opening(HX1 - (-4.0) - 0.8, HX1 - (-4.0) + 0.8, 0.0, 3.6, False)
    north.append(flue)
    walls = (
        (((HX0, HZ1 - t / 2), (HX1, HZ1 - t / 2)), south),
        (((HX1, HZ0 + t / 2), (HX0, HZ0 + t / 2)), north),
        (((HX0 + t / 2, HZ0 + t), (HX0 + t / 2, HZ1 - t)), west),
        (((HX1 - t / 2, HZ1 - t), (HX1 - t / 2, HZ0 + t)), east),
    )
    for (a, b), openings in walls:
        ends = abs(a[1] - b[1]) < 1e-6
        wall(f, a, b, -0.3, H_ROOF + 0.6, t, openings, outer="brick", inner="whitewash", reveal="brick",
             ends=ends, top=True)
        for o in openings:
            if o.passable or o is flue:
                continue
            window(f, a, b, o, t, frame="metal_dark", pane="glass_clear", sill="concrete", inner_sill=None,
                   mullions=3, transom=0.33)
            # A pane or two broken: dark holes in the glass, from the street boys' stones.
            for _ in range(rng.randint(0, 2)):
                length, yaw = math.hypot(b[0] - a[0], b[1] - a[1]), math.atan2(-(b[1] - a[1]), b[0] - a[0])
                u = rng.uniform(o.x0 + 0.2, o.x1 - 0.2)
                y = rng.uniform(o.y0 + 0.3, o.y1 - 0.3)
                with f.at(a[0], 0, a[1], yaw):
                    f.box("soot", (u, y, -t * 0.1 + 0.008), (0.35, 0.3, 0.004), hide=("north",))
    # The gate's two leaves (locked: the coal comes in the morning), the men's door; a lintel, a
    # sign, a lamp over the door.
    f.door((-3.93, H_FLOOR + 0.01, HZ1 - t / 2), 0.0, "Garage", True, reverse=True)
    f.door((-1.07, H_FLOOR + 0.01, HZ1 - t / 2), math.pi, "Garage", True)
    doorway(f, (HX0, HZ1 - t / 2), (HX1, HZ1 - t / 2), door, t, "Entrance", casing=None)
    f.block("concrete", (-2.5, H_FLOOR + 2.65, HZ1 + 0.05), (3.4, 0.3, 0.12))
    f.box("metal_blue", (-6.0, 2.9, HZ1 + 0.02), (3.4, 0.5, 0.03))
    f.text("paint_white", "КОТЕЛЬНАЯ №2", (-6.0, 2.78, HZ1 + 0.04), 0.24, depth=0.004)
    f.box("metal_grey", (1.5, 2.65, HZ1 + 0.12), (0.3, 0.12, 0.25))
    f.box("bulb", (1.5, 2.58, HZ1 + 0.2), (0.12, 0.04, 0.12))
    f.lamp((1.5, 2.4, HZ1 + 0.6), "Bulb", 170_000.0, 8.0)
    # Floor, roof, and the lantern of glass along the roof.
    slab(f, HX0 + t, HX1 - t, HZ0 + t, HZ1 - t, H_FLOOR, 0.3, top="concrete_dark")
    slab(f, HX0 + t, HX1 - t, HZ0 + t, HZ1 - t, H_ROOF, 0.3, top="soot", bottom="concrete_dark",
         holes=[(-6.0, -2.0, -11.5, -2.5)])
    for x0, x1 in ((HX0 + t, -6.0), (-2.0, HX1 - t)):
        f.box("snow", ((x0 + x1) / 2, H_ROOF + 0.05, (HZ0 + HZ1) / 2), (x1 - x0, 0.08, HZ1 - HZ0 - 2 * t),
              hide=("bottom",))
    for z0, z1 in ((HZ0 + t, -11.5), (-2.5, HZ1 - t)):
        f.box("snow", (-4.0, H_ROOF + 0.05, (z0 + z1) / 2), (4.0, 0.08, z1 - z0), hide=("bottom",))
    with f.at(-4.0, H_ROOF, -7.0):
        for side in (-1, 1):
            f.box("metal_dark", (side * 1.95, 0.6, 0), (0.1, 1.2, 9.0))
            f.box("glass", (side * 1.0, 1.3, 0), (2.1, 0.02, 9.0), tilt=(0, side * -0.55))
        f.box("metal_dark", (0, 1.85, 0), (0.15, 0.1, 9.0))
        f.box("snow", (0, 1.9, 0), (0.25, 0.05, 9.0), hide=("bottom",))
        for z in (-4.5, 4.5):
            f.box("metal_dark", (0, 0.9, z), (4.0, 1.8, 0.1))
        f.solid((0, 0.9, 0), (4.0, 1.8, 9.1))
    # The pigeons' edges.
    for x in (-9.0, -4.0, 1.0):
        f.perch((x, H_ROOF + 0.6, HZ1 - t / 2))


def boilers(f):
    """Two boilers on brick plinths, their burners to the south; a catwalk along the north wall,
    up steel stairs; pipes, gauges, the tube lamps, the drone."""
    for x in (-7.5, -2.0):
        with f.at(x, H_FLOOR, -7.0):
            f.block("brick", (0, 0.6, 0), (2.4, 1.2, 6.4))
            # The drum, lying along z, and its burner's front.
            for k in range(8):
                angle = k * math.tau / 8
                f.box("metal_grey", (1.15 * math.cos(angle), 2.35 + 1.15 * math.sin(angle), 0),
                      (0.92, 0.1, 6.0), tilt=(0, angle + math.pi / 2))
            f.solid((0, 2.35, 0), (2.2, 2.3, 6.0))
            f.box("metal_red", (0, 2.35, 3.05), (1.8, 1.8, 0.1))
            f.box("flame", (0, 2.0, 3.11), (0.4, 0.3, 0.01))
            f.box("metal_dark", (0.6, 2.8, 3.12), (0.25, 0.25, 0.04))
            f.tube("metal_dark", (0, 3.5, -2.0), (0, 6.5, -2.0), 0.25, sides=8)
            f.tube("rust", (0.8, 3.0, 2.0), (0.8, 3.0, -3.5), 0.12, sides=6)
            f.perch((0, 3.55, 0))
    # The catwalk: a grating at 3.8 m along the north wall, its railing, the stairs up to it.
    cy = 3.8
    f.block("metal_dark", (-4.0, cy - 0.05, HZ0 + BRICK_T + 0.6), (13.0, 0.1, 1.2))
    railing(f, (-10.5, HZ0 + BRICK_T + 1.2), (2.5, HZ0 + BRICK_T + 1.2), cy, height=1.0, mat="metal_yellow",
            rail="metal_yellow", posts=1.3)
    stairs(f, (1.9, H_FLOOR, -4.5), math.pi / 2, 0.9, 18, mat="metal_dark", rise=(cy - H_FLOOR) / 18,
           run=0.45, soffit=None)
    railing(f, (1.43, -4.5), (1.43, -12.6), H_FLOOR, height=1.0, rise=cy - H_FLOOR, mat="metal_yellow",
            rail="metal_yellow", posts=1.35)
    f.block("metal_dark", (1.9, cy - 0.05, -13.0), (0.9, 0.1, 1.2))
    # Pipes along the walls, valves painted red, gauges.
    for y, mat in ((2.2, "metal_grey"), (2.6, "rust")):
        f.tube(mat, (HX0 + 0.6, y, HZ0 + 0.7), (HX1 - 0.6, y, HZ0 + 0.7), 0.15, sides=8)
    for x in (-8.0, -3.0, 0.5):
        f.cylinder("metal_red", (x, 2.2, HZ0 + 0.55), 0.2, 0.06, sides=8)
    f.tube("metal_grey", (HX0 + 0.6, 2.2, HZ0 + 0.7), (HX0 + 0.6, 2.2, -1.0), 0.15, sides=8)
    # The control panel and the first aid cabinet on the west wall.
    with f.at(HX0 + BRICK_T + 0.3, H_FLOOR, -9.5, math.pi / 2):
        f.block("metal_grey", (0, 0.9, 0), (2.0, 1.8, 0.5))
        for k in range(6):
            f.box("paint_white", (-0.75 + k * 0.3, 1.4, 0.26), (0.16, 0.16, 0.02))
            f.box("red_light" if k % 2 else "screen", (-0.75 + k * 0.3, 1.1, 0.26), (0.04, 0.04, 0.01))
    f.box("paint_white", (HX0 + BRICK_T + 0.05, H_FLOOR + 1.5, -5.0), (0.1, 0.5, 0.4))
    f.box("metal_red", (HX0 + BRICK_T + 0.11, H_FLOOR + 1.5, -5.0), (0.01, 0.12, 0.04))
    for x, z in ((-7.5, -3.5), (-2.0, -3.5), (-7.5, -10.5), (-2.0, -10.5)):
        fur.tube_light(f, x, H_ROOF - 0.5, z, yaw=math.pi / 2, length=1.5, intensity=200_000.0, range_=9.0)
    f.sound((-4.5, 2.0, -7.0), "Boiler")
    # Coal barrows and a shovel by the gate.
    with f.at(-4.5, H_FLOOR, -2.0, 0.4):
        f.block("rust", (0, 0.45, 0), (0.7, 0.4, 1.0))
        f.tube("rubber", (-0.1, 0.18, 0.55), (0.1, 0.18, 0.55), 0.18, sides=8)
        f.box("coal", (0, 0.67, 0), (0.6, 0.06, 0.9))


def booth(f):
    """The operator's booth in the south-east corner: glazed, a desk, a kettle, the logbook."""
    x0, x1, z0, z1 = 0.0, HX1 - BRICK_T, -4.0, HZ1 - BRICK_T
    glass = Opening(0.3, 3.6, H_FLOOR + 1.0, H_FLOOR + 2.3)
    wall(f, (x0, z1), (x0, z0), H_FLOOR, H_FLOOR + 2.6, 0.12, [glass], outer="paint_cream",
         inner="paint_cream", ends=True)
    window(f, (x0, z1), (x0, z0), glass, 0.12, frame="paint_cream", pane="glass_clear", sill=None,
           inner_sill=None, mullions=2)
    wall(f, (x0, z0), (x1, z0), H_FLOOR, H_FLOOR + 2.6, 0.12, [Opening(0.5, 1.45, H_FLOOR, H_FLOOR + 2.0,
                                                                     True)],
         outer="paint_cream", inner="paint_cream", ends=True)
    f.door((x0 + 0.52, H_FLOOR + 0.01, z0), 0.0, "Plank")
    slab(f, x0, x1, z0, z1, H_FLOOR + 2.75, 0.15, top="concrete_dark", bottom="whitewash")
    with f.at(0, H_FLOOR, 0):
        fur.table(f, 1.8, -0.75, math.pi, w=1.4, d=0.6, top="paint_brown")
        fur.chair(f, 1.8, -1.4, 0.0)
        fur.cupboard(f, 2.2, 1.4, -3.85, 0.0, w=1.0)
    f.box("metal_grey", (1.4, H_FLOOR + 0.82, -0.75), (0.16, 0.2, 0.16))  # the kettle
    f.box("paper", (2.0, H_FLOOR + 0.76, -0.8), (0.3, 0.02, 0.4))  # the logbook
    f.box("paper", (x1 - 0.01, H_FLOOR + 1.7, -2.0), (0.01, 0.6, 0.45))  # a calendar
    fur.bare_bulb(f, 1.3, H_FLOOR + 2.5, -2.0, intensity=110_000.0, range_=5.0)


def coal_store(f):
    """The coal store against the hall's east side: walls of concrete, a roof on columns, open to
    the south, a heap inside and one outside against its east wall (the way up to its roof)."""
    x0, x1, z0, z1 = HX1, 11.0, -10.0, 0.0
    top = 4.0
    wall(f, (x1, z1), (x1, z0), 0.0, top - 0.25, 0.3, outer="concrete", inner="soot", ends=True)
    wall(f, (x1, z0 + 0.15), (x0, z0 + 0.15), 0.0, top - 0.25, 0.3, outer="concrete", inner="soot")
    for x in (x0 + 2.6, x0 + 5.3):
        f.block("concrete", (x, (top - 0.25) / 2, z1 - 0.2), (0.35, top - 0.25, 0.35))
    # Flush with the east wall: a lip over the heap would stop whoever climbs from it.
    slab(f, x0 - 0.1, x1 + 0.15, z0 - 0.1, z1 + 0.3, top, 0.25, top="soot", bottom="concrete_dark",
         sides="concrete")
    f.box("snow", ((x0 + x1) / 2, top + 0.05, (z0 + z1) / 2), (x1 - x0 + 0.2, 0.08, z1 - z0 + 0.3),
          hide=("bottom",))
    slab(f, x0, x1 - 0.15, z0 + 0.3, z1, 0.05, 0.2, top="soot")
    heap(f, 7.0, -5.5, 3.2, 1.8)
    # Outside, against the east wall: from its top, the store's roof is within reach of a climb
    # from standing, at the size the fixtures are built (the kit's SCALE).
    heap(f, 11.75, -4.5, 2.5, 2.35, snow=True, wall=11.18)
    f.perch((x1, top + 0.1, z1))


def heap(f, x, z, radius, height, snow=False, wall=None):
    """A heap of coal: a mound to look at, tiers to walk up (each one a curb's height). Against a
    `wall` (its x), it is cut flat there."""
    sides = 9
    clip = -1e9 if wall is None else wall - x
    with f.at(x, 0, z):
        rng = random.Random(int(x * 10 + z))
        ring = [(max(clip, radius * rng.uniform(0.85, 1.1) * math.cos(a)), radius * rng.uniform(0.85, 1.1) * math.sin(a))
                for a in (k * math.tau / sides for k in range(sides))]
        points = [(px, 0.0, pz) for px, pz in ring] + [(0.0, height, 0.0)]
        faces = [(k, sides, (k + 1) % sides) for k in range(sides)]
        f.mesh("coal", points, faces)
        if snow:
            cap = [(px * 0.45, height * 0.55 + 0.02, pz * 0.45) for px, pz in ring] + [(0.0, height + 0.03, 0.0)]
            f.mesh("snow", cap, faces)
        # Walked as a slope rising westwards to its top (against the wall, if it leans on one).
        west = max(-radius * 0.15, clip)
        length = radius * 0.85 + (0.0 - west)
        f.slope(((west + radius * 0.85) / 2, height / 2 - 0.4, 0), (length, 0.8, radius * 1.2), math.pi,
                height - 0.2)
        f.solid(((west + radius * 0.85) / 2, (height / 2 - 0.8) / 2, 0), (length, max(height / 2 - 0.8, 0.1),
                                                                     radius * 1.2))


def fire_escape(f):
    """Steel stairs up the west front to the roof: three flights in two lanes, landings between,
    the last one level with the parapet. The way up."""
    lanes = (HX0 - 0.55, HX0 - 1.55)
    # From the ground (outside: not the hall's floor).
    flights = [(0.0, 2.85, -0.6, -1, 0), (2.85, 5.55, -6.0, 1, 1), (5.55, H_ROOF + 0.6, -0.6, -1, 0)]
    for low, high, z, direction, lane in flights:
        risers = int(math.ceil((high - low) / 0.2))
        run = 5.4 / risers
        yaw = math.pi / 2 if direction < 0 else -math.pi / 2
        x = lanes[lane]
        stairs(f, (x, low, z), yaw, 0.95, risers, mat="metal_dark", rise=(high - low) / risers, run=run,
               soffit=None)
        outer = x - 0.5 if lane == 1 else x + 0.0
        if lane == 1:
            railing(f, (outer, z), (outer, z + direction * 5.4), low, height=1.0, rise=high - low,
                    mat="metal_dark", rail="metal_dark", posts=1.35)
    # The rail between the lanes stops bodies, not shots.
    f.clip((HX0 - 1.05, (H_ROOF + 1.6) / 2, -3.3), (0.08, H_ROOF + 1.6, 5.4))
    for y, z0, z1 in ((2.85, -7.0, -6.0), (5.55, -0.6, 0.4), (H_ROOF + 0.6, -7.0, -6.0)):
        f.block("metal_dark", (HX0 - 1.05, y - 0.05, (z0 + z1) / 2), (2.0, 0.1, z1 - z0))
        railing(f, (HX0 - 2.05, z0), (HX0 - 2.05, z1), y, height=1.0, mat="metal_dark", rail="metal_dark")
        # Across the landing's far end.
        end = z0 if z0 < -1.0 else z1
        railing(f, (HX0 - 2.05, end), (HX0 - 0.05, end), y, height=1.0, mat="metal_dark", rail="metal_dark")
    # The posts it stands on.
    for x in (HX0 - 0.1, HX0 - 2.0):
        for z in (-6.9, -6.1, 0.3):
            f.box("metal_dark", (x, (H_ROOF + 0.6) / 2, z), (0.08, H_ROOF + 0.6, 0.08))


def chimney(f, x, z):
    """The chimney: brick, tapering, 40 m, banded with iron, red lights for the aeroplanes; the
    flue joins it to the hall."""
    height = 40.0
    with f.at(x, 0, z):
        f.block("concrete", (0, 1.0, 0), (4.6, 2.0, 4.6))
        f.cylinder("brick", (0, 2.0, 0), 2.0, height - 2.0, sides=12, top_radius=1.2, solid=True)
        f.cylinder("soot", (0, height - 0.6, 0), 1.22, 0.6, sides=12, top_radius=1.25, caps=(False, True))
        for y in range(5, int(height), 5):
            r = 2.0 - 0.8 * (y - 2.0) / (height - 2.0)
            f.cylinder("metal_dark", (0, y, 0), r + 0.03, 0.15, sides=12, caps=(False, False))
        # The iron rungs up its south side, and the lights.
        for y in range(3, int(height) - 1):
            r = 2.0 - 0.8 * (y - 2.0) / (height - 2.0)
            f.box("metal_dark", (0, y, r + 0.12), (0.5, 0.04, 0.04))
        for y in (20.0, height - 1.0):
            r = 2.0 - 0.8 * (y - 2.0) / (height - 2.0)
            for angle in (0.0, math.pi / 2, math.pi, 3 * math.pi / 2):
                f.box("red_light", ((r + 0.1) * math.sin(angle), y, (r + 0.1) * math.cos(angle)),
                      (0.2, 0.2, 0.2))
        f.perch((0, height, 1.2))
        f.perch((0.9, height, -0.9))
    # The flue: a brick duct from the hall's north wall.
    length = HZ0 - z - 2.0
    f.block("brick", (x, 1.8, HZ0 - length / 2), (1.6, 3.6, length))
    f.box("snow", (x, 3.65, HZ0 - length / 2), (1.6, 0.08, length), hide=("bottom",))


# --- Heating pipes ------------------------------------------------------------------------------


def pipe_pair(f, a, b, y, supports=True):
    """Two insulated pipes side by side from `a` to `b` (x, z), on concrete posts: what bodies walk
    on is their flat top, wrapped in tin."""
    dx, dz = b[0] - a[0], b[1] - a[1]
    length = math.hypot(dx, dz)
    yaw = math.atan2(-dz, dx)
    with f.at(a[0], 0, a[1], yaw):
        for side in (-0.32, 0.32):
            f.tube("corrugated", (0, y, side), (length, y, side), 0.3, sides=8)
            f.box("snow", (length / 2, y + 0.3, side), (length, 0.05, 0.3), hide=("bottom",))
        f.solid((length / 2, y, 0), (length, 0.6, 1.25))
        # Tin bands every few meters, and the posts under them.
        for k in range(int(length / 3.0) + 1):
            u = min(k * 3.0, length)
            for side in (-0.32, 0.32):
                f.tube("metal_grey", (u - 0.04, y, side), (u + 0.04, y, side), 0.31, sides=8)
            if supports:
                f.block("concrete", (u, (y - 0.3) / 2, 0), (0.3, y - 0.3, 1.0))
                f.box("metal_dark", (u, y - 0.32, 0), (0.4, 0.06, 1.3))


def pipe_run():
    """A run of heating pipes, 12 m long, at a man's height: insulated, tinned, on posts."""
    f = Fixture("pipe_run")
    pipe_pair(f, (-6.0, 0.0), (6.0, 0.0), 1.2)
    return f


def pipe_arch():
    """The heating pipes rising over the road on a frame of steel, 5 m up: a bridge to walk across
    for who dares, its sides of plain rail."""
    f = Fixture("pipe_arch")
    span = 12.0
    high = 5.2
    pipe_pair(f, (-span / 2, 0.0), (span / 2, 0.0), high, supports=False)
    for x in (-span / 2, span / 2):
        for z in (-0.6, 0.6):
            f.box("metal_red", (x, high / 2, z), (0.25, high, 0.25), solid=True)
        f.box("metal_red", (x, high - 0.4, 0), (0.25, 0.25, 1.45))
        # Up and down: the pipes drop to the ground on both sides.
        for side in (-0.32, 0.32):
            f.tube("corrugated", (x, 1.2, side), (x, high, side), 0.3, sides=8)
        f.solid((x + math.copysign(0.4, x), 2.0, 0), (0.6, 4.0, 1.25))
    for x in (-span / 2 + 0.5, span / 2 - 0.5):
        f.box("metal_red", (x, high + 0.65, -0.62), (0.05, 1.0, 0.05))
        f.box("metal_red", (x, high + 0.65, 0.62), (0.05, 1.0, 0.05))
    for z in (-0.62, 0.62):
        f.box("metal_red", (0, high + 1.1, z), (span - 1.0, 0.05, 0.05))
    # A warning: low clearance, 4.5 m.
    f.box("paint_white", (0, high - 0.75, 0.7), (1.0, 0.5, 0.02))
    f.text("metal_red", "4,5 м", (0, high - 0.88, 0.72), 0.22, depth=0.004)
    f.perch((0, high + 0.3, 0))
    return f


FIXTURES = {
    "boiler_house": boiler_house,
    "pipe_run": pipe_run,
    "pipe_arch": pipe_arch,
}


# --- The tunnel ---------------------------------------------------------------------------------
# Origin: the middle of the road at the portal's face; the tunnel goes into the mountain along -z.
# The ground must be at the origin's height under it (|x| < 5 m, from the portal to 32.5 m in),
# and at the height of its rock cap (16 m) beside that: every slope of it is then inside the rock.
T_HALF = 5.0  # half the width inside
T_WALL = 4.2  # height of its walls, where the vault starts
T_VAULT = 2.4  # how high the vault rises over them
T_LENGTH = 30.0
CAP = 16.0


def tunnel():
    """The road tunnel to the mine, 1977: a portal of concrete in a rock face, wing walls, the bore
    lit by sodium lamps, a telephone in a niche, a lorry left where the rock fell and closed it."""
    f = Fixture("tunnel")
    rng = random.Random(1977)
    length = T_LENGTH
    # The bore: walls, the vault (a few flat panels), the road between two raised walkways.
    for side in (-1, 1):
        x = side * (T_HALF + 1.25)
        f.block("concrete", (x, T_WALL / 2, -length / 2), (2.5, T_WALL, length))
        f.box("concrete_dark", (side * (T_HALF - 0.01), 0.6, -length / 2), (0.02, 1.2, length))
        # Walkways a curb high: walked onto, not climbed.
        f.block("concrete_dark", (side * (T_HALF - 0.5), 0.09, -length / 2), (1.0, 0.18, length))
    segments = 5
    for k in range(segments):
        a0, a1 = math.pi * k / segments, math.pi * (k + 1) / segments
        p0 = (T_HALF * math.cos(a0), T_WALL + T_VAULT * math.sin(a0))
        p1 = (T_HALF * math.cos(a1), T_WALL + T_VAULT * math.sin(a1))
        mid = ((p0[0] + p1[0]) / 2, (p0[1] + p1[1]) / 2)
        width = math.hypot(p1[0] - p0[0], p1[1] - p0[1])
        roll = math.atan2(p1[1] - p0[1], p1[0] - p0[0])
        normal = (-math.sin(roll), math.cos(roll))
        f.box("concrete", (mid[0] + normal[0] * 0.25, mid[1] + normal[1] * 0.25, -length / 2),
              (width + 0.05, 0.5, length), tilt=(0, roll))
    f.solid((0, T_WALL + T_VAULT / 2 + 0.6, -length / 2), (2 * T_HALF, T_VAULT + 1.2, length))
    f.box("asphalt", (0, 0.01, -length / 2), (2 * T_HALF - 2.0, 0.02, length), hide=("bottom",))
    f.box("paint_white", (0, 0.025, -length / 2), (0.12, 0.01, length), hide=("bottom",))
    # Lamps along the walls, a cable tray, the niche with its telephone.
    for k in range(5):
        z = -3.0 - k * 6.0
        side = 1 if k % 2 else -1
        f.box("metal_grey", (side * (T_HALF - 0.12), 3.6, z), (0.25, 0.2, 0.6))
        f.box("sodium", (side * (T_HALF - 0.24), 3.53, z), (0.02, 0.1, 0.5))
        f.lamp((side * (T_HALF - 1.0), 3.4, z), "Sodium", 300_000.0, 11.0)
    for side in (-1, 1):
        f.box("metal_dark", (side * (T_HALF - 0.08), 2.6, -length / 2), (0.15, 0.08, length))
    with f.at(-T_HALF, 0, -13.0):
        f.box("paint_white", (0.02, 1.6, 0), (0.02, 0.8, 1.0))
        f.box("metal_red", (0.05, 1.5, 0), (0.08, 0.4, 0.3))
        f.text("metal_red", "SOS", (0.04, 2.1, 0), 0.25, yaw=math.pi / 2, depth=0.004)
    # The rock fall: boulders to the vault, and a clip behind them.
    for k in range(18):
        size = rng.uniform(1.2, 3.0)
        x = rng.uniform(-T_HALF + 0.5, T_HALF - 0.5)
        y = rng.uniform(0.3, T_WALL + 1.0)
        z = -length + rng.uniform(0.5, 4.0)
        f.box("rock", (x, y, z), (size, size * 0.8, size), yaw=rng.uniform(0, 3), tilt=(rng.uniform(-0.4, 0.4),
                                                                                    rng.uniform(-0.4, 0.4)))
    f.solid((0, (T_WALL + T_VAULT) / 2, -length + 2.4), (2 * T_HALF, T_WALL + T_VAULT, 3.6))
    f.box("soot", (0, (T_WALL + T_VAULT) / 2, -length + 0.4), (2 * T_HALF, T_WALL + T_VAULT, 0.1))
    f.clip((0, 5.0, -length + 2.0), (2 * T_HALF, 10.0, 2.0))
    # The lorry: a GAZ-53, its cab and its bed, stopped by the boulders, its door open.
    with f.at(1.8, 0, -length + 8.0, 0.08):
        f.block("metal_dark", (0, 0.55, 0), (2.2, 0.5, 6.2))
        f.block("needles", (0, 1.45, 2.3), (2.2, 1.3, 1.6))
        f.box("needles", (0, 1.0, 3.3), (2.0, 0.8, 0.5))
        f.box("glass", (0, 1.75, 3.11), (1.9, 0.6, 0.01), hide=("top", "bottom"))
        f.block("planks_grey", (0, 1.3, -1.0), (2.3, 0.9, 4.0))
        f.box("fabric_green", (0, 1.8, -1.0), (2.35, 0.1, 4.05))
        for sz in (2.4, -0.6, -2.0):
            for sx in (-1, 1):
                f.tube("rubber", (sx * 0.95, 0.48, sz), (sx * 1.2, 0.48, sz), 0.48, sides=10)
        f.box("bulb", (0.75, 1.0, 3.56), (0.2, 0.15, 0.02))
        f.box("needles", (1.2, 1.4, 2.2), (0.06, 1.0, 0.9), yaw=-0.9)
    # The portal: a concrete face with its year, the wing walls, the rock face round it.
    face = 1.0
    span = T_HALF + 4.0
    top = T_WALL + T_VAULT + 3.6
    for side in (-1, 1):
        f.block("concrete", (side * (T_HALF + 2.0), top / 2, face / 2), (4.0, top, face))
    f.block("concrete", (0, (T_WALL + T_VAULT + top) / 2 + 0.3, face / 2), (2 * T_HALF, top - T_WALL - T_VAULT - 0.6,
                                                                         face))
    for k in range(segments):
        a0, a1 = math.pi * k / segments, math.pi * (k + 1) / segments
        p0 = (T_HALF * math.cos(a0), T_WALL + T_VAULT * math.sin(a0))
        p1 = (T_HALF * math.cos(a1), T_WALL + T_VAULT * math.sin(a1))
        corners = [(p0[0], p0[1], face), (p1[0], p1[1], face), (p1[0], T_WALL + T_VAULT + 0.6, face),
                   (p0[0], T_WALL + T_VAULT + 0.6, face)]
        f.polygon("concrete", corners if p0[0] > p1[0] else list(reversed(corners)))
    f.box("concrete_dark", (0, top + 0.25, face / 2), (2 * span + 0.4, 0.5, face + 0.4))
    f.clip((0, top + 10.0, face / 2), (2 * span + 0.4, 20.0, face + 0.8))
    f.box("snow", (0, top + 0.53, face / 2), (2 * span + 0.3, 0.08, face + 0.3), hide=("bottom",))
    f.text("concrete_dark", "1977", (0, T_WALL + T_VAULT + 1.0, face + 0.01), 0.9, depth=0.08)
    with f.at(0, T_WALL + T_VAULT + 2.4, face + 0.02):
        for k in range(5):
            angle = k * math.tau / 5
            f.box("metal_red", (0.3 * math.sin(angle), 0.3 * math.cos(angle), 0), (0.25, 0.6, 0.06),
                  tilt=(0, -angle))
    for side in (-1, 1):
        f.box("metal_grey", (side * 3.5, T_WALL + T_VAULT + 0.9, face + 0.3), (0.5, 0.35, 0.4))
        f.box("sodium", (side * 3.5, T_WALL + T_VAULT + 0.75, face + 0.45), (0.4, 0.05, 0.3))
        f.lamp((side * 3.5, T_WALL + T_VAULT + 0.4, face + 2.0), "Sodium", 480_000.0, 16.0)
        # A wing wall, sloping down from the face: it holds the cut in the mountain.
        with f.at(side * span, 0, face, side * 0.5):
            for k in range(4):
                h = top - k * 2.2
                f.block("concrete", (side * (1.0 + k * 2.0), h / 2, 0), (2.0, h, 1.0))
                f.box("snow", (side * (1.0 + k * 2.0), h + 0.04, 0), (2.0, 0.08, 1.0), hide=("bottom",))
                # No room to stand on it: each step is within a climb of the next, up the mountain.
                f.clip((side * (1.0 + k * 2.0), h + 10.0, 0), (2.0, 20.0, 1.4))
    # The rock: the mountain's face above and beside the portal, and the cap over the bore.
    for k in range(14):
        size = rng.uniform(3.0, 7.0)
        x = rng.uniform(-span - 4.0, span + 4.0)
        y = rng.uniform(top - 1.0, CAP + 2.0)
        z = rng.uniform(-6.0, -0.5)
        f.box("rock", (x, y, z), (size * 1.4, size, size), yaw=rng.uniform(-0.5, 0.5),
              tilt=(rng.uniform(-0.3, 0.3), rng.uniform(-0.3, 0.3)))
    f.block("rock", (0, (T_WALL + T_VAULT + 1.2 + CAP) / 2, -length / 2 - 2.0),
            (2 * (T_HALF + 3.0), CAP - T_WALL - T_VAULT - 1.2, length + 4.0))
    f.box("snow", (0, CAP + 0.05, -length / 2 - 2.0), (2 * (T_HALF + 3.0) - 0.2, 0.1, length + 3.8),
          hide=("bottom",))
    f.sound((0, 3.0, -15.0), "Draught")
    f.perch((0, top + 0.6, face / 2))
    return f


FIXTURES["tunnel"] = tunnel
