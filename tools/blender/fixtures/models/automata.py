"""The merchant and the automata of its car (see merchant.py), piece by piece, and the government's telephones.

A piece is drawn around what it turns about, and the client's `game/merchant.rs` puts them together: the merchant
is a tram clerk of clockwork, half a figure on a brass pole behind its counter, its head too big, its jaw
hung from it, its hands at the end of lazy tongs. There are three of each of its heads and torsos: the first one,
the same mended after it was shot, and the one sent instead of it.
"""

import math

import bpy

from kit import MODELS
from shapes import Part

LINK = 0.27  # a bar of its tongs
LOOKS = 3


def part(name):
    return Part(f"train_merchant_{name}")


def torso(look):
    """From its waist, facing z: a tram clerk's coat, buttoned up, on a pole."""

    def drawn():
        s = part(f"torso_{look}")
        # The pole it is on, its cogs seen where a belly would be.
        s.lathe("brass", (0, -0.12, 0), (0, 1, 0), [(0.0, 0.17), (0.03, 0.17), (0.05, 0.05), (0.24, 0.045)], sides=12, stands=True)
        for y, radius in ((-0.03, 0.09), (0.02, 0.06)):
            s.lathe("worn_steel", (0.03, y, 0.03), (0, 1, 0), [(0.0, radius), (0.018, radius)], sides=9)
        s.ball("serge", (0, 0.27, 0), (0.2, 0.25, 0.145), 14, 10)
        s.ball("serge", (0, 0.24, 0.03), (0.135, 0.225, 0.13), 12, 8)
        # Its lapels, over a shirt and a narrow tie; two rows of buttons.
        s.relief("paint_white", (0, 0.29, 0.125), [(-0.05, 0.16), (0.0, 0.0), (0.05, 0.16)], 0.026)
        s.relief("leather" if look < 2 else "enamel_green", (0, 0.29, 0.135), [(-0.012, 0.155), (-0.015, 0.05), (0.0, 0.02), (0.015, 0.05), (0.012, 0.155)], 0.022)
        for e in (-1, 1):
            s.relief("lacquer", (0, 0.29, 0.13), [(e * x, y) for x, y in ((0.0, 0.0), (0.06, 0.075), (0.105, 0.09), (0.075, 0.17), (0.05, 0.16))], 0.026)
            s.lathe("serge", (e * 0.19, 0.42, 0), (e, 0.35, 0), [(-0.06, 0.05), (0.0, 0.078), (0.05, 0.06), (0.065, 0.0)], sides=9)
            # Tabs on its shoulders, one button each.
            s.box("lacquer", (e * 0.155, 0.485, 0.0), (0.12, 0.012, 0.055), 0.004, along=(e, -0.35, 0))
            s.ball("brass", (e * 0.115, 0.506, 0.0), (0.01, 0.01, 0.01), 6, 4)
            for k in range(4):
                # It has lost one.
                if (e, k) != (1, 1) or look == 2:
                    s.ball("brass", (e * 0.052, 0.075 + 0.062 * k, 0.148 + 0.008 * (k in (1, 2, 3))), (0.013, 0.013, 0.008), 7, 4)
        s.lathe("paint_white", (0, 0.45, 0.0), (0, 1, 0), [(0.0, 0.085), (0.055, 0.074)], sides=10)
        s.lathe("brass", (0, 0.5, 0), (0, 1, 0), [(0.0, 0.03), (0.09, 0.03)], sides=8)
        # The strap of its satchel, and the state's badge on its breast.
        s.rod("leather", [(-0.13, 0.485, 0.06), (-0.1, 0.4, 0.135), (0.0, 0.24, 0.168), (0.105, 0.1, 0.125), (0.15, 0.03, 0.05)], [0.012, 0.014, 0.014, 0.014, 0.012], sides=4)
        s.box("leather", (0.2, -0.01, 0.06), (0.07, 0.12, 0.12), 0.012)
        s.box("brass", (0.2, 0.0, 0.123), (0.03, 0.025, 0.008), 0.002)
        s.lathe("gilt", (0.115, 0.345, 0.113), (0.35, 0, 1), [(0.0, 0.024), (0.01, 0.02)], sides=8)
        s.lathe("enamel_red", (0.118, 0.345, 0.122), (0.35, 0, 1), [(0.0, 0.011), (0.004, 0.009)], sides=6)
        if look == 1:
            # Where it was shot: a plate riveted over it.
            s.box("worn_steel", (-0.075, 0.2, 0.15), (0.13, 0.15, 0.03), 0.008, up=(0.1, 1, -0.1))
            for dx, dy in ((-0.05, -0.06), (0.05, -0.06), (-0.05, 0.06), (0.05, 0.06)):
                s.rivet((-0.075 + dx, 0.2 + dy, 0.163), (0, 0, 1), 0.01)
        return s

    return drawn


