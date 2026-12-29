"""What moves where two cars are coupled, each around its pivot, drawn out along +x, away from its car:

- `train_uncoupler.glb`: the lever over a coupler's claw, whose bar comes out to the side of the track, for a
  hand there: thrown, it lifts the lock;
- `train_hose.glb`: the brakes' hose from its cock, its brass head at the end: it hangs, or meets the other
  car's;
- `train_chain.glb`: a hook on its links, all a handcar has.
"""

import math

from shapes import Part


def uncoupler():
    s = Part("train_uncoupler")
    s.rod("cast_iron", [(0.0, 0.0, -0.09), (0.0, 0.0, 0.5), (0.0, 0.015, 0.53), (0.0, 0.05, 0.55)], 0.013, sides=8)
    for z in (-0.06, 0.13, 0.4):
        s.box("cast_iron", (-0.012, -0.012, z), (0.06, 0.05, 0.03), bevel=0.004)
    # The arm that lifts the lock, by a link.
    s.bar("cast_iron", (0.0, 0.0, 0.0), (0.085, 0.02, 0.0), 0.03, 0.018, bevel=0.003)
    s.rod("cast_iron", [(0.08, 0.02, 0.0), (0.085, -0.05, 0.0)], 0.008, sides=6)
    # What is pulled: painted, for it to be found in the dark.
    s.rod("metal_red", [(0.0, 0.05, 0.55), (0.0, 0.24, 0.56)], 0.017, sides=8)
    s.lathe("metal_red", (0.0, 0.235, 0.56), (0, 1, 0), [(0.0, 0.017), (0.012, 0.029), (0.03, 0.03), (0.045, 0.018)], sides=10)
    return s


def hose():
    s = Part("train_hose")
    s.lathe("cast_iron", (-0.05, 0.0, 0.0), (1, 0, 0), [(0.0, 0.03), (0.05, 0.03), (0.055, 0.024), (0.09, 0.024)], sides=10)
    s.rod("metal_red", [(-0.02, 0.025, 0.0), (-0.02, 0.05, 0.0), (0.03, 0.06, 0.0)], 0.007, sides=6)
    line = [(0.03 + 0.4 * t / 8, -0.05 * math.sin(math.pi * t / 8), 0.0) for t in range(9)]
    s.rod("rubber", line, 0.021, sides=8)
    for x in (0.045, 0.405):
        s.lathe("worn_steel", (x, -0.008, 0.0), (1, 0, 0), [(0.0, 0.0245), (0.02, 0.0245)], sides=10)
    # Its head: a palm of brass, which turns onto the other's.
    s.lathe("brass", (0.43, 0.0, 0.0), (1, 0, 0), [(-0.01, 0.026), (0.02, 0.03), (0.035, 0.02)], sides=10)
    s.box("brass", (0.485, 0.0, 0.012), (0.09, 0.075, 0.032), bevel=0.01)
    s.lathe("rubber", (0.49, 0.0, 0.028), (0, 0, 1), [(0.0, 0.022), (0.006, 0.02)], sides=12, stands=True)
    return s


def chain():
    s = Part("train_chain")
    long, wide, thick = 0.088, 0.03, 0.0085
    for k in range(4):
        x = 0.012 + k * (long - 2.4 * thick)
        ring = []
        for i in range(13):
            a = math.tau * i / 12
            along = (long / 2 - wide) * (1 if math.cos(a) >= 0 else -1) + wide * math.cos(a)
            across = wide * math.sin(a) * 0.72
            ring.append((x + long / 2 + along, across, 0.0) if k % 2 else (x + long / 2 + along, 0.0, across))
        s.rod("cast_iron", ring, thick, sides=6)
    x = 0.012 + 4 * (long - 2.4 * thick)
    hook = [(x, 0.0, 0.0), (x + 0.04, 0.0, 0.0)]
    for i in range(9):
        a = math.pi * (0.5 - i / 7.2)
        hook.append((x + 0.075 + 0.036 * math.cos(a), -0.036 + 0.036 * math.sin(a), 0.0))
    s.rod("cast_iron", hook, 0.0115, sides=7)
    return s


FIXTURES = {
    "train_uncoupler": uncoupler,
    "train_hose": hose,
    "train_chain": chain,
}
