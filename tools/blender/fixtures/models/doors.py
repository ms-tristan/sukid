"""The door leaves, one per `DoorStyle` (crates/shared/src/doors.rs), with its size.

Each is drawn from the foot of its hinged edge (the origin), running along +x, its faces looking
along z: the game swings it around the origin. The handles are on the free edge, on both sides.
"""

from kit import LEAVES, Fixture


def handles(f, x, y, z, mat="metal_grey", lever=True):
    """A handle on each face of a leaf `z` thick, at `x` along it and `y` high."""
    for side in (1.0, -1.0):
        f.box(mat, (x, y, side * (z / 2.0 + 0.025)), (0.03, 0.06, 0.05))
        if lever:
            f.box(mat, (x - 0.06, y, side * (z / 2.0 + 0.05)), (0.13, 0.025, 0.025))


def door_flat():
    """A flat's door, padded with leatherette held by rows of studs, its number on a brass plate."""
    f = Fixture("door_flat")
    w, h, t = LEAVES["Flat"]
    f.box("leather", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    # The rows of studs drawing diamonds on both faces, a little proud of the padding.
    for side in (1.0, -1.0):
        for i in range(4):
            for j in range(7):
                x = 0.15 + i * 0.2 + (0.1 if j % 2 else 0.0)
                if x > w - 0.1:
                    continue
                f.box("brass", (x, 0.3 + j * 0.25, side * (t / 2.0 + 0.004)), (0.018, 0.018, 0.008))
    f.box("brass", (w / 2.0, 1.62, t / 2.0 + 0.006), (0.1, 0.06, 0.012))
    # The peephole and the keyholes.
    f.box("metal_dark", (w / 2.0, 1.5, t / 2.0 + 0.01), (0.025, 0.025, 0.02))
    handles(f, w - 0.1, 1.0, t)
    f.box("metal_dark", (w - 0.1, 1.15, t / 2.0 + 0.005), (0.02, 0.04, 0.01))
    return f


def door_entrance():
    """The steel door of a stairwell: a painted sheet in a frame, a grip, a kick plate."""
    f = Fixture("door_entrance")
    w, h, t = LEAVES["Entrance"]
    f.box("metal_blue", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    for side in (1.0, -1.0):
        z = side * (t / 2.0 + 0.008)
        # A frame of flat bars round the sheet, and a rail across.
        f.box("metal_blue", (w / 2.0, h - 0.04, z), (w, 0.06, 0.016))
        f.box("metal_blue", (w / 2.0, 0.04, z), (w, 0.06, 0.016))
        f.box("metal_blue", (0.04, h / 2.0, z), (0.06, h, 0.016))
        f.box("metal_blue", (w - 0.04, h / 2.0, z), (0.06, h, 0.016))
        f.box("metal_blue", (w / 2.0, 1.0, z), (w, 0.05, 0.016))
        f.box("rust", (w / 2.0, 0.15, side * (t / 2.0 + 0.004)), (w - 0.1, 0.22, 0.008))
        # A vertical grip.
        f.box("metal_dark", (w - 0.12, 1.05, side * (t / 2.0 + 0.05)), (0.03, 0.4, 0.03))
        f.box("metal_dark", (w - 0.12, 1.22, side * (t / 2.0 + 0.025)), (0.025, 0.025, 0.05))
        f.box("metal_dark", (w - 0.12, 0.88, side * (t / 2.0 + 0.025)), (0.025, 0.025, 0.05))
    return f


def door_glazed():
    """A shop's door: glass in an aluminium frame, a push bar across."""
    f = Fixture("door_glazed")
    w, h, t = LEAVES["Glazed"]
    for x in (0.04, w - 0.04):
        f.box("metal_grey", (x, h / 2.0, 0.0), (0.08, h, t))
    for y in (0.15, h - 0.05, 1.0):
        size = 0.3 if y < 0.5 else 0.1
        f.box("metal_grey", (w / 2.0, y, 0.0), (w - 0.16, size, t))
    for y0, y1 in ((0.3, 0.95), (1.05, h - 0.1)):
        f.box("glass_clear", (w / 2.0, (y0 + y1) / 2.0, 0.0), (w - 0.16, y1 - y0, 0.01),
              hide=("top", "bottom", "west", "east"))
    for side in (1.0, -1.0):
        f.box("metal_grey", (w / 2.0, 1.0, side * 0.06), (w - 0.25, 0.035, 0.035))
    return f


def door_plank():
    """A door of planks nailed on a Z of boards, a forged handle."""
    f = Fixture("door_plank")
    w, h, t = LEAVES["Plank"]
    planks = 6
    for i in range(planks):
        x = (i + 0.5) * w / planks
        shade = "planks" if i % 2 else "planks_grey"
        f.box(shade, (x, h / 2.0, 0.0), (w / planks - 0.006, h - (0.01 * (i % 3)), t))
    for y in (0.3, h - 0.3):
        f.box("planks", (w / 2.0, y, -t / 2.0 - 0.02), (w - 0.06, 0.12, 0.04))
    f.box("planks", (w / 2.0, h / 2.0, -t / 2.0 - 0.02), (0.1, 1.5, 0.04), tilt=(0.0, -0.95))
    handles(f, w - 0.12, 1.0, t, mat="metal_dark", lever=False)
    return f


def door_garage():
    """One leaf of a garage's gate: a steel sheet on a frame of angles, a hasp for the padlock."""
    f = Fixture("door_garage")
    w, h, t = LEAVES["Garage"]
    f.box("metal_green", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    for side in (1.0, -1.0):
        z = side * (t / 2.0 + 0.012)
        for y in (0.06, h / 2.0, h - 0.06):
            f.box("metal_green", (w / 2.0, y, z), (w, 0.08, 0.024))
        for x in (0.05, w - 0.05):
            f.box("metal_green", (x, h / 2.0, z), (0.08, h, 0.024))
    # Rust where the rain runs down, and the hasp.
    f.box("rust", (w / 2.0, 0.22, t / 2.0 + 0.004), (w - 0.2, 0.3, 0.008))
    f.box("metal_dark", (w - 0.08, 1.2, t / 2.0 + 0.03), (0.06, 0.16, 0.03))
    f.box("metal_dark", (w - 0.04, 1.2, t / 2.0 + 0.06), (0.04, 0.08, 0.02))
    return f


def door_hatch():
    """A low steel door, its edges riveted, a lever across it."""
    f = Fixture("door_hatch")
    w, h, t = LEAVES["Hatch"]
    f.box("metal_dark", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    for side in (1.0, -1.0):
        z = side * (t / 2.0 + 0.006)
        f.box("rust", (w / 2.0, h / 2.0, z), (w - 0.12, h - 0.12, 0.012))
        f.box("metal_grey", (w - 0.15, h / 2.0, side * (t / 2.0 + 0.04)), (0.05, 0.05, 0.06))
        f.box("metal_grey", (w - 0.15, h / 2.0 + 0.1, side * (t / 2.0 + 0.07)), (0.03, 0.25, 0.03))
    return f


def door_blast():
    """A shelter's armoured door: a thick steel leaf in grey-green paint, two lever bolts and the
    stencilled number of the shelter."""
    f = Fixture("door_blast")
    w, h, t = LEAVES["Blast"]
    f.box("metal_green", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    for side in (1.0, -1.0):
        z = side * (t / 2.0 + 0.015)
        # The raised rim and a cross of stiffeners.
        f.box("metal_green", (w / 2.0, h - 0.05, z), (w, 0.1, 0.03))
        f.box("metal_green", (w / 2.0, 0.05, z), (w, 0.1, 0.03))
        f.box("metal_green", (0.05, h / 2.0, z), (0.1, h, 0.03))
        f.box("metal_green", (w - 0.05, h / 2.0, z), (0.1, h, 0.03))
        f.box("metal_green", (w / 2.0, h / 2.0, z), (w, 0.08, 0.03))
        # Lever bolts near the free edge, up and down.
        for y in (0.55, 1.45):
            f.box("metal_dark", (w - 0.18, y, side * (t / 2.0 + 0.06)), (0.06, 0.06, 0.09))
            f.box("metal_red", (w - 0.18, y - 0.16, side * (t / 2.0 + 0.1)), (0.05, 0.35, 0.03))
    f.text("paint_white", "У-7", (w / 2.0, 1.62, t / 2.0 + 0.03), 0.16, depth=0.005)
    return f


FIXTURES = {
    "door_flat": door_flat,
    "door_entrance": door_entrance,
    "door_glazed": door_glazed,
    "door_plank": door_plank,
    "door_garage": door_garage,
    "door_hatch": door_hatch,
    "door_blast": door_blast,
}
