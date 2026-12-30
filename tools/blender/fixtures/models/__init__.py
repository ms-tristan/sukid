"""Every fixture, by the name of its files. Each module builds a few of them."""

from . import (automata, charger, coupling, doors, furniture, garages, gate, gears, handcar, industry, kits, merchant, metro, nature, panel, public, store, street, train,
               univermag, upgrades, vehicles, yard)

REGISTRY = {}
for module in (automata, charger, coupling, doors, furniture, garages, gate, gears, handcar, industry, kits, merchant, metro, nature, panel, public, store, street, train,
               univermag, upgrades, vehicles, yard):
    REGISTRY.update(module.FIXTURES)
