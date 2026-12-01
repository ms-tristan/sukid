"""The vehicles of the settlement, which are props of the game (sukid_shared::vehicles): a VAZ-2101
saloon and a GAZ-53 lorry. Each is centred on its middle (the box the physics knows it by, see
SIZES), faces +z, and stands on its wheels. Their bodies are profiles drawn from the side and
extruded across, as the boxy cars of the time were pressed; their glass is a material of its own,
which a wreck loses."""

import math

from kit import Fixture

# The box each vehicle is known by, as designed (the kit builds it bigger, as everything): the
# Rust side (VehicleKind::size) says the same.
SIZES = {
    "vehicle_zhiguli": (1.62, 1.44, 4.07),
    "vehicle_lorry": (2.38, 2.36, 6.4),
}


def newell(points):
    """The normal of a polygon, whatever its winding (Newell's method)."""
    nx = ny = nz = 0.0
    for i, a in enumerate(points):
        b = points[(i + 1) % len(points)]
        nx += (a[1] - b[1]) * (a[2] + b[2])
        ny += (a[2] - b[2]) * (a[0] + b[0])
        nz += (a[0] - b[0]) * (a[1] + b[1])
    return nx, ny, nz


def facing(points, outward):
    """The polygon wound so that its front looks along `outward`."""
    n = newell(points)
    dot = sum(a * b for a, b in zip(n, outward))
    return list(points) if dot >= 0 else list(reversed(points))


def extrude(f, mat, profile, x0, x1, sides=None, skip=()):
    """A body pressed from a side profile [(z, y), ...] (a closed outline, either winding), from
    x0 to x1. `sides` is the material of its two flat sides; `skip` leaves out the bands of the
    outline that another part covers (by the index of their first point)."""
    sides = sides or mat
    n = len(profile)
    middle_z = sum(z for z, _ in profile) / n
    middle_y = sum(y for _, y in profile) / n
    for x, out in ((x1, (1.0, 0.0, 0.0)), (x0, (-1.0, 0.0, 0.0))):
        f.polygon(sides, facing([(x, y, z) for z, y in profile], out))
    for i in range(n):
        if i in skip:
            continue
        (za, ya), (zb, yb) = profile[i], profile[(i + 1) % n]
        quad = [(x1, ya, za), (x1, yb, zb), (x0, yb, zb), (x0, ya, za)]
        # Outwards: away from the middle of the outline, across the edge.
        out = (0.0, (ya + yb) / 2 - middle_y, (za + zb) / 2 - middle_z)
        edge = (0.0, yb - ya, zb - za)
        # The edge's normal in the profile's plane, on the side of `out`.
        normal = (0.0, -edge[2], edge[1])
        if normal[1] * out[1] + normal[2] * out[2] < 0:
            normal = (0.0, edge[2], -edge[1])
        f.polygon(mat, facing(quad, normal))


def arch(z, radius, y, steps=6):
    """The points of a wheel arch over a wheel at `z`, from its rear to its front."""
    return [(z - radius * math.cos(math.pi * k / steps), y + radius * math.sin(math.pi * k / steps))
            for k in range(steps + 1)]


def wheel(f, x, z, radius, width, outward, rim="metal_grey"):
    """A wheel on the ground: its tyre along x, a hubcap on its outer face."""
    inner, outer = x - outward * width / 2, x + outward * width / 2
    f.tube("rubber", (inner, radius, z), (outer, radius, z), radius, sides=12)
    f.tube(rim, (outer, radius, z), (outer + outward * 0.012, radius, z), radius * 0.58, sides=10)
    f.tube("metal_dark", (outer + outward * 0.012, radius, z), (outer + outward * 0.02, radius, z),
           radius * 0.2, sides=6)


def lamp_round(f, mat, at, radius, depth=0.04, rim="metal_grey"):
    """A round lamp looking along +z (or -z, by the sign of `depth`)."""
    x, y, z = at
    f.tube(rim, (x, y, z - depth), (x, y, z), radius * 1.18, sides=10)
    f.tube(mat, (x, y, z), (x, y, z + depth * 0.25), radius, sides=10)


