"""Builds the zombies on the character's skeleton: crates/client/assets/models/characters/zombie.glb.

Those who worked in the metro, months later: a starved body in what is left of a quilted railway jacket,
its front torn open over the ribs, a sleeve gone, one boot lost, the jaw hanging, the hands clawed. What
tells them apart from afar is a head that lolls forward out of a collar, and two dull points of light.

Its materials are zones the game colours (`outfits::zombie`): `skin`, `gore` (what is raw, wet), `bone`,
`dark` (the sockets, the mouth), `gaze`, `coat`, `lining`, `trousers`, `boots`, and what each of its looks
has on its head, which the game shows one of: `head0` hair, `head1` a miner's helmet, `head2` a fur hat.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/zombie.py
"""

import math
import sys
from pathlib import Path

from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import X, Y, Z, Body, bake_shade, export, open_armature  # noqa: E402

ZONES = ["skin", "gore", "bone", "dark", "gaze", "coat", "lining", "trousers", "boots", "head0", "head1", "head2"]

# The trunk, from the hips up: height, how far back its middle is, half its width and half its depth.
TRUNK = [
    (0.05, 0.012, 0.125, 0.09), (0.16, 0.012, 0.125, 0.085), (0.27, 0.02, 0.098, 0.066),
    (0.36, 0.026, 0.12, 0.088), (0.47, 0.034, 0.156, 0.118), (0.56, 0.046, 0.158, 0.116),
    (0.62, 0.058, 0.125, 0.092), (0.665, 0.06, 0.07, 0.065),
]
# The bones it follows, by height: a point between two follows both.
SPINE = [(0.145, "Hips"), (0.249, "Spine"), (0.37, "Spine1"), (0.509, "Spine2")]


def V(x, y, z):
    return Vector((x, y, z))


def trunk(z):
    z = min(max(z, TRUNK[0][0]), TRUNK[-1][0])
    for low, high in zip(TRUNK, TRUNK[1:]):
        if z <= high[0]:
            t = (z - low[0]) / (high[0] - low[0])
            return [a + (b - a) * t for a, b in zip(low[1:], high[1:])]


def around(turn, z, off=0.0):
    """The point of the trunk's surface `turn` degrees from its front, towards its left, `off` out of it."""
    back, width, depth = trunk(z)
    t = math.radians(turn)
    return V(math.sin(t) * (width + off), back - math.cos(t) * (depth + off), z)


def spine(z):
    if z <= SPINE[0][0]:
        return {"Hips": 1.0}
    for (low, below), (high, above) in zip(SPINE, SPINE[1:]):
        if z <= high:
            t = (z - low) / (high - low)
            return {below: 1.0 - t, above: t}
    return {"Spine2": 1.0}


def torso(body):
    body.tube("skin", [(V(0, trunk(z)[0], z), *trunk(z)[1:], spine(z)) for z, *_ in TRUNK], X, sides=10,
              caps=(False, False))
    # Its left side torn open: raw flesh, and the ribs over it.
    rows = [[around(turn, z, off * (0.007 + 0.004 * (k % 2))) for k, (turn, off) in
             enumerate(((-4, 0), (10, 1), (26, 1), (44, 1), (60, 1), (72, 0)))]
            for z in (0.32, 0.38, 0.45, 0.52)]
    body.surface("gore", rows, [spine(z) for z in (0.32, 0.38, 0.45, 0.52)],
                 tones=[(0.8, 0.5), (1.0, 0.7), (0.8, 1.0), (0.7, 0.9)])
    for z in (0.505, 0.455, 0.405, 0.355):
        for s, turns in ((1, (78, 50, 22, 0)), (-1, (84, 58, 34, 20))):
            sizes, sinks = (0.011, 0.0125, 0.0115, 0.006), (0.004, 0.011, 0.011, 0.0) if s > 0 else (0.0, 0.004, 0.004, -0.004)
            body.tube("bone" if s > 0 else "skin", [
                (around(s * turn, z - 0.012 * k, sink), size, size, spine(z))
                for k, (turn, size, sink) in enumerate(zip(turns, sizes, sinks))
            ], Z, sides=4, caps=(False, False))
    # The spine shows down the back, under the collar.
    for z in (0.63, 0.59, 0.55):
        root = around(180, z, -0.012)
        body.spike("skin", [root, root + V(0, 0.034, 0.006)], 0.02, spine(z))
    # What hangs out of the belly.
    a = around(18, 0.31, 0.0)
    body.tube("gore", [(a, 0.014, 0.014, spine(0.31)), (a + V(0.012, -0.03, -0.03), 0.017, 0.017, spine(0.28)),
                       (a + V(0.0, -0.028, -0.1), 0.014, 0.014, {"Hips": 1.0}),
                       (a + V(0.014, -0.02, -0.16), 0.007, 0.007, {"Hips": 1.0})], X, sides=5)


