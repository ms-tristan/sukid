"""What a fixture is made of, piece by piece: the parts a map holds once the fixture is broken
apart (`sukid_shared::city::Part`), so that a map editor moves, turns and sizes each wall, door or
lamp on its own.

Every call of the kit that draws or places something becomes a part, in the fixture's
coordinates: a box (drawn, solid or not), a collider, a flight of stairs, a door, a lamp, a perch, a
sound, or a model for what isn't a box (a tube, a cylinder, letters, a mesh). Each part is in the
group of the functions of the model scripts that made it, as they were called: `flat 2/sofa` is
the sofa of the second flat. `Fixture.save()` writes, beside the model and the layout:
- `crates/shared/fixtures/<name>.parts.ron`: the parts;
- `crates/client/assets/models/fixtures/<name>.parts.glb`: the models of the parts that aren't
  boxes, each around its own middle, named `part<index>`.
"""

import functools
import inspect
import sys
from pathlib import Path

FIXTURES = Path(__file__).resolve().parent
# The kit's own files: their frames aren't groups of a model.
KIT_FILES = {"kit.py", "pieces.py", "build.py"}
# The calls that make geometry other than boxes: the outermost one is a model part.
COMPOSITES = {"cylinder", "tube", "prism", "text", "mesh", "polygon", "shape"}
# Every call of the kit that ends in a part.
RECORDED = COMPOSITES | {"box", "solid", "clip", "slope", "lamp", "door", "perch", "sound", "swing"}
# The sides of a box as the Rust side names them, in the order of the kit's BOX_FACES.
SIDES = ["west", "east", "bottom", "top", "north", "south"]


def instrument(cls):
    """Wraps the kit's methods so that each call that makes a part records it."""
    for name in RECORDED:
        method = getattr(cls, name)
        setattr(cls, name, _recording(method))
    return cls


def _recording(method):
    signature = inspect.signature(method)
    name = method.__name__

    @functools.wraps(method)
    def wrapper(self, *args, **kwargs):
        state = self.pieces
        calls = state.calls
        arguments = signature.bind(self, *args, **kwargs)
        arguments.apply_defaults()
        a = arguments.arguments
        inside_box = "box" in calls
        inside_composite = any(call in COMPOSITES for call in calls)
        capture = name in COMPOSITES and not inside_box and not inside_composite
        before = None
        if capture:
            before = {mat: (len(v), len(f)) for mat, (v, f) in self.parts.items()}
        if not calls:
            state.current_group = state.group(self)
        group = state.current_group
        calls.append(name)
        try:
            result = method(self, *args, **kwargs)
        finally:
            calls.pop()
        if "swing" in calls:
            # Drawn by the swing itself.
            pass
        elif capture:
            state.model(self, group, before)
        elif name == "swing":
            state.add(group, self.frame.point(a["pivot"]), self.frame.yaw, (
                "Swing", {"length": a["length"], "seat": tuple(a["seat"])}))
        elif name == "box" and not inside_composite:
            tilt = a["tilt"] or (0.0, 0.0)
            faces = {}
            for side in a["hide"]:
                faces[side] = "Hidden"
            for side, mat in (a["mats"] or {}).items():
                if side not in a["hide"]:
                    faces[side] = f"Painted({mat})"
            state.add(group, self.frame.point(a["center"]), self.frame.yaw + a["yaw"], (
                "Box", {
                    "size": tuple(a["size"]),
                    "material": a["mat"],
                    "faces": faces,
                    "tilt": tilt,
                    "solid": bool(a["solid"]) and not a["tilt"],
                }))
        elif name == "solid" and calls[-1:] != ["box"]:
            state.add(group, self.frame.point(a["center"]), self.frame.yaw + a["yaw"],
                      ("Collider", {"size": tuple(a["size"]), "clip": False}))
        elif name == "clip":
            state.add(group, self.frame.point(a["center"]), self.frame.yaw + a["yaw"],
                      ("Collider", {"size": tuple(a["size"]), "clip": True}))
        elif name == "slope":
            state.add(group, self.frame.point(a["center"]), self.frame.yaw + a["yaw"],
                      ("Slope", {"size": tuple(a["size"]), "rise": a["rise"]}))
        elif name == "lamp":
            state.add(group, self.frame.point(a["at"]), 0.0, (
                "Lamp", {"kind": a["kind"], "intensity": float(a["intensity"]), "range": a["range_"]}))
        elif name == "door":
            state.add(group, self.frame.point(a["hinge"]), self.frame.yaw + a["yaw"], (
                "Door", {"style": a["style"], "locked": bool(a["locked"]), "reverse": bool(a["reverse"])}))
        elif name == "perch":
            state.add(group, self.frame.point(a["at"]), 0.0, ("Perch", {}))
        elif name == "sound":
            state.add(group, self.frame.point(a["at"]), 0.0, ("Sound", a["sound"]))
        return result

    return wrapper


