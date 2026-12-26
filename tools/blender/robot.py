"""Builds the players' robot on the character's skeleton: crates/client/assets/models/characters/robot.glb.

A maintenance machine of the metro: a rounded hull of painted plates over steel limbs and rubber joints,
a diver's helmet with a slit of light across it, a pack of batteries on its back, its tools on a canvas
belt. It is made of rigid parts, each on the bone it rides, but for its rubber bellows, which bend. Its
hands are half closed, round the place items are held at (`held_items::PALM`): they are what its player
sees the most of.

Its materials are zones the game colours (`outfits::robot`): `cape` the painted plates, in each
player's colour, `trim` their stripes, `metal` the limbs, `joint` rubber and what is hollow, `cloth` its
belts, `visor` what shines.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/robot.py
"""

import math
import sys
from pathlib import Path

from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import X, Y, Z, Body, bake_shade, export, open_armature  # noqa: E402

ZONES = ["cape", "trim", "metal", "joint", "cloth", "visor"]


def V(x, y, z):
    return Vector((x, y, z))


def torso(body):
    hips, belly, waist, chest = {"Hips": 1.0}, {"Spine": 1.0}, {"Spine1": 1.0}, {"Spine2": 1.0}
    # The pelvis, its plates, and the belt over them.
    body.hull("metal", [(V(0, 0.01, 0.0), 0.075, 0.07, hips), (V(0, 0.01, 0.06), 0.15, 0.105, hips),
                        (V(0, 0.01, 0.17), 0.15, 0.11, hips), (V(0, 0.012, 0.2), 0.12, 0.095, hips)])
    body.block("cape", V(0, -0.098, 0.075), (0.13, 0.035, 0.17), hips, taper=1.25)
    body.block("cape", V(0, 0.118, 0.085), (0.17, 0.035, 0.15), hips, taper=1.15)
    body.hull("cloth", [(V(0, 0.01, 0.165), 0.163, 0.125, hips), (V(0, 0.01, 0.21), 0.16, 0.122, hips)])
    body.block("metal", V(0, -0.118, 0.188), (0.055, 0.02, 0.05), hips)
    for s, size in ((1, (0.075, 0.05, 0.1)), (-1, (0.06, 0.055, 0.075))):
        body.block("cloth", V(0.155 * s, -0.045, 0.14), size, hips, turn=Matrix.Rotation(0.5 * s, 3, "Z"))
    body.block("cloth", V(-0.12, 0.115, 0.14), (0.09, 0.05, 0.085), hips, turn=Matrix.Rotation(-0.35, 3, "Z"))
    # The belly: a rubber bellows, which bends from one bone of the back to the next.
    rings = []
    for k in range(7):
        z = 0.2 + 0.0267 * k
        bend = min(max((z - 0.2) / 0.16, 0.0), 1.0)
        r = 1.0 if k % 2 else 0.84
        rings.append((V(0, 0.016 + 0.008 * bend, z), 0.125 * r, 0.1 * r,
                      {"Hips": 1.0 - bend, "Spine1": bend} if bend < 1.0 else waist))
    body.hull("joint", rings, sides=10, square=2.4, caps=(False, False))
    # The chest: broad, rounded, painted, banded with steel where its two halves meet.
    body.hull("metal", [(V(0, 0.024, 0.335), 0.13, 0.105, waist), (V(0, 0.026, 0.398), 0.183, 0.15, chest)])
    body.hull("cape", [
        (V(0, 0.026, 0.375), 0.162, 0.132, chest), (V(0, 0.026, 0.42), 0.19, 0.155, chest),
        (V(0, 0.03, 0.52), 0.208, 0.168, chest), (V(0, 0.036, 0.6), 0.198, 0.158, chest),
        (V(0, 0.042, 0.65), 0.155, 0.125, chest), (V(0, 0.046, 0.668), 0.1, 0.09, chest),
    ], sides=16)
    # A stripe across it, a grille under it, a gauge that shines.
    front = lambda x, z, off: V(x, 0.03 - (0.166 + off) * (1.0 - abs(x / 0.21) ** 3) ** (1 / 3), z)
    for z0, z1, zone, off, x0, x1 in ((0.572, 0.594, "trim", 0.004, -0.16, 0.16), ):
        rows = [[front(x0 + (x1 - x0) * k / 8, z, off - (z - 0.572) * 0.25) for k in range(9)] for z in (z0, z1)]
        body.surface(zone, rows, [chest] * 2)
    body.block("joint", V(0.06, -0.139, 0.46), (0.115, 0.012, 0.1), chest, bevel=0.0)
    for k in range(4):
        body.block("metal", V(0.06, -0.146, 0.424 + 0.024 * k), (0.108, 0.014, 0.011), chest, bevel=0.0,
                   turn=Matrix.Rotation(0.5, 3, "X"))
    body.disc("metal", V(-0.075, -0.125, 0.49), V(-0.075, -0.152, 0.49), 0.042, chest, sides=10)
    body.disc("visor", V(-0.075, -0.15, 0.49), V(-0.075, -0.1545, 0.49), 0.026, chest, sides=10)
    body.block("joint", V(-0.07, -0.157, 0.495), (0.006, 0.004, 0.03), chest, bevel=0.0,
               turn=Matrix.Rotation(0.7, 3, "Y"))
    body.block("trim", V(-0.075, -0.139, 0.425), (0.075, 0.012, 0.025), chest, bevel=0.0)
    # The straps of what it carries on its back.
    for s in (1, -1):
        body.tube("cloth", [
            (V(0.118 * s, -0.128, 0.42), 0.018, 0.012, chest), (V(0.118 * s, -0.137, 0.53), 0.018, 0.012, chest),
            (V(0.112 * s, -0.108, 0.622), 0.018, 0.012, chest), (V(0.1 * s, -0.02, 0.672), 0.018, 0.012, chest),
            (V(0.1 * s, 0.09, 0.655), 0.018, 0.012, chest), (V(0.1 * s, 0.17, 0.58), 0.018, 0.012, chest),
        ], X, sides=4, caps=(False, False))
    body.block("metal", V(0, 0.225, 0.5), (0.25, 0.1, 0.24), chest, bevel=0.022)
    body.block("cape", V(0, 0.28, 0.5), (0.17, 0.03, 0.17), chest, bevel=0.012)
    body.block("trim", V(0, 0.296, 0.545), (0.12, 0.006, 0.02), chest, bevel=0.0)
    for s in (1, -1):
        body.disc("metal", V(0.148 * s, 0.215, 0.385), V(0.148 * s, 0.215, 0.625), 0.034, chest, sides=8, bevel=0.01)
        body.disc("trim", V(0.148 * s, 0.215, 0.5), V(0.148 * s, 0.215, 0.53), 0.0365, chest, sides=8)
        # A cable from each battery to the helmet.
        body.tube("joint", [
            (V(0.148 * s, 0.215, 0.62), 0.012, 0.012, chest), (V(0.142 * s, 0.205, 0.69), 0.012, 0.012, chest),
            (V(0.115 * s, 0.17, 0.745), 0.012, 0.012, {"Spine2": 0.5, "Head": 0.5}),
            (V(0.085 * s, 0.11, 0.79), 0.012, 0.012, {"Head": 1.0}),
        ], X, sides=5, caps=(False, False))


