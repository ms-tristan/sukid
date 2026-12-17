"""Builds the players' robot on the character's skeleton: crates/client/assets/models/characters/robot.glb.

The robot is made of rigid low-poly parts (prisms, boxes, a visor), each weighted wholly to the
bone it rides, the way PS2-era robots were: no part bends. It keeps the character's armature, bone
for bone, so the character's clips, the gestures, the ragdoll and the first-person view (which
shrinks the head bone) work on it unchanged. It carries the clips too: a glTF scene without them
gets no animation player, though the game plays the clips of character.glb on it.

Its materials are zones the game colours (`players::zone_color`): `cape` the painted plates, in
each player's colour, `metal` the limbs, `joint` the dark joints and pelvis, `visor` the eyes.

Run it after the character's own scripts (it reads their output):

    blender -b --factory-startup --python tools/blender/robot.py
"""

import math
from pathlib import Path

import bmesh
import bpy
from mathutils import Matrix, Vector

MODELS = Path(__file__).resolve().parent.parent.parent / "crates" / "client" / "assets" / "models"
SOURCE = MODELS / "characters" / "character.glb"
OUTPUT = MODELS / "characters" / "robot.glb"
ZONES = ["cape", "metal", "joint", "visor"]
B = "mixamorig:"


def prism(bm, layer, group, zone, a, b, radius, sides=6, flare=1.0):
    """A prism of `sides` sides from `a` to `b`, `radius` thick at `a` and `flare` times that at
    `b`, capped."""
    axis = (b - a).normalized()
    side = axis.orthogonal().normalized()
    other = axis.cross(side)
    rings = []
    for end, r in ((a, radius), (b, radius * flare)):
        rings.append([
            bm.verts.new(end + (side * math.cos(t) + other * math.sin(t)) * r)
            for t in (2 * math.pi * (k + 0.5) / sides for k in range(sides))
        ])
    faces = [bm.faces.new(rings[0][::-1]), bm.faces.new(rings[1])]
    for k in range(sides):
        n = (k + 1) % sides
        faces.append(bm.faces.new((rings[0][k], rings[0][n], rings[1][n], rings[1][k])))
    tag(faces, layer, group, zone)


def box(bm, layer, group, zone, center, size, turn=Matrix.Identity(3)):
    """A box of `size` around `center`, turned by `turn`."""
    half = Vector(size) / 2
    corners = [
        bm.verts.new(center + turn @ Vector((sx * half.x, sy * half.y, sz * half.z)))
        for sx in (-1, 1) for sy in (-1, 1) for sz in (-1, 1)
    ]
    quads = [(0, 1, 3, 2), (4, 6, 7, 5), (0, 4, 5, 1), (2, 3, 7, 6), (0, 2, 6, 4), (1, 5, 7, 3)]
    tag([bm.faces.new([corners[i] for i in quad]) for quad in quads], layer, group, zone)


def ball(bm, layer, group, zone, center, radius):
    """A low-poly ball: an icosahedron."""
    made = bmesh.ops.create_icosphere(bm, subdivisions=1, radius=radius, matrix=Matrix.Translation(center))
    tag({f for v in made["verts"] for f in v.link_faces}, layer, group, zone)


