"""Builds the Listener on the character's skeleton: crates/client/assets/models/characters/listener.glb.

The Listener is what haunts the frozen mountain town and hunts by ear: the machine that called the trains
in its station, hunched, its arms too long, blind, its two loudspeaker horns turned to listening. Its chest
is the cone it spoke through, burst; its back is split by a row of insulators, between two plates of its
casing; its cables hang round it like a coat's skirts. It keeps the character's armature, bone for bone, as
the robot does (`robot.py`), so the character's clips, the arms' poses and the ragdoll work on it unchanged.
What makes it another creature is all in the mesh: the hunch is a hump behind the neck, and the arms'
length is in the hands, past the bones, so that wrists still bend where they should.

Its materials are zones the game colours (`outfits::listener`): `shell` its blackened casing, `rust`, `steel`
(hoops, rods, claws, the reeds of its mouth), `ceramic` the insulators, `horn` its horns, `wire` the cables,
`dark` what is hollow or rubber, and `lamp`, the one light it has left, deep in its chest. The vertex
colours are the shade its own body casts on it, which the game's material multiplies the light by. The game
draws only the front of a face: what is seen from both sides (plates, horns) is built twice.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/listener.py
"""

import math
import sys
from pathlib import Path

from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import X, Y, Z, Body, bake_shade, corrode, export, open_armature  # noqa: E402

ZONES = ["shell", "rust", "steel", "ceramic", "horn", "wire", "dark", "lamp"]

# The trunk, from the hips up to the hump: height, how far back its middle is, half its width and
# half its depth (for a body two units tall, as all the sizes here). The waist is starved, the
# chest deep, and it leans back into the hump the neck comes out in front of.
TRUNK = [
    (0.06, 0.02, 0.125, 0.09),
    (0.22, 0.04, 0.075, 0.055),
    (0.32, 0.05, 0.085, 0.07),
    (0.43, 0.06, 0.14, 0.125),
    (0.55, 0.09, 0.17, 0.155),
    (0.67, 0.13, 0.155, 0.15),
    (0.76, 0.15, 0.105, 0.11),
    (0.81, 0.15, 0.04, 0.05),
]
# The bones the trunk follows, by height: a point between two follows both.
SPINE = [(0.145, "Hips"), (0.249, "Spine"), (0.37, "Spine1"), (0.509, "Spine2")]


def trunk(z):
    """The trunk's section at the height `z`: how far back it is, half its width, half its depth."""
    z = min(max(z, TRUNK[0][0]), TRUNK[-1][0])
    for low, high in zip(TRUNK, TRUNK[1:]):
        if z <= high[0]:
            t = (z - low[0]) / (high[0] - low[0])
            return [a + (b - a) * t for a, b in zip(low[1:], high[1:])]


def around(turn, z, off=0.0):
    """The point of the trunk's surface `turn` degrees from its front, `off` out of it."""
    back, width, depth = trunk(z)
    t = math.radians(turn)
    return Vector((math.sin(t) * (width + off), back - math.cos(t) * (depth + off), z))


def spine_weights(z):
    """What a point of the trunk at the height `z` follows."""
    if z <= SPINE[0][0]:
        return {"Hips": 1.0}
    for (low, below), (high, above) in zip(SPINE, SPINE[1:]):
        if z <= high:
            t = (z - low) / (high - low)
            return {below: 1.0 - t, above: t}
    return {"Spine2": 1.0}


def cable(body, zone, points, radius):
    """A cable through `points`: (where, the bones it follows)."""
    body.tube(zone, [(at, radius, radius, follows) for at, follows in points], (X + Y * 0.3 + Z * 0.2).normalized(), sides=4)


