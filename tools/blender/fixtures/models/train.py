"""The metro's train: a car, the bare shell a player starts with, and the leaf of its doors.

A car is drawn in its own frame, true to size (the kit's `SCALE` is undone, as in metro.py): its
origin on the rail tops under its middle, its front along +x, its right side along +z. It is a
reference frame of its own in the game (`sukid_shared::train`), so what the rules need of it isn't
baked into the city: this script writes it apart, as `crates/shared/trains/car.ron` (its colliders,
its doors, its lamps, its couplers and the places parts are mounted later), beside the model
`models/fixtures/train_car.glb`. Every wall is drawn by the call that writes its collider.

The car fits the room the tunnels leave a train (`sukid_shared::city::tunnel::car`): 20 m over its
couplers, 3.1 m wide, its roof 4 m over the rails, its floor 1.1 m over them, level with a
platform. The bogies and the couplers are modelled in Sculta (`meshes/train_*.sculta`).

Its doors slide: each opening has two leaves (`train_door.glb`, drawn around its middle, its
outer face along +z) riding outside the wall, which part along the car to open.

Each end wall has a gangway: an opening onto the next car coupled there, a floor plate and
bellows out to the coupler's face, where the next car's meet them. The game shuts it with two
leaves while nothing is coupled there.
"""

import math

from kit import LAYOUTS, SCALE, Fixture, r4
from .metro import sculpted, true
from .vehicles import extrude

# The car's body, in meters (see the module's documentation).
HALF_LENGTH = 9.6  # its end walls' outer faces; the couplers reach 0.4 further
COUPLER = 10.0  # where a coupler's face is: half the room's length
HALF_WIDTH = 1.5  # its sides' outer faces: the leaves ride outside, within 1.55
WALL = 0.08
FLOOR = 1.1  # the top of its floor over the rail tops
UNDER = 0.25  # the bottom of its underframe: nobody crawls under it
CANT = 3.5  # where its sides end and its roof starts
ROOF = 4.0  # the top of its roof
CEILING = 3.3  # under the ceiling inside
BOGIES = 7.0  # its bogies' pivots, either side of its middle

# Its doors: three a side, the same on both, each a pair of leaves.
DOORS = (-6.0, 0.0, 6.0)
DOOR_WIDTH = 1.3
DOOR_HEIGHT = 1.95
LEAF_THICKNESS = 0.03
# Where the leaves ride: their middle, just outside the side.
LEAF_PLANE = HALF_WIDTH + 0.005 + LEAF_THICKNESS / 2

# A leaf's window, over its bottom, and the frame either side of it; its glass, from the leaf's middle.
LEAF_SILL, LEAF_TOP, LEAF_POST = 0.95, DOOR_HEIGHT - 0.25, 0.1
LEAF_PANE = ((0.0, (LEAF_SILL + LEAF_TOP - DOOR_HEIGHT) / 2, 0.0),
             (DOOR_WIDTH / 2 - 2 * LEAF_POST, LEAF_TOP - LEAF_SILL, LEAF_THICKNESS / 3))

# The gangway at each end: its opening, on the floor in the middle of the end wall.
GANGWAY_WIDTH = 1.3
GANGWAY_HEIGHT = 1.95

# Its windows' sill and top, over the floor.
SILL = FLOOR + 0.85
WINDOW_TOP = FLOOR + 1.85

BODY = "metal_blue"  # outside, below the windows
BAND = "paint_blue"  # outside, the windows' band and above
INSIDE = "paint_cream"

CAR_LAYOUT = LAYOUTS.parent / "trains" / "car.ron"


