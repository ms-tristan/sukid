"""Builds what players hold and take, and what drives a train: crates/client/assets/models/items/<name>.glb.

What is left in the tunnels of an army's stores and a depot's tools: an assault rifle with a wooden
stock and its bakelite magazine, an officer's pistol, a bat wound in barbed wire, a gang's sledgehammer, a department
store's reflex and its flash, a track inspector's torch, a tin of cartridges, a first aid case. And what a train is fitted with: a workshop's diesel and its generator on
a skid, a battery, a pair of air horns. What moves of them is a model of its own, around its pivot: the flywheel and the
lever of the engine, the bells of the horns.

Written in the game's axes, in meters: a gun's barrel along `-z`, `y` up, `x` to its right; a club's head up.
Where the hands go is in `client/src/game/held_items.rs` (`gun`), and what each zone is made of in
`models.rs` (`modelled`), in the order of ITEMS: a test compares them. Sizes are the colliders'
(`shared/src/items.rs`, `pickups.rs`).

    blender -b --factory-startup --python tools/blender/items.py [-- names]
"""

import math
import random
import sys
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

sys.path.insert(0, str(Path(__file__).resolve().parent))
from bodies import MODELS, Body, bake_shade, built, write  # noqa: E402

FREE = {}  # follows no bone


def G(x, y, z):
    """A point of the game, in Blender's axes."""
    return Vector((x, -z, y))


class Item(Body):
    def __init__(self, zones):
        super().__init__(zones, {}, 1.0)

    def slab(self, zone, outline, width, x=0.0, bevel=0.0025, tone=1.0):
        """What has a profile seen from the side, `(z, y)` by `(z, y)`, and is `width` thick."""
        made = bmesh.new()
        face = made.faces.new([made.verts.new(G(x - width / 2, y, z)) for z, y in outline])
        out = bmesh.ops.extrude_face_region(made, geom=[face])["geom"]
        bmesh.ops.translate(made, verts=[v for v in out if isinstance(v, bmesh.types.BMVert)], vec=(width, 0, 0))
        bmesh.ops.recalc_face_normals(made, faces=made.faces)
        if bevel:
            bmesh.ops.bevel(made, geom=list(made.edges), offset=bevel, segments=1, affect="EDGES", clamp_overlap=True)
        verts = {}
        for vert in made.verts:
            verts[vert] = self.bm.verts.new(vert.co)
            verts[vert][self.shade] = (tone, tone, tone, 1.0)
        for face in made.faces:
            self.bm.faces.new([verts[v] for v in face.verts]).material_index = self.zones.index(zone)
        made.free()

    def box(self, zone, centre, size, bevel=0.002, turn=None, taper=1.0, tone=1.0):
        """A box, in the game's axes."""
        self.block(zone, G(*centre), (size[0], size[2], size[1]), FREE, turn=turn, bevel=bevel, taper=taper, tone=tone)

    def rod(self, zone, a, b, radius, sides=8, bevel=0.0):
        self.disc(zone, G(*a), G(*b), radius, FREE, sides=sides, bevel=bevel)

    def wire(self, zone, points, width, depth=None, sides=4, across=Vector((1, 0, 0))):
        """A bent strip or a wire through `points`."""
        self.tube(zone, [(G(*p), width, depth or width, FREE) for p in points], across, sides=sides, caps=(True, True))

    def spun(self, zone, foot, tip, profile, sides=12, caps=(True, True), both=False):
        """What a lathe turns, lying from `foot` to `tip`: `(how far between them, radius)`. `both` builds
        its inside too, for what is hollow."""
        foot, tip = G(*foot), G(*tip)
        across = (tip - foot).orthogonal()
        self.tube(zone, [(foot.lerp(tip, t), r, r, FREE) for t, r in profile], across, sides=sides, caps=caps, both=both)

    def turned(self, zone, profile, sides=10, wide=1.0):
        """What a lathe turns, upright: `(y, radius)`, `wide` times as wide along `x`."""
        self.tube(zone, [(G(0, y, 0), r * wide, r, FREE) for y, r in profile], Vector((1, 0, 0)), sides=sides, caps=(True, True))

    def cartridge(self, foot, tip, radius):
        """A round, from its rim to the point of its bullet: a brass case, a copper bullet."""
        foot, tip = G(*foot), G(*tip)
        at = lambda t: foot.lerp(tip, t)
        across = (tip - foot).orthogonal()
        case = [(0.0, 0.9), (0.03, 1.0), (0.07, 0.8), (0.1, 1.0), (0.56, 0.92), (0.64, 0.6), (0.72, 0.58)]
        self.tube("brass", [(at(t), radius * r, radius * r, FREE) for t, r in case], across, sides=7, caps=(True, True))
        bullet = [(0.7, 0.5), (0.84, 0.42), (0.94, 0.24), (1.0, 0.05)]
        self.tube("copper", [(at(t), radius * r, radius * r, FREE) for t, r in bullet], across, sides=7, caps=(False, True))


