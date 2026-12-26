"""The panel block: a four-storey khrushchyovka of 1962, two entrances on the courtyard (north,
-z), balconies on the road (south, +z). Entrance 1 is open: its stairwell climbs to the roof, and
three of its flats can be entered (a grandmother's, one being redone, a hunter's room); entrance 2
is locked. The other flats show their curtains, lit or not.

Origin: the middle of the building, on the ground. 36 x 11 m, the roof at 13.2 m."""

import math
import random

from arch import Opening, doorway, hang, railing, slab, stairs, wall, window
from kit import Fixture
from models import furniture as fur

HALF_X, HALF_Z = 18.0, 5.5
T = 0.35  # outer walls
VEST = 0.15  # the vestibule's floor
LEVELS = [1.2, 4.2, 7.2, 10.2]
MIDS = [2.7, 5.7, 8.7, 11.7]
ROOF = 13.2
PARAPET = 13.75
SLAB = 0.2
# Stairwell 1, inside its walls.
SX0, SX1 = -10.3, -7.7
LANDING = (-1.4, 0.1)  # floor landings, z
MID_Z = (-5.15, -3.92)  # mid landings, z
RUN = 0.28
RISERS = 9

NORTH = ((HALF_X, -HALF_Z + T / 2), (-HALF_X, -HALF_Z + T / 2))
SOUTH = ((-HALF_X, HALF_Z - T / 2), (HALF_X, HALF_Z - T / 2))
# Windows: centers along x and widths, the same on every floor.
NORTH_WINDOWS = [(-15.8, 1.5), (-12.6, 1.2), (-5.4, 1.5), (-2.2, 1.2), (2.2, 1.2), (5.4, 1.5),
                 (12.6, 1.2), (15.8, 1.5)]
SOUTH_WINDOWS = [(-11.5, 1.2), (-2.4, 1.2), (2.4, 1.2), (11.5, 1.2)]
# Balconies: a door beside a window, at these x on every floor.
BALCONIES = [-15.5, -9.0, -5.6, 5.6, 9.0, 15.5]
# The flats that can be entered: (floor index, side) -> what they are.
OPEN = {(0, "west"): "grandmother", (2, "east"): "renovation", (3, "middle"): "hunter"}


def north_u(x):
    return HALF_X - x


def south_u(x):
    return x + HALF_X


def flat_of(x, z):
    """Which flat of entrance 1 a point of a floor is in, if any."""
    if -17.65 < x < -10.5:
        return "west"
    if -7.5 < x < -0.15:
        return "east"
    if SX0 < x < SX1 and z > 0.3:
        return "middle"
    return None


def curtain(rng):
    return rng.choice(["curtain_lit", "curtain_lit", "curtain_lit_green", "curtain_lit_red",
                       "curtain_dark", "curtain_dark", "curtain_dark"])


def facades(f, rng):
    """The outer walls with their windows and doors, and what is on them."""
    north, south = [], []
    windows_north, windows_south = [], []
    closed_doors = []
    for level_index, level in enumerate(LEVELS):
        for x, w in NORTH_WINDOWS:
            u = north_u(x)
            o = Opening(u - w / 2, u + w / 2, level + 0.85, level + 2.35)
            north.append(o)
            windows_north.append((o, level_index, x, -4.0))
        for x, w in SOUTH_WINDOWS:
            u = south_u(x)
            o = Opening(u - w / 2, u + w / 2, level + 0.85, level + 2.35)
            south.append(o)
            windows_south.append((o, level_index, x, 4.0))
        for x in BALCONIES:
            u = south_u(x)
            enterable = OPEN.get((level_index, flat_of(x, 4.0))) is not None
            door = Opening(u - 1.0, u - 0.2, level + 0.02, level + 2.2, passable=enterable)
            pane = Opening(u - 0.2, u + 1.0, level + 0.85, level + 2.35)
            south += [door, pane]
            windows_south.append((pane, level_index, x + 0.4, 4.0))
            if not enterable:
                closed_doors.append((door, rng))
    # Stairwells: the entrance doors, and a window at each mid landing.
    for x in (-9.0, 9.0):
        u = north_u(x)
        north.append(Opening(u - 0.55, u + 0.55, VEST, VEST + 2.2, passable=True))
        for mid in MIDS:
            top = min(mid + 1.9, ROOF - 0.55)
            north.append(Opening(u - 0.6, u + 0.6, mid + 0.7, top))
    wall(f, *NORTH, -0.4, PARAPET, T, north, outer="concrete", inner="whitewash", top=True, ends=True)
    wall(f, *SOUTH, -0.4, PARAPET, T, south, outer="concrete", inner="whitewash", top=True, ends=True)
    for a, b in (((-HALF_X + T / 2, -HALF_Z + T), (-HALF_X + T / 2, HALF_Z - T)),
                 ((HALF_X - T / 2, HALF_Z - T), (HALF_X - T / 2, -HALF_Z + T))):
        wall(f, a, b, -0.4, PARAPET, T, outer="concrete", inner="whitewash", top=True)
    # Glass and frames: clear where a flat can be entered, curtains elsewhere.
    for o, level_index, x, z in windows_north + windows_south:
        enterable = OPEN.get((level_index, flat_of(x, z))) is not None
        a, b = NORTH if z < 0 else SOUTH
        window(f, a, b, o, T, pane="glass_clear", curtain=None if enterable else curtain(rng),
               transom=0.72 if o.x1 - o.x0 > 1.3 else None)
    # The balcony doors of the flats nobody enters: shut, glazed above, a curtain behind.
    for door, _ in closed_doors:
        u0, u1 = door.x0, door.x1
        x = (u0 + u1) / 2 - HALF_X
        with f.at(x, 0, HALF_Z - T / 2):
            f.box("paint_white", (0, (door.y0 + door.y1) / 2, -0.03), (u1 - u0, door.y1 - door.y0, 0.06))
            f.box("glass", (0, door.y0 + 1.55, 0.005), (u1 - u0 - 0.16, 1.0, 0.01),
                  hide=("top", "bottom", "west", "east"))
    for x in (-9.0, 9.0):
        u = north_u(x)
        for mid in MIDS:
            top = min(mid + 1.9, ROOF - 0.55)
            o = Opening(u - 0.6, u + 0.6, mid + 0.7, top)
            # Stairwell windows: lit by the landing behind, or dark in entrance 2.
            window(f, *NORTH, o, T, pane="glass_clear", curtain=None if x < 0 else "curtain_dark",
                   mullions=1, sill="concrete_dark")


