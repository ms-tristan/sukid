"""What works in the department store (`univermag.py`), props the server moves:

- `train_breaker.glb`: its main breaker, a marble board on an iron frame, around its middle, facing +z; and
  `train_knife.glb`, the blades on their bar with their handle, around the hinge, up as they are when shut;
- `train_slat.glb`: a slat of its strongroom's shutter, around its middle, as wide as the way in it shuts;
- `train_trolley.glb`: a trolley of its self-service, around the middle of its collider, pushed towards +x.

In the game's own meters.
"""

import math

from shapes import Part

# The breaker's hinge, from the middle of its board: the client's `game/store.rs` hangs the blades there.
HINGE = (0.0, -0.2, 0.1)
BLADES = (-0.2, 0.0, 0.2)
LONG = 0.42

# The shutter's collider (`PropKind::Shutter`), and how many slats it has: the same file stacks them.
SHUTTER = (3.44, 3.36, 0.1)
SLATS = 21

# The trolley's collider: a basket whose floor is this high.
TROLLEY = (1.1, 1.0, 0.66)
BASKET = 0.48


def breaker():
    """White marble, as switchboards were made of, bolted on angle iron: the jaws the blades close in, their hinges,
    two dials that have read nothing for forty years, the fuses under it, and the lamp that says it waits."""
    s = Part("train_breaker")
    w, h, d = 1.1, 1.5, 0.3
    front = 0.02
    for sx in (-1, 1):
        s.box("cast_iron", (sx * (w / 2 - 0.03), 0, -0.06), (h, 0.06, 0.16), bevel=0.004, along=(0, 1, 0), up=(1, 0, 0))
    for sy in (-1, 1):
        s.box("cast_iron", (0, sy * (h / 2 - 0.03), -0.06), (w - 0.12, 0.06, 0.16), bevel=0.004)
    s.box("marble", (0, 0, 0), (w - 0.1, h - 0.1, 0.04), bevel=0.008)
    for sx in (-1, 1):
        for sy in (-1, 1):
            s.bolt((sx * 0.45, sy * 0.65, front), (0, 0, 1), 0.02)
    # The bars behind the fuses, the hinges and the jaws, a phase each.
    for x in BLADES:
        s.box("cast_iron", (x, HINGE[1], front + 0.012), (0.09, 0.09, 0.024), bevel=0.004)
        for side in (-1, 1):
            s.box("brass", (x + side * 0.018, HINGE[1], front + 0.055), (0.012, 0.07, 0.09), bevel=0.002)
        s.lathe("brass", (x - 0.034, HINGE[1], HINGE[2]), (1, 0, 0), [(0, 0.016), (0.068, 0.016)], sides=8)
        y = HINGE[1] + LONG - 0.04
        s.box("cast_iron", (x, y, front + 0.012), (0.09, 0.11, 0.024), bevel=0.004)
        for side in (-1, 1):
            s.box("brass", (x + side * 0.017, y, front + 0.055), (0.009, 0.09, 0.085), bevel=0.002)
            s.box("brass", (x + side * 0.026, y, front + 0.1), (0.022, 0.09, 0.012), bevel=0.002)
        s.rod("brass", [(x, y + 0.05, front + 0.03), (x, y + 0.13, front + 0.02), (x, y + 0.13, -0.05)], 0.013, sides=6)
        # Its fuse: porcelain, two brass caps.
        s.lathe("porcelain", (x, -0.36, front + 0.045), (0, -1, 0), [(0.0, 0.03), (0.16, 0.03)], sides=10)
        for y in (-0.36, -0.52):
            s.lathe("brass", (x, y + 0.012, front + 0.045), (0, -1, 0), [(0.0, 0.034), (0.024, 0.034)], sides=10)
            s.box("brass", (x, y, front + 0.012), (0.03, 0.03, 0.03), bevel=0.003)
        s.rod("brass", [(x, HINGE[1] - 0.04, front + 0.02), (x, -0.35, front + 0.02)], 0.011, sides=6)
    # Two dials.
    for x in (-0.24, 0.24):
        s.lathe("lacquer", (x, 0.54, front), (0, 0, 1), [(0.0, 0.115), (0.05, 0.115), (0.062, 0.1), (0.056, 0.092)], sides=20,
                stands=True, ends=False)
        s.lathe("enamel_cream", (x, 0.54, front + 0.046), (0, 0, 1), [(0.0, 0.094), (0.003, 0.0)], sides=20, stands=True)
        for k in range(9):
            a = math.radians(210 - 30 * k)
            s.box("lacquer", (x + 0.076 * math.cos(a), 0.54 + 0.076 * math.sin(a), front + 0.05), (0.016, 0.004, 0.002),
                  bevel=0.0, along=(math.cos(a), math.sin(a), 0))
        a = math.radians(205)
        s.box("enamel_red", (x + 0.035 * math.cos(a), 0.54 + 0.035 * math.sin(a), front + 0.053), (0.09, 0.005, 0.002),
              bevel=0.0, along=(math.cos(a), math.sin(a), 0))
    # The plate that names it, enamelled, and the arrow up to where it is on.
    s.box("enamel_red", (0, -0.63, front + 0.004), (0.62, 0.1, 0.008), bevel=0.003)
    letters(s, "РУБИЛЬНИК", (0, -0.662, front + 0.0095), 0.062)
    s.relief("enamel_red", (0.4, 0.06, front), [(-0.012, -0.12), (0.012, -0.12), (0.012, 0.04), (0.035, 0.04), (0.0, 0.1),
                                              (-0.035, 0.04), (-0.012, 0.04)], 0.004)
    return s