def head(look):
    """From its neck, facing z: a painted face, crazed all over."""

    def drawn():
        s = part(f"head_{look}")
        skin = ("porcelain", "porcelain", "worn_steel")[look]
        s.ball(skin, (0, 0.2, 0), (0.135, 0.18, 0.14), 14, 10)
        # The cut its jaw hangs in, down from the corners of its mouth, dark within.
        s.box("soot", (0, 0.085, 0.085), (0.13, 0.09, 0.1), 0.0)
        s.box("enamel_cream", (0, 0.118, 0.127), (0.1, 0.022, 0.02), 0.003)
        for e in (-1, 1):
            # Sockets, for the eyes to roll in.
            s.lathe("soot", (e * 0.056, 0.232, 0.115), (e * 0.12, 0.02, 1), [(0.0, 0.043), (0.012, 0.042)], sides=12, stands=True)
            s.lathe(skin, (e * 0.056, 0.232, 0.112), (e * 0.12, 0.02, 1), [(0.0, 0.052), (0.024, 0.047), (0.02, 0.039)], sides=12, ends=False)
            s.rod("lacquer", [(e * 0.022, 0.288, 0.136), (e * 0.06, 0.305, 0.13), (e * 0.105, 0.285, 0.108)], [0.007, 0.012, 0.004], sides=5)
            s.ball(skin, (e * 0.14, 0.2, -0.005), (0.018, 0.045, 0.032), 7, 5)
            # Its moustache, one end of it broken off.
            full = e < 0 or look != 1
            curl = [(e * 0.006, 0.143, 0.15), (e * 0.045, 0.133, 0.148), (e * 0.085, 0.122, 0.134), (e * 0.115, 0.126, 0.118)]
            s.rod("lacquer", curl if full else curl[:3], [0.012, 0.019, 0.014, 0.004] if full else [0.012, 0.019, 0.013], sides=5)
        s.lathe(skin, (0, 0.215, 0.125), (0, -0.28, 1), [(0.0, 0.026), (0.035, 0.03), (0.075, 0.022), (0.09, 0.0)], sides=8)
        (cap, hair, eyeshade)[look](s)
        if look == 1:
            # Mended: half of its brow is a plate, bolted on.
            s.ball("worn_steel", (0.013, 0.206, 0.0), (0.131, 0.182, 0.1405), 12, 8)
            for x, y, z in ((0.1, 0.3, 0.085), (0.125, 0.17, 0.06), (0.06, 0.345, 0.08)):
                s.rivet((x, y, z), (x, y - 0.2, z), 0.011)
        if look == 2:
            # The one they sent instead: a face of tin, a monocle.
            s.lathe("brass", (0.056, 0.232, 0.135), (0.12, 0.02, 1), [(0.0, 0.05), (0.012, 0.05), (0.012, 0.043), (0.0, 0.043)], sides=14, closed=True)
            for x, y in ((-0.11, 0.13), (0.11, 0.13)):
                s.rivet((x, y, 0.098), (x * 6, 0, 1), 0.01)
        return s

    return drawn


