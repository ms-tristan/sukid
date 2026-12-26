"""The door leaves, one per `DoorStyle` (crates/shared/src/doors.rs), with its size, and their handles.

Each leaf is drawn from the foot of its hinged edge (the origin), running along +x, its faces looking
along z: the game swings it around the origin. Its handle is a model of its own (`handle_<style>.glb`),
on both its faces, drawn around the spindle it turns on, along z: where that is on the leaf, and how
far it turns, is in the client (`HANDLES` in `game/doors.rs`).
"""

import math

from kit import LEAVES, Fixture


def faces(style):
    """For each face of a leaf: how far out of its middle something `out` proud of it is."""
    t = LEAVES[style][2]
    return [lambda out, side=side: side * (t / 2.0 + out) for side in (1.0, -1.0)]


def lever(f, style, mat, length, thick=0.011):
    """A lever lying towards the hinge, on both faces: its rose, its neck, its bar, bent at its end."""
    for z in faces(style):
        f.tube(mat, (0.0, 0.0, z(0.0)), (0.0, 0.0, z(0.012)), 0.027, sides=12)
        f.tube(mat, (0.0, 0.0, z(0.012)), (0.0, 0.0, z(0.05)), thick, sides=8)
        f.tube(mat, (0.008, 0.0, z(0.05)), (-length, 0.0, z(0.05)), thick, sides=8)
        f.tube(mat, (-length + 0.004, 0.0, z(0.05)), (-length - 0.016, -0.016, z(0.044)), thick, sides=8)
    return f


def handle_flat():
    return lever(Fixture("handle_flat"), "Flat", "brass", 0.12)


def handle_entrance():
    return lever(Fixture("handle_entrance"), "Entrance", "metal_grey", 0.15, thick=0.014)


def handle_glazed():
    return lever(Fixture("handle_glazed"), "Glazed", "metal_dark", 0.12)


def handle_plank():
    """A forged ring hanging from a boss."""
    f = Fixture("handle_plank")
    for z in faces("Plank"):
        f.tube("metal_dark", (0.0, 0.0, z(0.0)), (0.0, 0.0, z(0.03)), 0.02, sides=8)
        turns = [2.0 * math.pi * k / 10 for k in range(11)]
        ring = [(math.sin(a) * 0.05, -0.05 + math.cos(a) * 0.05, z(0.026)) for a in turns]
        for a, b in zip(ring, ring[1:]):
            f.tube("metal_grey", a, b, 0.0095, sides=6)
    return f


def handle_garage():
    """The T of the bolts that hold a gate, upright when it is shut."""
    f = Fixture("handle_garage")
    for z in faces("Garage"):
        f.tube("metal_dark", (0.0, 0.0, z(0.0)), (0.0, 0.0, z(0.07)), 0.018, sides=8)
        f.tube("metal_grey", (0.0, -0.1, z(0.07)), (0.0, 0.1, z(0.07)), 0.014, sides=8)
    return f


def handle_hatch():
    """A long bar across the edge of the leaf, thrown over to open it."""
    f = Fixture("handle_hatch")
    for z in faces("Hatch"):
        f.tube("metal_dark", (0.0, 0.0, z(0.0)), (0.0, 0.0, z(0.06)), 0.03, sides=10)
        f.tube("metal_red", (0.05, 0.0, z(0.06)), (-0.24, 0.0, z(0.06)), 0.016, sides=8)
    return f


def handle_blast():
    """The wheel that draws the bolts of a shelter's door."""
    f = Fixture("handle_blast")
    for z in faces("Blast"):
        f.tube("metal_dark", (0.0, 0.0, z(0.0)), (0.0, 0.0, z(0.09)), 0.035, sides=10)
        f.tube("metal_red", (0.0, 0.0, z(0.075)), (0.0, 0.0, z(0.1)), 0.05, sides=12)
        rim = [(math.cos(a) * 0.2, math.sin(a) * 0.2, z(0.088)) for a in (2.0 * math.pi * k / 16 for k in range(17))]
        for a, b in zip(rim, rim[1:]):
            f.tube("metal_red", a, b, 0.015, sides=6)
        for k in range(4):
            a = math.pi * (k / 2.0 + 0.25)
            f.tube("metal_red", (0.0, 0.0, z(0.088)), (math.cos(a) * 0.2, math.sin(a) * 0.2, z(0.088)), 0.012, sides=6)
    return f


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
    # The plates of its handle, and the lock over it.
    for side in (1.0, -1.0):
        f.box("brass", (w - 0.1, 1.03, side * (t / 2.0 + 0.003)), (0.05, 0.22, 0.006))
    f.box("metal_dark", (w - 0.1, 1.1, t / 2.0 + 0.008), (0.012, 0.03, 0.006))
    return f


def door_entrance():
    """The steel door of a stairwell: a painted sheet in a frame, a kick plate."""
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
        # The plate of its handle.
        f.box("metal_dark", (w - 0.12, 1.08, side * (t / 2.0 + 0.01)), (0.07, 0.3, 0.02))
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
    """A door of planks nailed on a Z of boards, the plates of a forged ring."""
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
    for z in faces("Plank"):
        f.box("metal_dark", (w - 0.12, 1.0, z(0.003)), (0.07, 0.14, 0.006))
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
    f.box("metal_dark", (w - 0.08, 1.45, t / 2.0 + 0.03), (0.06, 0.16, 0.03))
    f.box("metal_dark", (w - 0.04, 1.45, t / 2.0 + 0.06), (0.04, 0.08, 0.02))
    # The rods its handle turns, up and down.
    for z in faces("Garage"):
        for y0, y1 in ((0.05, 1.05), (1.25, h - 0.05)):
            f.box("metal_grey", (w - 0.16, (y0 + y1) / 2.0, z(0.034)), (0.022, y1 - y0, 0.016))
    return f


def door_hatch():
    """A low steel door, its edges riveted."""
    f = Fixture("door_hatch")
    w, h, t = LEAVES["Hatch"]
    f.box("metal_dark", (w / 2.0, h / 2.0, 0.0), (w, h, t))
    for side in (1.0, -1.0):
        z = side * (t / 2.0 + 0.006)
        f.box("rust", (w / 2.0, h / 2.0, z), (w - 0.12, h - 0.12, 0.012))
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
    "handle_flat": handle_flat,
    "handle_entrance": handle_entrance,
    "handle_glazed": handle_glazed,
    "handle_plank": handle_plank,
    "handle_garage": handle_garage,
    "handle_hatch": handle_hatch,
    "handle_blast": handle_blast,
    "door_flat": door_flat,
    "door_entrance": door_entrance,
    "door_glazed": door_glazed,
    "door_plank": door_plank,
    "door_garage": door_garage,
    "door_hatch": door_hatch,
    "door_blast": door_blast,
}
