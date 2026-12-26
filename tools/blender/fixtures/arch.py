"""Architecture on top of the kit: walls with openings, slabs with holes, windows, doorways, stairs
and railings. Each one draws its pieces and writes its colliders from the same rectangles.

Walls are laid along a line on the ground plane, from `a` to `b`: their local x runs along it, y
up, and their outer face looks to local +z, which is the outside when a building's walls go round
it counter-clockwise seen from above (west to east along its south side).
"""

import math

from kit import LEAVES

# Movement rules the geometry is sized for (see crates/shared/src/player.rs).
RISE = 0.17
RUN = 0.3


class Opening:
    """A hole in a wall: `x0`..`x1` along it from its start, `y0`..`y1` high. Bodies go through a
    `passable` one (a doorway, a broken window); a closed window is glass, as solid as the wall."""

    def __init__(self, x0, x1, y0, y1, passable=False):
        self.x0, self.x1, self.y0, self.y1 = x0, x1, y0, y1
        self.passable = passable


def subtract(x0, x1, y0, y1, holes):
    """The rectangle [x0, x1] x [y0, y1] without `holes` ((x0, x1, y0, y1) each), as rectangles:
    columns between the holes' edges, merged when neighbours span the same heights."""
    xs = sorted({x0, x1, *(h[0] for h in holes), *(h[1] for h in holes)})
    xs = [x for x in xs if x0 <= x <= x1]
    columns = []
    for left, right in zip(xs, xs[1:]):
        if right - left < 1e-6:
            continue
        mid = (left + right) / 2.0
        clipped = ((max(h[2], y0), min(h[3], y1)) for h in holes if h[0] < mid < h[1])
        # A hole beyond the rectangle's heights (another floor's) leaves it whole.
        cuts = sorted((low, high) for low, high in clipped if high > low)
        spans, y = [], y0
        for low, high in cuts:
            if low > y + 1e-6:
                spans.append((y, low))
            y = max(y, high)
        if y1 > y + 1e-6:
            spans.append((y, y1))
        if columns and columns[-1][2] == spans and abs(columns[-1][1] - left) < 1e-6:
            columns[-1][1] = right
        else:
            columns.append([left, right, spans])
    return [(left, right, low, high) for left, right, spans in columns for low, high in spans]


def wall_frame(a, b):
    dx, dz = b[0] - a[0], b[1] - a[1]
    return math.hypot(dx, dz), math.atan2(-dz, dx)


def wall(f, a, b, y0, y1, thickness, openings=(), outer="concrete", inner=None, reveal=None,
         ends=False, solid=True, top=False):
    """A wall from `a` to `b` (ground-plane points (x, z)), from `y0` to `y1`, with `openings`.
    `inner` and `reveal` are the materials of its inner face and of the sides of its openings;
    `ends` draws its end faces (hidden by default: corners are covered by the next wall), `top`
    its top face."""
    length, yaw = wall_frame(a, b)
    inner = inner or outer
    reveal = reveal or outer
    holes = [(o.x0, o.x1, o.y0, o.y1) for o in openings]
    with f.at(a[0], 0.0, a[1], yaw):
        for x0, x1, low, high in subtract(0.0, length, y0, y1, holes):
            hide = []
            if not ends and x0 < 1e-6:
                hide.append("west")
            if not ends and x1 > length - 1e-6:
                hide.append("east")
            if not top and high > y1 - 1e-6:
                hide.append("top")
            if low < y0 + 1e-6:
                hide.append("bottom")
            f.box(outer, ((x0 + x1) / 2.0, (low + high) / 2.0, 0.0),
                  (x1 - x0, high - low, thickness), hide=hide,
                  mats={"north": inner, "west": reveal, "east": reveal, "top": reveal,
                        "bottom": reveal})
        if solid:
            passable = [(o.x0, o.x1, o.y0, o.y1) for o in openings if o.passable]
            for x0, x1, low, high in subtract(0.0, length, y0, y1, passable):
                f.solid(((x0 + x1) / 2.0, (low + high) / 2.0, 0.0), (x1 - x0, high - low, thickness))