def details(f, rng):
    """Seams of the panels, the plinth, the gas pipe, the entrances, the signs."""
    # Plinth: a dark band round the foot, a little proud of the walls, with basement vents.
    for z, w in ((-HALF_Z - 0.03, 2 * HALF_X + 0.12), (HALF_Z + 0.03, 2 * HALF_X + 0.12)):
        f.box("concrete_dark", (0, 0.3, z), (w, 1.4, 0.08), hide=("bottom",))
    for x in (-HALF_X - 0.03, HALF_X + 0.03):
        f.box("concrete_dark", (x, 0.3, 0), (0.08, 1.4, 2 * HALF_Z), hide=("bottom",))
    for i in range(10):
        x = -16.0 + i * 3.6
        for z in (-HALF_Z - 0.075, HALF_Z + 0.075):
            f.box("soot", (x, 0.45, z), (0.4, 0.22, 0.02))
    # Seams between the panels, broken where a window or a door is.
    holes = {-1: [], 1: []}
    for level in LEVELS:
        for x, w in NORTH_WINDOWS:
            holes[-1].append((x - w / 2, x + w / 2, level + 0.85, level + 2.35))
        for x, w in SOUTH_WINDOWS:
            holes[1].append((x - w / 2, x + w / 2, level + 0.85, level + 2.35))
        for x in BALCONIES:
            holes[1].append((x - 1.0, x + 1.0, level, level + 2.35))
    for x in (-9.0, 9.0):
        holes[-1].append((x - 0.6, x + 0.6, VEST, ROOF))
    for side, z in ((-1, -HALF_Z - 0.008), (1, HALF_Z + 0.008)):
        for i in range(1, 12):
            x = -HALF_X + i * 3.0
            cuts = sorted((h[2], h[3]) for h in holes[side] if h[0] - 0.05 < x < h[1] + 0.05)
            y = 0.9
            for low, high in cuts + [(ROOF - 0.05, ROOF)]:
                if low > y + 0.05:
                    f.box("concrete_dark", (x, (y + low) / 2, z), (0.05, low - y, 0.016))
                y = max(y, high)
        for level in LEVELS[1:]:
            seam_y = level - 0.1
            cuts = sorted((h[0], h[1]) for h in holes[side] if h[2] - 0.05 < seam_y < h[3] + 0.05)
            x = -HALF_X
            for low, high in cuts + [(HALF_X, HALF_X)]:
                if low > x + 0.05:
                    f.box("concrete_dark", ((x + low) / 2, seam_y, z), (low - x, 0.05, 0.016))
                x = max(x, high)
    # The yellow gas pipe along the courtyard facade, its brackets and its risers into kitchens.
    f.tube("metal_yellow", (-HALF_X + 0.3, 2.45, -HALF_Z - 0.12), (HALF_X - 0.3, 2.45, -HALF_Z - 0.12),
           0.04, sides=6)
    for x in (-12.6, -2.2, 2.2, 12.6):
        riser = x + 0.95 if x < 0 else x - 0.95
        f.tube("metal_yellow", (riser, 2.45, -HALF_Z - 0.12), (riser, 11.4, -HALF_Z - 0.12), 0.025,
               sides=6)
    for i in range(13):
        f.box("metal_dark", (-HALF_X + 1.0 + i * 2.85, 2.45, -HALF_Z - 0.06), (0.04, 0.1, 0.12))
    # Entrances: a step, a canopy on two brackets, a lamp, the sign, a bench.
    for number, x in ((1, -9.0), (2, 9.0)):
        f.block("concrete", (x, 0.07, -HALF_Z - 0.5), (2.2, 0.15, 1.0))
        f.block("concrete", (x, 2.62, -HALF_Z - 0.62), (2.3, 0.14, 1.25))
        f.box("snow", (x, 2.72, -HALF_Z - 0.62), (2.24, 0.06, 1.2), hide=("bottom",))
        for side in (-1, 1):
            f.box("metal_dark", (x + side * 1.0, 2.35, -HALF_Z - 0.55), (0.06, 0.4, 1.1), tilt=(0.6, 0))
        f.box("metal_grey", (x, 2.45, -HALF_Z - 0.06), (0.2, 0.12, 0.1))
        f.box("bulb", (x, 2.38, -HALF_Z - 0.1), (0.1, 0.06, 0.06))
        f.lamp((x, 2.3, -HALF_Z - 0.6), "Bulb", 140_000.0, 7.0)
        f.box("metal_blue", (x + 0.95, 1.9, -HALF_Z - 0.01), (0.5, 0.3, 0.02))
        f.text("paint_white", f"{number}", (x + 0.95, 1.82, -HALF_Z - 0.02), 0.16, yaw=math.pi, depth=0.01)
        first, last = (1, 12) if number == 1 else (13, 24)
        f.text("paint_white", f"{first}-{last}", (x + 0.95, 1.95, -HALF_Z - 0.02), 0.08, yaw=math.pi,
               depth=0.01)
        bench_x = x - 2.1
        with f.at(bench_x, 0, -HALF_Z - 1.6, math.pi):
            for side in (-0.7, 0.7):
                f.block("concrete_dark", (side, 0.22, 0), (0.12, 0.44, 0.4))
            for k in range(3):
                f.box("paint_green", (0, 0.46, -0.12 + k * 0.12), (1.8, 0.04, 0.1))
            for k in range(2):
                f.box("paint_green", (0, 0.7 + k * 0.14, -0.26), (1.8, 0.1, 0.03))
            f.solid((0, 0.24, 0), (1.8, 0.48, 0.45))
            f.box("snow", (0, 0.5, 0.05), (1.7, 0.03, 0.3), hide=("bottom",))
    # The street's name and the building's number at the corners.
    for x, z, yaw in ((-HALF_X + 0.8, HALF_Z + 0.02, 0.0), (HALF_X - 0.8, -HALF_Z - 0.02, math.pi)):
        f.box("metal_blue", (x, 3.0, z), (1.2, 0.45, 0.02))
        f.text("paint_white", "УЛ. ШАХТЁРОВ 7", (x, 2.92, z + (0.012 if z > 0 else -0.012)), 0.11,
               yaw=yaw, depth=0.005)