def hair(s):
    """Hair painted on, parted on its left; at its temples, what the paint has left."""
    s.ball("lacquer", (0, 0.232, -0.026), (0.139, 0.165, 0.137), 14, 9)
    s.rod("porcelain", [(0.05, 0.352, 0.074), (0.054, 0.394, 0.0), (0.05, 0.372, -0.09)], 0.005, sides=4)


def visor(s, mat, low, reach):
    """A peak over its eyes, from its brow at `low`."""
    out = [(0.13 * math.cos(math.pi + a * math.pi / 8), reach * math.sin(math.pi + a * math.pi / 8)) for a in range(9)]
    s.relief(mat, (0, low, 0.085), out, 0.01, up=(0, 0.35, -1))


def cap(s):
    """A tram conductor's, flat, its badge the state's."""
    hair(s)
    s.lathe("serge", (0, 0.312, -0.008), (0, 1, -0.06), [(0.0, 0.141), (0.055, 0.146), (0.07, 0.172), (0.09, 0.176), (0.105, 0.15), (0.11, 0.0)], sides=18)
    s.lathe("lacquer", (0, 0.314, -0.008), (0, 1, -0.06), [(0.0, 0.1425), (0.032, 0.1455)], sides=18, ends=False)
    visor(s, "lacquer", 0.318, 0.085)
    s.rod("brass", [(-0.115, 0.326, 0.085), (-0.06, 0.322, 0.13), (0.0, 0.32, 0.142), (0.06, 0.322, 0.13), (0.115, 0.326, 0.085)], 0.005, sides=4)
    s.lathe("gilt", (0, 0.372, 0.142), (0, 0.1, 1), [(0.0, 0.024), (0.01, 0.019)], sides=8)
    s.lathe("enamel_red", (0, 0.373, 0.151), (0, 0.1, 1), [(0.0, 0.011), (0.004, 0.009)], sides=6)


def eyeshade(s):
    """A clerk's, of green celluloid, on its band."""
    s.lathe("leather", (0, 0.292, 0.0), (0, 1, -0.12), [(0.0, 0.132), (0.03, 0.127)], sides=16, ends=False)
    visor(s, "enamel_green", 0.302, 0.11)


def jaw():
    """Its jaw, from its hinges."""
    s = part("jaw")
    s.box("porcelain", (0, -0.05, 0.125), (0.108, 0.075, 0.05), 0.018, taper=1.0)
    s.box("porcelain", (0, -0.075, 0.07), (0.1, 0.03, 0.09), 0.01)
    s.box("enamel_cream", (0, -0.008, 0.132), (0.09, 0.02, 0.018), 0.003)
    s.rod("lacquer", [(0, -0.075, 0.145), (0, -0.115, 0.15), (0.006, -0.15, 0.142)], [0.02, 0.013, 0.003], sides=5)
    return s


def eye():
    """A glass eye, looking along z."""
    s = part("eye")
    s.ball("paint_white", (0, 0, 0), (0.036, 0.036, 0.036), 10, 7)
    s.lathe("enamel_green", (0, 0, 0.0315), (0, 0, 1), [(0.0, 0.0175), (0.003, 0.015)], sides=10, stands=True)
    s.lathe("lacquer", (0, 0, 0.0345), (0, 0, 1), [(0.0, 0.0095), (0.002, 0.008)], sides=8, stands=True)
    return s


def sleeve():
    """From its shoulder to its elbow, along x."""
    s = part("sleeve")
    s.lathe("serge", (0, 0, 0), (1, 0, 0), [(-0.02, 0.05), (0.03, 0.066), (0.16, 0.054), (0.25, 0.048)], sides=9)
    s.lathe("lacquer", (0.24, 0, 0), (1, 0, 0), [(0.0, 0.056), (0.03, 0.058)], sides=10)
    s.lathe("brass", (0.27, 0, -0.035), (0, 0, 1), [(0.0, 0.034), (0.07, 0.034)], sides=10)
    return s


