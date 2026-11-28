"""Adds the traversal clips to the character: `slide` and `climb`.

Each clip is a few key poses, made from the first frame of the idle clip by turning bones around
the world's axes (the character faces -Y, +X is its left, Z is up), and moving the hips. Blender
interpolates between them.

- `slide` loops: lying back, feet first, the left leg stretched forward and the right one tucked
  under, the left hand trailing on the ground. The body bobs a little with the bumps.
- `climb` plays once: the arms reach up for the ledge, pull the body up beside the wall with a knee
  raised against it, push down on the top while the body leans over it, then stand up. The game
  moves the character along the climb's path, and plays this clip over its duration.

The right arm holds items: while the player aims or uses one, the game poses it over any clip.

    blender -b --factory-startup --python tools/blender/traversal_clips.py -- <input.glb> <output.glb>

The input is the game's character (crates/client/assets/models/characters/character.glb), with
its crouching clips (tools/blender/crouch_clips.py). Running it again on its own output replaces
these two clips with the same ones, but Blender's glTF round trip adds a few redundant keys to the
other clips each time: to change a pose, run the scripts again from the model before them.
"""

import math
import sys

import bpy
from mathutils import Matrix, Vector

BONE = "mixamorig:"
FPS = 24
# The axes of the world: the character's left, forward, and up.
LEFT = Vector((1.0, 0.0, 0.0))
FORWARD = Vector((0.0, -1.0, 0.0))
UP = Vector((0.0, 0.0, 1.0))

# A pose is a list of turns, applied in order: (bone, axis, angle in radians). Turning around LEFT
# by a positive angle tips the top of the body forward, and swings what hangs (legs, arms) back.
# Turning around FORWARD by a positive angle swings what hangs towards the left (+X).
# Each pose also moves the hips by an offset, in meters, from where the idle clip has them.

# Sliding: the hips tip back, which swings the legs forward and the back down; the back comes up
# again a little, and the head looks ahead.
SLIDE = {
    "hips": Vector((0.0, 0.25, -0.84)),
    "turns": [
        ("Hips", LEFT, -1.05),
        ("Spine", LEFT, 0.25),
        ("Spine1", LEFT, 0.15),
        ("Neck", LEFT, 0.35),
        ("Head", LEFT, 0.2),
        # The lead leg, stretched forward, the knee a little bent.
        ("LeftUpLeg", LEFT, -0.42),
        ("LeftLeg", LEFT, 0.2),
        ("LeftFoot", LEFT, 0.4),
        # The other one, tucked under: the knee up and out, the foot back under the lead knee.
        ("RightUpLeg", LEFT, -0.45),
        ("RightUpLeg", FORWARD, -0.55),
        ("RightLeg", LEFT, 2.6),
        ("RightFoot", LEFT, 1.2),
        # The left hand trails on the ground behind, the right one stays by the body.
        ("LeftArm", FORWARD, 0.9),
        ("LeftArm", LEFT, 1.2),
        ("RightArm", FORWARD, -0.35),
        ("RightForeArm", LEFT, -0.6),
    ],
}
# The bumps: how much the body rises and leans back at the middle of the loop.
SLIDE_BOB = {
    "hips": Vector((0.0, 0.0, 0.02)),
    "turns": [("Spine", LEFT, -0.06), ("Neck", LEFT, 0.06)],
}
SLIDE_FRAMES = 12

# Climbing, frame by frame.
CLIMB = [
    # Reaching up for the ledge, knees bent to spring.
    (
        0,
        {
            "hips": Vector((0.0, 0.0, -0.18)),
            "turns": [
                ("LeftUpLeg", LEFT, -0.5),
                ("LeftLeg", LEFT, 0.9),
                ("RightUpLeg", LEFT, -0.5),
                ("RightLeg", LEFT, 0.9),
                ("Spine", LEFT, 0.25),
                ("LeftArm", LEFT, -2.7),
                ("RightArm", LEFT, -2.7),
                ("LeftArm", FORWARD, 0.25),
                ("RightArm", FORWARD, -0.25),
            ],
        },
    ),
    # Hanging from it, pulling up: elbows bent, the right knee raised against the wall.
    (
        4,
        {
            "hips": Vector((0.0, 0.08, 0.0)),
            "turns": [
                ("Spine", LEFT, 0.15),
                ("LeftArm", LEFT, -2.2),
                ("RightArm", LEFT, -2.2),
                ("LeftArm", FORWARD, 0.5),
                ("RightArm", FORWARD, -0.5),
                ("LeftForeArm", LEFT, -1.2),
                ("RightForeArm", LEFT, -1.2),
                ("RightUpLeg", LEFT, -1.4),
                ("RightLeg", LEFT, 1.5),
                ("LeftLeg", LEFT, 0.3),
            ],
        },
    ),
    # The feet at the top: leaning over it, the hands pushing down on it by the hips, the right
    # knee up onto it.
    (
        7,
        {
            "hips": Vector((0.0, 0.0, -0.2)),
            "turns": [
                ("Spine", LEFT, 0.6),
                ("Spine1", LEFT, 0.2),
                ("Neck", LEFT, -0.5),
                ("LeftArm", FORWARD, 0.3),
                ("RightArm", FORWARD, -0.3),
                ("LeftArm", LEFT, -0.5),
                ("RightArm", LEFT, -0.5),
                ("LeftForeArm", LEFT, -0.3),
                ("RightForeArm", LEFT, -0.3),
                ("RightUpLeg", LEFT, -1.6),
                ("RightLeg", LEFT, 1.9),
                ("LeftUpLeg", LEFT, 0.3),
                ("LeftLeg", LEFT, 0.6),
            ],
        },
    ),
    # Getting up on it.
    (
        10,
        {
            "hips": Vector((0.0, 0.0, -0.1)),
            "turns": [
                ("Spine", LEFT, 0.3),
                ("RightUpLeg", LEFT, -0.6),
                ("RightLeg", LEFT, 0.8),
                ("LeftUpLeg", LEFT, 0.2),
                ("LeftLeg", LEFT, 0.5),
            ],
        },
    ),
    # Standing, as the idle clip starts.
    (13, {"hips": Vector(), "turns": []}),
]


