"""The kit the fixtures are built with: geometry by material, and what the game's rules need.

A fixture is authored in the game's coordinates (meters; x east, y up, z south; its origin on
the ground where the map places it). Every call that draws something solid also writes its
collider, from the same numbers: the walls players bump into are the walls they see.

`Fixture.save()` writes two files:
- `crates/client/assets/models/fixtures/<name>.glb`: the model, one mesh per material, named
  after the client's palette (see `crates/client/src/game/city.rs`). No UVs: the city's textures
  are projected by position.
- `crates/shared/fixtures/<name>.ron`: its layout, read by `sukid_shared::city::FixtureKind`.

and the same fixture piece by piece, for maps that break it apart (see `pieces.py`).
"""

import math
from contextlib import contextmanager
from pathlib import Path

import bpy

import pieces

REPO = Path(__file__).resolve().parents[3]

# The fixtures are written in the numbers they were designed with, and built this many times
# bigger: everything a fixture writes goes through it, its model and its layout alike. The doors'
# sizes follow it in Rust (`sukid_shared::city::FIXTURE_SCALE`): keep both the same.
SCALE = 1.15
# The leaf of each style of door: its width, height and thickness (as `DoorStyle::size` in Rust).
LEAVES = {
    "Flat": (0.9, 2.05, 0.06),
    "Entrance": (1.0, 2.1, 0.06),
    "Glazed": (1.0, 2.1, 0.05),
    "Plank": (0.9, 1.95, 0.05),
    "Garage": (1.3, 2.3, 0.05),
    "Hatch": (0.9, 1.25, 0.06),
    "Blast": (1.1, 2.0, 0.22),
}
MODELS = REPO / "crates" / "client" / "assets" / "models" / "fixtures"
LAYOUTS = REPO / "crates" / "shared" / "fixtures"

# Colors only for looking at a model in Blender: the game draws the palette's textures.
PREVIEW = {
    "concrete": (0.62, 0.62, 0.6),
    "concrete_dark": (0.42, 0.42, 0.42),
    "brick": (0.55, 0.25, 0.18),
    "brick_white": (0.8, 0.78, 0.72),
    "snow": (0.95, 0.96, 1.0),
    "glass": (0.3, 0.35, 0.4),
    "lit_window": (1.0, 0.8, 0.5),
}

# The faces of a box, by the side they look to, with their corners counter-clockwise from
# outside (corner bits: 1 = +x, 2 = +y, 4 = +z).
BOX_FACES = {
    "west": (0, 4, 6, 2),
    "east": (5, 1, 3, 7),
    "bottom": (0, 1, 5, 4),
    "top": (6, 7, 3, 2),
    "north": (1, 0, 2, 3),
    "south": (4, 5, 7, 6),
}


def turn(x, z, yaw):
    """A vector of the ground plane turned by `yaw` radians, as `turn_by` turns it in Rust."""
    s, c = math.sin(yaw), math.cos(yaw)
    return (x * c + z * s, -x * s + z * c)


def r4(value):
    """A number as the layouts write it: four decimals, no negative zero."""
    value = round(value, 4)
    return 0.0 if value == 0 else value


def ron_vec(v):
    return "({}, {}, {})".format(*(repr(r4(c)) for c in v))


def grown(v):
    """A position or a size of a fixture as the game builds it (see `SCALE`)."""
    return tuple(c * SCALE for c in v)


class Frame:
    """A place in the fixture: a translation and a turn around the vertical axis."""

    def __init__(self, origin=(0.0, 0.0, 0.0), yaw=0.0):
        self.origin = tuple(origin)
        self.yaw = yaw

    def point(self, p):
        x, z = turn(p[0], p[2], self.yaw)
        return (x + self.origin[0], p[1] + self.origin[1], z + self.origin[2])

    def vector(self, v):
        x, z = turn(v[0], v[2], self.yaw)
        return (x, v[1], z)

    def then(self, origin, yaw):
        return Frame(self.point(origin), self.yaw + yaw)


