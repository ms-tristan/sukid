"""The public places of the settlement: the shop, the militia post, the bus stop, the kiosk, the
telephone, the war memorial, the substation. Each faces +z (its front), its origin on the ground.
"""

import math
import random

from arch import Opening, doorway, hang, slab, steel_stairs, wall, window
from kit import Fixture
from models import furniture as fur


def shop():
    """"Produkty": a grocery of glass and concrete, 18 x 12 m. Its front a wall of glass, its name in
    red neon over it; counters with scales inside, the back store, the director's office; the back
    door to the yard, where a dumpster stands under the roof's low edge."""
    f = Fixture("shop")
    rng = random.Random(1979)
    x0, x1, z0, z1 = -9.0, 9.0, -12.0, 0.0
    t = 0.3
    height = 3.0
    floor = 0.15
    # The front: concrete piers and a band, glass between them, the door.
    front = []
    piers = [x0, -6.0, -3.0, 0.0, 3.0, 6.0, x1]
    for a, b in zip(piers, piers[1:]):
        front.append(Opening(a - x0 + 0.2, b - x0 - 0.2, 0.55, 2.75, passable=False))
    # The door takes the left of the second bay.
    door = Opening(-5.8 - x0, -4.72 - x0, floor, floor + 2.12, passable=True)
    front[1:2] = [door, Opening(-4.6 - x0, -3.0 - x0 - 0.2, 0.55, 2.75)]
    wall(f, (x0, z1 - t / 2), (x1, z1 - t / 2), -0.2, 4.2, t, front, outer="concrete", inner="paint_cream",
         ends=True, top=True)
    for o in front:
        if not o.passable:
            window(f, (x0, z1 - t / 2), (x1, z1 - t / 2), o, t, frame="metal_grey", pane="glass_clear",
                   sill="concrete_dark", inner_sill=None, mullions=1, transom=0.82)
    doorway(f, (x0, z1 - t / 2), (x1, z1 - t / 2), door, t, "Glazed", casing="metal_grey")
    # The other walls, lower: the roof slopes a little to the back.
    wall(f, (x1, z0 + t / 2), (x0, z0 + t / 2), -0.2, height, t, [Opening(x1 - 6.5 - 0.55, x1 - 6.5 + 0.55,
                                                                     floor, floor + 2.2, True)],
         outer="concrete", inner="paint_cream", ends=True, top=True)
    doorway(f, (x1, z0 + t / 2), (x0, z0 + t / 2), Opening(x1 - 6.5 - 0.55, x1 - 6.5 + 0.55, floor,
                                                              floor + 2.2), t, "Entrance", casing=None)
    wall(f, (x0 + t / 2, z0 + t), (x0 + t / 2, z1 - t), -0.2, height, t, outer="concrete", inner="paint_cream")
    wall(f, (x1 - t / 2, z1 - t), (x1 - t / 2, z0 + t), -0.2, height, t,
         [Opening(2.5, 4.0, 1.0, 2.4), Opening(6.0, 7.5, 1.0, 2.4)], outer="concrete", inner="paint_cream")
    for o in (Opening(2.5, 4.0, 1.0, 2.4), Opening(6.0, 7.5, 1.0, 2.4)):
        window(f, (x1 - t / 2, z1 - t), (x1 - t / 2, z0 + t), o, t, pane="glass", curtain="curtain_dark")
    # Floor, roof; snow on the roof, vents, the neon sign over the front.
    slab(f, x0 + t, x1 - t, z0 + t, z1 - t, floor, 0.3, top="tile_floor")
    slab(f, x0 - 0.1, x1 + 0.1, z0 - 0.1, z1 - t, height + 0.3, 0.3, top="soot", bottom="whitewash",
         sides="concrete")
    f.box("snow", (0, height + 0.35, (z0 + z1 - t) / 2), (x1 - x0, 0.1, z1 - z0 - t), hide=("bottom",))
    for vx, vz in ((-5.0, -8.0), (3.0, -9.0), (6.5, -4.0)):
        f.block("metal_grey", (vx, height + 0.65, vz), (0.7, 0.6, 0.7))
        f.box("snow", (vx, height + 0.98, vz), (0.75, 0.06, 0.75), hide=("bottom",))
    with f.at(0, 4.2, -0.4):
        for side in (-1, 1):
            f.box("metal_dark", (side * 5.0, 0.7, 0), (0.08, 1.4, 0.08))
        f.box("metal_dark", (0, 1.3, 0), (10.2, 0.06, 0.06))
        f.box("metal_dark", (0, 0.1, 0), (10.2, 0.06, 0.06))
        f.text("neon_red", "ПРОДУКТЫ", (0, 0.2, 0.06), 1.05, depth=0.06)
    f.lamp((0, 4.8, 1.2), "Flame", 260_000.0, 12.0)
    f.solid((0, 4.9, -0.4), (10.2, 1.4, 0.2))
    # The sales hall: counters along the back with scales and a till, shelves behind them.
    inner_wall = -7.3
    # The back store's door, between the shelves, behind the gap between the counters.
    back = Opening(4.45, 5.4, floor, floor + 2.05, True)
    wall(f, (x0 + t, inner_wall), (4.0, inner_wall), floor, height, 0.15, [back], outer="paint_cream",
         inner="whitewash")
    hang(f, (x0 + t, inner_wall), (4.0, inner_wall), back, "Plank", frame="wood_dark")
    side = Opening(4.2, 5.15, floor, floor + 2.07, True)
    wall(f, (4.0, z1 - t), (4.0, inner_wall), floor, height, 0.15, [side], outer="wallpaper_b",
         inner="paint_cream")
    hang(f, (4.0, z1 - t), (4.0, inner_wall), side, "Flat", frame="wood_dark")
    wall(f, (4.0, inner_wall), (x1 - t, inner_wall), floor, height, 0.15, outer="wallpaper_b", inner="whitewash")
    with f.at(0, floor, 0):
        for cx, length in ((-6.2, 4.0), (-1.0, 3.6)):
            with f.at(cx, 0, -5.0):
                f.block("wood_dark", (0, 0.5, 0), (length, 1.0, 0.8))
                f.box("glass_clear", (0, 1.15, 0.1), (length - 0.1, 0.3, 0.5), hide=("bottom",))
                f.box("metal_grey", (0, 1.31, 0.1), (length, 0.02, 0.6))
                for k in range(int(length / 0.5)):
                    good = rng.choice(["paint_cream", "metal_red", "fabric", "paper"])
                    f.box(good, (-length / 2 + 0.3 + k * 0.5, 1.08, 0.1), (0.35, 0.12, 0.35))
                f.solid((0, 1.3, 0.1), (length, 0.3, 0.6))
        # The scales and the till.
        f.box("paint_white", (-4.5, 1.06, -4.95), (0.45, 0.12, 0.35))
        f.box("paint_white", (-4.5, 1.32, -5.12), (0.35, 0.4, 0.06))
        f.box("metal_grey", (-4.5, 1.12, -4.7), (0.3, 0.02, 0.25))
        f.block("metal_grey", (0.6, 1.17, -5.0), (0.5, 0.35, 0.45))
        for sx, goods in ((-6.2, ["glass_clear", "needles", "paint_cream"]), (-1.4, ["paper", "metal_red",
                                                                                     "glass"])):
            fur.shelves(f, sx, -6.95, 0.0, w=3.6, h=2.4, d=0.45, mat="wood", goods=goods)
        # By the windows: a fridge for milk, a crate of empty bottles, a scale for the customers.
        f.block("paint_white", (2.6, 0.55, -1.4), (1.8, 1.1, 0.8))
        f.box("glass_clear", (2.6, 1.12, -1.4), (1.7, 0.02, 0.7))
        f.lamp((2.6, 1.2, -1.4), "Tube", 40_000.0, 2.5)
        fur.crate_stack(f, -8.2, -1.0, 0.2, mat="planks", count=2)
        # The director's office: a desk, a safe, the calendar, the abacus.
        fur.table(f, 6.5, -2.2, 0.0, w=1.4, d=0.7, top="wood_dark")
        fur.chair(f, 6.5, -2.9, 0.0)
        f.block("metal_dark", (8.25, 0.55, -6.6), (0.6, 1.1, 0.6))
        fur.shelves(f, 5.3, -6.95, 0.0, w=1.6, h=2.0, d=0.35, mat="wood_dark", goods=["paper"])
        # The back store: crates and sacks.
        for k in range(5):
            fur.crate_stack(f, -7.6 + k * 1.6, -10.9, 0.1 * k, mat="planks", count=1 + k % 3)
        for k in range(4):
            f.block("fabric", (2.5 + k * 0.7, 0.3, -11.2), (0.6, 0.6, 0.5))
    f.box("paper", (-1.5, floor + 2.2, -0.17), (1.0, 0.6, 0.01))  # a poster inside the window
    f.box("paper", (8.69, floor + 1.6, -4.0), (0.01, 0.4, 0.3))
    for tx, tz in ((-6.0, -2.0), (-1.5, -2.0), (-6.0, -5.5), (-1.5, -5.5)):
        fur.tube_light(f, tx, height - 0.12, tz, length=1.5, intensity=180_000.0, range_=8.0)
    fur.bare_bulb(f, 6.5, height - 0.3, -3.0, intensity=80_000.0, range_=4.0)
    fur.bare_bulb(f, 0.0, height - 0.3, -9.5, intensity=60_000.0, range_=5.0)
    # The back yard: the dumpster under the roof's edge, crates, a lamp over the back door.
    with f.at(-2.0, 0, z0 - 1.0):
        f.block("metal_green", (0, 0.7, 0), (2.0, 1.4, 1.2))
        f.box("snow", (0, 1.43, 0), (1.9, 0.06, 1.1), hide=("bottom",))
    fur.crate_stack(f, 1.5, z0 - 0.6, 0.2, mat="planks", count=2)
    f.lamp((6.5, 2.7, z0 - 0.6), "Bulb", 120_000.0, 7.0)
    f.box("bulb", (6.5, 2.75, z0 - 0.25), (0.12, 0.08, 0.12))
    f.perch((0, 4.2, 0.0))
    return f


