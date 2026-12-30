"""Builds the zombies' kin on the character's skeleton: crates/client/assets/models/characters/{porter,leech,crawler}.glb.

Machines of the same series as the zombies (`zombie.py`, whose limbs they borrow), each made for a work of the
metro, which its shape still says from afar:

- the Porter carried luggage: a riveted boiler on thick legs, a car's two buffers bolted on its chest, a cap, a
  broom's head for a moustache, and somebody's suitcases on its back;
- the Leech charged the others: a coil in a frame, a voltmeter for a face between two insulators, a jar of glass
  on its back, whose cables run down its arms to the two clamps it has for hands, a rubber apron and boots;
- the Crawler looked at the trains from below: a zombie's trunk strapped on a board with four castors, nothing under
  its hips but cables, its head bent back to see ahead.

Their materials are zones the game colours (`outfits::kin`).

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/kin.py [-- names]
"""

import math
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import zombie  # noqa: E402
from bodies import B, X, Y, Z, Body, bake_shade, corrode, export, open_armature  # noqa: E402
from zombie import V, cable, turned  # noqa: E402

ZONES = ["paint", "rust", "steel", "dark", "wire", "gaze", "cloth", "band", "brass", "hide", "board", "glass", "copper",
         "dial", "rubber"]
SIDES = ((1, "Left"), (-1, "Right"))


def ring(body, zone, centre, radius, thick, weights, across=X, up=Y, sides=12):
    """A hoop of round iron, `thick` thick, about `centre`."""
    points = [centre + (across * math.cos(t) + up * math.sin(t)) * radius for t in (2 * math.pi * k / sides for k in range(sides + 1))]
    body.tube(zone, [(p, thick, thick, weights) for p in points], across.cross(up), sides=4, caps=(False, False))


def strap(body, zone, centre, size, weights, thick=0.008, wide=0.026):
    """A strap round a box of `size` about `centre`, over its top and its foot."""
    w, d, h = size
    for y in (-1, 1):
        body.block(zone, centre + Y * y * (d / 2 + thick / 2), (wide, thick, h + 2 * thick), weights, bevel=0.0)
    for z in (-1, 1):
        body.block(zone, centre + Z * z * (h / 2 + thick / 2), (wide, d + 2 * thick, thick), weights, bevel=0.0)


# The Porter.

BOILER = [
    (0.11, 0.03, 0.15, 0.13), (0.145, 0.03, 0.2, 0.17), (0.26, 0.03, 0.235, 0.195), (0.42, 0.035, 0.25, 0.205),
    (0.56, 0.045, 0.242, 0.19), (0.64, 0.055, 0.2, 0.155), (0.685, 0.06, 0.12, 0.105),
]


def boiler(z, off=0.0):
    """The middle of the Porter's body at a height, half its width and half its depth, `off` out of it."""
    for low, high in zip(BOILER, BOILER[1:]):
        if z <= high[0]:
            t = max((z - low[0]) / (high[0] - low[0]), 0.0)
            y, w, d = (a + (b - a) * t for a, b in zip(low[1:], high[1:]))
            return V(0, y, z), w + off, d + off
    return V(0, BOILER[-1][1], z), BOILER[-1][2] + off, BOILER[-1][3] + off


def girth(z):
    """It bends at the waist alone."""
    return {"Hips": 1.0} if z < 0.13 else {"Spine": 0.6, "Spine1": 0.4} if z < 0.3 else {"Spine1": 0.3, "Spine2": 0.7}