def zhiguli():
    """A VAZ-2101, the Kopeyka: boxy as the Fiat it came from, cream, chrome bumpers, round lamps,
    parked a while in the cold."""
    f = Fixture("vehicle_zhiguli")
    w, h, length = SIZES["vehicle_zhiguli"]
    half = length / 2
    paint = "paint_cream"
    with f.at(0.0, -h / 2, 0.0):
        r = 0.31  # wheels
        sill, belt, bonnet, boot = 0.24, 0.79, 0.84, 0.86
        # The lower body, its arches cut over the wheels.
        profile = [(-half + 0.06, 0.36), (-half, 0.5), (-half, belt - 0.06), (-half + 0.12, boot),
                   (-1.32, boot), (0.83, bonnet), (half - 0.15, bonnet - 0.02), (half, belt - 0.08),
                   (half, 0.5), (half - 0.06, 0.36), (1.62, sill)]
        profile += list(reversed(arch(1.215, r + 0.08, sill, 6)))
        profile += [(0.82, sill), (-0.82, sill)]
        profile += list(reversed(arch(-1.215, r + 0.08, sill, 6)))
        profile += [(-1.62, sill)]
        extrude(f, paint, profile, -w / 2, w / 2)
        # The glasshouse: narrower than the body, its pillars painted, its glass inset a little.
        cw = w / 2 - 0.09
        roof = h - 0.02
        cabin = [(0.83, bonnet), (0.2, roof), (-0.98, roof), (-1.32, boot)]
        extrude(f, paint, cabin, -cw, cw)
        f.box("snow", (0.0, roof + 0.03, -0.39), (2 * cw - 0.06, 0.06, 1.1), hide=("bottom",))
        f.box("snow", (0.0, bonnet + 0.025, 1.4), (w - 0.12, 0.05, 1.0), hide=("bottom",))
        f.box("snow", (0.0, boot + 0.02, -1.7), (w - 0.14, 0.04, 0.6), hide=("bottom",))
        # Windscreen and rear window, on their slopes; the side windows, between the pillars.
        def pane(a, b, inset):
            (za, ya), (zb, yb) = a, b
            dz, dy = zb - za, yb - ya
            n = math.hypot(dz, dy)
            ox, oy = -dy / n * 0.01, dz / n * 0.01
            corners = [(cw - inset, ya + oy, za + ox), (cw - inset, yb + oy, zb + ox),
                       (-cw + inset, yb + oy, zb + ox), (-cw + inset, ya + oy, za + ox)]
            return corners
        front = pane((0.78, bonnet + 0.05), (0.25, roof - 0.04), 0.07)
        f.polygon("glass", facing(front, (0.0, 0.6, 1.0)))
        rear = pane((-1.27, boot + 0.05), (-0.95, roof - 0.04), 0.07)
        f.polygon("glass", facing(rear, (0.0, 0.6, -1.0)))
        for side in (-1, 1):
            x = side * (cw + 0.005)
            for z0, z1 in ((0.68, -0.18), (-0.24, -1.18)):
                top = roof - 0.06
                base = bonnet + 0.06
                # The windscreen's pillar leans, the rear one too: the windows follow them.
                lean_front = 0.75 - (top - base) * (0.53 / (roof - bonnet)) if z0 > 0.5 else z0
                lean_rear = -1.25 + (top - base) * (0.34 / (roof - boot)) if z1 < -1.0 else z1
                outline = [(x, base, z0), (x, top, lean_front), (x, top, lean_rear), (x, base, z1)]
                f.polygon("glass", facing(outline, (side, 0.0, 0.0)))
        # Inside: seats, the dashboard, the wheel.
        for z in (0.05, -0.75):
            for side in (-1, 1) if z > 0 else (0,):
                width = 0.5 if side else 1.25
                f.box("fabric", (side * 0.36, 0.55, z), (width, 0.14, 0.5))
                f.box("fabric", (side * 0.36, 0.86, z - 0.22), (width, 0.6, 0.12))
        f.box("metal_dark", (0.0, 0.88, 0.62), (2 * cw - 0.04, 0.16, 0.28))
        f.tube("metal_dark", (-0.36, 0.96, 0.42), (-0.36, 1.0, 0.36), 0.17, sides=8)
        # Bumpers, chrome, wrapping round the corners.
        for z, sign in ((half + 0.03, 1), (-half - 0.03, -1)):
            f.box("metal_grey", (0.0, 0.45, z), (w + 0.04, 0.1, 0.07))
            for side in (-1, 1):
                f.box("metal_grey", (side * (w / 2 - 0.02), 0.45, z - sign * 0.14), (0.07, 0.1, 0.3))
                f.box("metal_grey", (side * 0.32, 0.36, z), (0.06, 0.12, 0.05))
        # The front: a grille of bars between the round lamps, the badge.
        f.box("metal_dark", (0.0, 0.64, half + 0.005), (w - 0.5, 0.18, 0.01))
        for k in range(4):
            f.box("metal_grey", (0.0, 0.57 + 0.045 * k, half + 0.012), (w - 0.54, 0.012, 0.012))
        for side in (-1, 1):
            lamp_round(f, "paint_white", (side * 0.6, 0.64, half), 0.085)
            f.box("metal_yellow", (side * 0.6, 0.5, half + 0.01), (0.12, 0.05, 0.02))
        f.box("metal_red", (0.0, 0.74, half + 0.015), (0.08, 0.05, 0.01))
        # The back: tail lamps, the plate.
        for side in (-1, 1):
            f.box("red_light", (side * 0.6, 0.66, -half - 0.005), (0.24, 0.13, 0.02))
            f.box("metal_yellow", (side * 0.6, 0.57, -half - 0.005), (0.24, 0.04, 0.02))
        for z, yaw in ((half + 0.05, 0.0), (-half - 0.05, math.pi)):
            f.box("paint_white", (0.0, 0.36, z), (0.52, 0.11, 0.01))
            f.text("metal_dark", "О 1979 КЕ", (0.0, 0.325, z + (0.006 if yaw == 0 else -0.006)), 0.08,
                   yaw=yaw, depth=0.004)
        # The doors' seams and handles, the mirrors, the side trim.
        for side in (-1, 1):
            x = side * (w / 2 + 0.002)
            for z in (0.78, -0.2, -1.2):
                f.box("metal_dark", (x, 0.55, z), (0.004, 0.52, 0.012))
            for z in (0.0, -0.95):
                f.box("metal_grey", (x + side * 0.01, 0.74, z), (0.02, 0.025, 0.12))
            f.box("metal_grey", (x, 0.6, 0.0), (0.006, 0.02, 3.3))
            f.box("paint_cream", (side * (cw + 0.06), bonnet + 0.06, 0.72), (0.12, 0.07, 0.04))
            f.box("metal_grey", (side * (cw + 0.12), bonnet + 0.07, 0.72), (0.03, 0.1, 0.13))
        # The wheels, and the dark under the body.
        f.box("metal_dark", (0.0, sill + 0.05, 0.0), (w - 0.12, 0.1, length - 0.4), hide=("top",))
        for z in (1.215, -1.215):
            for side in (-1, 1):
                wheel(f, side * (w / 2 - 0.1), z, r, 0.17, side)
    return f


