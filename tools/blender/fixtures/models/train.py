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

What players work in it moves, so each is a model of its own around its pivot: the brake's lever
(`train_brake.glb`), the horn's button (`train_button.glb`), a leaf's handle (`train_handle.glb`).

The first train, a handcar, is in handcar.py: it writes its rules through [`Car`] too.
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

HORN = -1.1  # across, where the horn goes on the front end
HEADLAMP = 1.1  # and the headlamp

BODY = "metal_blue"  # outside, below the windows
BAND = "paint_blue"  # outside, the windows' band and above
INSIDE = "paint_cream"
PANEL = "paint_green"  # inside, below the windows

TRAINS = LAYOUTS.parent / "trains"


class Car:
    """A fixture drawn in true meters, which keeps what the rules need of the car as it draws."""

    def __init__(self, name, layout="car.ron", room=None, gangway=True):
        self.f = Fixture(name)
        self.layout = TRAINS / layout
        # Half the length and the width of the room in it, and its ceiling.
        self.room = room or (HALF_LENGTH - WALL, HALF_WIDTH - WALL, CEILING)
        self.gangway = gangway
        self.solids = []
        self.doors = []
        self.lamps = []
        self.couplers = []
        self.mounts = []
        self.brakes = []
        self.buttons = []
        self.panes = []
        self.charger = None
        self.pump = None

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

    def lamp(self, at, intensity, range_, kind="Tube"):
        self.lamps.append((at, kind, intensity, range_))

    def mount(self, kind, center, size):
        """A place where a part is mounted later (`sukid_shared::train::MountKind`): the room it
        gives, standing on the floor."""
        self.mounts.append((kind, center, size))

    def save(self, layout=True):
        self.f.save(layout=False)
        self.write_layout()

    def bounds(self):
        """The box around what it draws, in true meters."""
        return [tuple(c * SCALE for c in corner) for corner in self.f.bounds()]

    def write_layout(self):
        low, high = self.bounds()
        v = lambda p: "({}, {}, {})".format(*(repr(r4(c)) for c in p))
        lines = ["// Written by tools/blender/fixtures/models/train.py: don't edit, run it again.", "("]
        lines.append(f"    min: {v(low)},")
        lines.append(f"    max: {v(high)},")
        length, width, ceiling = self.room
        lines.append(f"    inside: ({v((-length, FLOOR, -width))}, {v((length, ceiling, width))}),")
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
        opening = f"Some((width: {r4(GANGWAY_WIDTH)!r}, height: {r4(GANGWAY_HEIGHT)!r}))"
        lines.append(f"    gangway: {opening if self.gangway else None},")
        lines.append("    lamps: [")
        for at, kind, intensity, range_ in self.lamps:
            lines.append(f"        (at: {v(at)}, kind: {kind}, intensity: {float(intensity)!r}, "
                         f"range: {r4(range_)!r}),")
        lines.append("    ],")
        lines.append("    couplers: [")
        for at in self.couplers:
            lines.append(f"        {v(at)},")
        lines.append("    ],")
        lines.append("    mounts: [")
        for kind, center, size in self.mounts:
            lines.append(f"        (kind: {kind}, center: {v(center)}, size: {v(size)}),")
        lines.append("    ],")
        lines.append(f"    charger: {f'Some({v(self.charger)})' if self.charger else None},")
        lines.append(f"    pump: {f'Some({v(self.pump)})' if self.pump else None},")
        for name, controls in (("brakes", self.brakes), ("buttons", self.buttons)):
            lines.append(f"    {name}: [")
            for at in controls:
                lines.append(f"        {v(at)},")
            lines.append("    ],")
        lines.append(")")
        TRAINS.mkdir(parents=True, exist_ok=True)
        self.layout.write_text("\n".join(lines) + "\n")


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
                mats=side_faces(s, BODY, PANEL))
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
            window_frame(c, s, low, high)
        wainscot(c, s, a, b)
    for x in DOORS:
        top = FLOOR + DOOR_HEIGHT
        c.block(BAND, (x, (top + CANT) / 2, z), (DOOR_WIDTH, CANT - top, WALL),
                mats=side_faces(s, BAND, INSIDE))
        over_the_door(c, x, s)
        # The threshold, a rubber strip along the floor's edge.
        c.box("rubber", (x, FLOOR - 0.01, z), (DOOR_WIDTH, 0.02, WALL), hide=("bottom",))
        c.door(x, s)