def militia_post():
    """The traffic militia's post at the edge of the settlement: a concrete ground floor, the glazed
    lookout above it, lit; the boom barrier across the road, concrete blocks, the sign saying the
    road is closed. The road runs along x, south of the post (+z)."""
    f = Fixture("militia_post")
    t = 0.25
    # Ground floor: a box, its door to the east, a stair inside up to the lookout.
    g0, g1 = -2.2, 2.2
    wall(f, (g0, g1 - t / 2), (g1, g1 - t / 2), -0.2, 2.8, t, outer="concrete", inner="paint_blue", ends=True)
    wall(f, (g1, g0 + t / 2), (g0, g0 + t / 2), -0.2, 2.8, t, [Opening(1.5, 2.5, 1.0, 2.0)], outer="concrete",
         inner="paint_blue", ends=True)
    window(f, (g1, g0 + t / 2), (g0, g0 + t / 2), Opening(1.5, 2.5, 1.0, 2.0), t, pane="glass_clear")
    wall(f, (g0 + t / 2, g0 + t), (g0 + t / 2, g1 - t), -0.2, 2.8, t, outer="concrete", inner="paint_blue")
    wall(f, (g1 - t / 2, g1 - t), (g1 - t / 2, g0 + t), -0.2, 2.8, t, [Opening(0.57, 1.58, 0.15, 2.3, True)],
         outer="concrete", inner="paint_blue")
    doorway(f, (g1 - t / 2, g1 - t), (g1 - t / 2, g0 + t), Opening(0.57, 1.58, 0.15, 2.3), t, "Entrance",
            casing=None)
    slab(f, g0 + t, g1 - t, g0 + t, g1 - t, 0.15, 0.3, top="linoleum")
    # Up to the very edge of its hole; what one holds is along the wall, for the lookout to stay open.
    steel_stairs(f, (-1.35, 0.15, 1.32), math.pi / 2, 1.16, 16, rise=0.18, run=0.17, wall_rail=-0.52, top=2.9)
    # The lookout: wider, glass all round, its floor over the ground floor but for the stair.
    l0, l1 = -2.7, 2.7
    floor, top = 3.03, 5.6
    slab(f, l0, l1, l0, l1, floor, 0.25, top="linoleum", bottom="concrete", sides="concrete",
         holes=[(-1.93, -0.75, -1.4, 1.75)])
    for a, b in (((l0, l1 - 0.1), (l1, l1 - 0.1)), ((l1 - 0.1, l1 - 0.2), (l1 - 0.1, l0 + 0.2)),
                 ((l1, l0 + 0.1), (l0, l0 + 0.1)), ((l0 + 0.1, l0 + 0.2), (l0 + 0.1, l1 - 0.2))):
        length = math.hypot(b[0] - a[0], b[1] - a[1])
        pane = Opening(0.15, length - 0.15, floor + 0.9, top - 0.25)
        wall(f, a, b, floor - 0.2, top, 0.2, [pane], outer="paint_white", inner="paint_white", ends=True)
        window(f, a, b, pane, 0.2, frame="metal_grey", pane="glass_clear", sill="paint_white", inner_sill=None,
               mullions=2)
    slab(f, l0 - 0.2, l1 + 0.2, l0 - 0.2, l1 + 0.2, top + 0.25, 0.25, top="soot", bottom="whitewash",
         sides="metal_blue")
    f.box("snow", (0, top + 0.3, 0), (l1 - l0 + 0.3, 0.08, l1 - l0 + 0.3), hide=("bottom",))
    # The hole's edge, in worn steel, and no barrier: this is a room.
    for x in (-1.95, -0.73):
        f.box("metal_yellow", (x, floor + 0.005, 0.175), (0.05, 0.01, 3.19), hide=("bottom",))
    f.box("metal_yellow", (-1.34, floor + 0.005, 1.77), (1.27, 0.01, 0.05), hide=("bottom",))
    # On the roof: the letters, a loudspeaker, the aerial, the blue light.
    with f.at(0, top + 0.3, l1 + 0.2):
        f.box("metal_dark", (0, 0.45, -0.1), (2.2, 0.7, 0.06))
        f.text("paint_white", "ГАИ", (0, 0.26, -0.06), 0.55, depth=0.05)
    f.tube("metal_grey", (1.8, top + 0.3, -1.8), (1.8, top + 3.5, -1.8), 0.03, sides=5)
    f.box("metal_grey", (-1.8, top + 0.6, 1.6), (0.3, 0.3, 0.45), tilt=(0.3, 0))
    f.box("bulb", (0, top + 0.5, 0), (0.18, 0.18, 0.18))
    f.perch((-1.8, top + 0.35, -1.8))
    # Inside: the desk at the window over the road, the radio set, the telephone, a chair, a bunk.
    with f.at(0, floor, 0):
        fur.table(f, 0.7, 2.0, math.pi, w=2.0, d=0.7, top="paint_brown")
        fur.chair(f, 0.7, 1.3, 0.0)
        fur.wardrobe(f, 1.9, -1.9, 0.0, w=1.0, d=0.5, mat="metal_grey")
        # Along the north wall, clear of the stairs.
        fur.bed(f, 0.5, -2.1, -math.pi / 2, w=0.7, length=1.7, blanket="fabric_green")
    f.box("metal_dark", (1.2, floor + 0.9, 2.15), (0.55, 0.3, 0.35))
    f.box("red_light", (1.0, floor + 0.95, 1.97), (0.04, 0.04, 0.01))
    f.box("paint_cream", (0.1, floor + 0.82, 2.1), (0.22, 0.12, 0.2))
    f.box("paper", (0.4, floor + 2.0, l0 + 0.12), (0.8, 0.6, 0.01))
    fur.bare_bulb(f, 0.0, top - 0.3, 0.0, intensity=140_000.0, range_=7.0)
    fur.bare_bulb(f, 0.0, 2.6, 0.0, intensity=70_000.0, range_=4.0)
    f.sound((0.9, floor + 1.0, 2.0), "Radio")
    # The barrier: a striped boom on its post, down across the road; its counterweight.
    with f.at(-3.0, 0, 5.0, -math.pi / 2):
        f.block("metal_dark", (0, 0.55, 0), (0.35, 1.1, 0.35))
        f.box("concrete", (-0.8, 1.0, 0), (0.6, 0.4, 0.3))
        for k in range(9):
            f.box("metal_red" if k % 2 == 0 else "paint_white", (0.4 + k * 1.0, 1.0, 0), (1.0, 0.12, 0.12))
        f.solid((4.9, 1.0, 0), (9.0, 0.12, 0.12))
        f.box("metal_dark", (9.3, 0.5, 0), (0.06, 1.0, 0.06))
    # Concrete blocks across the road behind it, and the sign.
    for k, z in enumerate((5.3, 6.9, 8.5, 10.1, 11.7, 13.3)):
        with f.at(-7.0 + (0.3 if k % 2 else 0.0), 0, z, 0.05 * (k - 2)):
            f.block("concrete", (0, 0.3, 0), (0.6, 0.6, 1.5))
            f.box("snow", (0, 0.63, 0), (0.6, 0.06, 1.5), hide=("bottom",))
    with f.at(-5.0, 0, 15.2, -math.pi / 2):
        for side in (-0.6, 0.6):
            f.box("metal_dark", (side, 0.9, 0), (0.05, 1.8, 0.05))
        f.block("paint_white", (0, 1.5, 0), (1.6, 0.8, 0.04))
        f.box("metal_red", (0, 1.5, 0.025), (1.5, 0.7, 0.005))
        f.text("paint_white", "ПРОЕЗД", (0, 1.58, 0.03), 0.22, depth=0.004)
        f.text("paint_white", "ЗАКРЫТ", (0, 1.3, 0.03), 0.22, depth=0.004)
    return f


