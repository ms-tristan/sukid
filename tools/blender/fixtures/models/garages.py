"""The garage cooperative: eight garages in a row, built into the slope (their roofs are level with
the ground behind them), and under that ground, the civil defence shelter nobody remembers.

Garage 3 is open: a Zhiguli over its inspection pit, and at the end of the pit a low steel door.
Crouch through it: a passage, stairs down, the blast door, the shelter (bunks, a radio room, an
armoury, the ventilation), and an emergency stair up to a hatch on top of the slope. Garage 6 is a
workshop.

Origin: the middle of the row's front, on the ground; the gates face +z. Placed with its origin on
a node of the map's terrain grid (2.5 m), the ground must be at the origin's height from the front
to 7.5 m behind it, dug 3.5 m down under the shelter (x -10..0, z -15..-2.5), and at least as high
as the roofs from 10 m behind: every slope of the ground is then under a floor or in the earth.
"""

import math
import random

from arch import Opening, slab, stairs, subtract, wall
from kit import Fixture
from models import furniture as fur

GARAGE_W = 3.4
DEPTH = 6.25
COUNT = 8
ROOF = 2.6  # underside of the roofs
TOP = 2.85  # top of the roofs and of the slope behind
BACK = -17.6  # the earth behind reaches this far
FLOOR = -3.2  # the shelter's floor
CEIL = -0.6  # the shelter's ceilings
DIG = -3.5  # the dug ground
EARTH = -0.13  # where the garages' floors begin, and the earth above the shelter
PIT = (-5.6, -4.6, -5.6, -3.0)  # x0, x1, z0, z1 of garage 3's pit
PIT_FLOOR = -1.4
ROW = COUNT * GARAGE_W / 2

# The shelter's cavities, carved out of the earth: x0, x1, z0, z1, floor, ceiling, walls (lower,
# upper). Doorways are cavities too: where one meets another, there's an opening.
GREEN, WHITE, BARE = ("paint_green", "whitewash"), ("whitewash", "whitewash"), ("concrete_dark",) * 2
CAVITIES = {
    "pit": (PIT[0], PIT[1], PIT[2], PIT[3], PIT_FLOOR, 0.02, BARE),
    "hatch": (PIT[0], PIT[1], -5.8, -5.6, PIT_FLOOR, PIT_FLOOR + 1.27, BARE),
    "crawl": (-5.6, -4.6, -6.95, -5.8, PIT_FLOOR, -0.15, BARE),
    "stair": (-5.7, -4.5, -10.0, -6.9, FLOOR, -0.15, BARE),
    "airlock": (-5.9, -4.3, -11.3, -9.95, FLOOR, CEIL, GREEN),
    "hall": (-9.8, -6.1, -13.6, -6.7, FLOOR, CEIL, GREEN),
    "vent": (-5.9, -4.3, -13.6, -11.45, FLOOR, CEIL, WHITE),
    "radio": (-4.15, -0.7, -11.3, -6.7, FLOOR, CEIL, GREEN),
    "armoury": (-4.15, -0.7, -14.8, -11.45, FLOOR, CEIL, WHITE),
    "escape": (-9.8, -3.0, -14.8, -13.75, FLOOR, TOP + 2.2, BARE),
    # Doorways.
    "blast": (-6.1, -5.9, -11.2, -10.05, FLOOR, FLOOR + 2.0, BARE),
    "to radio": (-4.3, -4.15, -11.15, -10.1, FLOOR, FLOOR + 2.0, BARE),
    "to vent": (-5.6, -4.6, -11.45, -11.3, FLOOR, FLOOR + 2.0, BARE),
    "to armoury": (-3.4, -2.5, -11.45, -11.3, FLOOR, FLOOR + 2.0, BARE),
    "to escape": (-9.6, -8.6, -13.75, -13.6, FLOOR, FLOOR + 2.0, BARE),
}
# Cavities open to what is above them.
OPEN_TOP = {"pit", "escape"}


