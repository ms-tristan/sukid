"""Builds Grandfather Frost on the character's skeleton: crates/client/assets/models/characters/frost.glb.

He is what the department store "Zarya" had made for its children: an automaton of the New Year, in the blue coat of
Father Frost, who bowed on his plinth under the tree. The coat is real cloth and real fur, worn through where the
works inside rubbed it for years: on one side it is torn open from the hip down, on a steel leg. His face is a
porcelain mask with painted cheeks, half of it broken off a lamp in a brass ring; his beard is cotton wool. He
carries his sack over a shoulder, full of what he found since, and in the other hand his staff, whose star is a lamp.

He keeps the character's armature, bone for bone, as the robot does (`robot.py`), so the character's clips, the arms'
poses and the ragdoll work on him unchanged. The staff is in his right hand as the game holds a club: along the thumb.

His materials are zones the game colours (`outfits::frost`): `coat`, `fur` (its trimmings), `beard` (cotton wool),
`porcelain`, `blush` (his cheeks, his nose), `felt` (mittens and boots), `sack`, `rope`, `staff`, `silver`, `brass`,
`steel`, `dark` what is hollow, and what shines: `eye` and `star`. The vertex colours are the shade his own body casts
on him, which the game's material multiplies the light by.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/frost.py
"""

import math
import random
import sys
from pathlib import Path

from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import B, X, Y, Z, Body, bake_shade, export, open_armature  # noqa: E402

ZONES = ["coat", "fur", "beard", "porcelain", "blush", "felt", "sack", "rope", "staff", "silver", "brass", "steel", "dark", "eye", "star"]

# The coat, from its hem up to the shoulders: height, how far back its middle is, half its width, half its depth (for
# a body two units tall, as all the sizes here). A bell, over a belly.
COAT = [
    (-0.90, 0.015, 0.375, 0.335),
    (-0.60, 0.015, 0.335, 0.30),
    (-0.25, 0.010, 0.285, 0.26),
    (0.05, 0.000, 0.245, 0.235),
    (0.20, -0.005, 0.228, 0.222),
    (0.32, 0.000, 0.232, 0.222),
    (0.45, 0.020, 0.232, 0.200),
    (0.56, 0.040, 0.215, 0.170),
    (0.63, 0.048, 0.165, 0.135),
    (0.69, 0.045, 0.085, 0.085),
]
SPINE = [(0.145, "Hips"), (0.249, "Spine"), (0.37, "Spine1"), (0.509, "Spine2")]
ON_HEAD = {"Head": 1.0}
WAIST = 0.1


def coat(z):
    """The coat's section at the height `z`: how far back it is, half its width, half its depth."""
    z = min(max(z, COAT[0][0]), COAT[-1][0])
    for low, high in zip(COAT, COAT[1:]):
        if z <= high[0]:
            t = (z - low[0]) / (high[0] - low[0])
            return [a + (b - a) * t for a, b in zip(low[1:], high[1:])]


def around(turn, z, off=0.0):
    """The point of the coat `turn` degrees from its front, towards its left, `off` out of it."""
    back, width, depth = coat(z)
    t = math.radians(turn)
    return Vector((math.sin(t) * (width + off), back - math.cos(t) * (depth + off), z))


def follows(point):
    """What a point of the coat moves with: the spine above the waist; under it, the thigh it hangs over, the more the
    lower it hangs."""
    z = point.z
    if z >= WAIST:
        if z <= SPINE[0][0]:
            return {"Hips": 1.0}
        for (low, below), (high, above) in zip(SPINE, SPINE[1:]):
            if z <= high:
                t = (z - low) / (high - low)
                return {below: 1.0 - t, above: t}
        return {"Spine2": 1.0}
    hangs = 0.42 * min((WAIST - z) / 0.6, 1.0)
    side = max(-1.0, min(1.0, point.x / 0.25))
    left, right = hangs * (1.0 + side), hangs * (1.0 - side)
    return {"Hips": 1.0 - left - right, "LeftUpLeg": left, "RightUpLeg": right}


