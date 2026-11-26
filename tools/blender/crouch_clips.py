"""Adds the crouching clips to the character: `crouch_idle` and `crouch_walk`.

Each one is made from a standing clip (idle, walk): the hips go down, the back leans forward and
the head looks up again, while inverse kinematics keeps every foot where the standing clip puts
it, so the knees bend instead of the feet sinking into the ground. The arms keep their motion.

    blender -b --factory-startup --python tools/blender/crouch_clips.py -- <input.glb> <output.glb>

The input is the game's character (crates/client/assets/models/characters/character.glb). Running
it again on its own output replaces the clips: it gives the same model.
"""

import math
import sys

import bpy
from mathutils import Matrix, Vector

BONE = "mixamorig:"
# (standing clip, crouching clip): the crouching clip moves like the standing one.
CLIPS = [("idle", "crouch_idle"), ("walk", "crouch_walk")]
# How far the hips go down, in meters: the head ends up about as high as a crouching body
# (sukid_shared::player::CROUCH_HEIGHT).
DROP = 0.68
# How far the back leans forward, and how much of it the neck gives back, in radians.
LEAN = 0.5
LOOK_UP = 0.5
# How much of the standing stride, and of the height the feet are lifted to, crouching keeps.
STRIDE = 0.6
LIFT = 0.5
# Where the knees point: this far in front of the legs, in meters, and a little outward (how
# much outward counts against forward when choosing).
POLE_DISTANCE = 1.0
KNEES_OUT = 0.3
# The pole angles tried, in degrees.
POLE_STEP = 10
# The character faces -Y in Blender (+Z in glTF): forward.
FORWARD = Vector((0.0, -1.0, 0.0))


def frame_range(action):
    start, end = action.frame_range
    return range(int(round(start)), int(round(end)) + 1)


def world_matrix(armature, bone):
    return armature.matrix_world @ armature.pose.bones[BONE + bone].matrix


def set_world_matrix(armature, bone, matrix):
    armature.pose.bones[BONE + bone].matrix = armature.matrix_world.inverted() @ matrix
    bpy.context.view_layer.update()


def use(armature, action):
    armature.animation_data.action = action
    if action.slots:
        armature.animation_data.action_slot = action.slots[0]


def empty(name):
    obj = bpy.data.objects.new(name, None)
    bpy.context.scene.collection.objects.link(obj)
    obj.rotation_mode = "QUATERNION"
    return obj


def record_feet(armature, action):
    """Where the standing clip has the ankles and the hips, per frame."""
    use(armature, action)
    frames = {}
    for frame in frame_range(action):
        bpy.context.scene.frame_set(frame)
        frames[frame] = {
            side: (world_matrix(armature, side + "Foot"), world_matrix(armature, side + "UpLeg"))
            for side in ("Left", "Right")
        }
    return frames


def shorten_steps(feet):
    """Crouching steps are shorter and lower: the standing stride would kick the back foot up
    behind lowered hips. Scales how far each foot goes forward and back of its hip, and how high
    it lifts above its lowest point."""
    for side in ("Left", "Right"):
        lowest = min(sides[side][0].translation.z for sides in feet.values())
        for sides in feet.values():
            ankle, hip = sides[side]
            ankle = ankle.copy()
            ankle.translation.y = hip.translation.y + (ankle.translation.y - hip.translation.y) * STRIDE
            ankle.translation.z = lowest + (ankle.translation.z - lowest) * LIFT
            sides[side] = (ankle, hip)
    return feet


def lower_body(armature, action):
    """Keys the hips lower and the back leaning forward, on every frame of `action`."""
    use(armature, action)
    for frame in frame_range(action):
        bpy.context.scene.frame_set(frame)
        hips = world_matrix(armature, "Hips")
        set_world_matrix(armature, "Hips", Matrix.Translation((0.0, 0.0, -DROP)) @ hips)
        for bone, angle in (("Spine", LEAN), ("Neck", -LEAN * LOOK_UP)):
            matrix = world_matrix(armature, bone)
            pivot = matrix.translation.copy()
            turn = (
                Matrix.Translation(pivot)
                @ Matrix.Rotation(angle, 4, "X")
                @ Matrix.Translation(-pivot)
            )
            set_world_matrix(armature, bone, turn @ matrix)
        for bone in ("Hips", "Spine", "Neck"):
            pose_bone = armature.pose.bones[BONE + bone]
            pose_bone.keyframe_insert("location", frame=frame)
            pose_bone.keyframe_insert("rotation_quaternion", frame=frame)