def link():
    """A bar of its tongs, riveted at its middle and its ends."""
    s = part("link")
    s.box("brass", (0, 0, 0), (LINK, 0.018, 0.006), 0.0)
    for x in (-LINK / 2 + 0.008, 0.0, LINK / 2 - 0.008):
        s.lathe("worn_steel", (x, 0, 0.003), (0, 0, 1), [(0.0, 0.011), (0.005, 0.007)], sides=6, stands=True)
    return s


def hand():
    """A glove full of clockwork at the end of its cuff, from its wrist along x, its palm down."""
    s = part("hand")
    s.lathe("serge", (-0.05, 0, 0), (1, 0, 0), [(0.0, 0.062), (0.055, 0.056)], sides=10)
    s.lathe("paint_white", (-0.005, 0, 0), (1, 0, 0), [(0.0, 0.043), (0.03, 0.04)], sides=9)
    s.ball("enamel_cream", (0.07, 0, 0), (0.055, 0.026, 0.047), 9, 6)
    for k in range(4):
        z = -0.036 + 0.024 * k
        long = 0.05 + 0.008 * (k in (1, 2))
        s.rod("enamel_cream", [(0.105, 0.004, z), (0.105 + long * 0.75, 0.002, z * 1.12), (0.105 + long * 1.25, -0.02, z * 1.15), (0.105 + long * 1.3, -0.045, z * 1.15)],
              [0.0125, 0.012, 0.011, 0.008], sides=6)
    s.rod("enamel_cream", [(0.05, -0.008, 0.035), (0.085, -0.025, 0.06), (0.115, -0.045, 0.05)], [0.014, 0.0135, 0.009], sides=6)
    return s


def lever():
    """What it brings its car along with, from its pivot, upright."""
    s = part("lever")
    s.lathe("cast_iron", (0, 0, -0.05), (0, 0, 1), [(0.0, 0.05), (0.1, 0.05)], sides=12)
    s.bar("cast_iron", (0, -0.1, 0), (0, 0.5, 0), 0.035, 0.022, up=(1, 0, 0), taper=0.7)
    s.rod("rosewood", [(0, 0.48, 0), (0, 0.52, 0), (0, 0.62, 0), (0, 0.65, 0)], [0.017, 0.024, 0.02, 0.01], sides=8)
    return s


def player():
    """Who rings on its pillars, from its feet, facing z: a conductor no higher than a hand, a bell before it."""
    s = part("player")
    s.lathe("brass", (0, 0, 0), (0, 1, 0), [(0.0, 0.05), (0.012, 0.05), (0.016, 0.03)], sides=10, stands=True)
    for e in (-1, 1):
        s.rod("lacquer", [(e * 0.02, 0.015, 0.0), (e * 0.02, 0.1, 0.0)], 0.017, sides=6)
    s.lathe("serge", (0, 0.08, 0), (0, 1, 0), [(0.0, 0.05), (0.07, 0.042), (0.14, 0.05), (0.165, 0.025)], sides=9)
    for k in range(3):
        s.ball("brass", (0, 0.13 + 0.03 * k, 0.045), (0.005, 0.005, 0.004), 5, 3)
    s.ball("porcelain", (0, 0.285, 0), (0.042, 0.048, 0.043), 9, 6)
    s.lathe("serge", (0, 0.31, 0), (0, 1, 0), [(0.0, 0.044), (0.016, 0.046), (0.022, 0.056), (0.034, 0.055), (0.038, 0.0)], sides=10)
    s.relief("lacquer", (0, 0.312, 0.028), [(0.04 * math.cos(math.pi + a * math.pi / 5), 0.03 * math.sin(math.pi + a * math.pi / 5)) for a in range(6)], 0.004, up=(0, 0.3, -1))
    for e in (-1, 1):
        s.ball("lacquer", (e * 0.016, 0.29, 0.039), (0.007, 0.009, 0.006), 5, 4)
    s.rod("lacquer", [(-0.02, 0.266, 0.038), (0.0, 0.27, 0.043), (0.02, 0.266, 0.038)], 0.005, sides=4)
    # Its bell, on its stem.
    s.rod("brass", [(0, 0.01, 0.04), (0, 0.02, 0.11), (0, 0.16, 0.115)], 0.006, sides=5)
    s.lathe("brass", (0, 0.168, 0.115), (0, -1, 0), [(0.0, 0.008), (0.006, 0.022), (0.026, 0.036), (0.044, 0.045), (0.052, 0.056), (0.046, 0.044)], sides=12)
    return s