def cloth(body, zone, rows, weights=follows, closed=False, both=False, tone=None, skip=lambda row, column: False):
    """The surface through `rows` of points, each point following its own `weights(point)`, darkened by `tone(row,
    column)`, but the faces `skip(row, column)` says."""
    zone = body.zones.index(zone)
    for turned in (False, True) if both else (False,):
        made = []
        for r, row in enumerate(rows):
            verts = []
            for c, point in enumerate(row):
                vert = body.bm.verts.new(point * body.unit)
                vert[body.shade] = ((tone(r, c) if tone else 1.0),) * 3 + (1.0,)
                for bone, weight in weights(point).items():
                    if weight > 0.0:
                        vert[body.weights][body.groups[B + bone]] = weight
                verts.append(vert)
            made.append(verts)
        for r, (a, b) in enumerate(zip(made, made[1:])):
            for c in range(len(a) if closed else len(a) - 1):
                n = (c + 1) % len(a)
                if skip(r, c):
                    continue
                corners = [a[c], a[n], b[n], b[c]]
                body.bm.faces.new(corners[::-1] if turned else corners).material_index = zone


def lock(body, zone, points, radius, weights, sides=5, flat=0.7):
    """A tuft through `points`, thick in its middle, down to a tip."""
    n = len(points) - 1
    swell = lambda t: 0.62 + 0.55 * math.sin(math.pi * min(t * 1.25, 1.0))
    rings = [(at, radius * swell(k / n), radius * flat * swell(k / n), weights) for k, at in enumerate(points[:-1])]
    rings.append((points[-1], radius * 0.12, radius * 0.1, weights))
    body.tube(zone, rings, X, sides=sides, caps=(True, True))


def star(body, zone, at, facing, size, depth, points, weights, inner=0.42):
    """A star of so many `points`, its two faces raised in the middle."""
    up = (Z - facing * Z.dot(facing)) if abs(facing.z) < 0.9 else -Y
    up = up.normalized()
    across = up.cross(facing)
    rim = []
    for k in range(points * 2):
        t = math.pi * k / points
        r = size * (1.0 if k % 2 == 0 else inner)
        if k % 4 == 2:
            r *= 0.74
        rim.append(at + up * math.cos(t) * r + across * math.sin(t) * r)
    body.surface(zone, [rim, [at + facing * depth]], [weights] * 2, closed=True)
    body.surface(zone, [rim[::-1], [at - facing * depth]], [weights] * 2, closed=True)