class Car:
    """A fixture drawn in true meters, which keeps what the rules need of the car as it draws."""

    def __init__(self, name):
        self.f = Fixture(name)
        self.solids = []
        self.doors = []
        self.lamps = []
        self.couplers = []
        self.mounts = []
        self.panes = []

    def box(self, mat, center, size, hide=(), mats=None):
        self.f.box(mat, true(center), true(size), hide=hide, mats=mats)

    def block(self, mat, center, size, hide=(), mats=None):
        """A box drawn, and its collider."""
        self.box(mat, center, size, hide, mats)
        self.solid(center, size)

    def solid(self, center, size):
        """A collider alone, around what is drawn in more detail."""
        self.solids.append((center, size))

    def tube(self, mat, a, b, radius, sides=6):
        self.f.tube(mat, true(a), true(b), radius / SCALE, sides=sides)

    def door(self, x, side):
        """A doorway in a side (+1: right, -1: left), its middle at `x`."""
        self.doors.append(((x, FLOOR, side * LEAF_PLANE), side))

    def lamp(self, at, intensity, range_, flicker=False):
        self.lamps.append((at, intensity, range_, flicker))

    def mount(self, kind, center, size):
        """A place where a part is mounted later (`sukid_shared::train::MountKind`): the room it
        gives, standing on the floor."""
        self.mounts.append((kind, center, size))

    def save(self, layout=True):
        self.f.save(layout=False)
        self.write_layout()

    def write_layout(self):
        low, high = self.f.bounds()
        v = lambda p: "({}, {}, {})".format(*(repr(r4(c)) for c in p))
        lines = ["// Written by tools/blender/fixtures/models/train.py: don't edit, run it again.", "("]
        lines.append(f"    min: {v(c * SCALE for c in low)},")
        lines.append(f"    max: {v(c * SCALE for c in high)},")
        room = (HALF_LENGTH - WALL, HALF_WIDTH - WALL)
        lines.append(f"    inside: ({v((-room[0], FLOOR, -room[1]))}, {v((room[0], CEILING, room[1]))}),")
        lines.append("    solids: [")
        for center, size in self.solids:
            lines.append(f"        (center: {v(center)}, size: {v(size)}),")
        lines.append("    ],")
        lines.append("    panes: [")
        for center, size in self.panes:
            lines.append(f"        (center: {v(center)}, size: {v(size)}),")
        lines.append("    ],")
        lines.append(f"    leaf_pane: (center: {v(LEAF_PANE[0])}, size: {v(LEAF_PANE[1])}),")
        lines.append("    doors: [")
        for at, side in self.doors:
            name = "Right" if side > 0 else "Left"
            lines.append(f"        (at: {v(at)}, width: {r4(DOOR_WIDTH)!r}, height: {r4(DOOR_HEIGHT)!r}, "
                         f"side: {name}),")
        lines.append("    ],")
        lines.append(f"    leaf: {v((DOOR_WIDTH / 2, DOOR_HEIGHT, LEAF_THICKNESS))},")
        lines.append(f"    gangway: (width: {r4(GANGWAY_WIDTH)!r}, height: {r4(GANGWAY_HEIGHT)!r}),")
        lines.append("    lamps: [")
        for at, intensity, range_, flicker in self.lamps:
            lines.append(f"        (at: {v(at)}, kind: Tube, intensity: {float(intensity)!r}, "
                         f"range: {r4(range_)!r}, flicker: {str(flicker).lower()}),")
        lines.append("    ],")
        lines.append("    couplers: [")
        for at in self.couplers:
            lines.append(f"        {v(at)},")
        lines.append("    ],")
        lines.append("    mounts: [")
        for kind, center, size in self.mounts:
            lines.append(f"        (kind: {kind}, center: {v(center)}, size: {v(size)}),")
        lines.append("    ],")
        lines.append(")")
        CAR_LAYOUT.parent.mkdir(parents=True, exist_ok=True)
        CAR_LAYOUT.write_text("\n".join(lines) + "\n")


def side_faces(side, outer, inner):
    """The materials of a side's faces: `outer` outside, `inner` inside."""
    out, in_ = ("south", "north") if side > 0 else ("north", "south")
    return {out: outer, in_: inner}


def side(c, s):
    """The side `s` (+1: right, -1: left): its panels between the doors, their windows, the
    lintels over the doors. Its glass breaks: the game draws it, from the layout."""
    z = s * (HALF_WIDTH - WALL / 2)
    edges = [-HALF_LENGTH + WALL]
    for x in DOORS:
        edges += [x - DOOR_WIDTH / 2, x + DOOR_WIDTH / 2]
    edges.append(HALF_LENGTH - WALL)
    for a, b in zip(edges[0::2], edges[1::2]):
        length, middle = b - a, (a + b) / 2
        c.block(BODY, (middle, (FLOOR + SILL) / 2, z), (length, SILL - FLOOR, WALL),
                mats=side_faces(s, BODY, INSIDE))
        c.block(BAND, (middle, (WINDOW_TOP + CANT) / 2, z), (length, CANT - WINDOW_TOP, WALL),
                mats=side_faces(s, BAND, INSIDE))
        # The window: posts at its ends and in its middle when it is long, glass between.
        posts = [(a + 0.12, 0.24)] + ([(middle, 0.1)] if length > 3.0 else []) + [(b - 0.12, 0.24)]
        for x, width in posts:
            c.block(BAND, (x, (SILL + WINDOW_TOP) / 2, z), (width, WINDOW_TOP - SILL, WALL),
                    hide=("top", "bottom"), mats=side_faces(s, BAND, INSIDE))
        for (x0, w0), (x1, w1) in zip(posts, posts[1:]):
            low, high = x0 + w0 / 2, x1 - w1 / 2
            c.panes.append((((low + high) / 2, (SILL + WINDOW_TOP) / 2, z),
                            (high - low, WINDOW_TOP - SILL, 0.02)))
    for x in DOORS:
        top = FLOOR + DOOR_HEIGHT
        c.block(BAND, (x, (top + CANT) / 2, z), (DOOR_WIDTH, CANT - top, WALL),
                mats=side_faces(s, BAND, INSIDE))
        # The threshold, a rubber strip along the floor's edge.
        c.box("rubber", (x, FLOOR - 0.01, z), (DOOR_WIDTH, 0.02, WALL), hide=("bottom",))
        c.door(x, s)


