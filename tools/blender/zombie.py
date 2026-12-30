"""Builds the zombies on the character's skeleton: crates/client/assets/models/characters/zombie.glb.

The machines that kept the metro before the players' series, never switched off: a tin chest with its front
plate torn away, a waist down to its column and its cables, thin limbs of rods and rams, a jaw fallen open
on its hinge, fingers worn to claws. What tells them from a player's robot in the dark is that they are gaunt
where it is round, see-through where it is plated, and look out of one small red eye, the other torn out,
where it has a bar of light.

Its materials are zones the game colours (`outfits::zombie`): `paint` what is left of their enamel, `rust` what
it has come off, `steel` the frame, the rams, the claws, `dark` rubber and what is hollow, `wire` the cables,
`gaze` the eye, and what each of its looks has on its head, which the game shows one of: `head0` its wires torn
out, `head1` a lamp's shade and its cage, `head2` a box of fins, its flap hanging.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/zombie.py
"""

import math
import sys
from pathlib import Path

from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import X, Y, Z, Body, bake_shade, corrode, export, open_armature  # noqa: E402

ZONES = ["paint", "rust", "steel", "dark", "wire", "gaze", "head0", "head1", "head2"]

# The trunk, from the hips up: height, how far back its middle is, half its width and half its depth.
TRUNK = [
    (0.05, 0.012, 0.125, 0.09), (0.16, 0.012, 0.125, 0.085), (0.27, 0.02, 0.098, 0.066),
    (0.36, 0.026, 0.13, 0.095), (0.47, 0.034, 0.172, 0.13), (0.56, 0.046, 0.174, 0.13),
    (0.62, 0.058, 0.15, 0.11), (0.665, 0.06, 0.085, 0.075),
]
# The bones it follows, by height: a point between two follows both.
SPINE = [(0.145, "Hips"), (0.249, "Spine"), (0.37, "Spine1"), (0.509, "Spine2")]


def V(x, y, z):
    return Vector((x, y, z))


def turned(angle, axis):
    return Matrix.Rotation(angle, 3, axis)


def trunk(z):
    z = min(max(z, TRUNK[0][0]), TRUNK[-1][0])
    for low, high in zip(TRUNK, TRUNK[1:]):
        if z <= high[0]:
            t = (z - low[0]) / (high[0] - low[0])
            return [a + (b - a) * t for a, b in zip(low[1:], high[1:])]


def around(turn, z, off=0.0):
    """The point of the trunk's shell `turn` degrees from its front, towards its left, `off` out of it: a box
    with round corners, as sheet metal is bent."""
    back, width, depth = trunk(z)
    t = math.radians(turn)
    bulge = lambda v: math.copysign(abs(v) ** 0.68, v)
    return V(bulge(math.sin(t)) * (width + off), back - bulge(math.cos(t)) * (depth + off), z)


def spine(z):
    if z <= SPINE[0][0]:
        return {"Hips": 1.0}
    for (low, below), (high, above) in zip(SPINE, SPINE[1:]):
        if z <= high:
            t = (z - low) / (high - low)
            return {below: 1.0 - t, above: t}
    return {"Spine2": 1.0}


def cable(body, zone, points, radius=0.0095, frayed=False):
    """A cable through `points`: (where, the bones it follows). `frayed`, its strands come out of its end."""
    body.tube(zone, [(at, radius, radius, follows) for at, follows in points], (X + Y * 0.3 + Z * 0.2).normalized(),
              sides=4, caps=(False, False))
    if frayed:
        end, follows = points[-1]
        along = (end - points[-2][0]).normalized()
        for k in range(3):
            lean = turned(2.1 * k, "Z") @ X * 0.018
            body.spike("steel", [end - along * 0.004, end + along * 0.032 + lean], 0.0045, follows, sides=3)


