#!/usr/bin/env python3
"""Generates the game's sound effects into crates/client/assets/sounds/.

The sounds are synthesized (sine sweeps and filtered noise), so they're original and free of any
licence. The output is deterministic: running this again produces the same files. Only the Python
standard library is needed:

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


def mix(*tracks, offsets=None):
    offsets = offsets or [0.0] * len(tracks)
    length = max(int(offset * SAMPLE_RATE) + len(track) for track, offset in zip(tracks, offsets))
    out = [0.0] * length
    for track, offset in zip(tracks, offsets):
        start = int(offset * SAMPLE_RATE)
        for i, sample in enumerate(track):
            out[start + i] += sample
    return out


def normalize(samples, peak):
    loudest = max(abs(sample) for sample in samples) or 1.0
    return [sample * peak / loudest for sample in samples]


def write(name, samples, peak):
    OUTPUT.mkdir(parents=True, exist_ok=True)
    samples = normalize(samples, peak)
    with wave.open(str(OUTPUT / name), "wb") as file:
        file.setnchannels(1)
        file.setsampwidth(2)
        file.setframerate(SAMPLE_RATE)
        file.writeframes(b"".join(struct.pack("<h", round(s * 32767)) for s in samples))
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
    # Gameplay.
    write(
        "footstep.wav",
        mix(noise(0.08, 0.018, 1.0, 0.82, seed=1), sweep(110, 70, 0.06, decay=0.015, amplitude=0.6)),
        peak=0.45,
    )
    write(
        "jump.wav",
        mix(sweep(240, 560, 0.16, shape=0.6, amplitude=0.7), noise(0.16, 0.05, 0.5, 0.6, seed=2)),
        peak=0.4,
    )
    write(
        "land.wav",
        mix(sweep(90, 40, 0.18, decay=0.05), noise(0.14, 0.03, 0.9, 0.9, seed=3)),
        peak=0.6,
    )
    # Items.
    write(
        "item_pick_up.wav",
        mix(sweep(420, 640, 0.07, decay=0.03), sweep(640, 900, 0.09, decay=0.035), offsets=[0, 0.05]),
        peak=0.4,
    )
    write(
        "item_throw.wav",
        mix(noise(0.2, 0.06, 1.0, 0.75, seed=4), sweep(420, 180, 0.16, decay=0.06, amplitude=0.4)),
        peak=0.4,
    )
    write("item_select.wav", mix(sweep(700, 620, 0.03, decay=0.008), noise(0.03, 0.008, 0.4, 0.5, seed=5)), peak=0.25)
    write(
        "item_swing.wav",
        mix(noise(0.26, 0.08, 1.0, 0.88, seed=6), sweep(160, 90, 0.2, decay=0.08, amplitude=0.4)),
        peak=0.5,
    )
    write(
        "item_shot.wav",
        mix(sweep(1400, 180, 0.18, decay=0.06, shape=0.5), noise(0.12, 0.02, 0.8, 0.4, seed=7)),
        peak=0.45,
    )


if __name__ == "__main__":
    main()
