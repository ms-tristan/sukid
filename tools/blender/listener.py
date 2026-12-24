"""Builds the Listener on the character's skeleton: crates/client/assets/models/characters/listener.glb.

The Listener is what haunts the frozen mountain town and hunts by ear: a gaunt, hunched body with
arms too long, a blank skull that opens on each side into a pale, pleated ear horn, and the rags of
a railwayman's coat, split down the back by its spine. It keeps the character's armature, bone for
bone, as the robot does (`robot.py`), so the character's clips, the arms' poses and the ragdoll work
on it unchanged. What makes it another creature is all in the mesh: the hunch is a hump behind the
neck, and the arms' length is in the hands, past the bones, so that wrists still bend where they
should. Unlike the robot, its joints are soft: a vertex may follow two bones.

Its materials are zones the game colours: `skin`, `bone` (ribs, spine, claws, teeth), `ear`, `cloth`
and `maw` (the mouth's inside and the ears' throats; not `mouth`, which the game keeps for the
character's drawn face). The vertex colours are the shade its own body casts on it, which the game's
material multiplies the light by. The game draws only the front of a face: what is seen from both
sides (rags, horns) is built twice.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/listener.py
"""

import math
from pathlib import Path

import bmesh
import bpy
from mathutils import Vector
from mathutils.bvhtree import BVHTree

MODELS = Path(__file__).resolve().parent.parent.parent / "crates" / "client" / "assets" / "models"
SOURCE = MODELS / "characters" / "character.glb"
OUTPUT = MODELS / "characters" / "listener.glb"
ZONES = ["skin", "bone", "ear", "cloth", "maw"]
B = "mixamorig:"
X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))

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


class Body:
    """The mesh being built: its faces in their zones, its vertices with their bones and their shade."""

    def __init__(self, groups, unit):
        self.bm = bmesh.new()
        self.weights = self.bm.verts.layers.deform.verify()
        self.shade = self.bm.verts.layers.float_color.new("shade")
        self.groups = groups
        self.unit = unit

    def surface(self, zone, rows, weights, closed=False, both=False, tones=None):
        """The surface through `rows` of points, each row following its `weights`. `closed` rows
        are rings; a row of one point ends them in a tip. `both` builds its other side too. `tones`
        darken each row's points, in turn, on top of the shade."""
        for turned in (False, True) if both else (False,):
            made = []
            for row, follows, tone in zip(rows, weights, tones or [(1.0,)] * len(rows)):
                verts = [self.bm.verts.new(point * self.unit) for point in row]
                for n, vert in enumerate(verts):
                    vert[self.shade] = (tone[n % len(tone)],) * 3 + (1.0,)
                    for bone, weight in follows.items():
                        if weight > 0.0:
                            vert[self.weights][self.groups[B + bone]] = weight
                made.append(verts)
            for a, b in zip(made, made[1:]):
                count = max(len(a), len(b))
                for k in range(count if closed else count - 1):
                    n = (k + 1) % count
                    corners = [a[k % len(a)], a[n % len(a)], b[n % len(b)], b[k % len(b)]]
                    corners = list(dict.fromkeys(corners))
                    face = self.bm.faces.new(corners[::-1] if turned else corners)
                    face.material_index = ZONES.index(zone)

    def tube(self, zone, rings, across, sides=6, caps=(False, True), both=False, ragged=(0.0,)):
        """A tube through `rings`: (centre, half its size along `across`, half its size the other
        way, weights), closed by `caps` at its ends: one that starts inside the body needs none. The
        last ring's points are pulled along the tube by `ragged`, in turn."""
        rows = []
        for k, (centre, width, depth, _) in enumerate(rings):
            along = (rings[min(k + 1, len(rings) - 1)][0] - rings[max(k - 1, 0)][0]).normalized()
            side = (across - along * across.dot(along)).normalized()
            other = along.cross(side)
            row = [
                centre + side * math.cos(t) * width + other * math.sin(t) * depth
                for t in (2 * math.pi * (n + 0.5) / sides for n in range(sides))
            ]
            if k == len(rings) - 1:
                row = [point + along * ragged[n % len(ragged)] for n, point in enumerate(row)]
            rows.append(row)
        weights = [ring[3] for ring in rings]
        if caps[0]:
            rows, weights = [[rings[0][0]], *rows], [weights[0], *weights]
        if caps[1] and not both:
            rows, weights = [*rows, [rings[-1][0]]], [*weights, weights[-1]]
        self.surface(zone, rows, weights, closed=True, both=both)

    def spike(self, zone, points, radius, weights, sides=4, tones=None):
        """A claw, a tooth or a thorn: through `points`, from `radius` thick down to a tip.
        `tones` darken each point (see `surface`)."""
        along = (points[1] - points[0]).normalized()
        side = along.orthogonal().normalized()
        rows = []
        for k, point in enumerate(points[:-1]):
            r = radius * (1.0 - 0.35 * k)
            rows.append([
                point + (side * math.cos(t) + along.cross(side) * math.sin(t)) * r
                for t in (2 * math.pi * n / sides for n in range(sides))
            ])
        self.surface(zone, [*rows, [points[-1]]], [weights] * len(points), closed=True, tones=tones)