def stick():
    """An arm of those, from its shoulder along z, its hammer."""
    s = part("stick")
    s.rod("serge", [(0, 0, 0), (0, -0.045, 0.035)], 0.014, sides=5)
    s.ball("porcelain", (0, -0.047, 0.04), (0.012, 0.012, 0.012), 6, 4)
    s.rod("brass", [(0, -0.045, 0.035), (0, -0.05, 0.12)], 0.0045, sides=4)
    s.lathe("worn_steel", (0, -0.062, 0.12), (0, 1, 0), [(0.0, 0.009), (0.026, 0.009)], sides=6)
    return s


def bird():
    """The bird of the cage, from its perch, facing z."""
    s = part("bird")
    s.ball("enamel_green", (0, 0.055, -0.005), (0.032, 0.045, 0.042), 8, 6, up=(0, 1, -0.4))
    s.ball("enamel_green", (0, 0.11, 0.02), (0.024, 0.024, 0.026), 7, 5)
    s.lathe("gilt", (0, 0.108, 0.042), (0, -0.15, 1), [(0.0, 0.009), (0.024, 0.0)], sides=5, stands=True)
    s.box("enamel_red", (0, 0.03, -0.06), (0.03, 0.01, 0.075), 0.002, up=(0, 1, 0.5))
    for e in (-1, 1):
        s.ball("gilt", (e * 0.03, 0.06, -0.012), (0.008, 0.03, 0.036), 6, 4)
        s.ball("lacquer", (e * 0.021, 0.116, 0.03), (0.005, 0.005, 0.005), 4, 3)
    return s


def orrery():
    """The worlds round their sun, from where it hangs, one arm too few."""
    s = part("orrery")
    s.rod("brass", [(0, 0, 0), (0, -0.2, 0)], 0.007, sides=5)
    s.ball("gilt", (0, -0.2, 0), (0.05, 0.05, 0.05), 10, 7)
    for turn, reach, y, size, mat in ((0.3, 0.13, -0.17, 0.018, "worn_steel"), (2.6, 0.2, -0.21, 0.027, "enamel_green"), (4.4, 0.27, -0.15, 0.034, "enamel_red")):
        x, z = reach * math.cos(turn), reach * math.sin(turn)
        s.rod("brass", [(0, y, 0), (x, y, z), (x, y + 0.035, z)], 0.004, sides=4)
        s.ball(mat, (x, y + 0.05, z), (size,) * 3, 8, 6)
        if size > 0.03:
            s.lathe("gilt", (x, y + 0.05, z), (0.25, 1, 0), [(-0.002, 0.045), (0.002, 0.058)], sides=12)
    return s


def barrel():
    """The pinned barrel of its organ, turning about x."""
    import random

    s = part("barrel")
    dice = random.Random("tune")
    s.lathe("rosewood", (-0.78, 0, 0), (1, 0, 0), [(0.0, 0.13), (1.56, 0.13)], sides=16)
    for x in (-0.78, -0.26, 0.26, 0.76):
        s.lathe("brass", (x, 0, 0), (1, 0, 0), [(0.0, 0.134), (0.02, 0.134)], sides=16, ends=False)
    for k in range(70):
        x, turn = -0.72 + 0.06 * dice.randrange(25), math.tau * dice.randrange(24) / 24
        s.box("gilt", (x, 0.136 * math.cos(turn), 0.136 * math.sin(turn)), (0.022, 0.014, 0.008), 0.0, up=(0, math.cos(turn), math.sin(turn)))
    return s