def letters(s, words, at, high):
    """Painted letters standing on what faces +z."""
    from kit import Fixture
    f = Fixture("letters")
    f.text("enamel_cream", words, (0.0, 0.0, 0.0), high, depth=0.0)
    points, faces = f.parts["enamel_cream"]
    x, y, z = at
    s.copied("enamel_cream", [(px + x, py + y, z) for px, py, _ in points], faces)


def knife():
    """The blades, up from their hinge, the ebonite bar that holds them together and the handle that throws them."""
    s = Part("train_knife")
    for x in BLADES:
        s.box("brass", (x, LONG / 2 - 0.01, 0), (LONG, 0.055, 0.011), bevel=0.002, along=(0, 1, 0), up=(0, 0, 1))
    bar = 0.2
    s.box("lacquer", (0, bar, 0.035), (0.56, 0.05, 0.04), bevel=0.008)
    for x in BLADES:
        s.bolt((x, bar, 0.055), (0, 0, 1), 0.01, mat="brass")
    s.rod("cast_iron", [(0, bar, 0.05), (0, bar + 0.02, 0.12), (0, bar + 0.11, 0.2)], 0.015, sides=8)
    grip = (0, bar + 0.11, 0.2)
    s.lathe("enamel_red", grip, (0, 0.77, 0.64), [(0.0, 0.017), (0.02, 0.026), (0.1, 0.03), (0.17, 0.025), (0.19, 0.012),
                                                (0.194, 0.0)], sides=12)
    return s


def slat():
    """A slat of rolled steel, its lip hooked in the next one's."""
    s = Part("train_slat")
    w, h = SHUTTER[0], SHUTTER[1] / SLATS
    outline = [(-h / 2, -0.012), (-h / 2 + 0.02, -0.02), (-h * 0.18, 0.022), (h * 0.18, 0.026), (h / 2 - 0.022, -0.004),
               (h / 2 - 0.012, 0.016), (h / 2, 0.014), (h / 2, -0.02), (h * 0.2, -0.004), (-h * 0.2, -0.006)]
    s.profile("worn_steel", (0, 0, 0), outline, w, bevel=0.0)
    # Drawn across x here: the outline is (up, out) of what is seen from its right.
    import mathutils
    turn = mathutils.Matrix(((0, 0, 1, 0), (1, 0, 0, 0), (0, 1, 0, 0), (0, 0, 0, 1)))
    for shape in s.parts.values():
        for vert in shape.verts:
            vert.co = turn @ vert.co
        shape.normal_update()
    for side in (-1, 1):
        s.box("cast_iron", (side * (w / 2 - 0.02), 0, 0.0), (0.04, h * 0.7, 0.05), bevel=0.004)
    return s