def sheet(body, turns, tops, hems, rows, weights, off):
    """A plate of the trunk's shell, from `tops` down to `hems` (one for each of `turns`): its enamel, and the
    dark of its inside."""
    outer, inner = [], []
    for k in range(rows):
        t = k / (rows - 1)
        heights = [top + (hem - top) * t for top, hem in zip(tops, hems)]
        outer.append([around(turn, z, off) for turn, z in zip(turns, heights)])
        inner.append([around(turn, z, off - 0.007) for turn, z in zip(turns, heights)][::-1])
    follows = [weights(sum(p.z for p in row) / len(row)) for row in outer]
    body.surface("paint", outer, follows, tones=[(0.75,)] + [(1.0,)] * (rows - 2) + [(0.6,)])
    body.surface("dark", inner, follows)


def torso(body):
    hips, chest = {"Hips": 1.0}, {"Spine2": 1.0}
    # The pelvis: a rusted casting, the plate over it hanging by one bolt.
    body.hull("rust", [(V(0, 0.012, -0.01), 0.06, 0.055, hips), (V(0, 0.012, 0.05), 0.122, 0.085, hips),
                       (V(0, 0.012, 0.125), 0.13, 0.09, hips), (V(0, 0.012, 0.16), 0.085, 0.07, hips)], sides=10)
    body.block("paint", V(0.022, -0.094, 0.05), (0.13, 0.014, 0.16), hips, bevel=0.0, taper=1.25, turn=turned(0.3, "Y"))
    body.block("paint", V(0, 0.112, 0.055), (0.16, 0.016, 0.13), hips, bevel=0.0, taper=1.2, turn=turned(-0.08, "Y"))
    body.disc("steel", V(-0.03, -0.098, 0.115), V(-0.03, -0.108, 0.112), 0.011, hips, sides=6)
    # The waist: a column of vertebrae, a ram beside it, the cables that run up it, one of them torn.
    body.tube("dark", [(V(0, 0.03, z), 0.02, 0.02, spine(z)) for z in (0.14, 0.2, 0.26, 0.32, 0.4)], X, sides=5,
              caps=(False, False))
    for k in range(5):
        z = 0.17 + 0.042 * k
        body.disc("steel", V(0, 0.03, z), V(0, 0.032, z + 0.024), 0.046 - 0.003 * (k % 2), spine(z + 0.012), sides=7)
    for x, y, zone, bulge in ((0.062, -0.012, "wire", 0.022), (0.03, -0.034, "dark", 0.03), (-0.05, -0.028, "wire", 0.016),
                              (-0.072, 0.03, "dark", 0.02)):
        out = V(x, y, 0).normalized() * bulge
        cable(body, zone, [(V(x, y, 0.135), hips), (V(x, y, 0.21) + out, spine(0.21)),
                           (V(x, y, 0.3) + out * 0.7, spine(0.3)), (V(x, y + 0.01, 0.4), spine(0.4))], 0.0115)
    a = around(24, 0.41, -0.03)
    cable(body, "wire", [(a, chest), (a + V(0.0, -0.035, -0.07), spine(0.34)), (a + V(0.016, -0.05, -0.17), spine(0.24)),
                         (a + V(0.0, -0.035, -0.26), hips)], 0.011, frayed=True)
    # What is left of its belly's shell: a strip round its right side and its back.
    sheet(body, (150, 180, 208, 236, 262, 288, 306), (0.4,) * 7, (0.3, 0.2, 0.17, 0.24, 0.19, 0.27, 0.33), 4, spine, 0.004)
    # The chest: a shell of tin round all of it but its left side, where the plate is gone.
    turns = (62, 84, 106, 130, 155, 180, 205, 230, 254, 276, 298, 320, 340, 356)
    sheet(body, turns, (0.64,) * 14, (0.37, 0.39, 0.38, 0.375, 0.37, 0.37, 0.37, 0.37, 0.37, 0.375, 0.37, 0.37, 0.385, 0.37), 6,
          lambda z: chest if z > 0.4 else {"Spine1": 0.4, "Spine2": 0.6}, 0.012)
    body.hull("rust", [(V(0, 0.055, 0.63), 0.162, 0.123, chest), (V(0, 0.056, 0.652), 0.14, 0.106, chest),
                       (V(0, 0.058, 0.672), 0.075, 0.07, chest)], sides=12, caps=(True, True))
    # Its inside, the hoops that held the plate, one of them sprung, and the cables behind them.
    body.hull("dark", [(V(0, 0.034, 0.375), 0.095, 0.07, chest), (V(0, 0.036, 0.47), 0.115, 0.082, chest),
                       (V(0, 0.05, 0.62), 0.11, 0.08, chest)], sides=8)
    for z, turns, off in ((0.59, (72, 48, 22, -6), 0.0), (0.53, (72, 48, 22, -6), 0.002), (0.47, (72, 50, 30), 0.0),
                          (0.415, (72, 48, 22, -6), 0.004)):
        rings = [(around(turn, z - 0.01 * k, off), 0.0105, 0.0105, chest) for k, turn in enumerate(turns)]
        if len(turns) == 3:
            rings.append((around(12, z - 0.05, 0.06), 0.008, 0.008, chest))
        body.tube("steel", rings, Z, sides=4, caps=(False, len(turns) == 3))
    for turn, lean, zone in ((58, -8, "wire"), (40, 6, "dark"), (33, -14, "wire"), (8, 9, "wire")):
        cable(body, zone, [(around(turn, 0.625, -0.02), chest), (around(turn + lean, 0.55, -0.014), chest),
                           (around(turn - lean * 0.4, 0.47, -0.016), chest), (around(turn, 0.385, -0.03), chest)], 0.009)
    # The edge the plate was torn from, peeled out.
    edge = [[around(-4, z, 0.012), around(4 + lift * 30, z - 0.01, 0.02 + lift), around(3, z - 0.02, 0.02 + lift * 2.0)]
            for z, lift in ((0.61, 0.006), (0.55, 0.02), (0.48, 0.05), (0.42, 0.022), (0.385, 0.004))]
    body.surface("paint", edge, [chest] * 5, both=True, tones=[(0.8, 0.9, 0.6)])
    # On the other side, a dead gauge, bolts, a slotted vent.
    at = around(-32, 0.545, 0.008)
    body.disc("steel", at, at - Y * 0.02, 0.034, chest, sides=9)
    body.disc("dark", at - Y * 0.019, at - Y * 0.022, 0.025, chest, sides=8)
    for turn, z in ((-14, 0.615), (-52, 0.6), (-48, 0.4), (240, 0.6)):
        at = around(turn, z, 0.014)
        body.block("steel", at, (0.015, 0.015, 0.015), chest, bevel=0.0)
    for k in range(3):
        body.block("dark", around(-34, 0.475 - 0.024 * k, 0.012), (0.085, 0.01, 0.011), chest, bevel=0.0, turn=turned(-0.25, "Z"))
    # Down its back, louvres, the spine that comes through under the collar, and a cable torn from the neck.
    for k in range(3):
        body.block("dark", around(180, 0.565 - 0.044 * k, 0.012), (0.17, 0.012, 0.014), chest, bevel=0.0)
    for z in (0.655, 0.62):
        root = around(180, z, -0.01)
        body.disc("steel", root - Y * 0.02, root + Y * 0.034, 0.024, chest, sides=6)
    cable(body, "wire", [(V(0.05, 0.1, 0.69), {"Neck": 0.5, "Spine2": 0.5}), (V(0.09, 0.19, 0.64), chest),
                         (V(0.105, 0.205, 0.52), chest), (V(0.09, 0.2, 0.41), chest)], 0.011, frayed=True)