def balconies(f, rng):
    """Balconies on the road side: a slab, a railing of painted sheet, and what people keep there."""
    for level_index, level in enumerate(LEVELS):
        for x in BALCONIES:
            kind = flat_of(x, 4.0)
            enterable = OPEN.get((level_index, kind)) is not None
            style = "open" if enterable else rng.choice(["open", "glazed", "glazed", "laundry", "junk"])
            z0 = HALF_Z
            with f.at(x, level, z0 + 0.6):
                f.block("concrete", (0, -0.08, 0), (2.4, 0.16, 1.2))
                f.box("snow", (0, 0.02, 0.05), (2.3, 0.04, 1.05), hide=("bottom",))
                sheet = rng.choice(["metal_green", "metal_blue", "corrugated", "paint_cream"])
                f.block(sheet, (0, 0.5, 0.57), (2.4, 0.84, 0.04))
                for side in (-1, 1):
                    f.block(sheet, (side * 1.18, 0.5, 0.0), (0.04, 0.84, 1.18))
                f.box("metal_dark", (0, 0.94, 0.57), (2.44, 0.05, 0.06))
                if style == "glazed":
                    # Wooden frames closing it to the roof of the balcony above.
                    f.box("paint_white", (0, 1.5, 0.57), (2.4, 0.06, 0.08))
                    for i in range(5):
                        f.box("paint_white", (-1.15 + i * 0.575, 1.95, 0.57), (0.06, 1.95, 0.08))
                    f.box("paint_white", (0, 2.9, 0.57), (2.4, 0.08, 0.08))
                    pane = "glass" if rng.random() < 0.5 else "curtain_dark"
                    f.box(pane, (0, 1.95, 0.57), (2.3, 1.8, 0.01), hide=("top", "bottom", "west", "east"))
                    f.solid((0, 1.95, 0.57), (2.4, 1.9, 0.08))
                elif style == "laundry":
                    for side in (-1, 1):
                        f.box("metal_dark", (side * 1.1, 1.6, 0.0), (0.03, 1.4, 0.03))
                    for k in range(3):
                        f.box("metal_grey", (0, 2.25, -0.3 + k * 0.3), (2.2, 0.01, 0.01))
                        cloth = rng.choice(["paint_white", "fabric", "fabric_green", "paint_blue"])
                        f.box(cloth, (rng.uniform(-0.6, 0.6), 1.95, -0.3 + k * 0.3), (0.5, 0.6, 0.02))
                elif style == "junk":
                    fur.crate_stack(f, -0.7, -0.2, count=2)
                    f.box("planks", (0.9, 1.0, 0.3), (0.12, 2.0, 0.05), tilt=(0.0, 0.1))  # skis
                    f.box("metal_red", (0.75, 0.9, 0.3), (0.08, 1.8, 0.04), tilt=(0.0, 0.15))
                    fur.jars(f, 0.2, 0.0, -0.3, count=3)
                if level_index < 3 and style != "glazed":
                    # The balcony above is this one's roof: an icicle or two hang from it.
                    for k in range(rng.randint(0, 3)):
                        f.box("ice", (rng.uniform(-1.0, 1.0), 2.78, 0.55), (0.03, 0.3, 0.03))


