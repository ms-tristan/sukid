"""What stands in a courtyard and along the streets: the playground's rocket and swings, the
pull-up bar, the hockey box, benches, rubbish containers, a clothesline, a snowman, fences, a road
sign, a fire in a barrel. Each faces +z, its origin on the ground."""

import math
import random

from kit import Fixture
from models import furniture as fur


def rocket():
    """The playground's rocket: a climbing frame of welded tube, three stages and a cabin, its nose
    a cone. Children climbed inside; anyone can climb its rings onto its platforms."""
    f = Fixture("rocket")
    for level, (y, r) in enumerate(((0.0, 1.1), (1.2, 1.0), (2.4, 0.9), (3.6, 0.75))):
        sides = 8
        for k in range(sides):
            a0, a1 = k * math.tau / sides, (k + 1) * math.tau / sides
            p0 = (r * math.cos(a0), y + 0.05, r * math.sin(a0))
            p1 = (r * math.cos(a1), y + 0.05, r * math.sin(a1))
            f.tube("metal_red" if level % 2 else "metal_blue", p0, p1, 0.03, sides=4)
            if level < 3:
                f.tube("metal_yellow", p0, (p0[0] * 0.9, y + 1.25, p0[2] * 0.9), 0.025, sides=4)
        if 0 < level < 3:
            # A platform of planks inside, with a hole to climb through.
            f.block("planks", (0.25, y, 0), (r * 1.2, 0.05, r * 1.4))
    f.cylinder("metal_red", (0, 4.8, 0), 0.75, 1.5, sides=8, top_radius=0.0)
    f.cylinder("snow", (0, 3.62, 0), 0.72, 0.06, sides=8)
    for k in range(3):
        angle = k * math.tau / 3
        f.box("metal_blue", (1.1 * math.cos(angle), 0.5, 1.1 * math.sin(angle)), (0.04, 1.0, 0.5),
              yaw=-angle, tilt=(0.4, 0))
    f.solid((0, 1.9, 0), (0.25, 3.8, 0.25))
    f.perch((0, 6.25, 0))
    return f


def swings():
    """Swings on an A-frame of tube, their seats hanging still under the snow."""
    f = Fixture("swings")
    for x in (-1.6, 1.6):
        for z in (-0.6, 0.6):
            f.tube("metal_blue", (x, 0.0, z), (x, 2.4, 0.0), 0.04, sides=5)
    f.tube("metal_blue", (-1.6, 2.4, 0), (1.6, 2.4, 0), 0.05, sides=6)
    for x in (-0.7, 0.7):
        for side in (-0.22, 0.22):
            f.box("metal_grey", (x + side, 1.5, 0), (0.015, 1.8, 0.015))
        f.block("planks", (x, 0.55, 0), (0.5, 0.05, 0.25))
        f.box("snow", (x, 0.59, 0), (0.46, 0.03, 0.22), hide=("bottom",))
    f.solid((0, 1.2, 0), (3.3, 2.4, 0.15))
    f.perch((0, 2.45, 0))
    return f


def pull_up_bar():
    """The yard's bar for pull-ups and its ladder of bars ("шведская стенка")."""
    f = Fixture("pull_up_bar")
    for x in (-1.0, 1.0):
        f.tube("metal_dark", (x, 0, 0), (x, 2.3, 0), 0.04, sides=5)
    f.tube("metal_grey", (-1.0, 2.2, 0), (1.0, 2.2, 0), 0.02, sides=5)
    with f.at(2.2, 0, 0):
        for x in (-0.5, 0.5):
            f.box("planks", (x, 1.35, 0), (0.08, 2.7, 0.08))
        for k in range(9):
            f.tube("planks", (-0.5, 0.3 * (k + 1), 0), (0.5, 0.3 * (k + 1), 0), 0.02, sides=4)
        f.solid((0, 1.35, 0), (1.1, 2.7, 0.1))
    return f