def bus_stop():
    """A bus stop of cast concrete: a cantilevered roof, a bench, and on its back wall a mosaic of
    a rocket rising over the taiga."""
    f = Fixture("bus_stop")
    w, d, h = 5.0, 1.8, 2.6
    f.block("concrete", (0, h / 2, -d / 2), (w, h, 0.2))
    for side in (-1, 1):
        f.block("concrete", (side * (w / 2 - 0.1), h / 2, -0.2), (0.2, h, 1.4))
    f.block("concrete", (0, h + 0.1, -0.1), (w + 0.8, 0.2, d + 0.6))
    f.box("snow", (0, h + 0.23, -0.1), (w + 0.7, 0.06, d + 0.5), hide=("bottom",))
    f.perch((0, h + 0.26, 0.8))
    # The mosaic: little squares of colour.
    rng = random.Random(61)
    with f.at(0, 0, -d / 2 + 0.105):
        for i in range(24):
            for j in range(11):
                u, v = (i + 0.5) / 24, (j + 0.5) / 11
                x, y = -2.3 + u * 4.6, 0.3 + v * 2.1
                colour = "paint_blue" if v > 0.45 else "needles"
                if (u - 0.5) ** 2 * 6 + (v - 0.95) ** 2 < 0.05:
                    colour = "metal_yellow"
                if abs(u - 0.55) < 0.04 and 0.35 < v < 0.8:
                    colour = "paint_white"
                if abs(u - 0.55) < 0.08 and 0.3 < v < 0.4:
                    colour = "metal_red"
                if rng.random() < 0.06:
                    colour = "paint_cream"
                f.box(colour, (x, y, 0.0), (0.18, 0.18, 0.02), hide=("north",))
    with f.at(0, 0, -0.45):
        f.block("planks", (0, 0.45, 0), (3.6, 0.08, 0.45))
        for side in (-1.4, 0.0, 1.4):
            f.box("metal_dark", (side, 0.22, 0), (0.08, 0.44, 0.35))
        f.solid((0, 0.24, 0), (3.6, 0.48, 0.45))
    # The sign on its pole, the timetable.
    f.box("metal_grey", (w / 2 + 0.6, 1.4, 0.5), (0.06, 2.8, 0.06))
    f.box("metal_yellow", (w / 2 + 0.6, 2.6, 0.5), (0.5, 0.5, 0.03))
    f.text("metal_dark", "А", (w / 2 + 0.6, 2.45, 0.52), 0.35, depth=0.005)
    f.box("paper", (-w / 2 + 0.21, 1.6, -0.2), (0.01, 0.5, 0.4))
    f.box("snow", (0, 0.04, 0.7), (w + 0.6, 0.08, 0.8), hide=("bottom",))
    return f