def dress(body):
    """The coat, its skirts torn on his left, its fur, its sash, its stars."""
    sides = 20
    turns = [360.0 * k / sides for k in range(sides)]
    torn = lambda c: 4 <= c <= 6  # from 70 to 125 degrees: over his left leg
    rng = random.Random(1980)
    ragged = [rng.uniform(-0.02, 0.05) for _ in turns]
    # The body of it, in folds that deepen down the skirts.
    heights = (-0.90, -0.72, -0.5, -0.28, -0.08, 0.05, 0.16, 0.24, 0.34, 0.45, 0.56, 0.63, 0.69)
    rows = []
    for z in heights:
        fold = max(0.0, (0.05 - z) / 0.95) * 0.024
        row = []
        for c, turn in enumerate(turns):
            lifts = ragged[c] * max(0.0, (-0.28 - z) / 0.62)
            lifts += 0.16 * (1 + c % 2) * (torn(c) or torn(c - 1)) * max(0.0, (-0.5 - z) / 0.4)
            row.append(around(turn, z, fold * (1 if c % 2 else -1)) + Z * lifts)
        rows.append(row)
    deep = lambda r, c: 1.0 if heights[r] > 0.1 or c % 2 else 0.72
    cloth(body, "coat", rows, closed=True, both=True, tone=deep, skip=lambda r, c: torn(c) and heights[r] < -0.1)
    # Fur round the hem, but where it is torn, down the front, round the neck.
    hem = [k for k in range(7, sides + 5)]
    rows = []
    for lift, off in ((-0.02, 0.0), (-0.01, 0.055), (0.1, 0.06), (0.13, 0.0)):
        rows.append([around(turns[k % sides], -0.90, off + (0.014 if k % 2 else -0.006)) + Z * (lift + ragged[k % sides] * 0.6) for k in hem])
    cloth(body, "fur", rows)
    front = [-0.80 + 1.44 * k / 9 for k in range(10)]
    rows = []
    for k, z in enumerate(front):
        wide = 13.0 * 0.24 / coat(z)[1] * (1.0 + 0.12 * (-1) ** k)
        rows.append([around(-wide, z, 0.012), around(-wide * 0.55, z, 0.045), around(wide * 0.55, z, 0.045), around(wide, z, 0.012)])
    cloth(body, "fur", rows)
    for z in (0.52, 0.38, 0.05, -0.1, -0.25):
        at = around(0, z, 0.045)
        body.disc("brass", at, at - Y * 0.018, 0.02, follows(at), sides=8)
    chest = {"Spine2": 1.0}
    collar = []
    for z, wide, back in ((0.585, 0.13, 0.03), (0.60, 0.195, 0.03), (0.66, 0.215, 0.035), (0.715, 0.19, 0.045), (0.73, 0.12, 0.045)):
        collar.append([Vector((math.sin(t) * wide * (1.04 if k % 2 else 0.95), back - math.cos(t) * wide * 0.86, z + 0.02 * math.cos(t)))
                       for k, t in enumerate(2 * math.pi * n / 14 for n in range(14))])
    cloth(body, "fur", collar, weights=lambda _: chest, closed=True)
    # A sash of silver cloth, its knot, its two ends.
    rows = [[around(turn, z, off) for turn in turns] for z, off in ((0.115, 0.0), (0.12, 0.022), (0.20, 0.024), (0.205, 0.0))]
    cloth(body, "silver", rows, closed=True)
    knot = around(-22, 0.16, 0.035)
    body.block("silver", knot, (0.075, 0.05, 0.08), follows(knot), turn=Matrix.Rotation(-0.4, 3, "Z"))
    for x, length in ((-0.02, 0.42), (0.035, 0.34)):
        rows = []
        for t in (0.0, 0.35, 0.7, 1.0):
            at = around(-22 + 40 * x, 0.15 - length * t, 0.05)
            rows.append([at + X * x + X * (-0.03 - 0.008 * t), at + X * x + X * (0.03 + 0.008 * t)])
        cloth(body, "silver", rows, both=True)
    # Embroidered on the skirts: stars, a line of them low, a few higher.
    for k, turn in enumerate(range(30, 351, 40)):
        for z, size in ((-0.62 + 0.05 * (k % 2), 0.055), (-0.30 - 0.06 * (k % 2), 0.036)):
            if 50 < turn < 128 or abs(turn - 360) < 20:
                continue
            at = around(turn, z, 0.028)
            out = Vector((math.sin(math.radians(turn)), -math.cos(math.radians(turn)), 0.12)).normalized()
            star(body, "silver", at, out, size, 0.006, 4, follows(at), inner=0.3)


