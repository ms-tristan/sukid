#!/usr/bin/env python3
"""Generates the world's textures into crates/client/assets/textures/.

They imitate the textures of PS2-era games: small (128 or 256 px), seamlessly tiling, with at most
256 colors each (the console stored most textures as 8-bit palettes). Most are drawn from scratch
(noise, cells, courses of blocks); the world's main surfaces are photographs instead
(`tools/textures/sources/`, public domain: see its SOURCES.md), graded to the colour their drawn
version had, so that the materials tinting them keep their look. The output is
deterministic: running this again produces the same files. Only the Python standard library is
needed:

    python3 tools/generate_textures.py

To use other textures, replace the PNG files (RGBA or RGB, power-of-two sizes tile best). How many
meters a texture covers in the city is set in crates/client/src/game/textures.rs.
"""

import math
import random
import struct
import zlib
from pathlib import Path

OUTPUT = Path(__file__).resolve().parent.parent / "crates" / "client" / "assets" / "textures"
SOURCES = Path(__file__).resolve().parent / "textures" / "sources"
PALETTE_SIZE = 256


# --- Noise that tiles ---------------------------------------------------------------------------------


def lattice(seed, x, y, period_x, period_y):
    """A random value in [0, 1) for each integer point, repeating every `period` points."""
    x %= period_x
    y %= period_y
    h = (x * 374761393 + y * 668265263 + seed * 2147483647) & 0xFFFFFFFF
    h = ((h ^ (h >> 13)) * 1274126177) & 0xFFFFFFFF
    return ((h ^ (h >> 16)) & 0xFFFFFF) / float(0x1000000)


def value_noise(seed, u, v, cells_x, cells_y):
    """Smooth noise over the unit square (u, v in [0, 1)), tiling, with `cells` features per side."""
    x, y = u * cells_x, v * cells_y
    ix, iy = math.floor(x), math.floor(y)
    fx, fy = x - ix, y - iy
    sx, sy = fx * fx * (3 - 2 * fx), fy * fy * (3 - 2 * fy)
    a = lattice(seed, ix, iy, cells_x, cells_y)
    b = lattice(seed, ix + 1, iy, cells_x, cells_y)
    c = lattice(seed, ix, iy + 1, cells_x, cells_y)
    d = lattice(seed, ix + 1, iy + 1, cells_x, cells_y)
    return (a + (b - a) * sx) + ((c + (d - c) * sx) - (a + (b - a) * sx)) * sy


def fbm(seed, u, v, cells, octaves=4, aspect=1):
    """Several octaves of noise, in [0, 1]: blotches with finer grain on top."""
    total, amplitude, norm = 0.0, 1.0, 0.0
    for octave in range(octaves):
        total += amplitude * value_noise(seed + octave * 31, u, v, cells * aspect, cells)
        norm += amplitude
        amplitude *= 0.5
        cells *= 2
    return total / norm


def cells(seed, u, v, count_x, count_y, jitter=0.8):
    """Tiling Voronoi cells: (distance to the nearest border in cell units, id of the cell)."""
    x, y = u * count_x, v * count_y
    ix, iy = math.floor(x), math.floor(y)
    best, second, best_id = 9.0, 9.0, 0
    for j in (-1, 0, 1):
        for i in (-1, 0, 1):
            cx, cy = ix + i, iy + j
            px = cx + 0.5 + (lattice(seed, cx, cy, count_x, count_y) - 0.5) * jitter
            py = cy + 0.5 + (lattice(seed + 7, cx, cy, count_x, count_y) - 0.5) * jitter
            d = math.hypot(px - x, py - y)
            if d < best:
                second, best = best, d
                best_id = (cx % count_x) + (cy % count_y) * count_x
            elif d < second:
                second = d
    return (second - best) / 2, best_id


def courses(seed, u, v, rows, min_length, max_length, stagger=True):
    """Courses of blocks (bricks, slates, planks): (distance to the nearest joint in pixels of
    the unit square, id of the block). Each course is cut into blocks of random lengths that add
    up to the full width, so it tiles."""
    row = min(int(v * rows), rows - 1)
    rng = random.Random(seed * 1000 + row)
    edges, x = [0.0], 0.0
    while True:
        x += rng.uniform(min_length, max_length)
        if x > 1.0 - min_length * 0.7:
            break
        edges.append(x)
    offset = rng.random() if stagger else 0.0
    shifted = (u + offset) % 1.0
    index = 0
    for k, edge in enumerate(edges):
        if shifted >= edge:
            index = k
    right = edges[index + 1] if index + 1 < len(edges) else 1.0
    dx = min(shifted - edges[index], right - shifted)
    dy = min(v * rows - row, row + 1 - v * rows) / rows
    return min(dx, dy), row * 64 + index


def shade(seed, block_id):
    """A random shade for a block, in [0, 1)."""
    return lattice(seed, block_id, block_id * 7 + 3, 1 << 20, 1 << 20)


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def scale(color, factor):
    return tuple(c * factor for c in color)


def joint(distance, width):
    """1 in a joint of `width` (in the same units as `distance`), fading to 0 just outside."""
    return max(0.0, min(1.0, (width - distance) / (width * 0.5) + 1.0)) if distance < width * 1.5 else 0.0


# --- The textures --------------------------------------------------------------------------------------
# Each function takes (u, v) in [0, 1) and returns (r, g, b) or (r, g, b, a), components in [0, 1].


def stone(u, v):
    # Courses of dressed blocks: 2 m across, four courses of 50 cm.
    d, block = courses(11, u, v, rows=4, min_length=0.22, max_length=0.48)
    base = mix((0.62, 0.59, 0.55), (0.74, 0.70, 0.64), shade(11, block))
    grain = fbm(12, u, v, 8)
    color = scale(base, 0.82 + 0.3 * grain)
    chips = fbm(13, u, v, 32, octaves=2)
    if chips > 0.72:
        color = scale(color, 0.85)
    return mix(color, (0.30, 0.28, 0.26), joint(d, 0.008))


def plaster(u, v):
    # Neutral and light: the city tints it in five colors.
    blotch = fbm(21, u, v, 4)
    grain = value_noise(22, u, v, 64, 64)
    streak = fbm(23, u, v * 0.2, 12, octaves=2)
    tone = 0.80 + 0.12 * blotch + 0.05 * grain - 0.06 * max(0.0, streak - 0.55) * 4
    return (tone * 1.0, tone * 0.98, tone * 0.95)


