#!/usr/bin/env python3
"""Generates the game's sound effects into crates/client/assets/sounds/.

Every sound is made of recorded clips of `tools/sounds/sources/` (public domain: see its
SOURCES.md), so that none needs a licence, but Kedrovy's winter night, synthesized (`winter`). They're given the grain of PS2-era sound: 22 kHz samples, a short reverb on the world's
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
SOURCES = Path(__file__).resolve().parent / "sounds" / "sources"


def lowpass(samples, smoothing):
    """A one-pole low-pass filter: `smoothing` close to 1 keeps only the low end."""
    out, low = [], 0.0
    for sample in samples:
        low = smoothing * low + (1.0 - smoothing) * sample
        out.append(low)
    return out


def scaled(samples, gain):
    return [sample * gain for sample in samples]


# Kedrovy's winter night is synthesized, by choice: the recording of one was a roar of wind.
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


def recorded(name):
    """A recorded clip of `sounds/sources/` (see its SOURCES.md): 22 kHz mono, from -1 to 1."""
    with wave.open(str(SOURCES / f"{name}.wav")) as file:
        assert file.getframerate() == SAMPLE_RATE and file.getnchannels() == 1, name
        frames = file.readframes(file.getnframes())
    return [s / 32768 for s in struct.unpack(f"<{len(frames) // 2}h", frames)]


def resampled(samples, speed):
    """Played `speed` times as fast: lower and longer below 1, as a tape slowed down."""
    count = int(len(samples) / speed)
    out = []
    for i in range(count):
        x = i * speed
        j = int(x)
        nxt = samples[j + 1] if j + 1 < len(samples) else 0.0
        out.append(samples[j] + (nxt - samples[j]) * (x - j))
    return out


def winding_down(samples, seconds):
    """Played slower and slower, down to a quarter of its speed: a machine whose power is cut."""
    out, x = [], 0.0
    count = int(seconds * SAMPLE_RATE)
    for i in range(count):
        j = int(x)
        out.append(samples[j] + (samples[j + 1] - samples[j]) * (x - j))
        x += 1.0 - 0.75 * i / count
    return out


def highpass(samples, smoothing):
    """Takes the low end out (the opposite of `lowpass`): `smoothing` close to 1 keeps more."""
    return [a - b for a, b in zip(samples, lowpass(samples, smoothing))]


def faded(samples, fade_in, fade_out):
    """Fades in and out over the given seconds, so that a clip cut from a recording doesn't click."""
    rise, fall, last = int(fade_in * SAMPLE_RATE), int(fade_out * SAMPLE_RATE), len(samples) - 1
    return [s * min(1.0, i / rise if rise else 1.0, (last - i) / fall if fall else 1.0) for i, s in enumerate(samples)]