def pendulum():
    """The clock's, from what it swings about, and its hands stay where they were."""
    s = part("pendulum")
    s.rod("brass", [(0, 0, 0), (0, -0.3, 0)], 0.005, sides=4)
    s.lathe("gilt", (0, -0.31, -0.006), (0, 0, 1), [(0.0, 0.04), (0.006, 0.042), (0.012, 0.036)], sides=12)
    return s


def monkey():
    """One with cymbals, from under it, facing z."""
    s = part("monkey")
    s.ball("leather", (0, 0.08, 0), (0.065, 0.085, 0.055), 9, 6)
    s.ball("enamel_red", (0, 0.1, 0.006), (0.066, 0.06, 0.056), 9, 6)
    s.ball("leather", (0, 0.2, 0.005), (0.052, 0.05, 0.048), 9, 6)
    s.ball("porcelain", (0, 0.188, 0.035), (0.035, 0.03, 0.025), 8, 5)
    s.lathe("enamel_red", (0, 0.235, 0), (0, 1, 0), [(0.0, 0.03), (0.035, 0.024)], sides=9)
    for e in (-1, 1):
        s.ball("leather", (e * 0.055, 0.21, 0), (0.018, 0.02, 0.008), 6, 4)
        s.ball("bulb", (e * 0.018, 0.212, 0.048), (0.009, 0.01, 0.006), 6, 4)
        s.rod("leather", [(e * 0.035, 0.02, 0.02), (e * 0.055, 0.015, 0.08)], [0.024, 0.014], sides=6)
    return s


def cymbal():
    """An arm of its, from its shoulder along z, its cymbal at the end of it, facing x."""
    s = part("cymbal")
    s.rod("leather", [(0, 0, 0), (0, -0.01, 0.075)], [0.018, 0.013], sides=6)
    s.lathe("brass", (0, -0.01, 0.095), (1, 0, 0), [(-0.004, 0.055), (0.002, 0.052), (0.004, 0.02), (0.012, 0.012)], sides=12)
    return s


def dancer():
    """The dancer of the music box, from the middle of its lid."""
    s = part("dancer")
    s.box("rosewood", (0, 0.03, 0), (0.15, 0.06, 0.12), 0.006)
    s.box("gilt", (0, 0.062, 0), (0.156, 0.008, 0.126), 0.002)
    s.rod("enamel_cream", [(0, 0.066, 0), (0, 0.15, 0)], 0.007, sides=5)
    s.rod("enamel_cream", [(0, 0.135, 0), (0.05, 0.145, 0.02), (0.02, 0.1, 0.01)], 0.007, sides=5)
    s.lathe("enamel_red", (0, 0.15, 0), (0, 1, 0), [(0.0, 0.055), (0.012, 0.05), (0.022, 0.016)], sides=12)
    s.lathe("porcelain", (0, 0.17, 0), (0, 1, 0), [(0.0, 0.014), (0.045, 0.017), (0.055, 0.008)], sides=7)
    s.ball("porcelain", (0, 0.245, 0), (0.016, 0.019, 0.017), 7, 5)
    s.ball("lacquer", (0, 0.257, -0.005), (0.017, 0.014, 0.017), 7, 4)
    for e in (-1, 1):
        s.rod("porcelain", [(e * 0.015, 0.215, 0), (e * 0.05, 0.25, 0.008), (e * 0.018, 0.295, 0.01)], 0.005, sides=4)
    return s


def wheel():
    """A flywheel of what drives it all, about z."""
    s = part("wheel")
    s.lathe("cast_iron", (0, 0, -0.02), (0, 0, 1), [(0.0, 0.4), (0.04, 0.4), (0.04, 0.34), (0.0, 0.34)], sides=24, closed=True)
    s.lathe("brass", (0, 0, -0.04), (0, 0, 1), [(0.0, 0.05), (0.08, 0.05)], sides=10)
    for k in range(5):
        turn = math.tau * k / 5
        s.bar("enamel_red", (0.04 * math.cos(turn), 0.04 * math.sin(turn), 0), (0.35 * math.cos(turn), 0.35 * math.sin(turn), 0), 0.04, 0.02,
              up=(-math.sin(turn), math.cos(turn), 0), taper=0.7)
    return s