def head(body):
    on, neck = {"Head": 1.0}, {"Neck": 1.0}
    body.tube("skin", [
        (V(0, 0.062, 0.63), 0.075, 0.06, {"Spine2": 1.0}), (V(0, 0.05, 0.672), 0.047, 0.05, {"Spine2": 0.4, "Neck": 0.6}),
        (V(0, 0.034, 0.72), 0.042, 0.047, neck), (V(0, 0.012, 0.775), 0.045, 0.052, on),
    ], X, sides=8, caps=(False, False))
    for s in (1, -1):
        body.tube("skin", [(V(0.012 * s, 0.0, 0.652), 0.008, 0.008, {"Spine2": 1.0}),
                           (V(0.035 * s, -0.004, 0.715), 0.009, 0.009, neck),
                           (V(0.05 * s, 0.02, 0.78), 0.008, 0.008, on)], X, sides=4, caps=(False, False))
    # The skull, from its crown down to its upper jaw.
    skull = [
        (0.99, 0.006, 0.04, 0.05), (0.965, 0.0, 0.066, 0.084), (0.92, -0.004, 0.08, 0.103),
        (0.878, -0.008, 0.08, 0.104), (0.845, -0.01, 0.069, 0.091), (0.812, -0.016, 0.066, 0.086),
        (0.784, -0.026, 0.05, 0.07), (0.768, -0.03, 0.044, 0.062),
    ]
    body.tube("skin", [(V(0, y, z), w, d, on) for z, y, w, d in skull], X, sides=12, caps=(True, True))
    for s in (1, -1):
        # The brow, the socket under it, what still looks out of it, the cheek's bone, an ear.
        body.tube("skin", [(V(0.008 * s, -0.112, 0.866), 0.011, 0.01, on), (V(0.034 * s, -0.106, 0.873), 0.012, 0.011, on),
                           (V(0.066 * s, -0.066, 0.862), 0.011, 0.01, on)], Z, sides=5, caps=(True, True))
        eye = V(0.031 * s, -0.094, 0.846)
        body.tube("dark", [(eye + V(0.002 * s, 0.012, 0), 0.02, 0.0165, on), (eye + V(0, -0.0035, 0), 0.019, 0.0155, on)],
                  X, sides=7, caps=(False, True))
        body.tube("gaze", [(eye + V(0, 0, -0.001), 0.0062, 0.0062, on), (eye + V(0, -0.0075, -0.001), 0.0062, 0.0062, on)],
                  X, sides=5, caps=(False, True))
        body.tube("skin", [(V(0.02 * s, -0.094, 0.812), 0.008, 0.008, on), (V(0.05 * s, -0.076, 0.822), 0.012, 0.011, on),
                           (V(0.07 * s, -0.018, 0.836), 0.008, 0.009, on)], Z, sides=4, caps=(True, True))
        body.block("skin", V(0.081 * s, 0.012, 0.848), (0.012, 0.03, 0.046), on, bevel=0.0,
                   turn=Matrix.Rotation(0.5 * s, 3, "Z"))
    # A hole for a nose, the mouth's dark, the jaw hanging askew, its cheek torn on one side.
    body.surface("dark", [[V(0, -0.1125, 0.846)], [V(-0.011, -0.1065, 0.818), V(0, -0.111, 0.822), V(0.012, -0.1065, 0.817)]],
                 [on] * 2)
    body.tube("dark", [(V(0, -0.045, 0.785), 0.041, 0.05, on), (V(0.003, -0.04, 0.72), 0.036, 0.042, on)], X, sides=8,
              caps=(False, True))
    jaw = [(V(0.004, -0.034, 0.738), 0.046, 0.056, on), (V(0.005, -0.036, 0.712), 0.042, 0.055, on),
           (V(0.006, -0.034, 0.694), 0.028, 0.04, on)]
    body.tube("skin", jaw, X, sides=9, caps=(False, True))
    body.tube("dark", [(V(0.004, -0.034, 0.7385), 0.0455, 0.0555, on), (V(0.004, -0.034, 0.739), 0.02, 0.03, on)][::-1], X,
              sides=9, caps=(True, False))
    for s, zone in ((1, "gore"), (-1, "skin")):
        body.tube(zone, [(V(0.056 * s, 0.012, 0.806), 0.012, 0.018, on), (V(0.05 * s, -0.012, 0.765), 0.008, 0.02, on),
                         (V(0.043 * s, -0.022, 0.722), 0.011, 0.02, on)], X, sides=4, caps=(False, False))
    for z, length, w, d, y in ((0.77, -0.017, 0.037, 0.053, -0.032), (0.737, 0.015, 0.036, 0.047, -0.032)):
        for k in range(6):
            if (k, length > 0) in ((1, True), (4, False)):
                continue  # teeth it has lost
            t = math.radians(-65 + 26 * k)
            at = V(math.sin(t) * w, y - math.cos(t) * d, z + length / 2)
            body.block("bone", at, (0.011, 0.007, abs(length)), on, bevel=0.0, turn=Matrix.Rotation(t, 3, "Z"))