def torso(body):
    """The trunk, the ribs that show under its skin, and the spine that comes out of its back."""
    rings = [(Vector((0, trunk(z)[0], z)), *trunk(z)[1:], spine_weights(z)) for z, *_ in TRUNK]
    body.tube("skin", rings, X, sides=10)
    for z in (0.69, 0.605, 0.52, 0.44):
        for s in (1, -1):
            # Each rib is a ridge that comes down as it comes forward, and sinks before the middle.
            rings = [
                (around(s * turn, z + rise, off), size, size, spine_weights(z + rise))
                for turn, rise, off, size in (
                    (112, 0.03, 0.002, 0.014), (80, 0.0, 0.006, 0.019),
                    (48, -0.04, 0.007, 0.019), (12, -0.08, -0.004, 0.005),
                )
            ]
            body.tube("bone", rings, Z, sides=4, caps=(False, False))
    knobs = ((0.785, 0.10), (0.725, 0.13), (0.65, 0.13), (0.57, 0.12), (0.49, 0.10), (0.41, 0.09), (0.33, 0.08))
    for z, size in knobs:
        root = around(180, z, -0.02)
        body.spike("bone", [root, root + Vector((0, 0.8, 0.4)) * size], size * 0.4, spine_weights(z))


def head(body):
    """The neck, thrust forward from the hump, and a skull with no face but its teeth."""
    on = {"Head": 1.0}
    body.tube("skin", [
        (Vector((0, 0.10, 0.69)), 0.08, 0.08, {"Spine2": 1.0}),
        (Vector((0, 0.0, 0.72)), 0.048, 0.055, {"Spine2": 0.4, "Neck": 0.6}),
        (Vector((0, -0.11, 0.77)), 0.055, 0.06, on),
    ], X, caps=(False, False))
    # From the crown down to the teeth: the face is a blank plate, flat and upright.
    body.tube("skin", [
        (Vector((0, -0.07, 0.975)), 0.045, 0.05, on),
        (Vector((0, -0.10, 0.925)), 0.092, 0.115, on),
        (Vector((0, -0.13, 0.84)), 0.106, 0.135, on),
        (Vector((0, -0.17, 0.75)), 0.082, 0.105, on),
        (Vector((0, -0.20, 0.68)), 0.058, 0.074, on),
    ], X, sides=10, caps=(True, True))
    maw = Vector((0, -0.205, 0.65))
    body.tube("maw", [
        (maw + Z * 0.05, 0.048, 0.062, on), (maw - Z * 0.03, 0.040, 0.050, on),
        (maw + Vector((0, 0.008, -0.052)), 0.028, 0.034, on),
    ], X, sides=8, caps=(False, False))
    body.tube("skin", [
        (maw - Z * 0.022, 0.048, 0.060, on), (maw + Vector((0, 0.012, -0.055)), 0.034, 0.042, on),
    ], X, sides=8, caps=(True, True))
    # Two rows of flat teeth, a man's, but too long and uneven, with nothing over them.
    upper = (-0.034, -0.046, -0.04, -0.052, -0.03, -0.047, -0.036)
    lower = (0.022, 0.03, 0.02, 0.034, 0.028, 0.018)
    for rise, lengths in ((0.034, upper), (-0.024, lower)):
        for k, length in enumerate(lengths):
            t = math.radians(-80 + 160 * (k + 0.5) / len(lengths))
            root = maw + Vector((math.sin(t) * 0.050, -math.cos(t) * 0.064, rise))
            half = Vector((math.cos(t), math.sin(t), 0)) * 0.0095
            tooth = [[root - half, root + half], [root + Z * length - half * 0.7, root + Z * length + half * 0.7]]
            body.surface("bone", tooth[::-1] if length < 0 else tooth, [on] * 2)


