"""Adds the waking clips to the character: `get_up`, `undock` and `rise`.

`get_up` plays once, over the time a player takes to get up (`player::GET_UP_TICKS`): lying on its back
on the floor, the body sits up on its hands, rolls onto a knee, then stands. Its first frame is
how a player lies asleep. The lying body stays around the character's feet (its origin), its head
behind them, so that it fits in a car whichever way it lies.

`undock` plays once too, over `player::UNDOCK_TICKS`: a robot hangs in the harness of its charger, its power comes
back in a jolt, it lifts its head in two goes, looks on either side, then pushes the harness up over its head and
stands. The game moves the harness and puts the hands on its bar at the same moments (`game/charger.rs`), so its
arms only have to be about there.

`rise` is a zombie's, over `npc::RISE`: left sitting against a wall for years, its legs out, its head on its chest, as
its first frame has it, it gets its power back all at once, falls back, then heaves itself up, one side after the other.
The arms reach out by themselves once it is up (`game/npcs/zombies.rs`).

The poses are made as in traversal_clips.py, whose helpers this script uses: turns of bones around
the world's axes, from the first frame of the idle clip, and an offset of the hips.

    blender -b --factory-startup --python tools/blender/wake_clips.py -- <input.glb> <output.glb>

The input is the game's character (crates/client/assets/models/characters/character.glb) with
its traversal clips (tools/blender/traversal_clips.py). Running it again on its own output
replaces the clips, but Blender's glTF round trip adds a few redundant keys to the other clips each
time: to change a pose, run the scripts again from the model before them.
"""

import math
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

UP = Vector((0.0, 0.0, 1.0))
# 3.125 s, as long as a robot takes to leave its charger.
UNDOCK_FRAMES = 75


def hung(spine, head, knees=0.3, arms=()):
    """Standing with its knees bent by `knees`, its back rounded by `spine`, its head down by `head`, its arms hanging
    straight whatever the back does; then the turns of `arms`."""
    return {
        # As much lower as thighs and shins of 0.45 m bent that much are shorter.
        "hips": Vector((0.0, 0.0, -0.9 * (1.0 - math.cos(knees)))),
        "turns": [
            ("LeftUpLeg", LEFT, -knees),
            ("LeftLeg", LEFT, 2.0 * knees),
            ("LeftFoot", LEFT, -knees),
            ("RightUpLeg", LEFT, -knees),
            ("RightLeg", LEFT, 2.0 * knees),
            ("RightFoot", LEFT, -knees),
            ("Spine", LEFT, 0.5 * spine),
            ("Spine1", LEFT, 0.5 * spine),
            ("Neck", LEFT, 0.5 * head),
            ("Head", LEFT, 0.5 * head),
            ("LeftArm", LEFT, -spine),
            ("RightArm", LEFT, -spine),
            *arms,
        ],
    }


def reach(lift, bend):
    """Both arms up in front by `lift`, their elbows bent by `bend`."""
    return [
        (side + bone, LEFT, -angle)
        for side in ("Left", "Right")
        for bone, angle in (("Arm", lift), ("ForeArm", bend))
    ]


UNDOCK = [
    # Out of power, hanging in the harness.
    (0, hung(0.4, 1.1)),
    (12, hung(0.4, 1.1)),
    # The power comes back: one jolt, all along its back and down an arm.
    (14, hung(0.12, 0.45, 0.2, [("Head", FORWARD, 0.25), ("RightForeArm", LEFT, -0.7), ("LeftArm", FORWARD, 0.2)])),
    (18, hung(0.4, 1.05, 0.3, [("Head", FORWARD, -0.1)])),
    (22, hung(0.4, 1.05)),
    # Its head comes up, slips, and holds.
    (26, hung(0.25, 0.4, 0.22)),
    (29, hung(0.28, 0.6, 0.22)),
    (33, hung(0.12, -0.05, 0.15)),
    # One look on either side: where is it?
    (37, hung(0.1, -0.05, 0.12, [("Neck", UP, 0.25), ("Head", UP, 0.35)])),
    (42, hung(0.1, 0.05, 0.12, [("Neck", UP, -0.22), ("Head", UP, -0.3), *reach(0.5, 0.9)])),
    # Both hands on the bar, it gathers itself under it...
    (47, hung(0.25, 0.75, 0.2, reach(0.7, 1.0))),
    (52, hung(0.28, 0.8, 0.36, reach(0.75, 1.0))),
    (57, hung(0.24, 0.7, 0.32, reach(0.85, 1.0))),
    # ...and throws it up.
    (64, hung(-0.08, -0.3, 0.02, reach(1.9, 0.5))),
    (69, hung(-0.05, -0.15, 0.05, reach(1.5, 0.5))),
    # Standing, as the idle clip starts.
    (UNDOCK_FRAMES, {"hips": Vector(), "turns": []}),
]