def rifle(item):
    axis = 0.045
    # The receiver, and its cover, ribbed.
    item.slab("steel", [(-0.125, 0.004), (-0.125, 0.05), (-0.105, 0.064), (0.195, 0.064), (0.208, 0.05), (0.208, 0.01), (0.19, 0.0), (-0.1, 0.0)], 0.042)
    item.slab("steel", [(-0.062, 0.06), (-0.062, 0.078), (-0.05, 0.087), (0.165, 0.087), (0.197, 0.074), (0.2, 0.06)], 0.034, bevel=0.007)
    for k in range(5):
        item.box("steel", (0, 0.073, 0.03 + k * 0.026), (0.0365, 0.0265, 0.007), bevel=0.003)
    # The port its empty cases fly out of, the handle that racks it, the lever of its safety.
    item.box("bright", (0.0155, 0.073, -0.018), (0.006, 0.014, 0.062), bevel=0.001, tone=0.75)
    item.rod("bright", (0.012, 0.072, 0.008), (0.047, 0.076, 0.004), 0.0055, sides=6, bevel=0.0015)
    item.slab("steel", [(-0.02, 0.052), (0.0, 0.058), (0.112, 0.048), (0.124, 0.036), (0.112, 0.028), (0.098, 0.036), (0.0, 0.046)], 0.004, x=0.0228, bevel=0.001)
    # The rear sight, on its ramp.
    item.slab("steel", [(-0.15, 0.03), (-0.15, 0.092), (-0.135, 0.1), (-0.085, 0.097), (-0.062, 0.085), (-0.062, 0.05)], 0.03)
    item.slab("steel", [(-0.135, 0.099), (-0.07, 0.106), (-0.062, 0.113), (-0.058, 0.104)], 0.013, bevel=0.001)
    # The barrel, the gas tube over it, and what joins them.
    item.rod("steel", (0, axis, -0.1), (0, axis, -0.44), 0.0085)
    item.rod("steel", (0, 0.08, -0.14), (0, 0.08, -0.345), 0.0105)
    item.slab("steel", [(-0.332, 0.034), (-0.332, 0.072), (-0.325, 0.093), (-0.352, 0.093), (-0.366, 0.07), (-0.358, 0.034)], 0.022)
    item.rod("steel", (0, 0.024, -0.29), (0, 0.024, -0.425), 0.003, sides=5)
    # The front sight between its ears, the brake at the muzzle.
    item.slab("steel", [(-0.392, 0.032), (-0.395, 0.062), (-0.402, 0.086), (-0.418, 0.086), (-0.424, 0.062), (-0.424, 0.032)], 0.02)
    for side in (-1, 1):
        item.slab("steel", [(-0.4, 0.084), (-0.402, 0.112), (-0.418, 0.112), (-0.421, 0.084)], 0.0035, x=side * 0.0085, bevel=0.001)
    item.rod("bright", (0, 0.084, -0.41), (0, 0.107, -0.41), 0.0018, sides=5)
    item.rod("steel", (0, axis, -0.428), (0, axis, -0.457), 0.0125, bevel=0.002)
    item.rod("bore", (0, axis, -0.4565), (0, axis, -0.4578), 0.0062)
    # The wood: under the barrel, over the gas tube, and the stock behind.
    item.slab("wood", [(-0.128, 0.008), (-0.128, 0.058), (-0.305, 0.058), (-0.312, 0.05), (-0.312, 0.024), (-0.3, 0.014), (-0.2, 0.002)], 0.046, bevel=0.009)
    item.slab("wood", [(-0.152, 0.066), (-0.152, 0.092), (-0.16, 0.098), (-0.285, 0.098), (-0.295, 0.09), (-0.295, 0.066)], 0.036, bevel=0.009)
    item.box("steel", (0, 0.036, -0.313), (0.044, 0.05, 0.01), bevel=0.003)
    item.slab("wood", [(0.205, 0.058), (0.205, 0.008), (0.25, 0.008), (0.3, -0.006), (0.446, -0.068), (0.452, 0.046), (0.3, 0.056)], 0.036, bevel=0.009)
    item.slab("steel", [(0.443, -0.071), (0.449, 0.05), (0.459, 0.044), (0.459, -0.064)], 0.036, bevel=0.003)
    # Somebody bound its stock.
    item.slab("cloth", [(0.292, -0.009), (0.292, 0.0595), (0.318, 0.058), (0.318, -0.018)], 0.041, bevel=0.007)
    item.slab("cloth", [(0.312, -0.018), (0.314, 0.0585), (0.342, 0.0565), (0.34, -0.028)], 0.0425, bevel=0.008, tone=0.85)
    # The grip, the trigger in its guard.
    item.slab("bakelite", [(0.074, 0.004), (0.118, 0.004), (0.128, -0.02), (0.153, -0.094), (0.146, -0.106), (0.116, -0.108), (0.106, -0.096), (0.09, -0.03)], 0.03, bevel=0.007)
    item.wire("steel", [(0, 0.002, 0.004), (0, -0.034, 0.0), (0, -0.04, 0.012), (0, -0.04, 0.07), (0, -0.026, 0.084)], 0.0055, 0.0018)
    item.wire("bright", [(0, 0.002, 0.042), (0, -0.014, 0.044), (0, -0.028, 0.036)], 0.0035, 0.003)
    # The magazine, curved forward, ribbed.
    front = [(-0.094, 0.008), (-0.1, -0.03), (-0.114, -0.07), (-0.136, -0.112)]
    back = [(-0.086, -0.132), (-0.062, -0.09), (-0.046, -0.046), (-0.036, 0.008)]
    item.slab("magazine", front + back, 0.027, bevel=0.004)
    for t in (0.3, 0.68):
        line = [(a[0] * (1 - t) + b[0] * t, a[1] * (1 - t) + b[1] * t - 0.004) for a, b in zip(front, back[::-1])]
        wide = 0.0045
        item.slab("magazine", [(z - wide, y) for z, y in line] + [(z + wide, y) for z, y in line[::-1]], 0.0305, bevel=0.0015)
    item.slab("steel", [(-0.141, -0.108), (-0.136, -0.117), (-0.086, -0.138), (-0.08, -0.131)], 0.03, bevel=0.0015)


def pistol(item):
    item.slab("steel", [(-0.116, 0.035), (-0.12, 0.05), (-0.116, 0.066), (-0.106, 0.071), (0.092, 0.071), (0.108, 0.06), (0.11, 0.035)], 0.028, bevel=0.0045)
    for k in range(6):
        item.box("steel", (0, 0.053, 0.056 + k * 0.0075), (0.0295, 0.028, 0.0035), bevel=0.001)
    item.box("bright", (0.0125, 0.062, -0.012), (0.006, 0.013, 0.045), bevel=0.001, tone=0.8)
    item.rod("bright", (0, 0.051, -0.11), (0, 0.051, -0.1245), 0.0075, bevel=0.001)
    item.rod("bore", (0, 0.051, -0.124), (0, 0.051, -0.1252), 0.0048)
    item.box("steel", (0, 0.074, -0.1), (0.003, 0.008, 0.01), bevel=0.0008)
    for side in (-1, 1):
        item.box("steel", (side * 0.006, 0.074, 0.088), (0.006, 0.008, 0.008), bevel=0.0008)
    # The frame, the hammer, the catches.
    item.slab("steel", [(-0.104, 0.024), (-0.104, 0.037), (0.108, 0.037), (0.122, 0.032), (0.106, 0.016), (0.1, 0.002), (0.04, 0.002), (-0.03, 0.012), (-0.09, 0.016)], 0.025, bevel=0.003)
    item.slab("bright", [(0.104, 0.04), (0.108, 0.058), (0.118, 0.066), (0.124, 0.062), (0.116, 0.052), (0.116, 0.04)], 0.008, bevel=0.001)
    item.slab("bright", [(0.062, 0.03), (0.066, 0.037), (0.098, 0.036), (0.096, 0.03)], 0.004, x=-0.0138, bevel=0.001)
    item.slab("bright", [(-0.02, 0.026), (-0.02, 0.033), (0.03, 0.033), (0.034, 0.026)], 0.003, x=-0.0135, bevel=0.001)
    item.wire("steel", [(0, 0.014, -0.034), (0, -0.012, -0.034), (0, -0.026, -0.022), (0, -0.029, 0.012), (0, -0.026, 0.05)], 0.0048, 0.0018)
    item.wire("bright", [(0, 0.008, 0.012), (0, -0.006, 0.014), (0, -0.018, 0.006)], 0.0032, 0.0026)
    # The grip: its plates, a star on each, and the foot of the magazine.
    item.slab("steel", [(0.042, 0.006), (0.1, 0.006), (0.122, -0.074), (0.07, -0.08)], 0.021, bevel=0.003)
    item.slab("bakelite", [(0.05, 0.002), (0.094, 0.002), (0.115, -0.068), (0.074, -0.073)], 0.031, bevel=0.005)
    for side in (-1, 1):
        item.rod("bright", (side * 0.0145, -0.032, 0.084), (side * 0.0165, -0.032, 0.084), 0.0085, sides=10, bevel=0.0008)
    item.slab("steel", [(0.064, -0.078), (0.124, -0.072), (0.126, -0.079), (0.066, -0.085)], 0.027, bevel=0.0015)


