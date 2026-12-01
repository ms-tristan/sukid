"""The taiga and what lies beyond the settlement: pines, birches, firs, rocks; the far blocks of the
town down the valley, the ridge of the mountains. Each its origin on the ground."""

import math
import random

from kit import Fixture


def tree(f, rng, height, crown, layers, mat="needles", snow=True):
    """A conifer: a trunk, cones of needles stacked up it, snow on their tops."""
    f.cylinder("bark", (0, 0, 0), 0.18 * height / 14, height * 0.95, sides=6, top_radius=0.05)
    f.solid((0, 1.5, 0), (0.5 * height / 14, 3.0, 0.5 * height / 14))
    for k in range(layers):
        t = k / layers
        y = height * (0.25 + 0.7 * t)
        r = crown * (1.0 - t * 0.85) * rng.uniform(0.9, 1.1)
        h = height * 0.28
        f.cylinder(mat, (0, y, 0), r, h, sides=7, top_radius=0.0, start=rng.uniform(0, 1))
        if snow:
            f.cylinder("snow", (0, y + h * 0.35, 0), r * 0.7, h * 0.3, sides=7, top_radius=r * 0.3,
                       start=rng.uniform(0, 1), caps=(False, True))


def pine():
    """A tall pine of the taiga, its crown high, snow on its branches."""
    f = Fixture("pine")
    rng = random.Random(1)
    tree(f, rng, 16.0, 2.6, 5)
    f.perch((0, 15.0, 0))
    return f


def fir():
    """A young fir, dense to the ground, bent under the snow."""
    f = Fixture("fir")
    rng = random.Random(2)
    f.cylinder("bark", (0, 0, 0), 0.12, 6.5, sides=6, top_radius=0.03)
    f.solid((0, 1.0, 0), (0.5, 2.0, 0.5))
    for k in range(6):
        y = 0.4 + k * 1.0
        r = 1.8 * (1.0 - k / 6.5)
        f.cylinder("needles", (0, y, 0), r, 1.6, sides=7, top_radius=0.0, start=rng.uniform(0, 1))
        f.cylinder("snow", (0, y + 0.55, 0), r * 0.65, 0.5, sides=7, top_radius=r * 0.25, caps=(False, True))
    return f


def birch():
    """A birch: a white trunk leaning a little, bare branches against the sky."""
    f = Fixture("birch")
    rng = random.Random(3)
    lean = 0.08
    f.tube("birch", (0, 0, 0), (lean * 9, 9.0, 0.2), 0.16, sides=6)
    f.solid((0, 1.5, 0), (0.4, 3.0, 0.4))
    for k in range(9):
        y = rng.uniform(4.0, 8.5)
        angle = rng.uniform(0, math.tau)
        length = rng.uniform(1.2, 2.6)
        start = (lean * y, y, 0.2 * y / 9)
        end = (start[0] + length * math.cos(angle), y + length * 0.6, start[2] + length * math.sin(angle))
        f.tube("birch", start, end, 0.05, sides=4)
        for j in range(2):
            twig = (end[0] + rng.uniform(-0.6, 0.6), end[1] + rng.uniform(0.2, 0.8), end[2] + rng.uniform(-0.6, 0.6))
            f.tube("bark", end, twig, 0.02, sides=3)
    f.perch((lean * 9, 9.0, 0.2))
    return f


def rocks():
    """Boulders half buried in the snow."""
    f = Fixture("rocks")
    rng = random.Random(5)
    for k in range(4):
        size = rng.uniform(0.8, 2.2)
        x, z = rng.uniform(-1.8, 1.8), rng.uniform(-1.5, 1.5)
        f.box("rock", (x, size * 0.3, z), (size * 1.3, size * 0.9, size), yaw=rng.uniform(0, 3),
              tilt=(rng.uniform(-0.3, 0.3), rng.uniform(-0.3, 0.3)))
        f.box("snow", (x, size * 0.72, z), (size, 0.1, size * 0.8), yaw=rng.uniform(0, 3))
        f.solid((x, size * 0.35, z), (size * 1.0, size * 0.7, size * 0.8))
    return f


def far_blocks():
    """The blocks of the town down the valley, far beyond the limits: nine storeys of lit windows
    (painted on, as nobody comes close), their roofs in the snow."""
    f = Fixture("far_blocks")
    rng = random.Random(81)
    for k in range(4):
        x = k * 34.0 + rng.uniform(-3.0, 3.0)
        z = rng.uniform(-8.0, 8.0)
        w, h, d = rng.choice((48.0, 60.0)), 27.0, 12.0
        yaw = rng.uniform(-0.15, 0.15)
        with f.at(x, 0, z, yaw):
            f.box("concrete_dark", (0, h / 2, 0), (w, h, d), hide=("bottom",))
            f.box("snow", (0, h + 0.1, 0), (w, 0.2, d), hide=("bottom",))
            for floor in range(9):
                for i in range(int(w / 3.0)):
                    if rng.random() < 0.3:
                        mat = rng.choice(["curtain_lit", "curtain_lit", "lit_window", "curtain_lit_green"])
                        f.box(mat, (-w / 2 + 1.5 + i * 3.0, 1.6 + floor * 2.9, d / 2 + 0.02), (1.3, 1.3, 0.02),
                              hide=("north",))
            for i in range(3):
                f.box("red_light", (-w / 2 + 2.0 + i * (w - 4.0) / 2, h + 0.4, 0), (0.3, 0.3, 0.3))
    return f


def ridge():
    """A ridge of the mountains, beyond the limits: rock faces with snow on every ledge."""
    f = Fixture("ridge")
    rng = random.Random(91)
    for k in range(14):
        x = k * 12.0 + rng.uniform(-4, 4)
        h = rng.uniform(25.0, 55.0)
        w = rng.uniform(16.0, 28.0)
        with f.at(x, 0, rng.uniform(-6, 6), rng.uniform(-0.3, 0.3)):
            f.cylinder("rock", (0, -2.0, 0), w, h, sides=5, top_radius=w * 0.15, start=rng.uniform(0, 1),
                       caps=(False, True))
            f.cylinder("snow", (0, h * 0.62, 0), w * 0.45, h * 0.4, sides=5, top_radius=w * 0.05,
                       start=rng.uniform(0, 1), caps=(False, True))
    return f


FIXTURES = {
    "pine": pine,
    "fir": fir,
    "birch": birch,
    "rocks": rocks,
    "far_blocks": far_blocks,
    "ridge": ridge,
}