def kiosk():
    """A Soyuzpechat newspaper kiosk, closed for the night: glass all round its top, papers and
    magazines behind it."""
    f = Fixture("kiosk")
    w, d = 2.2, 1.8
    f.block("metal_blue", (0, 0.55, 0), (w, 1.1, d))
    for side in (-1, 1):
        for k in range(3):
            f.box("metal_blue", (side * (w / 2 - 0.03), 1.15 + k * 0.45, 0), (0.06, 0.05, d))
    f.box("glass_clear", (0, 1.65, 0), (w - 0.04, 1.1, d - 0.04), hide=("top", "bottom"))
    f.solid((0, 1.65, 0), (w, 1.1, d))
    for k in range(7):
        f.box(random.Random(k).choice(["paper", "metal_red", "paint_blue", "paint_cream"]),
              (-0.85 + k * 0.28, 1.4, d / 2 - 0.12), (0.22, 0.3, 0.01))
    f.block("metal_blue", (0, 2.3, 0), (w + 0.3, 0.2, d + 0.3))
    f.box("snow", (0, 2.43, 0), (w + 0.2, 0.06, d + 0.2), hide=("bottom",))
    f.box("paint_white", (0, 2.6, d / 2 + 0.1), (w + 0.2, 0.32, 0.04))
    f.text("metal_blue", "СОЮЗПЕЧАТЬ", (0, 2.52, d / 2 + 0.125), 0.17, depth=0.004)
    f.box("bulb", (0, 2.18, d / 2 + 0.16), (0.3, 0.04, 0.04))
    f.lamp((0, 2.1, d / 2 + 0.5), "Tube", 60_000.0, 4.0)
    f.perch((0, 2.8, 0))
    return f