def stairwell(f):
    """Entrance 1: vestibule, flights, landings, two-tone walls, lamps, the closet under the
    stairs, and the roof exit."""
    # Side walls between the stairwell and its flats, and the wall of the middle flats.
    bands = [(0.0, LEVELS[0])]
    for level in LEVELS:
        bands += [(level, level + 1.5), (level + 1.5, level + 3.0)]
    for low, high in bands:
        inner = "paint_green" if (low in LEVELS or low == 0.0) else "whitewash"
        level_index = next((i for i, level in enumerate(LEVELS) if level <= low < level + 3.0), None)

        def outer_of(kind):
            if level_index is not None and OPEN.get((level_index, kind)):
                return {"grandmother": "wallpaper_a", "renovation": "concrete", "hunter": "wallpaper_b"}[
                    OPEN[(level_index, kind)]]
            return "whitewash"

        doors_w = [Opening(-1.2 + 5.15, -0.27 + 5.15, level + 0.02, level + 2.15, True) for level in LEVELS]
        doors_e = [Opening(0.3 + 0.27, 0.3 + 1.2, level + 0.02, level + 2.15, True) for level in LEVELS]
        doors_s = [Opening(1.05, 1.98, level + 0.02, level + 2.15, True) for level in LEVELS]
        wall(f, (-10.4, -5.15), (-10.4, 0.3), low, high, 0.2, doors_w, outer=outer_of("west"),
             inner=inner, reveal="whitewash")
        wall(f, (-7.6, 0.3), (-7.6, -5.15), low, high, 0.2, doors_e, outer=outer_of("east"),
             inner=inner, reveal="whitewash")
        if high > LEVELS[0]:
            wall(f, (-10.5, 0.2), (-7.5, 0.2), max(low, LEVELS[0]), high, 0.2, doors_s,
                 outer=outer_of("middle"), inner=inner, reveal="whitewash")
        # The middle flats' side walls, beyond the stairwell.
        middle = outer_of("middle")
        wall(f, (-10.4, 0.3), (-10.4, HALF_Z - T), low, high, 0.2, outer=outer_of("west"),
             inner=middle if middle != "whitewash" else "whitewash")
        wall(f, (-7.6, HALF_Z - T), (-7.6, 0.3), low, high, 0.2, outer=outer_of("east"),
             inner=middle if middle != "whitewash" else "whitewash")
    # Doors of the flats: the open ones aren't locked.
    for level_index, level in enumerate(LEVELS):
        for side, a, b, o, hinge in (
            ("west", (-10.4, -5.15), (-10.4, 0.3), Opening(3.95, 4.88, level + 0.02, level + 2.15), "right"),
            ("east", (-7.6, 0.3), (-7.6, -5.15), Opening(0.57, 1.5, level + 0.02, level + 2.15), "left"),
            ("middle", (-10.5, 0.2), (-7.5, 0.2), Opening(1.05, 1.98, level + 0.02, level + 2.15), "left"),
        ):
            locked = OPEN.get((level_index, side)) is None
            doorway(f, a, b, o, 0.2, "Flat", hinge=hinge, locked=locked, casing="wood_dark")
    # The flats' numbers on brass plates above their doors.
    for level_index, level in enumerate(LEVELS):
        for side, at, yaw in (("west", (-10.295, -0.735), math.pi / 2), ("east", (-7.705, -0.735), -math.pi / 2),
                              ("middle", (-8.985, 0.095), math.pi)):
            number = level_index * 3 + {"west": 1, "middle": 2, "east": 3}[side]
            with f.at(at[0], level + 2.32, at[1], yaw):
                f.box("brass", (0, 0, 0), (0.16, 0.1, 0.01))
                f.text("metal_dark", str(number), (0, -0.03, 0.005), 0.07, depth=0.004)
    # Floors: landings, mid landings, the vestibule; the roof exit's floor.
    for level in LEVELS:
        slab(f, SX0, SX1, *LANDING, level, SLAB, top="tile_floor", bottom="whitewash")
    slab(f, SX0, SX1, LANDING[0], 0.3, ROOF, SLAB, top="concrete_dark", bottom="whitewash")
    for mid in MIDS:
        slab(f, SX0, SX1, *MID_Z, mid, SLAB, top="tile_floor", bottom="whitewash")
    slab(f, SX0, SX1, MID_Z[0], MID_Z[1], VEST, 0.3, top="tile_floor")
    # Flights: up north on the west half, up south on the east half.
    for i, (level, mid) in enumerate(zip(LEVELS, MIDS)):
        stairs(f, (-9.7, level, LANDING[0]), math.pi / 2, 1.2, RISERS, mat="concrete",
               rise=1.5 / RISERS, run=RUN, nosing="metal_dark")
        top = LEVELS[i + 1] if i + 1 < len(LEVELS) else ROOF
        stairs(f, (-8.3, mid, MID_Z[1]), -math.pi / 2, 1.2, RISERS, mat="concrete",
               rise=(top - mid) / RISERS, run=RUN, nosing="metal_dark")
    # From the vestibule up to the first landing.
    stairs(f, (-8.3, VEST, MID_Z[1]), -math.pi / 2, 1.2, 6, mat="concrete", rise=(LEVELS[0] - VEST) / 6,
           run=(LANDING[0] - MID_Z[1]) / 6, soffit=None)
    # The well between the flights: railings, and a wall for bodies.
    f.clip((-9.0, (VEST + ROOF) / 2 + 0.6, (MID_Z[1] + LANDING[0]) / 2), (0.2, ROOF - VEST + 1.2,
                                                                         LANDING[0] - MID_Z[1]))
    for i, (level, mid) in enumerate(zip(LEVELS, MIDS)):
        top = LEVELS[i + 1] if i + 1 < len(LEVELS) else ROOF
        railing(f, (-9.08, LANDING[0]), (-9.08, MID_Z[1]), level, height=0.9, rise=mid - level, solid=False,
                posts=0.56)
        railing(f, (-8.92, MID_Z[1]), (-8.92, LANDING[0]), mid, height=0.9, rise=top - mid, solid=False,
                posts=0.56)
    # Under the first landing it's solid; under the first flight, a locked closet.
    f.block("concrete_dark", (-9.0, 0.5, (LANDING[0] + LANDING[1]) / 2), (2.6, 0.9, 1.5))
    f.solid((-9.7, 0.7, (MID_Z[1] + LANDING[0]) / 2), (1.2, 1.1, LANDING[0] - MID_Z[1]))
    closet = Opening(0.08, 1.18, VEST + 0.01, VEST + 1.985, True)
    wall(f, (SX0, MID_Z[1]), (-9.1, MID_Z[1]), VEST, MIDS[0] - SLAB, 0.1, [closet], outer="paint_green",
         inner="planks_grey")
    hang(f, (SX0, MID_Z[1]), (-9.1, MID_Z[1]), closet, "Plank", locked=True, frame="wood_dark")
    # Mailboxes, radiators, the electricity cabinets, lamps.
    with f.at(SX0 + 0.06, 0, -4.6, math.pi / 2):
        for row in range(3):
            for column in range(4):
                f.box("metal_green", (-0.45 + column * 0.3, 1.1 + row * 0.22, 0), (0.28, 0.2, 0.12))
    for mid in MIDS[:3]:
        fur.radiator(f, -9.0, mid + 0.05, MID_Z[0] + 0.12, math.pi, w=1.0)
    for level in LEVELS:
        f.box("metal_grey", (SX1 - 0.08, level + 1.7, -1.0), (0.1, 0.7, 0.5))
        fur.bare_bulb(f, -9.0, level + 2.55, -0.6, intensity=120_000.0, range_=6.0)
    fur.bare_bulb(f, -9.0, MIDS[0] - SLAB - 0.15, -4.5, intensity=110_000.0, range_=5.0)
    for mid in MIDS[1:]:
        fur.bare_bulb(f, -9.0, mid + 2.5, -4.6, intensity=80_000.0, range_=5.0)
    # Graffiti of the times: a heart and a name scratched in the paint.
    f.text("soot", "ВИТЯ + ЛЕНА", (SX1 - 0.11, LEVELS[1] + 1.2, -2.6), 0.14, yaw=-math.pi / 2, depth=0.004)
    # The roof exit: a housing over the stairwell, its door onto the roof.
    with f.at(0, 0, 0):
        rx0, rx1, rz0, rz1 = -10.6, -7.4, -5.15, 0.45
        h0, h1 = ROOF, ROOF + 2.6
        wall(f, (rx0, rz0), (rx0, rz1), h0 - 0.3, h1, 0.2, outer="concrete", inner="whitewash", ends=True)
        wall(f, (rx1, rz1), (rx1, rz0), h0 - 0.3, h1, 0.2, [Opening(0.55, 1.48, h0 + 0.02, h0 + 1.98, True)],
             outer="concrete", inner="whitewash", ends=True)
        wall(f, (rx0, rz1), (rx1, rz1), h0 - 0.3, h1, 0.2, outer="concrete", inner="whitewash", ends=True)
        wall(f, (rx1, rz0 + 0.1), (rx0, rz0 + 0.1), PARAPET, h1, 0.2, outer="concrete", inner="whitewash",
             ends=True)
        slab(f, rx0 - 0.15, rx1 + 0.15, rz0, rz1 + 0.15, h1 + 0.15, 0.15, top="soot", bottom="whitewash")
        f.box("snow", ((rx0 + rx1) / 2, h1 + 0.19, (rz0 + rz1) / 2), (rx1 - rx0 + 0.2, 0.08, rz1 - rz0),
              hide=("bottom",))
        doorway(f, (rx1, rz1), (rx1, rz0), Opening(0.55, 1.48, h0 + 0.02, h0 + 1.98), 0.2, "Plank",
                casing=None)
        fur.bare_bulb(f, -9.0, h1 - 0.15, -1.0, intensity=90_000.0, range_=5.0)


