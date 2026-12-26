"""Builds the game's fixtures: their models and their layouts (see kit.py).

    blender -b --factory-startup --python tools/blender/fixtures/build.py            # all of them
    blender -b --factory-startup --python tools/blender/fixtures/build.py -- garages  # some

Deterministic: the same script writes the same files. After changing a layout, rebuild the game.
"""

import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from models import REGISTRY  # noqa: E402


def main():
    argv = sys.argv[sys.argv.index("--") + 1:] if "--" in sys.argv else []
    names = argv or sorted(REGISTRY)
    unknown = [name for name in names if name not in REGISTRY]
    if unknown:
        raise SystemExit(f"unknown fixtures: {', '.join(unknown)} (known: {', '.join(sorted(REGISTRY))})")
    for name in names:
        fixture = REGISTRY[name]()
        # The doors, their handles and the vehicles are drawn by the client alone: the rules know a door's size
        # from its style, a vehicle's from its kind. A train's car writes its own layout (see
        # models/train.py).
        fixture.save(layout=not name.startswith(("door_", "handle_", "vehicle_", "train_")))


main()