def porter_body(body):
    chest, hips = {"Spine2": 1.0}, {"Hips": 1.0}
    body.hull("rust", [(V(0, 0.015, -0.03), 0.09, 0.08, hips), (V(0, 0.015, 0.03), 0.17, 0.12, hips),
                       (V(0, 0.02, 0.12), 0.175, 0.13, hips), (V(0, 0.025, 0.15), 0.13, 0.1, hips)], sides=10)
    body.block("dark", V(0, -0.115, 0.045), (0.12, 0.03, 0.12), hips, bevel=0.0, taper=1.3)
    rows = [boiler(z) for z in (0.11, 0.145, 0.26, 0.34, 0.42, 0.56, 0.64, 0.685)]
    body.hull("paint", [(c, w, d, girth(c.z)) for c, w, d in rows], sides=14, square=2.3)
    # Its hoops, and their rivets.
    for z in (0.17, 0.33, 0.585):
        (low, w, d), (high, w2, d2) = boiler(z - 0.012, 0.009), boiler(z + 0.012, 0.009)
        body.hull("steel", [(low, w, d, girth(z)), (high, w2, d2, girth(z))], sides=14, square=2.3, caps=(True, True))
        for turn in (-60, -20, 20, 60):
            t = math.radians(turn)
            at = V(math.sin(t) * w, low.y - math.cos(t) * d, z)
            body.disc("steel", at, at + V(math.sin(t), -math.cos(t), 0) * 0.012, 0.01, girth(z), sides=4)
    # What it pushed cars with: a beam across its chest on two irons, a car's buffer at each end of it.
    front = boiler(0.45)[0].y - boiler(0.45)[2]
    for s in (1, -1):
        body.block("steel", V(0.1 * s, front - 0.012, 0.45), (0.05, 0.06, 0.12), chest, bevel=0.0)
    body.block("band", V(0, front - 0.052, 0.45), (0.46, 0.04, 0.085), chest, bevel=0.007)
    for x in (-0.05, 0.05):
        body.block("dark", V(x, front - 0.074, 0.45), (0.03, 0.006, 0.08), chest, bevel=0.0, turn=turned(0.55, "Y"))
    for s in (1, -1):
        at = V(0.16 * s, front - 0.07, 0.45)
        body.disc("steel", at, at - Y * 0.022, 0.056, chest, sides=8)
        body.disc("dark", at - Y * 0.02, at - Y * 0.085, 0.032, chest, sides=8)
        body.disc("steel", at - Y * 0.082, at - Y * 0.108, 0.088, chest, sides=12, bevel=0.009)
    # Its number, and the pocket of its tickets, two of them left.
    at = V(0.1, boiler(0.61)[0].y - 0.158, 0.6)
    body.disc("brass", at + Y * 0.02, at - Y * 0.008, 0.036, chest, sides=10, bevel=0.004)
    body.disc("dark", at - Y * 0.0075, at - Y * 0.0095, 0.022, chest, sides=8)
    # A gauge at its belly, dead, and a pipe up its side.
    front = boiler(0.25)[0].y - boiler(0.25)[2]
    body.disc("steel", V(-0.07, front + 0.02, 0.25), V(-0.07, front - 0.014, 0.25), 0.044, girth(0.25), sides=9)
    body.disc("dark", V(-0.07, front - 0.013, 0.25), V(-0.07, front - 0.0155, 0.25), 0.033, girth(0.25), sides=9)
    cable(body, "wire", [(V(-0.17, front + 0.05, 0.14), girth(0.14)), (V(-0.215, front + 0.045, 0.24), girth(0.24)),
                         (V(-0.23, front + 0.05, 0.36), girth(0.36)), (V(-0.2, front + 0.03, 0.45), chest)], 0.014)
    # The rack on its back, and what somebody left on it.
    for s in (1, -1):
        rail = [V(0.15 * s, 0.2, 0.14), V(0.15 * s, 0.262, 0.16), V(0.15 * s, 0.262, 0.5), V(0.13 * s, 0.262, 0.86)]
        body.tube("steel", [(p, 0.013, 0.013, chest) for p in rail], X, sides=5)
        body.disc("steel", V(0.15 * s, 0.2, 0.55), V(0.15 * s, 0.27, 0.55), 0.012, chest, sides=5)
        body.disc("steel", V(0.15 * s, 0.26, 0.17), V(0.15 * s, 0.47, 0.17), 0.012, chest, sides=5)
    for z in (0.17, 0.5, 0.85):
        body.disc("steel", V(-0.15 if z < 0.8 else -0.132, 0.262, z), V(0.15 if z < 0.8 else 0.132, 0.262, z), 0.011, chest, sides=5)
    big, small = V(0.012, 0.365, 0.325), V(-0.03, 0.352, 0.6)
    body.block("hide", big, (0.44, 0.17, 0.28), chest, bevel=0.014)
    body.block("cloth", small, (0.32, 0.14, 0.23), chest, bevel=0.012, turn=turned(0.07, "Y"))
    body.tube("hide", [(V(x, 0.355, 0.768), 0.055, 0.055, chest) for x in (-0.17, 0.14)], Y, sides=9, caps=(True, True))
    for x in (-0.11, 0.13):
        strap(body, "dark", big + X * x, (0.44, 0.17, 0.28), chest)
        body.block("brass", big + V(x, 0.094, 0.06), (0.036, 0.008, 0.03), chest, bevel=0.0)
    for x in (-0.1, 0.06):
        body.disc("dark", V(x - 0.011, 0.355, 0.768), V(x + 0.011, 0.355, 0.768), 0.061, chest, sides=9)
    strap(body, "dark", small, (0.32, 0.14, 0.24), chest, wide=0.02)
    for s in (1, -1):
        for z in (-1, 1):
            body.block("brass", big + V(0.2 * s, 0.065, 0.12 * z), (0.052, 0.052, 0.052), chest, bevel=0.0)
    body.block("dark", big + V(0, 0.1, 0.1), (0.1, 0.022, 0.018), chest, bevel=0.0)


