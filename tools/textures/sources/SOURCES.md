# Photographed sources

Texture photographs from [Poly Haven](https://polyhaven.com), released under
[Creative Commons 0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain: no
attribution required, credited here all the same). `tools/generate_textures.py` grades each to the
colour of the texture it replaces and limits it to 256 colours.

Each was made once from the asset's 1k diffuse map, shrunk to the size of the game's texture (the
small tiles laid 2 by 2 first, to keep their size):

```sh
magick <name>_diff_1k.jpg -filter Box -resize <size>x<size>! -unsharp 0x0.6 -strip -define png:color-type=2 <name>.png
```

Add a photograph only if it is public domain, and list it here.

| Source | Photograph | Author |
|---|---|---|
| `asphalt.png` | [Asphalt 01](https://polyhaven.com/a/asphalt_01) | Dario Barresi, Charlotte Baglioni |
| `bricks.png` | [Red Brick 03](https://polyhaven.com/a/red_brick_03) | Rob Tuytel |
| `cobbles.png` | [Cobblestone Floor 08](https://polyhaven.com/a/cobblestone_floor_08) | Rob Tuytel |
| `concrete.png` | [Concrete Floor 02](https://polyhaven.com/a/concrete_floor_02) | Rob Tuytel |
| `dirt.png` | [Rocks Ground 02](https://polyhaven.com/a/rocks_ground_02) | Rob Tuytel |
| `flagstones.png` | [Large Square Pattern 01](https://polyhaven.com/a/large_square_pattern_01) | Rob Tuytel |
| `iron.png` | [Metal Plate 02](https://polyhaven.com/a/metal_plate_02) | Rob Tuytel |
| `planks.png` | [Weathered Brown Planks](https://polyhaven.com/a/weathered_brown_planks) | Dimitrios Savva, Rico Cilliers |
| `plaster.png` | [Plastered Wall](https://polyhaven.com/a/plastered_wall) | Amal Kumar |
| `rust.png` | [Rusty Metal 04](https://polyhaven.com/a/rusty_metal_04) | Amal Kumar |
| `sand.png` | [Coast Sand 01](https://polyhaven.com/a/coast_sand_01) | Rob Tuytel |
| `slate.png` | [Roof Slates 03](https://polyhaven.com/a/roof_slates_03) | Rob Tuytel |
| `small_tiles.png` | [Worn Tile Floor](https://polyhaven.com/a/worn_tile_floor) | Dimitrios Savva |
| `stone.png` | [Medieval Blocks 03](https://polyhaven.com/a/medieval_blocks_03) | Rob Tuytel |
| `tile.png` | [Clay Roof Tiles 02](https://polyhaven.com/a/clay_roof_tiles_02) | Amal Kumar |