def hockey_box():
    """A hockey box: boards of planks round the ice, painted, the nets at both ends, a lamp on a
    post. 24 x 12 m: kids played until their mothers called."""
    f = Fixture("hockey_box")
    w, d = 24.0, 12.0
    corner = 2.0
    boards = []
    for side in (-1, 1):
        boards.append(((-w / 2 + corner, side * d / 2), (w / 2 - corner, side * d / 2)))
        boards.append(((side * w / 2, -d / 2 + corner), (side * w / 2, d / 2 - corner)))
        for z_side in (-1, 1):
            boards.append(((side * (w / 2 - corner), z_side * d / 2), (side * w / 2, z_side * (d / 2 - corner))))
    for (ax, az), (bx, bz) in boards:
        length = math.hypot(bx - ax, bz - az)
        yaw = math.atan2(-(bz - az), bx - ax)
        with f.at(ax, 0, az, yaw):
            f.block("planks_grey", (length / 2, 0.55, 0), (length, 1.1, 0.08))
            f.box("paint_blue", (length / 2, 0.25, 0), (length + 0.01, 0.3, 0.085))
            f.box("snow", (length / 2, 1.12, 0), (length, 0.04, 0.1), hide=("bottom",))
            for k in range(int(length / 2.0) + 1):
                f.box("wood_dark", (min(k * 2.0, length), 0.55, 0.08), (0.1, 1.1, 0.1))
    f.box("ice", (0, 0.02, 0), (w - 0.2, 0.04, d - 0.2), hide=("bottom",))
    for side in (-1, 1):
        with f.at(side * (w / 2 - 1.5), 0, 0, side * math.pi / 2):
            f.tube("metal_red", (-0.9, 0, 0), (-0.9, 1.2, 0), 0.03, sides=5)
            f.tube("metal_red", (0.9, 0, 0), (0.9, 1.2, 0), 0.03, sides=5)
            f.tube("metal_red", (-0.9, 1.2, 0), (0.9, 1.2, 0), 0.03, sides=5)
            f.box("paint_white", (0, 0.6, -0.4), (1.8, 1.2, 0.02))
            f.solid((0, 0.6, -0.2), (1.9, 1.2, 0.5))
    # A floodlight on a post at a corner, unlit at this hour; a broken stick on the ice.
    f.tube("metal_grey", (w / 2 + 0.6, 0, -d / 2 - 0.6), (w / 2 + 0.6, 7.0, -d / 2 - 0.6), 0.06, sides=6)
    f.box("metal_grey", (w / 2 + 0.3, 7.0, -d / 2 - 0.3), (0.5, 0.35, 0.3))
    f.box("wood", (2.0, 0.06, 1.5), (1.4, 0.05, 0.06), yaw=0.4)
    f.perch((w / 2 + 0.6, 7.1, -d / 2 - 0.6))
    return f


def bench():
    """A park bench: concrete feet, wooden slats, painted green."""
    f = Fixture("bench")
    for side in (-0.75, 0.75):
        f.block("concrete", (side, 0.22, 0), (0.12, 0.44, 0.45))
        f.box("concrete", (side, 0.62, -0.22), (0.12, 0.4, 0.08))
    for k in range(3):
        f.box("paint_green", (0, 0.46, -0.12 + k * 0.12), (1.9, 0.04, 0.1))
    for k in range(2):
        f.box("paint_green", (0, 0.7 + k * 0.14, -0.26), (1.9, 0.1, 0.03))
    f.solid((0, 0.24, 0), (1.9, 0.48, 0.45))
    f.box("snow", (0, 0.5, 0.0), (1.8, 0.04, 0.32), hide=("bottom",))
    return f


def bins():
    """Rubbish containers on a concrete pad behind a low wall: steel, rusted, their lids heavy with
    snow, a crow's favourite place."""
    f = Fixture("bins")
    f.block("concrete", (0, 0.05, 0), (5.0, 0.1, 2.4))
    f.block("concrete", (0, 0.65, -1.15), (5.0, 1.3, 0.12))
    for k, x in enumerate((-1.6, 0.0, 1.6)):
        with f.at(x, 0.1, -0.2, 0.05 * (k - 1)):
            f.block("rust" if k == 1 else "metal_green", (0, 0.55, 0), (1.3, 1.1, 0.9))
            f.box("metal_dark", (0, 1.12, 0.0), (1.36, 0.06, 0.96), tilt=(0.0 if k else -0.3, 0))
            f.box("snow", (0, 1.18, 0), (1.3, 0.08, 0.9), hide=("bottom",))
            f.perch((0, 1.2, 0))
    f.box("paper", (2.2, 0.12, 0.6), (0.4, 0.02, 0.3), yaw=0.6)
    return f


def clothesline():
    """Two posts of pipe and lines between them, sheets frozen stiff on them."""
    f = Fixture("clothesline")
    for x in (-3.0, 3.0):
        f.tube("metal_grey", (x, 0, 0), (x, 2.0, 0), 0.04, sides=5)
        f.tube("metal_grey", (x, 2.0, -0.6), (x, 2.0, 0.6), 0.025, sides=4)
        f.solid((x, 1.0, 0), (0.1, 2.0, 0.1))
    rng = random.Random(9)
    for z in (-0.5, 0.0, 0.5):
        f.box("metal_dark", (0, 1.98, z), (6.0, 0.01, 0.01))
        for k in range(rng.randint(1, 3)):
            x = rng.uniform(-2.2, 2.2)
            f.box(rng.choice(["paint_white", "paint_cream", "fabric", "paint_blue"]), (x, 1.55, z),
                  (rng.uniform(0.5, 1.2), 0.85, 0.02), tilt=(0.08, 0))
    return f