def torso(body):
    """The barrel of its chest, the burst cone in it, the hoops round it, the column it stands on, and the
    insulators that come out of its back."""
    hips, chest = {"Hips": 1.0}, {"Spine2": 1.0}
    rings = [(Vector((0, trunk(z)[0], z)), *trunk(z)[1:], spine_weights(z)) for z in (0.39, 0.43, 0.55, 0.67, 0.76, 0.81)]
    body.tube("shell", rings, X, sides=10, caps=(True, True))
    body.tube("rust", [(Vector((0, 0.02, -0.01)), 0.07, 0.06, hips), (Vector((0, 0.025, 0.06)), 0.135, 0.1, hips),
                       (Vector((0, 0.03, 0.13)), 0.125, 0.095, hips), (Vector((0, 0.035, 0.17)), 0.07, 0.06, hips)], X, sides=8, caps=(True, True))
    # The waist: a column, a ram on each side of it, cables.
    body.tube("dark", [(Vector((0, 0.045, z)), 0.03, 0.03, spine_weights(z)) for z in (0.15, 0.22, 0.29, 0.36, 0.42)], X, caps=(False, False))
    for k in range(5):
        z = 0.18 + 0.044 * k
        body.disc("steel", Vector((0, 0.045, z)), Vector((0, 0.047, z + 0.022)), 0.056 - 0.006 * (k % 2), spine_weights(z), sides=6)
    for s in (1, -1):
        for x, y, zone in ((0.075, 0.0, "wire"), (0.05, 0.085, "dark"), (0.04, -0.02, "dark")):
            cable(body, zone, [(Vector((x * s, y, 0.13)), hips), (Vector((x * 1.35 * s, y - 0.01, 0.22)), spine_weights(0.22)),
                               (Vector((x * 1.2 * s, y, 0.33)), spine_weights(0.33)), (Vector((x * s, y, 0.44)), spine_weights(0.44))], 0.013)
    # The cone it spoke through: a rim, what is left of its paper round a hole, a light that never went out.
    at, out = Vector((0, 0.09 - 0.15, 0.565)), Vector((0, -1.0, 0.14)).normalized()
    up = (Z - out * Z.dot(out)).normalized()
    circle = lambda along, radius, torn=(0.0,): [
        at + out * along + (X * math.sin(t) + up * math.cos(t)) * (radius + torn[n % len(torn)])
        for n, t in enumerate(2 * math.pi * n / 12 for n in range(12))]
    rows = [circle(-0.01, 0.122), circle(0.026, 0.12), circle(0.026, 0.102), circle(0.012, 0.1), circle(-0.012, 0.055, (0.0, 0.024, -0.012, 0.03, 0.01))]
    body.surface("steel", rows[:3], [chest] * 3, closed=True)
    body.surface("ceramic", rows[2:], [chest] * 3, closed=True, tones=[(0.5,), (0.55,), (0.2, 0.3)])
    body.surface("dark", [circle(0.006, 0.1), [at + out * 0.004]], [chest] * 2, closed=True)
    body.disc("lamp", at + out * 0.004 + X * 0.018, at + out * 0.012 + X * 0.018, 0.011, chest, sides=6)
    for t, reach in ((0.5, 0.09), (2.4, 0.13)):
        way = X * math.sin(t) + up * math.cos(t)
        cable(body, "wire", [(at + out * 0.004 + way * 0.03, chest), (at + out * 0.05 + way * 0.05, chest),
                             (at + out * 0.045 + way * 0.06 - Z * reach, chest)], 0.008)
    # Hoops round the barrel, which end at the cone; one has sprung.
    for z, start in ((0.70, 24), (0.64, 50), (0.5, 50), (0.435, 22)):
        for s in (1, -1):
            turns = (150, 112, 80, start)
            rings = [(around(s * turn, z, 0.004), 0.012, 0.012, spine_weights(z)) for turn in turns]
            if (z, s) == (0.5, 1):
                rings[-1] = (around(48, z - 0.04, 0.06), 0.01, 0.01, spine_weights(z))
            body.tube("steel", rings, Z, sides=4, caps=(False, False))
    # The insulators, each three skirts of porcelain on its pin.
    knobs = ((0.785, 0.10), (0.725, 0.13), (0.65, 0.13), (0.57, 0.12), (0.49, 0.10), (0.42, 0.09))
    for k, (z, size) in enumerate(knobs):
        root, way, follows = around(180, z, -0.02), Vector((0, 0.8, 0.4)).normalized(), spine_weights(z)
        body.disc("steel", root, root + way * size * 1.05, 0.011, follows, sides=4)
        for n, wide in ((0.35, 0.4), (0.6, 0.34), (0.85, 0.26)):
            if (k, n) == (3, 0.85):
                continue  # broken off
            foot = root + way * size * n
            body.tube("ceramic", [(foot, size * wide, size * wide, follows), (foot + way * size * 0.16, size * wide * 0.45, size * wide * 0.45, follows)],
                      X, sides=6, caps=(True, True))