class Pieces:
    """The parts of a fixture as its script builds it."""

    def __init__(self, fixture_name):
        self.fixture_name = fixture_name
        # The kit's calls in progress, outermost first.
        self.calls = []
        # (group, at, yaw, shape) in the order of the calls.
        self.parts = []
        # The geometry of each model part, around its middle (see `model`), and an index by
        # content: the same shape in two places is one model.
        self.models = []
        self.model_index = {}
        self.current_group = ()
        # Each call of a function of a model script, by its frame (kept alive: its id stays its
        # own), and how many times each function was called under the same group.
        self.labels = {}
        self.alive = []
        self.counts = {}

    def group(self, fixture):
        """The group of what is being made: the calls of the model scripts' functions on the
        stack, but the outermost one, which builds the fixture itself."""
        frames = []
        frame = sys._getframe(2)
        while frame is not None:
            path = Path(frame.f_code.co_filename)
            if FIXTURES in path.parents and path.name not in KIT_FILES:
                frames.append(frame)
            frame = frame.f_back
        frames.reverse()
        path = ()
        for frame in frames[1:]:
            label = self.labels.get(id(frame))
            if label is None:
                name = frame.f_code.co_name.replace("_", " ").strip()
                count = self.counts.get((path, name), 0) + 1
                self.counts[(path, name)] = count
                label = (path, name, count)
                self.labels[id(frame)] = label
                self.alive.append(frame)
            path = path + (label,)
        return path

    def add(self, group, at, yaw, shape):
        self.parts.append((group, tuple(at), yaw, shape))

    def model(self, fixture, group, before):
        """Takes what the kit drew since `before` as a model part, around its middle."""
        geometry = {}
        for mat, (vertices, faces) in fixture.parts.items():
            v0, f0 = before.get(mat, (0, 0))
            if len(faces) == f0:
                continue
            new_faces = [tuple(i - v0 for i in face) for face in faces[f0:]]
            geometry[mat] = (vertices[v0:], new_faces)
        points = [p for vertices, _ in geometry.values() for p in vertices]
        if not points:
            return
        low = [min(p[k] for p in points) for k in range(3)]
        high = [max(p[k] for p in points) for k in range(3)]
        middle = tuple((low[k] + high[k]) / 2.0 for k in range(3))
        size = tuple(max(high[k] - low[k], 0.001) for k in range(3))
        around = {
            mat: ([tuple(p[k] - middle[k] for k in range(3)) for p in vertices], faces)
            for mat, (vertices, faces) in geometry.items()
        }
        key = tuple(sorted(
            (mat, tuple(tuple(round(c, 4) for c in p) for p in vertices), tuple(faces))
            for mat, (vertices, faces) in around.items()
        ))
        index = self.model_index.get(key)
        if index is None:
            index = len(self.models)
            self.model_index[key] = index
            self.models.append(around)
        self.add(group, middle, 0.0, ("Model", {"index": index, "size": size}))

    def group_names(self):
        """Every group a part is in, as a path: a function called once under its group goes
        without its number."""
        names = {}
        for group, *_ in self.parts:
            for depth in range(1, len(group) + 1):
                path = group[:depth]
                if path not in names:
                    segments = []
                    for parent, name, count in path:
                        alone = self.counts.get((parent, name), 0) == 1
                        segments.append(name if alone else f"{name} {count}")
                    names[path] = "/".join(segments)
        return names


def camel(name):
    return "".join(word.capitalize() for word in name.split("_"))


def write(fixture, layouts, scale, r4, ron_vec):
    """Writes the parts of `fixture` (its `.parts.ron`), as big as the game builds it."""
    state = fixture.pieces
    names = state.group_names()
    order = sorted(set(names.values()))
    index = {name: i + 1 for i, name in enumerate(order)}
    grown = lambda v: tuple(c * scale for c in v)
    lines = ["// Written by tools/blender/fixtures: don't edit, run the script again.", "("]
    lines.append("    groups: [")
    for name in order:
        lines.append(f"        {name!r},".replace("'", '"'))
    lines.append("    ],")
    lines.append("    parts: [")
    for group, at, yaw, (kind, data) in state.parts:
        number = index[names[group]] if group else 0
        head = f"(group: {number}, at: {ron_vec(grown(at))}, yaw: {r4(yaw)!r}, shape: "
        if kind == "Box":
            fields = [f"size: {ron_vec(grown(data['size']))}", f"material: {data['material']}"]
            if data["faces"]:
                faces = ", ".join(f"{side}: {data['faces'][side]}" for side in SIDES if side in data["faces"])
                fields.append(f"faces: ({faces})")
            if any(data["tilt"]):
                fields.append(f"tilt: ({r4(data['tilt'][0])!r}, {r4(data['tilt'][1])!r})")
            if data["solid"]:
                fields.append("solid: true")
            shape = f"Box({', '.join(fields)})"
        elif kind == "Collider":
            shape = f"Collider(size: {ron_vec(grown(data['size']))}" + (", clip: true)" if data["clip"] else ")")
        elif kind == "Slope":
            shape = f"Slope(size: {ron_vec(grown(data['size']))}, rise: {r4(data['rise'] * scale)!r})"
        elif kind == "Model":
            shape = (f"Model(fixture: {camel(fixture.name)}, index: {data['index']}, "
                     f"size: {ron_vec(grown(data['size']))})")
        elif kind == "Lamp":
            shape = (f"Lamp(kind: {data['kind']}, intensity: {data['intensity']!r}, "
                     f"range: {r4(data['range'] * scale)!r})")
        elif kind == "Door":
            shape = (f"Door(style: {data['style']}, locked: {str(data['locked']).lower()}, "
                     f"reverse: {str(data['reverse']).lower()})")
        elif kind == "Swing":
            shape = f"Swing(length: {r4(data['length'] * scale)!r}, seat: {ron_vec(grown(data['seat']))})"
        elif kind == "Perch":
            shape = "Perch"
        elif kind == "Sound":
            shape = f"Sound({data})"
        else:
            raise ValueError(kind)
        lines.append(f"        {head}{shape}),")
    lines.append("    ],")
    lines.append(")")
    (layouts / f"{fixture.name}.parts.ron").write_text("\n".join(lines) + "\n")
