"""The train a team starts with, in the three parts it is made of: axles found on the rails, a pallet to
set on two of them, and a pump to stand on that.

- `train_axle.glb`: two cast wheels on their axle, around its middle, across the track; and
  `train_blocks.glb`, the timber blocks its bearings carry, which stay upright as it rolls: what the
  pallet rests on.
- `train_pallet.glb`: a freight pallet, around its middle, with the irons a battery stands between and the
  plate robots charge on. On two axles, it is the deck of a handcar, whose rules are written through
  train.py's `Car` to `trains/handcar.ron`.
- `train_pump.glb`: the pump on its skids, from the floor under its middle; its beam, around its pivot
  (`train_beam.glb`), and its rod, around its pin (`train_rod.glb`), move.

They are seen from a step away and carried in hands, so they aren't drawn with the kit's boxes: every
piece has its edges broken, and its own texture coordinates, cut from another place of its photograph
than its neighbour's. All in true meters: x along the track, y up, z to the right.
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector

from kit import MODELS, Fixture, clear_scene, material
from .train import FLOOR, UNDER, Car

LENGTH = 1.5  # half the pallet's length...
WIDTH = 1.2  # ...half its width: a stride from a platform's edge...
HIGH = 0.22  # ...and how thick it is
COUPLER = 1.6
ROOM = 2.2  # how high over it whoever stands there is still aboard
AXLES = 0.8  # its axles, either side of its middle...
AXLE = 0.42  # ...their height, thus their wheels' radius...
RAIL = 0.76  # ...where the rails are, either side of the track's middle...
BLOCKS = 0.46  # ...and their blocks
PUMP = 0.95  # its beam's pivot over the floor...
ARM = 0.8  # ...and half the beam's length
ROD = (0.3, -0.08)  # where the rod hangs from the beam, from its pivot

# How many meters of a thing one repetition of its material's photograph covers.
METRES = {"boards": 1.1, "boards_new": 1.1, "timber": 1.1, "sleeper": 0.9, "grip": 0.5, "cast_iron": 1.3,
          "worn_steel": 0.8, "paint_chipped": 1.2, "stencil": 0.6}


def frame(at, along, up=(0.0, 1.0, 0.0)):
    """Where something drawn around the origin along x goes: its x along `along`, its y nearest `up`."""
    x = Vector(along).normalized()
    y = Vector(up) - x * Vector(up).dot(x)
    if y.length < 1e-4:
        y = Vector((1.0, 0.0, 0.0)) - x * x.x
    y.normalize()
    turn = Matrix((x, y, x.cross(y))).transposed().to_4x4()
    return Matrix.Translation(Vector(at)) @ turn


class Shapes:
    """A model by material, each piece with its own texture coordinates."""

    def __init__(self, name):
        self.name = name
        self.parts = {}
        self.dice = random.Random(name)

    def add(self, mat, piece, matrix, uv=None, grain=0):
        """Adds `piece`, a mesh of its own, moved by `matrix`; its texture laid by `uv` (a loop's
        coordinates in meters) or flat on each of its faces, its grain along its axis `grain`."""
        into = self.parts.get(mat)
        if into is None:
            into = self.parts[mat] = bmesh.new()
            into.loops.layers.uv.new("UVMap")
        layer = into.loops.layers.uv.active
        cut = (self.dice.random(), self.dice.random())
        metres = METRES.get(mat, 1.5)
        bmesh.ops.recalc_face_normals(piece, faces=piece.faces)
        points = {vert: into.verts.new(matrix @ vert.co) for vert in piece.verts}
        across = [axis for axis in range(3) if axis != grain]
        for face in piece.faces:
            flat = max(range(3), key=lambda axis: abs(face.normal[axis]))
            u, v = across if flat == grain else (next(a for a in across if a != flat), grain)
            copy = into.faces.new([points[vert] for vert in face.verts])
            for loop, source in zip(copy.loops, face.loops):
                at = uv[source] if uv else (source.vert.co[u], source.vert.co[v])
                loop[layer].uv = (at[0] / metres + cut[0], at[1] / metres + cut[1])
        piece.free()

    def box(self, mat, center, size, bevel=0.006, along=(1.0, 0.0, 0.0), up=(0.0, 1.0, 0.0), taper=1.0, cuts=0,
            worn=0.0):
        """A box `size` long, high and wide, its long side along `along`: its edges broken by `bevel`,
        its far end `taper` times as big, and, cut `cuts` times along, warped by `worn` meters."""
        piece = bmesh.new()
        bmesh.ops.create_cube(piece, size=1.0, matrix=Matrix.Diagonal((*size, 1.0)))
        if cuts:
            long = [e for e in piece.edges if abs(e.verts[0].co.x - e.verts[1].co.x) > size[0] / 2]
            bmesh.ops.subdivide_edges(piece, edges=long, cuts=cuts, use_grid_fill=True)
        rings = {}
        for vert in piece.verts:
            share = vert.co.x / size[0] + 0.5
            vert.co.y *= 1.0 + (taper - 1.0) * share
            vert.co.z *= 1.0 + (taper - 1.0) * share
            if worn:
                ring = rings.setdefault(round(share, 3), [self.dice.uniform(-worn, worn) for _ in range(2)])
                vert.co.y += ring[0]
                vert.co.z += ring[1]
        if bevel:
            sharp = [e for e in piece.edges if len(e.link_faces) == 2 and e.calc_face_angle() > 0.6]
            bmesh.ops.bevel(piece, geom=sharp, offset=bevel, segments=1, affect="EDGES", profile=0.5)
        self.add(mat, piece, frame(center, along, up))

    def bar(self, mat, a, b, high, wide, bevel=0.003, up=(0.0, 1.0, 0.0), taper=1.0):
        """A flat bar from `a` to `b`."""
        a, b = Vector(a), Vector(b)
        self.box(mat, (a + b) / 2, ((b - a).length, high, wide), bevel, b - a, up, taper)

    def lathe(self, mat, at, axis, profile, sides=12, closed=False, stands=False, ends=True):
        """What turns around `axis` from `at`: its `profile` is [(along the axis, radius), ...]. One that
        `stands` on something has no underside: nobody sees it; without `ends`, it is a band."""
        piece = bmesh.new()
        rings = []
        for along, radius in profile:
            if radius < 1e-5:
                rings.append([piece.verts.new((along, 0.0, 0.0))] * sides)
                continue
            rings.append([piece.verts.new((along, radius * math.cos(math.tau * k / sides),
                                           radius * math.sin(math.tau * k / sides))) for k in range(sides)])
        uv, gone = {}, 0.0
        turns = list(zip(range(len(rings)), range(1, len(rings))))
        if closed:
            turns.append((len(rings) - 1, 0))
        for i, j in turns:
            (x0, r0), (x1, r1) = profile[i], profile[j]
            wide = math.hypot(x1 - x0, r1 - r0)
            # Round it as many whole times as it is long, for its seam not to show.
            round_it = max(r0, r1) * math.tau
            for k in range(sides):
                corners = [(rings[i][k], k, gone), (rings[i][(k + 1) % sides], k + 1, gone),
                           (rings[j][(k + 1) % sides], k + 1, gone + wide), (rings[j][k], k, gone + wide)]
                seen, unique = set(), []
                for corner in corners:
                    if corner[0] not in seen:
                        seen.add(corner[0])
                        unique.append(corner)
                if len(unique) < 3:
                    continue
                face = piece.faces.new([vert for vert, _, _ in unique])
                for loop, (_, step, along) in zip(face.loops, unique):
                    uv[(face, loop.vert)] = (round_it * step / sides, along)
            gone += wide
        # An open end that isn't a point is closed flat.
        if not closed and ends:
            for ring, (_, radius) in ((rings[0], profile[0]), (rings[-1], profile[-1])):
                if radius > 1e-5 and not (stands and ring is rings[0]):
                    face = piece.faces.new(ring)
                    for loop in face.loops:
                        uv[(face, loop.vert)] = (loop.vert.co.y, loop.vert.co.z)
        self.add(mat, piece, frame(at, axis), ByCorner(uv))

    def rod(self, mat, points, radius, sides=8):
        """A round rod or a cable through `points`."""
        points = [Vector(p) for p in points]
        piece, rings, gone = bmesh.new(), [], 0.0
        side = None
        for i, point in enumerate(points):
            way = (points[min(i + 1, len(points) - 1)] - points[max(i - 1, 0)]).normalized()
            if side is None:
                side = way.orthogonal()
            side = (side - way * side.dot(way)).normalized()
            other = way.cross(side)
            gone += (point - points[i - 1]).length if i else 0.0
            ring = [piece.verts.new(point + (side * math.cos(math.tau * k / sides)
                                             + other * math.sin(math.tau * k / sides)) * radius) for k in range(sides)]
            rings.append((ring, gone))
        uv = {}
        for (low, a), (high, b) in zip(rings, rings[1:]):
            for k in range(sides):
                corners = [(low[k], k, a), (low[(k + 1) % sides], k + 1, a), (high[(k + 1) % sides], k + 1, b),
                           (high[k], k, b)]
                face = piece.faces.new([vert for vert, _, _ in corners])
                for loop, (_, step, along) in zip(face.loops, corners):
                    uv[(face, loop.vert)] = (radius * math.tau * step / sides, along)
        for ring, _ in (rings[0], rings[-1]):
            face = piece.faces.new(ring)
            for loop in face.loops:
                uv[(face, loop.vert)] = (loop.vert.co.x, loop.vert.co.y)
        self.add(mat, piece, Matrix.Identity(4), ByCorner(uv))

    def bolt(self, at, normal, size=0.016, mat="cast_iron", washer=True):
        """A hexagonal head, on its washer."""
        profile = [(0.004, size * 1.7)] if washer else []
        self.lathe(mat, at, normal, [*profile, (0.004, size), (size * 0.95, size * 0.94)], sides=6, stands=True)

    def rivet(self, at, normal, size=0.013, mat="cast_iron"):
        """A round head, as a carriage bolt has."""
        self.lathe(mat, at, normal, [(0.0, size), (size * 0.5, size * 0.55)], sides=6, stands=True)

    def profile(self, mat, at, outline, wide, bevel=0.006):
        """A beam `wide` across, sawn to `outline`, [(x, y), ...] seen from its right."""
        piece = bmesh.new()
        low, high = ([piece.verts.new((x, y, side * wide / 2)) for x, y in outline] for side in (-1, 1))
        for k in range(len(outline)):
            after = (k + 1) % len(outline)
            piece.faces.new((low[k], low[after], high[after], high[k]))
        rims = [piece.faces.new(low), piece.faces.new(high)]
        edges = list({edge for rim in rims for edge in rim.edges})
        bmesh.ops.bevel(piece, geom=edges, offset=bevel, segments=1, affect="EDGES", profile=0.5)
        self.add(mat, piece, Matrix.Translation(Vector(at)))

    def copied(self, mat, points, faces):
        """Faces drawn elsewhere: a sculpted mesh, letters."""
        piece = bmesh.new()
        verts = [piece.verts.new(p) for p in points]
        for face in faces:
            if len(set(face)) == len(face) > 2:
                piece.faces.new([verts[i] for i in face])
        self.add(mat, piece, Matrix.Identity(4))

    def save(self):
        clear_scene()
        for mat, shape in sorted(self.parts.items()):
            mesh = bpy.data.meshes.new(f"{self.name}_{mat}")
            # The game's (x, y, z) is Blender's (x, -z, y): glTF's export turns it back.
            for vert in shape.verts:
                vert.co = (vert.co.x, -vert.co.z, vert.co.y)
            bmesh.ops.triangulate(shape, faces=[f for f in shape.faces if len(f.verts) > 4])
            shape.to_mesh(mesh)
            shape.free()
            mesh.materials.append(material(mat))
            for polygon in mesh.polygons:
                polygon.use_smooth = True
            mesh.set_sharp_from_angle(angle=math.radians(50))
            thing = bpy.data.objects.new(mesh.name, mesh)
            bpy.context.scene.collection.objects.link(thing)
            # Broken edges catch the light, the flats between them stay flat.
            weighted = thing.modifiers.new("flats", "WEIGHTED_NORMAL")
            weighted.keep_sharp = True
            thing.select_set(True)
        triangles = sum(len(p.vertices) - 2 for o in bpy.context.scene.objects for p in o.data.polygons)
        bpy.ops.export_scene.gltf(
            filepath=str(MODELS / f"{self.name}.glb"), export_format="GLB", use_selection=True, export_texcoords=True,
            export_normals=True, export_apply=True, export_yup=True, export_materials="EXPORT",
            export_animations=False, export_skins=False, export_morph=False, export_cameras=False,
            export_lights=False, export_extras=False,
        )
        print(f"{self.name}: {triangles} triangles")


class ByCorner:
    """Texture coordinates kept by face and vertex, asked by loop."""

    def __init__(self, uv):
        self.uv = uv

    def __getitem__(self, loop):
        return self.uv[(loop.face, loop.vert)]


class Part(Shapes):
    """A part of the handcar, as the kit's fixtures are saved."""

    def save(self, layout=True):
        super().save()