def head(body):
    """The neck, thrust forward from the hump, and a casing with no face but the reeds it hums with."""
    on, chest, both = {"Head": 1.0}, {"Spine2": 1.0}, {"Spine2": 0.4, "Neck": 0.6}
    body.tube("dark", [(Vector((0, 0.10, 0.69)), 0.06, 0.06, chest), (Vector((0, 0.0, 0.72)), 0.038, 0.042, both),
                       (Vector((0, -0.11, 0.77)), 0.045, 0.045, on)], X, caps=(False, False))
    for a, b, r, follows in (((0.06, 0.70), (0.035, 0.708), 0.07, chest), ((0.01, 0.717), (-0.012, 0.725), 0.06, both), ((-0.04, 0.737), (-0.06, 0.745), 0.056, {"Neck": 0.5, "Head": 0.5})):
        body.disc("steel", Vector((0, *a)), Vector((0, *b)), r, follows, sides=7)
    for s, zone in ((1, "wire"), (-1, "dark")):
        cable(body, zone, [(Vector((0.075 * s, 0.05, 0.73)), chest), (Vector((0.09 * s, -0.02, 0.73)), both), (Vector((0.07 * s, -0.09, 0.8)), on)], 0.012)
    # From the crown down to the mouth: a blank plate where a face would be, flat and upright, riveted on.
    body.tube("shell", [
        (Vector((0, -0.07, 0.975)), 0.045, 0.05, on), (Vector((0, -0.10, 0.925)), 0.092, 0.115, on),
        (Vector((0, -0.13, 0.84)), 0.106, 0.135, on), (Vector((0, -0.17, 0.75)), 0.082, 0.105, on),
        (Vector((0, -0.20, 0.68)), 0.058, 0.074, on),
    ], X, sides=10, caps=(True, True))
    # The seam over its crown and down its face, its bolts.
    seam = ((-0.02, 0.985), (-0.09, 0.982), (-0.16, 0.962), (-0.222, 0.915), (-0.27, 0.84), (-0.28, 0.75), (-0.278, 0.69))
    body.tube("steel", [(Vector((0, y, z)), 0.012, 0.01, on) for y, z in seam], X, sides=4, caps=(True, True))
    for s in (1, -1):
        for x, y, z in ((0.05, -0.198, 0.915), (0.062, -0.25, 0.83), (0.05, -0.265, 0.74)):
            body.block("steel", Vector((x * s, y, z)), (0.017, 0.017, 0.017), on, bevel=0.0, turn=Matrix.Rotation(0.4 * s, 3, "Z"))
    maw = Vector((0, -0.205, 0.65))
    body.tube("dark", [(maw + Z * 0.05, 0.048, 0.062, on), (maw - Z * 0.05, 0.040, 0.050, on), (maw + Vector((0, 0.008, -0.075)), 0.028, 0.034, on)],
              X, sides=8, caps=(False, False))
    body.tube("rust", [(maw - Z * 0.05, 0.05, 0.063, on), (maw + Vector((0, 0.01, -0.085)), 0.036, 0.045, on)], X, sides=8, caps=(True, True))
    for s in (1, -1):
        body.disc("steel", Vector((0.085 * s, -0.13, 0.76)), maw + Vector((0.047 * s, -0.01, -0.06)), 0.009, on, sides=4)
    # Two combs of reeds, a music box's, uneven, too long, some gone.
    upper = (-0.05, -0.066, 0, -0.072, -0.044, -0.068, -0.03, -0.058, -0.05)
    lower = (0.03, 0.042, 0.028, 0, 0.046, 0.038, 0.024)
    for rise, lengths in ((0.036, upper), (-0.05, lower)):
        for k, length in enumerate(lengths):
            if length:
                t = math.radians(-84 + 168 * (k + 0.5) / len(lengths))
                root = maw + Vector((math.sin(t) * 0.050, -math.cos(t) * 0.064, rise))
                body.block("steel", root + Z * length / 2, (0.011, 0.006, abs(length)), on, bevel=0.0, turn=Matrix.Rotation(t, 3, "Z"))