def plant_feet(armature, feet, pole_angles):
    """IK constraints holding each foot where the standing clip has it, each knee turned by its
    pole angle (radians, per side). Returns the empties."""
    helpers = []
    for side, pole_angle in pole_angles.items():
        target = empty(f"ik_{side}")
        pole = empty(f"pole_{side}")
        for frame, sides in feet.items():
            ankle, hip = sides[side]
            target.location = ankle.translation
            target.rotation_quaternion = ankle.to_quaternion()
            target.keyframe_insert("location", frame=frame)
            target.keyframe_insert("rotation_quaternion", frame=frame)
            lowered_hip = hip.translation - Vector((0.0, 0.0, DROP))
            pole.location = (lowered_hip + ankle.translation) / 2.0 + FORWARD * POLE_DISTANCE
            pole.keyframe_insert("location", frame=frame)
        # On the foot, reaching with its head (the ankle): the importer gives the bones tails
        # meters away, so the shin's tail can't be what reaches the target.
        foot = armature.pose.bones[BONE + side + "Foot"]
        ik = foot.constraints.new("IK")
        ik.target = target
        ik.pole_target = pole
        ik.pole_angle = pole_angle
        ik.use_tail = False
        ik.chain_count = 2
        # The feet keep the angle they have in the standing clip.
        keep = foot.constraints.new("COPY_ROTATION")
        keep.target = target
        helpers += [target, pole]
    return helpers


def knee_scores(armature, frame):
    """Per side, how well the knees point: forward, and a little outward."""
    bpy.context.scene.frame_set(frame)
    scores = {}
    for side, outward in (("Left", Vector((1.0, 0.0, 0.0))), ("Right", Vector((-1.0, 0.0, 0.0)))):
        hip = world_matrix(armature, side + "UpLeg").translation
        knee = world_matrix(armature, side + "Leg").translation
        ankle = world_matrix(armature, side + "Foot").translation
        bend = knee - (hip + ankle) / 2.0
        scores[side] = bend.dot(FORWARD) + KNEES_OUT * bend.dot(outward)
    return scores


def bake(armature, action, name):
    """Bakes what the constraints make of `action` into a new clip called `name`."""
    use(armature, action)
    bpy.context.view_layer.objects.active = armature
    armature.select_set(True)
    bpy.ops.object.mode_set(mode="POSE")
    bpy.ops.pose.select_all(action="SELECT")
    frames = frame_range(action)
    bpy.ops.nla.bake(
        frame_start=frames.start,
        frame_end=frames.stop - 1,
        only_selected=False,
        visual_keying=True,
        clear_constraints=True,
        use_current_action=False,
        bake_types={"POSE"},
    )
    bpy.ops.object.mode_set(mode="OBJECT")
    baked = armature.animation_data.action
    baked.name = name
    baked.use_fake_user = True
    return baked


def crouch(armature, source, name):
    feet = shorten_steps(record_feet(armature, source))
    working = source.copy()
    working.name = name + "_working"
    lower_body(armature, working)
    # The rig's bones don't say which way a knee bends (the two legs are mirrored): keep, for
    # each one, the pole angle that bends it the most naturally.
    best = {side: (0.0, -math.inf) for side in ("Left", "Right")}
    for angle in range(-180, 180, POLE_STEP):
        angles = {side: math.radians(angle) for side in best}
        helpers = plant_feet(armature, feet, angles)
        use(armature, working)
        for side, score in knee_scores(armature, min(feet)).items():
            if score > best[side][1]:
                best[side] = (math.radians(angle), score)
        clear(armature, helpers)
    helpers = plant_feet(armature, feet, {side: angle for side, (angle, _) in best.items()})
    baked = bake(armature, working, name)
    clear(armature, helpers)
    bpy.data.actions.remove(working)
    use(armature, baked)
    bpy.context.scene.frame_set(min(feet))
    head = world_matrix(armature, "HeadTop_End").translation.z
    poles = ", ".join(f"{side} {math.degrees(angle):.0f}°" for side, (angle, _) in best.items())
    print(f"{name}: pole angles {poles}, head at {head:.2f} m")


def fix_bone_lengths(armature):
    """The importer makes bones 100 times too long, and inverse kinematics solves chains of
    bones from their heads to their tails: shorten each one to reach its child. Only lengths
    change, not directions, and glTF doesn't store tails: the exported skeleton is the same."""
    bpy.context.view_layer.objects.active = armature
    bpy.ops.object.mode_set(mode="EDIT")
    for bone in armature.data.edit_bones:
        if len(bone.children) == 1:
            bone.length = (bone.children[0].head - bone.head).length
        else:
            bone.length /= 100.0
    bpy.ops.object.mode_set(mode="OBJECT")


def clear(armature, helpers):
    for side in ("Left", "Right"):
        for bone in (side + "Leg", side + "Foot"):
            constraints = armature.pose.bones[BONE + bone].constraints
            for constraint in list(constraints):
                constraints.remove(constraint)
    for helper in helpers:
        bpy.data.objects.remove(helper, do_unlink=True)


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    source, output = args[0], args[1]

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=source)
    # The importer adds a sphere to display bones: it isn't part of the model.
    for obj in list(bpy.data.objects):
        if obj.type == "MESH" and obj.parent is None and not obj.vertex_groups:
            bpy.data.objects.remove(obj, do_unlink=True)
    armature = next(obj for obj in bpy.data.objects if obj.type == "ARMATURE")
    fix_bone_lengths(armature)
    for _, name in CLIPS:
        if name in bpy.data.actions:
            bpy.data.actions.remove(bpy.data.actions[name])
    for action in bpy.data.actions:
        action.use_fake_user = True
    for standing, crouching in CLIPS:
        crouch(armature, bpy.data.actions[standing], crouching)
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