def phone_booth():
    """A street telephone: a booth of red steel and glass, open on one side, the telephone inside."""
    f = Fixture("phone_booth")
    w, h = 0.95, 2.3
    for x, z, sx, sz in ((-w / 2, 0, 0.05, w), (w / 2, 0, 0.05, w), (0, -w / 2, w, 0.05)):
        f.block("metal_red", (x, 0.45, z), (sx, 0.9, sz))
        f.box("glass_clear", (x, 1.55, z), (sx * 0.4 if sx < 0.1 else sx, 1.3, sz * 0.4 if sz < 0.1 else sz))
        f.solid((x, 1.55, z), (sx, 1.3, sz))
    for x in (-w / 2, w / 2):
        for z in (-w / 2, w / 2):
            f.box("metal_red", (x, h / 2, z), (0.07, h, 0.07))
    f.block("metal_red", (0, h + 0.05, 0), (w + 0.1, 0.12, w + 0.1))
    f.box("snow", (0, h + 0.14, 0), (w, 0.05, w), hide=("bottom",))
    f.box("paint_white", (0, h - 0.15, w / 2 + 0.02), (w, 0.18, 0.02))
    f.text("metal_red", "ТЕЛЕФОН", (0, h - 0.2, w / 2 + 0.035), 0.11, depth=0.004)
    f.box("metal_grey", (0, 1.4, -w / 2 + 0.12), (0.3, 0.4, 0.15))
    f.box("metal_dark", (0.06, 1.48, -w / 2 + 0.21), (0.06, 0.2, 0.05))
    f.lamp((0, h - 0.2, 0), "Bulb", 40_000.0, 3.0)
    f.box("bulb", (0, h - 0.04, 0), (0.15, 0.04, 0.15))
    return f