def bat(item):
    item.turned("wood", [(-0.45, 0.02), (-0.444, 0.028), (-0.432, 0.03), (-0.422, 0.026), (-0.41, 0.017), (-0.2, 0.0175), (-0.05, 0.022), (0.08, 0.03), (0.2, 0.0365), (0.38, 0.038), (0.425, 0.035), (0.445, 0.024)], sides=12)
    # Its handle is taped, turn over turn.
    tape = []
    for k in range(11):
        y = -0.408 + k * 0.019
        tape += [(y, 0.0178), (y + 0.003, 0.0205), (y + 0.018, 0.0192)]
    item.turned("cloth", tape, sides=10)
    item.turned("cloth", [(0.105, 0.032), (0.107, 0.0355), (0.128, 0.0365), (0.13, 0.034)], sides=12)
    # Barbed wire, wound round its head, and what holds it there: nails, some right through.
    turns, start, end = 5, 0.15, 0.415
    around = lambda t, r: (math.cos(t * turns * math.tau) * r, start + (end - start) * t, math.sin(t * turns * math.tau) * r)
    count = turns * 11
    item.wire("steel", [around(k / count, 0.0405) for k in range(count + 1)], 0.0022, sides=3, across=Vector((0, 0, 1)))
    for k in range(4, count, 4):
        x, y, z = around(k / count, 1.0)
        tangent = Vector((-z, 0, x))
        for lean in (-1, 1):
            tip = Vector((x, 0, z)) * 0.058 + tangent * 0.008 * lean
            item.spike("steel", [G(x * 0.04, y, z * 0.04), G(tip.x, y + 0.006 * lean, tip.z)], 0.0022, FREE, sides=3)
    chance = random.Random(4)
    for k in range(9):
        t, y = k * 2.4, 0.17 + 0.026 * k + chance.uniform(-0.006, 0.006)
        out = Vector((math.cos(t), chance.uniform(-0.15, 0.15), math.sin(t)))
        item.rod("bright", tuple(out * 0.03 + Vector((0, y, 0))), tuple(out * 0.0575 + Vector((0, y, 0))), 0.0024, sides=5)
        item.rod("bright", tuple(out * -0.036 + Vector((0, y, 0))), tuple(out * -0.0405 + Vector((0, y, 0))), 0.0055, sides=6)


def hammer(item):
    item.turned("wood", [(-0.5, 0.017), (-0.494, 0.022), (-0.45, 0.0225), (-0.38, 0.018), (0.0, 0.0175), (0.25, 0.019), (0.33, 0.0215), (0.498, 0.021)], sides=10, wide=1.25)
    item.box("bright", (0, 0.497, 0), (0.032, 0.008, 0.008), bevel=0.001)
    # Its head: square in the middle, its faces chamfered, worn bright where they strike.
    y = 0.41
    head = [(-0.158, 0.058), (-0.15, 0.064), (-0.1, 0.064), (-0.07, 0.054), (0.07, 0.054), (0.1, 0.064), (0.15, 0.064), (0.158, 0.058)]
    side = Vector((0, 0.383, 0.924))
    item.tube("paint", [(G(x, y, 0), r * 1.08, r * 1.08, FREE) for x, r in head], side, sides=8, caps=(True, True))
    for s in (-1, 1):
        face = [(0.155, 0.056), (0.166, 0.062), (0.174, 0.061), (0.18, 0.05)]
        item.tube("bright", [(G(s * x, y, 0), r * 1.08, r * 1.08, FREE) for x, r in face], side, sides=8, caps=(True, True))
    item.box("steel", (0, y - 0.066, 0), (0.07, 0.014, 0.062), bevel=0.004)
    item.box("steel", (0, y + 0.064, 0), (0.07, 0.012, 0.062), bevel=0.004)
    # Wire bound under it, tape where it is held.
    for k in range(5):
        h = 0.28 + k * 0.0085
        item.turned("steel", [(h, 0.019), (h + 0.002, 0.0235), (h + 0.006, 0.0235), (h + 0.008, 0.019)], sides=8, wide=1.2)
    tape = []
    for k in range(9):
        h = -0.43 + k * 0.026
        tape += [(h, 0.0195), (h + 0.004, 0.0238), (h + 0.025, 0.0215)]
    item.turned("cloth", tape, sides=10, wide=1.22)


def cog(teeth, radius, depth, at=(0.0, 0.0), turn=0.0):
    """The outline of a toothed wheel, seen from the side."""
    line = []
    for k in range(teeth):
        for along, out in ((-0.3, 0.0), (-0.16, 1.0), (0.16, 1.0), (0.3, 0.0)):
            t, r = (k + along) / teeth * math.tau + turn, radius - depth * (1.0 - out)
            line.append((at[0] + math.cos(t) * r, at[1] + math.sin(t) * r))
    return line


def part(item):
    """What moved a robot's neck, torn out with its wires: a clock's works, between two plates."""
    # The plates, cut away where nothing needs them, and the pillars that hold them apart.
    plate = [(-0.07, -0.05), (-0.078, -0.036), (-0.078, 0.012), (-0.05, 0.048), (0.006, 0.05), (0.02, 0.03), (0.052, 0.03), (0.062, 0.02), (0.062, -0.04), (0.05, -0.05), (0.014, -0.05), (0.004, -0.038), (-0.02, -0.038), (-0.032, -0.05)]
    for x, zone, tone in ((-0.042, "steel", 1.0), (0.03, "steel", 0.9)):
        item.slab(zone, plate, 0.0055, x=x, bevel=0.0012, tone=tone)
    for z, y in ((-0.066, -0.04), (-0.052, 0.036), (0.052, 0.02), (0.052, -0.04)):
        item.rod("bright", (-0.05, y, z), (0.038, y, z), 0.0042, sides=5)
        for x in (-0.0475, 0.0355):
            item.rod("bright", (x - 0.0025, y, z), (x + 0.0025, y, z), 0.0078, sides=6)
    # The train of wheels: a great one outside, what it drives inside, on their arbors.
    great, second, third = (-0.022, 0.004), (0.024, -0.012), (-0.046, -0.012)
    item.slab("brass", cog(22, 0.052, 0.0085, great), 0.0075, x=0.0465, bevel=0.0)
    item.slab("brass", cog(8, 0.0165, 0.0065, great, 0.2), 0.015, x=0.057, bevel=0.0, tone=0.85)
    item.slab("brass", cog(18, 0.034, 0.0065, second, 0.1), 0.006, x=0.012, bevel=0.0, tone=0.9)
    item.slab("brass", cog(18, 0.034, 0.0065, second, 0.3), 0.006, x=-0.02, bevel=0.0, tone=0.8)
    item.slab("steel", cog(9, 0.0165, 0.006, third), 0.036, x=-0.006, bevel=0.0)
    for (z, y), radius, reach in ((great, 0.0062, 0.069), (second, 0.005, 0.042), (third, 0.0045, 0.04)):
        item.rod("bright", (-0.054, y, z), (reach, y, z), radius, sides=8, bevel=0.0012)
    # The holes that lighten the great wheel are dark pits, its hub a boss.
    for k in range(5):
        t = k / 5 * math.tau
        z, y = great[0] + math.cos(t) * 0.0305, great[1] + math.sin(t) * 0.0305
        item.rod("rubber", (0.0495, y, z), (0.0507, y, z), 0.0068, sides=8)
    # The magnet that pulled it: a coil of copper between two cheeks, its core through them.
    at = lambda z: (-0.006, 0.0, z)
    turns = [(0.0, 0.026)]
    for k in range(6):
        turns += [(k / 6, 0.0235), ((k + 0.5) / 6, 0.027)]
    item.spun("copper", at(0.062), at(0.09), turns + [(1.0, 0.026)], sides=10)
    for z in (0.061, 0.0905):
        item.rod("rubber", at(z - 0.0025), at(z + 0.0025), 0.0315, sides=12, bevel=0.0012)
    item.rod("bright", at(0.09), at(0.0985), 0.0095, sides=8, bevel=0.0015)
    # Its wires, torn: two over the plates, one hanging from the coil.
    item.wire("red", [(-0.02, 0.024, 0.066), (-0.026, 0.052, 0.05), (-0.03, 0.062, 0.02), (-0.018, 0.06, -0.012), (-0.03, 0.066, -0.034)], 0.0034, sides=5)
    item.wire("rubber", [(0.006, 0.026, 0.064), (0.014, 0.05, 0.044), (0.006, 0.058, 0.014), (0.016, 0.064, -0.006)], 0.0034, sides=5)
    item.wire("red", [(-0.03, -0.012, 0.08), (-0.046, -0.034, 0.078), (-0.054, -0.054, 0.062), (-0.066, -0.058, 0.044)], 0.0034, sides=5)
    for a, b in (((-0.03, 0.066, -0.034), (-0.034, 0.0685, -0.045)), ((0.016, 0.064, -0.006), (0.02, 0.068, -0.016)), ((-0.066, -0.058, 0.044), (-0.073, -0.06, 0.036))):
        item.rod("copper", a, b, 0.0018, sides=4)


