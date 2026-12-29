"""Every fixture, by the name of its files. Each module builds a few of them."""

from . import (charger, coupling, doors, furniture, garages, gears, handcar, industry, metro, nature, panel, public, street, train,
               upgrades, vehicles, yard)

REGISTRY = {}
for module in (charger, coupling, doors, furniture, garages, gears, handcar, industry, metro, nature, panel, public, street, train,
               upgrades, vehicles, yard):
    REGISTRY.update(module.FIXTURES)
