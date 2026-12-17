#!/usr/bin/env python3
"""Generates the game's sound effects into crates/client/assets/sounds/.

The sounds are synthesized (sine sweeps and filtered noise), so they're original and free of any
licence. They're given the grain of PS2-era sound: 22 kHz samples, a short reverb on the world's
sounds (like the console's hardware reverb), and a round trip through PS-ADPCM ("VAG"), the
console's 4-bit sample compression. Each sound of the world also gets a variant in `tunnel/`,
through the longer, darker reverb of a metro tunnel, which the game plays underground. The output is deterministic: running this again produces the
same files. Only the Python standard library is needed:

    python3 tools/generate_sounds.py

To use other sounds, replace the WAV files (any sample rate, mono or stereo, 16-bit PCM).
"""

import math
import random
import struct
import wave
from pathlib import Path

SAMPLE_RATE = 22_050
OUTPUT = Path(__file__).resolve().parent.parent / "crates" / "client" / "assets" / "sounds"


def envelope(t, duration, attack=0.003, decay=None):
    """Fades in over `attack` seconds, then decays exponentially (or linearly to the end)."""
    if t < attack:
        return t / attack
    if decay is not None:
        level = math.exp(-(t - attack) / decay)
    else:
        level = 1.0 - (t - attack) / (duration - attack)
    # Always reach silence at the very end: no click when the sound stops.
    tail = min(1.0, (duration - t) / 0.005)
    return max(0.0, level * tail)


def sweep(start_hz, end_hz, duration, decay=None, amplitude=1.0, shape=1.0):
    """A sine whose pitch glides from `start_hz` to `end_hz`."""
    samples, phase = [], 0.0
    count = int(duration * SAMPLE_RATE)
    for i in range(count):
        t = i / SAMPLE_RATE
        progress = (i / count) ** shape
        frequency = start_hz + (end_hz - start_hz) * progress
        phase += 2.0 * math.pi * frequency / SAMPLE_RATE
        samples.append(amplitude * math.sin(phase) * envelope(t, duration, decay=decay))
    return samples


def noise(duration, decay, amplitude, smoothing, seed):
    """White noise through a one-pole low-pass filter (`smoothing` close to 1 is darker)."""
    rng = random.Random(seed)
    samples, low = [], 0.0
    for i in range(int(duration * SAMPLE_RATE)):
        t = i / SAMPLE_RATE
        low = smoothing * low + (1.0 - smoothing) * rng.uniform(-1.0, 1.0)
        samples.append(amplitude * low * envelope(t, duration, attack=0.001, decay=decay))
    return samples


def voice(start_hz, end_hz, duration, partials, attack=0.02, decay=None, vibrato=(0.0, 0.0),
          tremolo=(0.0, 0.0), shape=1.0):
    """A voiced sound: a pitch gliding from `start_hz` to `end_hz` with its overtones (`partials`
    are the levels of the harmonics, from the fundamental up), wavering (`vibrato`: rate in hertz,
    depth as a share of the pitch) and throbbing (`tremolo`: rate, depth)."""
    samples, phase = [], 0.0
    count = int(duration * SAMPLE_RATE)
    for i in range(count):
        t = i / SAMPLE_RATE
        progress = (i / count) ** shape
        frequency = start_hz + (end_hz - start_hz) * progress
        frequency *= 1.0 + vibrato[1] * math.sin(2.0 * math.pi * vibrato[0] * t)
        phase += 2.0 * math.pi * frequency / SAMPLE_RATE
        value = sum(level * math.sin(k * phase) for k, level in enumerate(partials, start=1))
        throb = 1.0 - tremolo[1] * (0.5 + 0.5 * math.sin(2.0 * math.pi * tremolo[0] * t))
        samples.append(value * throb * envelope(t, duration, attack=attack, decay=decay))
    return samples


def bursts(duration, rate, length, smoothing, seed):
    """Noise in short bursts, `rate` per second, each `length` seconds long, fading out together."""
    tracks, offsets = [], []
    count = int(duration * rate)
    for k in range(count):
        level = 1.0 - k / count
        tracks.append(noise(length, length / 3, level, smoothing, seed=seed + k))
        offsets.append(k / rate)
    return mix(*tracks, offsets=offsets)


def lowpass(samples, smoothing):
    """A one-pole low-pass filter: `smoothing` close to 1 keeps only the low end."""
    out, low = [], 0.0
    for sample in samples:
        low = smoothing * low + (1.0 - smoothing) * sample
        out.append(low)
    return out


def scaled(samples, gain):
    return [sample * gain for sample in samples]


def gunshot(crack, body_hz, body_decay, action_at, slap, seed):
    """A gunshot in a street: the supersonic crack (a very short burst of bright noise), the blast
    of the powder (dark noise and a falling thump), the click of the action cycling, and the
    slapback of the walls around (a darker, later copy of the blast)."""
    blast = mix(
        noise(0.012, 0.0025, crack, 0.05, seed=seed),
        noise(0.22, body_decay, 1.0, 0.86, seed=seed + 1),
        sweep(body_hz, body_hz * 0.32, 0.2, decay=body_decay, amplitude=0.9, shape=0.4),
    )
    action = mix(
        sweep(2600, 2300, 0.012, decay=0.003, amplitude=0.18),
        noise(0.01, 0.003, 0.12, 0.3, seed=seed + 2),
    )
    echo = scaled(lowpass(blast, 0.7), 0.3)
    return mix(blast, action, echo, offsets=[0.0, action_at, slap])


