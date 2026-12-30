"""The kits robots are improved with, sold by the merchant, as they are worn and as they lie for sale: the client lays
the same pieces on a shelf and on a robot (`game/upgrades.rs`).

- `train_sole.glb`, `train_toe.glb`: a felt overshoe in two, for a foot bends at its toes;
- `train_ram.glb`: a pair of rams for a forearm;
- `train_pack.glb`: a second pack of batteries, under the first on the back;
- `train_cuirass.glb`, `train_pauldron.glb`: a breastplate cut from a boiler, and a shoulder's.

Each is drawn on the players' robot (`tools/blender/robot.py`), at its size, arms out: x to its left, y up, z ahead, from
the joint it hangs on, on its left side; its right one wears the same, turned round.
"""

import math

from mathutils import Vector

from shapes import Part

# What is seen from a hand away: how many meters of it one repetition of its photograph covers.
CLOSE = {"fabric": 0.3, "leather": 0.35, "paint_chipped": 0.6, "cast_iron": 0.6, "worn_steel": 0.4}
# The meters of the robot's file in a unit of its script.
UNIT = 0.988


def strap(s, points, wide, across, thick=0.006, mat="leather"):
    """A strap through `points`, `wide` along `across`."""
    for a, b in zip(points, points[1:]):
        a, b = Vector(a), Vector(b)
        way = (b - a).normalized() * thick * 0.4
        s.bar(mat, a - way, b + way, wide, thick, bevel=0.0, up=across)


def overshoe(s, outline):
    """Two layers of felt round a rubber one, whose edge stands proud, up to a boot's sole."""
    grown = lambda by: [(x + math.copysign(by, x), z) for x, z in outline]
    s.slab("fabric", (0.0, 0.007, 0.0), grown(0.0), 0.022, bevel=0.005)
    s.slab("rubber", (0.0, 0.0225, 0.0), grown(0.004), 0.009, bevel=0.0)
    s.slab("fabric", (0.0, 0.035, 0.0), grown(0.001), 0.016, bevel=0.004)


def sole():
    """Under a boot, from where its ankle meets the ground: a cup of felt round its heel, a strap over its instep."""
    s = Part("train_sole", **CLOSE)
    overshoe(s, [(-0.071, 0.129), (-0.071, -0.045), (-0.055, -0.074), (-0.025, -0.086),
                 (0.025, -0.086), (0.055, -0.074), (0.071, -0.045), (0.071, 0.129)])
    # The cup, sewn on, its edge bound in leather.
    outer = [(-0.071, 0.035), (-0.071, -0.045), (-0.055, -0.074), (-0.025, -0.086), (0.025, -0.086), (0.055, -0.074),
             (0.071, -0.045), (0.071, 0.035)]
    inner = [(x * 0.88, z + (0.009 if z < -0.05 else 0.0)) for x, z in outer]
    for (a, b), (c, d) in zip(zip(outer, outer[1:]), zip(inner, inner[1:])):
        for mat, low, high, out in (("fabric", 0.04, 0.082, 0.0), ("leather", 0.08, 0.09, 0.0015)):
            grow = lambda p: (p[0] + math.copysign(out, p[0]), p[1] - out)
            ring = [(*grow(a),), (*grow(b),), d, c]
            points = [(x, y, z) for y in (low, high) for x, z in ring]
            s.copied(mat, points, [(0, 1, 5, 4), (4, 5, 6, 7), (7, 6, 2, 3), (3, 0, 4, 7), (1, 2, 6, 5)])
    for k in range(3):
        s.rivet((-0.071 - 0.0005, 0.055, 0.02 - 0.022 * k), (-1, 0, 0), 0.003, "worn_steel")
        s.rivet((0.071 + 0.0005, 0.055, 0.02 - 0.022 * k), (1, 0, 0), 0.003, "worn_steel")
    # The strap, its buckle, and its end.
    z = 0.062
    strap(s, [(-0.075, 0.03, z), (-0.066, 0.08, z), (-0.05, 0.124, z), (0.05, 0.124, z), (0.066, 0.08, z),
              (0.075, 0.03, z)], 0.03, (0, 0, 1))
    side = Vector((0.36, -1.0, 0.0)).normalized()
    s.box("brass", (0.063, 0.102, z), (0.03, 0.04, 0.006), 0.002, along=(-side.x, -side.y, 0), up=(0, 0, 1))
    s.box("leather", (0.067, 0.1, z), (0.018, 0.026, 0.004), 0.0, along=(-side.x, -side.y, 0), up=(0, 0, 1))
    s.rod("worn_steel", [(0.063, 0.115, z), (0.075, 0.092, z)], 0.0022, sides=4)
    return s