def tag(faces, layer, group, zone):
    """Gives the faces their zone, and their vertices wholly to the bone `group`."""
    for face in faces:
        face.material_index = ZONES.index(zone)
        for vert in face.verts:
            vert[layer][group] = 1.0


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=str(SOURCE))
    armature = next(o for o in bpy.data.objects if o.type == "ARMATURE")
    for obj in [o for o in bpy.data.objects if o.type != "ARMATURE"]:
        bpy.data.objects.remove(obj)

    bones = armature.data.bones
    groups = {bone.name: k for k, bone in enumerate(bones)}
    at = {bone.name: armature.matrix_world @ bone.head_local for bone in bones}
    p = lambda name: at[B + name]

    bm = bmesh.new()
    layer = bm.verts.layers.deform.verify()
    g = lambda name: groups[B + name]
    height = p("HeadTop_End").z - p("LeftToe_End").z
    u = height / 2  # the skeleton's size: the parts are drawn for a robot two units tall

    # The pelvis and the torso: a dark pelvis, a ribbed belly, a broad painted chest.
    box(bm, layer, g("Hips"), "joint", p("Hips") + Vector((0, 0, -0.03 * u)), (0.38 * u, 0.26 * u, 0.2 * u))
    prism(bm, layer, g("Spine"), "metal", p("Spine"), p("Spine1"), 0.14 * u, sides=8)
    prism(bm, layer, g("Spine1"), "joint", p("Spine1"), p("Spine2"), 0.16 * u, sides=8)
    chest = p("Spine2") + Vector((0, -0.01 * u, 0.06 * u))
    box(bm, layer, g("Spine2"), "cape", chest, (0.48 * u, 0.3 * u, 0.3 * u))
    box(bm, layer, g("Spine2"), "metal", chest + Vector((0, 0.19 * u, -0.02 * u)), (0.32 * u, 0.1 * u, 0.26 * u))
    box(bm, layer, g("Spine2"), "joint", chest + Vector((0, -0.155 * u, -0.02 * u)), (0.18 * u, 0.02 * u, 0.1 * u))

    # The neck and the head: a painted helmet, a glowing visor across it, an antenna.
    prism(bm, layer, g("Neck"), "joint", p("Neck"), p("Head"), 0.06 * u, sides=8)
    head = p("Head") + Vector((0, 0, 0.12 * u))
    box(bm, layer, g("Head"), "cape", head, (0.26 * u, 0.28 * u, 0.28 * u))
    box(bm, layer, g("Head"), "visor", head + Vector((0, -0.14 * u, 0.02 * u)), (0.22 * u, 0.02 * u, 0.06 * u))
    box(bm, layer, g("Head"), "metal", head + Vector((0, -0.135 * u, -0.08 * u)), (0.16 * u, 0.03 * u, 0.07 * u))
    prism(bm, layer, g("Head"), "joint", head + Vector((0.07 * u, 0.04 * u, 0.12 * u)),
          head + Vector((0.07 * u, 0.04 * u, 0.26 * u)), 0.008 * u, sides=4)
    ball(bm, layer, g("Head"), "visor", head + Vector((0.07 * u, 0.04 * u, 0.27 * u)), 0.018 * u)

    for side in ("Left", "Right"):
        s = 1 if side == "Left" else -1
        # The arm: a painted shoulder plate, steel limbs, dark joints, a blocky hand.
        ball(bm, layer, g(side + "Arm"), "joint", p(side + "Arm"), 0.085 * u)
        box(bm, layer, g(side + "Arm"), "cape", p(side + "Arm") + Vector((0.02 * s * u, 0, 0.05 * u)),
            (0.2 * u, 0.2 * u, 0.1 * u))
        prism(bm, layer, g(side + "Arm"), "metal", p(side + "Arm"), p(side + "ForeArm"), 0.07 * u, sides=8, flare=0.85)
        ball(bm, layer, g(side + "ForeArm"), "joint", p(side + "ForeArm"), 0.065 * u)
        prism(bm, layer, g(side + "ForeArm"), "metal", p(side + "ForeArm"), p(side + "Hand"), 0.06 * u, sides=8, flare=1.2)
        hand = (p(side + "Hand") + p(side + "HandIndex1")) / 2
        box(bm, layer, g(side + "Hand"), "joint", hand, (0.12 * u, 0.07 * u, 0.1 * u))
        prism(bm, layer, g(side + "HandIndex1"), "metal", p(side + "HandIndex1"), p(side + "HandIndex4"),
              0.035 * u, sides=4)

        # The leg: steel thigh and shin, a painted knee plate, a heavy boot.
        ball(bm, layer, g(side + "UpLeg"), "joint", p(side + "UpLeg"), 0.095 * u)
        prism(bm, layer, g(side + "UpLeg"), "metal", p(side + "UpLeg"), p(side + "Leg"), 0.1 * u, sides=8, flare=0.8)
        ball(bm, layer, g(side + "Leg"), "joint", p(side + "Leg"), 0.075 * u)
        box(bm, layer, g(side + "Leg"), "cape", p(side + "Leg") + Vector((0, -0.06 * u, -0.02 * u)),
            (0.13 * u, 0.05 * u, 0.15 * u))
        prism(bm, layer, g(side + "Leg"), "metal", p(side + "Leg"), p(side + "Foot"), 0.075 * u, sides=8, flare=1.2)
        foot = (p(side + "Foot") + p(side + "ToeBase")) / 2
        box(bm, layer, g(side + "Foot"), "joint", Vector((foot.x, foot.y, p(side + "Foot").z - 0.03 * u)),
            (0.16 * u, 0.26 * u, 0.12 * u))
        box(bm, layer, g(side + "ToeBase"), "metal", p(side + "ToeBase") + Vector((0, -0.04 * u, 0)),
            (0.15 * u, 0.12 * u, 0.08 * u))

    mesh = bpy.data.meshes.new("robot")
    bm.to_mesh(mesh)
    bm.free()
    for zone in ZONES:
        # The character's own `cape` is still loaded: reuse it, a new one would be `cape.001`.
        mesh.materials.append(bpy.data.materials.get(zone) or bpy.data.materials.new(zone))
    robot = bpy.data.objects.new("robot", mesh)
    bpy.context.scene.collection.objects.link(robot)
    for bone in bones:
        robot.vertex_groups.new(name=bone.name)
    robot.parent = armature
    robot.matrix_parent_inverse = armature.matrix_world.inverted()
    robot.modifiers.new("Armature", "ARMATURE").object = armature
    for poly in mesh.polygons:
        poly.use_smooth = False

    triangles = sum(len(poly.vertices) - 2 for poly in mesh.polygons)
    print(f"robot: {triangles} triangles")
    bpy.ops.export_scene.gltf(
        filepath=str(OUTPUT),
        export_format="GLB",
        export_animations=True,
        export_skins=True,
        export_yup=True,
    )


main()