def ear(body, s, axis, size, rim):
    """A horn out of the side `s` of the skull, along `axis`: pleated like a gramophone's, its `rim`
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
    # The skull's skin is drawn out over the horn's root, and gives way to the horn.
    body.surface("skin", rows[:3], [on] * 3, closed=True)
    body.surface("ear", rows[2:], [on] * 3, closed=True, tones=[(0.7, 0.5), (0.95, 0.7), (1.0, 0.85)])
    # Inside, folds run down into the dark, to a slit: a round hole in a pale disc would be an eye.
    slit = [
        root + axis * 0.10 * size + up * math.cos(t) * 0.062 * size + over * math.sin(t) * 0.014 * size
        for t in (2 * math.pi * n / len(rim) for n in range(len(rim)))
    ]
    body.surface("ear", [*rows[:1:-1], slit], [on] * 4, closed=True,
                 tones=[(1.0, 0.8), (0.9, 0.55), (0.55, 0.25), (0.12,)])
    body.surface("maw", [slit, [root + axis * 0.07 * size]], [on] * 2, closed=True)


def arm(body, s, side, at):
    """An arm of the character's length down to the wrist, then a hand as long as its forearm."""
    shoulder, elbow, wrist = at(side + "Arm"), at(side + "ForeArm"), at(side + "Hand")
    out = X * s
    upper, lower, hand = {side + "Arm": 1.0}, {side + "ForeArm": 1.0}, {side + "Hand": 1.0}
    bend = {side + "Arm": 0.5, side + "ForeArm": 0.5}
    flex = {side + "ForeArm": 0.5, side + "Hand": 0.5}
    # The shoulder: a stringy slope from the hump down to the arm.
    body.tube("skin", [
        (Vector((0.05 * s, 0.13, 0.68)), 0.07, 0.08, {"Spine2": 1.0}),
        (shoulder.lerp(Vector((0.05 * s, 0.13, 0.68)), 0.35) + Z * 0.01, 0.07, 0.07, {"Spine2": 0.5, side + "Shoulder": 0.5}),
        (shoulder + out * 0.03, 0.062, 0.062, {side + "Shoulder": 0.3, side + "Arm": 0.7}),
        (shoulder.lerp(elbow, 0.45), 0.044, 0.05, upper),
        (shoulder.lerp(elbow, 0.85), 0.034, 0.036, upper),
        (elbow, 0.046, 0.044, bend),
        (elbow.lerp(wrist, 0.2), 0.042, 0.04, lower),
        (elbow.lerp(wrist, 0.6), 0.034, 0.03, lower),
        (elbow.lerp(wrist, 0.93), 0.034, 0.028, lower),
        (wrist + out * 0.02, 0.04, 0.03, flex),
        (wrist + out * 0.12, 0.062, 0.03, hand),
        (wrist + out * 0.2, 0.075, 0.026, hand),
    ], Y)
    body.spike("bone", [elbow + Y * 0.02, elbow + Vector((0.02 * s, 0.11, 0.01))], 0.03, bend)
    # Four fingers and a thumb, half of each a claw, hooked towards the palm (down, arms out). They
    # blacken to their tips: pale, they would be lost against the snow.
    frostbite = [(0.6,), (0.25,), (0.12,)]
    fingers = {side + "Hand": 0.6, side + "HandIndex1": 0.4}
    for spread, length in ((-0.062, 0.93), (-0.021, 1.06), (0.022, 1.0), (0.062, 0.82)):
        root = wrist + Vector((0.185 * s, spread, 0.0))
        knuckle = root + Vector((0.13 * s, spread * 0.55, 0.012)) * length
        nail = knuckle + Vector((0.11 * s, spread * 0.25, -0.025)) * length
        tip = nail + Vector((0.12 * s, -spread * 0.1, -0.075)) * length
        body.tube("skin", [(root, 0.021, 0.021, hand), (knuckle, 0.024, 0.024, fingers)], Y, sides=4, caps=(False, False))
        body.spike("bone", [knuckle - out * 0.01, nail, tip], 0.023, fingers, tones=frostbite)
    root = wrist + Vector((0.07 * s, -0.045, -0.005))
    knuckle = root + Vector((0.08 * s, -0.07, -0.02))
    body.tube("skin", [(root, 0.02, 0.02, hand), (knuckle, 0.019, 0.019, hand)], Z, sides=4, caps=(False, False))
    nail, tip = knuckle + Vector((0.08 * s, -0.03, -0.03)), knuckle + Vector((0.15 * s, -0.01, -0.07))
    body.spike("bone", [knuckle, nail, tip], 0.02, hand, tones=frostbite)