def wood(u, v):
    # Dark timber, grain along u.
    grain = fbm(31, u, v, 6, octaves=3, aspect=1)
    lines = 0.5 + 0.5 * math.sin((v * 40 + grain * 6) * math.pi)
    color = mix((0.24, 0.16, 0.10), (0.36, 0.24, 0.15), 0.6 * lines + 0.4 * grain)
    return color


def planks(u, v):
    # Lighter boards with gaps, for crates and barrels.
    d, board = courses(41, u, v, rows=4, min_length=0.45, max_length=1.0)
    base = mix((0.58, 0.42, 0.26), (0.70, 0.52, 0.32), shade(41, board))
    grain = fbm(42 + board, u * 0.25, v, 8, octaves=3)
    lines = 0.5 + 0.5 * math.sin((v * 64 + grain * 5) * math.pi)
    color = scale(base, 0.85 + 0.2 * lines)
    return mix(color, (0.18, 0.12, 0.08), joint(d, 0.01))


def slate(u, v):
    d, piece = courses(51, u, v, rows=6, min_length=0.12, max_length=0.24)
    base = mix((0.27, 0.30, 0.36), (0.38, 0.41, 0.47), shade(51, piece))
    # The lower edge of each slate catches the light.
    row_position = (v * 6) % 1.0
    color = scale(base, 0.85 + 0.25 * row_position + 0.1 * fbm(52, u, v, 16, octaves=2))
    return mix(color, (0.10, 0.11, 0.13), joint(d, 0.009))


def tile(u, v):
    d, piece = courses(61, u, v, rows=8, min_length=0.1, max_length=0.13)
    base = mix((0.58, 0.29, 0.19), (0.72, 0.40, 0.25), shade(61, piece))
    row_position = (v * 8) % 1.0
    # Rounded tiles: lighter in their middle.
    across = 0.5 + 0.5 * math.cos(((u * 9) % 1.0) * 2 * math.pi)
    color = scale(base, 0.75 + 0.3 * row_position + 0.1 * across)
    color = scale(color, 0.9 + 0.2 * fbm(62, u, v, 8, octaves=2))
    return mix(color, (0.22, 0.10, 0.07), joint(d, 0.008))


def cobbles(u, v):
    d, cobble = cells(71, u, v, 10, 10)
    base = mix((0.42, 0.40, 0.38), (0.60, 0.56, 0.52), shade(71, cobble))
    # Domed: darker towards the joints.
    dome = min(1.0, d * 4)
    color = scale(base, 0.7 + 0.3 * dome + 0.1 * fbm(72, u, v, 16, octaves=2))
    return mix(color, (0.20, 0.19, 0.18), joint(d, 0.06))


def flagstones(u, v):
    d, slab = courses(81, u, v, rows=4, min_length=0.2, max_length=0.4)
    base = mix((0.48, 0.47, 0.45), (0.60, 0.58, 0.55), shade(81, slab))
    color = scale(base, 0.82 + 0.25 * fbm(82, u, v, 8))
    worn = fbm(83, u, v, 4, octaves=2)
    color = scale(color, 0.92 + 0.1 * worn)
    return mix(color, (0.25, 0.24, 0.23), joint(d, 0.007))


def foliage(u, v):
    clumps = fbm(91, u, v, 6)
    leaves = value_noise(92, u, v, 48, 48)
    t = max(0.0, min(1.0, clumps * 1.4 - 0.2 + 0.25 * leaves))
    return mix((0.10, 0.17, 0.07), (0.34, 0.46, 0.18), t)


def dirt(u, v):
    clods = fbm(111, u, v, 7)
    grit = value_noise(112, u, v, 40, 40)
    t = max(0.0, min(1.0, clods * 1.3 - 0.15 + 0.3 * grit))
    return mix((0.25, 0.17, 0.10), (0.46, 0.33, 0.20), t)


def sand(u, v):
    ripples = fbm(121, u * 1.0, v * 0.35, 9, octaves=3)
    grains = value_noise(122, u, v, 56, 56)
    t = max(0.0, min(1.0, ripples * 1.2 - 0.1 + 0.2 * grains))
    return mix((0.66, 0.57, 0.38), (0.84, 0.76, 0.54), t)


def bark(u, v):
    streaks = fbm(101, u * 1.0, v * 0.15, 16, octaves=3)
    color = mix((0.20, 0.16, 0.12), (0.40, 0.34, 0.27), streaks)
    return scale(color, 0.85 + 0.2 * value_noise(102, u, v, 32, 32))


def iron(u, v):
    base = 0.40 + 0.12 * fbm(111, u, v, 6)
    # Fine scratches along u.
    scratch = value_noise(112, u, v, 4, 96)
    tone = base + (0.08 if scratch > 0.85 else 0.0)
    return (tone * 0.96, tone * 0.98, tone * 1.02)


def canvas(u, v):
    # Woven, light: tinted by the city.
    weave = 0.5 + 0.25 * math.sin(u * 128 * math.pi) * math.sin(v * 128 * math.pi)
    folds = fbm(121, u, v, 3, octaves=2)
    tone = 0.72 + 0.12 * weave + 0.16 * folds
    return (tone, tone * 0.98, tone * 0.95)


def window(u, v):
    # Leaded panes: light glass in a dark lattice of diamonds, in a dark frame.
    du, dv = (u * 3) % 1.0, (v * 3) % 1.0
    diamond = abs(du - 0.5) + abs(dv - 0.5)
    lead = max(0.0, 1.0 - abs(diamond - 0.5) / 0.04)
    frame = 1.0 if min(u, 1 - u, v, 1 - v) < 0.05 else 0.0
    glass = 0.72 + 0.2 * fbm(131, u, v, 4, octaves=2) + 0.08 * (1 - v)
    dark = max(lead, frame)
    return mix((glass, glass, glass * 0.97), (0.12, 0.11, 0.10), dark)


def water(u, v):
    ripples = fbm(141, u, v, 6)
    fine = fbm(142, u, v, 24, octaves=2)
    t = ripples * 0.7 + fine * 0.3
    color = mix((0.16, 0.28, 0.32), (0.45, 0.62, 0.66), t)
    if fine > 0.68:
        color = mix(color, (0.85, 0.9, 0.9), 0.5)
    return color


