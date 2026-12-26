"""Furniture of a Soviet flat, a shop, a shelter: each piece at a place and a turn, facing +z (its
front), standing on y = 0 of the current frame. What a body bumps into is solid; small things are
not. Every function takes the fixture first, then where the piece stands."""

import math

from kit import Fixture


def sofa(f, x, z, yaw=0.0, mat="fabric", length=2.0):
    """A folding sofa: seat, back, two wooden arms."""
    with f.at(x, 0, z, yaw):
        f.block(mat, (0, 0.22, 0.05), (length, 0.44, 0.8))
        f.box(mat, (0, 0.62, -0.32), (length, 0.5, 0.18), solid=True)
        for side in (-1, 1):
            f.box("wood_dark", (side * (length / 2 + 0.04), 0.3, 0.0), (0.08, 0.6, 0.85))
        f.box(mat, (-length / 4, 0.5, 0.02), (length / 2 - 0.06, 0.08, 0.62))
        f.box(mat, (length / 4, 0.5, 0.02), (length / 2 - 0.06, 0.08, 0.62))


def armchair(f, x, z, yaw=0.0, mat="fabric"):
    with f.at(x, 0, z, yaw):
        f.block(mat, (0, 0.22, 0.04), (0.75, 0.44, 0.75))
        f.box(mat, (0, 0.65, -0.3), (0.75, 0.5, 0.15))
        for side in (-1, 1):
            f.box("wood_dark", (side * 0.4, 0.33, 0.0), (0.07, 0.25, 0.75))


def table(f, x, z, yaw=0.0, w=1.2, d=0.8, h=0.75, top="wood_dark", cloth=None):
    """A table on four legs: its top is solid, so are its legs' block."""
    with f.at(x, 0, z, yaw):
        f.box(top, (0, h - 0.02, 0), (w, 0.04, d))
        if cloth:
            f.box(cloth, (0, h + 0.002, 0), (w + 0.1, 0.006, d + 0.1), hide=("bottom",))
            for side in (-1, 1):
                f.box(cloth, (0, h - 0.12, side * (d / 2 + 0.051)), (w + 0.1, 0.24, 0.004))
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.box(top, (sx * (w / 2 - 0.05), (h - 0.04) / 2, sz * (d / 2 - 0.05)),
                      (0.05, h - 0.04, 0.05))
        f.solid((0, h / 2, 0), (w, h, d))


def chair(f, x, z, yaw=0.0, mat="wood_dark"):
    with f.at(x, 0, z, yaw):
        f.box(mat, (0, 0.44, 0), (0.42, 0.04, 0.42))
        f.box(mat, (0, 0.72, -0.19), (0.42, 0.5, 0.03))
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.box(mat, (sx * 0.18, 0.21, sz * 0.18), (0.035, 0.42, 0.035))


def stool(f, x, z, mat="paint_white"):
    with f.at(x, 0, z):
        f.cylinder(mat, (0, 0.42, 0), 0.17, 0.04, sides=8)
        for a in range(4):
            angle = a * math.pi / 2 + math.pi / 4
            f.box(mat, (0.12 * math.cos(angle), 0.21, 0.12 * math.sin(angle)), (0.03, 0.42, 0.03))


def bed(f, x, z, yaw=0.0, w=0.9, length=2.0, blanket="fabric_green"):
    """A bed, head against the wall behind it (-z)."""
    with f.at(x, 0, z, yaw):
        f.block("wood_dark", (0, 0.2, 0), (w, 0.4, length))
        f.box("paint_white", (0, 0.47, 0.05), (w - 0.06, 0.14, length - 0.15))
        f.box(blanket, (0, 0.56, 0.25), (w - 0.02, 0.06, length - 0.55))
        f.box("paint_white", (0, 0.58, -length / 2 + 0.3), (w - 0.25, 0.12, 0.35))
        f.box("wood_dark", (0, 0.55, -length / 2 + 0.03), (w, 1.1, 0.06), solid=True)


def wardrobe(f, x, z, yaw=0.0, w=1.2, d=0.6, h=2.0, mat="wood_dark"):
    with f.at(x, 0, z, yaw):
        f.block(mat, (0, h / 2, 0), (w, h, d))
        f.box("wood", (0, h / 2, d / 2 + 0.005), (0.01, h - 0.1, 0.012))
        for side in (-1, 1):
            f.box("metal_grey", (side * 0.06, h * 0.55, d / 2 + 0.02), (0.02, 0.12, 0.03))