def gaz():
    """A GAZ-53: the lorry of every kolkhoz and every mine, its bonnet long and round-shouldered,
    its lamps on the wings, a bed of planks with a tarpaulin."""
    f = Fixture("vehicle_lorry")
    w, h, length = SIZES["vehicle_lorry"]
    half = length / 2
    blue = "paint_blue"
    with f.at(0.0, -h / 2, 0.0):
        r = 0.46
        front_axle, rear_axle = half - 1.05, -half + 1.6
        # The frame and the bumper.
        for side in (-1, 1):
            f.box("metal_dark", (side * 0.42, 0.62, 0.0), (0.12, 0.2, length - 0.3))
        f.box("metal_dark", (0.0, 0.58, half - 0.08), (w - 0.3, 0.2, 0.14))
        # The bonnet: narrow, between the wings, its grille of upright slats.
        bonnet_top = 1.42
        f.box(blue, (0.0, 1.05, half - 0.78), (0.96, 0.75, 1.3))
        profile = [(half - 0.12, 0.7), (half - 0.12, 1.3), (half - 0.3, bonnet_top), (half - 1.45, bonnet_top + 0.04),
                   (half - 1.45, 0.7)]
        extrude(f, blue, profile, -0.5, 0.5)
        f.box("metal_dark", (0.0, 1.02, half - 0.115), (0.7, 0.5, 0.02))
        for k in range(9):
            f.box("metal_grey", (-0.32 + 0.08 * k, 1.02, half - 0.1), (0.025, 0.48, 0.02))
        f.box("metal_grey", (0.0, 1.32, half - 0.12), (0.5, 0.06, 0.03))
        # The wings over the front wheels, rounded, a lamp on each.
        for side in (-1, 1):
            x0, x1 = (0.5, w / 2) if side > 0 else (-w / 2, -0.5)
            wing = [(half - 0.2, 0.62), (half - 0.15, 0.95), (half - 0.45, 1.15), (half - 1.5, 1.15),
                    (half - 1.75, 0.95), (half - 1.75, 0.7)]
            wing += list(reversed(arch(front_axle, r + 0.1, 0.62, 6)))[1:-1]
            extrude(f, blue, wing, x0, x1)
            lamp_round(f, "paint_white", (side * 0.82, 1.27, half - 0.36), 0.11)
            f.box("metal_yellow", (side * 0.78, 1.08, half - 0.17), (0.1, 0.06, 0.03))
        # The cab: square, its windscreen in two panes, its doors, the roof under snow.
        cab_front, cab_back = half - 1.45, half - 3.05
        cab_top = h - 0.02
        cab = [(cab_front, 0.95), (cab_front, 1.55), (cab_front - 0.12, cab_top), (cab_back, cab_top),
               (cab_back, 0.95)]
        extrude(f, blue, cab, -w / 2 + 0.06, w / 2 - 0.06)
        f.box("snow", (0.0, cab_top + 0.03, (cab_front + cab_back) / 2 - 0.06), (w - 0.2, 0.06, 1.45),
              hide=("bottom",))
        for side in (-1, 1):
            pane = [(side * 0.06, 1.6, cab_front + 0.005), (side * 0.06, cab_top - 0.08, cab_front - 0.105),
                    (side * 0.98, cab_top - 0.08, cab_front - 0.105), (side * 0.98, 1.6, cab_front + 0.005)]
            f.polygon("glass", facing(pane, (0.0, 0.1, 1.0)))
            x = side * (w / 2 - 0.055)
            window = [(x, 1.58, cab_front - 0.2), (x, cab_top - 0.1, cab_front - 0.3),
                      (x, cab_top - 0.1, cab_back + 0.75), (x, 1.58, cab_back + 0.75)]
            f.polygon("glass", facing(window, (side, 0.0, 0.0)))
            f.box("metal_dark", (x + side * 0.005, 1.25, cab_back + 0.7), (0.006, 0.6, 0.012))
            f.box("metal_dark", (x + side * 0.005, 1.25, cab_front - 0.05), (0.006, 0.6, 0.012))
            f.box("metal_grey", (x + side * 0.015, 1.4, cab_back + 0.85), (0.02, 0.03, 0.14))
            f.box("metal_dark", (side * (w / 2 + 0.12), 1.85, cab_front - 0.1), (0.04, 0.3, 0.18))
            f.tube("metal_dark", (side * (w / 2 - 0.06), 1.95, cab_front - 0.1),
                   (side * (w / 2 + 0.12), 1.95, cab_front - 0.1), 0.012, sides=4)
            # The step under the door.
            f.box("metal_dark", (side * (w / 2 - 0.15), 0.8, cab_front - 0.6), (0.3, 0.04, 0.35))
        f.box("fabric", (0.0, 1.25, cab_back + 0.35), (w - 0.3, 0.6, 0.18))
        f.box("metal_dark", (0.0, 1.45, cab_front - 0.15), (w - 0.25, 0.15, 0.2))
        f.tube("metal_dark", (-0.5, 1.6, cab_front - 0.35), (-0.5, 1.68, cab_front - 0.45), 0.2, sides=8)
        # The bed: planks, its sides and tailboard, a tarpaulin over a load.
        bed_front, bed_back = cab_back - 0.1, -half
        bed_floor = 1.02
        f.box("planks_grey", (0.0, bed_floor, (bed_front + bed_back) / 2), (w, 0.08, bed_front - bed_back))
        for side in (-1, 1):
            f.box("planks_grey", (side * (w / 2 - 0.03), bed_floor + 0.32, (bed_front + bed_back) / 2),
                  (0.06, 0.56, bed_front - bed_back))
            for k in range(5):
                z = bed_back + 0.2 + k * (bed_front - bed_back - 0.4) / 4
                f.box("metal_dark", (side * (w / 2 + 0.002), bed_floor + 0.32, z), (0.01, 0.56, 0.05))
        for z in (bed_front - 0.03, bed_back + 0.03):
            f.box("planks_grey", (0.0, bed_floor + 0.32, z), (w, 0.56, 0.06))
        f.box("fabric_green", (0.0, bed_floor + 0.72, (bed_front + bed_back) / 2 - 0.2),
              (w - 0.2, 0.5, bed_front - bed_back - 0.7))
        f.box("snow", (0.0, bed_floor + 1.0, (bed_front + bed_back) / 2 - 0.2),
              (w - 0.3, 0.06, bed_front - bed_back - 0.9), hide=("bottom",))
        f.box("red_light", (0.85, 0.75, -half - 0.01), (0.14, 0.1, 0.02))
        f.box("red_light", (-0.85, 0.75, -half - 0.01), (0.14, 0.1, 0.02))
        f.box("paint_white", (0.0, 0.7, -half - 0.01), (0.52, 0.12, 0.01))
        # The tank, the spare wheel, the exhaust.
        f.tube("metal_dark", (w / 2 - 0.6, 0.8, cab_back - 0.05), (w / 2 - 0.6, 0.8, cab_back - 0.75),
               0.2, sides=8)
        f.tube("rubber", (-0.5, 0.62, -0.2), (-0.2, 0.62, -0.2), 0.42, sides=10)
        f.tube("metal_dark", (-0.9, 0.55, cab_front - 0.4), (-0.9, 0.5, -half + 1.0), 0.04, sides=5)
        # The wheels: one each side in front, two at the back.
        for side in (-1, 1):
            wheel(f, side * (w / 2 - 0.2), front_axle, r, 0.26, side)
            wheel(f, side * (w / 2 - 0.16), rear_axle, r, 0.24, side)
            wheel(f, side * (w / 2 - 0.42), rear_axle, r, 0.24, side)
    return f


FIXTURES = {
    "vehicle_zhiguli": zhiguli,
    "vehicle_lorry": gaz,
}