def head(body):
    """A porcelain mask over the works, the left half of its brow gone; cotton wool; a hat of fur and velvet."""
    middle = Vector((0, -0.03, 0))
    # Behind the mask, the works.
    body.hull("dark", [(middle + Z * z, w, d, ON_HEAD) for z, w, d in ((0.72, 0.05, 0.06), (0.78, 0.082, 0.092), (0.88, 0.09, 0.098), (0.97, 0.08, 0.09))], sides=10, square=2.2)
    body.tube("steel", [(Vector((0, 0.035, 0.60)), 0.045, 0.045, {"Spine2": 1.0}), (Vector((0, 0.02, 0.70)), 0.04, 0.04, {"Neck": 1.0}), (Vector((0, -0.01, 0.76)), 0.045, 0.045, ON_HEAD)], X, sides=8, caps=(False, False))
    # The mask, by rows from the jaw up: how wide, how far forward.
    shape = [(0.735, 0.060, 0.088), (0.765, 0.084, 0.112), (0.80, 0.098, 0.124), (0.84, 0.105, 0.128), (0.875, 0.106, 0.124), (0.91, 0.104, 0.124), (0.95, 0.10, 0.12), (0.985, 0.095, 0.11)]
    columns = 16
    rows = []
    for z, wide, deep in shape:
        rows.append([middle + Vector((math.sin(t) * wide, -math.cos(t) * deep, z)) for t in (math.radians(-104 + 208 * c / (columns - 1)) for c in range(columns))])
    # Eye sockets, pressed in.
    for r, c, depth in ((4, 5, 0.022), (4, 4, 0.02), (4, 10, 0.02), (4, 11, 0.02), (3, 5, 0.006), (3, 4, 0.006)):
        rows[r][c] = rows[r][c] + Y * depth
    broken = {(r, c) for r, lo, hi in ((2, 9, 10), (3, 8, 12), (4, 8, 13), (5, 9, 14), (6, 10, 14)) for c in range(lo, hi + 1)}
    stained = lambda r, c: 0.62 if any((r + a, c + b) in broken for a in (-1, 0) for b in (-1, 0)) else 1.0
    cloth(body, "porcelain", rows, weights=lambda _: ON_HEAD, both=True, tone=stained, skip=lambda r, c: (r, c) in broken)
    # What is left of his good humour: a nose, a cheek and a half.
    nose = middle + Vector((0, -0.128, 0.835))
    body.hull("porcelain", [(nose + Z * z, r, r * 1.2, ON_HEAD) for z, r in ((-0.022, 0.006), (-0.014, 0.017), (0.0, 0.019), (0.05, 0.007))], sides=6, square=2.0)
    for s, size in ((-1, 0.02), (1, 0.013)):
        at = middle + Vector((0.068 * s, -0.103, 0.812 - 0.006 * (s > 0)))
        out = Vector((0.55 * s, -0.83, 0)).normalized()
        body.disc("blush", at, at + out * 0.006, size, ON_HEAD, sides=9)
    # An eye of glass, under its lid; a lamp where the other was, in its ring, the gears that moved it.
    eye = middle + Vector((-0.043, -0.108, 0.873))
    body.disc("eye", eye, eye - Y * 0.012 - X * 0.002, 0.0175, ON_HEAD, sides=8, bevel=0.005)
    body.disc("dark", eye + Y * 0.004, eye - Y * 0.006, 0.0225, ON_HEAD, sides=8)
    lamp = middle + Vector((0.046, -0.082, 0.876))
    out = Vector((0.18, -0.98, 0.0)).normalized()
    body.disc("brass", lamp, lamp + out * 0.035, 0.034, ON_HEAD, sides=12, bevel=0.005)
    body.disc("eye", lamp + out * 0.03, lamp + out * 0.044, 0.024, ON_HEAD, sides=10, bevel=0.007)
    for x, z, r, zone in ((0.078, 0.925, 0.026, "brass"), (0.03, 0.935, 0.02, "steel"), (0.09, 0.84, 0.017, "steel")):
        at = middle + Vector((x, -0.076 + 0.25 * max(x - 0.05, 0), z))
        body.disc(zone, at, at - Y * 0.012, r, ON_HEAD, sides=9)
        body.disc("dark", at - Y * 0.008, at - Y * 0.0135, r * 0.4, ON_HEAD, sides=6)
    # His mouth, hinged as a nutcracker's: teeth over the dark.
    maw = middle + Vector((0, -0.121, 0.772))
    body.block("dark", maw, (0.075, 0.02, 0.03), ON_HEAD, bevel=0.0)
    for k in range(5):
        body.block("porcelain", maw + Vector((-0.028 + 0.014 * k, -0.008, 0.009)), (0.0115, 0.012, 0.016), ON_HEAD, bevel=0.0, tone=0.8)
    # Cotton wool: brows, a moustache, the beard down to his belly, hair under the hat.
    rng = random.Random(7)
    for s in (-1, 1):
        a = middle + Vector((0.016 * s, -0.128, 0.918))
        lock(body, "beard", [a, a + Vector((0.03 * s, 0.0, 0.004)), a + Vector((0.064 * s, 0.022, -0.02))], 0.016, ON_HEAD, sides=5)
        a = middle + Vector((0.012 * s, -0.135, 0.803))
        lock(body, "beard", [a, a + Vector((0.04 * s, -0.012, -0.012)), a + Vector((0.085 * s, 0.012, -0.034)), a + Vector((0.122 * s, 0.045, -0.02))], 0.025, ON_HEAD)
    half = {"Head": 0.55, "Spine2": 0.45}
    low = {"Head": 0.2, "Spine2": 0.8}
    body.tube("beard", [(Vector((0, -0.11, 0.775)), 0.082, 0.05, ON_HEAD), (Vector((0, -0.14, 0.71)), 0.10, 0.05, ON_HEAD), (Vector((0, -0.17, 0.60)), 0.095, 0.05, half),
                        (Vector((0, -0.205, 0.46)), 0.06, 0.035, low), (Vector((0, -0.225, 0.36)), 0.012, 0.01, low)], X, sides=8, caps=(True, True))
    for k in range(11):
        x = -0.11 + 0.022 * k
        top = Vector((x, -0.135 - 0.065 * (1 - (x / 0.125) ** 2), 0.765 - 0.02 * (k % 2) - 0.25 * abs(x)))
        long = 0.2 + 0.28 * (1 - abs(x) / 0.12) + rng.uniform(-0.03, 0.06)
        sway = rng.uniform(-0.02, 0.02)
        points = [top, top + Vector((sway, -0.04, -long * 0.35)), top + Vector((-sway - x * 0.12, -0.062, -long * 0.72)), top + Vector((sway - x * 0.3, -0.045, -long))]
        n = len(points) - 1
        rings = []
        for j, at in enumerate(points):
            r = 0.034 * (0.7, 1.15, 0.85, 0.12)[j]
            t = j / n
            rings.append((at, r, r * 0.8, {"Head": 1.0 - 0.75 * t, "Spine2": 0.75 * t}))
        body.tube("beard", rings, X, sides=4, caps=(True, True))
    for k in range(7):
        t = math.radians(100 + 26.6 * k)
        out = Vector((math.sin(t), -math.cos(t), 0))
        top = middle + Vector((out.x * 0.094, out.y * 0.10, 0.94))
        lock(body, "beard", [top, top + out * 0.028 - Z * 0.08, top + out * 0.04 - Z * 0.17, top + out * 0.028 - Z * (0.215 + 0.02 * (k % 2))], 0.042, ON_HEAD, sides=4)
    # The hat: a roll of fur, a velvet crown in four seams, a star on its front.
    brim = []
    for z, wide in ((0.925, 0.10), (0.932, 0.135), (0.975, 0.15), (1.02, 0.138), (1.035, 0.10)):
        brim.append([middle + Vector((math.sin(t) * wide * (1.05 if k % 2 else 0.96), -math.cos(t) * wide * 1.02, z)) for k, t in enumerate(2 * math.pi * n / 14 for n in range(14))])
    cloth(body, "fur", brim, weights=lambda _: ON_HEAD, closed=True)
    body.hull("coat", [(middle + Vector((x, 0, z)), w, w, ON_HEAD) for x, z, w in ((0, 1.01, 0.118), (0, 1.08, 0.124), (0.004, 1.15, 0.098), (0.008, 1.19, 0.05), (0.01, 1.2, 0.02))], sides=12, square=2.4)
    for k in range(4):
        t = math.pi / 4 + k * math.pi / 2
        out = Vector((math.sin(t), -math.cos(t), 0))
        body.tube("silver", [(middle + out * r + Z * z, 0.006, 0.005, ON_HEAD) for r, z in ((0.124, 1.03), (0.13, 1.08), (0.103, 1.152), (0.03, 1.2))], Z.cross(out), sides=4, caps=(False, False))
    star(body, "silver", middle + Vector((0, -0.158, 0.985)), -Y, 0.05, 0.012, 8, ON_HEAD, inner=0.35)