def camera(item):
    """A photographer's reflex of the seventies: a chromed body skinned in black, its lens, a prism, and in the shoe over
    it a flash as big as itself, wired to the front. Whoever wore it round the neck left its strap."""
    axis = -0.046
    # The body: a skin between two chromed plates, its corners cut.
    for zone, y, high, grow, bevel in (("leather", axis, 0.052, 0.0, 0.004), ("bright", axis + 0.033, 0.018, 0.002, 0.005), ("bright", axis - 0.032, 0.014, 0.001, 0.004)):
        item.box(zone, (0, y, 0.024), (0.138 + grow, high, 0.036 + grow), bevel=bevel)
    # The mount, the lens and its rings, the glass at the bottom of it.
    at = lambda z: (0, axis, z)
    item.rod("bright", at(0.008), at(-0.003), 0.032, sides=16, bevel=0.0015)
    item.spun("steel", at(0.0), at(-0.05), [(0, 0.0275), (0.3, 0.0275), (0.32, 0.029), (0.62, 0.029), (0.66, 0.026), (0.96, 0.026), (1, 0.0245)], sides=16, caps=(False, False))
    for k in range(16):
        t = k / 16 * math.tau
        item.box("steel", (math.cos(t) * 0.029, axis + math.sin(t) * 0.029, -0.0235), (0.004, 0.004, 0.013), bevel=0.001, turn=Matrix.Rotation(t, 3, "Y"), tone=0.8)
    item.spun("bright", at(-0.05), at(-0.052), [(0, 0.0245), (1, 0.0225)], sides=16, caps=(False, False))
    item.spun("bore", at(-0.052), at(-0.036), [(0, 0.0225), (1, 0.017)], sides=16, caps=(False, False))
    item.spun("glass", at(-0.036), at(-0.042), [(0, 0.017), (0.7, 0.011), (1, 0.003)], sides=12, caps=(False, True))
    # The prism, what it is wound, fired and set with, the shoe.
    item.slab("bright", [(-0.004, -0.008), (0.0, 0.012), (0.012, 0.019), (0.032, 0.019), (0.044, 0.004), (0.044, -0.008)], 0.05, bevel=0.005)
    item.box("bore", (0, 0.001, 0.0445), (0.018, 0.011, 0.003), bevel=0.001)
    for x, r, high in ((0.052, 0.0125, 0.01), (0.032, 0.007, 0.008), (-0.05, 0.0125, 0.012)):
        item.rod("bright", (x, -0.004, 0.024), (x, -0.004 + high, 0.024), r, sides=12, bevel=0.0012)
    item.slab("steel", [(0.02, 0.005), (0.02, 0.0085), (0.046, 0.0085), (0.05, 0.005)], 0.009, x=0.058, bevel=0.001)
    item.box("steel", (0, 0.0215, 0.022), (0.022, 0.006, 0.022), bevel=0.001)
    # The flash: its case, the white of its face in a mirror's frame, the lens over it, the maker's stripe.
    item.box("leather", (0, 0.062, 0.018), (0.096, 0.072, 0.052), bevel=0.006, tone=1.25)
    item.box("bright", (0, 0.066, -0.01), (0.09, 0.052, 0.008), bevel=0.002)
    item.box("lamp", (0, 0.066, -0.0145), (0.08, 0.042, 0.004), bevel=0.001)
    for k in range(7):
        item.box("bright", (-0.036 + 0.012 * k, 0.066, -0.0168), (0.0012, 0.042, 0.0012), bevel=0)
    item.box("red", (0.0, 0.0335, -0.0085), (0.09, 0.005, 0.003), bevel=0.0008)
    item.box("steel", (0, 0.062, 0.0455), (0.07, 0.046, 0.004), bevel=0.001)
    item.rod("red", (0.022, 0.05, 0.047), (0.022, 0.05, 0.0505), 0.005, sides=8, bevel=0.001)
    # Its cable, down to the front of the body.
    item.wire("leather", [(-0.046, 0.045, 0.004), (-0.066, 0.036, -0.012), (-0.07, 0.004, -0.018), (-0.056, -0.018, -0.01), (-0.05, -0.02, 0.006)], 0.0026, sides=5)
    # The strap, fallen round the back.
    for s in (-1, 1):
        item.rod("bright", (s * 0.069, axis + 0.03, 0.024), (s * 0.075, axis + 0.03, 0.024), 0.004, sides=6)
    item.wire("cloth", [(-0.074, axis + 0.03, 0.024), (-0.08, axis - 0.01, 0.034), (-0.05, axis - 0.045, 0.054), (0.0, axis - 0.051, 0.06), (0.05, axis - 0.045, 0.054), (0.08, axis - 0.01, 0.034), (0.074, axis + 0.03, 0.024)], 0.007, 0.0016, across=Vector((0, 0, 1)))


