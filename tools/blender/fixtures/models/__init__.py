"""Every fixture, by the name of its files. Each module builds a few of them."""

from . import (doors, furniture, garages, handcar, industry, metro, nature, panel, public, street, train,
               vehicles, yard)

REGISTRY = {}
for module in (doors, furniture, garages, handcar, industry, metro, nature, panel, public, street, train,
               vehicles, yard):
    REGISTRY.update(module.FIXTURES)
