"""Every fixture, by the name of its files. Each module builds a few of them."""

from . import (coupling, doors, furniture, garages, handcar, industry, metro, nature, panel, public, street, train,
               upgrades, vehicles, yard)

REGISTRY = {}
for module in (coupling, doors, furniture, garages, handcar, industry, metro, nature, panel, public, street, train,
               upgrades, vehicles, yard):
    REGISTRY.update(module.FIXTURES)