def mix(*tracks, offsets=None):
    offsets = offsets or [0.0] * len(tracks)
    length = max(int(offset * SAMPLE_RATE) + len(track) for track, offset in zip(tracks, offsets))
    out = [0.0] * length
    for track, offset in zip(tracks, offsets):
        start = int(offset * SAMPLE_RATE)
        for i, sample in enumerate(track):
            out[start + i] += sample
    return out


def reverb(samples, wet, seconds=0.7, size=1, longer=0.0, dark=0.0):
    """A small Schroeder reverb (four combs, two all-passes), as from a stone street: the dry
    sound with `wet` of its echoes, followed by `seconds` of tail. A bigger space has combs `size`
    times as long, echoes `longer` lasting, and walls that swallow the highs (`dark`, 0 to 1)."""
    padded = samples + [0.0] * int(seconds * SAMPLE_RATE)
    combs = [(1116, 0.78), (1188, 0.76), (1277, 0.74), (1356, 0.72)]
    tail = [0.0] * len(padded)
    for delay, feedback in combs:
        delay = delay * size * SAMPLE_RATE // 44100
        feedback += longer
        buffer = [0.0] * len(padded)
        low = 0.0
        for i, sample in enumerate(padded):
            echo = buffer[i - delay] if i >= delay else 0.0
            if dark:
                low += (echo - low) * (1.0 - dark)
                echo = low
            buffer[i] = sample + echo * feedback
            tail[i] += echo / len(combs)
    for delay, gain in [(556, 0.5), (441, 0.5)]:
        delay = delay * SAMPLE_RATE // 44100
        out = [0.0] * len(tail)
        for i, sample in enumerate(tail):
            delayed = out[i - delay] if i >= delay else 0.0
            source = tail[i - delay] if i >= delay else 0.0
            out[i] = -gain * sample + source + gain * delayed
        tail = out
    mixed = [dry + wet * echo for dry, echo in zip(padded, tail)]
    # Fade the last of the tail out: no click when the sound stops.
    fade = int(0.05 * SAMPLE_RATE)
    for i in range(fade):
        mixed[-1 - i] *= i / fade
    return mixed


def tunnel_reverb(samples):
    """A metro tunnel: the slap of the near wall, then a long, dark tail down the bore."""
    slap = mix(samples, scaled(samples, 0.3), scaled(samples, 0.16), offsets=[0.0, 0.047, 0.089])
    return reverb(slap, 0.4, seconds=1.4, size=2, longer=0.08, dark=0.35)


def echoes_in_tunnels(name):
    """Whether a sound is of the world, so that it gets a tunnel variant: not the interface's,
    nor the backgrounds that loop."""
    return not name.startswith(("ui_", "ambience", "ambient_")) and name not in ("rain.wav", "wind.wav")


# The prediction filters of PS-ADPCM, in 64ths.
VAG_FILTERS = [(0, 0), (60, 0), (115, -52), (98, -55), (122, -60)]


def vag(samples):
    """Encodes 16-bit samples with PS-ADPCM, then decodes them: blocks of 28 samples, each stored
    as 4-bit steps from a prediction, with the filter and shift that fit the block best."""
    out = []
    s1 = s2 = 0
    for start in range(0, len(samples), 28):
        block = samples[start:start + 28]
        best = None
        for index, (k1, k2) in enumerate(VAG_FILTERS):
            # The shift that fits the largest step from the prediction into 4 bits.
            p1, p2, largest = s1, s2, 0
            for x in block:
                largest = max(largest, abs(x - (p1 * k1 + p2 * k2) / 64))
                p1, p2 = x, p1
            shift = 12
            while shift > 0 and largest > 7 * (1 << (12 - shift)):
                shift -= 1
            # Encode with the decoder's own state, so that errors don't add up.
            d1, d2, error, decoded = s1, s2, 0.0, []
            for x in block:
                prediction = (d1 * k1 + d2 * k2 + 32) >> 6
                step = 1 << (12 - shift)
                nibble = max(-8, min(7, round((x - prediction) / step)))
                y = max(-32768, min(32767, nibble * step + prediction))
                error += (x - y) ** 2
                decoded.append(y)
                d1, d2 = y, d1
            if best is None or error < best[0]:
                best = (error, decoded, d1, d2)
        _, decoded, s1, s2 = best
        out.extend(decoded)
    return out


def normalize(samples, peak):
    loudest = max(abs(sample) for sample in samples) or 1.0
    return [sample * peak / loudest for sample in samples]


def write(name, samples, peak):
    """Writes a sound, and its tunnel variant if it is one of the world's."""
    write_one(name, samples, peak)
    if echoes_in_tunnels(name):
        write_one("tunnel/" + name, tunnel_reverb(samples), peak)