def trolley():
    """A frame of bent tube on four castors, a basket of wire, a bar to push it by with the store's plate on it."""
    s = Part("train_trolley")
    long, high, wide = TROLLEY
    foot, floor = -high / 2, -high / 2 + BASKET
    top = floor + 0.4
    # The basket narrows a little towards its front and its floor.
    back, front = -long / 2 + 0.1, long / 2 - 0.02
    corners = lambda y: [(back, y, -w(y)), (front - lean(y), y, -w(y)), (front - lean(y), y, w(y)), (back, y, w(y))]
    w = lambda y: wide / 2 - 0.03 - 0.045 * (top - y) / (top - floor)
    lean = lambda y: 0.09 * (top - y) / (top - floor)
    ring = corners(top)
    s.rod("worn_steel", [*ring, ring[0]], 0.011, sides=6)
    for y in (floor, floor + 0.13, floor + 0.265):
        ring = corners(y)
        s.rod("worn_steel", [*ring, ring[0]], 0.0055, sides=4)
    # Its wires: up the sides and the ends, and across the floor.
    for k in range(1, 13):
        t = k / 13
        for side in (-1, 1):
            low = back + (front - lean(floor) - back) * t
            s.rod("worn_steel", [(low, floor, side * w(floor)), (back + (front - back) * t, top, side * w(top))], 0.0034, sides=3)
        x = back + (front - lean(floor) - back) * t
        s.rod("worn_steel", [(x, floor, -w(floor)), (x, floor, w(floor))], 0.0034, sides=3)
    for k in range(1, 7):
        t = 2 * k / 7 - 1
        s.rod("worn_steel", [(back, top, t * w(top)), (back, floor, t * w(floor)), (front - lean(floor), floor, t * w(floor)),
                             (front, top, t * w(top))], 0.0034, sides=3)
    # The frame under it, from the handle down to the castors.
    for side in (-1, 1):
        z = side * 0.27
        s.rod("worn_steel", [(-long / 2 + 0.03, high / 2 - 0.03, z), (back - 0.01, top - 0.06, z), (back + 0.02, floor - 0.02, z),
                             (back + 0.1, foot + 0.16, z), (front - 0.06, foot + 0.12, z * 0.86)], 0.013, sides=8)
        s.rod("worn_steel", [(front - 0.2, floor - 0.01, z * 0.95), (front - 0.12, foot + 0.12, z * 0.88)], 0.011, sides=6)
        for x, out in ((back + 0.1, z), (front - 0.1, z * 0.87)):
            s.box("cast_iron", (x, foot + 0.1, out), (0.05, 0.05, 0.03), bevel=0.004)
            for fork in (-1, 1):
                s.bar("cast_iron", (x, foot + 0.09, out + fork * 0.018), (x - 0.02, foot + 0.045, out + fork * 0.018), 0.022, 0.004,
                      bevel=0.0, up=(1, 0, 0))
            s.lathe("rubber", (x - 0.02, foot + 0.05, out - 0.012), (0, 0, 1), [(0.0, 0.034), (0.005, 0.05), (0.019, 0.05), (0.024, 0.034)],
                    sides=12)
            s.lathe("worn_steel", (x - 0.02, foot + 0.05, out - 0.016), (0, 0, 1), [(0.0, 0.012), (0.032, 0.012)], sides=6)
    s.rod("worn_steel", [(back + 0.1, foot + 0.17, -0.27), (back + 0.1, foot + 0.17, 0.27)], 0.01, sides=6)
    # The bar one pushes it by: red, worn to the steel in its middle.
    x, y = -long / 2 + 0.03, high / 2 - 0.03
    s.rod("worn_steel", [(x, y, -0.27), (x, y, 0.27)], 0.012, sides=8)
    for side in (-1, 1):
        s.lathe("enamel_red", (x, y, side * 0.06), (0, 0, side), [(0.0, 0.018), (0.2, 0.018)], sides=10)
    s.box("enamel_cream", (x + 0.02, y - 0.05, 0), (0.2, 0.075, 0.006), bevel=0.002, along=(0, 0, 1), up=(0, 1, 0))
    return s


FIXTURES = {"train_breaker": breaker, "train_knife": knife, "train_slat": slat, "train_trolley": trolley}