def sideboard(f, x, z, yaw=0.0, w=2.4, h=1.9):
    """The wall unit of every living room: cupboards below, glass and dishes above."""
    with f.at(x, 0, z, yaw):
        f.block("wood_dark", (0, 0.4, 0), (w, 0.8, 0.45))
        f.box("wood_dark", (0, h - 0.05, -0.05), (w, 0.1, 0.35))
        f.box("wood_dark", (0, (0.8 + h) / 2, -0.21), (w, h - 0.8, 0.03))
        for side in (-1, 0, 1):
            f.box("wood_dark", (side * (w / 2 - 0.03), (0.8 + h) / 2, -0.05), (0.04, h - 0.8, 0.35))
        f.box("wood_dark", (0, 1.3, -0.05), (w, 0.03, 0.33))
        # Dishes and a crystal bowl behind the glass.
        for i in range(5):
            f.box("paint_white", (-w / 2 + 0.25 + i * 0.2, 0.95, -0.08), (0.14, 0.18, 0.02))
            f.box("paint_cream", (w / 2 - 0.25 - i * 0.2, 1.42, -0.06), (0.08, 0.12, 0.08))
        f.box("glass_clear", (-w / 4, (0.8 + h) / 2, 0.12), (w / 2 - 0.06, h - 0.9, 0.01),
              hide=("top", "bottom", "west", "east"))
        f.box("glass_clear", (w / 4, (0.8 + h) / 2, 0.12), (w / 2 - 0.06, h - 0.9, 0.01),
              hide=("top", "bottom", "west", "east"))
        f.solid((0, (0.8 + h) / 2, -0.05), (w, h - 0.8, 0.35))


def tv(f, x, z, yaw=0.0, on=True):
    """A Rubin television on its little legs, its screen glowing blue when it's on."""
    with f.at(x, 0, z, yaw):
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.box("metal_dark", (sx * 0.25, 0.25, sz * 0.15), (0.03, 0.5, 0.03))
        f.block("wood_dark", (0, 0.78, 0), (0.7, 0.55, 0.5))
        f.box("screen" if on else "metal_dark", (-0.08, 0.8, 0.255), (0.44, 0.36, 0.01))
        f.box("metal_grey", (0.26, 0.85, 0.255), (0.08, 0.2, 0.012))
        f.tube("metal_grey", (0.05, 1.05, 0), (-0.2, 1.45, -0.05), 0.008, sides=4)
        f.tube("metal_grey", (0.05, 1.05, 0), (0.3, 1.45, 0.05), 0.008, sides=4)


def wall_carpet(f, x, y, z, yaw=0.0, w=2.5, h=1.6):
    """A carpet hung on the wall behind it, a little proud of it."""
    with f.at(x, 0, z, yaw):
        f.box("carpet", (0, y, 0.015), (w, h, 0.02), hide=("north",))


def fridge(f, x, z, yaw=0.0):
    """A ZIL refrigerator: white, rounded at the top, its chrome handle."""
    with f.at(x, 0, z, yaw):
        f.block("paint_white", (0, 0.75, 0), (0.6, 1.5, 0.6))
        f.box("paint_white", (0, 1.53, 0), (0.56, 0.06, 0.56))
        f.box("metal_grey", (0.22, 1.1, 0.31), (0.04, 0.25, 0.03))
        f.box("metal_grey", (0, 1.28, 0.302), (0.3, 0.04, 0.004))


def stove(f, x, z, yaw=0.0):
    with f.at(x, 0, z, yaw):
        f.block("paint_white", (0, 0.43, 0), (0.55, 0.86, 0.6))
        f.box("metal_dark", (0, 0.865, 0), (0.5, 0.01, 0.55))
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.cylinder("metal_dark", (sx * 0.12, 0.87, sz * 0.13), 0.08, 0.012, sides=8)
        f.box("metal_dark", (0, 0.45, 0.302), (0.4, 0.3, 0.004))
        f.box("metal_grey", (0, 0.66, 0.31), (0.4, 0.025, 0.02))