def ear(body, s, axis, size, rim):
    """A horn out of the side `s` of its head, along `axis`: pleated like a gramophone's, its `rim`
    torn, wide enough to be what is seen first."""
    axis = Vector((axis[0] * s, *axis[1:])).normalized()
    up = (Z - axis * Z.dot(axis)).normalized()
    over = axis.cross(up)
    root = Vector((0.05 * s, -0.115, 0.85))
    # How far along the horn, how wide there, how deep its pleats.
    flare = [(0.0, 0.062, 0.0), (0.09, 0.056, 0.03), (0.17, 0.09, 0.08), (0.235, 0.15, 0.09), (0.265, 0.21, 0.06)]
    rows = []
    for k, (along, radius, pleat) in enumerate(flare):
        row = []
        for n in range(len(rim)):
            t = 2 * math.pi * n / len(rim)
            r = radius * size * (1.0 + (pleat if n % 2 == 0 else -pleat))
            if k == len(flare) - 1:
                r *= rim[n]
            # Taller than wide, its top drawn up as an animal's ear is.
            lift = 1.2 if math.cos(t) > 0 else 1.0
            row.append(root + axis * along * size + up * math.cos(t) * r * lift + over * math.sin(t) * r * 0.9)
        rows.append(row)
    on = {"Head": 1.0}
    # Its rusted neck, then the horn.
    body.surface("rust", rows[:3], [on] * 3, closed=True)
    body.surface("horn", rows[2:], [on] * 3, closed=True, tones=[(0.7, 0.5), (0.95, 0.7), (1.0, 0.85)])
    # Inside, folds run down into the dark, to a slit: a round hole in a pale disc would be an eye.
    slit = [
        root + axis * 0.10 * size + up * math.cos(t) * 0.062 * size + over * math.sin(t) * 0.014 * size
        for t in (2 * math.pi * n / len(rim) for n in range(len(rim)))
    ]
    body.surface("horn", [*rows[:1:-1], slit], [on] * 4, closed=True,
                 tones=[(1.0, 0.8), (0.9, 0.55), (0.55, 0.25), (0.12,)])
    body.surface("dark", [slit, [root + axis * 0.07 * size]], [on] * 2, closed=True)