def toe():
    """What goes on from the sole under a boot's toes, from the same place: a cap of rubber, a strap."""
    s = Part("train_toe", **CLOSE)
    overshoe(s, [(0.072, 0.131), (0.072, 0.205), (0.052, 0.234), (0.022, 0.246),
                 (-0.022, 0.246), (-0.052, 0.234), (-0.072, 0.205), (-0.072, 0.131)])
    lip = [(-0.074, 0.18), (-0.074, 0.206), (-0.053, 0.236), (-0.022, 0.249), (0.022, 0.249), (0.053, 0.236), (0.074, 0.206),
           (0.074, 0.18)]
    for a, b in zip(lip, lip[1:]):
        points = [(a[0], 0.03, a[1]), (b[0], 0.03, b[1]), (b[0] * 0.86, 0.066, b[1] - 0.016), (a[0] * 0.86, 0.066, a[1] - 0.016)]
        back = [(x * 0.94, y, z - 0.006) for x, y, z in points]
        s.copied("rubber", points + back, [(1, 0, 3, 2), (4, 5, 6, 7), (2, 3, 7, 6)])
    z = 0.158
    strap(s, [(-0.075, 0.03, z), (-0.062, 0.078, z), (-0.046, 0.094, z), (0.046, 0.094, z), (0.062, 0.078, z),
              (0.075, 0.03, z)], 0.024, (0, 0, 1))
    for x in (-0.03, 0.03):
        s.rivet((x, 0.097, z), (0, 1, 0), 0.005, "brass")
    return s


def ram():
    """Along a forearm, from its elbow: two cylinders clamped over its plates, whose polished rods pull on a collar
    at the wrist, and the hose that feeds them."""
    s = Part("train_ram", **CLOSE)
    along = (1, 0, 0)
    high, mid = 0.094, 0.012
    # The clamps, their ears bolted under them, and the saddles between them and the cylinders.
    for x in (0.066, 0.152):
        s.lathe("cast_iron", (x, mid, 0.0), along, [(0.0, 0.0600), (0.0, 0.068), (0.024, 0.068), (0.024, 0.0600)], sides=10, ends=False)
        for z in (-0.008, 0.008):
            s.box("cast_iron", (x + 0.012, mid - 0.075, z), (0.022, 0.024, 0.006), 0.0015)
        s.bolt((x + 0.012, mid - 0.078, 0.011), (0, 0, 1), 0.006, "worn_steel", washer=False)
        s.box("cast_iron", (x + 0.012, high - 0.024, 0.0), (0.026, 0.018, 0.098), 0.004)
        for z in (-0.027, 0.027):
            s.lathe("cast_iron", (x, high, z), along, [(0.0, 0.0205), (0.0, 0.0245), (0.024, 0.0245), (0.024, 0.0205)], sides=8, ends=False)
    for z in (-0.027, 0.027):
        at = lambda x: (x, high, z)
        # A barrel: its cap, its tube, its gland and its rod.
        s.lathe("cast_iron", at(0.036), along, [(0.0, 0.012), (0.004, 0.02), (0.02, 0.0225), (0.024, 0.0225)], sides=8)
        s.lathe("paint_chipped", at(0.056), along, [(0.0, 0.0205), (0.134, 0.0205)], sides=8, ends=False)
        s.lathe("brass", at(0.188), along, [(0.0, 0.0225), (0.012, 0.0225), (0.014, 0.017), (0.022, 0.016), (0.022, 0.01)], sides=8)
        s.rod("worn_steel", [at(0.2), at(0.262)], 0.0095, sides=6)
        s.lathe("cast_iron", at(0.255), along, [(0.0, 0.013), (0.018, 0.013), (0.022, 0.009)], sides=8)
    # The collar they pull on.
    s.box("cast_iron", (0.268, high, 0.0), (0.014, 0.022, 0.086), 0.004)
    s.box("cast_iron", (0.268, high - 0.03, 0.0), (0.012, 0.05, 0.05), 0.003)
    s.lathe("cast_iron", (0.257, 0.002, 0.0), along, [(0.0, 0.0405), (0.0, 0.05), (0.022, 0.05), (0.022, 0.0405)], sides=10, ends=False)
    for z in (-0.016, 0.016):
        s.bolt((0.2745, high - 0.03, z), along, 0.0055, "worn_steel", washer=False)
    # What feeds them: a block across, a hose down to the elbow's pin.
    s.box("brass", (0.05, high + 0.024, 0.0), (0.024, 0.016, 0.066), 0.003)
    s.rod("rubber", [(0.05, high + 0.03, 0.0), (0.02, high + 0.034, 0.012), (-0.012, high + 0.004, 0.04), (-0.014, 0.05, 0.056),
                     (0.0, 0.012, 0.058)], 0.0085, sides=6)
    s.lathe("brass", (0.0, 0.0, 0.05), (0, 0, 1), [(0.0, 0.016), (0.014, 0.016), (0.018, 0.01)], sides=8, stands=True)
    return s