def head(body):
    on, neck = {"Head": 1.0}, {"Neck": 1.0}
    body.disc("metal", V(0, 0.045, 0.655), V(0, 0.045, 0.69), 0.098, {"Spine2": 1.0}, sides=12)
    body.hull("joint", [
        (V(0, 0.045, 0.68), 0.066, 0.066, neck), (V(0, 0.043, 0.7), 0.078, 0.078, neck),
        (V(0, 0.04, 0.715), 0.066, 0.066, neck), (V(0, 0.035, 0.73), 0.078, 0.078, neck),
        (V(0, 0.03, 0.75), 0.066, 0.066, on),
    ], sides=10, square=2.0, caps=(False, False))
    # The helmet: a rounded shell, wider at the brow than at the jaw.
    shell = [
        (0.738, 0.018, 0.07, 0.085), (0.755, 0.012, 0.098, 0.112), (0.8, 0.004, 0.116, 0.134),
        (0.87, 0.0, 0.127, 0.146), (0.93, 0.002, 0.12, 0.138), (0.975, 0.008, 0.092, 0.106),
        (0.998, 0.012, 0.05, 0.06),
    ]
    body.hull("cape", [(V(0, y, z), w, d, on) for z, y, w, d in shell], sides=16, square=2.7)

    def around(turn, z, off):
        """The helmet's surface `turn` degrees from its front."""
        for low, high in zip(shell, shell[1:]):
            if z <= high[0]:
                break
        t = (z - low[0]) / (high[0] - low[0])
        y, w, d = (a + (b - a) * t for a, b in zip(low[1:], high[1:]))
        c, s = math.cos(math.radians(turn)), math.sin(math.radians(turn))
        bulge = lambda v: math.copysign(abs(v) ** (2.0 / 2.7), v)
        return V(bulge(s) * (w + off), y - bulge(c) * (d + off), z)

    def band(zone, turns, heights, off):
        # From above down, left to right as seen from the front: outwards.
        rows = [[around(t, z, o) for t in turns] for z, o in zip(heights, off)]
        body.surface(zone, rows, [on] * len(rows))

    turns = [-84 + 21 * k for k in range(9)]
    # The dark frame, the light in it, the brow over it.
    band("joint", turns, (0.818, 0.822, 0.902, 0.906), (0.0, 0.007, 0.007, 0.0))
    band("visor", turns[1:-1], (0.842, 0.845, 0.878, 0.881), (0.006, 0.0115, 0.0115, 0.006))
    band("metal", [-92 + 184 * k / 8 for k in range(9)], (0.9, 0.904, 0.918, 0.926), (0.0, 0.022, 0.02, 0.0))
    # A crest along the crown, a stripe beside it.
    body.tube("metal", [(V(0, -0.128, 0.93), 0.013, 0.014, on), (V(0, -0.095, 0.98), 0.013, 0.014, on),
                        (V(0, 0.0, 1.004), 0.013, 0.014, on), (V(0, 0.09, 0.985), 0.013, 0.014, on),
                        (V(0, 0.138, 0.92), 0.013, 0.014, on)], X, sides=4, caps=(True, True))
    # The jaw's vents, and what it speaks through.
    body.block("metal", V(0, -0.125, 0.775), (0.1, 0.03, 0.05), on, taper=1.12, bevel=0.008)
    for k in (-1, 0, 1):
        body.block("joint", V(0.026 * k, -0.142, 0.777), (0.012, 0.006, 0.034), on, bevel=0.0)
    for s in (1, -1):
        body.disc("metal", V(0.112 * s, 0.012, 0.858), V(0.145 * s, 0.012, 0.858), 0.044, on, sides=10, bevel=0.009)
        body.disc("joint", V(0.143 * s, 0.012, 0.858), V(0.149 * s, 0.012, 0.858), 0.024, on, sides=8)
    # An aerial, and a lamp on the other side.
    body.disc("joint", V(0.135, 0.03, 0.89), V(0.139, 0.055, 1.06), 0.0045, on, sides=4)
    body.disc("visor", V(0.139, 0.055, 1.055), V(0.1395, 0.0575, 1.073), 0.009, on, sides=5)
    body.disc("metal", V(-0.13, -0.02, 0.92), V(-0.132, -0.075, 0.918), 0.026, on, sides=7)
    body.disc("visor", V(-0.132, -0.074, 0.918), V(-0.132, -0.079, 0.918), 0.018, on, sides=8)