def porter_head(body):
    on, neck = {"Head": 1.0}, {"Neck": 0.6, "Spine2": 0.4}
    body.hull("steel", [(V(0, 0.05, 0.67), 0.085, 0.08, {"Spine2": 1.0}), (V(0, 0.045, 0.705), 0.088, 0.083, neck), (V(0, 0.04, 0.745), 0.07, 0.066, on)], sides=10)
    # A square lantern of a head, sunk in its collar.
    body.hull("paint", [(V(0, 0.0, 0.735), 0.078, 0.085, on), (V(0, -0.004, 0.76), 0.092, 0.105, on), (V(0, -0.004, 0.875), 0.092, 0.105, on),
                        (V(0, 0.0, 0.9), 0.08, 0.092, on)], sides=12, square=4.0)
    # One eye, behind the bars of a slot.
    body.block("dark", V(0, -0.106, 0.845), (0.13, 0.02, 0.046), on, bevel=0.0)
    body.disc("gaze", V(0.012, -0.108, 0.845), V(0.012, -0.121, 0.845), 0.0165, on, sides=8, bevel=0.003)
    for z in (0.818, 0.872):
        body.block("rust", V(0, -0.117, z), (0.15, 0.022, 0.012), on, bevel=0.0)
    for x in (-0.045, -0.012, 0.045):
        body.block("rust", V(x, -0.124, 0.845), (0.008, 0.008, 0.05), on, bevel=0.0)
    # The head of a broom, for a moustache, its bristles worn at one end.
    body.block("board", V(0, -0.126, 0.8), (0.15, 0.034, 0.02), on, bevel=0.0)
    for k in range(7):
        x = -0.063 + 0.021 * k
        long = 0.034 + 0.012 * math.sin(k * 2.3) - (0.014 if k > 4 else 0.0)
        body.spike("hide", [V(x, -0.128, 0.793), V(x * 1.12, -0.134, 0.793 - long * 0.7), V(x * 1.2, -0.137, 0.793 - long)], 0.0155, on, sides=3)
    body.block("dark", V(0, -0.1, 0.75), (0.09, 0.02, 0.016), on, bevel=0.0)
    for s in (1, -1):
        body.disc("steel", V(0.088 * s, 0.0, 0.83), V(0.112 * s, 0.0, 0.83), 0.032, on, sides=7)
    # Its cap, straight on, its crown fallen to one side: a band, a peak, a badge.
    lean = turned(0.09, "Y")
    cap = lambda z, y, w, d: (lean @ V(0, y, z - 0.9) + V(0, 0, 0.9), w, d, on)
    body.hull("band", [cap(0.89, 0.0, 0.099, 0.111), cap(0.928, 0.0, 0.1, 0.112)], sides=14, square=2.2, caps=(True, True))
    body.hull("cloth", [cap(0.926, 0.0, 0.1, 0.112), cap(0.965, -0.006, 0.132, 0.142), cap(0.985, 0.0, 0.134, 0.144), cap(0.994, 0.01, 0.1, 0.11)],
              sides=14, square=2.1)
    peak = [[V(math.sin(t) * 0.096, -math.cos(t) * 0.106, 0.895), V(math.sin(t) * 0.118, -math.cos(t) * 0.168, 0.872)] for t in
            (math.radians(a) for a in (-62, -38, -13, 13, 38, 62))]
    body.surface("dark", peak, [on] * 6, both=True)
    body.disc("brass", V(0.004, -0.108, 0.928), V(0.006, -0.128, 0.932), 0.021, on, sides=6, bevel=0.003)


def porter_arm(body, s, side, at):
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    socket, upper, lower, hand = ({side + bone: 1.0} for bone in ("Shoulder", "Arm", "ForeArm", "Hand"))
    p, q = lambda t: shoulder.lerp(elbow, t), lambda t: elbow.lerp(wrist, t)
    body.disc("dark", shoulder - Y * 0.08, shoulder + Y * 0.08, 0.075, socket, sides=8)
    dome = [(-0.045, 0.078), (-0.01, 0.118), (0.04, 0.126), (0.09, 0.106), (0.112, 0.06)]
    body.tube("paint", [(shoulder + out * x + Z * 0.02, r, r * 1.02, upper) for x, r in dome], Y, sides=10, caps=(True, True))
    body.disc("steel", shoulder + out * 0.1 + Z * 0.02, shoulder + out * 0.128 + Z * 0.02, 0.03, upper, sides=6)
    body.tube("rust", [(p(0.2), 0.062, 0.066, upper), (p(0.45), 0.068, 0.072, upper), (p(0.8), 0.058, 0.06, upper), (p(0.92), 0.046, 0.048, upper)], Y, sides=8)
    body.disc("steel", p(0.35) - Z * 0.075, p(1.0) - Z * 0.056, 0.02, upper, sides=6)
    body.disc("dark", elbow - Y * 0.066, elbow + Y * 0.066, 0.056, lower, sides=9)
    body.disc("steel", elbow - Y * 0.076, elbow + Y * 0.076, 0.03, lower, sides=6)
    # Forearms heavier than its arms, a hoop round each.
    body.tube("paint", [(q(0.1), 0.05, 0.054, lower), (q(0.3), 0.078, 0.082, lower), (q(0.66), 0.092, 0.094, lower), (q(0.9), 0.082, 0.082, lower)], Y, sides=9,
              caps=(True, True))
    for t, r in ((0.4, 0.09), (0.78, 0.095)):
        body.disc("steel", q(t - 0.03), q(t + 0.03), r, lower, sides=9)
    cable(body, "wire", [(p(0.7) + V(0, 0.07, 0.01), upper), (q(0.05) + V(0, 0.1, 0.0), {side + "Arm": 0.5, side + "ForeArm": 0.5}), (q(0.4) + V(0, 0.088, 0.01), lower)], 0.012)
    # Its hands: a plate to slide under a trunk, and three thick fingers over it.
    body.disc("dark", q(0.88), wrist + out * 0.02, 0.05, hand, sides=8)
    body.block("steel", wrist + V(0.07 * s, 0, 0.004), (0.12, 0.17, 0.05), hand, bevel=0.008)
    fingers = {side + "Hand": 0.6, side + "HandIndex1": 0.4}
    for y in (-0.058, 0.0, 0.058):
        root = wrist + V(0.12 * s, y, 0.004)
        knuckle = root + V(0.062 * s, y * 0.12, 0.004)
        body.disc("rust", root, knuckle, 0.026, fingers, sides=5)
        body.tube("steel", [(knuckle, 0.025, 0.025, fingers), (knuckle + V(0.045 * s, 0, -0.012), 0.024, 0.024, fingers),
                            (knuckle + V(0.068 * s, 0, -0.062), 0.017, 0.02, fingers)], Y, sides=5, caps=(True, True))
    root = wrist + V(0.045 * s, -0.085, -0.004)
    body.tube("rust", [(root, 0.025, 0.025, hand), (root + V(0.045 * s, -0.045, -0.02), 0.024, 0.024, hand), (root + V(0.09 * s, -0.05, -0.05), 0.017, 0.017, hand)], Z, sides=6,
              caps=(True, True))