class Deck(Car):
    """The pallet, and what the rules need of the handcar it makes."""

    def __init__(self):
        super().__init__("train_pallet", "handcar.ron", (LENGTH, WIDTH, FLOOR + ROOM), gangway=False)
        self.s = Part("train_pallet")

    def save(self, layout=True):
        self.s.save()
        self.write_layout()

    def bounds(self):
        return (-COUPLER, 0.0, -WIDTH), (COUPLER, FLOOR + 0.12, WIDTH)


def train_axle():
    s = Part("train_axle")
    s.lathe("cast_iron", (0.0, 0.0, -RAIL - 0.13), (0, 0, 1), [
        (0.0, 0.03), (0.02, 0.036), (0.36, 0.036), (0.42, 0.045), (0.55, 0.045), (0.58, 0.036), (1.2, 0.036),
        (1.23, 0.045), (1.36, 0.045), (1.42, 0.036), (1.76, 0.036), (1.78, 0.03)], sides=10)
    for side in (-1, 1):
        wheel(s, side)
    return s


def wheel(s, side):
    """A cast wheel on the right (+1) or the left (-1) rail: its tread worn bright, its flange inside the
    rail, six tapered spokes that swell into the rim, a hub keyed on the axle."""
    at = (0.0, 0.0, side * RAIL)
    out = (0, 0, side)
    s.lathe("cast_iron", at, out, [(-0.052, 0.352), (-0.056, 0.436), (-0.05, 0.45), (-0.036, 0.452), (-0.022, 0.424)],
            sides=28, ends=False)
    s.lathe("worn_steel", at, out, [(-0.022, 0.424), (0.0, 0.42), (0.058, 0.414), (0.066, 0.408)], sides=28, ends=False)
    s.lathe("cast_iron", at, out, [(0.066, 0.408), (0.068, 0.362), (0.03, 0.344), (-0.024, 0.344), (-0.052, 0.352)],
            sides=28, ends=False)
    turn = s.dice.uniform(0.0, math.tau)
    for k in range(6):
        a = turn + math.tau * k / 6
        way = Vector((math.cos(a), math.sin(a), 0.0))
        middle = Vector(at)
        s.bar("cast_iron", middle + way * 0.07, middle + way * 0.31, 0.04, 0.078, bevel=0.01, up=(0, 0, 1), taper=0.62)
        s.bar("cast_iron", middle + way * 0.352, middle + way * 0.29, 0.034, 0.075, bevel=0.0, up=(0, 0, 1), taper=0.68)
    s.lathe("cast_iron", at, out, [(-0.06, 0.06), (-0.058, 0.088), (0.0, 0.098), (0.055, 0.09), (0.07, 0.076),
                                   (0.074, 0.05)], sides=14)
    s.box("cast_iron", (at[0] + 0.042, at[1], at[2] + side * 0.074), (0.022, 0.018, 0.02), bevel=0.003)
    # The nut on the axle's end, its pin through it.
    s.lathe("cast_iron", (at[0], at[1], at[2] + side * 0.07), out, [(0.0, 0.058), (0.026, 0.056)], sides=6)
    s.rod("worn_steel", [(at[0], at[1] - 0.05, at[2] + side * 0.106), (at[0], at[1] + 0.052, at[2] + side * 0.106)], 0.005,
          sides=5)