def roof(f, rng):
    """The roof: tar, snow, vent stacks, antennas, the second entrance's hatch."""
    hole = (-10.6, -7.4, -5.15, 0.45)
    slab(f, -HALF_X + T, HALF_X - T, -HALF_Z + T, HALF_Z - T, ROOF, 0.3, top="soot", bottom="whitewash",
         holes=[hole])
    for x0, x1 in ((-HALF_X + T, -10.65), (-7.35, HALF_X - T)):
        f.box("snow", ((x0 + x1) / 2, ROOF + 0.05, 0), (x1 - x0, 0.1, 2 * HALF_Z - 2 * T),
              hide=("bottom",))
    f.box("snow", (-9.0, ROOF + 0.05, 2.85), (3.3, 0.1, 4.6), hide=("bottom",))
    # Vent stacks of the kitchens: brick, capped.
    for x in (-12.6, -2.2, 2.2, 12.6, -15.8, 15.8):
        with f.at(x, ROOF, -2.0 + rng.uniform(-0.5, 0.5)):
            f.block("brick", (0, 0.6, 0), (0.9, 1.2, 0.5))
            f.box("concrete", (0, 1.25, 0), (1.05, 0.1, 0.65))
            f.box("snow", (0, 1.33, 0), (1.0, 0.06, 0.6), hide=("bottom",))
            f.perch((0, 1.36, 0))
    # Antennas, each its own: a mast, crossbars of rods, a cable.
    for k, x in enumerate((-14.0, -4.0, 1.5, 6.5, 13.0)):
        z = rng.uniform(1.0, 3.5)
        height = rng.uniform(2.5, 4.5)
        with f.at(x, ROOF, z, rng.uniform(0, math.pi)):
            f.tube("metal_grey", (0, 0, 0), (0, height, 0), 0.025, sides=5)
            for bar in range(rng.randint(2, 4)):
                y = height - 0.2 - bar * 0.35
                width = rng.uniform(0.6, 1.4)
                f.tube("metal_grey", (-width / 2, y, 0), (width / 2, y, 0), 0.008, sides=4)
            for side in (-1, 1):
                f.tube("metal_dark", (0, height * 0.7, 0), (side * 1.4, 0.0, side * 0.8), 0.006, sides=3)
    # The second entrance's roof hatch, shut.
    f.block("concrete", (9.0, ROOF + 0.3, -3.0), (1.4, 0.6, 1.4))
    f.box("metal_dark", (9.0, ROOF + 0.62, -3.0), (1.2, 0.05, 1.2))
    # Pigeons line the parapet.
    for x in (-16.0, -6.0, 4.0, 14.0):
        f.perch((x, PARAPET, -HALF_Z + T / 2))
        f.perch((x + 2.0, PARAPET, HALF_Z - T / 2))