def porter_leg(body, s, side, at, sole):
    hip, knee, ankle, ball = (at(side + bone) for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    p, q = lambda t: hip.lerp(knee, t), lambda t: knee.lerp(ankle, t)
    body.disc("dark", hip - X * 0.06 * s, hip + X * 0.075 * s, 0.078, thigh, sides=8)
    body.disc("steel", hip + X * 0.07 * s, hip + X * 0.092 * s, 0.04, thigh, sides=6)
    body.tube("rust", [(p(0.02), 0.06, 0.07, thigh), (p(0.2), 0.088, 0.096, thigh), (p(0.55), 0.09, 0.094, thigh), (p(0.86), 0.066, 0.07, thigh)], X, sides=8)
    body.block("paint", p(0.42) + V(0.012 * s, -0.09, 0), (0.15, 0.03, 0.24), thigh, bevel=0.008, taper=1.12, turn=turned(0.12 * s, "Z"))
    body.disc("steel", p(0.35) + Y * 0.098, p(1.02) + Y * 0.07, 0.02, thigh, sides=6)
    body.disc("dark", knee - X * 0.07, knee + X * 0.07, 0.062, shin, sides=8)
    body.disc("steel", knee - X * 0.082, knee + X * 0.082, 0.034, shin, sides=6)
    body.block("rust", knee + V(0, -0.062, 0.0), (0.11, 0.034, 0.12), shin, bevel=0.0, taper=0.85)
    body.tube("paint", [(q(0.1), 0.062, 0.066, shin), (q(0.3), 0.086, 0.092, shin), (q(0.62), 0.09, 0.096, shin), (q(0.93), 0.098, 0.102, shin)], X, sides=9, caps=(True, True))
    body.disc("steel", q(0.8), q(0.86), 0.104, shin, sides=9)
    ahead = V(ball.x - ankle.x, ball.y - ankle.y, 0).normalized()
    heel = V(ankle.x, ankle.y, sole)
    face = turned(math.atan2(ahead.x, -ahead.y), "Z")
    f = lambda along, up: heel + ahead * along + Z * up
    body.disc("dark", ankle - X * 0.05, ankle + X * 0.05, 0.05, foot, sides=8)
    body.block("rust", f(0.02, 0.066), (0.155, 0.21, 0.09), foot, turn=face, bevel=0.014, taper=0.82)
    body.block("paint", f(0.155, 0.055), (0.165, 0.13, 0.078), toes, turn=face, bevel=0.018, taper=0.8)
    body.block("dark", f(0.01, 0.014), (0.17, 0.23, 0.028), foot, turn=face, bevel=0.0)
    body.block("dark", f(0.168, 0.014), (0.176, 0.13, 0.028), toes, turn=face, bevel=0.0)


def porter(body, at, sole):
    porter_body(body)
    porter_head(body)
    for s, side in SIDES:
        porter_arm(body, s, side, at)
        porter_leg(body, s, side, at, sole)
    corrode(body, "paint", "rust", over=0.24, patch=0.16)


# The Leech.


def leech_body(body):
    hips, chest = {"Hips": 1.0}, {"Spine2": 1.0}
    body.hull("rust", [(V(0, 0.012, 0.0), 0.075, 0.06, hips), (V(0, 0.012, 0.05), 0.12, 0.08, hips), (V(0, 0.012, 0.13), 0.125, 0.085, hips),
                       (V(0, 0.012, 0.16), 0.08, 0.065, hips)], sides=10)
    # The coil it is: copper wound on a core, in a frame of four rods, its end plates bakelite.
    core = [(z, 0.082 + 0.006 * (k % 2)) for k, z in enumerate(0.2 + 0.031 * i for i in range(13))]
    body.hull("copper", [(V(0, 0.03, z), r, r * 0.92, zombie.spine(z)) for z, r in core], sides=10, square=2.0)
    for z, w, d in ((0.18, 0.12, 0.1), (0.585, 0.16, 0.115)):
        follows = zombie.spine(z)
        body.hull("rubber", [(V(0, 0.035, z), w, d, follows), (V(0, 0.035, z + 0.026), w, d, follows)], sides=12, square=3.2)
    for x, y in ((0.105, -0.055), (-0.105, -0.055), (0.105, 0.12), (-0.105, 0.12)):
        rows = [(V(x * (1 + 0.24 * (z - 0.18)), y, z), 0.009, 0.009, zombie.spine(z)) for z in (0.19, 0.3, 0.42, 0.6)]
        body.tube("steel", rows, X, sides=5, caps=(False, False))
        body.disc("steel", rows[-1][0], rows[-1][0] + Z * 0.03, 0.016, chest, sides=6)
    # Half of its enamelled front is left, a switch and its fuses on it.
    plate = [[V(x, -0.072 - 0.028 * (1 - (x / 0.15) ** 2), z) for x in (-0.142, -0.1, -0.05, 0.0, edge)] for z, edge in
             ((0.6, 0.07), (0.54, 0.05), (0.48, 0.062), (0.42, 0.03), (0.37, -0.02))]
    body.surface("paint", plate, [zombie.spine(row[0].z) for row in plate], both=True, tones=[(0.8,), (1.0,), (1.0,), (0.95,), (0.7,)])
    for k in range(3):
        at = V(-0.105 + 0.036 * k, -0.096, 0.56)
        body.disc("dial", at - Z * 0.022, at + Z * 0.022, 0.0105, chest, sides=5)
        for z in (-0.022, 0.022):
            body.disc("brass", at + Z * (z - 0.006), at + Z * (z + 0.006), 0.0125, chest, sides=5)
    body.block("rubber", V(-0.06, -0.102, 0.475), (0.05, 0.022, 0.06), {"Spine1": 0.3, "Spine2": 0.7}, bevel=0.0)
    body.block("brass", V(-0.06, -0.124, 0.488), (0.014, 0.03, 0.014), {"Spine1": 0.3, "Spine2": 0.7}, bevel=0.0, turn=turned(0.6, "X"))
    body.hull("paint", [(V(0, 0.045, 0.61), 0.15, 0.105, chest), (V(0, 0.05, 0.64), 0.13, 0.095, chest), (V(0, 0.054, 0.668), 0.07, 0.062, chest)], sides=12)
    # The jar on its back, held by three rods between two caps, what it drinks in it.
    low, high = V(0, 0.255, 0.14), V(0, 0.265, 0.74)
    j = lambda t: low.lerp(high, t)
    body.tube("glass", [(j(0.06), 0.098, 0.098, chest), (j(0.1), 0.108, 0.108, chest), (j(0.88), 0.108, 0.108, chest), (j(0.95), 0.07, 0.07, chest)], X, sides=12, caps=(True, True))
    for a, b, r in ((0.0, 0.07, 0.116), (0.93, 1.0, 0.09)):
        body.disc("steel", j(a), j(b), r, chest, sides=12)
    body.disc("brass", j(1.0), j(1.06), 0.03, chest, sides=6)
    for t in (30, 150, 270):
        out = V(math.cos(math.radians(t)), math.sin(math.radians(t)), 0) * 0.119
        body.disc("steel", j(0.02) + out, j(0.96) + out * 0.82, 0.008, chest, sides=5)
    for t in (0.33, 0.64):
        ring(body, "copper", j(t), 0.113, 0.0075, chest, sides=10)
    for z in (0.24, 0.6):
        body.block("rust", V(0, 0.14, z), (0.09, 0.09, 0.036), chest, bevel=0.0)
    # An apron of rubber, torn, that its legs push.
    rows = []
    for z, drop in ((0.13, 0.0), (0.0, 0.02), (-0.13, 0.05), (-0.25, 0.0)):
        flare = 0.135 + 0.18 * (0.13 - z)
        ragged = (0.03, -0.02, 0.045, -0.03, 0.0) if z < -0.2 else (0,) * 5
        rows.append([V(x * flare, -0.098 - 0.03 * (1 - x * x) - 0.1 * (0.13 - z), z + r) for x, r in zip((-1, -0.5, 0, 0.5, 1), ragged)])
    legs = [{"Hips": 1.0}, {"Hips": 0.8, "LeftUpLeg": 0.1, "RightUpLeg": 0.1}, {"Hips": 0.4, "LeftUpLeg": 0.3, "RightUpLeg": 0.3},
            {"Hips": 0.2, "LeftUpLeg": 0.4, "RightUpLeg": 0.4}]
    body.surface("rubber", rows, legs, both=True)
    body.hull("hide", [(V(0, 0.012, 0.115), 0.134, 0.114, hips), (V(0, 0.012, 0.145), 0.133, 0.112, hips)], sides=12, caps=(True, True))


def leech_head(body):
    on, neck, base = {"Head": 1.0}, {"Neck": 1.0}, {"Spine2": 1.0}
    # A lamp's flexible neck.
    bends = [(V(0, 0.054, 0.65), base), (V(0, 0.05, 0.69), {"Spine2": 0.5, "Neck": 0.5}), (V(0, 0.036, 0.73), neck), (V(0, 0.03, 0.78), on), (V(0, 0.016, 0.82), on)]
    body.tube("dark", [(p, 0.026, 0.026, w) for p, w in bends], X, sides=8, caps=(False, False))
    for k in range(4):
        t = k / 3 * (len(bends) - 1)
        i = min(int(t), len(bends) - 2)
        p = bends[i][0].lerp(bends[i + 1][0], t - i)
        body.disc("steel", p - Z * 0.005, p + Z * 0.005, 0.034, bends[i][1], sides=7)
    # The voltmeter, its glass gone, its needle down at nothing: one red lamp under it.
    face = V(0, -0.05, 0.868)
    tilt = turned(-0.12, "X")
    back = tilt @ Y
    body.disc("rubber", face + back * 0.085, face, 0.094, on, sides=14, bevel=0.012)
    body.disc("brass", face + back * 0.012, face - back * 0.014, 0.1, on, sides=14, bevel=0.005)
    body.disc("dial", face - back * 0.013, face - back * 0.0155, 0.084, on, sides=14)
    side, up = X, tilt @ Z
    for k in range(7):
        t = math.radians(-66 + 22 * k)
        out = side * math.sin(t) + up * math.cos(t)
        spot = face - back * 0.0165 + out * 0.066
        body.block("dark", spot, (0.0065 if k % 3 else 0.011, 0.003, 0.021), on, bevel=0.0, turn=tilt @ turned(t, "Y"))
    out = side * math.sin(math.radians(-58)) + up * math.cos(math.radians(-58))
    pin = face - back * 0.018 - up * 0.012
    body.spike("dark", [pin - out * 0.018, pin + out * 0.03, pin + out * 0.068], 0.0085, on)
    body.disc("dark", pin, pin - back * 0.008, 0.013, on, sides=7)
    lamp = face - up * 0.052 - back * 0.014
    body.disc("dark", lamp, lamp - back * 0.006, 0.022, on, sides=8)
    body.disc("gaze", lamp - back * 0.004, lamp - back * 0.014, 0.0145, on, sides=8, bevel=0.003)
    # An insulator on each side of it, a wire hung between them behind.
    tops = []
    for s in (1, -1):
        root, lean = V(0.062 * s, 0.0, 0.925), V(0.3 * s, 0.12, 1.0).normalized()
        body.disc("steel", root - lean * 0.03, root + lean * 0.012, 0.018, on, sides=6)
        rings = [(0.01, 0.019), (0.018, 0.037), (0.034, 0.037), (0.044, 0.018), (0.056, 0.032), (0.072, 0.032), (0.082, 0.016), (0.094, 0.026), (0.108, 0.024)]
        body.tube("dial", [(root + lean * t, r, r, on) for t, r in rings], Y, sides=8, caps=(True, True))
        body.disc("copper", root + lean * 0.106, root + lean * 0.135, 0.011, on, sides=6)
        tops.append(root + lean * 0.125)
    cable(body, "copper", [(tops[0], on), (tops[0].lerp(tops[1], 0.3) + V(0, 0.05, -0.05), on), (tops[0].lerp(tops[1], 0.7) + V(0, 0.05, -0.05), on), (tops[1], on)], 0.006)
    cable(body, "wire", [(face + back * 0.08, on), (V(0.02, 0.13, 0.86), on), (V(0.02, 0.2, 0.8), {"Spine2": 0.6, "Head": 0.4}), (V(0.0, 0.262, 0.79), base)], 0.012)


def leech_arm(body, s, side, at):
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    chest = {"Spine2": 1.0}
    socket, upper, lower, hand = ({side + bone: 1.0} for bone in ("Shoulder", "Arm", "ForeArm", "Hand"))
    p, q = lambda t: shoulder.lerp(elbow, t), lambda t: elbow.lerp(wrist, t)
    body.tube("steel", [(V(0.09 * s, 0.062, 0.615), 0.034, 0.034, chest), (shoulder, 0.03, 0.03, socket)], Y, sides=6, caps=(False, False))
    body.disc("dark", shoulder - Y * 0.046, shoulder + Y * 0.046, 0.044, socket, sides=8)
    body.disc("steel", shoulder - Y * 0.054, shoulder + Y * 0.054, 0.022, upper, sides=6)
    body.tube("rust", [(p(0.08), 0.03, 0.032, upper), (p(0.35), 0.035, 0.036, upper), (p(0.7), 0.028, 0.028, upper), (p(0.96), 0.024, 0.024, upper)], Y, sides=7)
    body.disc("dark", elbow - Y * 0.034, elbow + Y * 0.034, 0.034, lower, sides=8)
    body.disc("steel", elbow - Y * 0.044, elbow + Y * 0.044, 0.018, lower, sides=5)
    for y in (0.02, -0.02):
        body.disc("steel", q(0.06) + Y * y, q(0.96) + Y * y, 0.0115, lower, sides=5)
    # A gauntlet of rubber, to its elbow.
    body.tube("rubber", [(q(0.3), 0.054, 0.054, lower), (q(0.36), 0.05, 0.05, lower), (q(0.98), 0.036, 0.036, lower)], Y, sides=8, caps=(True, True))
    # Its cable, from the jar over the shoulder down to the clamp.
    cable(body, "wire", [(V(0.03 * s, 0.262, 0.785), chest), (V(0.12 * s, 0.25, 0.79), chest), (shoulder + V(0.02 * s, 0.09, 0.09), {"Spine2": 0.4, side + "Arm": 0.6}),
                         (p(0.5) + V(0, 0.05, 0.02), upper), (p(0.92) + V(0, 0.072, -0.03), upper), (q(0.25) + V(0, 0.07, -0.02), lower), (q(0.75) + V(0, 0.05, 0.02), lower),
                         (wrist + V(0.02 * s, 0.024, 0.02), hand)], 0.0165)
    # The clamp: two jaws of copper on a pin, their teeth out, their handles in rubber, the spring between them.
    body.disc("steel", wrist + V(0.05 * s, -0.048, 0), wrist + V(0.05 * s, 0.048, 0), 0.022, hand, sides=8)
    body.disc("dark", wrist - X * 0.02 * s, wrist + X * 0.05 * s, 0.026, hand, sides=7)
    tip = {side + "Hand": 0.5, side + "HandIndex1": 0.5}
    for up, follows in ((1, tip), (-1, hand)):
        lean = turned(-0.3 * s * up, "Y")
        j = lambda x, y, z: wrist + V(0.05 * s, 0, 0) + lean @ V(x * s, y, z * up)
        jaw = [[j(x, -w, 0.012), j(x, -w, h), j(x, w, h), j(x, w, 0.012)] for x, w, h in ((-0.01, 0.036, 0.032), (0.08, 0.04, 0.046), (0.18, 0.032, 0.036), (0.235, 0.02, 0.016))]
        # A trough upside down, seen from both sides.
        body.surface("copper", jaw, [follows] * 4, both=True, tones=[(0.8,), (1.0,), (1.0,), (0.9,)])
        for k in range(4):
            for y in (-0.03, 0.03):
                x = 0.08 + 0.04 * k
                body.spike("steel", [j(x, y * (1.1 - 0.12 * k), 0.018), j(x + 0.004, y * (1.1 - 0.12 * k), 0.002), j(x + 0.006, y * (1.1 - 0.12 * k), -0.018)], 0.013, follows, sides=3)
        body.tube("rubber", [(j(-0.005, 0, 0.022), 0.03, 0.014, follows), (j(-0.06, 0, 0.034), 0.027, 0.014, follows), (j(-0.105, 0, 0.046), 0.022, 0.012, follows)], Y, sides=6, caps=(True, True))


def leech_boot(body, side, at, sole):
    knee, ankle, ball = (at(side + bone) for bone in ("Leg", "Foot", "ToeBase"))
    shin, foot, toes = ({side + bone: 1.0} for bone in ("Leg", "Foot", "ToeBase"))
    q = lambda t: knee.lerp(ankle, t)
    ahead = V(ball.x - ankle.x, ball.y - ankle.y, 0).normalized()
    heel = V(ankle.x, ankle.y, sole)
    face = turned(math.atan2(ahead.x, -ahead.y), "Z")
    f = lambda along, up: heel + ahead * along + Z * up
    body.tube("rubber", [(q(0.42), 0.078, 0.082, shin), (q(0.46), 0.07, 0.074, shin), (q(0.8), 0.056, 0.062, shin), (q(0.98), 0.054, 0.064, shin)], X, sides=8, caps=(True, True))
    body.block("rubber", f(0.02, 0.056), (0.108, 0.17, 0.09), foot, turn=face, bevel=0.02, taper=0.85)
    body.block("rubber", f(0.17, 0.044), (0.124, 0.17, 0.068), toes, turn=face, bevel=0.024, taper=0.78)
    body.block("dark", f(0.0, 0.012), (0.116, 0.19, 0.024), foot, turn=face, bevel=0.0)
    body.block("dark", f(0.175, 0.012), (0.132, 0.17, 0.024), toes, turn=face, bevel=0.0)


def leech(body, at, sole):
    leech_body(body)
    leech_head(body)
    for s, side in SIDES:
        leech_arm(body, s, side, at)
        zombie.leg(body, s, side, at, sole, plated=False)
        leech_boot(body, side, at, sole)
    corrode(body, "paint", "rust", over=0.2)


# The Crawler.


def crawler(body, at, sole):
    hips = {"Hips": 1.0}
    zombie.torso(body)
    # Its head bent back until it looks along its spine: what follows the head alone turns about the nape.
    first = len(body.bm.verts)
    zombie.head(body)
    # A lineman's lamp on its brow, and what is left of its strap.
    on = {"Head": 1.0}
    body.disc("steel", V(0, -0.1, 0.93), V(0, -0.15, 0.93), 0.036, on, sides=10, bevel=0.005)
    body.disc("dial", V(0, -0.149, 0.93), V(0, -0.153, 0.93), 0.028, on, sides=9)
    body.hull("hide", [(V(0, -0.002, 0.92), 0.087, 0.108, on), (V(0, -0.002, 0.942), 0.083, 0.103, on)], sides=12, square=2.6, caps=(True, True))
    body.bm.verts.ensure_lookup_table()
    group, nape = body.groups[B + "Head"], V(0, 0.03, 0.75) * body.unit
    bend = turned(math.radians(-78), "X")
    for vert in body.bm.verts[first:]:
        if vert[body.weights].get(group, 0.0) > 0.9:
            vert.co = nape + bend @ (vert.co - nape)
    for s, side in SIDES:
        zombie.arm(body, s, side, at, plated=s > 0)
    # The board it lay on to see under trains: three planks, two irons, four castors, and the straps that hold it.
    board = {"Spine1": 1.0}
    for k, x in enumerate((-0.135, 0.0, 0.135)):
        body.block("board", V(x, -0.142, 0.27 + 0.012 * k), (0.122, 0.024, 0.74 - 0.03 * (k % 2)), board, bevel=0.004, tone=(1.0, 0.82, 0.92)[k])
    for z in (-0.03, 0.56):
        body.block("steel", V(0, -0.162, z), (0.44, 0.018, 0.045), board, bevel=0.003)
        for s in (1, -1):
            hub = V(0.19 * s, -0.212, z + 0.012)
            body.disc("steel", V(0.19 * s, -0.165, z), V(0.19 * s, -0.182, z), 0.022, board, sides=7)
            for x in (-0.02, 0.02):
                body.block("steel", hub + V(x, 0.018, 0), (0.005, 0.05, 0.026), board, bevel=0.0)
            body.disc("rubber", hub - X * 0.013, hub + X * 0.013, 0.043, board, sides=10)
            body.disc("brass", hub - X * 0.024, hub + X * 0.024, 0.011, board, sides=6)
    for z, w, d in ((0.17, 0.142, 0.105), (0.45, 0.192, 0.146)):
        back = zombie.trunk(z)[0]
        arc = [V(math.sin(t) * w, back - math.cos(t) * d, z) for t in (math.radians(a) for a in (52, 90, 130, 180, 230, 270, 308))]
        points = [V(0.17, -0.13, z), *arc, V(-0.17, -0.13, z)]
        body.tube("hide", [(p, 0.018, 0.0055, board) for p in points], Z, sides=4, caps=(False, False))
    # Nothing under its hips: a stump on its pin, and all that ran down to its legs, dragged behind.
    hip = at("LeftUpLeg")
    thigh = lambda t: hip.lerp(at("LeftLeg"), t)
    body.disc("dark", hip - X * 0.045, hip + X * 0.05, 0.055, hips, sides=8)
    body.tube("rust", [(thigh(0.02), 0.046, 0.05, hips), (thigh(0.16), 0.056, 0.06, hips), (thigh(0.36), 0.05, 0.054, hips)], X, sides=8, both=True,
              ragged=(0.0, 0.05, 0.02, -0.03, 0.04))
    body.disc("steel", at("RightUpLeg") - X * 0.03, at("RightUpLeg") + X * 0.04, 0.046, hips, sides=8)
    for x, y, long, zone, sway in ((0.12, 0.02, 0.3, "wire", 0.05), (0.03, -0.02, 0.52, "dark", -0.05), (-0.05, 0.03, 0.42, "wire", 0.04),
                                   (-0.12, 0.0, 0.6, "wire", -0.07), (-0.1, 0.03, 0.26, "dark", 0.03)):
        # They lie on the ground, behind the board.
        cable(body, zone, [(V(x, y, 0.05), hips), (V(x + sway, y - 0.09, -0.1), hips), (V(x + sway * 0.2, -0.235, -0.05 - long * 0.55), hips), (V(x - sway, -0.24, -0.05 - long), hips)],
              0.0125, frayed=True)
    corrode(body, "paint", "rust")


FIGURES = {"porter": porter, "leech": leech, "crawler": crawler}


def main():
    names = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else FIGURES
    for name in names:
        armature, unit, at = open_armature()
        body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
        FIGURES[name](body, at, at("LeftToe_End").z - 0.012)
        bake_shade(body, reach=0.2, alpha=0.0)
        export(body, armature, name, angle=38, metres=0.5)


main()