def head(body):
    on, neck, base = {"Head": 1.0}, {"Neck": 1.0}, {"Spine2": 1.0}
    # The neck: a rod and its rings, cables round it, nothing else.
    body.tube("dark", [(V(0, 0.055, 0.66), 0.03, 0.03, base), (V(0, 0.034, 0.72), 0.026, 0.026, neck),
                       (V(0, 0.012, 0.79), 0.028, 0.028, on)], X, sides=6, caps=(False, False))
    for z, y, follows in ((0.688, 0.046, {"Spine2": 0.5, "Neck": 0.5}), (0.72, 0.034, neck), (0.752, 0.024, {"Neck": 0.5, "Head": 0.5})):
        body.disc("steel", V(0, y, z), V(0, y - 0.004, z + 0.014), 0.044, follows, sides=7)
    for s, zone in ((1, "wire"), (-1, "dark")):
        cable(body, zone, [(V(0.05 * s, 0.03, 0.655), base), (V(0.066 * s, 0.012, 0.72), neck), (V(0.05 * s, 0.01, 0.79), on)], 0.0095)
    # The skull: a drum with a flattened face, a hoop round it, a seam over its crown.
    skull = [
        (0.79, -0.004, 0.058, 0.076), (0.806, -0.006, 0.07, 0.092), (0.86, -0.006, 0.081, 0.102),
        (0.905, -0.004, 0.083, 0.104), (0.955, -0.001, 0.074, 0.093), (0.985, 0.004, 0.044, 0.056),
    ]
    body.hull("paint", [(V(0, y, z), w, d, on) for z, y, w, d in skull], sides=12, square=2.6)
    body.hull("steel", [(V(0, -0.004, 0.898), 0.086, 0.107, on), (V(0, -0.004, 0.914), 0.086, 0.107, on)], sides=12, square=2.6,
              caps=(True, True))
    # The brow: a lip of sheet metal straight over both eyes, which keeps them in the dark, bent up at one end.
    body.block("rust", V(0.012, -0.118, 0.888), (0.125, 0.044, 0.013), on, bevel=0.0, turn=turned(0.1, "X"))
    body.block("rust", V(-0.066, -0.106, 0.895), (0.044, 0.044, 0.013), on, bevel=0.0, turn=turned(0.5, "Y"))
    # The eye that is left, deep in its rim; the other torn out, hanging from its socket by its wires.
    for s in (1, -1):
        eye = V(0.036 * s, -0.09, 0.853)
        body.tube("rust", [(eye, 0.031, 0.031, on), (eye - Y * 0.03, 0.029, 0.029, on), (eye - Y * 0.032, 0.023, 0.023, on),
                           (eye - Y * 0.0321, 0.021, 0.021, on)], X, sides=9, caps=(False, False))
        body.tube("dark", [(eye - Y * 0.01, 0.022, 0.022, on), (eye - Y * 0.031, 0.022, 0.022, on)], X, sides=9, caps=(False, True))
    body.disc("gaze", V(0.036, -0.12, 0.853), V(0.036, -0.126, 0.853), 0.0125, on, sides=7, bevel=0.0025)
    cable(body, "wire", [(V(-0.036, -0.106, 0.85), on), (V(-0.04, -0.142, 0.838), on), (V(-0.046, -0.136, 0.79), on)], 0.0055)
    body.disc("steel", V(-0.046, -0.137, 0.795), V(-0.047, -0.137, 0.764), 0.0165, on, sides=7)
    body.disc("dark", V(-0.047, -0.137, 0.7645), V(-0.047, -0.137, 0.762), 0.012, on, sides=7)
    # The upper jaw: a lip, what is left of a grille under it, its bars bent, broken or gone.
    body.block("rust", V(0, -0.092, 0.808), (0.1, 0.036, 0.022), on, bevel=0.0)
    body.hull("dark", [(V(0, -0.034, 0.69), 0.036, 0.046, on), (V(0, -0.035, 0.8), 0.05, 0.062, on)], sides=8, caps=(True, False))
    for z, lengths, w, d, y in ((0.802, (-0.03, -0.044, 0, -0.026, -0.05, -0.034, -0.018), 0.045, 0.06, -0.04),
                                (0.706, (0.02, 0, 0.034, 0.026, 0, 0.038, 0.016), 0.042, 0.052, -0.045)):
        for k, length in enumerate(lengths):
            if length:
                t = math.radians(-69 + 23 * k)
                at = V(math.sin(t) * w, y - math.cos(t) * d, z + length / 2)
                body.block("steel", at, (0.0075, 0.0075, abs(length)), on, bevel=0.0, turn=turned(t, "Z") @ turned(0.12 * (k % 3 - 1), "Y"))
    # The jaw, fallen open askew: a scoop of sheet metal, its arms back to the hinge, one ram still on it.
    lean = turned(0.09, "Y")
    jaw = [(V(0.004, -0.045, 0.71), 0.052, 0.064, on), (V(0.005, -0.045, 0.684), 0.05, 0.062, on), (V(0.006, -0.042, 0.664), 0.034, 0.046, on)]
    body.hull("rust", [(lean @ (at - V(0, 0, 0.7)) + V(0, 0, 0.7), w, d, f) for at, w, d, f in jaw[::-1]], sides=10, square=2.6,
              caps=(True, False))
    for s in (1, -1):
        hinge = V(0.074 * s, 0.006, 0.812)
        body.disc("steel", hinge - X * 0.012 * s, hinge + X * 0.018 * s, 0.022, on, sides=8)
        body.tube("steel", [(hinge, 0.009, 0.014, on), (V(0.066 * s, -0.004, 0.76), 0.008, 0.013, on),
                            (V(0.051 * s, -0.03, 0.698), 0.008, 0.013, on)], X, sides=4, caps=(False, False))
    body.disc("dark", V(-0.076, -0.05, 0.806), V(-0.06, -0.075, 0.7), 0.0065, on, sides=4)