def on_wall(c, mat, x, y, s, w, h, proud, hide=()):
    """A thin box on the inner face of the side `s`, standing `proud` of it."""
    back = "south" if s > 0 else "north"
    c.box(mat, (x, y, s * (HALF_WIDTH - WALL - proud / 2)), (w, h, proud), hide=(back, *hide))


def window_frame(c, s, low, high):
    """A wooden frame inside around a window, a steel one outside, flush for the doors' leaves to
    pass."""
    middle, wide, tall = (low + high) / 2, high - low, WINDOW_TOP - SILL
    for y in (SILL - 0.03, WINDOW_TOP + 0.03):
        on_wall(c, "wood_dark", middle, y, s, wide + 0.12, 0.06, 0.035)
    for x in (low - 0.03, high + 0.03):
        on_wall(c, "wood_dark", x, (SILL + WINDOW_TOP) / 2, s, 0.06, tall, 0.03, hide=("top", "bottom"))
    face = s * (HALF_WIDTH + 0.0015)
    for y in (SILL - 0.02, WINDOW_TOP + 0.02):
        c.box("metal_grey", (middle, y, face), (wide + 0.08, 0.04, 0.003))
    for x in (low - 0.02, high + 0.02):
        c.box("metal_grey", (x, (SILL + WINDOW_TOP) / 2, face), (0.04, tall, 0.003))


def wainscot(c, s, a, b):
    """What dresses a side between two doors, from `a` to `b`: a skirting and a brass rail inside,
    its panels' seams, its old advertisements; outside, a cream line and the drip rail."""
    middle, length = (a + b) / 2, b - a
    on_wall(c, "metal_dark", middle, FLOOR + 0.07, s, length, 0.14, 0.012)
    on_wall(c, "brass", middle, SILL - 0.12, s, length, 0.025, 0.02)
    seams = max(2, round(length / 0.95))
    for i in range(1, seams):
        on_wall(c, "metal_grey", a + length * i / seams, (FLOOR + SILL) / 2, s, 0.018, SILL - FLOOR - 0.28, 0.006)
    # The heaters under the windows, behind their slats.
    if length > 3.0:
        for x in (middle - 1.1, middle + 1.1):
            on_wall(c, "metal_dark", x, FLOOR + 0.3, s, 0.9, 0.22, 0.02)
            for k in range(4):
                on_wall(c, "metal_grey", x, FLOOR + 0.225 + 0.05 * k, s, 0.86, 0.018, 0.035)
    # The advertisements over the windows, one gone here and there.
    inks = ("metal_red", "paint_blue", "metal_yellow", "paint_brown")
    count = int(length / 0.72)
    for i in range(count):
        if (i * 7 + int(a * 10) + (3 if s > 0 else 0)) % 5 == 0:
            continue
        x = a + length * (i + 0.5) / count
        ink = inks[(i + int(a) + (1 if s > 0 else 0)) % len(inks)]
        on_wall(c, "paper", x, WINDOW_TOP + 0.18, s, 0.56, 0.2, 0.008)
        on_wall(c, ink, x - 0.12, WINDOW_TOP + 0.18, s, 0.24, 0.15, 0.011)
        on_wall(c, "metal_dark", x + 0.13, WINDOW_TOP + 0.21, s, 0.18, 0.025, 0.011)
        on_wall(c, "metal_dark", x + 0.13, WINDOW_TOP + 0.16, s, 0.14, 0.015, 0.011)
    face = s * (HALF_WIDTH + 0.0015)
    c.box("paint_cream", (middle, SILL - 0.13, face), (length, 0.07, 0.003))
    c.box("metal_red", (middle, SILL - 0.19, face), (length, 0.02, 0.003))