def train_blocks():
    """The bearings on an axle, around its middle, and the timbers bolted on them, sawn from sleepers:
    level with each other, for a pallet to lie across."""
    s = Part("train_blocks")
    top = FLOOR - HIGH - AXLE
    for side in (-1, 1):
        z = side * BLOCKS
        # The bearing, in two halves, its grease cup.
        s.lathe("cast_iron", (0.0, 0.0, z - 0.075), (0, 0, 1), [(0.0, 0.066), (0.006, 0.074), (0.144, 0.074), (0.15, 0.066)],
                sides=14)
        s.box("cast_iron", (0.0, 0.045, z), (0.27, 0.05, 0.13), bevel=0.008)
        s.lathe("brass", (0.0, -0.0, z + side * 0.076), (0, 0, side), [(0.0, 0.056), (0.006, 0.053)], sides=12, stands=True)
        low = 0.07
        s.box("sleeper", (0.0, (low + top) / 2, z), (0.36, top - low, 0.2), bevel=0.014, cuts=1, worn=0.0025)
        # Two long bolts through it, and a strap against its splitting.
        for e in (-1, 1):
            s.bolt((e * 0.108, 0.02, z), (0, -1, 0), 0.015)
            s.rod("cast_iron", [(e * 0.108, 0.02, z), (e * 0.108, low + 0.01, z)], 0.01, sides=6)
            s.box("cast_iron", (e * 0.15, (low + top) / 2, z), (0.035, top - low - 0.03, 0.208), bevel=0.002)
    return s