def rapids(u, v):
    # Fast water seen from above: dark and cold, white streaks of foam drawn out along the flow
    # (u), and glints where it breaks.
    # Noise with more features across (v) than along (u): the axes swapped.
    body = fbm(661, v, u, 2, aspect=2)
    streaks = fbm(662, v, u, 4, octaves=3, aspect=4)
    color = mix((0.06, 0.11, 0.15), (0.2, 0.31, 0.37), body)
    foam = max(0.0, min(1.0, (streaks - 0.52) * 3.5))
    color = mix(color, (0.82, 0.88, 0.92), foam)
    if value_noise(663, u, v, 64, 64) > 0.95:
        color = mix(color, (0.95, 0.97, 1.0), 0.6)
    return color


def clouds(u, v):
    # Wide, flat streaks: tiles across u, and fades at the top and bottom of the image anyway.
    density = fbm(151, u, v, 4, octaves=5, aspect=2)
    alpha = max(0.0, min(1.0, (density - 0.45) * 3.2))
    light = 0.82 + 0.18 * (1 - v) * density
    return (light, light, light, alpha)


def glow(u, v):
    # A light's corona: a bright core in a wide halo, black (no effect when added) at the edge.
    r = min(1.0, math.hypot(u - 0.5, v - 0.5) * 2)
    core = math.exp(-r * r * 18)
    halo = math.exp(-r * r * 3.5) * 0.4
    value = min(1.0, (core + halo) * (1 - r))
    return (value, value, value, 1.0)


def fur(u, v):
    # A coat seen up close: fine streaks along the body, with faint tabby stripes across them. Light,
    # so that the creature's color tints it.
    grain = fbm(171, u, v, 4, octaves=3, aspect=4)
    stripes = 0.5 + 0.5 * math.sin(2 * math.pi * (4 * u + 0.8 * fbm(173, u, v, 3)))
    light = 0.78 + 0.22 * grain - 0.16 * stripes * stripes
    return (light, light, light)


def feathers(u, v):
    # Overlapping rows of small feathers, each a little darker towards its edge.
    distance, block = courses(181, u, v, 8, 0.1, 0.16)
    edge = min(1.0, distance * 40)
    light = (0.78 + 0.14 * shade(183, block)) * (0.82 + 0.18 * edge)
    return (light, light, light)