def over_the_door(c, x, s):
    """The line and its stops over a door, inside; a lamp that says it opens; a jamb either side."""
    y = FLOOR + DOOR_HEIGHT + 0.12
    on_wall(c, "paint_white", x, y, s, 1.24, 0.16, 0.012)
    on_wall(c, "metal_red", x, y - 0.02, s, 1.1, 0.018, 0.016)
    for k in range(7):
        on_wall(c, "metal_dark", x - 0.48 + 0.16 * k, y - 0.02, s, 0.035, 0.035, 0.02)
        on_wall(c, "metal_dark", x - 0.48 + 0.16 * k, y + 0.035, s, 0.09, 0.012, 0.014)
    on_wall(c, "red_light", x + 0.72, y, s, 0.06, 0.06, 0.03)
    for dx in (-1, 1):
        on_wall(c, "metal_grey", x + dx * (DOOR_WIDTH / 2 + 0.03), FLOOR + DOOR_HEIGHT / 2, s, 0.06, DOOR_HEIGHT,
                0.03, hide=("top", "bottom"))
    # The runner the leaves hang from, outside, and the plate worn by feet inside.
    c.box("metal_grey", (x, FLOOR + DOOR_HEIGHT + 0.08, s * (HALF_WIDTH + 0.018)), (2 * DOOR_WIDTH + 0.1, 0.07, 0.036))
    c.box("metal_grey", (x, FLOOR + 0.003, s * (HALF_WIDTH - WALL - 0.14)), (DOOR_WIDTH, 0.006, 0.28), hide=("bottom",))


def ceiling(c, length, inner):
    """What hangs under the ceiling: ducts along its edges, ribs across it, the lamps' milk glass in
    brass, the straps."""
    for s in (-1, 1):
        z = s * (inner - 0.15)
        c.box(INSIDE, (0.0, CEILING - 0.05, z), (length, 0.1, 0.3), hide=("top",))
        for x in range(-8, 9, 2):
            c.box("metal_dark", (x + 0.5, CEILING - 0.101, z), (0.7, 0.004, 0.16), hide=("top",))
            for k in range(5):
                c.box("metal_grey", (x + 0.5, CEILING - 0.105, z - 0.064 + 0.032 * k), (0.7, 0.012, 0.01))
        c.box("brass", (0.0, CEILING - 0.1, s * (inner - 0.305)), (length, 0.02, 0.012))
    for i in range(-7, 8):
        c.box("paint_white", (i * 1.24 + 0.05, CEILING - 0.012, 0.0), (0.07, 0.024, 2 * inner - 0.6), hide=("top",))


def fittings(c):
    """The poles by the doors, the rails along the ceiling and what hangs from them."""
    for z in (-0.62, 0.62):
        c.tube("metal_grey", (-HALF_LENGTH + 0.3, 2.95, z), (HALF_LENGTH - 0.3, 2.95, z), 0.018, sides=8)
        for x in range(-9, 10, 3):
            c.tube("metal_grey", (x + 0.1, 2.95, z), (x + 0.1, CEILING, z), 0.012)
        for i in range(-13, 14):
            x = i * 0.66 + 0.2
            # None by the doors, where people stand holding the poles.
            if min(abs(x - d) for d in DOORS) < 0.75:
                continue
            lean = 0.02 * ((i * 5) % 3 - 1)
            c.box("leather", (x + lean / 2, 2.84, z), (0.012, 0.24, 0.03))
            c.box("wood_dark", (x + lean, 2.71, z), (0.024, 0.024, 0.13))
    for x in DOORS:
        for dx in (-1.0, 1.0):
            for z in (-0.95, 0.95):
                c.tube("metal_grey", (x + dx, FLOOR, z), (x + dx, CEILING, z), 0.02, sides=8)
                for y in (FLOOR + 0.02, CEILING - 0.14):
                    c.tube("brass", (x + dx, y, z), (x + dx, y + 0.04, z), 0.045, sides=8)


def far_corner(c):
    """By the rear end, under the window: an extinguisher, a fuse box left open."""
    z = -HALF_WIDTH + WALL
    c.tube("metal_red", (-8.5, FLOOR + 0.2, z + 0.1), (-8.5, FLOOR + 0.65, z + 0.1), 0.07, sides=10)
    c.tube("metal_dark", (-8.5, FLOOR + 0.65, z + 0.1), (-8.5, FLOOR + 0.73, z + 0.1), 0.025)
    c.box("metal_dark", (-8.5, FLOOR + 0.45, z + 0.02), (0.05, 0.3, 0.04))
    c.box("metal_grey", (-8.15, FLOOR + 0.5, z + 0.05), (0.26, 0.34, 0.1))
    c.box("rubber", (-8.21, FLOOR + 0.52, z + 0.12), (0.06, 0.24, 0.05))
    c.box("red_light", (-8.09, FLOOR + 0.62, z + 0.102), (0.03, 0.03, 0.01))