def arm(body, s, side, at):
    """A wide sleeve down to its cuff of fur, a mitten; the right sleeve is worn through at the elbow."""
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    upper, lower, hand = ({side + bone: 1.0} for bone in ("Arm", "ForeArm", "Hand"))
    p, q = lambda t: shoulder.lerp(elbow, t), lambda t: elbow.lerp(wrist, t)
    body.tube("coat", [
        (shoulder - X * 0.09 * s + Z * 0.012, 0.075, 0.09, {"Spine2": 1.0}),
        (shoulder - X * 0.01 * s + Z * 0.006, 0.098, 0.102, {side + "Shoulder": 0.5, side + "Arm": 0.5}),
        (p(0.3), 0.09, 0.09, upper), (p(0.68 if s < 0 else 0.8), 0.082, 0.084, upper), (p(0.9 if s < 0 else 1.03), 0.08, 0.082, {side + "Arm": 0.5, side + "ForeArm": 0.5}),
    ], Y, sides=10, both=True, caps=(False, False), ragged=(0.0, 0.03, -0.01) if s < 0 else (0.0,))
    if s < 0:
        # The forearm's rods, bare for a hand's breadth.
        for y, z in ((0.03, 0.02), (-0.03, 0.02), (0.0, -0.03)):
            body.disc("steel", p(0.72) + Y * y + Z * z, q(0.55) + Y * y + Z * z, 0.012, lower, sides=5)
        body.disc("brass", elbow - Y * 0.05, elbow + Y * 0.05, 0.045, lower, sides=9, bevel=0.008)
        start = 0.3
    else:
        start = -0.06
    body.tube("coat", [(q(start), 0.08, 0.08, lower), (q(0.45), 0.088, 0.088, lower), (q(0.84), 0.1, 0.104, lower)], Y, sides=10, both=True, ragged=(0.0,))
    cuff = [(q(0.76), 0.1), (q(0.78), 0.125), (q(0.88), 0.134), (q(0.98), 0.122), (q(1.0), 0.07)]
    body.tube("fur", [(c, r, r * (1.0 + 0.04 * (k % 2)), lower) for k, (c, r) in enumerate(cuff)], Y, sides=12, caps=(True, True))
    out = X * s
    palm = wrist + out * 0.06
    if s < 0:
        # Closed on his staff.
        body.tube("felt", [(wrist - out * 0.01, 0.05, 0.05, hand), (palm, 0.068, 0.06, hand), (palm + out * 0.075, 0.07, 0.062, hand), (palm + out * 0.11, 0.045, 0.04, hand)], Y, sides=8, caps=(True, True))
        thumb = palm + Vector((-0.03, -0.055, -0.045))
        body.tube("felt", [(palm + Y * -0.04 - Z * 0.01, 0.03, 0.03, hand), (thumb, 0.032, 0.03, hand), (thumb + X * -0.05 + Z * -0.012, 0.022, 0.022, hand)], Y, sides=6, caps=(True, True))
    else:
        fingers = {side + "Hand": 0.5, side + "HandIndex1": 0.5}
        body.tube("felt", [(wrist - out * 0.01, 0.05, 0.045, hand), (palm, 0.066, 0.042, hand), (palm + out * 0.08, 0.07, 0.04, fingers), (palm + out * 0.15 - Z * 0.03, 0.055, 0.034, fingers), (palm + out * 0.185 - Z * 0.055, 0.03, 0.022, fingers)], Y, sides=8, caps=(True, True))
        body.tube("felt", [(palm - Y * 0.035, 0.028, 0.028, hand), (palm + Vector((0.055, -0.085, -0.02)), 0.03, 0.027, hand), (palm + Vector((0.09, -0.1, -0.03)), 0.016, 0.016, hand)], Z, sides=6, caps=(True, True))