def use(armature, action):
    armature.animation_data.action = action
    if action.slots:
        armature.animation_data.action_slot = action.slots[0]


def rest_pose(armature):
    """The pose of the first frame of the idle clip, bone by bone, parents first."""
    use(armature, bpy.data.actions["idle"])
    bpy.context.scene.frame_set(0)
    bones = sorted(armature.pose.bones, key=lambda bone: len(bone.parent_recursive))
    return [(bone.name, bone.matrix.copy()) for bone in bones]


def world_matrix(armature, bone):
    return armature.matrix_world @ armature.pose.bones[BONE + bone].matrix


def set_world_matrix(armature, bone, matrix):
    armature.pose.bones[BONE + bone].matrix = armature.matrix_world.inverted() @ matrix
    bpy.context.view_layer.update()


def pose(armature, rest, spec):
    """Puts the armature in the rest pose, then applies `spec`'s turns and hips offset."""
    for name, matrix in rest:
        armature.pose.bones[name].matrix = matrix
        bpy.context.view_layer.update()
    hips = world_matrix(armature, "Hips")
    set_world_matrix(armature, "Hips", Matrix.Translation(spec["hips"]) @ hips)
    for bone, axis, angle in spec["turns"]:
        matrix = world_matrix(armature, bone)
        pivot = matrix.translation.copy()
        turn = Matrix.Translation(pivot) @ Matrix.Rotation(angle, 4, axis) @ Matrix.Translation(-pivot)
        set_world_matrix(armature, bone, turn @ matrix)


def key(armature, frame):
    for bone in armature.pose.bones:
        bone.keyframe_insert("rotation_quaternion", frame=frame)
        bone.keyframe_insert("location", frame=frame)


def combined(base, extra):
    return {"hips": base["hips"] + extra["hips"], "turns": base["turns"] + extra["turns"]}


def new_clip(armature, name):
    if name in bpy.data.actions:
        bpy.data.actions.remove(bpy.data.actions[name])
    action = bpy.data.actions.new(name)
    action.use_fake_user = True
    use(armature, action)
    return action


def make_slide(armature, rest):
    new_clip(armature, "slide")
    for frame, spec in ((0, SLIDE), (SLIDE_FRAMES // 2, combined(SLIDE, SLIDE_BOB)), (SLIDE_FRAMES, SLIDE)):
        pose(armature, rest, spec)
        key(armature, frame)
    report(armature, "slide", 0)


def make_climb(armature, rest):
    new_clip(armature, "climb")
    for frame, spec in CLIMB:
        pose(armature, rest, spec)
        key(armature, frame)
    report(armature, "climb", CLIMB[2][0])


def report(armature, name, frame):
    """Prints how high the body reaches, to compare with the game's hitboxes."""
    bpy.context.scene.frame_set(frame)
    points = [world_matrix(armature, bone.name[len(BONE):]).translation for bone in armature.pose.bones]
    top = max(point.z for point in points)
    bottom = min(point.z for point in points)
    reach = min(point.y for point in points), max(point.y for point in points)
    print(f"{name} at frame {frame}: from {bottom:.2f} m to {top:.2f} m up, {reach[0]:.2f} to {reach[1]:.2f} m along")


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    source, output = args[0], args[1]

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.context.scene.render.fps = FPS
    bpy.ops.import_scene.gltf(filepath=source)
    # The importer adds a sphere to display bones: it isn't part of the model.
    for obj in list(bpy.data.objects):
        if obj.type == "MESH" and obj.parent is None and not obj.vertex_groups:
            bpy.data.objects.remove(obj, do_unlink=True)
    armature = next(obj for obj in bpy.data.objects if obj.type == "ARMATURE")
    for action in bpy.data.actions:
        action.use_fake_user = True
    rest = rest_pose(armature)
    make_slide(armature, rest)
    make_climb(armature, rest)
    use(armature, bpy.data.actions["idle"])

    bpy.ops.export_scene.gltf(
        filepath=output,
        export_format="GLB",
        export_animations=True,
        export_animation_mode="ACTIONS",
        export_skins=True,
        export_apply=False,
        export_yup=True,
    )


if __name__ == "__main__":
    main()