def arm(body, s, side, at):
    """An arm of the character's length down to the wrist, then a hand as long as its forearm."""
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    socket, upper, lower, hand = ({side + bone: 1.0} for bone in ("Shoulder", "Arm", "ForeArm", "Hand"))
    p, q = lambda t: shoulder.lerp(elbow, t), lambda t: elbow.lerp(wrist, t)
    # The shoulder: a strut from the hump down to the arm.
    hump = Vector((0.05 * s, 0.13, 0.68))
    body.tube("rust", [(hump, 0.06, 0.07, {"Spine2": 1.0}), (shoulder.lerp(hump, 0.35) + Z * 0.01, 0.055, 0.055, {"Spine2": 0.5, side + "Shoulder": 0.5}),
                       (shoulder, 0.05, 0.05, socket)], Y, caps=(False, False))
    body.disc("dark", shoulder - Y * 0.06, shoulder + Y * 0.06, 0.056, socket, sides=7)
    # Tubes that slide into one another, a ram and a cable beside them.
    body.tube("shell", [(p(0.08), 0.044, 0.048, upper), (p(0.5), 0.046, 0.05, upper), (p(0.55), 0.034, 0.036, upper), (p(0.95), 0.032, 0.034, upper)], Y, sides=8)
    body.disc("steel", p(0.2) - Z * 0.052, p(0.95) - Z * 0.036, 0.012, upper, sides=4)
    cable(body, "wire", [(p(0.0) + Y * 0.07, socket), (p(0.45) + Vector((0, 0.09, -0.02)), upper), (p(0.92) + Y * 0.06, upper), (q(0.3) + Y * 0.04, lower)], 0.011)
    body.disc("dark", elbow - Y * 0.045, elbow + Y * 0.045, 0.05, lower, sides=7)
    body.disc("steel", elbow - Y * 0.056, elbow + Y * 0.056, 0.026, lower, sides=6)
    body.spike("steel", [elbow + Y * 0.04, elbow + Vector((0.02 * s, 0.12, 0.01))], 0.022, lower)
    body.tube("rust", [(q(0.06), 0.034, 0.034, lower), (q(0.2), 0.045, 0.042, lower), (q(0.6), 0.042, 0.038, lower), (q(0.64), 0.028, 0.026, lower), (q(0.98), 0.027, 0.025, lower)], Y, sides=8)
    body.disc("steel", q(0.25) - Z * 0.045, q(0.9) - Z * 0.03, 0.01, lower, sides=4)
    body.disc("dark", wrist - Y * 0.036, wrist + Y * 0.036, 0.034, hand, sides=8)
    # The hand: two long plates, four fingers and a thumb, half of each a claw, hooked towards the palm (down,
    # arms out). They blacken to their tips: pale, they would be lost against the snow.
    for y in (0.036, -0.036):
        body.tube("steel" if y > 0 else "rust", [(wrist + out * 0.02 + Y * y * 0.5, 0.022, 0.018, hand), (wrist + out * 0.2 + Y * y, 0.032, 0.016, hand)], Y, sides=6, caps=(True, True))
    burnt = [(0.6,), (0.25,), (0.12,)]
    fingers = {side + "Hand": 0.6, side + "HandIndex1": 0.4}
    for spread, length in ((-0.062, 0.93), (-0.021, 1.06), (0.022, 1.0), (0.062, 0.82)):
        root = wrist + Vector((0.185 * s, spread, 0.0))
        knuckle = root + Vector((0.13 * s, spread * 0.55, 0.012)) * length
        nail = knuckle + Vector((0.11 * s, spread * 0.25, -0.025)) * length
        tip = nail + Vector((0.12 * s, -spread * 0.1, -0.075)) * length
        body.disc("steel", root, knuckle, 0.0155, {side + "Hand": 0.8, side + "HandIndex1": 0.2}, sides=5)
        body.disc("dark", knuckle - Y * 0.019, knuckle + Y * 0.019, 0.021, fingers, sides=5)
        body.spike("steel", [knuckle, nail, tip], 0.02, fingers, tones=burnt)
    root = wrist + Vector((0.07 * s, -0.045, -0.005))
    knuckle = root + Vector((0.08 * s, -0.07, -0.02))
    body.disc("steel", root, knuckle, 0.015, hand, sides=5)
    nail, tip = knuckle + Vector((0.08 * s, -0.03, -0.03)), knuckle + Vector((0.15 * s, -0.01, -0.07))
    body.spike("steel", [knuckle, nail, tip], 0.02, hand, tones=burnt)


