#!/usr/bin/env python3
"""Generates the world's textures into crates/client/assets/textures/.

They imitate the textures of PS2-era games: small (128 or 256 px), seamlessly tiling, with at most
256 colors each (the console stored most textures as 8-bit palettes). They're drawn from scratch
(noise, cells, courses of blocks), so they're original and free of any licence. The output is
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


def blob(u, v):
    # A blob shadow, multiplied with the ground: dark in the middle, white (no effect) at the edge.
    t = min(1.0, max(0.0, (math.hypot(u - 0.5, v - 0.5) * 2 - 0.35) / 0.6))
    value = 0.30 + 0.70 * t * t * (3 - 2 * t)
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


def blood(u, v):
    # A splash of blood on the ground: a ragged pool with drops thrown around it, dark red and
    # glossy in the middle. Transparent around: it's cut out along its edge.
    x, y = u - 0.5, v - 0.5
    angle = math.atan2(y, x)
    ragged = 0.22 + 0.07 * math.sin(5 * angle + 1.3) + 0.04 * math.sin(11 * angle) + 0.05 * (
        fbm(191, u, v, 4) - 0.5
    )
    distance = math.hypot(x, y)
    drops = [(0.18, 0.21, 0.045), (0.8, 0.3, 0.035), (0.75, 0.82, 0.05), (0.27, 0.78, 0.03),
             (0.9, 0.62, 0.025), (0.5, 0.1, 0.03)]
    in_drop = any(math.hypot(u - dx, v - dy) < r for dx, dy, r in drops)
    if distance > ragged and not in_drop:
        return (0.0, 0.0, 0.0, 0.0)
    gloss = max(0.0, 1.0 - distance / 0.2) * 0.25
    red = 0.5 + 0.2 * fbm(193, u, v, 6) + gloss
    return (red, 0.05 + gloss * 0.3, 0.05 + gloss * 0.3, 1.0)


def smoke(u, v):
    # A puff of smoke: a soft, lumpy ball, light so that its color tints it, fading to transparent.
    r = math.hypot(u - 0.5, v - 0.5) * 2
    lumps = fbm(201, u, v, 4, octaves=3)
    density = max(0.0, 1.0 - r) ** 1.3 * (0.55 + 0.9 * lumps)
    alpha = min(0.85, density)
    light = 0.8 + 0.2 * (1 - v) * lumps
    return (light, light, light, alpha)


def flash(u, v):
    # A muzzle flash, seen from the front: a white-hot core and a few uneven spikes, black (no
    # effect when added) around. Coloured by its tint.
    x, y = u - 0.5, v - 0.5
    r = math.hypot(x, y) * 2
    angle = math.atan2(y, x)
    spikes = 0.5 + 0.5 * math.cos(5 * angle + 0.4) ** 8 + 0.35 * math.cos(3 * angle + 1.7) ** 12
    reach = 0.35 + 0.6 * spikes
    star = max(0.0, 1.0 - r / reach) ** 1.5
    core = math.exp(-r * r * 30)
    value = min(1.0, star * 0.85 + core)
    return (value, value, value, 1.0)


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


TEXTURES = [
    ("stone", stone, 128, 128),
    ("plaster", plaster, 128, 128),
    ("wood", wood, 128, 128),
    ("planks", planks, 128, 128),
    ("slate", slate, 128, 128),
    ("tile", tile, 128, 128),
    ("cobbles", cobbles, 128, 128),
    ("flagstones", flagstones, 128, 128),
    ("foliage", foliage, 128, 128),
    ("dirt", dirt, 128, 128),
    ("sand", sand, 128, 128),
    ("bark", bark, 64, 64),
    ("iron", iron, 64, 64),
    ("canvas", canvas, 64, 64),
    ("window", window, 64, 64),
    ("water", water, 128, 128),
    ("clouds", clouds, 256, 128),
    ("glow", glow, 64, 64),
    ("blob", blob, 32, 32),
    ("fur", fur, 64, 64),
    ("feathers", feathers, 64, 64),
    ("hand", hand, 128, 128),
    ("blood", blood, 64, 64),
    ("smoke", smoke, 64, 64),
    ("flash", flash, 64, 64),
    ("scorch", scorch, 64, 64),
]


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
    for name, function, width, height in TEXTURES:
        pixels = render(function, width, height)
        path = OUTPUT / f"{name}.png"
        write_png(path, width, height, pixels)
        colors = len(set(pixels))
        print(f"{path.relative_to(OUTPUT.parent.parent.parent.parent)}: {width}x{height}, {colors} colors")


if __name__ == "__main__":
    main()