def garage(f, rng, index, x):
    """One garage: brick walls, a flat roof, a gate of two leaves. Each owner built his own."""
    brick = "brick" if index % 3 != 1 else "brick_white"
    w, d = GARAGE_W, DEPTH
    x0, x1 = x - w / 2, x + w / 2
    # Side walls are shared: each garage draws its west one, the last one its east one too.
    wall(f, (x0, 0.0), (x0, -d), EARTH, ROOF, 0.25, outer=brick, inner="concrete_dark", ends=True)
    if index == COUNT - 1:
        wall(f, (x1, -d), (x1, 0.0), EARTH, ROOF, 0.25, outer=brick, inner="concrete_dark", ends=True)
    wall(f, (x1, -d + 0.125), (x0, -d + 0.125), EARTH, ROOF, 0.25, outer=brick, inner="concrete_dark")
    gate = Opening(0.25, w - 0.5, 0.0, 2.32, passable=True)
    wall(f, (x0 + 0.125, -0.125), (x1 - 0.125, -0.125), EARTH, ROOF, 0.25, [gate], outer=brick,
         inner="concrete_dark", reveal="concrete")
    # The roof: a slab, tar, snow, a lip over the gate.
    slab(f, x0 - 0.12, x1 + 0.12, -d - 0.05, 0.25, TOP - 0.05, TOP - 0.05 - ROOF, top="soot",
         bottom="concrete_dark", sides="concrete")
    f.box("snow", (x, TOP + 0.03, -d / 2 + 0.1), (w + 0.2, 0.1, d + 0.25), hide=("bottom",))
    f.perch((x, TOP + 0.08, 0.2))
    # The floor, its own: some of it lies over the dug ground of the shelter.
    holes = [PIT] if index == 2 else []
    slab(f, x0 + 0.125, x1 - 0.125, -d + 0.25, -0.25, 0.02, 0.02 - EARTH, top="concrete_dark",
         holes=holes)
    f.block("concrete", (x, 0.0, 0.18), (w - 0.2, 0.04, 0.4))
    # The gate, opening outwards: two leaves, the left one hung the other way.
    locked = index not in (2, 5)
    f.door((x0 + 0.38, 0.02, -0.125), 0.0, "Garage", locked, reverse=True)
    f.door((x1 - 0.38, 0.02, -0.125), math.pi, "Garage", locked)
    f.box("concrete_dark", (x, 2.45, 0.01), (w - 0.6, 0.12, 0.04))
    f.text("paint_white", f"{index + 12}", (x, 2.42, 0.032), 0.1, depth=0.004)
    # Snow drifted against the gates nobody opened this winter.
    if locked and rng.random() < 0.7:
        f.box("snow", (x + rng.uniform(-0.4, 0.4), 0.12, 0.6), (rng.uniform(1.4, 2.6), 0.26, 0.6))


def zhiguli(f, x, z, yaw=0.0, colour="paint_cream", bonnet_up=False, snowed=True):
    """A VAZ-2101 saloon, boxy as the Fiat it came from, on its wheels."""
    with f.at(x, 0, z, yaw):
        f.block(colour, (0, 0.62, 0), (1.6, 0.56, 4.05))
        f.box(colour, (0, 1.12, -0.25), (1.42, 0.5, 2.1))
        f.solid((0, 1.12, -0.25), (1.42, 0.5, 2.1))
        for side in (-1, 1):
            f.box("glass", (side * 0.715, 1.13, -0.25), (0.01, 0.38, 1.9), hide=("top", "bottom"))
        f.box("glass", (0, 1.12, 0.84), (1.3, 0.42, 0.01), tilt=(0.5, 0), hide=("top", "bottom"))
        f.box("glass", (0, 1.12, -1.33), (1.3, 0.4, 0.01), tilt=(-0.4, 0), hide=("top", "bottom"))
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.tube("rubber", (sx * 0.7, 0.31, sz * 1.25), (sx * 0.86, 0.31, sz * 1.25), 0.31, sides=10)
        f.box("metal_grey", (0, 0.5, 2.04), (1.62, 0.12, 0.08))
        f.box("metal_grey", (0, 0.5, -2.04), (1.62, 0.12, 0.08))
        for side in (-1, 1):
            f.box("bulb", (side * 0.58, 0.72, 2.03), (0.18, 0.12, 0.02))
            f.box("red_light", (side * 0.62, 0.72, -2.03), (0.12, 0.12, 0.02))
        if bonnet_up:
            f.box(colour, (0, 1.4, 1.5), (1.5, 0.03, 1.0), tilt=(-1.1, 0))
            f.box("metal_dark", (0, 0.9, 1.45), (1.3, 0.05, 1.0))
        if snowed:
            f.box("snow", (0, 1.4, -0.25), (1.4, 0.06, 2.05), hide=("bottom",))
            f.box("snow", (0, 0.93, 1.5), (1.55, 0.05, 1.0), hide=("bottom",))
            f.box("snow", (0, 0.93, -1.65), (1.55, 0.05, 0.7), hide=("bottom",))


