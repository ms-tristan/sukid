"""Adds the waking clip to the character: `get_up`.

It plays once, over the time a player takes to get up (`player::GET_UP_TICKS`): lying on its back
on the floor, the body sits up on its hands, rolls onto a knee, then stands. Its first frame is
how a player lies asleep. The lying body stays around the character's feet (its origin), its head
behind them, so that it fits in a car whichever way it lies.

The poses are made as in traversal_clips.py, whose helpers this script uses: turns of bones around
the world's axes, from the first frame of the idle clip, and an offset of the hips.

    blender -b --factory-startup --python tools/blender/wake_clips.py -- <input.glb> <output.glb>

The input is the game's character (crates/client/assets/models/characters/character.glb) with
its traversal clips (tools/blender/traversal_clips.py). Running it again on its own output
replaces the clip, but Blender's glTF round trip adds a few redundant keys to the other clips each
time: to change a pose, run the scripts again from the model before them.
"""

import os
import sys

import bpy
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from traversal_clips import FORWARD, LEFT, key, new_clip, pose, report, rest_pose, use  # noqa: E402

FPS = 24
# 2.5 s, as long as a player gets up in the game.
FRAMES = 60

GET_UP = [
    # Lying on its back, arms along the body, the head turned a little aside.
    (
        0,
        {
            "hips": Vector((0.0, 0.15, -1.05)),
            "turns": [
                ("Hips", LEFT, -1.57),
                ("Neck", LEFT, 0.15),
                ("Head", FORWARD, 0.3),
                ("LeftArm", FORWARD, 0.15),
                ("RightArm", FORWARD, -0.15),
                ("LeftUpLeg", FORWARD, 0.08),
                ("RightUpLeg", FORWARD, -0.08),
                ("LeftFoot", LEFT, 0.5),
                ("RightFoot", LEFT, 0.5),
            ],
        },
    ),
    # Still lying, stirring: the knees come up a little.
    (
        12,
        {
            "hips": Vector((0.0, 0.15, -1.05)),
            "turns": [
                ("Hips", LEFT, -1.57),
                ("Neck", LEFT, 0.3),
                ("LeftArm", FORWARD, 0.25),
                ("RightArm", FORWARD, -0.25),
                ("LeftUpLeg", LEFT, -0.35),
                ("LeftLeg", LEFT, 0.6),
                ("RightUpLeg", LEFT, -0.15),
                ("RightLeg", LEFT, 0.3),
            ],
        },
    ),
    # Sitting up, leaning on its hands behind it, the knees bent.
    (
        26,
        {
            "hips": Vector((0.0, 0.1, -0.93)),
            "turns": [
                ("Hips", LEFT, -1.4),
                ("Spine", LEFT, 0.55),
                ("Spine1", LEFT, 0.45),
                ("Neck", LEFT, 0.2),
                ("LeftArm", FORWARD, 0.65),
                ("RightArm", FORWARD, -0.65),
                ("LeftArm", LEFT, 0.25),
                ("RightArm", LEFT, 0.25),
                ("LeftForeArm", LEFT, -0.35),
                ("RightForeArm", LEFT, -0.35),
                ("LeftHand", LEFT, -0.9),
                ("RightHand", LEFT, -0.9),
                ("LeftUpLeg", LEFT, -0.9),
                ("LeftLeg", LEFT, 1.6),
                ("RightUpLeg", LEFT, -0.6),
                ("RightLeg", LEFT, 1.1),
            ],
        },
    ),
    # Onto the right knee, the left foot planted, a hand on the left knee.
    (
        40,
        {
            "hips": Vector((0.0, 0.05, -0.5)),
            "turns": [
                ("Hips", LEFT, -0.1),
                ("Spine", LEFT, 0.45),
                ("Spine1", LEFT, 0.2),
                ("Neck", LEFT, -0.3),
                ("LeftUpLeg", LEFT, -1.55),
                ("LeftLeg", LEFT, 1.55),
                ("RightUpLeg", LEFT, 0.1),
                ("RightLeg", LEFT, 1.6),
                ("RightFoot", LEFT, 0.9),
                ("LeftArm", LEFT, -0.7),
                ("LeftForeArm", LEFT, -0.5),
                ("RightArm", FORWARD, -0.15),
            ],
        },
    ),
    # Pushing up off the knee, bent forward.
    (
        50,
        {
            "hips": Vector((0.0, 0.05, -0.04)),
            "turns": [
                ("Spine", LEFT, 0.5),
                ("Neck", LEFT, -0.3),
                ("LeftUpLeg", LEFT, -0.6),
                ("LeftLeg", LEFT, 0.7),
                ("RightUpLeg", LEFT, -0.2),
                ("RightLeg", LEFT, 0.6),
                ("LeftArm", LEFT, -0.3),
                ("RightArm", LEFT, -0.3),
            ],
        },
    ),
    # Standing, as the idle clip starts.
    (FRAMES, {"hips": Vector(), "turns": []}),
]


def make_get_up(armature, rest):
    new_clip(armature, "get_up")
    for frame, spec in GET_UP:
        pose(armature, rest, spec)
        key(armature, frame)
    for frame, _ in GET_UP:
        report(armature, "get_up", frame)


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
    make_get_up(armature, rest)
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