def slab(f, x0, x1, z0, z1, y, thickness, top="concrete", bottom=None, sides=None, holes=(),
         solid=True, hide=()):
    """A floor or a roof from `y - thickness` to `y`, over [x0, x1] x [z0, z1], without `holes`
    ((x0, x1, z0, z1) each)."""
    bottom = bottom or top
    sides = sides or bottom
    for a, b, c, d in subtract(x0, x1, z0, z1, list(holes)):
        f.box(top, ((a + b) / 2.0, y - thickness / 2.0, (c + d) / 2.0), (b - a, thickness, d - c),
              hide=hide, mats={"bottom": bottom, "north": sides, "south": sides, "west": sides,
                               "east": sides},
              solid=solid)


def window(f, a, b, opening, thickness, frame="paint_white", pane="glass", sill="concrete",
           inner_sill="paint_white", depth=None, mullions=1, transom=None, curtain=None):
    """Frames and glass in an opening of the wall from `a` to `b`. `pane` is the glass's material;
    `curtain`, if any, hangs just behind it (lit or not), for flats nobody can enter."""
    length, yaw = wall_frame(a, b)
    o = opening
    w, h = o.x1 - o.x0, o.y1 - o.y0
    cx, cy = (o.x0 + o.x1) / 2.0, (o.y0 + o.y1) / 2.0
    # The glass sits a little inside the wall's middle.
    gz = -thickness * 0.1 if depth is None else depth
    bar = 0.06
    with f.at(a[0], 0.0, a[1], yaw):
        # Outer sill, sloping a little, and the inner one.
        if sill:
            f.box(sill, (cx, o.y0 - 0.025, thickness / 2.0 + 0.04), (w + 0.12, 0.05, 0.14),
                  hide=("bottom",))
        if inner_sill:
            f.box(inner_sill, (cx, o.y0 - 0.015, -thickness / 2.0 - 0.06), (w + 0.1, 0.03, 0.2))
        # The frame round the opening, and its bars.
        for x in (o.x0 + bar / 2.0, o.x1 - bar / 2.0):
            f.box(frame, (x, cy, gz), (bar, h, 0.08))
        for y in (o.y0 + bar / 2.0, o.y1 - bar / 2.0):
            f.box(frame, (cx, y, gz), (w - 2 * bar, bar, 0.08))
        for i in range(1, mullions + 1):
            x = o.x0 + w * i / (mullions + 1)
            f.box(frame, (x, cy, gz), (bar * 0.8, h - 2 * bar, 0.07))
        if transom:
            f.box(frame, (cx, o.y0 + h * transom, gz), (w - 2 * bar, bar * 0.8, 0.07))
        # The glass, both faces.
        f.box(pane, (cx, cy, gz), (w - bar, h - bar, 0.01), hide=("top", "bottom", "west", "east"))
        if curtain:
            f.box(curtain, (cx, cy, gz - 0.12), (w - 0.02, h - 0.02, 0.02),
                  hide=("top", "bottom", "west", "east", "north"))


def doorway(f, a, b, opening, thickness, style, hinge="left", locked=False, casing="paint_white",
            threshold="concrete_dark", depth=0.0):
    """A door in an opening of the wall from `a` to `b`: its casing, and the door itself, hinged on
    the `hinge` side of the opening ("left" is the start of the wall). See `hang`."""
    length, yaw = wall_frame(a, b)
    o = opening
    w, h = o.x1 - o.x0, o.y1 - o.y0
    cx = (o.x0 + o.x1) / 2.0
    with f.at(a[0], 0.0, a[1], yaw):
        if casing:
            for x in (o.x0 - 0.04, o.x1 + 0.04):
                f.box(casing, (x, o.y0 + (h + 0.04) / 2.0, 0.0), (0.08, h + 0.04, thickness + 0.04))
            f.box(casing, (cx, o.y1 + 0.04, 0.0), (w + 0.16, 0.08, thickness + 0.04))
        if threshold:
            f.box(threshold, (cx, o.y0 + 0.01, 0.0), (w, 0.02, thickness + 0.02), hide=("bottom",))
    hang(f, a, b, o, style, hinge, locked, depth=depth, frame=casing or "metal_dark", up=0.02)


def hang(f, a, b, opening, style, hinge="left", locked=False, reverse=False, depth=0.0, frame="metal_dark",
         up=0.01):
    """Hangs a door in the middle of an opening of the wall from `a` to `b`. A leaf has its style's
    size, whatever the opening's: a frame closes what it leaves open, or it is seen through. It hangs `up`
    over the opening's foot (over the threshold a doorway has there)."""
    w = LEAVES[style][0]
    middle = (opening.x0 + opening.x1) / 2.0
    _frame(f, a, b, opening, style, w, depth, frame, up)
    with f.at(a[0], 0.0, a[1], wall_frame(a, b)[1]):
        if hinge == "left":
            f.door((middle - w / 2.0, opening.y0 + up, depth), 0.0, style, locked, reverse)
        else:
            f.door((middle + w / 2.0, opening.y0 + up, depth), math.pi, style, locked, reverse)