def charger(c):
    """Where a robot charges, against the right side, between the front door and the battery: it stands on the
    plate, its back against the pad, between two arms whose contacts take it at the shoulders."""
    # Its back stands on the window's frame, as thick as that is.
    x, frame = 7.45, 0.035
    wall = HALF_WIDTH - WALL - frame
    at = lambda out, y, across=0.0: (x + across, FLOOR + y, wall - out)
    size = lambda out, y, across: (across, y, out)
    # What it stands on, edged as the mounts are.
    c.box("metal_grey", at(0.36, 0.012), size(0.72, 0.024, 0.6), hide=("bottom",))
    for across in (-0.3, 0.3):
        c.box("metal_yellow", at(0.36, 0.014, across), size(0.79, 0.028, 0.06), hide=("bottom",))
    c.box("metal_yellow", at(0.725, 0.014), size(0.06, 0.028, 0.66), hide=("bottom",))
    for across in (-0.12, 0.12):
        c.box("brass", at(0.4, 0.027, across), size(0.3, 0.008, 0.11), hide=("bottom",))
    # Its back: a steel sheet bolted across the window, what is leant on.
    c.box("metal_dark", at(0.015 - frame / 2, 0.98), size(0.03 + frame, 1.8, 0.56))
    for y in (0.14, 1.82):
        for across in (-0.24, 0.24):
            c.tube("metal_grey", at(0.028, y, across), at(0.042, y, across), 0.014)
    for y in (0.72, 0.9, 1.08, 1.26):
        c.box("leather", at(0.055, y), size(0.055, 0.16, 0.26))
    c.box("leather", at(0.06, 1.52), size(0.065, 0.17, 0.2))
    # The arms, their contacts, and the cables that feed them.
    for s in (-1, 1):
        c.box("metal_yellow", at(0.05, 1.2, s * 0.25), size(0.07, 0.16, 0.07))
        c.tube("metal_grey", at(0.06, 1.2, s * 0.25), at(0.3, 1.24, s * 0.3), 0.02, sides=8)
        c.tube("brass", at(0.3, 1.24, s * 0.31), at(0.3, 1.24, s * 0.25), 0.036, sides=10)
        c.tube("rubber", at(0.07, 1.28, s * 0.25), at(0.05, 1.62, s * 0.2), 0.014)
        c.tube("rubber", at(0.05, 1.62, s * 0.2), at(0.04, 1.8, s * 0.06), 0.014)
        c.tube("rubber", at(0.04, 1.8, s * 0.06), at(0.04, CEILING - FLOOR, s * 0.06), 0.014)
    # Its lamp, over the head, and its name.
    c.tube("brass", at(0.03, 1.72), at(0.05, 1.72), 0.045, sides=12)
    c.tube("bulb", at(0.05, 1.72), at(0.062, 1.72), 0.034, sides=12)
    c.box("metal_yellow", at(0.012 - frame / 2, 1.98), size(0.024 + frame, 0.11, 0.52))
    c.f.text("metal_dark", "ЗАРЯДКА", true(at(0.026, 1.95)), 0.075 / SCALE, yaw=math.pi, depth=0.0)
    c.charger = at(0.42, 0.0)