def leg(body, s, side, at, booted):
    """A starved leg with a big knee, ending in a clawed foot, or in the one boot it still has."""
    hip, knee, ankle, ball = at(side + "UpLeg"), at(side + "Leg"), at(side + "Foot"), at(side + "ToeBase")
    thigh, shin = {side + "UpLeg": 1.0}, {side + "Leg": 1.0}
    foot, toes = {side + "Foot": 1.0}, {side + "ToeBase": 1.0}
    bend = {side + "UpLeg": 0.5, side + "Leg": 0.5}
    body.tube("skin", [
        (hip.lerp(knee, 0.12), 0.05, 0.06, thigh),
        (hip.lerp(knee, 0.4), 0.05, 0.057, thigh),
        (hip.lerp(knee, 0.85), 0.04, 0.044, thigh),
        (knee, 0.052, 0.054, bend),
        (knee.lerp(ankle, 0.14), 0.044, 0.05, shin),
        (knee.lerp(ankle, 0.35), 0.038, 0.05, shin),
        (knee.lerp(ankle, 0.8), 0.029, 0.032, shin),
        (ankle, 0.034, 0.038, {side + "Leg": 0.5, side + "Foot": 0.5}),
    ], X, caps=(False, False))
    body.spike("bone", [knee + Y * -0.02, knee + Vector((0, -0.085, 0.01))], 0.042, bend)
    sole = at("LeftToeBase").z
    ahead = Vector((ball.x - ankle.x, ball.y - ankle.y, 0)).normalized()
    heel = Vector((ankle.x, ankle.y, sole))
    if booted:
        body.tube("cloth", [
            (heel - ahead * 0.06 + Z * 0.055, 0.05, 0.05, foot),
            (heel + ahead * 0.03 + Z * 0.06, 0.062, 0.062, foot),
            (heel + ahead * 0.16 + Z * 0.045, 0.07, 0.05, foot),
            (heel + ahead * 0.25 + Z * 0.035, 0.058, 0.04, toes),
        ], ahead.cross(Z), caps=(True, True))
        body.tube("cloth", [
            (ankle - Z * 0.03, 0.058, 0.062, foot),
            (ankle.lerp(knee, 0.18), 0.058, 0.064, shin),
            (ankle.lerp(knee, 0.36), 0.07, 0.076, shin),
        ], X, sides=8, both=True, ragged=(0.03, -0.02, 0.01, -0.05, 0.02))
        return
    body.tube("skin", [
        (heel - ahead * 0.055 + Z * 0.035, 0.026, 0.035, foot),
        (heel + ahead * 0.005 + Z * 0.065, 0.036, 0.068, foot),
        (heel + ahead * 0.13 + Z * 0.032, 0.048, 0.032, foot),
        (heel + ahead * 0.2 + Z * 0.022, 0.055, 0.022, toes),
    ], ahead.cross(Z), caps=(True, True))
    for spread in (-0.04, 0.0, 0.04):
        root = heel + ahead * 0.18 + ahead.cross(Z) * spread + Z * 0.022
        body.spike("bone", [root, root + ahead * 0.09 + ahead.cross(Z) * spread * 0.5 + Z * 0.012, root + ahead * 0.16 + ahead.cross(Z) * spread * 0.6 - Z * 0.02], 0.022, toes)