def pallet():
    c = Deck()
    s = c.s
    # On its axles: a collider for all of it, and one for what is under it, for nobody to crawl there.
    c.solid((0.0, FLOOR - HIGH / 2, 0.0), (2 * LENGTH, HIGH, 2 * WIDTH))
    c.solid((0.0, (UNDER + FLOOR - HIGH) / 2, 0.0), (2 * AXLES + 0.8, FLOOR - HIGH - UNDER, 2 * RAIL + 0.1))
    top, thick = HIGH / 2, 0.036
    count = 12
    wide = 2 * LENGTH / count
    beams = (-WIDTH + 0.06, -0.41, 0.41, WIDTH - 0.06)
    for i in range(count):
        x = -LENGTH + wide * (i + 0.5)
        low, askew = s.dice.uniform(0.0, 0.004), s.dice.uniform(-0.007, 0.007)
        board = wide - s.dice.uniform(0.014, 0.034)
        # One snapped off past the third beam, its splinters left; one mended with a newer board.
        broken = i == 9
        a, b = -WIDTH + s.dice.uniform(0.0, 0.02), WIDTH - s.dice.uniform(0.0, 0.02)
        if broken:
            b = 0.56
        mat = "boards_new" if i == 3 else "boards"
        s.box(mat, (x, top - thick / 2 - low, (a + b) / 2), (b - a, thick, board), bevel=0.005, along=(askew, 0.0, 1.0),
              cuts=2, worn=0.0022)
        if broken:
            for k in range(5):
                across = x - board / 2 + board * (k + 0.5) / 5
                long = 0.05 + 0.13 * s.dice.random()
                s.box(mat, (across, top - thick / 2 - low, b + long / 2 - 0.01), (long, thick * s.dice.uniform(0.4, 0.85), board / 5.4),
                      bevel=0.0, along=(s.dice.uniform(-0.1, 0.1), s.dice.uniform(-0.06, 0.06), 1.0), taper=0.18)
        for z in beams:
            if z < b:
                for dx in (-0.06, 0.055):
                    s.rivet((x + dx + s.dice.uniform(-0.01, 0.01), top - low - 0.001, z + s.dice.uniform(-0.012, 0.012)),
                            (0, 1, 0), 0.0085)
    # The beams, notched for a fork from the sides, and the boards under them.
    beam = HIGH - 2 * thick
    for z in beams:
        outline = [(-LENGTH, -beam / 2)]
        for middle in (-0.62, 0.62):
            outline += [(middle - 0.2, -beam / 2), (middle - 0.165, -beam / 2 + 0.052), (middle + 0.165, -beam / 2 + 0.052),
                        (middle + 0.2, -beam / 2)]
        outline += [(LENGTH, -beam / 2), (LENGTH, beam / 2), (-LENGTH, beam / 2)]
        s.profile("timber", (0.0, 0.0, z), outline, 0.085, bevel=0.006)
    for x, across in ((-LENGTH + 0.09, 0.17), (-AXLES, 0.2), (0.0, 0.15), (AXLES, 0.2), (LENGTH - 0.09, 0.17)):
        s.box("timber", (x, -top + thick / 2, 0.0), (2 * WIDTH - 0.02, thick, across), bevel=0.005, along=(0, 0, 1), cuts=1,
              worn=0.0015)
    # Irons round its corners, nailed.
    for sx in (-1, 1):
        for sz in (-1, 1):
            corner = (sx * (LENGTH + 0.002), sz * (WIDTH - 0.018))
            s.box("cast_iron", (corner[0] - sx * 0.09, 0.0, sz * (WIDTH - 0.0145)), (0.19, 0.12, 0.006), bevel=0.0015)
            s.box("cast_iron", (corner[0], 0.0, corner[1] - sz * 0.08), (0.17, 0.12, 0.006), bevel=0.0015, along=(0, 0, 1))
            for d in (0.05, 0.14):
                s.rivet((corner[0] - sx * d, 0.02, sz * (WIDTH - 0.0115)), (0, 0, sz), 0.01)
                s.rivet((corner[0] + sx * 0.003, -0.02, corner[1] - sz * (d - 0.01)), (sx, 0, 0), 0.01)
        # An eye to tow it by, under its end.
        s.box("cast_iron", (sx * (LENGTH + 0.004), 0.0, 0.0), (0.22, 0.12, 0.012), bevel=0.003, along=(0, 0, 1))
        s.rod("cast_iron", [(sx * (LENGTH + 0.07 - 0.052 * math.cos(math.tau * k / 10)), 0.052 * math.sin(math.tau * k / 10), 0.0)
                            for k in range(11)], 0.013, sides=6)
        for dz in (-0.075, 0.075):
            s.bolt((sx * (LENGTH + 0.01), 0.0, dz), (sx, 0, 0), 0.013)
        c.couplers.append((sx * COUPLER, 0.8, 0.0))
    stencil(s, "МЕТРОСТРОЙ", (0.05, top + 0.0012, 0.62 - 1.0), 0.17)
    battery_irons(c, top)
    charging_plate(c, top)
    c.mount("Pump", (0.0, FLOOR, 0.0), (1.2, 1.4, 0.9))
    c.mount("Engine", (0.0, FLOOR, 0.0), (1.3, 1.2, 0.8))
    c.pump = (0.0, FLOOR + PUMP, 0.0)
    return c