def flashlight(item):
    """A track inspector's torch: a head as wide as a saucer on an enamelled barrel, its switch under the thumb, the
    chain of its cap, the strap it is hung on a coat by. It lies on its head's rim and on its cap: its barrel leans."""
    # From the head's rim down to the cap: the barrel sinks behind the head.
    axis = lambda z: -0.0225 * max(z + 0.03, 0.0) / 0.16
    at = lambda z: (0, axis(z), z)
    # The head: a cone of pressed steel, its bezel screwed on, a rubber ring against knocks.
    item.spun("paint", at(-0.02), at(-0.104), [(0, 0.026), (0.12, 0.03), (0.55, 0.044), (0.85, 0.05), (1, 0.051)], sides=20, caps=(False, False))
    item.spun("bright", at(-0.1), at(-0.128), [(0, 0.052), (0.08, 0.0545), (0.85, 0.0545), (1, 0.052)], sides=20, caps=(False, False))
    for k in range(20):
        t = k / 20 * math.tau
        item.box("bright", (math.cos(t) * 0.0545, math.sin(t) * 0.0545, -0.1135), (0.003, 0.005, 0.016), bevel=0.0008, turn=Matrix.Rotation(t, 3, "Y"), tone=0.85)
    item.spun("rubber", at(-0.092), at(-0.1), [(0, 0.05), (0.2, 0.0545), (0.8, 0.0545), (1, 0.051)], sides=20, caps=(False, False))
    # In it, the reflector and the glass, a little sunk.
    item.spun("bright", at(-0.128), at(-0.12), [(0, 0.052), (0.3, 0.049), (1, 0.047)], sides=20, caps=(False, False))
    item.spun("lit", at(-0.12), at(-0.1245), [(0, 0.0475), (0.55, 0.034), (0.85, 0.018), (1, 0.004)], sides=20, caps=(False, True))
    # The barrel, two batteries long, rolled at both ends, knurled where it is held.
    item.spun("bright", at(-0.026), at(-0.012), [(0, 0.028), (0.2, 0.0295), (0.8, 0.0295), (1, 0.027)], sides=16, caps=(False, False))
    item.spun("paint", at(-0.016), at(0.104), [(0, 0.0235), (1, 0.0235)], sides=16, caps=(False, False))
    for k in range(7):
        z = 0.03 + 0.0095 * k
        item.spun("steel", at(z), at(z + 0.0055), [(0, 0.0236), (0.25, 0.0252), (0.75, 0.0252), (1, 0.0236)], sides=16, caps=(False, False))
    item.spun("bright", at(0.1), at(0.13), [(0, 0.0245), (0.1, 0.0262), (0.72, 0.0262), (0.9, 0.022), (1, 0.014)], sides=16, caps=(False, True))
    for k in range(12):
        t = k / 12 * math.tau
        x, y, z = at(0.112)
        item.box("bright", (x + math.cos(t) * 0.0262, y + math.sin(t) * 0.0262, z), (0.0024, 0.004, 0.016), bevel=0.0006, turn=Matrix.Rotation(t, 3, "Y"), tone=0.8)
    # The switch: a plate, its slot, the slide the thumb pushes, a button behind it.
    top = lambda z, up: (0, axis(z) + 0.0235 + up, z)
    item.box("steel", top(0.006, 0.0012), (0.017, 0.0035, 0.044), bevel=0.0012)
    item.box("bore", top(0.004, 0.0032), (0.006, 0.0012, 0.024), bevel=0)
    item.box("bright", top(-0.001, 0.0052), (0.0115, 0.005, 0.012), bevel=0.0014)
    for k in range(3):
        item.box("steel", top(-0.0045 + 0.0035 * k, 0.0081), (0.0115, 0.0012, 0.0012), bevel=0)
    item.rod("bright", top(0.0215, 0.0025), top(0.0215, 0.0055), 0.0042, sides=10, bevel=0.0008)
    # The clip along its side, the ring of the cap, the strap through both.
    x = 0.0255
    item.wire("steel", [(x, axis(0.02), 0.012), (x + 0.007, axis(0.02), 0.02), (x + 0.006, axis(0.06), 0.06), (x + 0.001, axis(0.085), 0.086), (x + 0.004, axis(0.09), 0.094)], 0.0055, 0.0012, across=Vector((0, 0, 1)))
    y = axis(0.13)
    item.wire("bright", [(0, y + 0.012, 0.126), (0, y + 0.014, 0.1295), (0, y + 0.004, 0.13), (0, y - 0.003, 0.1295), (0, y - 0.001, 0.126)], 0.0016, sides=5)
    item.wire("cloth", [(-0.0255, axis(0.09), 0.09), (-0.036, axis(0.07) - 0.004, 0.066), (-0.041, -0.022, 0.03), (-0.039, -0.031, -0.006), (-0.031, -0.024, -0.016), (-0.026, -0.006, -0.0165)], 0.0065, 0.0012, across=Vector((0, 0, 1)))


def ammo(item):
    # A tin: pressed panels, a lid that overhangs, a yellow band round it.
    item.box("tin", (0, -0.026, 0), (0.396, 0.166, 0.254), bevel=0.012)
    item.box("band", (0, -0.07, 0), (0.401, 0.044, 0.259), bevel=0.0125)
    item.box("tin", (0, 0.066, 0), (0.416, 0.034, 0.276), bevel=0.007)
    item.box("tin", (0, 0.084, 0), (0.37, 0.01, 0.23), bevel=0.004, tone=0.9)
    for s in (-1, 1):
        for x in (-0.13, 0.13):
            item.box("tin", (x, -0.006, s * 0.127), (0.09, 0.075, 0.012), bevel=0.004)
        # Three rounds in relief on each face.
        for k in (-1, 0, 1):
            item.cartridge((k * 0.032, -0.046, s * 0.129), (k * 0.032, 0.042, s * 0.129), 0.0125)
        # A handle at each end, over a catch.
        item.box("steel", (s * 0.203, 0.05, 0), (0.014, 0.058, 0.06), bevel=0.003)
        item.wire("steel", [(s * 0.198, 0.0, -0.055), (s * 0.21, -0.004, -0.055), (s * 0.21, -0.03, -0.045), (s * 0.21, -0.03, 0.045), (s * 0.21, -0.004, 0.055), (s * 0.198, 0.0, 0.055)], 0.0045, sides=5, across=Vector((0, 0, 1)))
    # A belt of them, left on the lid under a strap.
    for k in range(9):
        x = -0.124 + k * 0.031
        item.cartridge((x, 0.1, 0.062 - 0.006 * (k % 2)), (x, 0.1, -0.075 - 0.006 * (k % 2)), 0.0135)
    item.box("cloth", (0, 0.1, 0.022), (0.3, 0.03, 0.03), bevel=0.006)


def first_aid(item):
    # An enamelled case, its two halves shut on a seal, bound by two straps.
    item.box("enamel", (0, -0.034, 0), (0.392, 0.066, 0.292), bevel=0.014)
    item.box("enamel", (0, 0.03, 0), (0.392, 0.066, 0.292), bevel=0.014)
    item.box("steel", (0, -0.002, 0), (0.388, 0.012, 0.288), bevel=0.003, tone=0.6)
    for x in (-0.142, 0.142):
        y, z, cut = 0.068, 0.1485, 0.015
        corners = [(z - cut, y), (z, y - cut), (z, cut - y), (z - cut, -y), (cut - z, -y), (-z, cut - y), (-z, y - cut), (cut - z, y)]
        item.slab("cloth", [(z, y - 0.002) for z, y in corners], 0.032, x=x, bevel=0.0015)
        item.box("steel", (x, 0.012, 0.1495), (0.04, 0.03, 0.006), bevel=0.002)
    # The cross, raised on the lid and on both sides.
    item.box("cross", (0, 0.064, 0), (0.17, 0.008, 0.056), bevel=0.0025)
    item.box("cross", (0, 0.064, 0), (0.056, 0.0082, 0.17), bevel=0.0025)
    for s in (-1, 1):
        item.box("cross", (0, 0.03, s * 0.1465), (0.048, 0.015, 0.006), bevel=0.0015)
        item.box("cross", (0, 0.03, s * 0.1465), (0.015, 0.048, 0.0062), bevel=0.0015)
        item.box("steel", (s * 0.197, 0.0, 0), (0.008, 0.05, 0.05), bevel=0.002)
    # Its handle, in front.
    item.wire("steel", [(-0.06, -0.006, 0.142), (-0.06, -0.01, 0.158), (0.06, -0.01, 0.158), (0.06, -0.006, 0.142)], 0.005, sides=5, across=Vector((0, 0, 1)))