# 2 s, as long as a zombie takes to get up.
RISE_FRAMES = 48


def sat(back, spine, head, thighs, knees, arms=()):
    """Sitting on the ground, leaning `back` against a wall, its back rounded by `spine`, its head down by `head`, its
    thighs (left, right) up by `thighs` from the ground and its knees bent by `knees`; then the turns of `arms`."""
    return {
        "hips": Vector((0.0, 0.12, -0.87)),
        "turns": [
            ("Hips", LEFT, -back),
            ("Spine", LEFT, 0.5 * spine),
            ("Spine1", LEFT, 0.5 * spine),
            ("Neck", LEFT, 0.5 * head),
            ("Head", LEFT, 0.5 * head),
            ("LeftUpLeg", LEFT, back - 1.52 - thighs[0]),
            ("RightUpLeg", LEFT, back - 1.52 - thighs[1]),
            ("LeftUpLeg", FORWARD, 0.16),
            ("RightUpLeg", FORWARD, -0.2),
            ("LeftLeg", LEFT, knees[0]),
            ("RightLeg", LEFT, knees[1]),
            ("LeftFoot", FORWARD, 0.35),
            ("RightFoot", FORWARD, -0.45),
            ("LeftArm", FORWARD, 0.22),
            ("RightArm", FORWARD, -0.3),
            ("LeftArm", LEFT, back - spine),
            ("RightArm", LEFT, back - spine),
            *arms,
        ],
    }


SLUMPED = sat(0.3, 0.55, 0.95, (0.0, 0.3), (0.05, 0.6), [("Head", FORWARD, 0.3)])

RISE = [
    # Out of power, as it was left.
    (0, SLUMPED),
    (4, SLUMPED),
    # It comes back at once: its head is thrown up, an arm jerks.
    (
        7,
        sat(0.3, 0.1, -0.25, (0.1, 0.3), (0.2, 0.6), [("Head", FORWARD, -0.3), ("RightArm", LEFT, -0.9), ("RightForeArm", LEFT, -0.8)]),
    ),
    (11, sat(0.3, 0.45, 0.6, (0.0, 0.3), (0.05, 0.6), [("Head", FORWARD, 0.15)])),
    (14, sat(0.3, 0.45, 0.65, (0.0, 0.3), (0.05, 0.6), [("Head", FORWARD, 0.1)])),
    # It looks up, gathers its legs, leans forward off the wall, its hands down beside it.
    (
        22,
        sat(0.0, 0.5, -0.2, (0.75, 0.6), (1.6, 1.3), [("LeftArm", LEFT, 0.3), ("RightArm", LEFT, 0.3)]),
    ),
    # On a knee, both arms hanging.
    (
        31,
        {
            "hips": Vector((0.05, 0.05, -0.5)),
            "turns": [
                ("Hips", LEFT, 0.15),
                ("Spine", LEFT, 0.5),
                ("Spine1", LEFT, 0.25),
                ("Neck", LEFT, -0.45),
                ("LeftUpLeg", LEFT, -1.6),
                ("LeftLeg", LEFT, 1.5),
                ("RightUpLeg", LEFT, -0.05),
                ("RightLeg", LEFT, 1.6),
                ("RightFoot", LEFT, 0.9),
                ("LeftArm", LEFT, -0.6),
                ("RightArm", LEFT, -0.75),
            ],
        },
    ),
    # Up, staggering to one side, bent forward still.
    (
        40,
        {
            "hips": Vector((-0.04, -0.03, -0.06)),
            "turns": [
                ("Spine", LEFT, 0.55),
                ("Spine1", FORWARD, -0.2),
                ("Neck", LEFT, 0.2),
                ("LeftUpLeg", LEFT, -0.55),
                ("LeftLeg", LEFT, 0.6),
                ("RightUpLeg", LEFT, -0.1),
                ("RightLeg", LEFT, 0.5),
                ("LeftArm", LEFT, -0.55),
                ("RightArm", LEFT, -0.55),
            ],
        },
    ),
    # Standing, as the idle clip starts.
    (RISE_FRAMES, {"hips": Vector(), "turns": []}),
]


def make(armature, rest, name, poses):
    new_clip(armature, name)
    for frame, spec in poses:
        pose(armature, rest, spec)
        key(armature, frame)
    for frame, _ in poses:
        report(armature, name, frame)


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
    make(armature, rest, "get_up", GET_UP)
    make(armature, rest, "undock", UNDOCK)
    make(armature, rest, "rise", RISE)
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