def sink(f, x, z, yaw=0.0):
    with f.at(x, 0, z, yaw):
        f.block("paint_white", (0, 0.4, 0), (0.6, 0.8, 0.55))
        f.box("metal_grey", (0, 0.81, 0.02), (0.5, 0.02, 0.42))
        f.tube("metal_grey", (0, 0.82, -0.22), (0, 1.05, -0.22), 0.015, sides=6)
        f.tube("metal_grey", (0, 1.05, -0.22), (0, 1.02, -0.05), 0.012, sides=6)


def cupboard(f, x, y, z, yaw=0.0, w=1.2, h=0.6, d=0.32, mat="paint_cream"):
    """A cupboard hung on the wall behind it."""
    with f.at(x, 0, z, yaw):
        f.box(mat, (0, y + h / 2, 0), (w, h, d))
        for i in range(int(w / 0.4)):
            f.box("metal_grey", (-w / 2 + 0.2 + i * 0.4, y + 0.1, d / 2 + 0.01), (0.08, 0.02, 0.02))


def radiator(f, x, y, z, yaw=0.0, w=1.0):
    """A cast-iron radiator under a window: ribs along it, nobody bumps into it."""
    with f.at(x, 0, z, yaw):
        ribs = int(w / 0.1)
        for i in range(ribs):
            f.box("paint_white", (-w / 2 + (i + 0.5) * w / ribs, y + 0.3, 0), (0.07, 0.55, 0.12))
        f.box("paint_white", (0, y + 0.08, 0), (w, 0.04, 0.05))


def ficus(f, x, z, height=1.2):
    """A rubber plant in a pot: leaves of the foliage's texture."""
    with f.at(x, 0, z):
        f.cylinder("brick", (0, 0, 0), 0.16, 0.3, sides=8, top_radius=0.2)
        f.cylinder("coal", (0, 0.27, 0), 0.18, 0.02, sides=8)
        f.box("wood_dark", (0, 0.3 + height / 2, 0), (0.03, height, 0.03))
        for i in range(7):
            angle = i * 2.4
            y = 0.5 + i * height / 8
            f.box("foliage", (0.12 * math.cos(angle), y, 0.12 * math.sin(angle)), (0.26, 0.02, 0.12),
                  yaw=angle)


def lamp_shade(f, x, y, z, kind="Bulb", intensity=140_000.0, range_=6.0, mat="fabric"):
    """A ceiling lamp: a cord, a cloth shade, the bulb inside, and its light."""
    with f.at(x, 0, z):
        f.box("metal_dark", (0, y + 0.35, 0), (0.01, 0.5, 0.01))
        f.cylinder(mat, (0, y - 0.05, 0), 0.28, 0.2, sides=8, top_radius=0.12, caps=(False, True))
        f.box("bulb", (0, y - 0.02, 0), (0.08, 0.08, 0.08))
    f.lamp((x, y - 0.1, z), kind, intensity, range_)


def bare_bulb(f, x, y, z, intensity=110_000.0, range_=6.0):
    with f.at(x, 0, z):
        f.box("metal_dark", (0, y + 0.25, 0), (0.01, 0.4, 0.01))
        f.box("bulb", (0, y, 0), (0.07, 0.09, 0.07))
    f.lamp((x, y - 0.05, z), "Bulb", intensity, range_)


def tube_light(f, x, y, z, yaw=0.0, length=1.2, intensity=160_000.0, range_=8.0):
    """A fluorescent tube in its metal trough, hung from the ceiling."""
    with f.at(x, 0, z, yaw):
        f.box("metal_grey", (0, y + 0.04, 0), (length + 0.06, 0.05, 0.16))
        f.box("tube", (0, y, 0), (length, 0.035, 0.035))
    f.lamp((x, y - 0.1, z), "Tube", intensity, range_)


def shelves(f, x, z, yaw=0.0, w=1.6, h=2.0, d=0.4, mat="wood", goods=()):
    """Open shelves against the wall behind, with `goods` (materials) in rows."""
    with f.at(x, 0, z, yaw):
        for side in (-1, 1):
            f.box(mat, (side * (w / 2 - 0.02), h / 2, 0), (0.04, h, d))
        f.box(mat, (0, h / 2, -d / 2 + 0.01), (w, h, 0.02))
        levels = 5
        for k in range(levels):
            y = 0.1 + k * (h - 0.15) / (levels - 1)
            f.box(mat, (0, y, 0), (w - 0.04, 0.03, d))
            if goods and k < levels - 1:
                good = goods[k % len(goods)]
                count = int((w - 0.1) / 0.14)
                for i in range(count):
                    if (i * 7 + k * 3) % 5 == 0:
                        continue
                    f.box(good, (-w / 2 + 0.1 + i * 0.14, y + 0.1, 0.02), (0.09, 0.17, 0.09))
        f.solid((0, h / 2, 0), (w, h, d))


