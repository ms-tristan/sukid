"""Every fixture, by the name of its files. Each module builds a few of them."""

from . import doors, garages, industry, metro, nature, panel, public, street, train, vehicles, yard

REGISTRY = {}
for module in (doors, garages, industry, metro, nature, panel, public, street, train, vehicles,
               yard):
    REGISTRY.update(module.FIXTURES)