def end(c, e):
    """The end wall at the front (+1) or the rear (-1): its gangway to the next car, its coupler,
    its marker lamps."""
    x = e * (HALF_LENGTH - WALL / 2)
    out, in_ = ("east", "west") if e > 0 else ("west", "east")
    mats = {out: BODY, in_: INSIDE}
    top = FLOOR + GANGWAY_HEIGHT
    # The wall either side of the opening, and over it.
    post = HALF_WIDTH - GANGWAY_WIDTH / 2
    for s in (-1, 1):
        c.block(BODY, (x, (FLOOR + CANT) / 2, s * (GANGWAY_WIDTH / 2 + post / 2)),
                (WALL, CANT - FLOOR, post), mats=mats)
    c.block(BODY, (x, (top + CANT) / 2, 0.0), (WALL, CANT - top, GANGWAY_WIDTH), mats=mats)
    # The gangway out to the coupler's face: a floor plate, and bellows on its sides and over it.
    reach, middle = COUPLER - HALF_LENGTH, e * (HALF_LENGTH + COUPLER) / 2
    c.block("metal_grey", (middle, FLOOR - 0.05, 0.0), (reach, 0.1, GANGWAY_WIDTH + 2 * WALL))
    for s in (-1, 1):
        c.block("rubber", (middle, (FLOOR + top) / 2, s * (GANGWAY_WIDTH + WALL) / 2),
                (reach, GANGWAY_HEIGHT, WALL))
    c.block("rubber", (middle, top + WALL / 2, 0.0), (reach, WALL, GANGWAY_WIDTH + 2 * WALL))
    # The end of the underframe and the marker lamps either side, red behind, white in front.
    c.box("metal_red", (e * (HALF_LENGTH + 0.015), FLOOR - 0.2, 0.0), (0.03, 0.4, 2 * HALF_WIDTH - 0.1))
    for z in (-1.1, 1.1):
        c.box("red_light" if e < 0 else "bulb", (e * (HALF_LENGTH + 0.005), FLOOR + 0.3, z),
              (0.02, 0.14, 0.14))
    with c.f.at(*true((e * COUPLER, 0.0, 0.0)), yaw=0.0 if e > 0 else math.pi):
        sculpted(c.f, "train_coupler", {
            "shank": "metal_dark", "head": "metal_dark", "pin": "metal_grey", "hose": "rubber",
            "beam": "metal_red",
        })
    # What a body walking into the coupler meets.
    c.solid((e * (COUPLER - 0.25), 0.8, 0.0), (0.5, 0.3, 0.45))
    c.couplers.append((e * COUPLER, 0.8, 0.0))


