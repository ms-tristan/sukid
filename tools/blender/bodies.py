"""What the scripts that build a body on the character's skeleton share (`robot.py`, `zombie.py`,
`listener.py`): the mesh being built, bone by bone, the shade it casts on itself, how its textures lie
on it, and the file it is written to.

A body keeps the character's armature, bone for bone, so the character's clips, the arms' poses, the
ragdoll and the first-person view work on it unchanged. Its sizes are those of a body two units tall,
facing -y, its arms out.
"""

import math
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector, noise
from mathutils.bvhtree import BVHTree

MODELS = Path(__file__).resolve().parent.parent.parent / "crates" / "client" / "assets" / "models"
SOURCE = MODELS / "characters" / "character.glb"
B = "mixamorig:"
X, Y, Z = Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))


class Body:
    """The mesh being built: its faces in their zones, its vertices with their bones and their shade."""

    def __init__(self, zones, groups, unit):
        self.zones = zones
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
                    face.material_index = self.zones.index(zone)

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

    def hull(self, zone, rings, sides=12, square=3.0, caps=(True, True), tones=None, both=False):
        """A shell through upright `rings`: (its middle, half its width, half its depth, weights), whose
        sections are rounder boxes than ellipses the bigger `square` is."""
        rows = []
        for centre, width, depth, _ in rings:
            row = []
            for k in range(sides):
                t = 2 * math.pi * (k + 0.5) / sides
                c, s = math.cos(t), math.sin(t)
                bulge = lambda v: math.copysign(abs(v) ** (2.0 / square), v)
                row.append(centre + X * bulge(c) * width + Y * bulge(s) * depth)
            rows.append(row)
        weights = [ring[3] for ring in rings]
        # Rows go round from X to Y: seen from outside going up.
        if caps[0]:
            rows, weights = [[rings[0][0]], *rows], [weights[0], *weights]
        if caps[1]:
            rows, weights = [*rows, [rings[-1][0]]], [*weights, weights[-1]]
        self.surface(zone, rows, weights, closed=True, both=both, tones=tones)

    def block(self, zone, centre, size, weights, turn=None, bevel=None, taper=1.0, tone=1.0):
        """A box of `size` around `centre`, turned by `turn`, its edges cut by `bevel`; its top `taper`
        times as wide as its foot."""
        made = bmesh.new()
        bmesh.ops.create_cube(made, size=1.0)
        for vert in made.verts:
            vert.co = Vector((vert.co.x * size[0], vert.co.y * size[1], vert.co.z * size[2]))
        cut = min(size) * 0.22 if bevel is None else bevel
        if cut > 0.0:
            bmesh.ops.bevel(made, geom=list(made.edges), offset=cut, segments=1, affect="EDGES")
        turn = turn or Matrix.Identity(3)
        verts = {}
        for vert in made.verts:
            narrow = 1.0 + (taper - 1.0) * (vert.co.z / size[2] + 0.5)
            place = centre + turn @ Vector((vert.co.x * narrow, vert.co.y * narrow, vert.co.z))
            new = self.bm.verts.new(place * self.unit)
            new[self.shade] = (tone,) * 3 + (1.0,)
            for bone, weight in weights.items():
                new[self.weights][self.groups[B + bone]] = weight
            verts[vert] = new
        for face in made.faces:
            self.bm.faces.new([verts[v] for v in face.verts]).material_index = self.zones.index(zone)
        made.free()

    def disc(self, zone, a, b, radius, weights, sides=10, bevel=0.0):
        """A round plate, a pipe, a joint: a cylinder from `a` to `b`, closed, its ends' edges cut."""
        along = (b - a).normalized()
        across = along.orthogonal().normalized()
        rings = [(a, radius, radius, weights), (b, radius, radius, weights)]
        if bevel:
            rings = [(a, radius - bevel, radius - bevel, weights), (a + along * bevel, radius, radius, weights),
                     (b - along * bevel, radius, radius, weights), (b, radius - bevel, radius - bevel, weights)]
        self.tube(zone, rings, across, sides=sides, caps=(True, True))