def garage_three(f):
    """The open garage over the shelter: its pit, the low door at the pit's end; the car pulled out
    into the lane, its bonnet up."""
    x = -5.1
    x0, x1, z0, z1 = PIT
    # Steps down at the pit's south end, walked as a slope.
    for k in range(4):
        top = -(k + 1) * 0.3
        f.box("concrete_dark", ((x0 + x1) / 2, (top + PIT_FLOOR) / 2, z1 - 0.13 - k * 0.26),
              (x1 - x0, top - PIT_FLOOR, 0.26))
    f.slope(((x0 + x1) / 2, (PIT_FLOOR - 0.15) / 2 - 0.15, z1 - 0.65), (1.3, 0.3, x1 - x0), -math.pi / 2,
            -PIT_FLOOR + 0.15)
    f.door((x0, PIT_FLOOR + 0.02, -5.7), 0.0, "Hatch")
    zhiguli(f, x + 0.4, 3.6, 0.08, colour="paint_cream", bonnet_up=True)
    with f.at(-3.9, 0.0, -5.5):
        f.block("metal_red", (0, 0.4, 0), (0.6, 0.8, 0.4))
        for k in range(3):
            f.box("metal_dark", (0, 0.2 + k * 0.25, 0.205), (0.5, 0.02, 0.01))
    for k in range(2):
        f.tube("rubber", (-6.3, k * 0.2, -5.4), (-6.3, (k + 1) * 0.2, -5.4), 0.3, sides=10)
    f.solid((-6.3, 0.2, -5.4), (0.6, 0.4, 0.6))
    # An engine on a stand, where the car stood.
    with f.at(-3.95, 0, -2.2):
        f.box("metal_dark", (0, 0.35, 0), (0.08, 0.7, 0.08))
        f.block("metal_grey", (0, 0.85, 0), (0.6, 0.5, 0.55))
    fur.bare_bulb(f, x, ROOF - 0.3, -3.0, intensity=150_000.0, range_=6.0)


def garage_six(f):
    """The workshop: a bench of tools, tyres, a motorcycle with its sidecar under a tarpaulin."""
    x = 5.1
    with f.at(x, 0, -5.55):
        f.block("wood_dark", (0, 0.45, 0), (2.4, 0.9, 0.7))
        f.box("planks", (0, 0.92, 0), (2.5, 0.06, 0.75))
        f.box("metal_dark", (-0.9, 1.0, 0.1), (0.2, 0.12, 0.12))
        f.box("planks_grey", (0, 1.5, -0.33), (2.4, 1.1, 0.04))
        for k in range(6):
            f.box("metal_grey", (-1.0 + k * 0.4, 1.55, -0.29), (0.05, 0.4, 0.02), yaw=0.2 * k)
    for k in range(3):
        f.tube("rubber", (x + 1.2, k * 0.22, -3.2), (x + 1.2, (k + 1) * 0.22, -3.2), 0.33, sides=10)
    f.solid((x + 1.2, 0.33, -3.2), (0.7, 0.66, 0.7))
    with f.at(x - 0.6, 0, -2.9, 0.1):
        f.block("fabric_green", (0, 0.55, 0), (1.5, 1.1, 2.2))
        f.box("fabric_green", (0, 1.1, 0), (1.55, 0.06, 2.25))
        f.tube("rubber", (-0.1, 0.32, 1.05), (0.1, 0.32, 1.05), 0.32, sides=10)
    fur.bare_bulb(f, x, ROOF - 0.3, -3.0, intensity=150_000.0, range_=6.0)
    f.sound((x - 1.0, 1.4, -5.6), "Radio")


