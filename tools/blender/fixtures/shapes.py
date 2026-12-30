"""Shapes for what is seen from a step away, or carried in hands: every piece has its edges broken, and its
own texture coordinates, cut from another place of its photograph than its neighbour's, where the kit's
fixtures (see kit.py) are boxes whose textures are laid by position.

In the game's coordinates, true meters: a model is saved as `<name>.glb`, whose own coordinates the client
keeps.
"""

import math
import random

import bmesh
import bpy
from mathutils import Matrix, Vector

from kit import MODELS, Fixture, clear_scene, material

# How many meters of a thing one repetition of its material's photograph covers.
METRES = {"boards": 1.1, "boards_new": 1.1, "timber": 1.1, "sleeper": 0.9, "grip": 0.5, "cast_iron": 1.3,
          "worn_steel": 0.8, "paint_chipped": 1.2, "stencil": 0.6, "porcelain": 0.34, "gilt": 0.4, "enamel_red": 0.5,
          "enamel_green": 0.5, "enamel_cream": 0.5, "serge": 0.35, "rosewood": 1.3}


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

    def __init__(self, name, **metres):
        self.name = name
        self.metres = {**METRES, **metres}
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
        metres = self.metres.get(mat, 1.5)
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
        """A round rod or a cable through `points`, of one `radius` or of each point's."""
        radii = radius if isinstance(radius, (list, tuple)) else [radius] * len(points)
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
                                             + other * math.sin(math.tau * k / sides)) * radii[i]) for k in range(sides)]
            rings.append((ring, gone))
        uv = {}
        for (low, a), (high, b) in zip(rings, rings[1:]):
            for k in range(sides):
                corners = [(low[k], k, a), (low[(k + 1) % sides], k + 1, a), (high[(k + 1) % sides], k + 1, b),
                           (high[k], k, b)]
                face = piece.faces.new([vert for vert, _, _ in corners])
                for loop, (_, step, along) in zip(face.loops, corners):
                    uv[(face, loop.vert)] = (max(radii) * math.tau * step / sides, along)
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

    def slab(self, mat, at, outline, thick, bevel=0.012, turn=1):
        """A casting: `outline`, [(x, z), ...] seen from above, `thick` high around `at`, turned round if
        `turn` is -1."""
        piece = bmesh.new()
        low, high = ([piece.verts.new((x, side * thick / 2, z)) for x, z in outline] for side in (-1, 1))
        for k in range(len(outline)):
            after = (k + 1) % len(outline)
            piece.faces.new((low[k], low[after], high[after], high[k]))
        rims = [piece.faces.new(low), piece.faces.new(high)]
        edges = list({edge for rim in rims for edge in rim.edges})
        bmesh.ops.bevel(piece, geom=edges, offset=bevel, segments=1, affect="EDGES", profile=0.5)
        self.add(mat, piece, frame(at, (turn, 0, 0)))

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

    def ball(self, mat, center, radii, sides=10, rings=6, along=(1.0, 0.0, 0.0), up=(0.0, 1.0, 0.0)):
        """An egg of these `radii`, along its own axes."""
        piece = bmesh.new()
        bmesh.ops.create_uvsphere(piece, u_segments=sides, v_segments=rings, radius=1.0,
                                  matrix=Matrix.Diagonal((*radii, 1.0)) @ Matrix.Rotation(-math.pi / 2, 4, "X"))
        self.add(mat, piece, frame(center, along, up))

    def relief(self, mat, at, outline, thick, right=(1.0, 0.0, 0.0), up=(0.0, 1.0, 0.0)):
        """What is cut out of a board and stuck on a wall at `at`: `outline`, [(right, up), ...] as who looks at it
        sees it, standing `thick` out of the wall."""
        piece = bmesh.new()
        low, high = ([piece.verts.new((x, y, z)) for x, y in outline] for z in (0.0, thick))
        for k in range(len(outline)):
            after = (k + 1) % len(outline)
            piece.faces.new((low[k], low[after], high[after], high[k]))
        rims = [piece.faces.new(low), piece.faces.new(high)]
        if len(outline) > 4:
            # Hollow as a star is: cut here, where its sides are known.
            piece.normal_update()
            bmesh.ops.triangulate(piece, faces=rims)
        self.add(mat, piece, frame(at, right, up))

    def copied(self, mat, points, faces):
        """Faces drawn elsewhere: a sculpted mesh, letters."""
        piece = bmesh.new()
        verts = [piece.verts.new(p) for p in points]
        for face in faces:
            if len(set(face)) == len(face) > 2:
                piece.faces.new([verts[i] for i in face])
        self.add(mat, piece, Matrix.Identity(4))

    def stencil(self, words, at, high, upright=False):
        """Letters sprayed through a stencil on what lies flat, read from its right side; or `upright`, on
        what faces right."""
        letters = Fixture("letters")
        letters.text("paint_white", words, (0.0, 0.0, 0.0), high, depth=0.0)
        points, faces = letters.parts["paint_white"]
        x, y, z = at
        place = (lambda px, py: (px + x, py + y, z)) if upright else (lambda px, py: (px + x, y, z - py))
        self.copied("stencil", [place(px, py) for px, py, _ in points], faces)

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
    """A model of its own, saved as the kit's fixtures are."""

    def save(self, layout=True):
        super().save()