def engine(item):
    """A three-cylinder diesel and the generator it turns, 1.1 m long, its lever's stand over the generator. Its
    side along `-z` is the one players see, set on a car's mount: its belt, its pump, its dials."""
    # The skid it is dragged on: two channels turned up at their ends, and what ties them.
    for s in (-1, 1):
        item.slab("steel", [(s * 0.235, -0.425), (s * 0.315, -0.425), (s * 0.315, -0.35), (s * 0.235, -0.35)], 0.98, bevel=0.006)
        for e in (-1, 1):
            item.box("steel", (e * 0.515, -0.375, s * 0.275), (0.07, 0.075, 0.08), bevel=0.012)
    for x in (-0.46, -0.05, 0.42):
        item.box("steel", (x, -0.375, 0), (0.08, 0.05, 0.5), bevel=0.004, tone=0.8)
    # The crankcase: its sump, its belly, its covers bolted on.
    item.box("cast", (-0.1, -0.335, 0), (0.54, 0.09, 0.27), bevel=0.02)
    item.box("paint", (-0.1, -0.185, 0), (0.6, 0.25, 0.38), bevel=0.018)
    item.box("paint", (-0.1, -0.055, 0), (0.62, 0.03, 0.4), bevel=0.006, tone=0.9)
    for s in (-1, 1):
        for x in (-0.29, -0.1, 0.09):
            item.box("cast", (x, -0.2, s * 0.193), (0.145, 0.15, 0.014), bevel=0.005)
            for dx, dy in ((-0.055, 0.058), (0.055, 0.058), (0.0, -0.058)):
                item.rod("bright", (x + dx, -0.2 + dy, s * 0.199), (x + dx, -0.2 + dy, s * 0.206), 0.008, sides=5)
    # The cylinders: finned barrels, their heads, their rocker covers held down by a brass nut.
    for x in (-0.29, -0.1, 0.09):
        item.box("cast", (x, 0.06, 0), (0.135, 0.22, 0.22), bevel=0.02)
        for k in range(6):
            item.box("cast", (x, -0.015 + k * 0.03, 0), (0.168, 0.011, 0.27), bevel=0, tone=1.15)
        item.box("steel", (x, 0.185, 0), (0.165, 0.05, 0.28), bevel=0.006)
        item.box("red", (x, 0.243, 0), (0.12, 0.08, 0.22), bevel=0.02)
        item.rod("brass", (x, 0.278, 0), (x, 0.3, 0), 0.016, sides=6, bevel=0.003)
        for dz in (-0.12, 0.12):
            item.rod("bright", (x + 0.062, 0.2, dz), (x + 0.062, 0.224, dz), 0.0095, sides=6)
    # The pump along its side, a copper line to each injector, looped as they all are, and its filter.
    item.box("steel", (-0.1, 0.005, -0.222), (0.36, 0.07, 0.06), bevel=0.008)
    for x in (-0.24, -0.1, 0.04):
        item.rod("brass", (x, 0.035, -0.222), (x, 0.064, -0.222), 0.014, sides=6, bevel=0.003)
        head = x + (0.01 if x > -0.1 else -0.01 if x < -0.1 else 0) + (0.04 if x > 0 else -0.04 if x < -0.2 else 0)
        item.wire("copper", [(x, 0.06, -0.222), (x, 0.11, -0.232), (x + 0.02, 0.15, -0.215), (head, 0.2, -0.17), (head, 0.215, -0.13)], 0.0055, sides=5)
    item.spun("red", (0.145, -0.09, -0.235), (0.145, 0.03, -0.235), [(0, 0.03), (0.06, 0.038), (0.85, 0.038), (1, 0.03)], sides=10)
    item.rod("steel", (0.145, 0.03, -0.235), (0.145, 0.05, -0.235), 0.044, sides=10, bevel=0.004)
    # The exhaust, on the other side: a stub from each head into the manifold, up to a silencer lying behind.
    for x in (-0.29, -0.1, 0.09):
        item.wire("rust", [(x, 0.185, 0.12), (x, 0.185, 0.2), (x + 0.015, 0.21, 0.235)], 0.026, sides=7)
    item.spun("rust", (-0.36, 0.215, 0.245), (0.15, 0.215, 0.245), [(0, 0.024), (0.03, 0.032), (0.97, 0.032), (1, 0.024)], sides=9)
    item.wire("rust", [(-0.33, 0.22, 0.245), (-0.37, 0.28, 0.24), (-0.35, 0.345, 0.225)], 0.026, sides=7)
    item.spun("rust", (-0.38, 0.352, 0.21), (0.06, 0.352, 0.21), [(0, 0.022), (0.04, 0.056), (0.12, 0.062), (0.88, 0.062), (0.96, 0.056), (1, 0.022)], sides=11)
    for x in (-0.3, -0.03):
        item.spun("steel", (x - 0.012, 0.352, 0.21), (x + 0.012, 0.352, 0.21), [(0, 0.0655), (1, 0.0655)], sides=11)
    item.wire("rust", [(0.05, 0.352, 0.21), (0.1, 0.356, 0.21), (0.125, 0.39, 0.21), (0.125, 0.42, 0.21)], 0.022, sides=7)
    # The radiator at its rear: a frame, its core, its cap, the hose to the first head.
    item.box("steel", (-0.49, -0.07, 0), (0.05, 0.5, 0.46), bevel=0.01)
    for e in (-1, 1):
        item.box("bore", (-0.49 + e * 0.024, -0.07, 0), (0.008, 0.42, 0.38), bevel=0)
        for k in range(11):
            item.box("cast", (-0.49 + e * 0.027, -0.255 + k * 0.037, 0), (0.01, 0.007, 0.38), bevel=0, tone=1.2)
    item.box("brass", (-0.49, 0.2, 0), (0.075, 0.06, 0.42), bevel=0.014)
    item.rod("brass", (-0.49, 0.225, -0.12), (-0.49, 0.262, -0.12), 0.026, sides=8, bevel=0.005)
    item.wire("rubber", [(-0.47, 0.2, 0.05), (-0.42, 0.225, 0.05), (-0.37, 0.2, 0.04)], 0.024, sides=7)
    # The tank across its back, strapped over the radiator.
    item.spun("red", (-0.445, 0.345, -0.27), (-0.445, 0.345, 0.13), [(0, 0.045), (0.02, 0.068), (0.05, 0.075), (0.95, 0.075), (0.98, 0.068), (1, 0.045)], sides=12)
    for z in (-0.19, 0.05):
        item.spun("steel", (-0.445, 0.345, z - 0.012), (-0.445, 0.345, z + 0.012), [(0, 0.078), (1, 0.078)], sides=12)
        item.box("steel", (-0.445, 0.25, z), (0.03, 0.08, 0.024), bevel=0)
    item.rod("brass", (-0.445, 0.41, -0.07), (-0.445, 0.424, -0.07), 0.024, sides=8, bevel=0.003)
    # The generator it turns: a ribbed drum, its bell slotted, its feet.
    item.spun("paint", (0.2, -0.15, 0), (0.47, -0.15, 0), [(0, 0.16), (0.03, 0.182), (0.97, 0.182), (1, 0.16)], sides=16)
    for k in range(6):
        x = 0.235 + k * 0.038
        item.spun("paint", (x - 0.006, -0.15, 0), (x + 0.006, -0.15, 0), [(0, 0.194), (1, 0.194)], sides=16)
    item.spun("cast", (0.47, -0.15, 0), (0.53, -0.15, 0), [(0, 0.172), (0.5, 0.165), (0.9, 0.12), (1, 0.06)], sides=16)
    for k in range(8):
        t = k * math.tau / 8
        item.box("bore", (0.513, -0.15 + math.sin(t) * 0.12, math.cos(t) * 0.12), (0.03, 0.034, 0.034), bevel=0)
    for s in (-1, 1):
        item.box("cast", (0.335, -0.33, s * 0.12), (0.2, 0.07, 0.07), bevel=0.008)
    # The belt, on its lane side: the crank's flywheel (a model of its own) to the generator's pulley.
    big, small = ((-0.29, -0.2), 0.105), ((0.335, -0.15), 0.052)
    for (x, y), r in (big, small):
        item.rod("steel", (x, y, -0.18), (x, y, -0.292), 0.02, sides=8)
    ring = []
    dx, dy = small[0][0] - big[0][0], small[0][1] - big[0][1]
    lean = math.atan2(dy, dx)
    for ((x, y), r), start in ((small, lean - math.pi / 2), (big, lean + math.pi / 2)):
        ring += [(x + math.cos(start + math.pi * k / 7) * r, y + math.sin(start + math.pi * k / 7) * r, -0.273) for k in range(8)]
    ring.append(ring[0])
    item.wire("rubber", ring, 0.004, 0.013, across=Vector((1, 0, 0)))
    # The stand of its lever, over the generator: its dials, its lamp, its cables down to the generator.
    item.box("steel", (0.29, 0.07, 0), (0.24, 0.12, 0.26), bevel=0.008)
    item.box("paint", (0.29, 0.255, 0), (0.29, 0.29, 0.24), bevel=0.014)
    item.box("steel", (0.29, 0.405, 0), (0.31, 0.022, 0.26), bevel=0.005)
    for x, y, r in ((0.222, 0.3, 0.05), (0.345, 0.3, 0.05), (0.285, 0.185, 0.032)):
        item.spun("bright", (x, y, -0.118), (x, y, -0.134), [(0, r), (0.7, r), (1, r * 0.9)], sides=14)
        item.rod("dial", (x, y, -0.13), (x, y, -0.1352), r * 0.84, sides=14)
        t = 0.6 + x * 9
        item.slab("bore", [(-0.1366, y - 0.004), (-0.1358, y - 0.004), (-0.1358, y + 0.004), (-0.1366, y + 0.004)], 0.006, x=x, bevel=0)
        item.wire("bore", [(x, y, -0.1364), (x + math.cos(t) * r * 0.68, y + math.sin(t) * r * 0.68, -0.1364)], 0.0028, 0.001, across=Vector((0, 0, 1)))
    item.rod("red", (0.375, 0.185, -0.118), (0.375, 0.185, -0.136), 0.016, sides=8, bevel=0.004)
    item.rod("brass", (0.197, 0.185, -0.118), (0.197, 0.185, -0.132), 0.013, sides=6, bevel=0.002)
    for z, drop in ((-0.06, 0.0), (0.0, 0.02), (0.06, 0.0)):
        item.wire("rubber", [(0.43, 0.2 - drop, z), (0.475, 0.19 - drop, z), (0.49, 0.1, z), (0.47, 0.0, z), (0.42, -0.01, z)], 0.012, sides=6)
    # The quadrant its lever runs in: two arcs of brass on their feet.
    for z in (-0.03, 0.03):
        arc = [(0.25 + math.sin(t) * 0.12, 0.4 + math.cos(t) * 0.1, z) for t in (math.radians(d) for d in range(-84, 85, 14))]
        item.wire("brass", arc, 0.009, 0.005, across=Vector((0, 0, 1)))
    # A maker's plate, and an eye to lift it by.
    item.box("brass", (-0.1, -0.058, -0.203), (0.13, 0.03, 0.006), bevel=0.001)
    item.wire("bright", [(0.195, 0.12, 0.05), (0.195, 0.16, 0.05), (0.195, 0.175, 0.0), (0.195, 0.16, -0.05), (0.195, 0.12, -0.05)], 0.011, sides=6)