def hats(body):
    on = {"Head": 1.0}
    # The crown torn open, its wires out of it.
    body.hull("head0", [(V(0.012, 0.004, 0.972), 0.052, 0.062, on), (V(0.012, 0.004, 0.992), 0.05, 0.06, on)], sides=8, caps=(False, True))
    for turn, length, rise in ((75, 0.11, 0.05), (120, 0.2, 0.025), (165, 0.17, 0.04), (200, 0.22, 0.02), (245, 0.13, 0.05), (290, 0.19, 0.03)):
        t = math.radians(turn)
        out = V(math.sin(t), -math.cos(t), 0)
        root = V(0.012, 0.004, 0.985) + V(out.x * 0.035, out.y * 0.045, 0)
        side = V(0, 0.0, 0.93) + V(out.x * 0.115, out.y * 0.14, 0)
        points = [root, root + out * 0.04 + Z * rise, side, side + out * 0.008 - Z * length]
        body.tube("head0", [(p, 0.0085, 0.0085, on) for p in points], Z.cross(out), sides=4, caps=(False, True))
    # A lamp's enamelled shade bolted on its crown, dented, the cage of its bulb over it, empty.
    tilt = turned(0.13, "X") @ turned(0.08, "Y")
    place = lambda p: tilt @ (p - V(0, 0, 0.92)) + V(0.004, 0.004, 0.935)
    shell = [(0.905, 0.0, 0.135, 0.15), (0.912, 0.0, 0.135, 0.15), (0.95, 0.002, 0.098, 0.11), (0.985, 0.004, 0.05, 0.056)]
    body.tube("head1", [(place(V(0, y, z)), w, d, on) for z, y, w, d in shell], X, sides=12, caps=(True, True))
    for k in range(4):
        out = turned(math.pi / 2 * k + 0.4, "Z") @ X
        body.tube("head1", [(place(V(0, 0.004, 0.975) + out * 0.04), 0.0065, 0.0065, on), (place(V(0, 0.004, 1.03) + out * 0.045), 0.0065, 0.0065, on),
                            (place(V(0, 0.004, 1.062)), 0.0065, 0.0065, on)], Z.cross(out), sides=4, caps=(False, False))
    ring = [place(V(math.cos(t) * 0.047, 0.004 + math.sin(t) * 0.047, 1.02)) for t in (2 * math.pi * k / 8 for k in range(9))]
    body.tube("head1", [(p, 0.0055, 0.0055, on) for p in ring], Z, sides=4, caps=(False, False))
    # A box of cooling fins, one flap hanging by its hinge.
    body.block("head2", V(0, 0.006, 0.965), (0.17, 0.2, 0.07), on, bevel=0.008)
    for k in range(5):
        body.block("head2", V(0, -0.064 + 0.035 * k, 1.014), (0.16, 0.011, 0.045), on, bevel=0.0, tone=0.8)
    body.block("head2", V(0.112, 0.01, 0.875), (0.01, 0.13, 0.15), on, bevel=0.0, turn=turned(-0.2, "Y") @ turned(0.12, "X"))
    body.block("head2", V(-0.09, 0.01, 0.925), (0.012, 0.12, 0.03), on, bevel=0.0)