def write_one(name, samples, peak):
    (OUTPUT / name).parent.mkdir(parents=True, exist_ok=True)
    samples = vag([round(s * 32767) for s in normalize(samples, peak)])
    with wave.open(str(OUTPUT / name), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(b"".join(struct.pack("<h", s) for s in samples))
    print(f"{name}: {len(samples) / SAMPLE_RATE * 1000:.0f} ms")


def main():
    # Interface: short, soft and high, so that they never mask gameplay sounds.
    write("ui_focus.wav", sweep(1500, 1400, 0.045, decay=0.012), peak=0.3)
    write(
        "ui_confirm.wav",
        mix(sweep(880, 880, 0.06, decay=0.025), sweep(1320, 1320, 0.09, decay=0.035), offsets=[0, 0.05]),
        peak=0.4,
    )
    write(
        "ui_back.wav",
        mix(sweep(990, 990, 0.06, decay=0.025), sweep(660, 660, 0.09, decay=0.035), offsets=[0, 0.05]),
        peak=0.4,
    )
    # A chat line: two soft, quick notes going up, quieter than the menus.
    write(
        "ui_chat.wav",
        mix(sweep(1180, 1180, 0.04, decay=0.015), sweep(1580, 1580, 0.06, decay=0.02), offsets=[0, 0.035]),
        peak=0.28,
    )
    # Gameplay: with a little of the street's echo.
    write(
        "footstep.wav",
        reverb(mix(noise(0.08, 0.018, 1.0, 0.82, seed=1), sweep(110, 70, 0.06, decay=0.015, amplitude=0.6)), 0.12),
        peak=0.45,
    )
    write(
        "jump.wav",
        reverb(mix(sweep(240, 560, 0.16, shape=0.6, amplitude=0.7), noise(0.16, 0.05, 0.5, 0.6, seed=2)), 0.12),
        peak=0.4,
    )
    write(
        "land.wav",
        reverb(mix(sweep(90, 40, 0.18, decay=0.05), noise(0.14, 0.03, 0.9, 0.9, seed=3)), 0.18),
        peak=0.6,
    )
    # Sliding: clothes and soles scraping the ground, fading as the slide slows down.
    write(
        "slide.wav",
        reverb(
            mix(
                noise(0.9, None, 1.0, 0.72, seed=12),
                noise(0.9, None, 0.6, 0.95, seed=13),
                sweep(70, 50, 0.5, decay=0.2, amplitude=0.35),
            ),
            0.12,
        ),
        peak=0.4,
    )
    # Climbing: the hands slapping the ledge, then the body scuffing over it.
    write(
        "climb.wav",
        reverb(
            mix(
                noise(0.05, 0.01, 1.0, 0.6, seed=14),
                sweep(140, 90, 0.08, decay=0.02, amplitude=0.6),
                noise(0.3, None, 0.7, 0.85, seed=15),
                offsets=[0.0, 0.0, 0.14],
            ),
            0.12,
        ),
        peak=0.45,
    )
    # Items. Picking up and selecting are the player's own business: no echo.
    write(
        "item_pick_up.wav",
        mix(sweep(420, 640, 0.07, decay=0.03), sweep(640, 900, 0.09, decay=0.035), offsets=[0, 0.05]),
        peak=0.4,
    )
    write(
        "item_throw.wav",
        reverb(mix(noise(0.2, 0.06, 1.0, 0.75, seed=4), sweep(420, 180, 0.16, decay=0.06, amplitude=0.4)), 0.15),
        peak=0.4,
    )
    write("item_select.wav", mix(sweep(700, 620, 0.03, decay=0.008), noise(0.03, 0.008, 0.4, 0.5, seed=5)), peak=0.25)
    write(
        "item_swing.wav",
        reverb(mix(noise(0.26, 0.08, 1.0, 0.88, seed=6), sweep(160, 90, 0.2, decay=0.08, amplitude=0.4)), 0.15),
        peak=0.5,
    )
    # Guns: a pistol's sharp report, a rifle's heavier crack, both with the street's echo.
    write("pistol_shot.wav", reverb(gunshot(1.0, 190, 0.035, 0.045, 0.11, seed=40), 0.32, seconds=0.8), peak=0.6)
    write("rifle_shot.wav", reverb(gunshot(1.3, 150, 0.03, 0.03, 0.09, seed=44), 0.3, seconds=0.6), peak=0.62)
    # A reload, as long as a pistol's (the rifle's plays it slower): the magazine released and
    # slid out, the new one slapped in, the slide racked.
    write(
        "gun_reload.wav",
        reverb(
            mix(
                sweep(1900, 1700, 0.014, decay=0.004, amplitude=0.6),
                noise(0.12, None, 0.25, 0.65, seed=48),
                sweep(950, 720, 0.04, decay=0.012),
                noise(0.025, 0.006, 0.8, 0.35, seed=49),
                sweep(2300, 1500, 0.025, decay=0.006, amplitude=0.7),
                noise(0.05, None, 0.3, 0.55, seed=50),
                sweep(2100, 1400, 0.03, decay=0.008, amplitude=0.8),
                offsets=[0.04, 0.07, 0.5, 0.5, 0.82, 0.84, 0.92],
            ),
            0.08,
            seconds=0.3,
        ),
        peak=0.45,
    )
    # The trigger of an empty gun: a dry click.
    write("gun_empty.wav", mix(sweep(3000, 2600, 0.01, decay=0.002), noise(0.008, 0.002, 0.5, 0.2, seed=51)), peak=0.35)
    # A barrel going off: the crack of the blast, its deep boom rolling between the houses, and
    # the debris raining down.
    write(
        "explosion.wav",
        reverb(
            mix(
                noise(0.03, 0.008, 1.0, 0.2, seed=52),
                noise(1.6, 0.4, 1.0, 0.97, seed=53),
                sweep(80, 28, 1.3, decay=0.35, amplitude=1.0, shape=0.5),
                scaled(lowpass(bursts(0.9, 14, 0.03, 0.4, seed=54), 0.3), 0.35),
                offsets=[0.0, 0.0, 0.0, 0.35],
            ),
            0.35,
            seconds=1.4,
        ),
        peak=0.85,
    )
    # Supplies, the player's own business: no echo. Rounds rattling in their box, then a bandage
    # torn open with a soft chime.
    write(
        "ammo_pick_up.wav",
        mix(
            sweep(3400, 3300, 0.03, decay=0.008, amplitude=0.5),
            sweep(4100, 4000, 0.03, decay=0.008, amplitude=0.4),
            sweep(3700, 3600, 0.03, decay=0.008, amplitude=0.45),
            sweep(4400, 4300, 0.03, decay=0.008, amplitude=0.35),
            sweep(170, 95, 0.09, decay=0.025),
            noise(0.05, 0.015, 0.5, 0.6, seed=55),
            offsets=[0.0, 0.04, 0.09, 0.13, 0.16, 0.16],
        ),
        peak=0.45,
    )
    write(
        "first_aid.wav",
        mix(
            bursts(0.22, 40, 0.012, 0.3, seed=56),
            sweep(660, 660, 0.12, decay=0.05, amplitude=0.5),
            sweep(990, 990, 0.2, decay=0.08, amplitude=0.5),
            offsets=[0.0, 0.2, 0.28],
        ),
        peak=0.4,
    )
    # Props hitting something: a hollow wooden knock, a ringing metal clank, a soft thud.
    write(
        "impact_wood.wav",
        reverb(
            mix(
                sweep(190, 170, 0.12, decay=0.035),
                sweep(430, 410, 0.08, decay=0.02, amplitude=0.6),
                sweep(780, 760, 0.05, decay=0.012, amplitude=0.35),
                noise(0.03, 0.006, 0.9, 0.55, seed=9),
            ),
            0.15,
        ),
        peak=0.55,
    )
    write(
        "impact_metal.wav",
        reverb(
            mix(
                sweep(410, 405, 0.5, decay=0.16),
                sweep(1090, 1085, 0.4, decay=0.1, amplitude=0.6),
                sweep(1830, 1820, 0.3, decay=0.06, amplitude=0.4),
                sweep(2690, 2680, 0.2, decay=0.04, amplitude=0.3),
                noise(0.02, 0.004, 0.8, 0.3, seed=10),
            ),
            0.2,
        ),
        peak=0.5,
    )
    write(
        "impact_soft.wav",
        reverb(mix(sweep(150, 70, 0.12, decay=0.035), noise(0.05, 0.012, 0.6, 0.9, seed=11)), 0.1),
        peak=0.55,
    )
    # Creatures. A pigeon's coo: a soft, throaty three-note call.
    write(
        "pigeon_coo.wav",
        reverb(
            mix(
                voice(360, 430, 0.16, [1.0, 0.25, 0.1], tremolo=(28, 0.5)),
                voice(440, 470, 0.3, [1.0, 0.3, 0.1], tremolo=(28, 0.5), vibrato=(6, 0.02)),
                voice(400, 320, 0.22, [1.0, 0.25, 0.1], tremolo=(28, 0.5)),
                offsets=[0.0, 0.16, 0.48],
            ),
            0.15,
        ),
        peak=0.35,
    )
    # A pigeon taking off: the clatter of its wings, quick at first, slowing down.
    write("pigeon_wings.wav", reverb(bursts(0.55, 16, 0.045, 0.55, seed=20), 0.15), peak=0.45)
    # A cat: a meow rising and falling, a hiss, a purr breathing in and out.
    write(
        "cat_meow.wav",
        reverb(
            mix(
                voice(500, 720, 0.3, [1.0, 0.6, 0.35, 0.2, 0.1], attack=0.05, decay=None, shape=0.6),
                voice(720, 470, 0.42, [1.0, 0.6, 0.35, 0.2, 0.1], attack=0.03, vibrato=(5, 0.015)),
                offsets=[0.0, 0.26],
            ),
            0.15,
        ),
        peak=0.35,
    )
    write("cat_hiss.wav", reverb(noise(0.7, 0.35, 1.0, 0.05, seed=21), 0.12), peak=0.3)
    write(
        "cat_purr.wav",
        mix(
            voice(26, 26, 0.75, [1.0, 0.7, 0.5, 0.3], attack=0.15, tremolo=(26, 0.8)),
            voice(24, 24, 0.75, [1.0, 0.7, 0.5, 0.3], attack=0.15, tremolo=(24, 0.8)),
            noise(0.75, None, 0.25, 0.9, seed=22),
            noise(0.75, None, 0.25, 0.9, seed=23),
            offsets=[0.0, 0.8, 0.0, 0.8],
        ),
        peak=0.4,
    )
    # A pat on the head: a soft, quick thump of a palm on fur.
    write(
        "pat.wav",
        reverb(mix(sweep(190, 95, 0.07, decay=0.018), noise(0.05, 0.01, 0.7, 0.75, seed=24)), 0.06),
        peak=0.5,
    )
    # A zombie: a low, rough groan, and the snarl of its blow with the swish of its arm.
    write(
        "zombie_groan.wav",
        reverb(
            mix(
                voice(118, 92, 1.3, [1.0, 0.8, 0.6, 0.45, 0.3, 0.2], attack=0.2, vibrato=(3.5, 0.04),
                      tremolo=(31, 0.35)),
                noise(1.3, None, 0.35, 0.8, seed=25),
            ),
            0.2,
        ),
        peak=0.4,
    )
    write(
        "zombie_strike.wav",
        reverb(
            mix(
                voice(210, 120, 0.4, [1.0, 0.7, 0.5, 0.4], attack=0.01, tremolo=(37, 0.5)),
                noise(0.25, 0.08, 0.8, 0.85, seed=26),
                offsets=[0.0, 0.15],
            ),
            0.15,
        ),
        peak=0.45,
    )
    # A blow landing on a body: a dull, wet thud, with a short squelch.
    write(
        "hit_flesh.wav",
        reverb(
            mix(
                sweep(140, 60, 0.12, decay=0.03),
                noise(0.09, 0.025, 0.9, 0.7, seed=27),
                noise(0.16, 0.05, 0.5, 0.93, seed=28),
                offsets=[0.0, 0.0, 0.03],
            ),
            0.1,
        ),
        peak=0.55,
    )
    write("ambience_city.wav", ambience(20.0), peak=0.5)
    write("ambience_winter.wav", winter(24.0), peak=0.55)
    # The places of a Siberian settlement, looping where they are (their pitches complete whole
    # cycles over the loop, so its end meets its start).
    write("ambience_tunnel.wav", tunnel(30.0), peak=0.5)
    write("ambient_hum.wav", hum(4.0), peak=0.45)
    write("ambient_boiler.wav", boiler(8.0), peak=0.5)
    write("ambient_drip.wav", reverb(drips(6.0), 0.45, seconds=1.4)[: int(6.0 * SAMPLE_RATE)], peak=0.45)
    write("ambient_draught.wav", draught(12.0), peak=0.5)
    write("ambient_radio.wav", radio(10.0), peak=0.4)
    write("ambient_fire.wav", fire(6.0), peak=0.45)
    write("ambient_rapids.wav", rapids(10.0), peak=0.5)
    # Glass breaking: the crash, then shards ringing as they fall.
    write(
        "glass_break.wav",
        reverb(
            mix(
                noise(0.14, 0.035, 1.0, 0.08, seed=71),
                noise(0.08, 0.02, 0.6, 0.3, seed=72),
                *[sweep(f, f * 0.985, 0.2, decay=0.045, amplitude=0.3)
                  for f in (3100, 4300, 2600, 5200, 3700, 4800, 2900)],
                offsets=[0.0, 0.01, 0.03, 0.07, 0.1, 0.15, 0.2, 0.27, 0.35],
            ),
            0.15,
        ),
        peak=0.6,
    )
    # Doors: a hinge creaking open and the latch, a slam, a locked handle shaken, a heavy steel
    # door or a gate groaning on its hinges.
    write(
        "door_open.wav",
        reverb(
            mix(
                noise(0.03, 0.008, 0.8, 0.4, seed=41),
                voice(620, 760, 0.45, [1.0, 0.5, 0.3, 0.15], attack=0.05, vibrato=(19, 0.05)),
                offsets=[0.0, 0.06],
            ),
            0.12,
        ),
        peak=0.4,
    )
    write(
        "door_close.wav",
        reverb(
            mix(
                sweep(120, 55, 0.18, decay=0.05),
                noise(0.12, 0.03, 0.9, 0.82, seed=42),
                noise(0.03, 0.008, 0.6, 0.3, seed=43),
                offsets=[0.0, 0.0, 0.05],
            ),
            0.15,
        ),
        peak=0.55,
    )
    write(
        "door_rattle.wav",
        reverb(
            mix(
                *[noise(0.03, 0.008, 1.0 - 0.15 * k, 0.35, seed=44 + k) for k in range(4)],
                *[sweep(1900, 1700, 0.03, decay=0.01, amplitude=0.25) for _ in range(4)],
                offsets=[k * 0.085 for k in range(4)] + [k * 0.085 for k in range(4)],
            ),
            0.12,
        ),
        peak=0.45,
    )
    write(
        "door_heavy.wav",
        reverb(
            mix(
                voice(180, 140, 1.1, [1.0, 0.7, 0.5, 0.4, 0.25], attack=0.15, vibrato=(11, 0.07)),
                noise(1.1, None, 0.25, 0.9, seed=48),
                sweep(90, 50, 0.3, decay=0.08, amplitude=0.7),
                noise(0.05, 0.015, 0.7, 0.5, seed=49),
                offsets=[0.0, 0.0, 1.0, 1.0],
            ),
            0.25,
        ),
        peak=0.55,
    )
    # A train arriving brakes hard: steel squealing on steel, wavering, over the hiss of the brake
    # blocks, fading as it slows down.
    write(
        "train_brakes.wav",
        reverb(
            mix(
                voice(1480, 1320, 3.6, [1.0, 0.35, 0.2], attack=0.3, vibrato=(7, 0.02)),
                voice(2210, 2050, 3.6, [0.6, 0.2], attack=0.5, vibrato=(5, 0.015)),
                noise(3.8, None, 0.35, 0.6, seed=60),
                noise(3.8, None, 0.3, 0.95, seed=61),
            ),
            0.3,
            seconds=1.0,
        ),
        peak=0.5,
    )
    # Two cars coupling: the heavy thump of the buffers, the ring of their steel, then the latch
    # dropping home.
    write(
        "train_coupling.wav",
        reverb(
            mix(
                sweep(70, 35, 0.6, decay=0.18, amplitude=1.0, shape=0.5),
                noise(0.4, 0.08, 1.0, 0.85, seed=62),
                sweep(310, 305, 1.2, decay=0.35, amplitude=0.5),
                sweep(780, 770, 0.9, decay=0.22, amplitude=0.35),
                sweep(1430, 1420, 0.6, decay=0.12, amplitude=0.25),
                noise(0.03, 0.006, 0.9, 0.3, seed=63),
                sweep(520, 515, 0.4, decay=0.08, amplitude=0.5),
                offsets=[0.0, 0.0, 0.0, 0.0, 0.0, 0.45, 0.45],
            ),
            0.35,
            seconds=1.2,
        ),
        peak=0.9,
    )
    write("rain.wav", rain(12.0), peak=0.5)
    write("wind.wav", wind(12.0), peak=0.4)


def ambience(duration):
    """The town in the background, looping seamlessly: wind rising and falling, the murmur of a
    distant crowd, and now and then a bird."""
    rng = random.Random(8)
    count = int(duration * SAMPLE_RATE)
    wind, murmur, low_wind, low_murmur, band = [], [], 0.0, 0.0, 0.0
    for i in range(count):
        t = i / count
        # Slow swells that complete whole cycles over the loop, so its end meets its start.
        swell = 0.6 + 0.4 * math.sin(2 * math.pi * 3 * t) * math.sin(2 * math.pi * 2 * t + 1.0)
        low_wind = 0.995 * low_wind + 0.005 * rng.uniform(-1, 1)
        wind.append(low_wind * 9.0 * swell)
        # The murmur: noise in the band of voices, its loudness wavering like a crowd.
        low_murmur = 0.9 * low_murmur + 0.1 * rng.uniform(-1, 1)
        band = 0.7 * band + 0.3 * low_murmur
        voices = 0.7 + 0.3 * math.sin(2 * math.pi * 11 * t) * math.sin(2 * math.pi * 7 * t)
        murmur.append((low_murmur - band) * 1.6 * voices)
    birds = [0.0] * count
    for k in range(6):
        start = int((0.08 + k * 0.155 + rng.uniform(0, 0.05)) * count)
        chirps = rng.randint(2, 4)
        pitch = rng.uniform(2400, 3600)
        for c in range(chirps):
            chirp = sweep(pitch * 1.15, pitch * 0.85, 0.07, decay=0.03, amplitude=0.12)
            at = start + int(c * 0.11 * SAMPLE_RATE)
            for j, sample in enumerate(chirp):
                if at + j < count:
                    birds[at + j] += sample
    out = [w + m + b for w, m, b in zip(wind, murmur, birds)]
    # Crossfade the last half second into the first, so the loop has no seam.
    fade = int(0.5 * SAMPLE_RATE)
    for i in range(fade):
        a = i / fade
        out[i] = out[i] * a + out[count - fade + i] * (1 - a)
    return out[: count - fade]

def seamless(out, count, fade_seconds=0.5):
    """Crossfades the end of `out` into its start: a loop of `count - fade` samples."""
    fade = int(fade_seconds * SAMPLE_RATE)
    out = list(out[:count])
    for i in range(fade):
        a = i / fade
        out[i] = out[i] * a + out[count - fade + i] * (1 - a)
    return out[: count - fade]


def rain(duration):
    """Rain in the background, looping seamlessly: a steady hiss, with the patter of drops on top."""
    rng = random.Random(31)
    count = int(duration * SAMPLE_RATE)
    out, low = [], 0.0
    for i in range(count):
        n = rng.uniform(-1, 1)
        low = 0.6 * low + 0.4 * n
        # The hiss is what's left of the noise without its low part, swelling slowly.
        swell = 0.85 + 0.15 * math.sin(2 * math.pi * 4 * i / count)
        out.append((n - low) * 0.9 * swell)
    for _ in range(int(duration * 90)):
        at = rng.randrange(count - 400)
        gain = rng.uniform(0.2, 0.7)
        for j in range(300):
            out[at + j] += rng.uniform(-1, 1) * gain * math.exp(-j / 60.0) * 0.5
    # Crossfade the last half second into the first, so the loop has no seam.
    fade = int(0.5 * SAMPLE_RATE)
    for i in range(fade):
        a = i / fade
        out[i] = out[i] * a + out[count - fade + i] * (1 - a)
    return out[: count - fade]


def winter(duration):
    """A winter night in the taiga: wind in gusts, howling round the corners at their height,
    snow hissing; far away, a dog barks, and a diesel locomotive sounds its horn once."""
    rng = random.Random(51)
    count = int(duration * SAMPLE_RATE)
    out, low, howl_low, howl_band, hiss_low = [], 0.0, 0.0, 0.0, 0.0
    phase = 0.0
    for i in range(count):
        t = i / count
        gust = 0.55 + 0.45 * math.sin(2 * math.pi * 2 * t) * math.sin(2 * math.pi * 5 * t + 0.7)
        gust = max(0.1, gust)
        low = 0.996 * low + 0.004 * rng.uniform(-1, 1)
        # The howl: a narrow band of noise whose pitch follows the gusts.
        pitch = 380 + 260 * gust
        phase += 2 * math.pi * pitch / SAMPLE_RATE
        howl_low = 0.97 * howl_low + 0.03 * rng.uniform(-1, 1)
        howl_band = 0.9 * howl_band + 0.1 * howl_low
        howl = math.sin(phase) * (0.4 + 0.6 * abs(howl_band) * 8) * max(0.0, gust - 0.45) * 0.5
        hiss_low = 0.6 * hiss_low + 0.4 * rng.uniform(-1, 1)
        hiss = (rng.uniform(-1, 1) - hiss_low) * 0.06 * gust
        out.append(low * 11.0 * gust + howl + hiss)
    events = [0.0] * count

    def place(track, at, gain):
        start = int(at * count)
        for j, sample in enumerate(track):
            if start + j < count:
                events[start + j] += sample * gain

    for at in (0.18, 0.205, 0.64):
        bark = mix(
            voice(520, 380, 0.16, [1.0, 0.6, 0.4, 0.3], attack=0.01, decay=0.06),
            noise(0.12, 0.04, 0.4, 0.6, seed=int(at * 1000)),
        )
        place(lowpass(bark, 0.75), at, 0.18)
    horn = mix(
        voice(233, 233, 2.2, [1.0, 0.8, 0.5, 0.3], attack=0.15),
        voice(277, 277, 2.2, [1.0, 0.7, 0.4], attack=0.15),
    )
    place(lowpass(horn, 0.85), 0.4, 0.1)
    return seamless([a + b for a, b in zip(out, events)], count)


def hum(duration):
    """A transformer: 50 Hz and its harmonics, a buzz on top, wavering a little."""
    count = int(duration * SAMPLE_RATE)
    rng = random.Random(52)
    out, low = [], 0.0
    for i in range(count):
        t = i / SAMPLE_RATE
        waver = 1.0 + 0.08 * math.sin(2 * math.pi * 0.5 * t)
        tone = (math.sin(2 * math.pi * 100 * t) * 0.6 + math.sin(2 * math.pi * 50 * t) * 0.5
                + math.sin(2 * math.pi * 150 * t) * 0.25 + math.sin(2 * math.pi * 300 * t) * 0.12)
        low = 0.8 * low + 0.2 * rng.uniform(-1, 1)
        buzz = low * 0.15 * (1 if math.sin(2 * math.pi * 100 * t) > 0.9 else 0.3)
        out.append((tone * waver + buzz) * 0.5)
    return out


def boiler(duration):
    """A boiler house: the roar of the burners, the pumps' drone, and a pipe knocking twice."""
    count = int(duration * SAMPLE_RATE)
    rng = random.Random(53)
    out, roar, rumble = [], 0.0, 0.0
    for i in range(count):
        t = i / SAMPLE_RATE
        roar = 0.97 * roar + 0.03 * rng.uniform(-1, 1)
        rumble = 0.995 * rumble + 0.005 * rng.uniform(-1, 1)
        drone = math.sin(2 * math.pi * 47.5 * t) * 0.3 + math.sin(2 * math.pi * 95 * t) * 0.15
        swell = 1.0 + 0.15 * math.sin(2 * math.pi * t / duration * 2)
        out.append((roar * 3.0 + rumble * 8.0) * swell + drone)
    for at in (2.1, 2.45, 6.3):
        knock = reverb(mix(sweep(240, 180, 0.15, decay=0.04), noise(0.04, 0.01, 0.6, 0.5, seed=int(at * 10))), 0.3)
        start = int(at * SAMPLE_RATE)
        for j, sample in enumerate(knock):
            out[(start + j) % count] += sample * 0.5
    return out


def drips(duration):
    """Water dripping in a cellar, unevenly, from two places."""
    rng = random.Random(54)
    count = int(duration * SAMPLE_RATE)
    out = [0.0] * count
    t = 0.2
    while t < duration - 0.3:
        pitch = rng.choice((1450, 1820)) * rng.uniform(0.95, 1.05)
        drop = mix(sweep(pitch * 1.4, pitch, 0.06, decay=0.015), noise(0.01, 0.003, 0.2, 0.3, seed=int(t * 100)))
        start = int(t * SAMPLE_RATE)
        for j, sample in enumerate(drop):
            if start + j < count:
                out[start + j] += sample
        t += rng.uniform(0.35, 1.1)
    return out


def tunnel(duration):
    """Down a metro tunnel, looping seamlessly: the deep tone of the bore and of the earth over it,
    the hum of the cables, water dripping, the steel ticking and groaning as it cools, and once a
    loop a train far off, swelling and dying away, all through the tunnel's echo."""
    rng = random.Random(90)
    count = int(duration * SAMPLE_RATE)
    room, low, mid = [], 0.0, 0.0
    for i in range(count):
        t = i / count
        # Whole cycles over the loop, so that its end meets its start.
        swell = 0.75 + 0.25 * math.sin(2 * math.pi * 2 * t) * math.sin(2 * math.pi * 3 * t + 0.7)
        low = 0.998 * low + 0.002 * rng.uniform(-1, 1)
        mid = 0.99 * mid + 0.01 * rng.uniform(-1, 1)
        seconds = i / SAMPLE_RATE
        hum = 0.02 * math.sin(2 * math.pi * 50 * seconds) + 0.008 * math.sin(2 * math.pi * 100 * seconds)
        # The train far off, from a third to two thirds of the loop: a rumble rising and falling.
        far = max(0.0, math.sin(math.pi * (t - 0.33) / 0.34)) if 0.33 < t < 0.67 else 0.0
        room.append((low * 20.0 + mid * 1.2) * swell + hum + low * 40.0 * far * far)
    events = [0.0] * count
    def place(sound, at):
        start = int(at * SAMPLE_RATE)
        for j, sample in enumerate(sound):
            events[(start + j) % count] += sample
    for k in range(5):
        # Steel ticking: a short, bright knock.
        place(sweep(2300 + 400 * k, 2100 + 400 * k, 0.05, decay=0.012, amplitude=0.25), 1.3 + 5.7 * k)
    for k, at in enumerate((4.0, 17.5)):
        # A long groan of steel under load.
        place(scaled(voice(68 + 9 * k, 55 + 7 * k, 2.2, [1.0, 0.7, 0.5, 0.35, 0.2], attack=0.5,
                           vibrato=(6, 0.03), tremolo=(23, 0.25)), 0.35), at)
    place(scaled(voice(930, 880, 3.0, [1.0, 0.3], attack=0.8, vibrato=(5, 0.01)), 0.05), duration * 0.45)
    place(scaled(drips(duration), 0.35), 0.0)
    echoed = tunnel_reverb(events)
    # The echoes past the end ring on at the start of the next loop.
    for i in range(count, len(echoed)):
        echoed[i - count] += echoed[i]
    return seamless([a + b for a, b in zip(room, echoed[:count])], count)


def draught(duration):
    """Wind blowing through a tunnel: a deep, slow whoosh and the tunnel's resonance."""
    rng = random.Random(55)
    count = int(duration * SAMPLE_RATE)
    out, low, mid = [], 0.0, 0.0
    for i in range(count):
        t = i / count
        swell = 0.55 + 0.45 * math.sin(2 * math.pi * 3 * t + 0.4) * math.sin(2 * math.pi * t)
        low = 0.997 * low + 0.003 * rng.uniform(-1, 1)
        mid = 0.985 * mid + 0.015 * rng.uniform(-1, 1)
        tone = math.sin(2 * math.pi * 62.5 * i / SAMPLE_RATE) * 0.08 * swell
        out.append((low * 14.0 + mid * 2.0) * swell + tone)
    return seamless(out, count)


def rapids(duration):
    """Water rushing over rocks: a deep roar, the hiss of spray, gurgles coming and going."""
    rng = random.Random(57)
    count = int(duration * SAMPLE_RATE)
    out, low, mid, phase = [], 0.0, 0.0, 0.0
    for i in range(count):
        t = i / count
        swell = 0.8 + 0.2 * math.sin(2 * math.pi * 2 * t) * math.sin(2 * math.pi * 5 * t + 1.0)
        white = rng.uniform(-1, 1)
        low = 0.992 * low + 0.008 * white
        mid = 0.9 * mid + 0.1 * white
        hiss = white - mid
        phase += 2 * math.pi * (180 + 60 * math.sin(2 * math.pi * 7 * t)) / SAMPLE_RATE
        gurgle = math.sin(phase) * 0.05 * max(0.0, math.sin(2 * math.pi * 9 * t))
        out.append((low * 9.0 + mid * 1.2 + hiss * 0.25) * swell + gurgle)
    return seamless(out, count)


def radio(duration):
    """A radio behind a wall: a voice reading the news, through a small speaker, and a little
    music between, all of it muffled."""
    rng = random.Random(56)
    count = int(duration * SAMPLE_RATE)
    out, low, band = [], 0.0, 0.0
    syllable = 0.0
    for i in range(count):
        t = i / SAMPLE_RATE
        if i % int(0.16 * SAMPLE_RATE) == 0:
            syllable = rng.uniform(0.2, 1.0) if rng.random() > 0.2 else 0.0
        low = 0.85 * low + 0.15 * rng.uniform(-1, 1)
        band = 0.6 * band + 0.4 * low
        formant = math.sin(2 * math.pi * (140 + 30 * math.sin(2 * math.pi * 0.7 * t)) * t)
        speech = (low - band) * 2.0 * syllable + formant * 0.25 * syllable
        music = 0.0
        if 6.0 <= t < 9.0:
            note = [392, 440, 494, 440, 392, 330][int((t - 6.0) / 0.5) % 6]
            music = (math.sin(2 * math.pi * note * t) + 0.4 * math.sin(4 * math.pi * note * t)) * 0.35
            speech *= 0.0
        out.append(speech + music)
    return lowpass(out, 0.55)


def fire(duration):
    """A fire in a barrel: a low roar and crackles."""
    rng = random.Random(57)
    count = int(duration * SAMPLE_RATE)
    out, roar = [], 0.0
    for i in range(count):
        roar = 0.98 * roar + 0.02 * rng.uniform(-1, 1)
        crackle = rng.uniform(-1, 1) * 0.9 if rng.random() < 0.0012 else 0.0
        out.append(roar * 5.0 + crackle)
    return lowpass(out, 0.3)


def wind(duration):
    """A soft wind for the snow, looping seamlessly: a low rumble that swells in slow gusts."""
    rng = random.Random(47)
    count = int(duration * SAMPLE_RATE)
    out, first, second = [], 0.0, 0.0
    for i in range(count):
        # Two low-pass filters in a row leave only the rumble of the noise.
        first += 0.02 * (rng.uniform(-1, 1) - first)
        second += 0.05 * (first - second)
        # Whole numbers of gusts per loop, so that it comes back to where it started.
        gust = 0.65 + 0.2 * math.sin(2 * math.pi * 3 * i / count) + 0.15 * math.sin(2 * math.pi * 7 * i / count)
        out.append(second * gust)
    fade = int(0.5 * SAMPLE_RATE)
    for i in range(fade):
        a = i / fade
        out[i] = out[i] * a + out[count - fade + i] * (1 - a)
    return out[: count - fade]


if __name__ == "__main__":
    main()