def hats(body):
    on = {"Head": 1.0}
    # Hair in strands, what is left of it.
    for k, (turn, length) in enumerate(((100, 0.11), (125, 0.16), (150, 0.13), (178, 0.17), (205, 0.12), (230, 0.18), (262, 0.12))):
        t = math.radians(turn)
        out = V(math.sin(t), -math.cos(t), 0)
        root = V(0, 0.0, 0.972) + V(out.x * 0.045, out.y * 0.06, 0)
        side = V(0, 0.0, 0.905) + V(out.x * 0.084, out.y * 0.108, 0)
        tip = side + out * 0.006 - Z * length
        across = Z.cross(out) * (0.03 + 0.006 * (k % 2))
        body.surface("head0", [[root - across * 0.7, root + across * 0.7], [side - across, side + across], [tip]], [on] * 3,
                     both=True, tones=[(0.9,), (0.7, 1.0), (0.5,)])
    # A miner's helmet, dented, its lamp dead, its strap loose.
    shell = [(0.9, 0.0, 0.094, 0.118), (0.93, 0.0, 0.092, 0.116), (0.972, 0.002, 0.075, 0.095), (0.998, 0.004, 0.042, 0.055)]
    tilt = Matrix.Rotation(0.13, 3, "X")
    place = lambda p: tilt @ (p - V(0, 0, 0.92)) + V(0.004, 0.004, 0.926)
    body.tube("head1", [(place(V(0, y, z)), w, d, on) for z, y, w, d in shell], X, sides=12, caps=(False, True))
    body.tube("head1", [(place(V(0, -0.006, 0.899)), 0.112, 0.145, on), (place(V(0, -0.004, 0.906)), 0.093, 0.117, on)], X,
              sides=12, caps=(True, False))
    body.block("head1", place(V(0, -0.122, 0.945)), (0.044, 0.03, 0.036), on)
    body.block("head1", place(V(0, -0.14, 0.945)), (0.028, 0.004, 0.024), on, bevel=0.0, tone=0.08)
    # A fur hat, one flap down.
    body.tube("head2", [(V(0, 0.0, 0.896), 0.1, 0.122, on), (V(0, 0.0, 0.948), 0.106, 0.128, on), (V(0, 0.002, 0.956), 0.088, 0.108, on),
                        (V(0, 0.004, 1.008), 0.082, 0.1, on), (V(0, 0.006, 1.024), 0.05, 0.065, on)], X, sides=10, caps=(True, True))
    for s, end in ((1, 0.775), (-1, 0.862)):
        body.block("head2", V(0.09 * s, 0.016, (0.92 + end) / 2), (0.026, 0.086, 0.92 - end), on, bevel=0.008,
                   turn=Matrix.Rotation(0.12 * s, 3, "Y"))