def stencil(s, words, at, high):
    """Letters sprayed through a stencil on what lies flat, read from its right side."""
    letters = Fixture("letters")
    letters.text("paint_white", words, (0.0, 0.0, 0.0), high, depth=0.0)
    points, faces = letters.parts["paint_white"]
    x, y, z = at
    s.copied("stencil", [(px + x, y, z - py) for px, py, _ in points], faces)


def battery_irons(c, top):
    """Four angle irons, for a battery to stand between."""
    s = c.s
    z, wide, deep = 0.84, 0.88, 0.62
    for sx in (-1, 1):
        for sz in (-1, 1):
            corner = (sx * wide / 2, z + sz * deep / 2)
            s.box("cast_iron", (corner[0] - sx * 0.055, top + 0.032, corner[1]), (0.11, 0.064, 0.008), bevel=0.002)
            s.box("cast_iron", (corner[0], top + 0.032, corner[1] - sz * 0.055), (0.11, 0.064, 0.008), bevel=0.002, along=(0, 0, 1))
            s.box("cast_iron", (corner[0] - sx * 0.055, top + 0.004, corner[1] - sz * 0.055), (0.11, 0.008, 0.11), bevel=0.002)
            s.bolt((corner[0] - sx * 0.06, top + 0.008, corner[1] - sz * 0.06), (0, 1, 0), 0.011)
    c.mount("Battery", (0.0, FLOOR, z), (wide, 1.2, deep + 0.1))