def gate(f, a, b, opening, locked=False, depth=0.0, frame="metal_dark", up=0.01):
    """The two leaves of a gate meeting in the middle of an opening of the wall from `a` to `b`, in
    their frame: they open to local -z."""
    w = LEAVES["Garage"][0] + 0.002
    middle = (opening.x0 + opening.x1) / 2.0
    _frame(f, a, b, opening, "Garage", 2.0 * w, depth, frame, up)
    with f.at(a[0], 0.0, a[1], wall_frame(a, b)[1]):
        f.door((middle - w, opening.y0 + up, depth), 0.0, "Garage", locked, reverse=True)
        f.door((middle + w, opening.y0 + up, depth), math.pi, "Garage", locked)


def _frame(f, a, b, o, style, width, depth, mat, up):
    """What closes an opening of the wall from `a` to `b` on either side of leaves `width` wide, and
    over them: as thin as they are, which turn in it. It reaches a little into the wall."""
    _, height, thickness = LEAVES[style]
    clear, into = 0.004, 0.01
    side = (o.x1 - o.x0 - width) / 2.0
    top = o.y0 + up + height + clear
    with f.at(a[0], 0.0, a[1], wall_frame(a, b)[1]):
        if side > 2.0 * clear:
            for x0, x1 in ((o.x0 - into, o.x0 + side - clear), (o.x1 - side + clear, o.x1 + into)):
                f.box(mat, ((x0 + x1) / 2.0, (o.y0 + o.y1) / 2.0, depth), (x1 - x0, o.y1 - o.y0, thickness))
        if o.y1 > top + clear:
            f.box(mat, ((o.x0 + o.x1) / 2.0, (top + o.y1 + into) / 2.0, depth),
                  (o.x1 - o.x0 - 2.0 * max(side - clear, 0.0), o.y1 + into - top, thickness))


def stairs(f, start, yaw, width, steps, mat="concrete", rise=RISE, run=RUN, soffit="whitewash",
           nosing=None, solid=True):
    """A flight of `steps` steps going up along local +x from `start` (the foot of its first riser,
    in the middle of its width), turned by `yaw`. Bodies walk it as a slope through its nosings,
    a slab whose underside follows it: steps shallower than a body is wide would catch it."""
    with f.at(*start, yaw=yaw):
        for i in range(steps):
            top = (i + 1) * rise
            x = (i + 0.5) * run
            # Drawn a little deeper than it is, under the next step, so the flight looks solid.
            f.box(mat, (x, top - rise * 0.75, 0.0), (run, rise * 1.5, width), hide=("bottom",))
            if nosing:
                f.box(nosing, (i * run + 0.02, top - 0.01, 0.0), (0.04, 0.02, width + 0.002))
        if solid:
            length = steps * run
            thickness = 0.3
            # Through the middle of each riser, half a step over the treads' fronts; higher on a
            # steep flight, whose top would otherwise be a step too low a body's width before its
            # landing (the landing's edge would stop it).
            lip = max(rise / 2.0, rise / run * 0.42 - 0.2)
            f.slope((length / 2.0, steps * rise / 2.0 + lip - thickness / 2.0, 0.0),
                    (length, thickness, width), 0.0, steps * rise)
        if soffit:
            # The flight's sloping underside.
            length = math.hypot(steps * run, steps * rise)
            pitch = math.atan2(steps * rise, steps * run)
            f.box(soffit, (steps * run / 2.0, steps * rise / 2.0 - 0.16, 0.0), (length, 0.08, width),
                  tilt=(0.0, pitch), hide=("top",))