def engine_wheel(item):
    """The flywheel on its crank, turning around `z`: a heavy rim, five spokes, a hub."""
    rim, z = 0.15, 0.022
    profile = [(rim - 0.026, -z), (rim - 0.004, -z), (rim, -z + 0.004), (rim, z - 0.004), (rim - 0.004, z), (rim - 0.026, z), (rim - 0.026, -z)]
    count = 20
    rows = [[G(math.cos(t) * r, math.sin(t) * r, d) for r, d in profile] for t in (k * math.tau / count for k in range(count + 1))]
    item.surface("steel", rows, [FREE] * len(rows), closed=False)
    for k in range(5):
        t = k * math.tau / 5
        a, b = (math.cos(t) * 0.02, math.sin(t) * 0.02, 0), (math.cos(t) * 0.13, math.sin(t) * 0.13, 0)
        item.wire("steel", [a, b], 0.013, 0.008, across=Vector((-math.sin(t), 0, math.cos(t))), sides=6)
    item.rod("bright", (0, 0, -0.028), (0, 0, 0.026), 0.034, sides=10, bevel=0.006)
    # A mark on its rim, to see it turn.
    item.box("red", (rim - 0.013, 0, 0), (0.028, 0.034, 0.047), bevel=0.002)


def engine_lever(item):
    """Its lever, from its pivot up, thrown along `x`: a flat bar in the quadrant, its catch, its grip."""
    item.rod("bright", (0, 0, -0.04), (0, 0, 0.04), 0.016, sides=8, bevel=0.003)
    item.slab("steel", [(-0.017, -0.02), (0.017, -0.02), (0.017, 0.13), (0.011, 0.26), (-0.011, 0.26), (-0.017, 0.13)], 0.026, bevel=0.004)
    item.turned("bright", [(0.25, 0.012), (0.255, 0.019), (0.268, 0.019), (0.273, 0.013)], sides=9)
    item.turned("red", [(0.27, 0.014), (0.285, 0.021), (0.33, 0.024), (0.375, 0.021), (0.39, 0.024), (0.41, 0.026), (0.428, 0.02), (0.436, 0.008)], sides=11)
    # The catch, squeezed with the grip, and its rod down to the notches.
    item.wire("bright", [(0.017, 0.25, 0), (0.036, 0.275, 0), (0.04, 0.34, 0)], 0.007, 0.004, across=Vector((0, 1, 0)))
    item.rod("bright", (0.024, 0.115, 0), (0.021, 0.256, 0), 0.0045, sides=5)


# The foot of each bell of the horns, across: a long one, low, a shorter one, higher.
BELLS = ((-0.1, 0.09, 1.0), (0.1, 0.075, 0.84))


def horn(item):
    """A pair of air horns facing `+x`, on the plate that hangs on a car's bracket: 0.36 m long, 0.42 wide."""
    item.box("paint", (-0.168, 0, 0), (0.018, 0.28, 0.4), bevel=0.004)
    for y in (-0.115, 0.115):
        for z in (-0.175, 0.175):
            item.rod("bright", (-0.16, y, z), (-0.148, y, z), 0.012, sides=6)
    # What it stands on, and the grip it is carried by.
    item.box("steel", (-0.09, -0.141, 0), (0.16, 0.016, 0.34), bevel=0.003)
    for z in (-0.13, 0.13):
        item.slab("steel", [(z - 0.008, -0.14), (z + 0.008, -0.14), (z + 0.008, -0.05), (z - 0.008, -0.05)], 0.12, x=-0.1, bevel=0.002)
    item.wire("steel", [(-0.16, 0.1, -0.06), (-0.14, 0.142, -0.05), (-0.14, 0.142, 0.05), (-0.16, 0.1, 0.06)], 0.009, sides=6, across=Vector((1, 0, 0)))
    for z, radius, _ in BELLS:
        # The chamber where the air beats a steel sheet: two flanges bolted together.
        r = radius * 0.78
        item.spun("steel", (-0.155, 0, z), (-0.07, 0, z), [(0, r * 0.6), (0.12, r * 0.86), (0.4, r * 0.9), (0.42, r * 1.12), (0.72, r * 1.12), (0.74, r * 0.8), (0.95, r * 0.5), (1, r * 0.42)], sides=14)
        for k in range(8):
            t = (k + 0.5) * math.tau / 8
            y, dz = math.sin(t) * r, math.cos(t) * r
            item.rod("bright", (-0.128, y, z + dz), (-0.086, y, z + dz), 0.0062, sides=5)
    # The air: a valve between them, its pipe, a tap.
    item.wire("copper", [(-0.13, -0.03, -0.06), (-0.13, -0.075, -0.03), (-0.13, -0.075, 0.03), (-0.13, -0.03, 0.06)], 0.0095, sides=7)
    item.box("brass", (-0.13, -0.075, 0), (0.04, 0.04, 0.045), bevel=0.006)
    item.wire("copper", [(-0.13, -0.075, 0.0), (-0.13, -0.11, 0.0), (-0.16, -0.12, 0.0)], 0.0095, sides=7)