def carve(f):
    """The shelter's cavities: each face looking into one, with openings where another meets it,
    and the earth around them, solid."""
    items = list(CAVITIES.items())
    for name, (x0, x1, z0, z1, floor, ceiling, (lower, upper)) in items:
        others = [c for n, c in items if n != name]
        w, d = x1 - x0, z1 - z0
        cx, cz = (x0 + x1) / 2, (z0 + z1) / 2
        if name not in ("stair", "escape", "hatch"):
            f.box("concrete_dark", (cx, floor - 0.05, cz), (w, 0.1, d),
                  hide=("bottom", "north", "south", "west", "east"))
        if name not in OPEN_TOP:
            f.box(upper, (cx, ceiling + 0.05, cz), (w, 0.1, d), hide=("top", "north", "south", "west", "east"))
        # Each wall: (coordinate along it from, to), where it stands, which face looks in.
        sides = (
            ("north", x0, x1, lambda o: o[2] < z0 + 0.01 and o[3] > z0 - 0.01, lambda o: (o[0], o[1]),
             lambda a, b: ((a + b) / 2, z0 - 0.05), lambda length: (length, 0.1), "south"),
            ("south", x0, x1, lambda o: o[3] > z1 - 0.01 and o[2] < z1 + 0.01, lambda o: (o[0], o[1]),
             lambda a, b: ((a + b) / 2, z1 + 0.05), lambda length: (length, 0.1), "north"),
            ("west", z0, z1, lambda o: o[0] < x0 + 0.01 and o[1] > x0 - 0.01, lambda o: (o[2], o[3]),
             lambda a, b: (x0 - 0.05, (a + b) / 2), lambda length: (0.1, length), "east"),
            ("east", z0, z1, lambda o: o[1] > x1 - 0.01 and o[0] < x1 + 0.01, lambda o: (o[2], o[3]),
             lambda a, b: (x1 + 0.05, (a + b) / 2), lambda length: (0.1, length), "west"),
        )
        for _, u0, u1, meets, span, place, size, face in sides:
            holes = []
            for o in others:
                a, b = span(o)
                if meets(o) and min(b, u1) - max(a, u0) > 0.05:
                    holes.append((max(a, u0), min(b, u1), max(floor, o[4]), min(ceiling, o[5])))
            mid = min(floor + 1.5, ceiling)
            for low, high, mat in ((floor, mid, lower), (mid, ceiling, upper)):
                for a, b, y0, y1 in subtract(u0, u1, low, high, holes):
                    px, pz = place(a, b)
                    sx, sz = size(b - a)
                    keep = {"north", "south", "west", "east", "top", "bottom"} - {face}
                    f.box(mat, (px, (y0 + y1) / 2, pz), (sx, y1 - y0, sz), hide=tuple(keep))
    # The earth around the shelter's level, and under and over each cavity.
    plans = [(c[0], c[1], c[2], c[3]) for c in CAVITIES.values()]
    for a, b, c, d in subtract(-11.5, 1.5, -15.5, -2.6, plans):
        f.solid(((a + b) / 2, (DIG + EARTH) / 2, (c + d) / 2), (b - a, EARTH - DIG, d - c))
    for x0, x1, z0, z1, floor, ceiling, _ in CAVITIES.values():
        if floor > DIG + 0.01:
            f.solid(((x0 + x1) / 2, (DIG + floor) / 2, (z0 + z1) / 2), (x1 - x0, floor - DIG, z1 - z0))
        if ceiling < EARTH - 0.01:
            f.solid(((x0 + x1) / 2, (ceiling + EARTH) / 2, (z0 + z1) / 2),
                    (x1 - x0, EARTH - ceiling, z1 - z0))


def earth(f):
    """The slope behind the garages, over the shelter, its top level with their roofs."""
    escape = CAVITIES["escape"]
    for a, b, c, d in subtract(-ROW, ROW, BACK, -DEPTH, [escape[:4]]):
        f.box("snow", ((a + b) / 2, (EARTH + TOP) / 2, (c + d) / 2), (b - a, TOP - EARTH, d - c),
              hide=("bottom", "south", "west", "east"))
        f.solid(((a + b) / 2, (EARTH + TOP) / 2, (c + d) / 2), (b - a, TOP - EARTH, d - c))
    # Concrete walls hold the slope at both ends of the row.
    for x in (-ROW - 0.15, ROW + 0.15):
        f.block("concrete_dark", (x, TOP / 2 - 0.2, (BACK - DEPTH) / 2 + 0.2),
                (0.3, TOP + 0.4, -BACK - DEPTH + 6.6))