def cog():
    """A cogwheel, about z."""
    from .merchant import cog as draw

    s = part("cog")
    draw(s, "brass", (0, 0, -0.015), 0.2, 16, 0.03)
    return s


def tag():
    """The ticket of a price, from where it stands, facing z: what is written on it is the client's."""
    s = part("tag")
    s.box("enamel_cream", (0, 0.05, 0), (0.17, 0.09, 0.006), 0.0)
    s.box("gilt", (0, 0.004, 0), (0.18, 0.012, 0.016), 0.003)
    return s


def digit(figure):
    """A figure of a price, in the game's own letters (Anton), around its middle, facing z."""

    def drawn():
        s = part(f"digit_{figure}")
        curve = bpy.data.curves.new("digit", type="FONT")
        curve.font = bpy.data.fonts.load(str(MODELS.parents[1] / "fonts" / "Anton-Regular.ttf"), check_existing=True)
        curve.body, curve.size, curve.resolution_u, curve.align_x, curve.align_y = str(figure), 0.082, 2, "CENTER", "CENTER"
        thing = bpy.data.objects.new("digit", curve)
        bpy.context.scene.collection.objects.link(thing)
        mesh = thing.evaluated_get(bpy.context.evaluated_depsgraph_get()).to_mesh()
        s.copied("lacquer", [tuple(vertex.co) for vertex in mesh.vertices], [tuple(face.vertices) for face in mesh.polygons])
        bpy.data.objects.remove(thing)
        return s

    return drawn


def cord():
    """A meter of a telephone's cord, down from its top."""
    s = part("cord")
    s.rod("rubber", [(0, 0, 0), (0, -0.5, 0), (0, -1, 0)], 0.006, sides=4)
    return s


def stamp():
    """What it stamps every sale with, from the middle of its foot."""
    s = part("stamp")
    s.lathe("rosewood", (0, 0, 0), (0, 1, 0), [(0.0, 0.045), (0.02, 0.045), (0.03, 0.016), (0.08, 0.014), (0.1, 0.026), (0.125, 0.018), (0.13, 0.0)], sides=10)
    s.lathe("enamel_red", (0, 0, 0), (0, 1, 0), [(-0.006, 0.043), (0.0, 0.043)], sides=10)
    return s