def pack():
    """Two cells lying across the small of the back, from the middle of them, in a cradle hooked under the first
    pack; `z` is ahead: what is seen of it is towards `-z`."""
    s = Part("train_pack", **CLOSE)
    cells = (0.052, -0.054)
    s.box("worn_steel", (0.0, 0.0, 0.052), (0.27, 0.2, 0.01), 0.004)
    for y in cells:
        s.lathe("paint_chipped", (-0.125, y, 0.0), (1, 0, 0), [(0.0, 0.0485), (0.25, 0.0485)], sides=12, ends=False)
        for e in (-1, 1):
            s.lathe("cast_iron", (e * 0.118, y, 0.0), (e, 0, 0), [(0.0, 0.05), (0.004, 0.0525), (0.016, 0.0525), (0.026, 0.044), (0.028, 0.02)], sides=12)
            s.lathe("brass", (e * 0.145, y, 0.0), (e, 0, 0), [(0.0, 0.015), (0.008, 0.015), (0.01, 0.009), (0.02, 0.009)], sides=8)
    # From one cell's end to the other's, bared where it is screwed on.
    s.bar("copper", (-0.16, cells[1] - 0.012, 0.0), (-0.16, cells[0] + 0.012, 0.0), 0.02, 0.005, bevel=0.001, up=(0, 0, 1))
    # The cradle's bands, and its feet.
    for x in (-0.07, 0.07):
        for y in cells:
            s.lathe("cast_iron", (x - 0.011, y, 0.0), (1, 0, 0), [(0.0, 0.0485), (0.0, 0.0535), (0.022, 0.0535), (0.022, 0.0485)], sides=12, ends=False)
        s.box("cast_iron", (x, 0.0, 0.028), (0.026, 0.2, 0.044), 0.004)
        s.box("cast_iron", (x, -0.001, -0.036), (0.022, 0.03, 0.02), 0.004)
        s.bolt((x, -0.001, -0.046), (0, 0, -1), 0.008, "worn_steel")
        # The hooks on the first pack's foot.
        strap(s, [(x, 0.09, 0.038), (x, 0.118, 0.022), (x, 0.142, 0.0)], 0.024, (1, 0, 0))
        s.box("brass", (x, 0.112, 0.022), (0.034, 0.018, 0.012), 0.002, up=(0, 0.75, -0.6))
    # A gauge between them, its glass lit, and its plate.
    s.box("cast_iron", (0.0, 0.0, -0.034), (0.07, 0.05, 0.036), 0.006)
    s.lathe("brass", (0.0, 0.0, -0.05), (0, 0, -1), [(0.0, 0.022), (0.008, 0.022), (0.01, 0.017), (0.005, 0.016)], sides=10, ends=False)
    s.lathe("bulb", (0.0, 0.0, -0.051), (0, 0, -1), [(0.0, 0.017), (0.004, 0.0)], sides=10, stands=True)
    s.box("rubber", (0.003, 0.003, -0.0565), (0.018, 0.0025, 0.002), 0.0, along=(0.6, 0.8, 0))
    # The cable that joins it to the first.
    s.rod("rubber", [(0.16, cells[0], 0.0), (0.176, cells[0] + 0.01, 0.0), (0.18, 0.1, -0.006), (0.168, 0.145, -0.012)], 0.0095, sides=5)
    s.rod("rubber", [(0.16, cells[1], 0.0), (0.174, cells[1] + 0.012, 0.004), (0.176, 0.0, 0.006), (0.172, cells[0], 0.002)], 0.0075, sides=5)
    return s