def arm(body, s, side, at, plated):
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    socket, upper, lower, hand = ({side + bone: 1.0} for bone in ("Shoulder", "Arm", "ForeArm", "Hand"))
    p, q = lambda t: shoulder.lerp(elbow, t), lambda t: elbow.lerp(wrist, t)
    body.tube("steel", [(V(0.07 * s, 0.062, 0.62), 0.036, 0.036, {"Spine2": 1.0}), (shoulder.lerp(V(0.07 * s, 0.062, 0.62), 0.3), 0.032, 0.032, socket),
                        (shoulder, 0.03, 0.03, socket)], Y, sides=6, caps=(False, False))
    body.disc("dark", shoulder - Y * 0.05, shoulder + Y * 0.05, 0.046, socket, sides=8)
    body.disc("steel", shoulder - Y * 0.058, shoulder + Y * 0.058, 0.024, upper, sides=6)
    # The upper arm: a rusted tube, a ram under it, a cable that sags beside them.
    body.tube("rust", [(p(0.08), 0.034, 0.036, upper), (p(0.3), 0.04, 0.042, upper), (p(0.62), 0.037, 0.038, upper),
                       (p(0.66), 0.027, 0.027, upper), (p(0.96), 0.026, 0.026, upper)], Y, sides=7)
    body.disc("steel", p(0.15) - Z * 0.045, p(0.9) - Z * 0.036, 0.0105, upper, sides=4)
    cable(body, "wire" if plated else "dark", [(p(0.02) + Y * 0.05, socket), (p(0.4) + V(0, 0.062, -0.02), upper), (p(0.9) + V(0, 0.05, -0.012), upper),
                                               (q(0.18) + V(0, 0.034, -0.01), lower)], 0.0095)
    if plated:
        # The one shoulder that kept its plate: a dented dome.
        dome = [(-0.03, 0.05), (0.0, 0.082), (0.035, 0.088), (0.07, 0.074), (0.084, 0.04)]
        body.tube("paint", [(shoulder + out * x + Z * 0.014, r, r * 1.04, upper) for x, r in dome], Y, sides=9, caps=(True, True))
    else:
        for y, length in ((-0.03, 0.13), (0.0, 0.17), (0.028, 0.1)):
            root = shoulder + V(0.02 * s, y, 0.04)
            cable(body, "wire", [(root, upper), (root + V(0.04 * s, y * 0.5, 0.032), upper), (root + V(length * s, y * 0.8, -0.005), upper)],
                  0.0075, frayed=y == 0.0)
    # The elbow: a pin across a fork.
    body.disc("dark", elbow - Y * 0.036, elbow + Y * 0.036, 0.036, lower, sides=8)
    body.disc("steel", elbow - Y * 0.046, elbow + Y * 0.046, 0.019, lower, sides=5)
    if plated:
        body.tube("steel", [(q(0.08), 0.022, 0.022, lower), (q(0.96), 0.02, 0.02, lower)], Y, sides=6)
        body.tube("paint", [(q(0.14), 0.04, 0.042, lower), (q(0.22), 0.05, 0.05, lower), (q(0.5), 0.049, 0.047, lower), (q(0.74), 0.042, 0.04, lower)],
                  Y, sides=8, caps=(True, True), ragged=(0.0, 0.03, 0.045, 0.0, -0.03, -0.02))
    else:
        # The other forearm is bare: two rods, a ram between them, a cable wound round.
        for y in (0.022, -0.022):
            body.disc("steel" if y > 0 else "rust", q(0.06) + Y * y, q(0.95) + Y * y * 0.8, 0.0115, lower, sides=5)
        body.disc("rust", q(0.5) - Z * 0.004, q(0.62) - Z * 0.004, 0.034, lower, sides=7)
        body.disc("dark", q(0.12) - Z * 0.022, q(0.55) - Z * 0.02, 0.012, lower, sides=5)
        coil = [(q(0.16 + 0.1 * k) + V(0, math.cos(2.2 * k) * 0.036, math.sin(2.2 * k) * 0.03), lower) for k in range(8)]
        cable(body, "wire", coil, 0.0065)
    body.disc("dark", wrist - Y * 0.026, wrist + Y * 0.026, 0.024, hand, sides=6)
    # The hand: a plate, and fingers worn to claws, hooked and spread.
    body.block("steel", wrist + V(0.05 * s, 0.0, 0.0), (0.075, 0.084, 0.026), hand, bevel=0.0, taper=0.85)
    body.block("rust", wrist + V(0.05 * s, 0.0, 0.016), (0.055, 0.06, 0.012), hand, bevel=0.0)
    fingers = {side + "Hand": 0.6, side + "HandIndex1": 0.4}
    for spread, length in ((-0.036, 0.95), (-0.012, 1.08), (0.013, 1.0), (0.037, 0.84)):
        root = wrist + V(0.08 * s, spread, 0.0)
        knuckle = root + V(0.045 * s, spread * 0.5, 0.008) * length
        nail = root + V(0.084 * s, spread * 0.75, -0.014) * length
        body.disc("steel", root, knuckle, 0.0095, fingers, sides=4)
        body.spike("steel", [knuckle, nail, root + V(0.108 * s, spread * 0.8, -0.055) * length], 0.0115, fingers, tones=[(0.9,), (0.8,), (1.0,)])
    root = wrist + V(0.035 * s, -0.036, -0.004)
    body.spike("steel", [root, root + V(0.034 * s, -0.036, -0.014), root + V(0.066 * s, -0.038, -0.04)], 0.0135, hand)