def telephone():
    """A government telephone, from its middle, facing z: a cabinet as high as who calls."""
    from .merchant import emblem

    s = Part("train_telephone")
    s.box("rosewood", (0, -0.02, -0.04), (0.5, 1.68, 0.28), 0.014)
    s.box("rosewood", (0, -0.85, -0.02), (0.56, 0.1, 0.34), 0.012)
    s.box("rosewood", (0, 0.83, -0.02), (0.56, 0.05, 0.34), 0.012)
    s.relief("rosewood", (0, 0.855, -0.16), [(-0.26, 0.0), (0.26, 0.0), (0.16, 0.05), (0.0, 0.075), (-0.16, 0.05)], 0.26)
    # Its bells, over its mouthpiece: the face everyone saw in them.
    for e in (-1, 1):
        s.lathe("brass", (e * 0.095, 0.62, 0.1), (0, 0, 1), [(0.0, 0.012), (0.02, 0.014), (0.022, 0.07), (0.05, 0.055), (0.062, 0.0)], sides=14)
    s.rod("worn_steel", [(0, 0.5, 0.11), (0, 0.6, 0.125)], 0.005, sides=4)
    s.ball("brass", (0, 0.62, 0.125), (0.014, 0.014, 0.014), 6, 4)
    s.box("rosewood", (0, 0.36, 0.11), (0.26, 0.24, 0.05), 0.012)
    s.lathe("lacquer", (0, 0.37, 0.13), (0, -0.05, 1), [(0.0, 0.03), (0.06, 0.026), (0.09, 0.05), (0.1, 0.055), (0.09, 0.04)], sides=12)
    s.lathe("brass", (0, 0.37, 0.128), (0, 0, 1), [(0.0, 0.06), (0.01, 0.055)], sides=14, stands=True)
    # Its dial, whose only number is the government's.
    s.lathe("brass", (0, 0.1, 0.1), (0, 0, 1), [(0.0, 0.1), (0.012, 0.098)], sides=18, stands=True)
    s.lathe("enamel_cream", (0, 0.1, 0.112), (0, 0, 1), [(0.0, 0.088), (0.006, 0.086)], sides=18, stands=True)
    for k in range(8):
        turn = 0.7 + math.tau * k / 10
        s.lathe("lacquer", (0.062 * math.cos(turn), 0.1 + 0.062 * math.sin(turn), 0.117), (0, 0, 1), [(0.0, 0.013), (0.002, 0.013)], sides=7, stands=True)
    s.lathe("enamel_red", (0, 0.1, 0.117), (0, 0, 1), [(0.0, 0.028), (0.006, 0.024)], sides=10, stands=True)
    # The shelf to lean on, the panel under it with the state's arms.
    s.box("rosewood", (0, -0.1, 0.12), (0.5, 0.03, 0.14), 0.008)
    s.box("enamel_red", (0, -0.45, 0.095), (0.4, 0.56, 0.02), 0.004)
    emblem(s, (0, -0.44, 0.106), 0.17)
    # The hook of its receiver, on the side of it, and the crank on the other.
    s.rod("brass", [(-0.25, 0.4, 0.02), (-0.29, 0.4, 0.02), (-0.3, 0.42, 0.02)], 0.009, sides=6)
    for e in (-1, 1):
        s.rod("brass", [(-0.29, 0.4, 0.02), (-0.292, 0.4, 0.02 + e * 0.03), (-0.292, 0.425, 0.02 + e * 0.035)], 0.007, sides=5)
    s.rod("brass", [(0.25, 0.3, 0.0), (0.29, 0.3, 0.0), (0.29, 0.2, 0.0), (0.33, 0.2, 0.0)], 0.009, sides=6)
    s.lathe("lacquer", (0.3, 0.2, 0.0), (1, 0, 0), [(0.0, 0.014), (0.05, 0.016)], sides=8)
    # Its lamp, for who looks for it in the dark, on a swan's neck.
    s.rod("brass", [(0, 0.87, 0.02), (0, 0.9, 0.1), (0, 0.89, 0.18), (0, 0.86, 0.2)], 0.008, sides=5)
    s.lathe("enamel_green", (0, 0.87, 0.2), (0, -1, 0.1), [(0.0, 0.016), (0.02, 0.03), (0.055, 0.08), (0.062, 0.08), (0.03, 0.03)], sides=12, ends=False)
    s.lathe("bulb", (0, 0.845, 0.203), (0, -1, 0.1), [(0.0, 0.014), (0.02, 0.024), (0.04, 0.0)], sides=8, stands=True)
    return s


def receiver():
    """Its receiver, hung by its cord from the hook, down."""
    s = Part("train_receiver")
    s.lathe("lacquer", (0, 0, 0), (0, -1, 0), [(0.0, 0.006), (0.02, 0.016), (0.13, 0.019), (0.15, 0.035), (0.175, 0.04), (0.18, 0.032)], sides=10)
    s.lathe("brass", (0, 0, 0), (0, -1, 0), [(0.125, 0.0215), (0.14, 0.0215)], sides=10, ends=False)
    return s


def drawings():
    pieces = {f"torso_{look}": torso(look) for look in range(LOOKS)} | {f"head_{look}": head(look) for look in range(LOOKS)}
    for piece in (jaw, eye, sleeve, link, hand, lever, player, stick, bird, orrery, barrel, pendulum, monkey, cymbal, dancer, wheel, cog, tag, cord, stamp):
        pieces[piece.__name__] = piece
    pieces |= {f"digit_{figure}": digit(figure) for figure in range(10)}
    return {f"train_merchant_{name}": drawn for name, drawn in pieces.items()} | {"train_telephone": telephone, "train_receiver": receiver}


FIXTURES = drawings()