class Fixture:
    def __init__(self, name):
        self.name = name
        # Per material: vertices (fixture coordinates) and faces (index lists).
        self.parts = {}
        self.solids = []
        self.clips = []
        self.slopes = []
        self.lamps = []
        self.doors = []
        self.perches = []
        self.sounds = []
        self.frames = [Frame()]
        # The same, piece by piece (see `pieces.py`).
        self.pieces = pieces.Pieces(name)

    # --- Where things go -----------------------------------------------------------------------

    @property
    def frame(self):
        return self.frames[-1]

    @contextmanager
    def at(self, x=0.0, y=0.0, z=0.0, yaw=0.0):
        """Builds what follows moved to (x, y, z) and turned by `yaw`, in the current frame."""
        self.frames.append(self.frame.then((x, y, z), yaw))
        try:
            yield self
        finally:
            self.frames.pop()

    # --- Geometry --------------------------------------------------------------------------------

    def polygon(self, mat, points):
        """A face through `points` (local coordinates, counter-clockwise seen from its front)."""
        vertices, faces = self.parts.setdefault(mat, ([], []))
        base = len(vertices)
        vertices.extend(self.frame.point(p) for p in points)
        faces.append(tuple(range(base, base + len(points))))

    def mesh(self, mat, points, faces, matrix=None):
        """Faces over shared points, each point first mapped by `matrix` (a function), if any."""
        vertices, all_faces = self.parts.setdefault(mat, ([], []))
        base = len(vertices)
        for p in points:
            vertices.append(self.frame.point(matrix(p) if matrix else p))
        all_faces.extend(tuple(base + i for i in face) for face in faces)

    def box(self, mat, center, size, yaw=0.0, solid=False, hide=(), mats=None, tilt=None):
        """A box around `center`, turned by `yaw`. `hide` leaves faces out (those nobody sees),
        `mats` gives some faces another material, `tilt` (pitch about x, roll about z) tilts the
        model only: a tilted box is never solid. A solid box is its own collider."""
        cx, cy, cz = center
        hx, hy, hz = (s / 2.0 for s in size)
        corners = []
        for i in range(8):
            x = hx if i & 1 else -hx
            y = hy if i & 2 else -hy
            z = hz if i & 4 else -hz
            if tilt:
                pitch, roll = tilt
                # About x, then about z.
                y, z = y * math.cos(pitch) - z * math.sin(pitch), y * math.sin(pitch) + z * math.cos(pitch)
                x, y = x * math.cos(roll) - y * math.sin(roll), x * math.sin(roll) + y * math.cos(roll)
            tx, tz = turn(x, z, yaw)
            corners.append((cx + tx, cy + y, cz + tz))
        for side, face in BOX_FACES.items():
            if side in hide:
                continue
            face_mat = (mats or {}).get(side, mat)
            self.polygon(face_mat, [corners[i] for i in face])
        if solid and not tilt:
            self.solid(center, size, yaw)

    def block(self, mat, center, size, yaw=0.0, hide=(), mats=None):
        """A solid box: drawn, and its collider."""
        self.box(mat, center, size, yaw, solid=True, hide=hide, mats=mats)

    def span(self, mat, a, b, size_y, size_z, y=None, solid=False, hide=(), mats=None):
        """A box from `a` to `b` on the ground plane (x, z), `size_y` tall from height `y` (or
        centered on a's height), `size_z` thick: a beam, a wall without openings."""
        dx, dz = b[0] - a[0], b[2] - a[2]
        length = math.hypot(dx, dz)
        yaw = math.atan2(-dz, dx)
        base = a[1] if y is None else y
        center = ((a[0] + b[0]) / 2.0, base + size_y / 2.0, (a[2] + b[2]) / 2.0)
        self.box(mat, center, (length, size_y, size_z), yaw, solid=solid, hide=hide, mats=mats)

    def cylinder(self, mat, base, radius, height, sides=8, solid=False, caps=(True, True),
                 top_radius=None, start=0.0):
        """An upright cylinder (a cone or a frustum with `top_radius`) standing on `base`. A solid
        one has its bounding square, turned with its sides, as collider."""
        bx, by, bz = base
        top = radius if top_radius is None else top_radius
        ring = lambda r, y: [
            (bx + r * math.cos(start + i * math.tau / sides), y, bz - r * math.sin(start + i * math.tau / sides))
            for i in range(sides)
        ]
        low, high = ring(radius, by), ring(top, by + height)
        points = low + high
        faces = [(i, (i + 1) % sides, sides + (i + 1) % sides, sides + i) for i in range(sides)]
        if caps[0]:
            faces.append(tuple(reversed(range(sides))))
        if caps[1] and top > 0:
            faces.append(tuple(range(sides, 2 * sides)))
        self.mesh(mat, points, faces)
        if solid:
            # The square inside the ring and outside it meet halfway.
            r = radius * (1.0 + math.cos(math.pi / sides)) / 2.0
            self.solid((bx, by + height / 2.0, bz), (2 * r, height, 2 * r), start)

    def tube(self, mat, a, b, radius, sides=8, caps=True):
        """A cylinder from point `a` to point `b`, whatever its direction: a pipe, a rail."""
        ax, ay, az = a
        d = (b[0] - ax, b[1] - ay, b[2] - az)
        length = math.sqrt(sum(c * c for c in d))
        w = tuple(c / length for c in d)
        helper = (0.0, 1.0, 0.0) if abs(w[1]) < 0.9 else (1.0, 0.0, 0.0)
        u = cross(w, helper)
        n = math.sqrt(sum(c * c for c in u))
        u = tuple(c / n for c in u)
        v = cross(w, u)
        points = []
        for end in (0.0, length):
            for i in range(sides):
                angle = i * math.tau / sides
                c, s = math.cos(angle) * radius, math.sin(angle) * radius
                points.append(tuple(a[k] + w[k] * end + u[k] * c + v[k] * s for k in range(3)))
        # (u, v, w) is right-handed: going round from u to v, faces look outwards.
        faces = [(i, (i + 1) % sides, sides + (i + 1) % sides, sides + i) for i in range(sides)]
        if caps:
            faces.append(tuple(reversed(range(sides))))
            faces.append(tuple(range(sides, 2 * sides)))
        self.mesh(mat, points, faces)

    def prism(self, mat, center, width, height, depth, yaw=0.0, solid=False):
        """A gable: a triangle `width` wide and `height` high standing on `center`, `depth` deep
        (along local z)."""
        cx, cy, cz = center
        w, d = width / 2.0, depth / 2.0
        local = [(-w, 0, d), (w, 0, d), (0, height, d), (-w, 0, -d), (w, 0, -d), (0, height, -d)]
        points = []
        for x, y, z in local:
            tx, tz = turn(x, z, yaw)
            points.append((cx + tx, cy + y, cz + tz))
        faces = [(0, 1, 2), (4, 3, 5), (3, 0, 2, 5), (1, 4, 5, 2), (3, 4, 1, 0)]
        self.mesh(mat, points, faces)
        if solid:
            self.solid((cx, cy + height / 4.0, cz), (width, height / 2.0, depth), yaw)

    def text(self, mat, string, at, size, yaw=0.0, depth=0.03, align="CENTER"):
        """Letters standing upright, facing +z (turned by `yaw`), their baseline at `at`."""
        curve = bpy.data.curves.new("text", type="FONT")
        curve.body = string
        curve.size = size
        # Coarse letters, as the consoles drew them; flat ones when they lie on a surface.
        curve.resolution_u = 1
        curve.extrude = depth / 2.0 if depth > 0.012 else 0.0
        curve.align_x = align
        obj = bpy.data.objects.new("text", curve)
        bpy.context.scene.collection.objects.link(obj)
        depsgraph = bpy.context.evaluated_depsgraph_get()
        evaluated = obj.evaluated_get(depsgraph)
        mesh = evaluated.to_mesh()
        ax, ay, az = at
        # Blender lays text in its x-y plane, extruded along z: stand it up facing +z.
        points = []
        for vertex in mesh.vertices:
            x, y, z = vertex.co
            tx, tz = turn(x, z + depth / 2.0, yaw)
            points.append((ax + tx, ay + y, az + tz))
        faces = [tuple(p.vertices) for p in mesh.polygons]
        evaluated.to_mesh_clear()
        bpy.data.objects.remove(obj)
        bpy.data.curves.remove(curve)
        self.mesh(mat, points, faces)

    def shape(self, draw, *args, **kwargs):
        """What `draw(self, ...)` draws, whatever it is made of, as a single part: a rack and its coats, a rib of
        a vault and its bulbs. Nothing in it is solid: what stops bodies is written beside it."""
        draw(self, *args, **kwargs)

    def swing(self, pivot, length, seat=(0.5, 0.05, 0.25), mat="planks", chain="metal_grey"):
        """A seat hanging `length` below `pivot` on two chains, its bar along local x: a map's
        parts swing it (see pieces.py); a whole fixture draws it hanging still."""
        px, py, pz = pivot
        for side in (-1, 1):
            x = px + side * max(seat[0] / 2.0 - 0.04, 0.0)
            self.box(chain, (x, py - length / 2.0, pz), (0.015, length, 0.015))
        self.box(mat, (px, py - length, pz), seat)

    # --- What the rules read ---------------------------------------------------------------------

    def solid(self, center, size, yaw=0.0):
        """A collider alone (a simpler hull for a detailed shape)."""
        self.solids.append((self.frame.point(center), tuple(size), self.frame.yaw + yaw))

    def clip(self, center, size, yaw=0.0):
        """A wall for bodies alone: an invisible wall, or a ramp over steps."""
        self.clips.append((self.frame.point(center), tuple(size), self.frame.yaw + yaw))

    def slope(self, center, size, yaw, rise):
        """A slab sloping up by `rise` along its length (local x): how bodies walk a flight."""
        self.slopes.append((self.frame.point(center), tuple(size), self.frame.yaw + yaw, rise))

    def lamp(self, at, kind, intensity, range_, glow=None, glow_size=0.12):
        """A lamp of the city, and a small glowing shape where it is (`glow`: its material)."""
        self.lamps.append((self.frame.point(at), kind, intensity, range_))
        if glow:
            self.box(glow, at, (glow_size, glow_size, glow_size))

    def door(self, hinge, yaw, style, locked=False, reverse=False):
        """A door hung at `hinge` (the foot of its hinged edge, in the middle of its thickness),
        closed along `yaw`: it runs along local x from there. A one-way door (a gate, an armoured
        door) opens its free edge towards local -z; `reverse` towards +z."""
        self.doors.append((self.frame.point(hinge), self.frame.yaw + yaw, style, locked, reverse))

    def perch(self, at):
        self.perches.append(self.frame.point(at))

    def sound(self, at, sound):
        self.sounds.append((self.frame.point(at), sound))

    # --- Output ----------------------------------------------------------------------------------

    def bounds(self):
        points = [p for vertices, _ in self.parts.values() for p in vertices]
        points += [c for c, _, _ in self.solids]
        low = tuple(min(p[k] for p in points) for k in range(3))
        high = tuple(max(p[k] for p in points) for k in range(3))
        return low, high

    def triangles(self):
        return sum(len(f) - 2 for _, faces in self.parts.values() for f in faces)

    def save(self, layout=True, uvs=False):
        clear_scene()
        objects = []
        for mat_name, (vertices, faces) in sorted(self.parts.items()):
            mesh = bpy.data.meshes.new(f"{self.name}_{mat_name}")
            # The game's (x, y, z) is Blender's (x, -z, y): glTF's export turns it back.
            mesh.from_pydata([(x * SCALE, -z * SCALE, y * SCALE) for x, y, z in vertices], [], faces)
            mesh.validate()
            mesh.update()
            mesh.materials.append(material(mat_name))
            obj = bpy.data.objects.new(mesh.name, mesh)
            bpy.context.scene.collection.objects.link(obj)
            objects.append(obj)
            if uvs:
                project_uvs(mesh)
        bpy.ops.object.select_all(action="DESELECT")
        for obj in objects:
            obj.select_set(True)
        MODELS.mkdir(parents=True, exist_ok=True)
        path = MODELS / f"{self.name}.glb"
        bpy.ops.export_scene.gltf(
            filepath=str(path),
            export_format="GLB",
            use_selection=True,
            export_texcoords=uvs,
            export_normals=True,
            export_apply=True,
            export_yup=True,
            export_materials="EXPORT",
            export_animations=False,
            export_skins=False,
            export_morph=False,
            export_cameras=False,
            export_lights=False,
            export_extras=False,
        )
        if layout:
            self.write_layout()
            pieces.write(self, LAYOUTS, SCALE, r4, ron_vec)
            self.write_part_models()
        print(f"{self.name}: {self.triangles()} triangles, {len(self.solids)} solids, "
              f"{len(self.clips)} clips, {len(self.lamps)} lamps, {len(self.doors)} doors")

    def write_part_models(self):
        """The models of the parts that aren't boxes (see `pieces.py`), each around its middle,
        in one file: none if there are none."""
        path = MODELS / f"{self.name}.parts.glb"
        models = self.pieces.models
        if not models:
            path.unlink(missing_ok=True)
            return
        clear_scene()
        objects = []
        for index, geometry in enumerate(models):
            materials = sorted(geometry)
            points, faces, slots = [], [], []
            for slot, mat_name in enumerate(materials):
                vertices, mat_faces = geometry[mat_name]
                base = len(points)
                points.extend((x * SCALE, -z * SCALE, y * SCALE) for x, y, z in vertices)
                for face in mat_faces:
                    faces.append(tuple(base + i for i in face))
                    slots.append(slot)
            mesh = bpy.data.meshes.new(f"part{index}")
            mesh.from_pydata(points, [], faces)
            for mat_name in materials:
                mesh.materials.append(material(mat_name))
            for polygon, slot in zip(mesh.polygons, slots):
                polygon.material_index = slot
            mesh.validate()
            mesh.update()
            obj = bpy.data.objects.new(f"part{index}", mesh)
            bpy.context.scene.collection.objects.link(obj)
            objects.append(obj)
        bpy.ops.object.select_all(action="DESELECT")
        for obj in objects:
            obj.select_set(True)
        bpy.ops.export_scene.gltf(
            filepath=str(path),
            export_format="GLB",
            use_selection=True,
            export_texcoords=False,
            export_normals=True,
            export_apply=True,
            export_yup=True,
            export_materials="EXPORT",
            export_animations=False,
            export_skins=False,
            export_morph=False,
            export_cameras=False,
            export_lights=False,
            export_extras=False,
        )

    def write_layout(self):
        low, high = self.bounds()
        lines = ["// Written by tools/blender/fixtures: don't edit, run the script again.", "("]
        lines.append(f"    min: {ron_vec(grown(low))},")
        lines.append(f"    max: {ron_vec(grown(high))},")

        def pieces(name, items):
            lines.append(f"    {name}: [")
            for center, size, yaw in items:
                lines.append(f"        (center: {ron_vec(grown(center))}, size: {ron_vec(grown(size))}, "
                             f"yaw: {r4(yaw)!r}),")
            lines.append("    ],")

        pieces("solids", self.solids)
        pieces("clips", self.clips)
        lines.append("    slopes: [")
        for center, size, yaw, rise in self.slopes:
            lines.append(f"        (center: {ron_vec(grown(center))}, size: {ron_vec(grown(size))}, "
                         f"yaw: {r4(yaw)!r}, rise: {r4(rise * SCALE)!r}),")
        lines.append("    ],")
        lines.append("    lamps: [")
        for at, kind, intensity, range_ in self.lamps:
            lines.append(f"        (at: {ron_vec(grown(at))}, kind: {kind}, intensity: {float(intensity)!r}, "
                         f"range: {r4(range_ * SCALE)!r}),")
        lines.append("    ],")
        lines.append("    doors: [")
        for hinge, yaw, style, locked, reverse in self.doors:
            lines.append(f"        (hinge: {ron_vec(grown(hinge))}, yaw: {r4(yaw)!r}, style: {style}, "
                         f"locked: {str(locked).lower()}, reverse: {str(reverse).lower()}),")
        lines.append("    ],")
        lines.append("    perches: [")
        for p in self.perches:
            lines.append(f"        {ron_vec(grown(p))},")
        lines.append("    ],")
        lines.append("    sounds: [")
        for at, sound in self.sounds:
            lines.append(f"        (at: {ron_vec(grown(at))}, sound: {sound}),")
        lines.append("    ],")
        lines.append(")")
        LAYOUTS.mkdir(parents=True, exist_ok=True)
        (LAYOUTS / f"{self.name}.ron").write_text("\n".join(lines) + "\n")