def arm(body, s, side, at):
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    socket, upper, lower, hand = ({side + bone: 1.0} for bone in ("Shoulder", "Arm", "ForeArm", "Hand"))
    out = X * s
    body.disc("joint", shoulder - out * 0.05, shoulder + out * 0.045, 0.058, socket, sides=8)
    # The shoulder's plate: a dome over it, its edge in steel, a stripe.
    dome = [(-0.015, 0.05), (0.02, 0.086), (0.06, 0.092), (0.095, 0.08), (0.112, 0.045)]
    rings = [(shoulder + out * (x - 0.045) + Z * 0.014, r, r * 1.02, upper) for x, r in dome]
    body.tube("cape", rings, Y, sides=10, caps=(True, True))
    body.tube("trim", [(shoulder + out * x + Z * 0.014, r, r * 1.02, upper) for x, r in ((0.0, 0.0915), (0.018, 0.0945))],
              Y, sides=10, caps=(False, False))
    # The upper arm: a steel core, its ram beside it.
    a, b = shoulder + out * 0.05, elbow - out * 0.03
    body.tube("metal", [(a, 0.05, 0.05, upper), (a.lerp(b, 0.5), 0.046, 0.046, upper),
                        (a.lerp(b, 0.55), 0.038, 0.038, upper), (b, 0.038, 0.038, upper)], Y, sides=8)
    body.disc("joint", a + Z * -0.045 + out * 0.03, b + Z * -0.04, 0.011, upper, sides=4)
    # The elbow: a pin across a fork.
    body.disc("joint", elbow - Y * 0.044, elbow + Y * 0.044, 0.042, lower, sides=8)
    body.disc("metal", elbow - Y * 0.052, elbow + Y * 0.052, 0.024, lower, sides=6)
    # The forearm: thick, painted outside, ribbed inside, cuffed.
    p = lambda t: elbow.lerp(wrist, t)
    body.tube("metal", [(p(0.08), 0.034, 0.036, lower), (p(0.24), 0.048, 0.05, lower), (p(0.72), 0.046, 0.044, lower),
                        (p(0.86), 0.038, 0.036, lower)], Y, sides=8)
    body.tube("cape", [(p(0.17) + Z * 0.012, 0.045, 0.046, lower), (p(0.26) + Z * 0.012, 0.057, 0.054, lower),
                       (p(0.62) + Z * 0.012, 0.054, 0.05, lower), (p(0.7) + Z * 0.012, 0.046, 0.042, lower)],
              Y, sides=8)
    body.tube("trim", [(p(0.5) + Z * 0.012, 0.0565, 0.0528, lower), (p(0.57) + Z * 0.012, 0.0555, 0.0518, lower)],
              Y, sides=8)
    body.tube("joint", [(p(0.84), 0.034, 0.034, lower), (p(0.88), 0.041, 0.041, lower), (p(0.92), 0.034, 0.034, lower),
                        (p(0.96), 0.041, 0.041, hand), (p(1.0), 0.034, 0.034, hand)], Y, sides=8, caps=(False, False))
    # The hand, its fingers closed round what it holds: 8 cm ahead of the wrist, 3 cm under the palm.
    w = lambda along, across, down: wrist + out * along + Y * across - Z * down
    body.block("metal", w(0.052, 0.0, -0.004), (0.09, 0.098, 0.042), hand, bevel=0.01)
    body.block("cape", w(0.05, 0.002, -0.029), (0.064, 0.076, 0.014), hand)
    joints = [(0.092, -0.002), (0.129, 0.012), (0.131, 0.05), (0.1, 0.07)]
    trigger = [(0.092, -0.002), (0.134, 0.006), (0.158, 0.026), (0.15, 0.054)]
    for k, across in enumerate((-0.037, -0.0125, 0.0125, 0.036)):
        path = trigger if k == 0 else joints
        r = 0.0135 if k < 3 else 0.0122
        rings = [(w(along, across, down), r * (1.0 - 0.09 * n), r * (1.0 - 0.09 * n), hand)
                 for n, (along, down) in enumerate(path)]
        body.tube("metal", rings, Y, sides=4, caps=(False, True))
    thumb = [w(0.03, -0.05, 0.006), w(0.066, -0.066, 0.03), w(0.1, -0.055, 0.052)]
    body.tube("metal", [(point, r, r, hand) for point, r in zip(thumb, (0.018, 0.0155, 0.0125))], Z, sides=4)