def charging_plate(c, top):
    """What a robot stands on to charge: an iron plate in a yellow edge, brass studs under its feet, and the
    cable from between the battery's irons."""
    s = c.s
    z = -0.84
    s.box("cast_iron", (0.0, top + 0.006, z), (0.62, 0.012, 0.5), bevel=0.003)
    for sx in (-1, 1):
        s.box("metal_yellow", (sx * 0.31, top + 0.011, z), (0.54, 0.022, 0.035), bevel=0.004, along=(0, 0, 1))
    for sz in (-1, 1):
        s.box("metal_yellow", (0.0, top + 0.011, z + sz * 0.25), (0.6, 0.022, 0.035), bevel=0.004)
    for foot in (-0.13, 0.13):
        for i in range(2):
            for j in range(4):
                s.rivet((foot + 0.065 * (i - 0.5), top + 0.011, z - 0.1 + 0.066 * j), (0, 1, 0), 0.018, "brass")
    y = top + 0.012
    s.rod("rubber", [(0.3, y, z + 0.22), (0.42, y, z + 0.32), (0.5, y, -0.3), (0.53, y, 0.1), (0.5, y, 0.42),
                     (0.4, y, 0.52), (0.34, y + 0.01, 0.6)], 0.011, sides=6)
    for x, at in ((0.505, -0.28), (0.523, 0.2)):
        s.box("cast_iron", (x, y + 0.004, at), (0.07, 0.02, 0.025), bevel=0.004)
    s.lathe("brass", (0.34, y + 0.01, 0.6), (-0.4, 0.25, 0.9), [(0.0, 0.014), (0.03, 0.017), (0.05, 0.01)], sides=8)
    c.charger = (0.0, FLOOR, z)