# The robot's chest, ring by ring (`robot.py`): how high, its middle, half its width and its depth.
CHEST = ((0.36, 0.026, 0.165, 0.135), (0.42, 0.026, 0.19, 0.155), (0.52, 0.03, 0.208, 0.168), (0.6, 0.036, 0.198, 0.158),
         (0.65, 0.042, 0.155, 0.125), (0.7, 0.046, 0.1, 0.09))
# Where the breastplate hangs from.
HEART = 0.52


def chest(turn, z, off):
    """The chest's surface `turn` radians from its front, `off` over it, from its heart."""
    for low, high in zip(CHEST, CHEST[1:]):
        if z <= high[0]:
            break
    t = (z - low[0]) / (high[0] - low[0])
    y, w, d = (a + (b - a) * t for a, b in zip(low[1:], high[1:]))
    bulge = lambda v: math.copysign(abs(v) ** (2 / 3), v)
    x, y = bulge(math.sin(turn)) * (w + off), y - bulge(math.cos(turn)) * (d + off)
    return Vector((x, z - HEART, -y)) * UNIT


def shell(s, mat, surface, columns, rows, thick):
    """A sheet through `surface(column, row, how thick)`, its two faces and its edges; returns its rim."""
    at = lambda k, j, off: surface(k / columns, j / rows, off)
    wide = columns + 1
    points = [at(k, j, off) for off in (thick, 0.0) for j in range(rows + 1) for k in range(wide)]
    back = wide * (rows + 1)
    faces = []
    for j in range(rows):
        for k in range(columns):
            a, b, c, d = j * wide + k, j * wide + k + 1, (j + 1) * wide + k + 1, (j + 1) * wide + k
            faces += [(a, b, c, d), (back + d, back + c, back + b, back + a)]
    rim = [k for k in range(wide)] + [j * wide + columns for j in range(1, rows + 1)]
    rim += [rows * wide + k for k in reversed(range(columns))] + [j * wide for j in reversed(range(1, rows))]
    for a, b in zip(rim, rim[1:] + rim[:1]):
        faces.append((b, a, back + a, back + b))
    s.copied(mat, points, faces)
    return [(points[k] + points[back + k]) / 2 for k in rim]