def arm(body, s, side, at, sleeve):
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    upper, lower, hand = {side + "Arm": 1.0}, {side + "ForeArm": 1.0}, {side + "Hand": 1.0}
    bend, flex = {side + "Arm": 0.5, side + "ForeArm": 0.5}, {side + "ForeArm": 0.5, side + "Hand": 0.5}
    neck = V(0.045 * s, 0.075, 0.625)
    body.tube("skin", [
        (neck, 0.05, 0.06, {"Spine2": 1.0}),
        (shoulder.lerp(neck, 0.3) + Z * 0.012, 0.05, 0.056, {"Spine2": 0.4, side + "Shoulder": 0.6}),
        (shoulder + out * 0.025, 0.05, 0.052, {side + "Shoulder": 0.3, side + "Arm": 0.7}),
        (shoulder.lerp(elbow, 0.4), 0.036, 0.042, upper), (shoulder.lerp(elbow, 0.85), 0.029, 0.031, upper),
        (elbow, 0.034, 0.035, bend), (elbow.lerp(wrist, 0.22), 0.036, 0.034, lower),
        (elbow.lerp(wrist, 0.7), 0.025, 0.022, lower), (wrist, 0.025, 0.02, flex),
        (wrist + out * 0.035, 0.036, 0.018, hand), (wrist + out * 0.088, 0.042, 0.017, hand),
    ], Y, sides=7)
    if s < 0:
        # Its bare forearm, eaten to the bone.
        a, b = elbow.lerp(wrist, 0.3), elbow.lerp(wrist, 0.72)
        body.tube("gore", [(a - Z * 0.012, 0.03, 0.026, lower), (a.lerp(b, 0.5) - Z * 0.012, 0.029, 0.024, lower),
                           (b - Z * 0.009, 0.022, 0.018, lower)], Y, sides=6)
        body.tube("bone", [(a.lerp(b, 0.1) - Z * 0.034, 0.009, 0.009, lower), (a.lerp(b, 0.9) - Z * 0.026, 0.008, 0.008, lower)],
                  Y, sides=5)
    # Fingers hooked and spread, black at their ends.
    frost = [(1.0,), (0.7,), (0.35,), (0.12,)]
    fingers = {side + "Hand": 0.6, side + "HandIndex1": 0.4}
    for spread, length in ((-0.034, 0.95), (-0.011, 1.08), (0.012, 1.0), (0.034, 0.84)):
        root = wrist + V(0.082 * s, spread, 0.0)
        points = [root, root + V(0.045 * s, spread * 0.5, 0.006) * length, root + V(0.082 * s, spread * 0.75, -0.016) * length,
                  root + V(0.105 * s, spread * 0.8, -0.05) * length]
        body.spike("skin", points, 0.0115, fingers, tones=frost)
    root = wrist + V(0.035 * s, -0.03, -0.004)
    body.spike("skin", [root, root + V(0.032 * s, -0.034, -0.014), root + V(0.062 * s, -0.036, -0.036)], 0.0125, hand,
               tones=frost[1:])
    # The sleeve, quilted, to the wrist or torn off over the elbow.
    rings = [
        (shoulder.lerp(neck, 0.62) + Z * 0.008, 0.078, 0.078, {"Spine2": 0.8, side + "Shoulder": 0.2}),
        (shoulder + V(0.012 * s, 0, 0.004), 0.072, 0.074, {side + "Shoulder": 0.4, side + "Arm": 0.6}),
        (shoulder.lerp(elbow, 0.45), 0.057, 0.062, upper),
    ]
    if sleeve == "whole":
        rings += [(shoulder.lerp(elbow, 0.85), 0.05, 0.053, upper), (elbow, 0.053, 0.055, bend),
                  (elbow.lerp(wrist, 0.35), 0.052, 0.052, lower), (elbow.lerp(wrist, 0.8), 0.046, 0.045, lower)]
        ragged = (0.03, -0.02, 0.045, 0.0, -0.03, 0.02, 0.0, 0.035)
    else:
        rings += [(shoulder.lerp(elbow, 0.78), 0.056, 0.06, upper)]
        ragged = (0.0, 0.06, -0.04, 0.03, 0.075, -0.02, 0.02, -0.05)
    body.tube("coat", rings, Y, sides=8, caps=(False, False), ragged=ragged)
    body.tube("lining", [(c, w - 0.007, d - 0.007, f) for c, w, d, f in rings[-2:]], Y, sides=8, both=True, caps=(False, False), ragged=tuple(r - 0.01 for r in ragged))