def coat(body, at):
    """What is left of a railwayman's coat: two halves the spine has torn apart, a standing collar,
    sleeves of two lengths, trousers worn to the thighs, and the skirts in strips."""
    # The halves, from the split at the spine round to the open front, by turn: how low each hangs.
    turns = (158, 134, 110, 86, 62)
    collar = (0.81, 0.875, 0.85, 0.865, 0.79)
    for s, hems in ((1, (0.26, 0.04, 0.34, 0.24, 0.52)), (-1, (0.40, 0.22, 0.10, 0.42, 0.36))):
        rows, weights = [], []
        for t, off in ((-0.1, 0.075), (0.0, 0.025), (0.2, 0.045), (0.6, 0.05), (1.0, 0.06)):
            row = []
            for turn, hem, top in zip(turns, hems, collar):
                z = 0.77 + (hem - 0.77) * max(t, 0.0)
                # It hangs straight down from the chest, rather than follow the waist.
                point = around(s * turn, max(z, 0.55), off)
                row.append(Vector((point.x, point.y, z if t >= 0.0 else top)))
            rows.append(row)
            weights.append(spine_weights(sum(point.z for point in row) / len(row)))
        body.surface("cloth", rows, weights, both=True)

    for s, side, end, ragged in (
        (1, "Left", 0.9, (0.09, -0.04, 0.03, 0.14, -0.02, 0.05)),
        (-1, "Right", 0.5, (0.0, 0.08, -0.03)),
    ):
        shoulder, elbow = at(side + "Arm"), at(side + "ForeArm")
        body.tube("cloth", [
            (shoulder.lerp(Vector((0.05 * s, 0.13, 0.66)), 0.6), 0.09, 0.075, {"Spine2": 0.8, side + "Shoulder": 0.2}),
            (shoulder + Vector((0.01 * s, 0, 0.01)), 0.08, 0.078, {side + "Shoulder": 0.4, side + "Arm": 0.6}),
            (shoulder.lerp(elbow, end), 0.062, 0.066, {side + "Arm": 1.0}),
        ], Y, both=True, ragged=ragged)

        hip, knee = at(side + "UpLeg"), at(side + "Leg")
        body.tube("cloth", [
            (hip + Vector((-0.045 * s, 0, 0.01)), 0.055, 0.07, {"Hips": 0.6, side + "UpLeg": 0.4}),
            (hip.lerp(knee, 0.2), 0.068, 0.082, {side + "UpLeg": 1.0}),
            (hip.lerp(knee, 0.62 if s > 0 else 0.8), 0.064, 0.072, {side + "UpLeg": 1.0}),
        ], X, both=True, ragged=(0.05, -0.04, 0.02, -0.02, 0.07))

    body.tube("cloth", [
        (Vector((0, 0.02, -0.01)), 0.10, 0.085, {"Hips": 1.0}),
        (Vector((0, 0.025, 0.07)), 0.145, 0.11, {"Hips": 1.0}),
        (Vector((0, 0.035, 0.15)), 0.125, 0.10, {"Hips": 1.0}),
        (Vector((0, 0.04, 0.23)), 0.082, 0.064, {"Hips": 0.4, "Spine": 0.6}),
    ], X, sides=8, caps=(True, False))
    # The skirts: strips from under the waist, each its own length, torn to a point on one side.
    strips = (
        (0.40, 0.5), (0.30, -0.6), (0.50, 0.2), (0.66, -0.4), (0.44, 0.7),
        (0.72, -0.2), (0.36, -0.5), (0.58, 0.3), (0.34, -0.7),
    )
    for k, (length, lean) in enumerate(strips):
        turn = 2 * math.pi * k / len(strips)
        out = Vector((math.sin(turn), -math.cos(turn), 0))
        across = Z.cross(out)
        rows, weights = [], []
        for t, width in ((0.0, 0.04), (0.35, 0.058), (0.8, 0.045), (1.0, 0.0)):
            middle = Vector((out.x * (0.105 + 0.09 * t), 0.03 + out.y * (0.085 + 0.09 * t), 0.17 - length * t))
            middle += across * lean * 0.05 * t
            rows.append([middle - across * width, middle + across * width] if width else [middle])
            # The further down and to the side, the more it goes with the leg it hides.
            thigh = 0.75 * t * min(abs(out.x) * 2.0, 1.0)
            weights.append({"Hips": 1.0 - thigh, ("Left" if out.x > 0 else "Right") + "UpLeg": thigh})
        body.surface("cloth", rows, weights, both=True)