def cuirass():
    """Two sheets of a boiler, beaten round a chest and riveted, a keel down their middle, their edges rolled."""
    s = Part("train_cuirass", **CLOSE)

    def plate(foot, top, spread, off, dip):
        def surface(u, v, thick):
            u = 2 * u - 1
            # Hollow under the neck, and under the arms.
            crown = top - dip * (1 - abs(u) ** 2.2)
            z = foot + v * (crown - foot)
            turn = u * (spread - 0.34 * v ** 2)
            keel = 0.016 * max(0.0, 1 - abs(u) * 3.2)
            return chest(turn, z, off + keel + thick)
        return surface

    breast = plate(0.445, 0.655, 1.12, 0.026, 0.05)
    belly = plate(0.375, 0.475, 1.05, 0.038, 0.0)
    for surface, rows in ((breast, 4), (belly, 1)):
        rim = shell(s, "paint_chipped", surface, 12, rows, 0.007)
        s.rod("cast_iron", [*rim, rim[0]], 0.0065, sides=4)
    out = lambda at: Vector((at.x, 0.0, at.z + 0.03)).normalized()
    for k in range(9):
        at = belly(0.06 + 0.11 * k, 0.72, 0.007)
        s.rivet(at, out(at), 0.0075)
    for side in (-1, 1):
        for v in (0.3, 0.5, 0.7):
            at = breast(0.5 + side * 0.44, v, 0.007)
            s.rivet(at, out(at), 0.0065)
        # The buckles of the straps it hangs by, which go over the shoulders to the pack.
        top = breast(0.5 + side * 0.36, 0.93, 0.008)
        x = top.x
        strap(s, [top - Vector((0, 0.035, -0.004)), top + Vector((0, 0.01, 0.002)), Vector((x * 0.97, 0.142, 0.075)), Vector((x * 0.95, 0.168, 0.0)),
                  Vector((x * 0.95, 0.155, -0.09)), Vector((x * 0.95, 0.11, -0.165))], 0.03, (1, 0, 0))
        s.box("brass", top + Vector((0, -0.012, 0.009)), (0.042, 0.03, 0.006), 0.002, up=(0, 1, 0.3))
        # And round its sides.
        for z in (0.46, 0.535):
            path = [chest(side * turn, z, 0.012) for turn in (0.9, 1.25, 1.57, 1.95, 2.35)]
            strap(s, path, 0.024, (0, 1, 0))
    # Where it was holed, and mended: a patch, askew.
    at = breast(0.7, 0.5, 0.0075)
    side, up = (breast(0.8, 0.5, 0.0075) - breast(0.6, 0.5, 0.0075)).normalized(), Vector((0.1, 1.0, 0.0))
    s.box("cast_iron", at, (0.07, 0.056, 0.006), 0.0015, along=side, up=up)
    front = side.cross(Vector((0, 1, 0))).normalized()
    for dx, dy in ((-0.027, -0.02), (0.027, -0.02), (-0.027, 0.02), (0.027, 0.02)):
        s.rivet(at + side * dx + Vector((0, dy, 0)) + front * 0.003, front, 0.0045)
    # And dents nobody mended.
    for u, v, r in ((0.3, 0.42, 0.011), (0.37, 0.3, 0.008), (0.24, 0.62, 0.009)):
        at = breast(u, v, 0.0072)
        s.lathe("worn_steel", at, out(at), [(0.0, r * 1.5), (0.0008, r)], sides=8, ends=False)
        s.lathe("soot", at, out(at), [(0.0004, r), (0.0008, 0.0)], sides=8, stands=True)
    return s


def pauldron():
    """Over a shoulder, from its joint, the arm along x: a dome, two lames under it which slide down the arm, and
    the strap that holds them."""
    s = Part("train_pauldron", **CLOSE)

    def lame(profile, reach):
        """A sheet round the arm, `reach` radians either side of its top; `profile` its radius along it."""
        def surface(u, v, thick):
            step = min(int(v * (len(profile) - 1) + 1e-6), len(profile) - 2)
            (x0, r0), (x1, r1) = profile[step], profile[step + 1]
            t = v * (len(profile) - 1) - step
            turn = (1 - 2 * u) * reach
            r = r0 + (r1 - r0) * t + thick
            return Vector((x0 + (x1 - x0) * t, 0.012 + r * math.cos(turn), r * math.sin(turn)))
        return surface

    dome = [(-0.058, 0.074), (-0.032, 0.1), (0.008, 0.11), (0.046, 0.106), (0.076, 0.092)]
    for profile, reach, columns in ((dome, 1.75, 10), ([(0.066, 0.086), (0.112, 0.08)], 1.6, 8), ([(0.102, 0.074), (0.148, 0.069)], 1.5, 8)):
        surface = lame(profile, reach)
        rim = shell(s, "paint_chipped", surface, columns, len(profile) - 1, 0.006)
        s.rod("cast_iron", [*rim, rim[0]], 0.005, sides=4)
        for u in (0.1, 0.5, 0.9):
            at = surface(u, 0.86, 0.006)
            turn = (1 - 2 * u) * reach
            s.rivet(at, (0, math.cos(turn), math.sin(turn)), 0.006)
    # The strap under the arm.
    s.lathe("leather", (0.115, 0.0, 0.0), (1, 0, 0), [(0.0, 0.056), (0.0, 0.06), (0.022, 0.06), (0.022, 0.056)], sides=10, ends=False)
    s.box("brass", (0.126, -0.03, 0.05), (0.026, 0.03, 0.006), 0.002, up=(0, 0.85, 0.5))
    return s


FIXTURES = {"train_sole": sole, "train_toe": toe, "train_ram": ram, "train_pack": pack, "train_cuirass": cuirass,
            "train_pauldron": pauldron}