def leg(body, s, side, at, shod):
    """A thin leg with a big knee, ending in three claws, or in the one foot that kept its casing."""
    hip, knee, ankle, ball = at(side + "UpLeg"), at(side + "Leg"), at(side + "Foot"), at(side + "ToeBase")
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    p, q = lambda t: hip.lerp(knee, t), lambda t: knee.lerp(ankle, t)
    body.disc("dark", hip - X * 0.05, hip + X * 0.055, 0.062, thigh, sides=7)
    body.tube("shell", [(p(0.06), 0.052, 0.06, thigh), (p(0.3), 0.06, 0.068, thigh), (p(0.6), 0.054, 0.06, thigh),
                        (p(0.65), 0.036, 0.038, thigh), (p(0.97), 0.034, 0.036, thigh)], X, sides=8)
    body.disc("steel", p(0.35) + Y * 0.068, p(0.98) + Y * 0.045, 0.014, thigh, sides=5)
    body.disc("dark", knee - X * 0.05, knee + X * 0.05, 0.054, shin, sides=7)
    body.disc("steel", knee - X * 0.062, knee + X * 0.062, 0.03, shin, sides=6)
    body.spike("rust", [knee + Y * -0.03, knee + Vector((0, -0.095, 0.01))], 0.045, shin)
    body.tube("rust", [(q(0.08), 0.038, 0.044, shin), (q(0.3), 0.044, 0.054, shin), (q(0.55), 0.04, 0.048, shin),
                       (q(0.6), 0.028, 0.032, shin), (q(0.98), 0.026, 0.03, shin)], X, sides=8)
    body.disc("steel", q(0.2) + Y * 0.056, q(0.95) + Y * 0.036, 0.012, shin, sides=5)
    body.disc("dark", ankle - X * 0.042, ankle + X * 0.042, 0.042, foot, sides=8)
    sole = at("LeftToeBase").z
    ahead = Vector((ball.x - ankle.x, ball.y - ankle.y, 0)).normalized()
    heel = Vector((ankle.x, ankle.y, sole))
    if shod:
        face = Matrix.Rotation(math.atan2(ahead.x, -ahead.y), 3, "Z")
        body.block("shell", heel + ahead * 0.04 + Z * 0.07, (0.12, 0.2, 0.1), foot, turn=face, bevel=0.016, taper=0.72)
        body.block("rust", heel + ahead * 0.19 + Z * 0.05, (0.13, 0.13, 0.07), toes, turn=face, bevel=0.016, taper=0.8)
        body.block("dark", heel + ahead * 0.09 + Z * 0.012, (0.135, 0.32, 0.024), foot, turn=face, bevel=0.0)
        return
    body.tube("steel", [(ankle - Z * 0.01, 0.026, 0.034, foot), (heel + ahead * 0.02 + Z * 0.055, 0.028, 0.044, foot)], X, sides=6, caps=(False, False))
    body.tube("rust", [(heel - ahead * 0.055 + Z * 0.035, 0.026, 0.03, foot), (heel + ahead * 0.005 + Z * 0.05, 0.036, 0.044, foot),
                       (heel + ahead * 0.13 + Z * 0.032, 0.048, 0.028, foot), (heel + ahead * 0.2 + Z * 0.022, 0.055, 0.022, toes)],
              ahead.cross(Z), sides=6, caps=(True, True))
    for spread in (-0.04, 0.0, 0.04):
        root = heel + ahead * 0.18 + ahead.cross(Z) * spread + Z * 0.022
        body.spike("steel", [root, root + ahead * 0.09 + ahead.cross(Z) * spread * 0.5 + Z * 0.012, root + ahead * 0.16 + ahead.cross(Z) * spread * 0.6 - Z * 0.02], 0.022, toes)