def shelter(f):
    """What is in the shelter: the stair, the blast door, the hall, the vent room, the radio room,
    the armoury, and the emergency stair with its hatch."""
    carve(f)
    sx0, sx1, sz0, sz1 = CAVITIES["stair"][:4]
    steps = 11
    cz0 = CAVITIES["crawl"][2]
    stairs(f, ((sx0 + sx1) / 2, FLOOR, sz0 + 0.05), -math.pi / 2, sx1 - sx0, steps, mat="concrete",
           rise=(PIT_FLOOR - FLOOR) / steps, run=(cz0 - sz0 - 0.1) / steps, soffit=None)
    fur.bare_bulb(f, -5.1, -0.4, -7.6, intensity=60_000.0, range_=4.0)
    # The blast door, its frame, the shelter's number.
    f.door((-6.0, FLOOR + 0.01, -11.15), -math.pi / 2, "Blast", reverse=True)
    f.box("metal_green", (-5.88, FLOOR + 1.05, -10.62), (0.06, 2.2, 1.3))
    f.text("paint_white", "УБЕЖИЩЕ №7", (-5.1, FLOOR + 2.15, -9.97), 0.12, yaw=math.pi, depth=0.004)
    fur.bare_bulb(f, -5.1, CEIL - 0.25, -10.6, intensity=90_000.0, range_=5.0)
    f.door((-4.22, FLOOR + 0.01, -11.13), -math.pi / 2, "Plank")
    # The hall: bunks along the wall, a table, the portrait, a poster, a water tank, gas masks.
    with f.at(0, FLOOR, 0):
        for k in range(3):
            fur.bunk(f, -9.35, -12.6 + k * 2.1, 0.0, length=1.9, w=0.8)
        fur.table(f, -7.4, -9.0, math.pi / 2, w=2.0, d=0.8, top="planks")
        for side in (-1, 1):
            f.block("planks", (-7.4 + side * 0.65, 0.22, -9.0), (0.3, 0.45, 1.9))
        f.cylinder("metal_green", (-6.6, 0.0, -7.2), 0.4, 1.3, sides=10, solid=True)
    f.box("paper", (-6.11, FLOOR + 1.9, -8.6), (0.01, 0.55, 0.42))
    f.box("metal_red", (-6.12, FLOOR + 1.4, -12.0), (0.02, 0.7, 1.0))
    f.text("paint_white", "ГРАЖДАНСКАЯ", (-6.135, FLOOR + 1.55, -12.0), 0.08, yaw=-math.pi / 2, depth=0.004)
    f.text("paint_white", "ОБОРОНА", (-6.135, FLOOR + 1.4, -12.0), 0.08, yaw=-math.pi / 2, depth=0.004)
    for k in range(6):
        f.box("rubber", (-9.78, FLOOR + 1.65, -7.2 - k * 0.32), (0.05, 0.3, 0.2))
    for z in (-8.3, -11.8):
        fur.bare_bulb(f, -8.0, CEIL - 0.25, z, intensity=100_000.0, range_=6.0)
    f.sound((-8.0, FLOOR + 1.5, -10.0), "Drip")
    # The ventilation room: the hand-cranked fan, filters, a duct up.
    with f.at(-5.1, FLOOR, -12.8):
        f.block("metal_grey", (0, 0.6, -0.3), (1.2, 1.2, 0.8))
        f.tube("metal_dark", (0.4, 0.8, 0.1), (0.4, 0.8, 0.35), 0.03)
        f.box("metal_dark", (0.4, 0.95, 0.38), (0.05, 0.35, 0.05))
        f.tube("metal_grey", (0, 1.2, -0.3), (0, 2.6, -0.3), 0.25, sides=8)
    fur.bare_bulb(f, -5.1, CEIL - 0.25, -12.0, intensity=50_000.0, range_=3.5)
    # The radio room: sets on a desk, a map on the wall, a cabinet.
    with f.at(0, FLOOR, 0):
        fur.table(f, -2.4, -10.75, 0.0, w=2.4, d=0.7, top="paint_brown")
        fur.chair(f, -2.4, -10.0, math.pi)
        fur.wardrobe(f, -0.98, -7.6, -math.pi / 2, w=1.0, d=0.5, mat="metal_grey")
    for k in range(3):
        f.box("metal_dark" if k != 1 else "paint_cream", (-3.2 + k * 0.8, FLOOR + 0.95, -10.9),
              (0.6, 0.38, 0.38))
        f.box("screen" if k == 1 else "red_light", (-3.2 + k * 0.8, FLOOR + 1.0, -10.7), (0.08, 0.06, 0.01))
    f.box("paper", (-2.4, FLOOR + 1.8, -11.29), (1.6, 1.0, 0.01))
    fur.tube_light(f, -2.4, CEIL - 0.1, -9.0, intensity=110_000.0, range_=6.0)
    # The armoury: racks and crates (the map lays the rifle and the rounds in it).
    with f.at(0, FLOOR, 0):
        fur.shelves(f, -2.4, -14.55, 0.0, w=3.0, h=1.9, d=0.45, mat="metal_green",
                    goods=["metal_green", "planks"])
        fur.crate_stack(f, -3.7, -12.2, 0.0, mat="metal_green", count=2)
        fur.crate_stack(f, -1.2, -12.1, 0.3, mat="planks", count=1)
    fur.bare_bulb(f, -2.4, CEIL - 0.25, -13.2, intensity=90_000.0, range_=5.0)
    # The emergency stair, steep, up through the earth, its ceiling following its steps.
    ex0, ex1, ez0, ez1 = CAVITIES["escape"][:4]
    risers = 30
    rise = (TOP - FLOOR) / risers
    run = 0.2
    start_x = ex0 + 0.3
    stairs(f, (start_x, FLOOR, (ez0 + ez1) / 2), 0.0, ez1 - ez0, risers, mat="concrete", rise=rise,
           run=run, soffit=None)
    f.box("concrete_dark", ((ex0 + start_x) / 2, FLOOR - 0.05, (ez0 + ez1) / 2), (0.3, 0.1, ez1 - ez0),
          hide=("bottom",))
    first_open = risers
    for k in range(risers):
        x = start_x + (k + 0.5) * run
        bottom = FLOOR + (k + 1) * rise + 2.5
        if bottom < TOP - 0.05:
            f.block("concrete_dark", (x, (bottom + TOP) / 2, (ez0 + ez1) / 2), (run, TOP - bottom, ez1 - ez0),
                    mats={"top": "snow"})
        else:
            first_open = min(first_open, k)
    top_x = start_x + risers * run
    slab(f, top_x, ex1, ez0, ez1, TOP, 0.3, top="concrete_dark")
    # The hatch's head: a concrete box on the slope over the last steps, its steel door to the east.
    hx0, hx1 = start_x + first_open * run - 0.3, ex1 + 0.3
    wall(f, (hx0, ez1 + 0.15), (hx1, ez1 + 0.15), TOP - 0.2, TOP + 2.2, 0.3, outer="concrete",
         inner="concrete_dark", ends=True)
    wall(f, (hx1, ez0 - 0.15), (hx0, ez0 - 0.15), TOP - 0.2, TOP + 2.2, 0.3, outer="concrete",
         inner="concrete_dark", ends=True)
    wall(f, (hx0 + 0.15, ez0), (hx0 + 0.15, ez1), TOP - 0.2, TOP + 2.2, 0.3, outer="concrete",
         inner="concrete_dark")
    wall(f, (hx1 - 0.15, ez1), (hx1 - 0.15, ez0), TOP - 0.2, TOP + 2.2, 0.3,
         [Opening(0.07, 0.99, TOP + 0.02, TOP + 1.3, True)], outer="concrete", inner="concrete_dark")
    f.door((hx1 - 0.15, TOP + 0.03, ez1 - 0.08), math.pi / 2, "Hatch")
    slab(f, hx0 - 0.2, hx1 + 0.2, ez0 - 0.35, ez1 + 0.35, TOP + 2.45, 0.25, top="snow",
         bottom="concrete_dark", sides="concrete")
    f.perch(((hx0 + hx1) / 2, TOP + 2.5, (ez0 + ez1) / 2))
    fur.bare_bulb(f, (hx0 + hx1) / 2 + 0.3, TOP + 1.9, (ez0 + ez1) / 2, intensity=50_000.0, range_=4.0)


def build():
    f = Fixture("garages")
    rng = random.Random(1975)
    for index in range(COUNT):
        x = -ROW + (index + 0.5) * GARAGE_W
        garage(f, rng, index, x)
    garage_three(f)
    garage_six(f)
    earth(f)
    shelter(f)
    # A lamp on a bracket over garage 4, the one light of the lane.
    with f.at(-1.7, 0, 0.1):
        f.box("metal_dark", (0, 2.75, 0.3), (0.05, 0.05, 0.6))
        f.box("metal_grey", (0, 2.68, 0.6), (0.3, 0.12, 0.2))
        f.box("bulb", (0, 2.6, 0.6), (0.12, 0.05, 0.12))
    f.lamp((-1.7, 2.4, 0.8), "Bulb", 160_000.0, 9.0)
    return f


FIXTURES = {"garages": build}