def driving_post(c, e):
    """A driver's post on the end wall at the front (+1) or the rear (-1), right of the gangway: the plate
    its brake's lever and its horn's button are on, and the pipe that takes the air to the horn."""
    wall = HALF_LENGTH - WALL
    at = lambda out, y, z: (e * (wall - out), FLOOR + y, z)
    size = lambda out, y, z: (out, y, z)
    words = lambda text, y, z, height: c.f.text(
        "metal_dark", text, true(at(0.014, y, z)), height / SCALE, yaw=-e * math.pi / 2, depth=0.0)
    c.box("metal_grey", at(0.006, 1.27, 1.03), size(0.012, 0.74, 0.66))
    for y in (0.93, 1.61):
        for z in (0.73, 1.33):
            c.tube("metal_dark", at(0.01, y, z), at(0.02, y, z), 0.012)
    # The brake: its box, the slot its lever comes down in, the ring of the lamp that says it is on.
    c.box("metal_red", at(0.055, 1.12, 1.2), size(0.09, 0.24, 0.16))
    c.box("metal_dark", at(0.101, 1.12, 1.2), size(0.004, 0.2, 0.05))
    c.tube("brass", at(0.012, 1.4, 1.34), at(0.03, 1.4, 1.34), 0.03, sides=10)
    words("ТОРМОЗ", 0.935, 1.2, 0.055)
    c.brakes.append(at(0.09, 1.12, 1.2))
    # The horn's button in its box, and its pipe: at the front, over the gangway to the horn.
    c.box("metal_dark", at(0.035, 1.2, 0.86), size(0.05, 0.2, 0.16))
    c.tube("brass", at(0.06, 1.2, 0.86), at(0.072, 1.2, 0.86), 0.055, sides=12)
    words("ГУДОК", 1.035, 0.86, 0.055)
    c.buttons.append(at(0.07, 1.2, 0.86))
    top = CEILING - FLOOR - (0.13 if e > 0 else 0.0)
    pipe = [at(0.03, 1.3, 0.93), at(0.03, top, 0.93)]
    if e > 0:
        pipe += [at(0.03, top, HORN), at(0.03, 0.68, HORN)]
    for a, b in zip(pipe, pipe[1:]):
        c.tube("brass", a, b, 0.012)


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
    face = e * HALF_LENGTH
    for z in (-1.1, 1.1):
        c.tube("metal_grey", (face, FLOOR + 0.3, z), (face + e * 0.05, FLOOR + 0.3, z), 0.115, sides=12)
        c.tube("red_light" if e < 0 else "bulb", (face, FLOOR + 0.3, z), (face + e * 0.056, FLOOR + 0.3, z), 0.09,
               sides=12)
        # A window blind either side of the gangway, its frame, and the line of the livery.
        c.box("metal_grey", (face + e * 0.004, (SILL + WINDOW_TOP) / 2, z), (0.008, 0.98, 0.56))
        c.box("soot", (face + e * 0.007, (SILL + WINDOW_TOP) / 2, z), (0.008, 0.9, 0.48))
        c.box("paint_cream", (face + e * 0.004, SILL - 0.13, z), (0.008, 0.07, 0.76))
        c.box("metal_red", (face + e * 0.004, SILL - 0.19, z), (0.008, 0.02, 0.76))
    # Where it goes, over the gangway: the end of the line.
    c.box("metal_dark", (face + e * 0.012, 3.31, 0.0), (0.024, 0.24, 1.0))
    c.f.text("sodium", "ДЕПО", true((face + e * 0.026, 3.25, 0.0)), 0.17 / SCALE, yaw=e * math.pi / 2, depth=0.0)
    with c.f.at(*true((e * COUPLER, 0.0, 0.0)), yaw=0.0 if e > 0 else math.pi):
        sculpted(c.f, "train_coupler", {
            "shank": "metal_dark", "head": "metal_dark", "pin": "metal_grey", "hose": "rubber",
            "beam": "metal_red",
        })
    # What a body walking into the coupler meets.
    c.solid((e * (COUPLER - 0.25), 0.8, 0.0), (0.5, 0.3, 0.45))
    c.couplers.append((e * COUPLER, 0.8, 0.0))
    driving_post(c, e)
    if e > 0:
        # The brackets a horn and a headlamp are set on, over the marker lamps, as deep as the coupler leaves
        # room for.
        top = FLOOR + 0.5
        for across in (HORN, HEADLAMP):
            c.block("metal_grey", (HALF_LENGTH + 0.18, top - 0.015, across), (0.36, 0.03, 0.46))
            for z in (across - 0.19, across + 0.19):
                c.tube("metal_grey", (HALF_LENGTH, top - 0.2, z), (HALF_LENGTH + 0.3, top - 0.03, z), 0.014)
        c.mount("Headlamp", (HALF_LENGTH + 0.2, top, HEADLAMP), (0.6, 0.75, 0.7))
        c.tube("brass", (HALF_LENGTH, top + 0.08, HORN), (HALF_LENGTH + 0.02, top + 0.08, HORN), 0.025, sides=8)
        c.mount("Horn", (HALF_LENGTH + 0.19, top, HORN), (0.7, 0.7, 0.8))