def casing(body, at):
    """What is left of its casing: two plates of its back, which the insulators have forced apart, a collar
    standing up from them, what covers its shoulders, and its cables, pulled out, hanging to its knees."""
    # The plates, from the split at the back round to the open front, by turn: how low each hangs.
    turns = (158, 134, 110, 86, 66)
    collar = (0.81, 0.875, 0.85, 0.865, 0.79)
    for s, hems in ((1, (0.26, 0.12, 0.34, 0.27, 0.6)), (-1, (0.40, 0.22, 0.16, 0.42, 0.62))):
        rows, weights = [], []
        for t, off in ((-0.1, 0.075), (0.0, 0.025), (0.2, 0.045), (0.6, 0.05), (1.0, 0.06)):
            row = []
            for turn, hem, top in zip(turns, hems, collar):
                z = 0.77 + (hem - 0.77) * max(t, 0.0)
                # They hang straight down from the chest, rather than follow the waist.
                point = around(s * turn, max(z, 0.55), off)
                row.append(Vector((point.x, point.y, z if t >= 0.0 else top)))
            rows.append(row)
            weights.append(spine_weights(sum(point.z for point in row) / len(row)))
        body.surface("shell", rows, weights, both=True)
    for s, side, end, ragged in ((1, "Left", 0.62, (0.05, -0.03, 0.02, 0.09, -0.02, 0.03)), (-1, "Right", 0.4, (0.0, 0.06, -0.03))):
        shoulder, elbow = at(side + "Arm"), at(side + "ForeArm")
        body.tube("shell", [
            (shoulder.lerp(Vector((0.05 * s, 0.13, 0.66)), 0.55), 0.09, 0.08, {"Spine2": 0.8, side + "Shoulder": 0.2}),
            (shoulder + Vector((0.01 * s, 0, 0.012)), 0.086, 0.086, {side + "Shoulder": 0.4, side + "Arm": 0.6}),
            (shoulder.lerp(elbow, end), 0.068, 0.072, {side + "Arm": 1.0}),
        ], Y, sides=8, both=True, ragged=ragged)
    # The cables, each its own length, and strips of casing among them.
    hanging = ((0.40, 0.5), (0.58, -0.6), (0.50, 0.2), (0.66, -0.4), (0.44, 0.7), (0.72, -0.2), (0.36, -0.5), (0.62, 0.3),
               (0.5, -0.7), (0.56, 0.6))
    for k, (length, lean) in enumerate(hanging):
        turn = 2 * math.pi * k / len(hanging)
        out = Vector((math.sin(turn), -math.cos(turn), 0))
        across = Z.cross(out)
        points = []
        for t in (0.0, 0.3, 0.7, 1.0):
            middle = Vector((out.x * (0.115 + 0.08 * t), 0.03 + out.y * (0.095 + 0.08 * t), 0.17 - length * t)) + across * lean * 0.05 * t
            # The further down and to the side, the more it goes with the leg it hides.
            thigh = 0.75 * t * min(abs(out.x) * 2.0, 1.0)
            points.append((middle, {"Hips": 1.0 - thigh, ("Left" if out.x > 0 else "Right") + "UpLeg": thigh}))
        if k % 4 == 1:
            rows = [[at - across * width, at + across * width] for (at, _), width in zip(points, (0.04, 0.05, 0.042, 0.016))]
            body.surface("rust", rows, [follows for _, follows in points], both=True)
        else:
            cable(body, "wire" if k % 3 == 0 else "dark", points, 0.0145)


def main():
    armature, unit, at = open_armature()
    body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
    torso(body)
    head(body)
    # One horn bigger and higher, the other torn: the head looks cocked before it is.
    ear(body, 1, (0.82, -0.42, 0.34), 1.1, (1.06, 1.0, 1.02, 0.62, 1.0, 1.0, 0.92, 1.04, 0.74, 1.0, 1.0, 1.05))
    ear(body, -1, (0.88, -0.40, 0.08), 0.95, (0.9, 0.5, 1.04, 1.0, 1.0, 0.9, 1.05, 0.98, 0.45, 0.85, 1.08, 1.0))
    for s, side in ((1, "Left"), (-1, "Right")):
        arm(body, s, side, at)
        leg(body, s, side, at, shod=side == "Right")
    casing(body, at)
    corrode(body, "shell", "rust", over=0.2)
    bake_shade(body)
    export(body, armature, "listener", angle=42, metres=0.5)


main()