def leg(body, s, side, at):
    """Under the coat, a machine's leg; at its foot, a felt boot."""
    hip, knee, ankle, ball = at(side + "UpLeg"), at(side + "Leg"), at(side + "Foot"), at(side + "ToeBase")
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    p, q = lambda t: hip.lerp(knee, t), lambda t: knee.lerp(ankle, t)
    if s > 0:
        # Bare where the coat is torn: a column, its rams, a cable.
        body.tube("steel", [(p(0.02), 0.05, 0.055, thigh), (p(0.2), 0.058, 0.062, thigh), (p(0.55), 0.05, 0.055, thigh), (p(0.6), 0.034, 0.036, thigh), (p(0.95), 0.032, 0.034, thigh)], X, sides=8)
        for y, zone, r in ((-0.062, "brass", 0.014), (0.062, "steel", 0.012)):
            body.disc(zone, p(0.25) + Y * y, p(0.62) + Y * y * 0.9, r * 1.6, thigh, sides=6)
            body.disc("steel", p(0.6) + Y * y * 0.9, p(0.98) + Y * y * 0.6, r, thigh, sides=5)
        body.disc("dark", hip - X * 0.05, hip + X * 0.06, 0.066, thigh, sides=9)
        body.tube("blush", [(p(0.1) + Vector((0.055, 0.02, 0)), 0.01, 0.01, thigh), (p(0.5) + Vector((0.072, 0.035, 0)), 0.01, 0.01, thigh), (p(0.95) + Vector((0.05, 0.03, 0)), 0.01, 0.01, thigh)], Y, sides=4)
    else:
        body.tube("dark", [(p(0.3), 0.06, 0.065, thigh), (p(1.0), 0.05, 0.055, thigh)], X, sides=6)
    body.disc("brass" if s > 0 else "dark", knee - X * 0.056, knee + X * 0.056, 0.05, shin, sides=9, bevel=0.008)
    body.tube("steel" if s > 0 else "dark", [(q(0.05), 0.036, 0.04, shin), (q(0.45), 0.04, 0.044, shin)], X, sides=7)
    # The boot: a tube of felt rolled at its top, a round toe, a rubber sole.
    body.tube("felt", [(q(0.36), 0.075, 0.08, shin), (q(0.38), 0.09, 0.096, shin), (q(0.47), 0.09, 0.096, shin), (q(0.5), 0.076, 0.082, shin), (q(0.98), 0.07, 0.078, {side + "Leg": 0.5, side + "Foot": 0.5})], X, sides=10, caps=(True, False))
    sole = at("LeftToeBase").z
    ahead = Vector((ball.x - ankle.x, ball.y - ankle.y, 0)).normalized()
    heel = Vector((ankle.x, ankle.y, sole))
    across = ahead.cross(Z)
    body.tube("felt", [(heel - ahead * 0.075 + Z * 0.055, 0.045, 0.05, foot), (heel - ahead * 0.02 + Z * 0.075, 0.074, 0.078, foot), (heel + ahead * 0.1 + Z * 0.062, 0.076, 0.062, foot), (heel + ahead * 0.19 + Z * 0.05, 0.076, 0.05, toes), (heel + ahead * 0.245 + Z * 0.04, 0.05, 0.034, toes)], across, sides=10, caps=(True, True))
    turn = Matrix.Rotation(math.atan2(ahead.x, -ahead.y), 3, "Z")
    body.block("dark", heel + ahead * 0.08 + Z * 0.004, (0.15, 0.34, 0.026), foot, turn=turn, bevel=0.006)


