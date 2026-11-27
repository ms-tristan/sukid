#!/usr/bin/env python3
"""Writes the font of the gamepad symbols: PlayStation's face buttons, the D-pad, the left stick,
Start and Select (Nintendo's plus and minus too).

The interface's fonts don't have them all. This one is drawn here, from polygons: deterministic,
standard library only, and free of third-party licences.
"""

import math
import struct
from pathlib import Path

OUTPUT = Path(__file__).resolve().parent.parent / "crates/client/assets/fonts/SukidButtons.ttf"

# Font units. The symbols are about as tall as the capitals of the body font.
EM = 1000
ADVANCE = 760
CENTER = (380, 350)
RADIUS = 320
STROKE = 95
ASCENT, DESCENT = 1000, -200


def regular(sides, radius, start, center=CENTER):
    """A regular polygon, clockwise (as TrueType wants outer contours)."""
    return [
        (
            round(center[0] + radius * math.cos(start - i * math.tau / sides)),
            round(center[1] + radius * math.sin(start - i * math.tau / sides)),
        )
        for i in range(sides)
    ]


def ring(sides, outer, inner, start, center=CENTER):
    # The inner contour runs the other way round: it's a hole.
    return [regular(sides, outer, start, center), regular(sides, inner, start, center)[::-1]]


def cross():
    """A plus sign, turned by 45 degrees."""
    arm, half = RADIUS * 1.08, STROKE / 2
    plus = [
        (-half, arm), (half, arm), (half, half), (arm, half), (arm, -half), (half, -half),
        (half, -arm), (-half, -arm), (-half, -half), (-arm, -half), (-arm, half), (-half, half),
    ]
    turn = math.cos(math.pi / 4)
    return [[
        (round(CENTER[0] + (x - y) * turn), round(CENTER[1] + (x + y) * turn)) for x, y in plus
    ]]


def rect(left, bottom, right, top):
    """A rectangle, clockwise."""
    return [(left, bottom), (left, top), (right, top), (right, bottom)]


def plus(arm, half):
    outline = [
        (-half, arm), (half, arm), (half, half), (arm, half), (arm, -half), (half, -half),
        (half, -arm), (-half, -arm), (-half, -half), (-arm, -half), (-arm, half), (-half, half),
    ]
    return [(CENTER[0] + x, CENTER[1] + y) for x, y in outline]


def round_button(*mark):
    """A round button with a mark in it: Nintendo's plus and minus."""
    return ring(32, RADIUS * 1.15, RADIUS * 1.15 - 75, math.pi / 2) + list(mark)


# In the order of their code points, as the character map needs.
GLYPHS = {
    # Circled plus and circled minus.
    0x2295: round_button(plus(190, 48)),
    0x2296: round_button(rect(CENTER[0] - 190, CENTER[1] - 48, CENTER[0] + 190, CENTER[1] + 48)),
    # White square.
    0x25A1: ring(4, RADIUS * 1.2, RADIUS * 1.2 - STROKE * math.sqrt(2), 3 * math.pi / 4),
    # White rectangle: PlayStation's Select.
    0x25AD: [rect(60, 220, 700, 480), rect(150, 300, 610, 400)[::-1]],
    # White up-pointing triangle: its center is lower than the others', to look centered.
    0x25B3: ring(3, RADIUS * 1.2, RADIUS * 1.2 - STROKE * 2, math.pi / 2, (380, 285)),
    # Fisheye: the left stick.
    0x25C9: ring(32, RADIUS, RADIUS - 80, math.pi / 2) + [regular(32, 130, math.pi / 2)],
    # White circle.
    0x25CB: ring(32, RADIUS, RADIUS - STROKE, math.pi / 2),
    # Three bars: Start, or Menu.
    0x2630: [rect(90, bottom, 670, bottom + 95) for bottom in (115, 305, 495)],
    # Multiplication X.
    0x2715: cross(),
    # Heavy cross: the D-pad.
    0x271A: [plus(RADIUS, 115)],
    # Two joined squares: Xbox's View.
    0x29C9: [
        rect(80, 40, 500, 460),
        rect(165, 125, 415, 375)[::-1],
        rect(250, 545, 680, 630),
        rect(595, 215, 680, 545),
    ],
}


def glyph(contours):
    points = [point for contour in contours for point in contour]
    xs, ys = [x for x, _ in points], [y for _, y in points]
    data = struct.pack(">5h", len(contours), min(xs), min(ys), max(xs), max(ys))
    end = -1
    for contour in contours:
        end += len(contour)
        data += struct.pack(">H", end)
    data += struct.pack(">H", 0)  # No instructions.
    data += bytes([0x01]) * len(points)  # On the curve, coordinates as signed words.
    for values in (xs, ys):
        previous = 0
        for value in values:
            data += struct.pack(">h", value - previous)
            previous = value
    return data + b"\0" * (-len(data) % 4), len(points)