def train_pump():
    """The pump's stand on its two skids: two frames of flat iron, braced, a shaft in the bearings on top,
    and at its foot the case of the gears its rod turns."""
    s, paint = Part("train_pump"), "paint_chipped"
    base = 0.085
    for side in (-1, 1):
        z = side * 0.2
        s.box("sleeper", (0.0, base / 2, side * 0.23), (0.98, base, 0.12), bevel=0.012, cuts=1, worn=0.002)
        for e in (-1, 1):
            s.box("cast_iron", (e * 0.46, base / 2, side * 0.23), (0.03, base + 0.006, 0.126), bevel=0.002)
            foot, head = Vector((e * 0.3, base + 0.012, z)), Vector((e * 0.045, PUMP - 0.03, z))
            s.bar(paint, foot, head, 0.062, 0.02, bevel=0.004)
            s.box("cast_iron", (e * 0.32, base + 0.006, z + side * 0.025), (0.19, 0.012, 0.11), bevel=0.003)
            for dx in (-0.055, 0.06):
                s.bolt((e * 0.32 + dx, base + 0.012, z + side * 0.05), (0, 1, 0), 0.014)
        y = 0.42
        s.bar(paint, (-0.23, y, z + side * 0.018), (0.23, y, z + side * 0.018), 0.05, 0.014, bevel=0.003)
        for e in (-1, 1):
            s.bolt((e * 0.2, y, z + side * 0.026), (0, 0, side), 0.013)
        # The bearing, its cap held by two bolts, the shaft's brass.
        s.box(paint, (0.0, PUMP - 0.012, z), (0.17, 0.09, 0.062), bevel=0.01)
        s.lathe(paint, (0.0, PUMP, z - side * 0.034), (0, 0, side), [(0.0, 0.06), (0.004, 0.064), (0.064, 0.064), (0.068, 0.06)],
                sides=14)
        for e in (-1, 1):
            s.bolt((e * 0.066, PUMP + 0.033, z), (0, 1, 0), 0.012, washer=False)
        s.lathe("brass", (0.0, PUMP, z + side * 0.034), (0, 0, side), [(0.0, 0.042), (0.013, 0.036)], sides=12, stands=True)
    s.rod("worn_steel", [(0.0, PUMP, -0.262), (0.0, PUMP, 0.262)], 0.024, sides=10)
    # Braced across, corner to corner, and tied at the foot.
    for e in (-1, 1):
        for a, b in ((-1, 1), (1, -1)):
            s.bar(paint, (e * 0.262, 0.2, a * 0.19), (e * 0.14, 0.62, b * 0.19), 0.028, 0.009, bevel=0.002, up=(e, 0, 0))
        s.box("cast_iron", (e * 0.4, base + 0.005, 0.0), (0.42, 0.01, 0.07), bevel=0.002, along=(0, 0, 1))
    # The case: a casting in two halves bolted round their flange, a hole in its lid for the rod.
    x = ROD[0] - 0.02
    s.box("cast_iron", (x - 0.03, base + 0.09, 0.0), (0.3, 0.17, 0.17), bevel=0.025)
    s.box("cast_iron", (x - 0.03, base + 0.1, 0.0), (0.35, 0.024, 0.215), bevel=0.006)
    for dx in (-0.145, 0.0, 0.145):
        for side in (-1, 1):
            s.bolt((x - 0.03 + dx, base + 0.112, side * 0.095), (0, 1, 0), 0.0095, washer=False)
    s.lathe("cast_iron", (x, base + 0.17, 0.0), (0, 1, 0), [(0.0, 0.05), (0.02, 0.046), (0.03, 0.036)], sides=12, stands=True)
    s.lathe("soot", (x, base + 0.201, 0.0), (0, 1, 0), [(0.0, 0.034), (0.001, 0.034)], sides=12, stands=True)
    s.lathe("brass", (x - 0.11, base + 0.17, 0.0), (0, 1, 0), [(0.0, 0.016), (0.02, 0.016), (0.026, 0.022), (0.04, 0.02),
                                                             (0.046, 0.008)], sides=8, stands=True)
    # Its shaft comes out on both sides, a dog on each end: what turns an axle.
    s.rod("worn_steel", [(x - 0.05, base + 0.07, -0.13), (x - 0.05, base + 0.07, 0.13)], 0.022, sides=8)
    for side in (-1, 1):
        s.lathe("cast_iron", (x - 0.05, base + 0.07, side * 0.085), (0, 0, side), [(0.0, 0.05), (0.03, 0.046)], sides=10,
                stands=True)
    return s