def sack(body):
    """Over his left shoulder, tied: what it holds has worn it to its own shapes, and shows out of a tear."""
    chest = {"Spine2": 1.0}
    rows = []
    sides = 14
    rng = random.Random(4)
    bumps = [[rng.uniform(0.9, 1.12) for _ in range(sides)] for _ in range(8)]
    for r, (x, y, z, w, d) in enumerate(((0.03, 0.30, 0.0, 0.03, 0.03), (0.02, 0.31, 0.02, 0.17, 0.115), (0.01, 0.335, 0.13, 0.235, 0.155), (0.02, 0.33, 0.28, 0.225, 0.15),
                                         (0.05, 0.29, 0.42, 0.175, 0.12), (0.085, 0.22, 0.555, 0.105, 0.08), (0.115, 0.13, 0.645, 0.05, 0.045), (0.125, 0.06, 0.70, 0.045, 0.04))):
        rows.append([Vector((x + math.sin(t) * w * bumps[r][k], y - math.cos(t) * d * bumps[r][k], z)) for k, t in enumerate(2 * math.pi * n / sides for n in range(sides))])
    hole = lambda r, c: r in (3, 4) and c in (4, 5)
    cloth(body, "sack", rows, weights=lambda p: {"Spine1": 0.5, "Spine2": 0.5} if p.z < 0.15 else chest, closed=True, both=True, tone=lambda r, c: 0.8 if (r + c) % 3 == 0 else 1.0, skip=hole)
    # Its mouth, gathered over the shoulder, and its rope.
    mouth = Vector((0.13, 0.0, 0.725))
    body.tube("sack", [(Vector((0.125, 0.06, 0.70)), 0.045, 0.04, chest), (mouth, 0.036, 0.034, chest), (mouth + Vector((0.005, -0.06, -0.01)), 0.07, 0.05, chest)], X, sides=8, both=True, ragged=(0.0, 0.025, -0.01))
    body.disc("rope", Vector((0.128, 0.03, 0.713)), Vector((0.13, -0.005, 0.722)), 0.046, chest, sides=9, bevel=0.008)
    body.tube("rope", [(Vector((0.15, 0.0, 0.70)), 0.011, 0.011, chest), (Vector((0.19, -0.06, 0.60)), 0.011, 0.011, chest), (Vector((0.18, -0.11, 0.46)), 0.011, 0.011, chest), (Vector((0.17, -0.12, 0.40)), 0.016, 0.016, chest)], X, sides=5, caps=(True, True))
    # Out of the tear: a doll's arm, a machine's, the corner of a present.
    a = Vector((0.18, 0.30, 0.42))
    body.tube("porcelain", [(a, 0.024, 0.024, chest), (a + Vector((0.075, -0.01, 0.05)), 0.026, 0.026, chest), (a + Vector((0.13, -0.02, 0.10)), 0.017, 0.017, chest), (a + Vector((0.15, -0.025, 0.125)), 0.024, 0.014, chest), (a + Vector((0.17, -0.03, 0.155)), 0.012, 0.009, chest)], Y, sides=6, caps=(True, True))
    b = Vector((0.18, 0.35, 0.36))
    body.disc("steel", b, b + Vector((0.12, 0.05, 0.0)), 0.02, chest, sides=6)
    for k in (-1, 0, 1):
        body.spike("steel", [b + Vector((0.12, 0.05, 0.01 * k)), b + Vector((0.16, 0.065, 0.028 * k)), b + Vector((0.185, 0.06, 0.03 * k - 0.02))], 0.01, chest)
    body.block("blush", Vector((0.17, 0.27, 0.33)), (0.12, 0.10, 0.09), chest, turn=Matrix.Rotation(0.5, 3, "Z") @ Matrix.Rotation(0.4, 3, "X"), bevel=0.004)