def leg(body, s, side, at, sole, plated):
    hip, knee, ankle, ball = (at(side + bone) for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    p, q = lambda t: hip.lerp(knee, t), lambda t: knee.lerp(ankle, t)
    body.disc("dark", hip - X * 0.045, hip + X * 0.05, 0.055, thigh, sides=8)
    body.disc("steel", hip + X * 0.045 * s, hip + X * 0.062 * s, 0.03, thigh, sides=6)
    # The thigh: a rusted tube down to a rod, its ram behind.
    body.tube("rust", [(p(0.04), 0.044, 0.05, thigh), (p(0.25), 0.056, 0.062, thigh), (p(0.55), 0.05, 0.054, thigh),
                       (p(0.6), 0.033, 0.035, thigh), (p(0.97), 0.031, 0.033, thigh)], X, sides=8)
    body.disc("steel", p(0.3) + Y * 0.062, p(0.6) + Y * 0.058, 0.019, thigh, sides=6)
    body.disc("dark", p(0.58) + Y * 0.058, p(1.0) + Y * 0.042, 0.01, thigh, sides=4)
    if plated:
        body.block("paint", p(0.34) + V(0.012 * s, -0.058, 0), (0.1, 0.02, 0.22), thigh, bevel=0.0, taper=1.2,
                   turn=turned(0.25 * s, "Z") @ turned(0.07, "Y"))
    else:
        cable(body, "wire", [(p(-0.06) + V(0.02 * s, -0.05, 0), {"Hips": 1.0}), (p(0.3) + V(0.045 * s, -0.072, 0), thigh),
                             (p(0.8) + V(0.03 * s, -0.052, 0), thigh), (q(0.16) + V(0.024 * s, -0.04, 0), shin)], 0.0105)
    body.disc("dark", knee - X * 0.042, knee + X * 0.042, 0.043, shin, sides=8)
    body.disc("steel", knee - X * 0.052, knee + X * 0.052, 0.024, shin, sides=5)
    ahead = V(ball.x - ankle.x, ball.y - ankle.y, 0).normalized()
    over, heel = ahead.cross(Z), V(ankle.x, ankle.y, sole)
    face = turned(math.atan2(ahead.x, -ahead.y), "Z")
    f = lambda along, up: heel + ahead * along + Z * up
    body.disc("dark", ankle - X * 0.036, ankle + X * 0.036, 0.034, foot, sides=6)
    if plated:
        body.block("rust", knee + V(0, -0.05, 0.004), (0.078, 0.026, 0.1), shin, bevel=0.0, taper=0.8)
        body.tube("rust", [(q(0.08), 0.036, 0.04, shin), (q(0.3), 0.044, 0.05, shin), (q(0.95), 0.034, 0.038, shin)], X, sides=8)
        body.block("paint", q(0.45) + V(0, -0.045, 0), (0.084, 0.024, 0.26), shin, bevel=0.0, taper=1.2, turn=turned(-0.05, "Y"))
        body.block("rust", f(0.04, 0.066), (0.094, 0.17, 0.08), foot, turn=face, bevel=0.012, taper=0.75)
        body.block("paint", f(0.155, 0.046), (0.104, 0.11, 0.056), toes, turn=face, bevel=0.014, taper=0.8)
        body.block("dark", f(0.03, 0.012), (0.106, 0.19, 0.024), foot, turn=face, bevel=0.0)
        body.block("dark", f(0.175, 0.012), (0.108, 0.09, 0.024), toes, turn=face, bevel=0.0)
    else:
        # The other shin is bare: two struts, the ram that works the ankle, a foot without its boot.
        for x in (0.022, -0.022):
            body.disc("rust" if x > 0 else "steel", q(0.05) + X * x, q(0.98) + X * x * 0.8, 0.0125, shin, sides=5)
        body.disc("steel", q(0.12) + Y * 0.036, q(0.5) + Y * 0.036, 0.018, shin, sides=6)
        body.disc("dark", q(0.48) + Y * 0.036, q(0.95) + Y * 0.034, 0.009, shin, sides=4)
        body.disc("rust", q(0.52) - Y * 0.012, q(0.6) - Y * 0.012, 0.038, shin, sides=7)
        body.tube("steel", [(ankle, 0.024, 0.03, foot), (f(-0.005, 0.06), 0.02, 0.026, foot)], X, sides=5, caps=(False, False))
        body.block("steel", f(-0.02, 0.026), (0.058, 0.07, 0.044), foot, turn=face, bevel=0.0, taper=0.8)
        for spread in (-0.026, 0.026):
            body.disc("steel" if spread > 0 else "rust", f(-0.01, 0.045) + over * spread * 0.5, f(0.15, 0.026) + over * spread, 0.013, foot, sides=5)
        body.disc("dark", f(0.15, 0.024) - over * 0.046, f(0.15, 0.024) + over * 0.046, 0.018, toes, sides=6)
        for spread in (-0.034, 0.0, 0.034):
            root = f(0.15, 0.02) + over * spread
            body.spike("steel", [root, root + ahead * 0.05 + Z * 0.01, root + ahead * 0.085 - Z * 0.014], 0.0135, toes)


def main():
    armature, unit, at = open_armature()
    body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
    torso(body)
    head(body)
    # Where the clips have the ground.
    sole = at("LeftToe_End").z - 0.012
    for s, side in ((1, "Left"), (-1, "Right")):
        arm(body, s, side, at, plated=s > 0)
        leg(body, s, side, at, sole, plated=s > 0)
    corrode(body, "paint", "rust")
    bake_shade(body, reach=0.2, alpha=0.0)
    hats(body)
    for vert in body.bm.verts:
        vert[body.shade][3] = 0.0
    export(body, armature, "zombie", angle=38, metres=0.5)


if __name__ == "__main__":
    main()