def memorial():
    """The memorial to the settlement's dead of the war: an obelisk with a red star, a granite slab
    with their years, the eternal flame in its star, wreaths left in the snow."""
    f = Fixture("memorial")
    for k, (size, height) in enumerate(((7.0, 0.15), (6.0, 0.3), (5.2, 0.45))):
        f.block("rock", (0, height - 0.075, 0), (size, 0.15, size))
        if k < 2:
            f.box("snow", (0, height + 0.01, 0), (size - 0.1, 0.03, size - 0.1), hide=("bottom",))
    f.block("rock", (0, 0.45 + 0.6, -1.4), (1.6, 1.2, 1.6))
    f.cylinder("rock", (0, 1.65, -1.4), 0.62, 6.0, sides=4, top_radius=0.22, start=math.pi / 4, solid=True)
    with f.at(0, 8.0, -1.4):
        for k in range(5):
            angle = k * math.tau / 5
            f.box("metal_red", (0.22 * math.sin(angle), 0.22 * math.cos(angle), 0.0), (0.18, 0.45, 0.08),
                  tilt=(0, -angle))
        f.box("metal_red", (0, 0, 0), (0.25, 0.25, 0.1))
    f.box("rock", (0, 1.3, -0.59), (1.3, 0.6, 0.02))
    f.text("metal_yellow", "1941-1945", (0, 1.25, -0.57), 0.2, depth=0.004)
    f.text("metal_yellow", "НИКТО НЕ ЗАБЫТ", (0, 1.05, -0.57), 0.09, depth=0.004)
    # The eternal flame in a star of granite.
    with f.at(0, 0.45, 1.3):
        for k in range(5):
            angle = k * math.tau / 5
            f.box("rock", (0.5 * math.sin(angle), 0.12, 0.5 * math.cos(angle)), (0.32, 0.24, 0.9), yaw=angle)
        f.solid((0, 0.12, 0), (1.5, 0.24, 1.5))
        f.box("metal_dark", (0, 0.2, 0), (0.4, 0.1, 0.4))
        for k in range(4):
            f.box("flame", (0.04 * math.sin(k * 1.7), 0.35 + k * 0.08, 0.04 * math.cos(k * 2.3)),
                  (0.22 - k * 0.04, 0.12, 0.22 - k * 0.04), yaw=k * 0.6)
    f.lamp((0, 1.1, 1.3), "Flame", 260_000.0, 9.0)
    f.sound((0, 0.8, 1.3), "Fire")
    # Wreaths of fir with red ribbons, leaning on the slab.
    for x in (-0.55, 0.6):
        with f.at(x, 0.45, -0.45, 0.2 * x):
            for k in range(8):
                angle = k * math.tau / 8
                f.box("needles", (0.3 * math.cos(angle), 0.4 + 0.3 * math.sin(angle), 0.0), (0.18, 0.18, 0.1),
                      tilt=(0.2, 0))
            f.box("metal_red", (0.0, 0.18, 0.05), (0.06, 0.3, 0.02))
    f.perch((0, 8.3, -1.4))
    return f


