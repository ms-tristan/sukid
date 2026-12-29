"""The metro's tunnels: details modelled in Sculta (`meshes/<name>.sculta`, a program for the Sculta
modeller, exported as `meshes/<name>.obj`) and made fixtures here, with the boxes that collide
around them. They're true to size: the kit builds everything `SCALE` times bigger, so these
numbers are divided by it (a track's gauge is what it is, whatever the settlement's scale)."""

from pathlib import Path

from kit import SCALE, Fixture

MESHES = Path(__file__).resolve().parent.parent / "meshes"


def true(v):
    """A position or a size, in real meters, as the kit takes it."""
    return tuple(c / SCALE for c in v)


def read_obj(name):
    """The points of the mesh Sculta exported as `name` (Z up), and the faces of each of its
    objects (`o` groups), by the object's name: the indices count every point of the file."""
    points, objects, faces = [], {}, None
    for line in (MESHES / f"{name}.obj").read_text().splitlines():
        fields = line.split()
        if not fields:
            continue
        if fields[0] == "o":
            faces = objects.setdefault(fields[1], [])
        elif fields[0] == "v":
            points.append(tuple(float(c) for c in fields[1:4]))
        elif fields[0] == "f":
            faces.append(tuple(int(field.split("/")[0]) - 1 for field in fields[1:]))
    return points, objects


def sculpted(f, name, materials):
    """The mesh `name` drawn in `f`, true to size, each of its objects of the material
    `materials` gives it by name: Sculta's Z up turned to the game's Y up (its +y going to -z)."""
    points, objects = read_obj(name)
    for obj, faces in sorted(objects.items()):
        # What moves is a model of its own.
        if materials[obj] is None:
            continue
        used = sorted({i for face in faces for i in face})
        index = {old: new for new, old in enumerate(used)}
        local = [(x / SCALE, z / SCALE, -y / SCALE) for x, y, z in (points[i] for i in used)]
        f.mesh(materials[obj], local, [tuple(index[i] for i in face) for face in faces])


def tunnel_lamp(name="tunnel_lamp", dead=False):
    """A caged bulkhead lamp, its back on a wall, facing -z, its bulb's middle at the origin; a
    dead one has dark glass and gives no light."""
    f = Fixture(name)
    metal = "metal_dark"
    sculpted(f, "tunnel_lamp", {
        "plate": metal, "body": metal, "rim": metal, "bars": metal, "conduit": metal,
        "glass": "glass" if dead else "bulb",
    })
    if not dead:
        f.lamp(true((0.0, 0.0, -0.4)), "Bulb", 120_000.0, 8.0 / SCALE)
    return f


def tunnel_lamp_dead():
    return tunnel_lamp("tunnel_lamp_dead", dead=True)


def track_signal():
    """A signal beside a track, its lenses (red lit, the other dark) facing -x, towards the trains
    coming along +x."""
    f = Fixture("track_signal")
    metal = "metal_dark"
    sculpted(f, "track_signal", {
        "mast": metal, "head": metal, "hoods": metal, "plate": metal,
        "foot": "concrete", "red": "red_light", "dark": "glass",
    })
    f.solid(true((0.0, 1.15, 0.0)), true((0.16, 2.3, 0.16)))
    f.solid(true((0.0, 2.55, 0.0)), true((0.24, 0.62, 0.34)))
    return f


def buffer_stop():
    """A buffer stop across a track running along +x, its pad's face at x = -0.23 between the
    rails, braced back to them."""
    f = Fixture("buffer_stop")
    rust = "rust"
    sculpted(f, "buffer_stop", {
        "beam": "metal_red", "stripe_a": "paint_white", "stripe_b": "paint_white",
        "pad": "rubber", "posts": rust, "braces": rust, "feet": rust,
        "lamp_box": "metal_dark", "lens": "red_light",
    })
    # The beam and its pad, down to the rails: what a train or a body meets.
    f.solid(true((-0.055, 0.65, 0.0)), true((0.35, 1.3, 1.9)))
    return f


FIXTURES = {
    "tunnel_lamp": tunnel_lamp,
    "tunnel_lamp_dead": tunnel_lamp_dead,
    "track_signal": track_signal,
    "buffer_stop": buffer_stop,
}