def bunk(f, x, z, yaw=0.0, length=1.9, w=0.8):
    """A shelter's two-tier bunk of steel tube and boards."""
    with f.at(x, 0, z, yaw):
        for sx in (-1, 1):
            for sz in (-1, 1):
                f.box("metal_green", (sx * (w / 2), 0.9, sz * (length / 2)), (0.05, 1.8, 0.05))
        for y in (0.45, 1.35):
            f.box("planks", (0, y, 0), (w, 0.05, length))
            f.box("fabric_green", (0, y + 0.06, 0.1), (w - 0.1, 0.07, length - 0.4))
        f.solid((0, 0.9, 0), (w + 0.05, 1.8, length + 0.05))


def crate_stack(f, x, z, yaw=0.0, mat="planks", count=2):
    """Wooden crates stacked against a wall: a solid block of them."""
    with f.at(x, 0, z, yaw):
        for i in range(count):
            f.box(mat, (0, 0.25 + i * 0.5, 0), (0.6, 0.5, 0.45), yaw=0.1 * (i % 2))
        f.solid((0, count * 0.25, 0), (0.62, count * 0.5, 0.5))


def jars(f, x, y, z, count=4):
    """Glass jars of pickles on a shelf or a sill."""
    for i in range(count):
        f.cylinder("glass_clear", (x + i * 0.12, y, z), 0.045, 0.16, sides=6)
        f.cylinder("needles", (x + i * 0.12, y + 0.01, z), 0.035, 0.1, sides=6)
        f.cylinder("metal_grey", (x + i * 0.12, y + 0.16, z), 0.045, 0.015, sides=6)


def mirror(f, x, z, yaw=0.0):
    """A full-length mirror on the wall behind it (-z): a dark frame under a stepped cornice, a brass
    lamp over it for who looks in it. Its glass shows the world (the client's `mirrors.rs`), and
    breaks."""
    w, low, high = 0.66, 0.2, 1.74
    wood, middle, side = "wood_dark", (low + high) / 2, w / 2 + 0.045
    with f.at(x, 0, z, yaw):
        # The board the glass is on: one box for who walks into it.
        f.box("planks", (0, 1.0, 0.015), (w + 0.16, 1.7, 0.03), hide=("north",))
        f.solid((0, 1.0, 0.04), (w + 0.2, 2.0, 0.08))
        f.box("mirror", (0, middle, 0.036), (w, high - low, 0.012), hide=("north",))
        for end in (-1, 1):
            f.box(wood, (end * side, middle, 0.04), (0.09, high - low + 0.02, 0.08), hide=("north",))
            f.box("brass", (end * (w / 2 - 0.006), middle, 0.05), (0.012, high - low, 0.02))
        for y, inner in ((low, 0.006), (high, -0.006)):
            f.box("brass", (0, y + inner, 0.05), (w, 0.012, 0.02))
        # The plinth, the cornice and its steps.
        f.box(wood, (0, 0.05, 0.06), (w + 0.26, 0.1, 0.12), hide=("north", "bottom"))
        f.box(wood, (0, 0.145, 0.045), (w + 0.18, 0.1, 0.09), hide=("north",))
        for y, wide, high_, deep in ((1.79, 0.18, 0.1, 0.09), (1.86, 0.28, 0.05, 0.13),
                                     (1.92, -0.1, 0.07, 0.08), (1.975, -0.34, 0.05, 0.06)):
            f.box(wood, (0, y, deep / 2), (w + wide, high_, deep), hide=("north",))
        # The lamp: an arm out of the cornice, a hood, its bulb along it.
        f.box("brass", (0, 1.93, 0.14), (0.025, 0.025, 0.16))
        f.box("brass", (0, 1.935, 0.24), (0.44, 0.05, 0.09))
        f.box("bulb", (0, 1.9, 0.24), (0.38, 0.025, 0.045), hide=("top",))
        f.lamp((0, 1.72, 0.42), "Bulb", 85_000.0, 4.5)


def mirror_alone():
    f = Fixture("mirror")
    mirror(f, 0.0, 0.0)
    return f


FIXTURES = {"mirror": mirror_alone}