def steel_stairs(f, start, yaw, width, steps, rise, run, paint="metal_blue", rail=None, wall_rail=None,
                 rail_from=3, top=None):
    """A flight of steel going up along local +x from `start`, as `stairs`: two painted stringers cut level
    with the floor and the landing, a plate a step, open between them, its nosing worn bright. A tube to hold
    on the side `rail` names (-1 or 1, along local z) stands on posts from step `rail_from` and stops bodies;
    at `wall_rail` (its local z) another runs along a wall, on brackets, up to the height `top` (a ceiling)."""
    pitch, length = rise / run, steps * run
    with f.at(*start, yaw=yaw):
        # Seen from the side: over the treads' backs, under their fronts.
        side = [(0.0, 0.0), (0.12, 0.0), (length, steps * rise - 0.12 * pitch), (length, steps * rise),
                (length - run, steps * rise), (0.0, rise)]
        n = len(side)
        for z in (-width / 2.0, width / 2.0 - 0.035):
            points = [(x, y, z) for x, y in side] + [(x, y, z + 0.035) for x, y in side]
            faces = [tuple(reversed(range(n))), tuple(range(n, 2 * n))]
            faces += [(i, (i + 1) % n, n + (i + 1) % n, n + i) for i in range(n)]
            f.mesh(paint, points, faces)
        for i in range(steps):
            tread, x = (i + 1) * rise, i * run
            f.box("metal_grey", (x + run / 2.0, tread - 0.02, 0.0), (run + 0.04, 0.04, width - 0.07))
            f.box("metal_yellow", (x - 0.01, tread - 0.012, 0.0), (0.03, 0.03, width - 0.07))
        thickness, lip = 0.3, max(rise / 2.0, pitch * 0.42 - 0.2)
        f.slope((length / 2.0, steps * rise / 2.0 + lip - thickness / 2.0, 0.0), (length, thickness, width),
                0.0, steps * rise)
        # Over the noses, from the middle of a step.
        nose = lambda step: ((step + 0.5) * run, (step + 1) * rise)
        if rail:
            z, height = rail * (width / 2.0 - 0.02), 0.95
            count = max(1, round((steps - 1 - rail_from) * run / 1.2))
            posts = [nose(rail_from + (steps - 1 - rail_from) * k / count) for k in range(count + 1)]
            for x, y in posts:
                f.tube("metal_yellow", (x, y - 0.1, z), (x, y + height, z), 0.022, sides=6)
            (x0, y0), (x1, y1) = posts[0], posts[-1]
            for up, radius in ((height, 0.028), (height * 0.5, 0.016)):
                f.tube("metal_yellow", (x0 - 0.04, y0 + up - 0.04 * pitch, z), (x1, y1 + up, z), radius, sides=6)
            for (x0, y0), (x1, y1) in zip(posts, posts[1:]):
                f.solid(((x0 + x1) / 2.0, (y0 + y1 + height) / 2.0, z), (x1 - x0, y1 - y0 + height, 0.06))
        if wall_rail:
            z, height = wall_rail, 0.85
            x0, y0 = nose(0)
            x1 = length if top is None else min(length, x0 + (top - y0 - height) / pitch)
            y1 = y0 + (x1 - x0) * pitch
            f.tube("metal_yellow", (x0, y0 + height, z), (x1, y1 + height, z), 0.026, sides=6)
            for k in range(3):
                x, y = x0 + (x1 - x0) * (0.08 + 0.42 * k), y0 + (y1 - y0) * (0.08 + 0.42 * k) + height
                f.box("metal_grey", (x, y - 0.05, z + math.copysign(0.04, z)), (0.03, 0.03, 0.09))


def railing(f, a, b, y, height=0.95, mat="metal_dark", rail="wood_dark", posts=0.9, solid=True,
            clip=False, rise=0.0, bars=True):
    """A railing from `a` to `b` (points (x, z)) standing on height `y` at `a` and `y + rise` at
    `b`: posts, a handrail, thin bars. It stops bodies (a collider, or a clip when shots should
    pass through it)."""
    length, yaw = wall_frame(a, b)
    count = max(1, int(round(length / posts)))
    with f.at(a[0], y, a[1], yaw):
        slope = math.atan2(rise, length)
        for i in range(count + 1):
            x = length * i / count
            f.box(mat, (x, height / 2.0 + rise * x / length, 0.0), (0.04, height, 0.04))
        hand = math.hypot(length, rise)
        f.box(rail, (length / 2.0, height + rise / 2.0, 0.0), (hand, 0.05, 0.07), tilt=(0.0, slope))
        if bars:
            f.box(mat, (length / 2.0, 0.12 + rise / 2.0, 0.0), (hand, 0.03, 0.025), tilt=(0.0, slope))
        size = (length, height + abs(rise), 0.06)
        center = (length / 2.0, (height + rise) / 2.0 + min(rise, 0.0) / 2.0, 0.0)
        if clip:
            f.clip(center, size)
        elif solid:
            f.solid(center, size)