def staff(body, at):
    """In his right hand, along its thumb: a twisted pole shod with iron, silver bands, and on its head a star, which
    is the lamp he sees by, hung with ice."""
    hand = {"RightHand": 1.0}
    through = at("RightHand") + Vector((-0.095, 0.0, -0.028))
    foot, top = through + Y * 1.25, through - Y * 0.78
    point = lambda t: foot.lerp(top, t)
    rows = []
    for k in range(11):
        t = k / 10
        swell = 0.021 + 0.004 * math.sin(k * 2.4)
        rows.append([point(t) + X * math.cos(a) * swell + Z * math.sin(a) * swell for a in (2 * math.pi * n / 5 + t * 7.0 for n in range(5))])
    body.surface("staff", rows, [hand] * len(rows), closed=True)
    body.tube("steel", [(point(0.035), 0.028, 0.028, hand), (point(0.02), 0.028, 0.028, hand), (point(-0.03), 0.004, 0.004, hand)], X, sides=6, caps=(True, True))
    for t in (0.3, 0.52, 0.72, 0.86, 0.96):
        body.disc("silver", point(t) + Y * 0.016, point(t) - Y * 0.016, 0.031, hand, sides=7)
    # Its head: a socket, a ring, the star across it, flat as his palm is.
    middle = top - Y * 0.14
    body.disc("silver", top + Y * 0.03, top - Y * 0.03, 0.04, hand, sides=9, bevel=0.01)
    ring = [middle + X * math.cos(t) * 0.135 + Y * math.sin(t) * 0.135 for t in (2 * math.pi * n / 16 for n in range(16))]
    for a, b in zip(ring, ring[1:] + ring[:1]):
        body.tube("silver", [(a, 0.011, 0.011, hand), (b, 0.011, 0.011, hand)], Z, sides=4, caps=(False, False))
    # Seen from ahead of him and from behind: he holds it with his palm inwards.
    for facing, turned in ((Z, 0.0), (X, 0.0)):
        up = -Y
        across = up.cross(facing)
        rim = []
        for k in range(16):
            t = math.pi * k / 8
            r = 0.128 if k % 4 == 0 else (0.1 if k % 2 == 0 else 0.04)
            rim.append(middle + up * math.cos(t) * r + across * math.sin(t) * r)
        body.surface("star", [rim, [middle + facing * 0.034]], [hand] * 2, closed=True)
        body.surface("star", [rim[::-1], [middle - facing * 0.034]], [hand] * 2, closed=True)
    # Ice, hanging from it when he holds it up.
    rng = random.Random(3)
    for k in range(7):
        t = math.pi * (0.12 + 0.76 * k / 6)
        root = middle + X * math.cos(t) * 0.135 + Y * math.sin(t) * 0.135
        long = rng.uniform(0.06, 0.16)
        body.spike("silver", [root, root + Y * long * 0.5, root + Y * long], 0.012, hand)


def main():
    armature, unit, at = open_armature()
    body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
    dress(body)
    head(body)
    for s, side in ((1, "Left"), (-1, "Right")):
        arm(body, s, side, at)
        leg(body, s, side, at)
    sack(body)
    staff(body, at)
    bake_shade(body)
    export(body, armature, "frost", angle=50, metres=0.5)


main()