def grandmother(f, rng):
    """Flat 1, west, first floor: a grandmother lives here. The radio is on in the kitchen."""
    y = LEVELS[0]
    ceiling = LEVELS[1] - SLAB
    slab(f, -17.65, -10.5, -5.15, 5.15, y, 0.3, top="parquet", bottom="whitewash")
    slab(f, -17.65, -10.5, -5.15, 5.15, LEVELS[1], SLAB, top="concrete", bottom="whitewash")
    walls = dict(outer="wallpaper_a", inner="wallpaper_a", reveal="paint_white")
    wall(f, (-13.5, -5.15), (-13.5, -0.4), y, ceiling, 0.12, outer="wallpaper_b", inner="paint_cream")
    wall(f, (-13.5, -2.45), (-10.5, -2.45), y, ceiling, 0.12, [Opening(1.6, 2.4, y, y + 2.05, True)],
         outer="wallpaper_a", inner="paint_cream", reveal="paint_white")
    wall(f, (-17.65, -0.4), (-13.5, -0.4), y, ceiling, 0.12, [Opening(2.95, 3.75, y, y + 2.05, True)],
         outer="wallpaper_a", inner="wallpaper_b", reveal="paint_white")
    wall(f, (-12.6, -0.4), (-12.6, 5.15), y, ceiling, 0.12, [Opening(0.3, 1.2, y, y + 2.05, True)], **walls)
    wall(f, (-12.6, 1.1), (-10.5, 1.1), y, ceiling, 0.12, [Opening(0.7, 1.5, y, y + 2.05, True)], **walls)
    # The living room.
    fur.wall_carpet(f, -17.64, y + 1.55, 2.4, math.pi / 2, w=2.6, h=1.7)
    with f.at(0, y, 0):
        fur.sofa(f, -17.1, 2.4, math.pi / 2, length=2.0)
        fur.tv(f, -13.15, 2.2, -math.pi / 2)
        fur.sideboard(f, -16.0, -0.12, 0.0, w=2.4)
        fur.table(f, -15.0, 2.7, 0.0, w=1.1, d=0.8, cloth="paper")
        fur.chair(f, -15.0, 3.35, math.pi)
        fur.chair(f, -15.0, 2.05, 0.0)
        fur.ficus(f, -16.9, 4.6)
        # The bedroom, dark; the kitchen; the little room.
        fur.bed(f, -16.6, -2.6, math.pi / 2, w=1.2)
        fur.wardrobe(f, -15.2, -0.8, math.pi, w=1.3)
        fur.stove(f, -11.2, -4.75, 0.0)
        fur.sink(f, -11.9, -4.78, 0.0)
        fur.fridge(f, -13.1, -3.0, math.pi / 2)
        fur.table(f, -12.3, -3.3, 0.0, w=0.9, d=0.6, top="paint_cream")
        fur.stool(f, -12.3, -2.8)
        fur.bed(f, -11.1, 3.6, -math.pi / 2, w=0.8, length=1.8, blanket="fabric")
        fur.table(f, -12.1, 4.7, math.pi, w=0.8, d=0.5)
    fur.lamp_shade(f, -15.0, ceiling - 0.4, 2.4, intensity=170_000.0, range_=6.5, mat="paint_cream")
    fur.radiator(f, -14.5, y + 0.1, 4.95, math.pi, w=1.0)
    fur.radiator(f, -15.8, y + 0.1, -4.95, 0.0, w=1.2)
    f.box("paper", (-17.6, y + 1.6, -2.6), (0.01, 0.4, 0.3))  # a portrait
    fur.cupboard(f, -11.6, y + 1.5, -4.98, 0.0, w=1.3)
    fur.jars(f, -12.95, y + 0.86, -4.98 + 0.13, count=4)
    f.box("wood_dark", (-12.0, y + 0.86, -3.3), (0.3, 0.16, 0.12))  # the radio
    f.sound((-12.0, y + 1.0, -3.3), "Radio")
    fur.bare_bulb(f, -12.0, ceiling - 0.3, -3.8, intensity=110_000.0, range_=4.5)
    # The hall: a coat rack, a mirror facing who comes in, a dim lamp; the little room beyond, dark.
    f.box("wood_dark", (-10.62, y + 1.7, 0.2), (0.06, 0.08, 1.0))
    f.box("fabric", (-10.72, y + 1.2, 0.0), (0.12, 0.9, 0.35))
    with f.at(0, y, 0):
        fur.mirror(f, -13.44, -1.0, math.pi / 2)
    fur.bare_bulb(f, -11.5, ceiling - 0.2, -1.0, intensity=60_000.0, range_=4.0)