def bake_shade(body):
    """The shade the body casts on itself, in its vertices: how much of what is around each is open,
    from a fixed sphere of directions."""
    bm = body.bm
    bm.normal_update()
    tree = BVHTree.FromBMesh(bm)
    golden = math.pi * (3 - math.sqrt(5))
    rays = []
    for k in range(64):
        z = 1 - 2 * (k + 0.5) / 64
        r = math.sqrt(1 - z * z)
        rays.append(Vector((math.cos(golden * k) * r, math.sin(golden * k) * r, z)))
    for vert in bm.verts:
        start = vert.co + vert.normal * 0.006
        facing = [ray for ray in rays if ray.dot(vert.normal) > 0.1]
        open_ = sum(tree.ray_cast(start, ray, 0.28)[0] is None for ray in facing) / max(len(facing), 1)
        shade = vert[body.shade].x * (0.3 + 0.7 * open_)
        vert[body.shade] = (shade, shade, shade, 1.0)


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(SOURCE))
    armature = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    for obj in [o for o in bpy.data.objects if o.type != "ARMATURE"]:
        bpy.data.objects.remove(obj)

    bones = armature.data.bones
    places = {bone.name: armature.matrix_world @ bone.head_local for bone in bones}
    # The skeleton's size: the body is drawn for one two units tall.
    unit = (places[B + "HeadTop_End"].z - places[B + "LeftToe_End"].z) / 2
    at = lambda name: places[B + name] / unit

    body = Body({bone.name: k for k, bone in enumerate(bones)}, unit)
    torso(body)
    head(body)
    # One horn bigger and higher, the other torn: the head looks cocked before it is.
    ear(body, 1, (0.82, -0.42, 0.34), 1.1, (1.06, 1.0, 1.02, 0.62, 1.0, 1.0, 0.92, 1.04, 0.74, 1.0, 1.0, 1.05))
    ear(body, -1, (0.88, -0.40, 0.08), 0.95, (0.9, 0.5, 1.04, 1.0, 1.0, 0.9, 1.05, 0.98, 0.45, 0.85, 1.08, 1.0))
    for s, side in ((1, "Left"), (-1, "Right")):
        arm(body, s, side, at)
        leg(body, s, side, at, booted=side == "Right")
    coat(body, at)
    bake_shade(body)

    mesh = bpy.data.meshes.new("listener")
    body.bm.to_mesh(mesh)
    body.bm.free()
    for zone in ZONES:
        # The character's own `skin` is still loaded: reuse it, a new one would be `skin.001`.
        mesh.materials.append(bpy.data.materials.get(zone) or bpy.data.materials.new(zone))
    listener = bpy.data.objects.new("listener", mesh)
    bpy.context.scene.collection.objects.link(listener)
    for bone in bones:
        listener.vertex_groups.new(name=bone.name)
    listener.parent = armature
    listener.matrix_parent_inverse = armature.matrix_world.inverted()
    listener.modifiers.new("Armature", "ARMATURE").object = armature
    for poly in mesh.polygons:
        poly.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(65))

    triangles = sum(len(poly.vertices) - 2 for poly in mesh.polygons)
    print(f"listener: {triangles} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUTPUT),
        export_format="GLB",
        export_animations=True,
        export_skins=True,
        export_yup=True,
        export_vertex_color="NAME",
        export_vertex_color_name="shade",
        export_all_vertex_colors=False,
    )


main()