def character_map():
    """Format 4: one segment per character, and the mandatory last one."""
    codes = list(GLYPHS) + [0xFFFF]
    count = len(codes)
    power = 2 ** int(math.log2(count))
    deltas = [(index + 1 - code) % 0x10000 for index, code in enumerate(GLYPHS)] + [1]
    body = struct.pack(">4H", count * 2, power * 2, int(math.log2(power)), (count - power) * 2)
    body += struct.pack(f">{count}H", *codes) + struct.pack(">H", 0)
    body += struct.pack(f">{count}H", *codes)
    body += struct.pack(f">{count}H", *deltas) + struct.pack(f">{count}H", *[0] * count)
    subtable = struct.pack(">3H", 4, len(body) + 6, 0) + body
    return struct.pack(">4HI", 0, 1, 3, 1, 12) + subtable


def names():
    strings = {1: "Sukid Buttons", 2: "Regular", 4: "Sukid Buttons", 6: "SukidButtons"}
    records, storage = b"", b""
    for name, text in strings.items():
        encoded = text.encode("utf-16-be")
        records += struct.pack(">6H", 3, 1, 0x409, name, len(encoded), len(storage))
        storage += encoded
    return struct.pack(">3H", 0, len(strings), 6 + len(records)) + records + storage


def checksum(data):
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) & 0xFFFFFFFF


def font():
    # Glyph 0 stands for missing characters: left blank.
    glyf, locations, most_points = b"", [0, 0], 0
    most_contours = max(len(contours) for contours in GLYPHS.values())
    for contours in GLYPHS.values():
        data, points = glyph(contours)
        glyf += data
        locations.append(len(glyf))
        most_points = max(most_points, points)
    count = len(GLYPHS) + 1
    tables = {
        b"OS/2": struct.pack(
            ">HhHHH11h10s4I4sHHHhhhHH",
            1, ADVANCE, 400, 5, 0,
            650, 600, 0, 75, 650, 600, 0, 350, 50, 300, 0,
            b"\0" * 10, 0, 0, 0, 0, b"SUKD", 0x40, min(GLYPHS), max(GLYPHS),
            ASCENT, DESCENT, 0, ASCENT, -DESCENT,
        ) + struct.pack(">2I", 1, 0),
        b"cmap": character_map(),
        b"glyf": glyf,
        b"head": struct.pack(
            ">4I2H2q4h2H3h",
            0x00010000, 0x00010000, 0, 0x5F0F3CF5, 0x000B, EM, 0, 0,
            0, DESCENT, ADVANCE, ASCENT, 0, 8, 2, 1, 0,
        ),
        b"hhea": struct.pack(
            ">I3hH11hH",
            0x00010000, ASCENT, DESCENT, 0, ADVANCE, 0, 0, ADVANCE, 1, 0, 0, 0, 0, 0, 0, 0, count,
        ),
        b"hmtx": struct.pack(">Hh", ADVANCE, 0) * count,
        b"loca": struct.pack(f">{len(locations)}I", *locations),
        b"maxp": struct.pack(
            ">IH13H", 0x00010000, count, most_points, most_contours, 0, 0, 2, *[0] * 8
        ),
        b"name": names(),
        b"post": struct.pack(">2I2h5I", 0x00030000, 0, -100, 50, 0, 0, 0, 0, 0),
    }
    power = 2 ** int(math.log2(len(tables)))
    header = struct.pack(
        ">I4H", 0x00010000, len(tables), power * 16, int(math.log2(power)),
        (len(tables) - power) * 16,
    )
    offset = len(header) + 16 * len(tables)
    directory, body, head_at = b"", b"", 0
    for tag, data in tables.items():
        if tag == b"head":
            head_at = offset
        directory += struct.pack(">4s3I", tag, checksum(data), offset, len(data))
        padded = data + b"\0" * (-len(data) % 4)
        body += padded
        offset += len(padded)
    result = bytearray(header + directory + body)
    adjustment = (0xB1B0AFBA - checksum(bytes(result))) & 0xFFFFFFFF
    result[head_at + 8 : head_at + 12] = struct.pack(">I", adjustment)
    return bytes(result)


if __name__ == "__main__":
    OUTPUT.write_bytes(font())
    print(f"wrote {OUTPUT}")