def car():
    """A car of the 1970s' metro, stripped bare: its seats and fittings gone, its lamps and rails
    left, the places where an engine and what a crew brings back go marked on its floor."""
    c = Car("train_car")
    inner = HALF_WIDTH - WALL
    length = 2 * (HALF_LENGTH - WALL)

    # The floor and the underframe: one collider, from the floor's top down to where nobody
    # crawls under it.
    c.solid((0.0, (UNDER + FLOOR) / 2, 0.0), (2 * HALF_LENGTH, FLOOR - UNDER, 2 * HALF_WIDTH))
    c.box("linoleum", (0.0, FLOOR - 0.06, 0.0), (length, 0.12, 2 * inner), hide=("bottom",))
    c.box("metal_dark", (0.0, FLOOR - 0.14, 0.0), (2 * HALF_LENGTH, 0.28, 2 * HALF_WIDTH),
          hide=("top",))
    # The boxes of gear hanging between the bogies, under the sides.
    for x, w in ((-2.6, 3.4), (2.2, 2.6)):
        for s in (-1, 1):
            c.box("metal_dark", (x, 0.6, s * 1.05), (w, 0.5, 0.7), hide=("top",))
    for x in (-BOGIES, BOGIES):
        with c.f.at(*true((x, 0.0, 0.0))):
            sculpted(c.f, "train_bogie", {
                "frame": "metal_dark", "wheels": "rust", "axles": "metal_grey",
                "boxes": "metal_grey", "springs": "rust", "pivot": "metal_grey",
            })

    for s in (-1, 1):
        side(c, s)
    for e in (-1, 1):
        end(c, e)

    # The roof, arched across, and the ceiling under it: one collider.
    arc = [(HALF_WIDTH * math.sin(a) / SCALE, (CANT + (ROOF - CANT) * math.cos(a)) / SCALE)
           for a in (math.radians(d) for d in range(-90, 91, 18))]
    extrude(c.f, "metal_grey", arc, -HALF_LENGTH / SCALE, HALF_LENGTH / SCALE, sides=BAND)
    c.solid((0.0, (CEILING + ROOF - 0.25) / 2, 0.0), (2 * HALF_LENGTH, ROOF - 0.25 - CEILING,
            2 * HALF_WIDTH))
    c.box("paint_white", (0.0, CEILING + 0.025, 0.0), (length, 0.05, 2 * inner), hide=("top",))

    # The lamps down the middle of the ceiling, one of them failing.
    for i, x in enumerate((-7.0, -2.4, 2.4, 7.0)):
        c.box("metal_grey", (x, CEILING - 0.03, 0.0), (2.0, 0.06, 0.3), hide=("top",))
        c.box("tube", (x, CEILING - 0.07, 0.0), (1.8, 0.03, 0.16))
        c.lamp((x, CEILING - 0.15, 0.0), 160_000.0, 7.0, flicker=(i == 2))
    # The handrails along the ceiling, and the poles by the doors.
    for z in (-0.62, 0.62):
        c.tube("metal_grey", (-HALF_LENGTH + 0.3, 2.95, z), (HALF_LENGTH - 0.3, 2.95, z), 0.02)
    for x in DOORS:
        for dx in (-1.0, 1.0):
            for z in (-0.95, 0.95):
                c.tube("metal_grey", (x + dx, FLOOR, z), (x + dx, CEILING, z), 0.02)

    # Where parts go later, marked on the floor against the sides, clear of the lane between the
    # gangways: an engine at the rear, its batteries and what the crew brings back at the front.
    def marked(kind, x, z, w, d):
        c.mount(kind, (x, FLOOR, z), (w, 1.2, d))
        for dz in (-d / 2, d / 2):
            c.box("metal_yellow", (x, FLOOR + 0.005, z + dz), (w, 0.01, 0.06))
        for dx in (-w / 2, w / 2):
            c.box("metal_yellow", (x + dx, FLOOR + 0.005, z), (0.06, 0.01, d))
        for dx in (-w / 2 + 0.12, w / 2 - 0.12):
            for dz in (-d / 2 + 0.12, d / 2 - 0.12):
                c.box("metal_grey", (x + dx, FLOOR + 0.02, z + dz), (0.06, 0.04, 0.06), hide=("bottom",))

    marked("Engine", -8.4, 1.03, 1.4, 0.74)
    marked("Battery", 8.4, 1.03, 1.0, 0.74)
    marked("Cargo", 8.4, -1.03, 1.0, 0.74)

    # Its number, outside on both sides near the front.
    for s in (-1, 1):
        c.f.text("paint_white", "417", true((7.6, SILL - 0.45, s * (HALF_WIDTH + 0.002))),
                 0.22 / SCALE, yaw=0.0 if s > 0 else math.pi, depth=0.0)
    return c


def train_door():
    """A leaf of a car's door: painted steel, a window in its upper half, a rubber edge where it
    meets the other leaf. Around its middle, its outer face along +z. The game draws its glass."""
    f = Fixture("train_door")
    w, h, t = (c / SCALE for c in (DOOR_WIDTH / 2, DOOR_HEIGHT, LEAF_THICKNESS))
    inner = {"north": INSIDE}
    low, sill, top = -h / 2, -h / 2 + LEAF_SILL / SCALE, -h / 2 + LEAF_TOP / SCALE
    f.box(BODY, (0.0, (low + sill) / 2, 0.0), (w, sill - low, t), mats=inner)
    f.box(BAND, (0.0, (top + h / 2) / 2, 0.0), (w, h / 2 - top, t), mats=inner)
    post = LEAF_POST / SCALE
    for x in (-w / 2 + post / 2, w / 2 - post / 2):
        f.box(BAND, (x, (sill + top) / 2, 0.0), (post, top - sill, t), hide=("top", "bottom"),
              mats=inner)
    return f


FIXTURES = {
    "train_car": car,
    "train_door": train_door,
}