def leg(body, s, side, at, sole, booted):
    hip, knee, ankle, ball = (at(side + bone) for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    thigh, shin, foot, toes = ({side + bone: 1.0} for bone in ("UpLeg", "Leg", "Foot", "ToeBase"))
    bend = {side + "UpLeg": 0.5, side + "Leg": 0.5}
    ahead = V(ball.x - ankle.x, ball.y - ankle.y, 0).normalized()
    over, heel = ahead.cross(Z), V(ankle.x, ankle.y, sole)
    if not booted:
        body.tube("skin", [(knee.lerp(ankle, 0.3), 0.036, 0.044, shin), (knee.lerp(ankle, 0.8), 0.025, 0.029, shin),
                           (ankle + Z * 0.02, 0.028, 0.033, {side + "Leg": 0.6, side + "Foot": 0.4}),
                           (ankle - Z * 0.055, 0.03, 0.036, foot)], X, sides=6, caps=(False, False))
        body.tube("skin", [(heel - ahead * 0.045 + Z * 0.032, 0.024, 0.03, foot), (heel + ahead * 0.005 + Z * 0.05, 0.03, 0.05, foot),
                           (heel + ahead * 0.11 + Z * 0.028, 0.04, 0.026, foot), (heel + ahead * 0.17 + Z * 0.016, 0.042, 0.015, toes)],
                  over, caps=(True, True))
        for spread in (-0.03, -0.01, 0.01, 0.03):
            root = heel + ahead * 0.16 + over * spread + Z * 0.016
            body.spike("skin", [root, root + ahead * 0.045 + Z * 0.002, root + ahead * 0.062 - Z * 0.01], 0.011, toes,
                       tones=[(0.8,), (0.4,), (0.15,)])
    else:
        body.tube("boots", [(knee.lerp(ankle, 0.5), 0.056, 0.062, shin), (knee.lerp(ankle, 0.8), 0.048, 0.056, shin),
                            (ankle + Z * 0.02, 0.047, 0.058, {side + "Leg": 0.5, side + "Foot": 0.5}),
                            (ankle - Z * 0.05, 0.047, 0.056, foot)], X, sides=8, caps=(True, False))
        body.tube("boots", [(heel - ahead * 0.058 + Z * 0.05, 0.042, 0.046, foot), (heel + ahead * 0.01 + Z * 0.062, 0.05, 0.062, foot),
                            (heel + ahead * 0.12 + Z * 0.042, 0.054, 0.042, foot), (heel + ahead * 0.2 + Z * 0.034, 0.048, 0.033, toes),
                            (heel + ahead * 0.225 + Z * 0.03, 0.03, 0.022, toes)], over, sides=8, caps=(True, True))
        body.block("dark", heel + ahead * 0.075 + Z * 0.008, (0.1, 0.28, 0.016), foot, bevel=0.0,
                   turn=Matrix.Rotation(math.atan2(ahead.x, -ahead.y), 3, "Z"))
    end = knee.lerp(ankle, 0.62 if booted else 0.42)
    rings = [
        (hip + V(-0.03 * s, 0.004, 0.02), 0.07, 0.082, {"Hips": 0.6, side + "UpLeg": 0.4}),
        (hip.lerp(knee, 0.2), 0.068, 0.078, thigh), (hip.lerp(knee, 0.65), 0.056, 0.062, thigh),
        (knee, 0.052, 0.058, bend), (knee.lerp(end, 0.5), 0.052, 0.058, shin), (end, 0.055, 0.064, shin),
    ]
    ragged = (0.0, -0.02, 0.015, 0.0) if booted else (0.05, -0.05, 0.02, 0.09, -0.02, 0.05, -0.06, 0.03)
    body.tube("trousers", rings, X, sides=8, caps=(False, False), ragged=ragged)
    body.tube("trousers", [(c, w - 0.004, d - 0.004, f) for c, w, d, f in rings[-2:]], X, sides=8, caps=(False, False),
              both=True, ragged=ragged)
    if booted:
        return
    # The knee through the cloth.
    body.tube("gore", [(knee + V(0, -0.045, 0.02), 0.024, 0.018, bend), (knee + V(0.003, -0.062, 0.0), 0.022, 0.015, bend),
                       (knee + V(0, -0.045, -0.03), 0.018, 0.016, bend)], X, sides=6)


def clothes(body):
    hips = {"Hips": 1.0}
    body.tube("trousers", [(V(0, 0.012, 0.03), 0.12, 0.09, hips), (V(0, 0.012, 0.1), 0.142, 0.105, hips),
                           (V(0, 0.013, 0.17), 0.134, 0.096, hips), (V(0, 0.015, 0.215), 0.116, 0.08, {"Hips": 0.5, "Spine": 0.5})],
              X, sides=10, caps=(True, False))
    # The jacket: from one side of its torn front round the back to the other, quilted in bands.
    turns = (26, 52, 80, 106, 132, 156, 180, 204, 228, 254, 280, 308, 338)
    hems = (0.33, 0.12, 0.03, 0.1, 0.0, 0.06, -0.03, 0.05, 0.02, 0.09, -0.01, 0.05, 0.1)
    shut = (0.555, 0.6, 0.625, 0.635, 0.64, 0.645, 0.645, 0.645, 0.64, 0.635, 0.625, 0.605, 0.59)
    rows, inner, weights, tones = [], [], [], []
    for k, t in enumerate((-0.12, 0.0, 0.16, 0.18, 0.36, 0.38, 0.56, 0.58, 0.78, 1.0)):
        row, inside = [], []
        for turn, hem, top in zip(turns, hems, shut):
            z = top + (hem - top) * max(t, 0.0)
            quilt = 0.03 if k in (1, 3, 5, 7) else 0.024
            hang = 0.02 * max(t - 0.5, 0.0) + (0.02 if t < 0.0 else 0.0)
            # It hangs from the chest, over the hips.
            for points, off in ((row, quilt + hang), (inside, quilt + hang - 0.009)):
                point = around(turn, max(z, 0.4) if z > 0.2 else 0.4 - (0.2 - z) * 0.2, off)
                points.append(V(point.x, point.y, z if t >= 0.0 else top + 0.045))
        rows.append(row)
        inner.append(inside[::-1])
        weights.append(spine(sum(p.z for p in row) / len(row)))
        tones.append((1.0, 0.78) if k % 2 else (0.72, 0.6))
    body.surface("coat", rows, weights, tones=tones)
    body.surface("lining", inner, weights)
    # Its strips over the thighs.
    for turn, length, lean in ((66, 0.2, 0.3), (118, 0.3, -0.4), (165, 0.22, 0.2), (210, 0.32, 0.5), (262, 0.24, -0.3), (318, 0.3, 0.2)):
        t = math.radians(turn)
        out = V(math.sin(t), -math.cos(t), 0)
        across = Z.cross(out)
        rows, weights = [], []
        for u, width in ((0.0, 0.05), (0.55, 0.04), (1.0, 0.0)):
            middle = V(out.x * (0.15 + 0.02 * u), 0.012 + out.y * (0.115 + 0.02 * u), 0.08 - length * u) + across * lean * 0.06 * u
            rows.append([middle - across * width, middle + across * width] if width else [middle])
            thigh = 0.75 * u * min(abs(out.x) * 2.0, 1.0)
            weights.append({"Hips": 1.0 - thigh, ("Left" if out.x > 0 else "Right") + "UpLeg": thigh})
        body.surface("coat", rows, weights, both=True, tones=[(0.8,), (0.9, 0.7), (0.6,)])


def main():
    armature, unit, at = open_armature()
    body = Body(ZONES, {bone.name: k for k, bone in enumerate(armature.data.bones)}, unit)
    torso(body)
    head(body)
    clothes(body)
    sole = at("LeftToe_End").z - 0.012
    arm(body, 1, "Left", at, "whole")
    arm(body, -1, "Right", at, "torn")
    leg(body, 1, "Left", at, sole, booted=True)
    leg(body, -1, "Right", at, sole, booted=False)
    bake_shade(body, reach=0.2, alpha=0.0)
    hats(body)
    for vert in body.bm.verts:
        vert[body.shade][3] = 0.0
    export(body, armature, "zombie", angle=50, metres=0.5)


main()