def corrode(body, sound, eaten, over=0.1, patch=0.14):
    """Rust through paint: the faces of the zone `sound` become `eaten` ones in patches about `patch` wide,
    fewer the higher `over` is (from -1 to 1), the same each time the script runs."""
    sound, eaten = body.zones.index(sound), body.zones.index(eaten)
    for face in body.bm.faces:
        if face.material_index == sound and noise.noise(face.calc_center_median() / (body.unit * patch)) > over:
            face.material_index = eaten


def bake_shade(body, reach=0.28, alpha=1.0, lift=0.006):
    """The shade the body casts on itself, in its vertices: how much of what is around each is open,
    from a fixed sphere of directions, `lift` over it and as far as `reach`. Their `alpha` is the shelter the game's
    material reads (0: lit as whoever stands there)."""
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
        start = vert.co + vert.normal * lift
        facing = [ray for ray in rays if ray.dot(vert.normal) > 0.1]
        open_ = sum(tree.ray_cast(start, ray, reach)[0] is None for ray in facing) / max(len(facing), 1)
        shade = vert[body.shade].x * (0.3 + 0.7 * open_)
        vert[body.shade] = (shade, shade, shade, alpha)


def open_armature():
    """The character's armature alone, where its bones are (for a body two units tall) and the size of
    that unit in meters."""
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(SOURCE))
    armature = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    for obj in [o for o in bpy.data.objects if o.type != "ARMATURE"]:
        bpy.data.objects.remove(obj)
    places = {bone.name: armature.matrix_world @ bone.head_local for bone in armature.data.bones}
    unit = (places[B + "HeadTop_End"].z - places[B + "LeftToe_End"].z) / 2
    return armature, unit, lambda name: places[B + name] / unit


def lay_textures(mesh, metres):
    """Lays the textures on the body as the city's lie on its walls: projected along the axis each face
    looks along the most, one repetition every `metres`."""
    uv = mesh.uv_layers.new(name="uv").data
    for poly in mesh.polygons:
        n = poly.normal
        axis = max(range(3), key=lambda k: abs(n[k]))
        for loop in poly.loop_indices:
            p = mesh.vertices[mesh.loops[loop].vertex_index].co
            u, v = [(p.y, p.z), (p.x, p.z), (p.x, p.y)][axis]
            uv[loop].uv = (u / metres, v / metres)


def built(body, name, angle=65, metres=None):
    """The body as an object of the scene: smooth but where its faces turn by more than `angle` degrees,
    its textures laid every `metres`, if it has some."""
    mesh = bpy.data.meshes.new(name)
    body.bm.to_mesh(mesh)
    body.bm.free()
    for zone in body.zones:
        # The character's own zones are still loaded: reuse them, a new `skin` would be `skin.001`.
        mesh.materials.append(bpy.data.materials.get(zone) or bpy.data.materials.new(zone))
    if metres:
        lay_textures(mesh, metres)
    made = bpy.data.objects.new(name, mesh)
    bpy.context.scene.collection.objects.link(made)
    for poly in mesh.polygons:
        poly.use_smooth = True
    mesh.set_sharp_from_angle(angle=math.radians(angle))
    triangles = sum(len(poly.vertices) - 2 for poly in mesh.polygons)
    print(f"{name}: {triangles} triangles")
    return made


def write(path, **options):
    """Writes the scene to a `.glb`, the shade in its vertices' colours."""
    bpy.ops.export_scene.gltf(
        filepath=str(path),
        export_format="GLB",
        export_yup=True,
        export_vertex_color="NAME",
        export_vertex_color_name="shade",
        export_all_vertex_colors=False,
        **options,
    )


def export(body, armature, name, angle=65, metres=None):
    """Writes the body to `characters/<name>.glb`, on its skeleton (see `built`)."""
    made = built(body, name, angle, metres)
    for bone in armature.data.bones:
        made.vertex_groups.new(name=bone.name)
    made.parent = armature
    made.matrix_parent_inverse = armature.matrix_world.inverted()
    made.modifiers.new("Armature", "ARMATURE").object = armature
    write(MODELS / "characters" / f"{name}.glb", export_animations=True, export_skins=True)
