"""Turns the character into a PS2-era model: about 2,500 triangles, smooth (Gouraud) shaded.

Keeps what the game relies on: the skeleton and its bone names (the right arm aims and holds items,
the bodies of the dead move the bones), the four standing clips (idle, walk, run, jump; run
tools/blender/crouch_clips.py afterwards to add the crouching ones), the material names of the body
zones (the game colors them, and the cape takes the player's color) and the drawing of the eyes.

    blender -b --factory-startup --python tools/blender/lowpoly_character.py -- \
        <source.glb> <output.glb> [target triangles]

The source is the high-poly character (crates/client/assets/models/characters/character.glb
before this script ran: keep it outside the repository). Running this twice on the same source
gives the same model.
"""

import sys

import bpy

DEFAULT_TARGET = 2500
# Meshes this small (the eyes) are kept as they are.
KEEP_BELOW = 1000


def triangles(obj):
    return sum(len(polygon.vertices) - 2 for polygon in obj.data.polygons)


def main():
    args = sys.argv[sys.argv.index("--") + 1:]
    source, output = args[0], args[1]
    target = int(args[2]) if len(args) > 2 else DEFAULT_TARGET

    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.import_scene.gltf(filepath=source)

    # The importer adds a sphere to display bones: it isn't part of the model.
    for obj in list(bpy.data.objects):
        if obj.type == "MESH" and obj.parent is None and not obj.vertex_groups:
            bpy.data.objects.remove(obj, do_unlink=True)

    for obj in [o for o in bpy.data.objects if o.type == "MESH"]:
        before = triangles(obj)
        if before >= KEEP_BELOW:
            bpy.ops.object.select_all(action="DESELECT")
            bpy.context.view_layer.objects.active = obj
            obj.select_set(True)
            # The source is a soup of separate triangles: weld them first, or collapsing would
            # only shrink each one. UVs belong to face corners, so seams keep theirs.
            bpy.ops.object.mode_set(mode="EDIT")
            bpy.ops.mesh.select_all(action="SELECT")
            bpy.ops.mesh.remove_doubles(threshold=0.0001, use_unselected=False)
            bpy.ops.object.mode_set(mode="OBJECT")
            # Collapse keeps the vertex weights (interpolated) and the UVs. It must come before
            # the armature in the stack, to work on the rest pose.
            decimate = obj.modifiers.new("Decimate", "DECIMATE")
            decimate.decimate_type = "COLLAPSE"
            decimate.ratio = target / before
            decimate.use_collapse_triangulate = True
            while obj.modifiers[0] != decimate:
                bpy.ops.object.modifier_move_up(modifier=decimate.name)
            bpy.ops.object.modifier_apply(modifier=decimate.name)
        for polygon in obj.data.polygons:
            polygon.use_smooth = True
        print(f"{obj.name}: {before} -> {triangles(obj)} triangles")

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