def horn_bells(item):
    """The bells of the horns, from where the chambers let them out: brass, flared, dark inside."""
    for z, radius, long in BELLS:
        y = 0.0
        reach = 0.235 * long
        outside = [(0.0, 0.022), (0.05, 0.019), (0.3, 0.021), (0.55, 0.029), (0.74, 0.043), (0.88, 0.063), (0.97, 0.086), (1.0, 0.093), (1.004, 0.0925)]
        flare = radius / 0.093
        item.spun("brass", (0, y, z), (reach, y, z), [(t, r * flare) for t, r in outside], sides=16, caps=(True, False))
        inside = [(0.7, 0.036), (0.86, 0.056), (0.96, 0.08), (1.004, 0.0925)]
        item.spun("brass", (0, y, z), (reach, y, z), [(t, r * flare) for t, r in inside], sides=16, caps=(False, False), both=True)
        item.spun("bore", (0, y, z), (reach, y, z), [(0.68, 0.034 * flare), (0.705, 0.037 * flare)], sides=16)
        for t in (0.07, 0.42):
            item.spun("steel", (reach * t - 0.006, y, z), (reach * t + 0.006, y, z), [(0, 0.028 * flare), (1, 0.028 * flare)], sides=12)
    # What braces them.
    item.box("steel", (0.1, 0.0, 0.0), (0.012, 0.016, 0.16), bevel=0.002)


def battery(item):
    """A train's battery, 0.8 m long, 0.7 tall and 0.55 deep: six cells of lead in a steel cradle, bridged by
    copper bars. Its front is towards `-z`, with the slot of its gauge, whose light is the game's."""
    # The cradle: skids, a tray, posts, a rail around.
    for z in (-0.2, 0.2):
        item.box("steel", (0, -0.33, z), (0.8, 0.04, 0.07), bevel=0.004)
    item.box("paint", (0, -0.285, 0), (0.78, 0.05, 0.53), bevel=0.006)
    for x in (-0.375, 0.375):
        for z in (-0.25, 0.25):
            item.box("paint", (x, -0.02, z), (0.045, 0.5, 0.045), bevel=0.004)
    for z in (-0.255, 0.255):
        for y in (-0.08, 0.215):
            item.box("paint", (0, y, z), (0.78, 0.05, 0.022), bevel=0.004)
    for x in (-0.38, 0.38):
        for y in (-0.08, 0.215):
            item.box("paint", (x, y, 0), (0.022, 0.05, 0.5), bevel=0.004)
        # What it is dragged by.
        item.wire("bright", [(x, 0.06, -0.12), (x * 1.045, 0.075, -0.12), (x * 1.045, 0.075, 0.12), (x, 0.06, 0.12)], 0.011, sides=6)
    # The cells, their lids, their caps and their posts.
    for i, x in enumerate((-0.235, 0.0, 0.235)):
        for z in (-0.118, 0.118):
            item.box("rubber", (x, -0.02, z), (0.225, 0.5, 0.225), bevel=0.008)
            item.box("rubber", (x, 0.24, z), (0.2, 0.03, 0.2), bevel=0.008, tone=1.5)
            for dx in (-0.045, 0.045):
                item.rod("red" if (i + (z > 0)) % 2 else "bright", (x + dx, 0.25, z * 0.72), (x + dx, 0.272, z * 0.72), 0.017, sides=8, bevel=0.003)
            for dx in (-0.075, 0.075):
                item.rod("brass", (x + dx, 0.25, z * 1.3), (x + dx, 0.3, z * 1.3), 0.015, sides=8)
                item.rod("bright", (x + dx, 0.285, z * 1.3), (x + dx, 0.298, z * 1.3), 0.024, sides=6)
    # From a cell to the next, and at the end of a row to the other.
    for z in (-0.153, 0.153):
        for x in (-0.1175, 0.1175):
            item.box("copper", (x, 0.281, z), (0.13, 0.008, 0.034), bevel=0.001)
    item.box("copper", (0.31, 0.281, 0), (0.034, 0.008, 0.34), bevel=0.001)
    # Where the car's cables are clamped: two leads, up over the rail.
    for z, zone in ((-0.153, "red"), (0.153, "rubber")):
        item.box("brass", (-0.31, 0.3, z), (0.05, 0.035, 0.045), bevel=0.004)
        item.wire(zone, [(-0.31, 0.31, z), (-0.35, 0.335, z * 0.9), (-0.385, 0.3, z * 0.6), (-0.392, 0.23, z * 0.5)], 0.014, sides=6)
    # The gauge's plate: a slot, a mark each quarter; a maker's plate beside it.
    item.box("steel", (0.235, 0.068, -0.262), (0.16, 0.245, 0.014), bevel=0.003)
    item.box("bore", (0.21, 0.068, -0.27), (0.05, 0.21, 0.004), bevel=0)
    for k in range(5):
        item.box("bright", (0.262, -0.032 + 0.05 * k, -0.27), (0.03 if k % 2 else 0.042, 0.006, 0.004), bevel=0)
    item.box("brass", (-0.2, 0.07, -0.262), (0.2, 0.09, 0.008), bevel=0.002)
    for x in (-0.285, -0.115):
        item.rod("bright", (x, 0.07, -0.264), (x, 0.07, -0.27), 0.006, sides=6)


ITEMS = {
    "rifle": (rifle, ["steel", "bright", "bore", "wood", "bakelite", "magazine", "cloth"]),
    "pistol": (pistol, ["steel", "bright", "bore", "bakelite"]),
    "bat": (bat, ["wood", "cloth", "steel", "bright"]),
    "hammer": (hammer, ["wood", "paint", "bright", "steel", "cloth"]),
    "part": (part, ["steel", "bright", "brass", "copper", "red", "rubber"]),
    "camera": (camera, ["bright", "steel", "leather", "bore", "glass", "lamp", "red", "cloth"]),
    "flashlight": (flashlight, ["paint", "bright", "steel", "rubber", "bore", "cloth", "lit"]),
    "ammo": (ammo, ["tin", "band", "steel", "brass", "copper", "cloth"]),
    "first_aid": (first_aid, ["enamel", "steel", "cross", "cloth"]),
    "engine": (engine, ["paint", "cast", "steel", "bright", "red", "brass", "copper", "rust", "rubber", "dial", "bore"]),
    "engine_wheel": (engine_wheel, ["steel", "bright", "red"]),
    "engine_lever": (engine_lever, ["steel", "bright", "red"]),
    "horn": (horn, ["paint", "steel", "bright", "brass", "copper"]),
    "horn_bells": (horn_bells, ["brass", "bore", "steel"]),
    "battery": (battery, ["paint", "steel", "bright", "red", "brass", "copper", "rubber", "bore"]),
}

names = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else list(ITEMS)
for name in names:
    build, zones = ITEMS[name]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    item = Item(zones)
    build(item)
    # Shade reaches a third of what is held in a hand: lit as whoever holds it (alpha 0).
    bake_shade(item, reach=0.2 if name in ("engine", "battery") else 0.06, alpha=0.0, lift=0.0012)
    made = built(item, name, angle=40, metres=0.4)
    # Its flat faces stay flat: only the cut edges between them round the light.
    made.modifiers.new("Weighted", "WEIGHTED_NORMAL").keep_sharp = True
    (MODELS / "items").mkdir(exist_ok=True)
    write(MODELS / "items" / f"{name}.glb", export_animations=False, export_apply=True)