def cross(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def material(name):
    found = bpy.data.materials.get(name)
    if found:
        return found
    made = bpy.data.materials.new(name)
    color = PREVIEW.get(name, (0.7, 0.7, 0.7))
    made.diffuse_color = (*color, 1.0)
    return made


def project_uvs(mesh):
    """Texture coordinates projected by position, in meters, as the city does it: for the models
    the client draws on their own (doors)."""
    layer = mesh.uv_layers.new(name="UVMap")
    for polygon in mesh.polygons:
        n = polygon.normal
        # Blender's axes: the game's y is Blender's z.
        for loop_index in polygon.loop_indices:
            co = mesh.vertices[mesh.loops[loop_index].vertex_index].co
            x, y, z = co.x, co.z, -co.y
            if abs(n.z) > 0.97:
                u, v = x, z
            else:
                nx, nz = n.x, -n.y
                length = math.hypot(nx, nz) or 1.0
                tx, tz = nz / length, -nx / length
                u, v = x * tx + z * tz, -y
            layer.data[loop_index].uv = (u, v)


def clear_scene():
    for obj in list(bpy.data.objects):
        bpy.data.objects.remove(obj)
    for mesh in list(bpy.data.meshes):
        bpy.data.meshes.remove(mesh)


pieces.instrument(Fixture)