def renovation(f, rng):
    """Flat 9, east, third floor: being redone. Partitions knocked down, newspaper on the floor, a
    bare bulb, paint, and the balcony door open."""
    y = LEVELS[2]
    ceiling = LEVELS[3] - SLAB
    slab(f, -7.5, -0.15, -5.15, 5.15, y, 0.3, top="concrete_dark", bottom="whitewash")
    slab(f, -7.5, -0.15, -5.15, 5.15, LEVELS[3], SLAB, top="concrete", bottom="concrete")
    # The wall to the neighbours, and what is left of a partition.
    wall(f, (-0.15, 5.15), (-0.15, -5.15), y, ceiling, 0.2, outer="whitewash", inner="concrete")
    wall(f, (-6.5, -1.0), (-4.4, -1.0), y, ceiling, 0.12, outer="concrete", inner="whitewash")
    f.block("concrete_dark", (-3.6, y + 0.4, -1.0), (1.2, 0.8, 0.14))
    for k in range(9):
        f.box("paper", (rng.uniform(-7.0, -0.8), y + 0.004 + k * 0.0005, rng.uniform(-4.5, 4.5)),
              (rng.uniform(0.4, 0.8), 0.002, rng.uniform(0.3, 0.6)), yaw=rng.uniform(0, 3))
    # Sawhorses and a plank: a workbench; buckets, a ladder.
    with f.at(-3.5, y, 2.6, 0.3):
        for side in (-0.7, 0.7):
            f.box("planks", (side, 0.35, 0), (0.08, 0.7, 0.5))
        f.block("planks", (0, 0.73, 0), (1.9, 0.05, 0.3))
        f.solid((0, 0.35, 0), (1.6, 0.7, 0.5))
    for k, (bx, bz) in enumerate(((-6.6, 3.9), (-6.2, 4.3), (-1.0, -4.4))):
        f.cylinder(["metal_blue", "paint_white", "metal_red"][k], (bx, y, bz), 0.15, 0.32, sides=8, solid=True)
    with f.at(-1.1, y, 1.0, 0.4):
        for side in (-0.25, 0.25):
            f.box("paint_brown", (side, 0.85, -0.25), (0.05, 1.8, 0.05), tilt=(0.25, 0))
            f.box("paint_brown", (side, 0.85, 0.25), (0.05, 1.8, 0.05), tilt=(-0.25, 0))
        for k in range(4):
            f.box("paint_brown", (0, 0.3 + k * 0.4, -0.2 + k * 0.03), (0.55, 0.04, 0.08))
        f.solid((0, 0.9, 0), (0.6, 1.8, 0.7))
    fur.bare_bulb(f, -3.8, ceiling - 0.4, 0.0, intensity=150_000.0, range_=7.5)
    fur.radiator(f, -5.4, y + 0.1, -4.95, 0.0, w=1.2)