def train_beam():
    """The pump's beam, level: ash in iron straps, a handle across each end with grips turned for two
    hands, worn pale where they hold, the fork its rod hangs from."""
    s = Part("train_beam")
    for e in (-1, 1):
        s.box("timber", (e * ARM * 0.47, 0.0, 0.0), (ARM * 0.94, 0.12, 0.08), bevel=0.012, along=(e, 0, 0), taper=0.74)
        s.box("cast_iron", (e * (ARM - 0.09), 0.0, 0.0), (0.18, 0.1, 0.07), bevel=0.006)
        for dx in (0.045, 0.14):
            for side in (-1, 1):
                s.bolt((e * (ARM - dx), 0.0, side * 0.034), (0, 0, side), 0.011, washer=False)
        end = e * ARM
        s.lathe("cast_iron", (end, 0.0, -0.055), (0, 0, 1), [(0.0, 0.03), (0.006, 0.036), (0.104, 0.036), (0.11, 0.03)], sides=12)
        s.rod("worn_steel", [(end, 0.0, -0.41), (end, 0.0, 0.41)], 0.0145)
        for side in (-1, 1):
            s.lathe("grip", (end, 0.0, side * 0.1), (0, 0, side), [
                (0.0, 0.019), (0.012, 0.027), (0.05, 0.029), (0.14, 0.0265), (0.23, 0.0295), (0.28, 0.026), (0.292, 0.018)],
                sides=12)
            s.lathe("brass", (end, 0.0, side * 0.392), (0, 0, side), [(0.0, 0.024), (0.02, 0.024), (0.028, 0.014)], sides=10)
    s.box("cast_iron", (0.0, 0.0, 0.0), (0.22, 0.145, 0.1), bevel=0.008)
    s.lathe("cast_iron", (0.0, 0.0, -0.1), (0, 0, 1), [(0.0, 0.044), (0.006, 0.05), (0.194, 0.05), (0.2, 0.044)], sides=14)
    for e in (-1, 1):
        for side in (-1, 1):
            s.bolt((e * 0.08, 0.0, side * 0.05), (0, 0, side), 0.013)
    for side in (-1, 1):
        s.box("cast_iron", (ROD[0], ROD[1] + 0.035, side * 0.05), (0.05, 0.16, 0.012), bevel=0.004)
    s.rod("worn_steel", [(*ROD, -0.068), (*ROD, 0.068)], 0.012, sides=6)
    return s


def train_rod():
    """The rod from the pump's beam into the gears' case, hanging from its pin."""
    s = Part("train_rod")
    s.lathe("cast_iron", (0.0, 0.0, -0.032), (0, 0, 1), [(0.0, 0.026), (0.006, 0.032), (0.058, 0.032), (0.064, 0.026)], sides=12)
    s.rod("worn_steel", [(0.0, -0.02, 0.0), (0.0, -0.66, 0.0)], 0.015, sides=8)
    return s


FIXTURES = {
    "train_axle": train_axle,
    "train_blocks": train_blocks,
    "train_pallet": pallet,
    "train_pump": train_pump,
    "train_beam": train_beam,
    "train_rod": train_rod,
}