def car():
    """A car of the 1970s' metro, its seats gone, the rest as the last passengers left it: its lamps
    in brass, its rails and their straps, its advertisements, the places where an engine and what a crew
    brings back go marked on its floor."""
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
    ceiling(c, length, inner)

    # The lamps down the middle of the ceiling, none failing: they falter as the batteries drain.
    for x in (-7.0, -2.4, 2.4, 7.0):
        for dx in (-0.55, 0.55):
            c.tube("brass", (x + dx, CEILING - 0.05, 0.0), (x + dx, CEILING, 0.0), 0.2, sides=14)
            foot = true((x + dx, CEILING - 0.13, 0.0))
            c.f.cylinder("bulb", foot, 0.1 / SCALE, 0.08 / SCALE, sides=14, top_radius=0.17 / SCALE)
        c.lamp((x, CEILING - 0.15, 0.0), 160_000.0, 7.0)
    fittings(c)
    far_corner(c)
    charger(c)
    # The floor's sheets, joined by strips of steel.
    for x in (-7.6, -4.4, -1.6, 1.6, 4.4, 7.6):
        c.box("metal_dark", (x, FLOOR + 0.002, 0.0), (0.03, 0.004, 2 * inner - 0.02), hide=("bottom",))

    # Where parts go later, marked on the floor against the sides, clear of the lane between the
    # gangways: an engine at the rear, its battery and what the crew brings back at the front.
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
    # Rubber where the leaves meet, a rail to lean on, and the order not to.
    face = -t / 2 - 0.002
    for x in (-w / 2 + 0.012, w / 2 - 0.012):
        f.box("rubber", (x, 0.0, 0.0), (0.024, h, t + 0.004))
    f.box("metal_dark", (0.0, low + 0.09, face), (w - 0.05, 0.14, 0.004))
    f.box("brass", (0.0, sill - 0.05, face), (w - 0.05, 0.02, 0.004))
    f.box("paint_cream", (0.0, sill - 0.13, t / 2 + 0.002), (w - 0.05, 0.06, 0.004))
    f.text("metal_red", "НЕ ПРИСЛОНЯТЬСЯ", (0.0, top + 0.06, face - 0.003), 0.044, yaw=math.pi, depth=0.0)
    return f


def train_brake():
    """The lever of the brake, from its pivot up as it stands released, coming down along -x."""
    f = Fixture("train_brake")
    m = lambda *p: true(p)
    f.tube("metal_dark", m(0.0, 0.0, -0.024), m(0.0, 0.0, 0.024), 0.03 / SCALE, sides=10)
    f.tube("metal_grey", m(0.0, 0.0, 0.0), m(-0.03, 0.12, 0.0), 0.014 / SCALE, sides=8)
    f.tube("metal_grey", m(-0.03, 0.12, 0.0), m(-0.03, 0.3, 0.0), 0.014 / SCALE, sides=8)
    f.tube("metal_dark", m(-0.03, 0.285, 0.0), m(-0.03, 0.305, 0.0), 0.022 / SCALE, sides=10)
    f.tube("metal_red", m(-0.03, 0.3, 0.0), m(-0.03, 0.43, 0.0), 0.021 / SCALE, sides=10)
    f.tube("metal_red", m(-0.03, 0.43, 0.0), m(-0.03, 0.445, 0.0), 0.014 / SCALE, sides=10)
    return f


def train_button():
    """The button of the horn, pushed in along +x: a dome as wide as a palm."""
    f = Fixture("train_button")
    m = lambda *p: true(p)
    f.tube("metal_grey", m(0.02, 0.0, 0.0), m(-0.012, 0.0, 0.0), 0.022 / SCALE, sides=10)
    for a, b, radius in ((-0.01, -0.024, 0.046), (-0.024, -0.031, 0.038), (-0.031, -0.035, 0.024)):
        f.tube("metal_green", m(a, 0.0, 0.0), m(b, 0.0, 0.0), radius / SCALE, sides=12)
    return f


def train_handle():
    """The handle on both faces of a leaf of a car's doors, around its spindle: a lever lying towards -x."""
    f = Fixture("train_handle")
    m = lambda *p: true(p)
    for side in (1.0, -1.0):
        z = lambda out: side * (LEAF_THICKNESS / 2 + out)
        f.tube("metal_dark", m(0.0, 0.0, z(0.0)), m(0.0, 0.0, z(0.006)), 0.034 / SCALE, sides=12)
        f.tube("brass", m(0.0, 0.0, z(0.006)), m(0.0, 0.0, z(0.024)), 0.015 / SCALE, sides=8)
        f.tube("brass", m(0.01, 0.0, z(0.024)), m(-0.12, 0.0, z(0.024)), 0.0105 / SCALE, sides=8)
        f.tube("brass", m(-0.115, 0.0, z(0.024)), m(-0.13, -0.022, z(0.024)), 0.0105 / SCALE, sides=8)
    return f


FIXTURES = {
    "train_car": car,
    "train_door": train_door,
    "train_brake": train_brake,
    "train_button": train_button,
    "train_handle": train_handle,
}
