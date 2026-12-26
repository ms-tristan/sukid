"""Builds what players hold and take: crates/client/assets/models/items/<name>.glb.

What is left in the tunnels of an army's stores and a depot's tools: an assault rifle with a wooden
stock and its bakelite magazine, an officer's pistol, a bat wound in barbed wire, a gang's sledgehammer,
a tin of cartridges, a first aid case.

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


ITEMS = {
    "rifle": (rifle, ["steel", "bright", "bore", "wood", "bakelite", "magazine", "cloth"]),
    "pistol": (pistol, ["steel", "bright", "bore", "bakelite"]),
    "bat": (bat, ["wood", "cloth", "steel", "bright"]),
    "hammer": (hammer, ["wood", "paint", "bright", "steel", "cloth"]),
    "ammo": (ammo, ["tin", "band", "steel", "brass", "copper", "cloth"]),
    "first_aid": (first_aid, ["enamel", "steel", "cross", "cloth"]),
}

names = sys.argv[sys.argv.index("--") + 1 :] if "--" in sys.argv else list(ITEMS)
for name in names:
    build, zones = ITEMS[name]
    bpy.ops.wm.read_factory_settings(use_empty=True)
    item = Item(zones)
    build(item)
    # Shade reaches a third of what is held in a hand: lit as whoever holds it (alpha 0).
    bake_shade(item, reach=0.06, alpha=0.0, lift=0.0012)
    made = built(item, name, angle=40, metres=0.4)
    # Its flat faces stay flat: only the cut edges between them round the light.
    made.modifiers.new("Weighted", "WEIGHTED_NORMAL").keep_sharp = True
    (MODELS / "items").mkdir(exist_ok=True)
    write(MODELS / "items" / f"{name}.glb", export_animations=False, export_apply=True)