def crushed(samples, hold, bits):
    """Through an early sampler: one sample in `hold` kept, on `bits` bits. The steps are what is heard:
    a rasp over the voice, and its highs folded back as a whistle that follows it."""
    steps = 2 ** (bits - 1)
    kept = [round(s * steps) / steps for s in normalize(samples, 1.0)[::hold]]
    return [kept[i // hold] for i in range(len(samples))]


def one_bit(samples, smoothing=0.85, release=0.9985):
    """A voice as a chip with a single bit spoke it: a square wave at its pitch, as loud as it is. It flips
    on the voice's own swings alone, not on its breath."""
    out, loud, swing, up = [], 0.0, 0.0, True
    for tone, sample in zip(lowpass(lowpass(samples, smoothing), smoothing), samples):
        loud, swing = max(abs(sample), loud * release), max(abs(tone), swing * release)
        if abs(tone) > 0.35 * swing:
            up = tone > 0.0
        out.append(loud if up else -loud)
    return out


def glitched(samples, seed, chance=0.3, piece=0.045):
    """A memory that fails: here and there a `piece` (seconds) stutters, is read backwards, or is lost, but
    never the first: a sound starts when it is played."""
    rng, out, count = random.Random(seed), [], int(piece * SAMPLE_RATE)
    for start in range(0, len(samples), count):
        part = samples[start:start + count]
        fault = rng.random() / chance if start else 1.0
        if fault < 0.5:
            part = part * rng.randint(2, 4)
        elif fault < 0.7:
            part = part[::-1]
        elif fault < 1.0:
            part = [0.0] * len(part)
        out.extend(part)
    return out


def torn_speaker(samples, drive=2.5):
    """Out of a small loudspeaker whose cone is torn: no low end, the loud parts flattened, a buzz on them."""
    pushed = normalize(highpass(samples, 0.93), drive)
    return lowpass([max(-0.7, min(0.7, s)) + (0.25 if s > 1.2 else 0.0) for s in pushed], 0.25)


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
    return not name.startswith(("ui_", "ambience", "ambient_")) and name != "rain.wav"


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
    write_sides(name, [samples], peak)


def write_sides(name, sides, peak):
    """Writes a sound of one side, or of two (left and right), as loud as each other as they were."""
    (OUTPUT / name).parent.mkdir(parents=True, exist_ok=True)
    count = len(sides[0])
    both = normalize([s for side in sides for s in side], peak)
    sides = [vag([round(s * 32767) for s in both[i * count:(i + 1) * count]]) for i in range(len(sides))]
    with wave.open(str(OUTPUT / name), "wb") as file:
        file.setnchannels(len(sides))
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(b"".join(struct.pack("<h", s) for samples in zip(*sides) for s in samples))
    print(f"{name}: {count / SAMPLE_RATE * 1000:.0f} ms")


def main():
    # Interface: short and soft, so that they never mask gameplay sounds. A button's click, a
    # wooden knock to confirm, a switch flicked to go back, a typewriter's bell for a chat line.
    write("ui_focus.wav", faded(recorded("ui_click"), 0.0, 0.03), peak=0.3)
    write("ui_confirm.wav", faded(recorded("ui_wood"), 0.0, 0.05), peak=0.4)
    write("ui_back.wav", faded(recorded("ui_switch"), 0.0, 0.02), peak=0.4)
    write("ui_chat.wav", faded(recorded("typewriter_bell"), 0.0, 0.3), peak=0.28)
    # Gameplay: with a little of the street's echo.
    write("footstep.wav", reverb(faded(recorded("footstep_concrete"), 0.0, 0.08), 0.1), peak=0.45)
    # A step on the other grounds a player walks: snow, a car's or a grating's steel, ballast.
    write("footstep_snow.wav", reverb(faded(recorded("footstep_snow"), 0.0, 0.1), 0.06), peak=0.4)
    write("footstep_metal.wav", reverb(faded(recorded("footstep_metal"), 0.0, 0.08), 0.12), peak=0.45)
    write("footstep_gravel.wav", reverb(faded(recorded("footstep_gravel"), 0.0, 0.1), 0.08), peak=0.45)
    # A jump: the push off the ground, and the body's swish through the air.
    write(
        "jump.wav",
        reverb(mix(faded(recorded("footstep_concrete"), 0.0, 0.08), scaled(recorded("stick_swing"), 0.5), offsets=[0.0, 0.04]), 0.12),
        peak=0.4,
    )
    write("land.wav", reverb(faded(recorded("jump_down_gravel"), 0.01, 0.25), 0.18), peak=0.6)
    # Sliding: soles scraping the ground; climbing: the hands on the ledge, the body scuffing over.
    write("slide.wav", reverb(faded(recorded("gravel_slide"), 0.02, 0.3), 0.12), peak=0.4)
    write("climb.wav", reverb(faded(recorded("ledge_climb"), 0.01, 0.2), 0.12), peak=0.45)
    # Items. Picking up and selecting are the player's own business: no echo.
    write("item_pick_up.wav", faded(recorded("keys"), 0.0, 0.15), peak=0.4)
    write("item_throw.wav", reverb(faded(recorded("throw"), 0.0, 0.08), 0.15), peak=0.4)
    write("item_select.wav", faded(recorded("unholster"), 0.0, 0.15), peak=0.25)
    # A blow: the air it cuts at once (the recording waits a tenth of a second), and a wall it meets,
    # the first knock of a brick's fall.
    write("item_swing.wav", reverb(faded(recorded("stick_swing")[int(0.085 * SAMPLE_RATE) :], 0.01, 0.1), 0.15), peak=0.75)
    write("hit_wall.wav", reverb(faded(recorded("brick")[: int(0.17 * SAMPLE_RATE)], 0.0, 0.08), 0.12), peak=0.6)
    # A can of paint: a short hiss at each splat, and its ball rattling when it's taken in hand.
    write("spray.wav", reverb(faded(recorded("spray"), 0.01, 0.08), 0.08), peak=0.35)
    write("spray_rattle.wav", reverb(faded(recorded("spray_rattle"), 0.0, 0.08), 0.06), peak=0.35)
    # Guns: a pistol's sharp report, a rifle's heavier crack, both with the street's echo.
    write("pistol_shot.wav", reverb(recorded("pistol"), 0.25, seconds=0.8), peak=0.6)
    write("rifle_shot.wav", reverb(recorded("rifle"), 0.25, seconds=0.6), peak=0.62)
    # A reload, as long as a pistol's (the rifle's plays it slower); the trigger of an empty gun.
    write("gun_reload.wav", reverb(faded(recorded("pistol_reload"), 0.0, 0.1), 0.08, seconds=0.3), peak=0.45)
    write("gun_empty.wav", faded(recorded("dry_fire"), 0.0, 0.05), peak=0.35)
    # A barrel going off: the blast, under its own boom an octave down.
    write(
        "explosion.wav",
        reverb(mix(resampled(recorded("explosion"), 0.8), scaled(lowpass(resampled(recorded("explosion"), 0.45), 0.9), 2.0)), 0.35, seconds=1.4),
        peak=0.85,
    )
    # Supplies, the player's own business: no echo. Rounds rattling in a hand, a bandage torn off.
    write("ammo_pick_up.wav", faded(recorded("shells"), 0.0, 0.1), peak=0.45)
    write("first_aid.wav", faded(recorded("bandage"), 0.0, 0.1), peak=0.4)
    # Props hitting something: a wooden knock, a metal clang, a soft thud.
    write("impact_wood.wav", reverb(recorded("wood_thud"), 0.12), peak=0.55)
    write("impact_metal.wav", reverb(recorded("metal_clang"), 0.15), peak=0.5)
    write("impact_soft.wav", reverb(faded(recorded("box_fall"), 0.0, 0.15), 0.1), peak=0.55)
    # Creatures: a dove's coo, a pigeon's wings as it takes off, a cat's meow, hiss and purr, a pat
    # on its head.
    write("pigeon_coo.wav", reverb(faded(recorded("dove_coo"), 0.05, 0.2), 0.15), peak=0.35)
    write("pigeon_wings.wav", reverb(faded(recorded("wing_flaps"), 0.0, 0.2), 0.15), peak=0.45)
    write("cat_meow.wav", reverb(faded(recorded("cat_meow"), 0.05, 0.2), 0.15), peak=0.35)
    write("cat_hiss.wav", reverb(faded(recorded("cat_hiss"), 0.05, 0.2), 0.12), peak=0.3)
    write("cat_purr.wav", faded(recorded("cat_purr"), 0.15, 0.15), peak=0.4)
    write("pat.wav", reverb(faded(recorded("pat"), 0.0, 0.08), 0.06), peak=0.5)
    # A zombie, a machine whose voice is wearing out: a low, rough groan on one bit, which stutters and
    # drops out, and the snarl of its blow, a burst of the same through a torn loudspeaker. Square waves are
    # loud for their height: their peaks are lower than a recording's.
    moan = resampled(recorded("zombie_groan"), 0.9)
    groan = glitched(mix(scaled(crushed(moan, 6, 3), 0.35), one_bit(moan, 0.95)), seed=5, chance=0.24)
    write("zombie_groan.wav", reverb(torn_speaker(faded(groan, 0.02, 0.4), drive=1.6), 0.15), peak=0.4)
    snarl = recorded("zombie_gargle")[int(0.09 * SAMPLE_RATE) :]
    snarl = glitched(mix(scaled(crushed(snarl, 9, 3), 0.6), scaled(one_bit(resampled(snarl, 1.25), 0.85), 0.8)), seed=11, chance=0.3, piece=0.03)
    write("zombie_strike.wav", reverb(torn_speaker(faded(snarl, 0.0, 0.15), drive=3.0), 0.12), peak=0.24)
    # Its fists on a train's window: a dull blow the sheet metal rings of, and the glass rattling in its frame.
    blow = mix(
        normalize(resampled(recorded("wood_thud"), 0.85), 0.8),
        normalize(faded(resampled(recorded("metal_slam"), 0.85)[: int(0.4 * SAMPLE_RATE)], 0.0, 0.3), 0.4),
        normalize(faded(resampled(recorded("doorknob_rattle"), 1.3)[: int(0.35 * SAMPLE_RATE)], 0.0, 0.2), 0.7),
        offsets=[0.0, 0.05, 0.03],
    )
    write("zombie_pound.wav", reverb(blow, 0.14), peak=0.55)
    # A Porter, before it rushes: the whistle of a small engine, lower and hoarser, its steam behind it.
    whistle = resampled(recorded("steam_whistle"), 0.88)
    whistle = mix(torn_speaker(faded(whistle, 0.0, 0.2), drive=1.8), normalize(faded(recorded("train_air")[: int(0.9 * SAMPLE_RATE)], 0.05, 0.5), 0.3))
    write("porter_whistle.wav", reverb(whistle, 0.2, seconds=0.9), peak=0.6)
    # A Leech drinking a battery: arcs climbing between two rods, over a transformer's hum. A loop.
    drinking = mix(normalize(recorded("jacobs_ladder"), 0.8), normalize(recorded("transformer")[: len(recorded("jacobs_ladder"))], 0.35))
    write_one("leech_drinks.wav", seamless(drinking, len(recorded("jacobs_ladder"))), peak=0.5)
    # A blow landing on an animal: a dull, wet thud, with a short squelch. On a robot, the same weight on
    # sheet metal, which rings low and short, and the parts loose inside it.
    write("hit_flesh.wav", reverb(faded(recorded("punch"), 0.0, 0.15), 0.08), peak=0.55)
    dent = mix(
        normalize(recorded("punch"), 0.9),
        normalize(faded(resampled(recorded("metal_clang"), 0.6)[: int(0.3 * SAMPLE_RATE)], 0.0, 0.25), 0.6),
        normalize(faded(resampled(recorded("doorknob_rattle"), 1.2)[: int(0.3 * SAMPLE_RATE)], 0.0, 0.2), 0.35),
        offsets=[0.0, 0.0, 0.05],
    )
    write("hit_robot.wav", reverb(faded(dent, 0.0, 0.15), 0.1), peak=0.7)
    # The backgrounds and the places' sounds, looping seamlessly: a town at night, a winter night,
    # a metro tunnel; a transformer's hum, a boiler room, water dripping in a cellar (seconds
    # apart), a draught down a tunnel, a radio's noise, a fire, a river's rapids.
    write("ambience_city.wav", seamless(recorded("city_night"), len(recorded("city_night"))), peak=0.5)
    write("ambience_winter.wav", winter(24.0), peak=0.14)
    write("ambience_tunnel.wav", tunnel(30.0), peak=0.5)
    # What is behind the main menu.
    write_sides("ambience_title.wav", title_ambience(32.0), peak=0.8)
    for name, clip, peak in [
        ("ambient_hum.wav", "transformer", 0.45),
        ("ambient_boiler.wav", "boiler_room", 0.5),
        ("ambient_drip.wav", "cave_drips", 0.3),
        ("ambient_draught.wav", "underground_wind", 0.5),
        ("ambient_radio.wav", "radio_noise", 0.4),
        ("ambient_fire.wav", "fire", 0.45),
        ("ambient_rapids.wav", "river", 0.5),
    ]:
        sound = recorded(clip)
        write(name, seamless(sound, len(sound)), peak=peak)
    # Glass breaking: the crash, then shards ringing as they fall.
    write("glass_break.wav", reverb(recorded("glass"), 0.1), peak=0.6)
    # Doors: a hinge creaking open and the latch, a slam, a locked handle shaken, a heavy steel
    # door or a gate groaning on its hinges.
    write("door_open.wav", reverb(faded(recorded("door_creak")[: int(1.6 * SAMPLE_RATE)], 0.0, 0.3), 0.1), peak=0.4)
    write("door_close.wav", reverb(resampled(recorded("wood_thud"), 0.75), 0.15), peak=0.55)
    # A locked one is shaken hard enough for its leaf to knock in its frame.
    shaken = mix(faded(recorded("doorknob_rattle"), 0.0, 0.1), scaled(lowpass(recorded("wood_thud"), 0.6), 0.5), offsets=[0.0, 0.12])
    write("door_rattle.wav", reverb(shaken, 0.12), peak=0.55)
    # A handle pressed down, its bolt drawn; the wheel of a shelter's door spun, squeaking.
    write("door_handle.wav", reverb(faded(recorded("door_unlatch"), 0.005, 0.06), 0.1, seconds=0.25), peak=0.4)
    spun = faded(resampled(highpass(recorded("winch_ratchet"), 0.95), 0.8), 0.0, 0.08)
    write("door_wheel.wav", reverb(spun, 0.18, seconds=0.4), peak=0.45)
    write(
        "door_heavy.wav",
        reverb(
            mix(
                faded(resampled(recorded("door_creak")[: int(1.6 * SAMPLE_RATE)], 0.6), 0.0, 0.3),
                scaled(faded(recorded("metal_slam")[: int(1.8 * SAMPLE_RATE)], 0.0, 0.6), 0.6),
                offsets=[0.0, 2.2],
            ),
            0.2,
        ),
        peak=0.55,
    )
    # A train arriving brakes hard: steel squealing on steel, wavering, over the hiss of the brake
    # blocks, fading as it slows down.
    write("train_brakes.wav", reverb(faded(highpass(recorded("train_brakes"), 0.97), 0.3, 0.6), 0.2), peak=0.5)
    # The same as a loop, for as long as a brake lever is pulled: steel on steel, without the rumble of
    # the train it was recorded on. The air let out as the lever goes over.
    squeal = highpass(highpass(recorded("train_brakes")[int(0.15 * SAMPLE_RATE): int(2.4 * SAMPLE_RATE)], 0.85), 0.85)
    write_one("train_squeal.wav", seamless(squeal, len(squeal), fade_seconds=0.5), peak=0.6)
    write("train_air.wav", reverb(faded(recorded("train_air"), 0.0, 0.5), 0.12), peak=0.5)
    # A train's horn, its two chimes together, lower than the one recorded: its bells are bigger.
    write("train_horn.wav", reverb(faded(resampled(recorded("train_horn"), 0.86), 0.0, 0.5), 0.15), peak=0.9)
    # Two cars coupling: the heavy thump of the buffers, the ring of their steel, then the latch
    # dropping home.
    write("train_coupling.wav", reverb(resampled(recorded("metal_slam"), 0.75), 0.25), peak=0.9)
    # The lock of a coupler dropping home, or lifted: a heavy latch, its steel ringing; and a hook thrown on its
    # chain.
    latch = mix(resampled(recorded("truck_latch"), 0.62), scaled(faded(resampled(recorded("metal_clang"), 0.8), 0.0, 0.3), 0.45), offsets=[0.0, 0.03])
    write("train_latch.wav", reverb(faded(latch, 0.0, 0.2), 0.2), peak=0.7)
    links = resampled(recorded("chains"), 0.9)[: int(0.9 * SAMPLE_RATE)]
    write("train_chain.wav", reverb(faded(links, 0.01, 0.35), 0.15), peak=0.55)
    # A car's wheels over a joint of the rails; its side doors hissing open, then sliding shut on
    # their rubber; its wheels rolling and an engine's hum, as loops whose speed the game follows.
    write("rail_clack.wav", reverb(faded(highpass(recorded("rail_clack"), 0.98), 0.0, 0.15), 0.1), peak=0.85)
    write("train_door_open.wav", reverb(faded(recorded("train_doors")[: int(1.8 * SAMPLE_RATE)], 0.02, 0.5), 0.1), peak=0.45)
    write("train_door_close.wav", reverb(faded(recorded("train_doors"), 0.02, 0.2), 0.1), peak=0.5)
    rolling = recorded("train_rolling")
    write_one("train_rolling.wav", seamless(rolling, len(rolling)), peak=0.8)
    motor = recorded("train_motor")
    write_one("train_motor.wav", seamless(motor, len(motor), fade_seconds=0.4), peak=0.7)
    # A prop dragged over the ground, as a loop whose volume follows how fast it slides.
    scrape = highpass(recorded("stone_drag"), 0.95)
    write_one("prop_scrape.wav", seamless(scrape, len(scrape), fade_seconds=0.4), peak=0.6)
    rain = recorded("rain")
    write("rain.wav", seamless(rain, len(rain)), peak=0.5)
    # A car's alarm: its horn, a little tired, honking five times a loop, which starts and ends
    # between two honks.
    honk, period = faded(resampled(recorded("car_horn"), 0.92), 0.01, 0.1), 0.7
    honks = mix(*[honk] * 5, [0.0], offsets=[0.02 + k * period for k in range(5)] + [5 * period])
    write("car_alarm.wav", honks[: int(5 * period * SAMPLE_RATE)], peak=0.55)
    # The power failing: a breaker's thunk, then a transformer's hum dying away.
    thunk = resampled(recorded("metal_slam")[int(0.28 * SAMPLE_RATE): int(1.4 * SAMPLE_RATE)], 0.7)
    hum = normalize(winding_down(recorded("transformer"), 2.2), 0.7)
    write("power_down.wav", reverb(mix(faded(thunk, 0.0, 0.5), faded(hum, 0.02, 1.4)), 0.2), peak=0.55)
    # A distress call through a radio's static, three a loop: it wraps between two of them.
    call = recorded("morse_sos")
    write_one("radio_call.wav", seamless(call, len(call)), peak=0.4)
    # A samovar simmering: a coffee percolator, without the rumble of its room.
    simmer = highpass(recorded("percolator"), 0.95)
    write_one("samovar.wav", seamless(simmer, len(simmer)), peak=0.35)
    # The listener, a station's announcer gone blind, hunting by ear: relays ticking faster and faster over
    # what is left of its voice, and, when it has heard someone, the howl of its loudspeakers.
    clicks = crushed(faded(resampled(recorded("wooden_clicks"), 0.7), 0.0, 0.1), 5, 4)
    croak = resampled(recorded("crow_caw"), 0.5)
    croak = glitched(mix(scaled(crushed(croak, 10, 3), 0.5), scaled(one_bit(croak), 0.5)), seed=3, chance=0.35)
    write("listener_click.wav", reverb(mix(clicks, scaled(torn_speaker(faded(croak, 0.02, 0.3)), 0.16), offsets=[0.0, 0.05]), 0.12, seconds=0.35), peak=0.55)
    shriek = mix(
        faded(recorded("harpy_cry")[: int(1.5 * SAMPLE_RATE)], 0.0, 0.4),
        scaled(faded(resampled(recorded("blue_jay"), 0.45), 0.01, 0.3), 0.5),
    )
    shriek = glitched(mix(scaled(crushed(shriek, 4, 3), 0.8), scaled(one_bit(shriek, 0.6), 0.5)), seed=8, chance=0.16, piece=0.035)
    write("listener_scream.wav", reverb(torn_speaker(faded(shriek, 0.0, 0.3), drive=3.5), 0.2, seconds=0.5), peak=0.35)
    # A big lever thrown over: a lorry's latch slammed home, slowed down.
    write("lever.wav", reverb(faded(resampled(recorded("truck_latch"), 0.9), 0.0, 0.15), 0.15, seconds=0.25), peak=0.5)
    # Heavy chains running through a hoist, over the clicking of its ratchet: a loop, as long as five
    # turns of it.
    chains = resampled(recorded("chains"), 0.8)
    ratchet = normalize(faded(resampled(highpass(recorded("winch_ratchet"), 0.9), 0.6), 0.0, 0.1), 0.6)
    ratchets = mix(*[ratchet] * 6, offsets=[k * 0.77 for k in range(6)])
    write("hoist.wav", seamless(mix(chains, ratchets), len(chains), fade_seconds=0.4), peak=0.5)
    # A brick wall smashed through: the blow, its bricks tumbling, then the rubble settling.
    brick, stones = recorded("brick"), recorded("stones")
    blow = lowpass(resampled(recorded("explosion"), 0.6), 0.85)
    fall = [(0.6, 0.0, 1.0), (0.8, 0.07, 1.0), (0.7, 0.16, 0.9), (1.0, 0.3, 0.8), (0.75, 0.47, 0.8), (1.1, 0.68, 0.7), (0.9, 0.95, 0.6), (1.2, 1.3, 0.4)]
    write(
        "wall_break.wav",
        reverb(
            mix(
                scaled(blow, 0.8),
                *[scaled(resampled(brick, speed), gain) for speed, _, gain in fall],
                scaled(resampled(stones, 0.6), 2.2),
                scaled(resampled(stones, 0.75), 2.0),
                offsets=[0.0] + [start for _, start, _ in fall] + [0.05, 0.6],
            ),
            0.2,
        ),
        peak=0.7,
    )
    merchant()
    store()
    gate()


# The merchant's waltz, the game's own: each bar's tune (semitones from the A above middle C, beats; None is
# a pipe that no longer speaks) and what is played under it (semitones from the A two octaves, then one, below).
WALTZ = [
    ([(7, 2), (6, 1)], 0, (0, 3, 7)),
    ([(7, 1), (3, 1), (0, 1)], -5, (0, 3, 7)),
    ([(2, 2), (1, 1)], -5, (-1, 2, 7)),
    ([(2, 1), (-1, 1), (-5, 1)], 2, (-1, 2, 7)),
    ([(5, 2), (4, 1)], -5, (-1, 2, 5)),
    ([(5, 1), (2, 1), (-1, 1)], 2, (-1, 2, 5)),
    ([(3, 1), (None, 1), (3, 1)], 0, (0, 3, 7)),
    ([(0, 3)], -5, (0, 3, 7)),
    ([(8, 2), (7, 1)], 5, (0, 5, 8)),
    ([(8, 1), (5, 1), (0, 1)], 0, (0, 5, 8)),
    ([(7, 2), (6, 1)], 0, (0, 3, 7)),
    ([(7, 1), (3, 1), (0, 1)], -5, (0, 3, 7)),
    ([(9, 1), (6, 1), (2, 1)], 2, (0, 2, 6)),
    ([(7, 1), (None, 1), (-1, 1)], -5, (-1, 2, 5)),
    ([(0, 1), (3, 1), (2, 1)], 0, (0, 3, 7)),
    ([(0, 2)], -5, (0, 3)),
]
# Beats a second: `merchant.rs` moves its figures to it.
TEMPO = 2.1


def organ():
    """An old mechanical organ playing `WALTZ`, looping seamlessly: a harmonium's reeds, a bell and wooden clappers.
    Its bellows leak: each bar sinks a little in pitch, and what follows its first beat drags."""
    low, high = recorded("harmonium_low"), recorded("harmonium_high")
    bell, clap = resampled(recorded("counter_bell"), 1.25), recorded("wooden_clicks")[: int(0.09 * SAMPLE_RATE)]
    beat = 1.0 / TEMPO
    count = round(3 * len(WALTZ) * beat * SAMPLE_RATE)
    out = [0.0] * count

    def play(samples, at, gain):
        start = int(at * SAMPLE_RATE)
        for i, sample in enumerate(samples):
            out[(start + i) % count] += gain * sample

    def pipe(clip, semitones, beats, at, gain):
        sunk = 1.0 - 0.012 * ((at / beat) % 3) / 3
        note = resampled(clip[: int(6.0 * SAMPLE_RATE)], 2 ** (semitones / 12) * sunk)
        play(faded(note[: int(beats * beat * SAMPLE_RATE)], 0.025, 0.07), at, gain)

    for bar, (tune, bass, chord) in enumerate(WALTZ):
        start = 3 * bar * beat
        pipe(low, bass, 0.9, start, 0.9)
        for k in (1, 2):
            late = start + (k + 0.07) * beat
            for note in chord:
                pipe(high, note, 0.45, late, 0.26)
            play(clap, late, 0.3)
        at = start
        for note, beats in tune:
            if note is not None:
                # Two ranks of pipes, the higher one out of tune.
                pipe(high, 12 + note, beats * 0.93, at, 0.55)
                pipe(high, 24.25 + note, beats * 0.9, at + 0.012, 0.16)
            at += beats * beat * (1.0 if beats > 1 else 1.02)
        if bar % 2 == 0:
            play(bell, start, 0.8)
    return out


def merchant():
    """The merchant, an old automaton, its tram and the telephones it is called from."""
    # Out of its horn, more buzz than organ: no low end.
    tune = highpass(organ(), 0.9)
    write_one("merchant_organ.wav", tune, peak=0.6)
    # Its voice, a chip's as the zombies' are, but one that sells.
    patter = resampled(recorded("gibberish"), 0.88)
    patter = mix(scaled(crushed(patter, 4, 4), 0.7), scaled(one_bit(patter, 0.7), 0.35))
    spoken = torn_speaker(faded(glitched(patter[: int(2.3 * SAMPLE_RATE)], seed=5, chance=0.12), 0.0, 0.2), drive=1.6)
    write("merchant_speaks.wav", reverb(spoken, 0.12, seconds=0.35), peak=0.5)
    # Who can't pay is honked at, twice, the second one lower.
    honk = recorded("bulb_horn")[int(0.52 * SAMPLE_RATE): int(0.8 * SAMPLE_RATE)]
    honk = faded(honk, 0.005, 0.05)
    write("merchant_refuses.wav", reverb(mix(honk, resampled(honk, 0.78), offsets=[0.0, 0.3]), 0.12, seconds=0.35), peak=0.5)
    write("merchant_stamps.wav", reverb(faded(recorded("office_stamp"), 0.0, 0.1), 0.12, seconds=0.3), peak=0.7)
    write("merchant_rings.wav", faded(recorded("counter_bell"), 0.0, 0.4), peak=0.4)
    # Its tram's bell, struck twice by foot: a bell on a table, as low as one under a floor.
    gong = mix(resampled(recorded("tram_bell"), 0.52), scaled(resampled(recorded("tram_bell"), 1.04), 0.22))
    ding = mix(gong, scaled(gong, 0.85), offsets=[0.0, 0.3])
    write("merchant_bell.wav", reverb(faded(ding[: int(2.6 * SAMPLE_RATE)], 0.0, 1.2), 0.18), peak=0.7)
    write("merchant_ratchet.wav", reverb(faded(resampled(recorded("winch_ratchet"), 0.9), 0.0, 0.1), 0.12, seconds=0.25), peak=0.45)
    write("jaw_clacks.wav", faded(resampled(recorded("wooden_clicks")[: int(0.09 * SAMPLE_RATE)], 0.8), 0.0, 0.03), peak=0.5)
    write("shutter.wav", reverb(faded(recorded("shutter_roll"), 0.05, 0.5), 0.15), peak=0.55)
    # What is heard in a telephone: the line keeps the middle of a sound alone.
    def line(samples):
        return lowpass(highpass(samples, 0.88), 0.45)

    bell = line(recorded("telephone_bell"))
    write("phone_rings.wav", faded(bell, 0.02, 0.3), peak=0.35)
    lifted = recorded("handset")
    write("phone_answers.wav", mix(line(lifted), scaled(line(spoken), 1.4), offsets=[0.0, 0.5]), peak=0.45)
    write("phone_busy.wav", faded(line(recorded("busy_line")), 0.01, 0.1), peak=0.3)
    write("phone_clicks.wav", faded(lifted, 0.0, 0.1), peak=0.5)


# "The forest raised a little fir tree" (Leonid Beckman, 1903), as every New Year's tree there hears it: each bar's
# tune, a beat a note but the last of each half, in semitones from its key, and the chord under it.
FIR_TREE = [
    ([(4, 1), (4, 1), (2, 1), (4, 1)], (0, 4, 7)),
    ([(0, 1), (-5, 1), (-5, 1), (-5, 1)], (0, 4, 7)),
    ([(4, 1), (4, 1), (5, 1), (2, 1)], (-2, 2, 7)),
    ([(7, 3), (-5, 1)], (0, 4, 7)),
    ([(-3, 1), (-3, 1), (5, 1), (5, 1)], (0, 5, 9)),
    ([(4, 1), (2, 1), (0, 1), (-5, 1)], (0, 4, 7)),
    ([(4, 1), (4, 1), (2, 1), (4, 1)], (-1, 2, 7)),
    ([(0, 3), (-5, 1)], (0, 4, 7)),
]


def muzak():
    """What the department store's loudspeakers have played since its breaker was thrown, off the tape of 1979: a music
    box over a harmonium, stretched, wavering, lost under a glass vault. It loops."""
    tine, reeds = faded(recorded("music_box"), 0.0, 0.3), recorded("harmonium_high")
    beat = 0.66
    count = round(4 * len(FIR_TREE) * beat * SAMPLE_RATE)
    out = [0.0] * count

    def play(samples, at, gain):
        start = int(at * SAMPLE_RATE)
        for i, sample in enumerate(samples):
            out[(start + i) % count] += gain * sample

    for bar, (tune, chord) in enumerate(FIR_TREE):
        at = 4 * bar * beat
        for note in chord:
            pad = resampled(reeds, 2 ** ((note - 4) / 12) * 0.5)[: int(4 * beat * SAMPLE_RATE)]
            play(faded(pad, 0.5, 0.6), at, 0.05)
        for k, note in enumerate((chord[0] - 12, chord[1], chord[2], chord[1])):
            play(resampled(tine, 2 ** (note / 12) * 0.25), at + k * beat, 0.16)
        for note, beats in tune:
            # The tape is worn: no note is quite where the last one was.
            worn = 1.0 + 0.007 * math.sin(2.1 * at)
            play(resampled(tine, 2 ** (note / 12) * 0.5 * worn), at, 0.5)
            at += beats * beat
    # Out of horns high on the walls, then all round the nave.
    horn = lowpass(highpass(out, 0.9), 0.45)
    far = reverb(horn + horn[: 2 * SAMPLE_RATE], 1.0, seconds=0.0, size=3, longer=0.1, dark=0.45)
    # The end's echoes are over its beginning, for the loop not to be heard.
    far = far[count:] + far[2 * SAMPLE_RATE:count]
    return [0.55 * a + b for a, b in zip(horn, far)]


def store():
    """The department store: its breaker and its relays, the air under its broken vault, what its tape plays, its
    trolleys, a camera, and the automaton of its New Year's tree."""
    hum = normalize(resampled(recorded("transformer"), 0.9), 0.3)
    # A heavy door slammed far off, from its blow on.
    slam = recorded("metal_slam")[int(0.28 * SAMPLE_RATE):]
    switch = resampled(recorded("power_switch"), 0.8)
    write("power_up.wav", reverb(mix(switch, faded(hum[: int(2.6 * SAMPLE_RATE)], 0.9, 1.2), offsets=[0.0, 0.12]), 0.2), peak=0.7)
    clunk = resampled(recorded("contactor"), 0.72)
    write("relay.wav", reverb(mix(clunk, normalize(faded(lowpass(resampled(slam, 0.9)[: int(0.5 * SAMPLE_RATE)], 0.9), 0.0, 0.2), 0.5)), 0.3, seconds=1.2, size=2), peak=0.75)
    # A shutter snaps, the flash cracks, then its charge whines back up.
    write("camera_flash.wav", reverb(faded(recorded("camera_flash"), 0.0, 0.6), 0.08, seconds=0.3), peak=0.55)
    # Its steps: a weight of iron on marble, and the bells sewn on its coat.
    bells = recorded("sleigh_bells")
    thump = lowpass(resampled(slam, 0.6)[: int(0.5 * SAMPLE_RATE)], 0.93)
    step = mix(normalize(faded(thump, 0.0, 0.3), 0.9), normalize(faded(bells[int(0.55 * SAMPLE_RATE): int(1.3 * SAMPLE_RATE)], 0.01, 0.4), 0.42), offsets=[0.0, 0.05])
    write("frost_bells.wav", reverb(step, 0.16), peak=0.7)
    # Its staff on the floor: the blow, the ice that runs from it, the glass of every window round.
    ice = recorded("lake_ice")
    blow = mix(
        normalize(lowpass(resampled(recorded("explosion"), 0.8), 0.85), 0.9),
        normalize(resampled(ice, 0.55), 0.9),
        normalize(resampled(ice, 1.1), 0.5),
        normalize(faded(resampled(recorded("glass"), 1.35), 0.1, 0.3), 0.28),
        offsets=[0.0, 0.03, 0.22, 0.12],
    )
    write("frost_strike.wav", reverb(faded(blow, 0.0, 0.4), 0.22, seconds=1.2), peak=0.85)
    # What is left of its laugh, on a chip that skips, its reel slowing down.
    laugh = resampled(recorded("santa_laugh"), 0.62)
    laugh = glitched(mix(scaled(crushed(laugh, 7, 3), 0.8), scaled(one_bit(laugh, 0.9), 0.45)), seed=24, chance=0.14, piece=0.06)
    write("frost_laugh.wav", reverb(torn_speaker(faded(laugh, 0.0, 0.3), drive=1.8), 0.25, seconds=1.2, size=2), peak=0.5)
    rattle = highpass(recorded("trolley_rattle"), 0.9)
    write_one("trolley.wav", seamless(rattle, len(rattle)), peak=0.6)
    write_one("ambience_muzak.wav", muzak(), peak=0.32)
    write_one("ambience_hall.wav", hall(26.0), peak=0.4)


def gate():
    """The sealed gate: a fuse as heavy as a sack of coal going home between its jaws, and torn out of them; tons of
    steel leaving the ground, or coming to their stops; its siren, a motor's, at full speed. And a flashlight's switch."""
    slam = recorded("metal_slam")[int(0.28 * SAMPLE_RATE):]
    hum = normalize(resampled(recorded("transformer"), 0.8), 0.32)
    blow = normalize(faded(resampled(slam, 0.95)[: int(0.7 * SAMPLE_RATE)], 0.0, 0.3), 0.8)
    knives = normalize(resampled(recorded("contactor"), 0.6), 0.75)
    spark = normalize(resampled(recorded("power_switch"), 1.2), 0.5)
    home = mix(blow, knives, spark, faded(hum[: int(1.9 * SAMPLE_RATE)], 0.3, 1.2), offsets=[0.0, 0.07, 0.1, 0.15])
    write("fuse_in.wav", reverb(home, 0.2), peak=0.75)
    # The hum runs down as what it fed does.
    torn = mix(
        spark,
        normalize(faded(resampled(recorded("metal_clang"), 0.55), 0.0, 0.3), 0.7),
        faded(resampled(hum, 0.6)[: int(1.1 * SAMPLE_RATE)], 0.0, 1.0),
        scaled(knives, 0.7),
        offsets=[0.0, 0.03, 0.0, 0.12],
    )
    write("fuse_out.wav", reverb(torn, 0.2), peak=0.7)
    heavy = mix(
        normalize(resampled(slam, 0.42), 0.9),
        normalize(lowpass(resampled(recorded("explosion"), 0.5), 0.9), 0.7),
        normalize(faded(resampled(recorded("chains"), 0.7)[: int(1.4 * SAMPLE_RATE)], 0.02, 0.9), 0.3),
        offsets=[0.0, 0.0, 0.12],
    )
    write("gate_slam.wav", reverb(faded(heavy, 0.0, 0.8), 0.28, seconds=1.4, size=2), peak=0.9)
    # From a horn, down a tunnel: its walls are in it, for a loop to have no end to them.
    wail = highpass(recorded("siren"), 0.97)
    wail = mix(scaled(wail, 0.8), lowpass(reverb(wail, 0.6, seconds=0.1, size=2, longer=0.08, dark=0.4), 0.55))
    count = len(recorded("siren"))
    write_one("siren.wav", seamless(wail[int(0.6 * SAMPLE_RATE):count], count - int(0.6 * SAMPLE_RATE), fade_seconds=0.6), peak=0.6)
    write("torch_click.wav", reverb(faded(recorded("torch_switch"), 0.0, 0.03), 0.05, seconds=0.2), peak=0.4)


def hall(duration):
    """A great room open to the winter: the wind across a hole in its glass, its iron working in the cold, a pane that
    lets go somewhere."""
    count = int(duration * SAMPLE_RATE)
    wind = recorded("underground_wind")
    wind = [wind[i % len(wind)] for i in range(count + SAMPLE_RATE)]
    air = lowpass(seamless(resampled(wind, 0.8), int(count * 1.0) + SAMPLE_RATE // 2), 0.6)[:count]
    events = [0.0] * count

    def place(samples, at, gain):
        for i, sample in enumerate(samples):
            events[(int(at * SAMPLE_RATE) + i) % count] += gain * sample

    creak = resampled(recorded("door_creak")[: int(1.2 * SAMPLE_RATE)], 0.42)
    groan = lowpass(resampled(recorded("metal_slam"), 0.3), 0.92)
    shard = highpass(recorded("glass")[int(0.35 * SAMPLE_RATE):], 0.6)
    for sound, at, gain in ((creak, 3.0, 0.32), (groan, 9.5, 0.8), (shard, 15.2, 0.16), (creak, 19.0, 0.2), (groan, 23.0, 0.5)):
        place(faded(sound, 0.05, 0.4), at, gain)
    far = reverb(events + events[: 3 * SAMPLE_RATE], 1.0, seconds=0.0, size=3, longer=0.12, dark=0.4)
    far = far[count:] + far[3 * SAMPLE_RATE:count]
    return [1.1 * a + 0.9 * b for a, b in zip(normalize(air, 0.5), far)]


def seamless(out, count, fade_seconds=0.5):
    """Crossfades the end of `out` into its start: a loop of `count - fade` samples."""
    fade = int(fade_seconds * SAMPLE_RATE)
    out = list(out[:count])
    for i in range(fade):
        a = i / fade
        out[i] = out[i] * a + out[count - fade + i] * (1 - a)
    return out[: count - fade]


def cavern(samples):
    """The bottom of the tunnels, for the main menu alone: a longer, darker tail than `tunnel_reverb`'s, a little
    after the sound, for what strikes to stay sharp."""
    return mix(samples, reverb(samples, 1.0, seconds=3.4, size=3, longer=0.1, dark=0.5), offsets=[0.0, 0.028])


def title_ambience(duration):
    """Behind the main menu, in a car running through the dark, looping seamlessly, left and right: its motor slowed
    down to a drone, the wheels under the floor, the wind down the bore. Far off, steel settles and groans, and once
    a loop something that may be a voice."""
    count = int(duration * SAMPLE_RATE)

    def looped(name, speed, start=0.0):
        clip = resampled(recorded(name), speed)
        clip = seamless(clip, len(clip), fade_seconds=0.8)
        first = int(start * len(clip))
        return normalize([clip[(first + i) % len(clip)] for i in range(count)], 1.0)

    # The brakes' squeal six times slower.
    steel = highpass(recorded("train_brakes")[int(0.15 * SAMPLE_RATE): int(1.6 * SAMPLE_RATE)], 0.85)
    steel = lowpass(lowpass(resampled(steel, 0.16), 0.8), 0.8)
    far = [
        # What, when (seconds), how loud, and how far to the right, from 0 to 1.
        (lowpass(resampled(recorded("metal_slam"), 0.32), 0.85), 2.5, 1.0, 0.25),
        (faded(steel, 3.0, 4.0), 8.0, 0.45, 0.8),
        (lowpass(resampled(recorded("explosion"), 0.35), 0.93), 19.0, 1.0, 0.6),
        (faded(lowpass(resampled(recorded("zombie_groan"), 0.5), 0.88), 0.8, 2.0), 23.0, 0.5, 0.2),
    ]
    # The low end is the same on both sides, as speakers want it; what is over it starts elsewhere in its
    # recording on each, as wide as the tunnel is.
    motor = lowpass(lowpass(looped("train_motor", 0.42), 0.92), 0.92)
    hum = lowpass(lowpass(looped("transformer", 0.5), 0.96), 0.96)
    drone = [1.3 * a + 0.5 * b for a, b in zip(motor, hum)]
    sides = []
    for side in (0, 1):
        wheels = lowpass(looped("train_rolling", 0.72, 0.4 * side), 0.75)
        wind = looped("underground_wind", 0.7, 0.45 * side)
        events = [0.0] * count
        for sound, at, gain, right in far:
            sound = normalize(sound, gain * math.sqrt(right if side else 1.0 - right))
            start = int((at + 0.013 * side) * SAMPLE_RATE)
            for i, sample in enumerate(sound):
                events[(start + i) % count] += sample
        echoed = cavern(events)
        for i in range(count, len(echoed)):
            echoed[i - count] += echoed[i]
        out = []
        for i in range(count):
            # The wind comes and goes once a loop.
            gust = 0.3 + 0.7 * math.sin(math.pi * i / count) ** 2
            out.append(drone[i] + 0.3 * wheels[i] + 0.35 * gust * wind[i] + 1.1 * echoed[i])
        # Pushed into a tape's own limit: thicker, and heard on small speakers too.
        sides.append(seamless([math.tanh(1.8 * s) for s in highpass(out, 0.99)], count))
    return sides


def winter(duration):
    """A winter night in the taiga, dead calm: far away, a dog barks, and a diesel locomotive sounds
    its horn once."""
    count = int(duration * SAMPLE_RATE)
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
    return seamless(events, count)


def tunnel(duration):
    """Down a metro tunnel, looping seamlessly: the room tone of a great hollow space, the steel
    booming as it settles, and once a loop a train far off, swelling and dying away, all through
    the tunnel's echo. Water drips where a module says (`ambient_drip`), seconds apart."""
    count = int(duration * SAMPLE_RATE)
    tone = recorded("tunnel_room")
    room = [tone[i % len(tone)] for i in range(count)]
    # The rolling of a car, slowed and muffled: a train in another tunnel, from a third to two thirds
    # of the loop.
    far = lowpass(resampled(recorded("train_rolling"), 0.6), 0.93)
    events = [0.0] * count
    def place(sound, at):
        start = int(at * SAMPLE_RATE)
        for j, sample in enumerate(sound):
            events[(start + j) % count] += sample
    for k, at in enumerate((4.0, 17.5)):
        # Steel booming far down the bore as it settles.
        place(scaled(lowpass(resampled(recorded("metal_slam"), 0.4 + 0.1 * k), 0.8), 0.2), at)
    swell = int(duration * 0.34 * SAMPLE_RATE)
    place([far[i % len(far)] * 0.8 * math.sin(math.pi * i / swell) ** 2 for i in range(swell)], duration * 0.33)
    echoed = tunnel_reverb(events)
    # The echoes past the end ring on at the start of the next loop.
    for i in range(count, len(echoed)):
        echoed[i - count] += echoed[i]
    return seamless([a * 3.0 + b for a, b in zip(room, echoed[:count])], count)


if __name__ == "__main__":
    main()