def substation():
    """A transformer substation: a brick box with two steel doors (locked), a lightning bolt on a
    yellow triangle, cables to its posts; it hums."""
    f = Fixture("substation")
    w, d, h = 5.0, 3.6, 3.1
    front = (-w / 2, d / 2 - 0.15), (w / 2, d / 2 - 0.15)
    doors = [Opening(0.6, 1.6, 0.1, 2.25, True), Opening(3.4, 4.4, 0.1, 2.25, True)]
    wall(f, *front, -0.2, h, 0.3, doors, outer="brick_white", inner="concrete_dark", ends=True)
    wall(f, (w / 2, -d / 2 + 0.15), (-w / 2, -d / 2 + 0.15), -0.2, h, 0.3, outer="brick_white",
         inner="concrete_dark", ends=True)
    for a, b in (((-w / 2 + 0.15, -d / 2 + 0.3), (-w / 2 + 0.15, d / 2 - 0.3)),
                 ((w / 2 - 0.15, d / 2 - 0.3), (w / 2 - 0.15, -d / 2 + 0.3))):
        wall(f, a, b, -0.2, h, 0.3, outer="brick_white", inner="concrete_dark")
    for door in doors:
        hang(f, *front, door, "Entrance", locked=True)
    f.solid((0, h / 2, 0), (w - 0.6, h, d - 0.6))
    slab(f, -w / 2 - 0.3, w / 2 + 0.3, -d / 2 - 0.3, d / 2 + 0.3, h + 0.25, 0.25, top="soot",
         bottom="concrete", sides="concrete")
    f.box("snow", (0, h + 0.3, 0), (w + 0.5, 0.08, d + 0.5), hide=("bottom",))
    with f.at(0, 2.5, d / 2 + 0.01):
        f.box("metal_yellow", (0, 0, 0), (0.5, 0.45, 0.01), hide=("north",))
        f.box("metal_dark", (0, 0.0, 0.006), (0.06, 0.3, 0.005), tilt=(0, 0.4), hide=("north",))
        f.text("metal_red", "НЕ ВЛЕЗАЙ! УБЬЁТ!", (0, -0.4, 0.01), 0.09, depth=0.004)
    for x in (-0.8, 0.8):
        f.tube("metal_dark", (x, h + 0.25, -d / 2 + 0.4), (x, h + 1.4, -d / 2 + 0.4), 0.05, sides=5)
        f.box("paint_white", (x, h + 1.4, -d / 2 + 0.4), (0.1, 0.18, 0.1))
    f.sound((0, 1.5, 0), "Hum")
    f.perch((0, h + 0.33, d / 2 + 0.2))
    return f


FIXTURES = {
    "shop": shop,
    "militia_post": militia_post,
    "bus_stop": bus_stop,
    "kiosk": kiosk,
    "phone_booth": phone_booth,
    "memorial": memorial,
    "substation": substation,
}
