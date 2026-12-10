"""Street furniture of a Soviet settlement: lamps, benches, the bus stop, signs."""

import math

from kit import Fixture


def street_lamp():
    """A vibrated-concrete pole, octagonal and tapering, with a "cobra" sodium lamp at the end of a
    curved steel arm reaching over the road (towards +z)."""
    f = Fixture("street_lamp")
    f.cylinder("concrete", (0, 0, 0), 0.15, 8.6, sides=8, top_radius=0.09, solid=True,
               start=math.pi / 8)
    # The foot, cast with the pole, and the hatch of its cable box.
    f.cylinder("concrete_dark", (0, 0, 0), 0.19, 0.5, sides=8, start=math.pi / 8)
    f.box("metal_grey", (0, 1.1, 0.13), (0.1, 0.3, 0.04))
    # The arm: up, then curving out over the road.
    points = [(0, 8.2, 0), (0, 8.75, 0.15), (0, 9.0, 0.55), (0, 9.05, 1.1), (0, 8.98, 1.6)]
    for a, b in zip(points, points[1:]):
        f.tube("metal_grey", a, b, 0.035, sides=6)
    # The cobra's head: a long hood tilting down a little, its lens underneath.
    with f.at(0, 8.92, 1.85):
        f.box("metal_grey", (0, 0.04, 0), (0.28, 0.14, 0.62), tilt=(-0.12, 0.0))
        f.box("metal_grey", (0, 0.0, -0.32), (0.16, 0.12, 0.14))
        f.box("sodium", (0, -0.05, 0.03), (0.22, 0.04, 0.48), tilt=(-0.12, 0.0), hide=("top",))
        # Snow on the hood.
        f.box("snow", (0, 0.125, 0.0), (0.24, 0.03, 0.5), tilt=(-0.12, 0.0), hide=("bottom",))
    f.lamp((0, 8.6, 1.9), "Sodium", 720_000.0, 23.0)
    f.perch((0, 9.06, 1.85))
    # Snow piled on the foot.
    f.cylinder("snow", (0, 0, 0), 0.3, 0.12, sides=8, top_radius=0.17, caps=(False, True))
    return f


FIXTURES = {
    "street_lamp": street_lamp,
}