def capsule(px, py, ax, ay, bx, by, radius):
    """Signed distance from a point to a capsule from a to b (negative inside)."""
    dx, dy = bx - ax, by - ay
    t = max(0.0, min(1.0, ((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)))
    return math.hypot(px - ax - dx * t, py - ay - dy * t) - radius


def hand(u, v):
    # The hand of the "pet the cat" meme: a white cartoon hand inked in black, coming from the top
    # left, fingers flat and pointing down to the right, to pat what is under it. Transparent around.
    angle = math.radians(28)
    x = 0.5 + (u - 0.5) * math.cos(angle) + (v - 0.5) * math.sin(angle)
    y = 0.5 - (u - 0.5) * math.sin(angle) + (v - 0.5) * math.cos(angle)
    fingers = [
        capsule(x, y, 0.5, 0.33, 0.8, 0.33, 0.045),
        capsule(x, y, 0.5, 0.42, 0.84, 0.42, 0.045),
        capsule(x, y, 0.5, 0.51, 0.81, 0.51, 0.045),
        capsule(x, y, 0.5, 0.6, 0.75, 0.6, 0.042),
    ]
    thumb = capsule(x, y, 0.42, 0.33, 0.6, 0.2, 0.05)
    palm = math.hypot((x - 0.4) / 0.2, (y - 0.46) / 0.16) - 1.0
    palm *= 0.16
    wrist = capsule(x, y, -0.1, 0.46, 0.3, 0.46, 0.12)
    shapes = fingers + [thumb, palm, wrist]
    inside = min(shapes)
    ink = 0.022
    if inside > ink:
        return (0.0, 0.0, 0.0, 0.0)
    if inside > 0.0:
        return (0.05, 0.05, 0.06, 1.0)
    # The lines between the fingers, and around the thumb, inside the hand.
    if min(abs(d) for d in fingers + [thumb]) < ink * 0.45:
        return (0.12, 0.12, 0.14, 1.0)
    # A little shade towards the bottom of the fingers, as in the drawing.
    light = 1.0 - 0.12 * max(0.0, min(1.0, (y - 0.35) * 2.0))
    return (light, light, light * 0.98, 1.0)


def scattered(seed, count, near, far):
    """`count` drops thrown out from the middle of the unit square: (their direction, how far they are,
    a random number each), the same every time."""
    chance = random.Random(seed)
    return [(chance.uniform(0, 2 * math.pi), near + (far - near) * chance.random() ** 0.7, chance.random())
            for _ in range(count)]


POOL_DROPS = scattered(5, 34, 0.2, 0.47)


def blood(u, v):
    # A pool of blood on the ground: thick, its edge drawn in by surface tension and run out in a few
    # places, small round drops fallen around it. Nearly black where it is deep, a sheen on it.
    # Transparent around: it's cut out along its edge.
    x, y = u - 0.5, v - 0.5
    distance, angle = math.hypot(x, y), math.atan2(y, x)
    around = (0.5 + math.cos(angle) * 0.3, 0.5 + math.sin(angle) * 0.3)
    edge = 0.17 + 0.2 * (fbm(191, *around, 5, octaves=3) - 0.28)
    deep = 1.0 - distance / edge
    for turn, far, luck in POOL_DROPS:
        radius = 0.007 + 0.022 * luck ** 3
        deep = max(deep, 1.0 - math.hypot(x - math.cos(turn) * far, y - math.sin(turn) * far) / radius)
    if deep < 0.0:
        return (0.0, 0.0, 0.0, 0.0)
    red = 0.5 - 0.26 * min(1.0, deep * 1.6) + 0.06 * fbm(193, u, v, 6)
    sheen = 0.5 * max(0.0, fbm(195, u, v, 5) - 0.6) * min(1.0, deep * 3)
    return (red + sheen, 0.035 + sheen * 0.75, 0.03 + sheen * 0.75, 1.0)


SPATTER_DROPS = scattered(9, 74, 0.05, 0.46)


def spatter(u, v):
    # Blood thrown on a wall: drops drawn out the further they flew from the middle, and a few that
    # were heavy enough to run down. Transparent around, cut out along its edges.
    x, y = u - 0.5, v - 0.42
    inside = 1.0 - math.hypot(x, y) / (0.085 + 0.05 * fbm(197, u, v, 7))
    for index, (turn, far, luck) in enumerate(SPATTER_DROPS):
        far *= 0.9
        radius = 0.006 + 0.021 * luck ** 2 * (1.15 - far)
        ax, ay = math.cos(turn) * far, math.sin(turn) * far
        long = radius * (0.4 + 5.0 * far)
        tail = capsule(x, y, ax, ay, ax + math.cos(turn) * long + 1e-6, ay + math.sin(turn) * long, radius * 0.8)
        inside = max(inside, -tail / radius)
        if index % 9 == 0:
            run = capsule(x, y, ax, ay, ax + 1e-6, ay + 0.1 + 0.2 * luck, 0.006)
            inside = max(inside, -run / 0.006)
    if inside < 0.0:
        return (0.0, 0.0, 0.0, 0.0)
    red = 0.52 - 0.2 * min(1.0, inside * 1.5) + 0.08 * fbm(193, u, v, 6)
    return (red, 0.04, 0.035, 1.0)


def bullet_hole(u, v):
    # What a bullet leaves in a wall: the hole, the crater the plaster burst out of, pale and rough, lit
    # from above, and cracks running out of it. Cut out along its edge.
    x, y = u - 0.5, v - 0.5
    distance, angle = math.hypot(x, y), math.atan2(y, x)
    around = (0.5 + math.cos(angle) * 0.35, 0.5 + math.sin(angle) * 0.35)
    burst = 0.2 + 0.26 * (fbm(233, *around, 9, octaves=2) - 0.35)
    crack = min(abs(math.sin((angle - turn) / 2)) for turn in (0.4, 1.9, 3.1, 4.6, 5.5))
    if distance > burst and not (crack * distance < 0.006 and distance < burst + 0.17):
        return (0.0, 0.0, 0.0, 0.0)
    hole = 0.075 + 0.03 * (fbm(235, *around, 5) - 0.5)
    if distance < hole:
        return (0.02, 0.02, 0.02, 1.0)
    if distance > burst:
        return (0.12, 0.11, 0.1, 1.0)
    # The far side of the crater looks up, at the light.
    slope = (distance - hole) / (burst - hole)
    light = 0.62 + 0.3 * (y / distance) * (1 - slope * 0.4) + 0.3 * (fbm(237, u, v, 14, octaves=2) - 0.5)
    light *= 0.45 + 0.55 * min(1.0, slope * 2.2)
    return (light, light * 0.96, light * 0.9, 1.0)


def dent(u, v):
    # The same in sheet metal: a clean hole, its lip bent in and scraped bright, the paint gone round it.
    x, y = u - 0.5, v - 0.5
    distance, angle = math.hypot(x, y), math.atan2(y, x)
    edge = 0.27 + 0.07 * (fbm(239, 0.5 + math.cos(angle) * 0.3, 0.5 + math.sin(angle) * 0.3, 8) - 0.5)
    if distance > edge:
        return (0.0, 0.0, 0.0, 0.0)
    if distance < 0.12:
        return (0.02, 0.02, 0.025, 1.0)
    if distance < 0.19:
        light = 0.85 + 0.5 * y / distance * (1 if distance > 0.155 else -1)
        return (light, light, light, 1.0)
    return (0.3, 0.3, 0.32, 1.0)


def flake(u, v):
    # A snowflake as an eye out of focus sees it: a soft, uneven tuft, white, fading to transparent.
    x, y = u - 0.5, v - 0.5
    distance, angle = math.hypot(x, y) * 2, math.atan2(y, x)
    ragged = 0.72 + 0.2 * math.cos(3 * angle + 0.7) * math.cos(2 * angle) + 0.1 * math.cos(6 * angle)
    alpha = max(0.0, 1.0 - distance / ragged) ** 0.8
    return (1.0, 1.0, 1.0, min(1.0, alpha * 1.7))


def smoke(u, v):
    # A puff of smoke: a soft, lumpy ball, light so that its color tints it, fading to transparent.
    r = math.hypot(u - 0.5, v - 0.5) * 2
    lumps = fbm(201, u, v, 4, octaves=3)
    density = max(0.0, 1.0 - r) ** 1.3 * (0.55 + 0.9 * lumps)
    alpha = min(0.85, density)
    light = 0.8 + 0.2 * (1 - v) * lumps
    return (light, light, light, alpha)


FLASH_TONGUES = [(0.35, 1.0, 5), (1.52, 0.62, 9), (2.5, 0.94, 6), (3.75, 0.7, 7), (4.6, 0.98, 6), (5.55, 0.55, 10)]


def flash(u, v):
    # A muzzle flash, seen from the front: tongues of burning gas of uneven lengths out of a white-hot
    # core, torn at their ends, black (no effect when added) around. Coloured by its tint.
    x, y = u - 0.5, v - 0.5
    r = math.hypot(x, y) * 2
    angle = math.atan2(y, x)
    torn = 0.75 + 0.5 * fbm(207, u, v, 7, octaves=3)
    heat = 0.0
    for turn, long, narrow in FLASH_TONGUES:
        across = max(0.0, math.cos(angle - turn))
        reach = long * across ** (narrow * (0.35 + r))
        heat = max(heat, max(0.0, 1.0 - r / max(reach * torn, 1e-3)))
    core = math.exp(-r * r * 22)
    halo = 0.22 * math.exp(-r * r * 5) * max(0.0, 1 - r)
    value = min(1.0, heat ** 0.8 * 1.15 + core + halo)
    return (value, value, value, 1.0)


def fire(u, v):
    # A fire burning, in eight frames that loop (four a row, as `flames.rs` shows them): tongues
    # rising in a noise that scrolls up by one tile over the loop, white-hot at their foot, red at
    # their tips. Black (no effect when added) around.
    column, row = min(3, int(u * 4)), min(1, int(v * 2))
    x, h = u * 4 - column - 0.5, 1 - (v * 2 - row)
    turn = (row * 4 + column) / 8
    rising = (1 - h * 0.75 + turn) % 1.0
    sway = (fbm(221, 0.5, rising, 3, octaves=2) - 0.5) * 0.5 * h
    x += sway + (fbm(223, x + 0.5, rising, 5, octaves=2) - 0.5) * 0.34 * h ** 0.7
    half = 0.36 * (1 - h) ** 0.75 * (0.55 + 0.45 * min(1.0, h * 6))
    tongues = 0.2 + 1.25 * fbm(227, x + 0.5, rising, 4, octaves=3)
    heat = max(0.0, 1 - (abs(x) / max(half, 1e-3)) ** 2) * tongues * min(1.0, (1 - h) * 2.2)
    heat = min(1.0, heat * min(1.0, 0.25 + h * 9))
    return (min(1.0, heat * 2.3), min(1.0, max(0.0, heat * 1.5 - 0.36)) ** 1.15,
            min(1.0, max(0.0, heat * 1.6 - 0.95)), 1.0)


def scorch(u, v):
    # The mark a blast leaves on the ground: soot, darkest in the middle, ragged and streaked
    # outwards. Transparent around: it's cut out along its edge.
    x, y = u - 0.5, v - 0.5
    angle = math.atan2(y, x)
    distance = math.hypot(x, y)
    ragged = 0.34 + 0.03 * math.sin(5 * angle + 0.6) + 0.02 * math.sin(9 * angle) + 0.14 * (
        fbm(211, u, v, 6) - 0.5
    )
    if distance > ragged:
        return (0.0, 0.0, 0.0, 0.0)
    streaks = fbm(213, 0.5 + math.cos(angle) * 0.4, 0.5 + math.sin(angle) * 0.4, 12)
    light = 0.06 + 0.22 * (distance / ragged) ** 2 + 0.06 * streaks * distance / ragged
    return (light, light * 0.95, light * 0.9, 1.0)


# --- A Siberian settlement (the fixtures of tools/blender/fixtures) -----------------------------------


def concrete(u, v):
    # Cast concrete, neutral: blotches of curing, pores, the faint lines of the formwork boards
    # (3 m across, boards of 30 cm), and rust run down from the rebar here and there.
    blotch = fbm(301, u, v, 5)
    grain = value_noise(302, u, v, 96, 96)
    tone = 0.66 + 0.14 * blotch + 0.06 * grain
    board = (v * 10) % 1.0
    if board < 0.04:
        tone *= 0.9
    pores = value_noise(303, u, v, 48, 48)
    if pores > 0.86:
        tone *= 0.78
    stain = fbm(304, u * 0.3, v * 0.08, 10, octaves=2)
    color = (tone, tone * 0.99, tone * 0.97)
    if stain > 0.66:
        color = mix(color, (0.52, 0.42, 0.34), min(1.0, (stain - 0.66) * 5) * 0.5)
    return color


def bricks(u, v):
    # Courses of bricks (2 m across: 8 courses of 25 cm... a little bigger than life, for the
    # resolution), pale and neutral: the city tints them red or white (silicate bricks).
    d, brick = courses(311, u, v, rows=16, min_length=0.11, max_length=0.13)
    base = 0.78 + 0.16 * shade(311, brick)
    grain = fbm(312, u, v, 24, octaves=2)
    tone = base * (0.86 + 0.2 * grain)
    color = (tone, tone * 0.97, tone * 0.94)
    if fbm(313, u, v, 6) > 0.7:
        color = scale(color, 0.88)
    return mix(color, (0.55, 0.54, 0.52), joint(d, 0.006))


def snow(u, v):
    # Snow lying: soft undulations, blue in their hollows, a few sparkles.
    swell = fbm(321, u, v, 6)
    tone = 0.86 + 0.12 * swell
    color = (tone * 0.95, tone * 0.97, tone)
    sparkle = value_noise(322, u, v, 128, 128)
    if sparkle > 0.94:
        color = (1.0, 1.0, 1.0)
    return color


def asphalt(u, v):
    # Dark tarmac with pale grit, and a crack or two.
    grain = value_noise(331, u, v, 128, 128)
    tone = 0.2 + 0.08 * fbm(332, u, v, 6) + 0.05 * grain
    if value_noise(333, u, v, 96, 96) > 0.82:
        tone += 0.12
    d, _ = cells(334, u, v, 3, 3, jitter=1.0)
    if d < 0.008 and fbm(335, u, v, 3) > 0.62:
        tone *= 0.65
    return (tone, tone, tone * 1.02)


def paint(u, v):
    # Paint over steel or wood, neutral (tinted by the city): blotchy, scratched, chipped.
    tone = 0.8 + 0.1 * fbm(341, u, v, 5) + 0.04 * value_noise(342, u, v, 64, 64)
    color = (tone, tone, tone)
    scratch = abs(math.sin((u * 7 + v * 2 + fbm(343, u, v, 4) * 2) * math.pi))
    if scratch < 0.02:
        color = scale(color, 0.82)
    chip = fbm(344, u, v, 24, octaves=2)
    if chip > 0.8:
        color = mix(color, (0.32, 0.22, 0.16), 0.8)
    return color


def rust(u, v):
    blotch = fbm(351, u, v, 6)
    flake = value_noise(352, u, v, 64, 64)
    color = mix((0.36, 0.17, 0.08), (0.62, 0.32, 0.14), blotch)
    if flake > 0.8:
        color = scale(color, 0.7)
    return color


def corrugated(u, v):
    # Galvanised sheet: ridges along v, white rust on their crests.
    wave = 0.5 + 0.5 * math.sin(u * 20 * 2 * math.pi)
    tone = 0.62 + 0.24 * wave + 0.06 * fbm(361, u, v, 6)
    color = (tone, tone * 1.01, tone * 1.03)
    if fbm(362, u, v * 0.5, 8) > 0.7:
        color = mix(color, (0.5, 0.4, 0.32), 0.4)
    return color


def linoleum(u, v):
    # A Soviet linoleum imitating tiles: squares of two browns, worn lighter in places.
    cx, cy = int(u * 4), int(v * 4)
    light = (cx + cy) % 2 == 0
    base = (0.6, 0.42, 0.28) if light else (0.48, 0.32, 0.22)
    tone = 0.9 + 0.15 * fbm(371, u, v, 8)
    color = scale(base, tone)
    if ((u * 4) % 1.0 < 0.02) or ((v * 4) % 1.0 < 0.02):
        color = scale(color, 0.75)
    return color


def parquet(u, v):
    # Oak blocks in a basket weave: squares of three slats, turned a quarter each time.
    cx, cy = int(u * 4), int(v * 4)
    fx, fy = (u * 4) % 1.0, (v * 4) % 1.0
    across = fy if (cx + cy) % 2 == 0 else fx
    slat = int(across * 3)
    edge = min((across * 3) % 1.0, 1.0 - (across * 3) % 1.0)
    base = mix((0.52, 0.34, 0.18), (0.66, 0.46, 0.26), shade(381, cx * 31 + cy * 7 + slat))
    along = fx if (cx + cy) % 2 == 0 else fy
    grain = 0.5 + 0.5 * math.sin((along * 18 + fbm(382, u, v, 8) * 3) * math.pi)
    color = scale(base, 0.86 + 0.16 * grain)
    if edge < 0.04 or fx < 0.015 or fy < 0.015:
        color = scale(color, 0.62)
    return color


def wallpaper(u, v):
    # Beige paper with stripes of small flowers, a little faded.
    base = (0.82, 0.74, 0.58)
    stripe = (u * 6) % 1.0
    color = base
    if 0.45 < stripe < 0.55:
        color = (0.72, 0.62, 0.46)
    fx, fy = (u * 6) % 1.0, (v * 8) % 1.0
    if fy > 0.5:
        fx = (fx + 0.5) % 1.0
    r = math.hypot(fx - 0.5 if stripe < 0.45 or stripe > 0.55 else 9, (fy * 2) % 1.0 - 0.5)
    if r < 0.12:
        color = (0.62, 0.38, 0.3) if r > 0.05 else (0.82, 0.62, 0.3)
    return scale(color, 0.92 + 0.1 * fbm(391, u, v, 6))


def wallpaper_alt(u, v):
    # Pale green paper with a lattice of diamonds.
    base = (0.62, 0.7, 0.58)
    x, y = (u * 8) % 1.0, (v * 8) % 1.0
    diamond = abs(x - 0.5) + abs(y - 0.5)
    color = base
    if 0.42 < diamond < 0.48:
        color = (0.46, 0.54, 0.44)
    if diamond < 0.08:
        color = (0.8, 0.76, 0.6)
    return scale(color, 0.92 + 0.1 * fbm(401, u, v, 6))


def carpet(u, v):
    # A Soviet carpet: red field, a border, medallions of dark blue and cream.
    x, y = (u * 2) % 1.0, (v * 2) % 1.0
    dx, dy = abs(x - 0.5), abs(y - 0.5)
    ring = max(dx, dy)
    diamond = dx + dy
    color = (0.56, 0.1, 0.08)
    if ring > 0.46:
        color = (0.12, 0.1, 0.22)
    elif ring > 0.42:
        color = (0.82, 0.72, 0.52)
    elif diamond < 0.12:
        color = (0.82, 0.72, 0.52)
    elif diamond < 0.2:
        color = (0.12, 0.14, 0.3)
    elif 0.3 < diamond < 0.34:
        color = (0.86, 0.5, 0.2)
    weave = 0.9 + 0.12 * value_noise(411, u, v, 96, 96)
    return scale(color, weave)


def small_tiles(u, v):
    # Square tiles of 10 cm (1 m across), neutral: tinted white or terracotta.
    fx, fy = (u * 10) % 1.0, (v * 10) % 1.0
    tile_id = int(u * 10) + int(v * 10) * 10
    tone = 0.84 + 0.1 * shade(421, tile_id) + 0.04 * fbm(422, u, v, 16, octaves=2)
    color = (tone, tone, tone)
    if min(fx, fy, 1 - fx, 1 - fy) < 0.05:
        color = (0.55, 0.55, 0.54)
    return color


def glazed_tiles(u, v):
    # Long tiles standing on end, glazed, neutral: the metro's walls.
    tone = 0.86 + 0.06 * fbm(501, u, v, 8, octaves=2)
    return (tone, tone, tone * 0.98)


def marble(u, v):
    # Blocks of polished stone, neutral: a pillar's facing.
    tone = 0.74 + 0.14 * fbm(511, u, v, 5)
    return (tone, tone * 0.98, tone * 0.95)


def fabric(u, v):
    weave = 0.5 + 0.25 * math.sin(u * 128 * math.pi) * math.sin(v * 128 * math.pi)
    tone = 0.72 + 0.16 * weave + 0.1 * fbm(431, u, v, 6)
    return (tone, tone, tone)


def coal(u, v):
    d, lump = cells(441, u, v, 12, 12)
    tone = 0.08 + 0.08 * shade(441, lump) + 0.18 * max(0.0, 0.5 - d * 6) * shade(442, lump)
    return (tone, tone, tone * 1.05)


def needles(u, v):
    # Pine needles in tufts, dark green with lighter tips.
    d, tuft = cells(451, u, v, 9, 9, jitter=1.0)
    streak = 0.5 + 0.5 * math.sin((u * 3 + v) * 60 + shade(451, tuft) * 6)
    color = mix((0.06, 0.16, 0.1), (0.16, 0.3, 0.16), 0.5 * streak + 0.5 * shade(452, tuft))
    if d < 0.05:
        color = scale(color, 0.55)
    return color


def birch(u, v):
    # A birch's white bark, black dashes across it, darker scars.
    tone = 0.84 + 0.1 * fbm(461, u, v, 6)
    color = (tone, tone, tone * 0.97)
    dash = value_noise(462, u * 0.5, v, 8, 40)
    if dash > 0.78:
        color = (0.12, 0.11, 0.1)
    if fbm(463, u, v, 5) > 0.72:
        color = scale(color, 0.45)
    return color


def curtain(u, v):
    # Curtains drawn: folds hanging down, the weave of the cloth.
    fold = 0.5 + 0.5 * math.sin((u * 10 + 0.3 * fbm(471, u, v, 4)) * 2 * math.pi)
    tone = 0.62 + 0.3 * fold + 0.05 * value_noise(472, u, v, 64, 64)
    return (tone, tone * 0.96, tone * 0.9)


# --- Photographs ---------------------------------------------------------------------------------


def read_png(path):
    """The pixels of an 8-bit RGB PNG, not interlaced (how the sources are saved), from 0 to 1."""
    data = path.read_bytes()
    at, idat = 8, b""
    while at < len(data):
        length, kind = struct.unpack(">I4s", data[at:at + 8])
        body = data[at + 8:at + 8 + length]
        if kind == b"IHDR":
            width, height, depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", body)
            assert (depth, color_type, interlace) == (8, 2, 0), path
        elif kind == b"IDAT":
            idat += body
        at += 12 + length
    raw, stride, rows, previous = zlib.decompress(idat), width * 3, [], bytearray(width * 3)
    for y in range(height):
        kind, line = raw[y * (stride + 1)], bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for x in range(stride):
            a = line[x - 3] if x >= 3 else 0
            b = previous[x]
            c = previous[x - 3] if x >= 3 else 0
            if kind == 1:
                line[x] = (line[x] + a) & 255
            elif kind == 2:
                line[x] = (line[x] + b) & 255
            elif kind == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif kind == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[x] = (line[x] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        rows.append(line)
        previous = line
    return width, height, [[tuple(row[x * 3 + k] / 255 for k in range(3)) for x in range(width)] for row in rows]


def photo(name, drawn, saturation=0.5, contrast=1.0):
    """A photograph of `sources/` with the mean colour of the `drawn` texture it replaces: its light
    and shade (`contrast` times as strong) on that colour, and `saturation` of its own hues, so
    that a texture tinted by a material is still as light and as neutral as the material expects."""
    width, height, pixels = read_png(SOURCES / f"{name}.png")
    luma = lambda c: 0.299 * c[0] + 0.587 * c[1] + 0.114 * c[2]
    flat = [c for row in pixels for c in row]
    mean_luma = sum(map(luma, flat)) / len(flat)
    hue = [tuple(k / max(luma(c), 1e-3) for k in c) for c in flat]
    mean_hue = [sum(h[k] for h in hue) / len(hue) for k in range(3)]
    target = [0.0, 0.0, 0.0]
    # Drawn at a quarter of the size: a mean needs no more.
    across, down = width // 4, height // 4
    for y in range(down):
        for x in range(across):
            color = drawn((x + 0.5) / across, (y + 0.5) / down)
            for k in range(3):
                target[k] += color[k] / (across * down)

    def shade(u, v):
        i = min(int(v * height), height - 1) * width + min(int(u * width), width - 1)
        light = (max(luma(flat[i]), 1e-3) / mean_luma) ** contrast
        return tuple(target[k] * light * (hue[i][k] / mean_hue[k]) ** saturation for k in range(3))

    return shade


def spray():
    """A splat of spray paint, from a scanned splatter of `sources/` (dark where the paint is):
    white, so that each can's colour tints it, as opaque as the scan is dark, cut out along that."""
    width, height, pixels = read_png(SOURCES / "spray.png")

    def splat(u, v):
        r, g, b = pixels[min(int(v * height), height - 1)][min(int(u * width), width - 1)]
        return (1.0, 1.0, 1.0, 1.0 - (0.299 * r + 0.587 * g + 0.114 * b))

    return splat


TEXTURES = [
    ("stone", photo("stone", stone, saturation=0.4), 256, 256),
    ("plaster", photo("plaster", plaster, saturation=0.3, contrast=1.8), 256, 256),
    ("wood", photo("wood", wood, saturation=0.5), 256, 256),
    ("planks", photo("planks", planks, saturation=0.5), 256, 256),
    ("slate", photo("slate", slate, saturation=0.4), 256, 256),
    ("tile", photo("tile", tile, saturation=0.8), 256, 256),
    ("cobbles", photo("cobbles", cobbles, saturation=0.4), 256, 256),
    ("flagstones", photo("flagstones", flagstones, saturation=0.3), 256, 256),
    ("foliage", photo("foliage", foliage, saturation=0.6), 256, 256),
    ("dirt", photo("dirt", dirt, saturation=0.7), 256, 256),
    ("sand", photo("sand", sand, saturation=0.6), 256, 256),
    ("bark", photo("bark", bark, saturation=0.4), 128, 128),
    ("iron", photo("iron", iron, saturation=0.4), 128, 128),
    ("canvas", photo("canvas", canvas, saturation=0.15), 128, 128),
    ("window", window, 64, 64),
    ("water", water, 128, 128),
    ("rapids", rapids, 128, 128),
    ("clouds", clouds, 256, 128),
    ("glow", glow, 64, 64),
    ("fur", fur, 64, 64),
    ("feathers", feathers, 64, 64),
    ("hand", hand, 128, 128),
    ("blood", blood, 128, 128),
    ("spatter", spatter, 128, 128),
    ("bullet_hole", bullet_hole, 64, 64),
    ("dent", dent, 32, 32),
    ("flake", flake, 32, 32),
    ("smoke", smoke, 64, 64),
    ("flash", flash, 128, 128),
    ("fire", fire, 256, 256),
    ("scorch", scorch, 64, 64),
    ("spray", spray(), 64, 64),
    ("concrete", photo("concrete", concrete, saturation=0.3, contrast=0.55), 256, 256),
    ("bricks", photo("bricks", bricks, saturation=0.25), 256, 256),
    ("snow", photo("snow", snow, saturation=0.2), 256, 256),
    ("asphalt", photo("asphalt", asphalt, saturation=0.3, contrast=1.8), 256, 256),
    ("paint", photo("paint", paint, saturation=0.2, contrast=0.5), 256, 256),
    ("rust", photo("rust", rust, saturation=0.8), 128, 128),
    ("corrugated", photo("corrugated", corrugated, saturation=0.2), 128, 128),
    ("linoleum", photo("linoleum", linoleum, saturation=0.5), 256, 256),
    ("parquet", photo("parquet", parquet, saturation=0.5), 256, 256),
    ("wallpaper", photo("wallpaper", wallpaper, saturation=0.5), 256, 256),
    ("wallpaper_alt", photo("wallpaper_alt", wallpaper_alt, saturation=0.5), 256, 256),
    ("carpet", photo("carpet", carpet, saturation=0.5), 256, 256),
    ("small_tiles", photo("small_tiles", small_tiles, saturation=0.15, contrast=0.45), 256, 256),
    ("glazed_tiles", photo("glazed_tiles", glazed_tiles, saturation=0.3, contrast=0.8), 256, 256),
    ("marble", photo("marble", marble, saturation=0.4, contrast=1.3), 256, 256),
    ("fabric", photo("fabric", fabric, saturation=0.3), 128, 128),
    ("coal", photo("coal", coal, saturation=0.1, contrast=1.5), 128, 128),
    ("needles", photo("needles", needles, saturation=0.5), 128, 128),
    ("birch", photo("birch", birch, saturation=0.2), 128, 128),
    ("curtain", photo("curtain", curtain, saturation=0.3), 128, 128),
    # Never drawn: the colour each is graded to, a little lighter than its photograph, for lamps to colour.
    ("boards", photo("boards", lambda u, v: (0.46, 0.43, 0.39), saturation=0.8), 256, 256),
    ("cast_iron", photo("cast_iron", lambda u, v: (0.4, 0.27, 0.19), saturation=0.8), 256, 256),
    ("chipped_paint", photo("chipped_paint", lambda u, v: (0.3, 0.38, 0.27), saturation=0.9), 256, 256),
    # Neutral, tinted by what is painted or gilded.
    ("crackle", photo("crackle", lambda u, v: (0.74, 0.74, 0.73), saturation=0.25, contrast=0.6), 256, 256),
    ("rosewood", photo("rosewood", lambda u, v: (0.4, 0.17, 0.08), saturation=0.6), 256, 256),
]


# --- The ground of Kedrovy, which the map brings in its pack (crates/shared/maps/kedrovy_assets) ---


def snow_ground(u, v):
    # Snow lying deep: soft drifts shaped by the wind, a blue shade in their troughs.
    drift = fbm(601, u, v, 3, aspect=2)
    ridge = 0.5 + 0.5 * math.sin((v * 5 + drift * 3) * math.pi * 2)
    tone = 0.84 + 0.1 * drift + 0.04 * ridge
    color = (tone * 0.94, tone * 0.96, tone)
    if value_noise(602, u, v, 128, 128) > 0.95:
        color = (1.0, 1.0, 1.0)
    return color


def packed_snow(u, v):
    # The road: snow packed by tyres, two ruts darker and greyer, tarmac showing through in them.
    tone = 0.66 + 0.12 * fbm(611, u, v, 6)
    # Along u, as the road runs along x.
    rut = min(abs(v - 0.3), abs(v - 0.7))
    color = (tone, tone * 1.0, tone * 1.04)
    if rut < 0.07:
        wear = 1.0 - rut / 0.07
        color = mix(color, (0.32, 0.31, 0.32), 0.55 * wear * (0.6 + 0.4 * fbm(612, u, v, 12)))
    tread = math.sin(u * 160) > 0.6 and rut < 0.05
    if tread:
        color = scale(color, 0.85)
    return color


def ice(u, v):
    # River ice: dark blue-grey, cracks, a dusting of snow blown across it.
    tone = 0.36 + 0.1 * fbm(621, u, v, 4)
    color = (tone * 0.85, tone * 0.98, tone * 1.15)
    d, _ = cells(622, u, v, 4, 4, jitter=1.0)
    if d < 0.01:
        color = (0.75, 0.82, 0.88)
    dust = fbm(623, u * 0.6, v, 8)
    if dust > 0.55:
        color = mix(color, (0.86, 0.9, 0.95), min(1.0, (dust - 0.55) * 4))
    return color


def forest_snow(u, v):
    # Snow under the trees: thinner, needles and twigs fallen on it, the earth showing in places.
    tone = 0.78 + 0.1 * fbm(631, u, v, 5)
    color = (tone * 0.95, tone * 0.97, tone)
    if fbm(632, u, v, 6) > 0.68:
        color = mix(color, (0.3, 0.26, 0.22), 0.7)
    needle = value_noise(633, u, v, 96, 96)
    if needle > 0.88:
        color = (0.2, 0.24, 0.16)
    return color


TERRAIN = [
    ("snow_ground", photo("snow_ground", snow_ground, saturation=0.2), 128, 128),
    ("packed_snow", photo("packed_snow", packed_snow, saturation=0.2), 128, 128),
    ("ice", photo("ice", ice, saturation=0.3), 128, 128),
    ("forest_snow", photo("forest_snow", forest_snow, saturation=0.2), 128, 128),
]
TERRAIN_OUTPUT = Path(__file__).resolve().parent.parent / "crates" / "shared" / "maps" / "kedrovy_assets"


# --- Palette and PNG -----------------------------------------------------------------------------------


def to_byte(value):
    return max(0, min(255, int(round(value * 255))))


def quantize(pixels):
    """Limits the image to PALETTE_SIZE colors: the most common colors (at 6 bits per channel)
    become the palette, and every pixel takes the nearest of them."""
    key = lambda p: tuple(c >> 2 for c in p)
    counts = {}
    for p in pixels:
        counts[key(p)] = counts.get(key(p), 0) + 1
    if len(counts) <= PALETTE_SIZE:
        palette = list(counts)
    else:
        palette = sorted(counts, key=lambda k: (-counts[k], k))[:PALETTE_SIZE]
    nearest = {}
    for k in counts:
        nearest[k] = min(palette, key=lambda q: sum((a - b) ** 2 for a, b in zip(k, q)))
    expand = lambda k: tuple((c << 2) | (c >> 4) for c in k)
    return [expand(nearest[key(p)]) for p in pixels]


def write_png(path, width, height, pixels):
    """An 8-bit RGBA PNG."""
    rows = b"".join(
        b"\x00" + bytes(c for p in pixels[y * width:(y + 1) * width] for c in p)
        for y in range(height)
    )

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)

    header = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
    png += chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")
    path.write_bytes(png)


def render(function, width, height):
    pixels = []
    for y in range(height):
        for x in range(width):
            color = function((x + 0.5) / width, (y + 0.5) / height)
            if len(color) == 3:
                color = (*color, 1.0)
            pixels.append(tuple(to_byte(c) for c in color))
    return quantize(pixels)


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    TERRAIN_OUTPUT.mkdir(parents=True, exist_ok=True)
    jobs = [(OUTPUT, *t) for t in TEXTURES] + [(TERRAIN_OUTPUT, *t) for t in TERRAIN]
    for folder, name, function, width, height in jobs:
        pixels = render(function, width, height)
        path = folder / f"{name}.png"
        write_png(path, width, height, pixels)
        colors = len(set(pixels))
        print(f"{path.relative_to(OUTPUT.parent.parent.parent.parent)}: {width}x{height}, {colors} colors")


if __name__ == "__main__":
    main()