def hunter(f, rng):
    """Flat 11, the middle one of the fourth floor: a hunter's room."""
    y = LEVELS[3]
    ceiling = ROOF - 0.3
    slab(f, SX0, SX1, 0.3, 5.15, y, SLAB, top="linoleum", bottom="whitewash")
    with f.at(0, y, 0):
        fur.bed(f, -9.9, 2.2, 0.0, w=0.8, length=1.9, blanket="fabric_green")
        fur.table(f, -8.4, 4.4, 0.0, w=1.0, d=0.6)
        fur.chair(f, -8.4, 3.8, 0.0)
        fur.wardrobe(f, -8.1, 1.1, -math.pi / 2, w=0.9, d=0.5)
    # Antlers over the bed, a fur on the floor, the empty rack of a rifle.
    with f.at(-10.28, y + 1.9, 2.2, math.pi / 2):
        f.box("wood_dark", (0, 0, 0.01), (0.3, 0.25, 0.02))
        for side in (-1, 1):
            for k in range(3):
                f.box("paint_cream", (side * (0.15 + k * 0.1), 0.1 + k * 0.12, 0.05), (0.04, 0.3, 0.03),
                      tilt=(0.0, side * 0.6))
    f.box("fabric", (-9.0, y + 0.01, 2.6), (1.2, 0.02, 0.8))
    f.box("wood_dark", (-7.73, y + 1.4, 3.0), (0.04, 0.08, 0.7))
    f.box("wood_dark", (-7.73, y + 1.1, 3.0), (0.04, 0.08, 0.7))
    fur.lamp_shade(f, -9.0, ceiling - 0.3, 3.0, intensity=120_000.0, range_=5.0, mat="paint_brown")


def build():
    f = Fixture("panel_block")
    rng = random.Random(1962)
    facades(f, rng)
    details(f, rng)
    balconies(f, rng)
    stairwell(f)
    roof(f, rng)
    grandmother(f, rng)
    renovation(f, rng)
    hunter(f, rng)
    # Entrance 2: its door locked, a dark vestibule behind.
    doorway(f, *NORTH, Opening(north_u(9.0) - 0.55, north_u(9.0) + 0.55, VEST, VEST + 2.2), T, "Entrance",
            locked=True)
    wall(f, (7.7, -3.9), (10.3, -3.9), 0.0, 3.0, 0.2, outer="whitewash", inner="paint_green", ends=True)
    for x in (7.6, 10.4):
        wall(f, (x, -5.15), (x, -3.9), 0.0, 3.0, 0.2, outer="paint_green", inner="paint_green")
    slab(f, 7.5, 10.5, -5.15, -3.8, 3.2, 0.2, top="concrete", bottom="whitewash")
    # Entrance 1's door, open to all.
    doorway(f, *NORTH, Opening(north_u(-9.0) - 0.55, north_u(-9.0) + 0.55, VEST, VEST + 2.2), T, "Entrance")
    return f


FIXTURES = {"panel_block": build}