def snowman():
    """A snowman: three balls, a carrot, coal for eyes, a bucket for a hat, sticks for arms."""
    f = Fixture("snowman")
    y = 0.0
    for r in (0.45, 0.33, 0.24):
        f.cylinder("snow", (0, y, 0), r, r * 1.7, sides=8, top_radius=r * 0.7, start=0.2)
        y += r * 1.55
    f.solid((0, 0.7, 0), (0.7, 1.4, 0.7))
    f.cylinder("metal_red", (0, y + 0.0, 0), 0.15, 0.22, sides=6, top_radius=0.18)
    f.box("metal_red", (0, y - 0.2, 0.3), (0.05, 0.05, 0.22))
    for x in (-0.08, 0.08):
        f.box("coal", (x, y - 0.12, 0.22), (0.05, 0.05, 0.03))
    for side in (-1, 1):
        f.box("wood_dark", (side * 0.5, 0.95, 0), (0.6, 0.03, 0.03), tilt=(0, side * 0.5))
    return f


def concrete_fence():
    """Three panels of the fence every Soviet yard had: concrete with its diamond pattern, 2.4 m."""
    f = Fixture("concrete_fence")
    panels = 3
    w = 4.0
    for k in range(panels):
        x = (k - (panels - 1) / 2) * w
        f.block("concrete", (x, 1.2, 0), (w - 0.1, 2.4, 0.12))
        for i in range(5):
            for j in range(3):
                for side in (-0.065, 0.065):
                    f.box("concrete_dark", (x - 1.6 + i * 0.8, 0.6 + j * 0.6, side), (0.32, 0.32, 0.01),
                          tilt=(0, math.pi / 4))
    for k in range(panels + 1):
        x = (k - panels / 2) * w
        f.block("concrete_dark", (x, 1.3, 0), (0.25, 2.6, 0.25))
        f.box("snow", (x, 2.63, 0), (0.25, 0.06, 0.25), hide=("bottom",))
    f.box("snow", (0, 2.43, 0), (panels * w, 0.05, 0.12), hide=("bottom",))
    return f


def wooden_fence():
    """A fence of grey planks, leaning, some missing: 8 m."""
    f = Fixture("wooden_fence")
    rng = random.Random(4)
    for k in range(4):
        f.box("wood_dark", (-4.0 + k * 2.66, 0.8, 0), (0.1, 1.6, 0.1))
    f.box("planks_grey", (0, 0.4, -0.06), (8.0, 0.08, 0.04))
    f.box("planks_grey", (0, 1.2, -0.06), (8.0, 0.08, 0.04))
    for k in range(52):
        if rng.random() < 0.08:
            continue
        x = -3.9 + k * 0.15
        h = rng.uniform(1.35, 1.6)
        f.box("planks_grey", (x, h / 2, 0.0), (0.12, h, 0.02), tilt=(0, rng.uniform(-0.04, 0.04)))
    f.solid((0, 0.8, 0), (8.0, 1.6, 0.12))
    return f


def road_sign():
    """A road sign on its pole: a speed limit of forty, the name of the settlement on the next."""
    f = Fixture("road_sign")
    f.box("metal_grey", (0, 1.25, 0), (0.07, 2.5, 0.07))
    f.solid((0, 1.25, 0), (0.1, 2.5, 0.1))
    with f.at(0, 2.2, 0.04):
        f.box("metal_red", (0, 0, 0), (0.6, 0.6, 0.01), hide=("north",))
        f.box("paint_white", (0, 0, 0.006), (0.46, 0.46, 0.01), hide=("north",))
        f.text("metal_dark", "40", (0, -0.1, 0.012), 0.25, depth=0.004)
    with f.at(0, 1.6, 0.04):
        f.box("paint_white", (0, 0, 0), (1.1, 0.35, 0.01), hide=("north",))
        f.text("metal_dark", "КЕДРОВЫЙ", (0, -0.07, 0.006), 0.14, depth=0.004)
    f.box("snow", (0, 2.52, 0.04), (0.6, 0.04, 0.05), hide=("bottom",))
    return f


def fire_barrel():
    """A steel drum with a fire in it, where the night watchman warms his hands."""
    f = Fixture("fire_barrel")
    f.cylinder("rust", (0, 0, 0), 0.3, 0.9, sides=10, solid=True, caps=(True, False))
    for k in range(4):
        f.box("flame", (0.05 * math.cos(k * 2.1), 0.95 + k * 0.1, 0.05 * math.sin(k * 1.3)),
              (0.32 - k * 0.07, 0.15, 0.32 - k * 0.07), yaw=k * 0.7)
    for k in range(3):
        f.box("wood_dark", (0.0, 0.85, 0.0), (0.5, 0.06, 0.06), yaw=k * 1.0)
    f.lamp((0, 1.4, 0), "Flame", 200_000.0, 8.0)
    f.sound((0, 1.0, 0), "Fire")
    return f


FIXTURES = {
    "rocket": rocket,
    "swings": swings,
    "pull_up_bar": pull_up_bar,
    "hockey_box": hockey_box,
    "bench": bench,
    "bins": bins,
    "clothesline": clothesline,
    "snowman": snowman,
    "concrete_fence": concrete_fence,
    "wooden_fence": wooden_fence,
    "road_sign": road_sign,
    "fire_barrel": fire_barrel,
}