def leg(body, s, side, at, sole):
    hip, knee, ankle, ball = (at(side + bone) for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    body.disc("joint", hip - X * 0.05, hip + X * 0.055, 0.066, thigh, sides=8)
    p = lambda t: hip.lerp(knee, t)
    # The thigh: a steel core, a painted plate over its front and its side.
    body.tube("metal", [(p(0.06), 0.06, 0.066, thigh), (p(0.3), 0.066, 0.072, thigh), (p(0.6), 0.055, 0.06, thigh),
                        (p(0.64), 0.044, 0.046, thigh), (p(0.95), 0.042, 0.044, thigh)], X, sides=8)
    body.block("cape", p(0.36) + V(0.012 * s, -0.056, 0), (0.105, 0.045, 0.24), thigh, bevel=0.014, taper=1.15,
               turn=Matrix.Rotation(0.3 * s, 3, "Z"))
    body.disc("joint", p(0.55) + Y * 0.05, p(0.98) + Y * 0.05, 0.012, thigh, sides=4)
    # The knee: a pin, and its cap.
    body.disc("joint", knee - X * 0.052, knee + X * 0.052, 0.05, shin, sides=8)
    body.disc("metal", knee - X * 0.06, knee + X * 0.06, 0.028, shin, sides=6)
    body.block("cape", knee + V(0, -0.056, 0.008), (0.09, 0.036, 0.115), shin, bevel=0.013, taper=0.8)
    q = lambda t: knee.lerp(ankle, t)
    # The shin: a greave in front, a ram behind, a cuff over the boot.
    body.tube("metal", [(q(0.08), 0.042, 0.046, shin), (q(0.25), 0.054, 0.06, shin), (q(0.55), 0.05, 0.056, shin),
                        (q(0.8), 0.042, 0.046, shin), (q(0.96), 0.04, 0.044, shin)], X, sides=8)
    body.block("cape", q(0.42) + V(0, -0.046, 0), (0.088, 0.045, 0.24), shin, bevel=0.014, taper=1.2)
    body.block("trim", q(0.62) + V(0, -0.0695, 0), (0.05, 0.004, 0.03), shin, bevel=0.0)
    body.disc("metal", q(0.2) + Y * 0.062, q(0.55) + Y * 0.062, 0.019, shin, sides=6)
    body.disc("joint", q(0.5) + Y * 0.062, q(0.95) + Y * 0.05, 0.009, shin, sides=4)
    body.disc("joint", ankle - X * 0.045, ankle + X * 0.045, 0.044, foot, sides=7)
    # The boot: a steel upper, a cap, a thick sole of rubber, cut under the toes.
    ahead = Vector((ball.x - ankle.x, ball.y - ankle.y, 0)).normalized()
    turn = Matrix.Rotation(math.atan2(ahead.x, -ahead.y), 3, "Z")
    heel = V(ankle.x, ankle.y, sole)
    f = lambda along, up: heel + ahead * along + Z * up
    body.block("metal", f(0.035, 0.078), (0.108, 0.175, 0.085), foot, turn=turn, bevel=0.018, taper=0.78)
    body.block("cape", f(0.155, 0.055), (0.118, 0.12, 0.065), toes, turn=turn, bevel=0.022, taper=0.82)
    body.block("joint", f(0.03, 0.018), (0.122, 0.2, 0.036), foot, turn=turn, bevel=0.0)
    body.block("joint", f(0.18, 0.018), (0.126, 0.095, 0.036), toes, turn=turn, bevel=0.0)


def main():
    armature, unit, at = open_armature()
    body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
    torso(body)
    head(body)
    # Where the clips have the ground.
    sole = at("LeftToe_End").z - 0.02
    for s, side in ((1, "Left"), (-1, "Right")):
        arm(body, s, side, at)
        leg(body, s, side, at, sole)
    bake_shade(body, reach=0.2, alpha=0.0)
    export(body, armature, "robot", angle=38, metres=0.45)


main()
