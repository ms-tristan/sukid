# Photographed sources

Texture photographs and scans from [Poly Haven](https://polyhaven.com) and
[OpenGameArt](https://opengameart.org), released under
[Creative Commons 0](https://creativecommons.org/publicdomain/zero/1.0/) (public domain: no
attribution required, credited here all the same). `tools/generate_textures.py` grades each to the
colour of the texture it replaces and limits it to 256 colours.

Each was made once from the asset's 1k diffuse map, shrunk to the size of the game's texture (256 px, 128 for
what covers little and for Kedrovy's ground; the small tiles laid 2 by 2 first, to keep their size):

```sh
magick <name>_diff_1k.jpg -filter Box -resize <size>x<size>! -unsharp 0x0.6 -strip -define png:color-type=2 <name>.png
```

`spray.png` is the paint's opacity (dark where it is thickest), from `normal_opacity/brush037.png` in the
asset's zip:

```sh
magick brush037.png -alpha extract -negate -bordercolor white -border 40 -crop 590x590+23+47 +repage -level 12%,100% -filter Box -resize 128x128! -strip -define png:color-type=2 spray.png
```

Add a photograph only if it is public domain, and list it here.

| Source | Photograph | Author |
|---|---|---|
| `asphalt.png` | [Asphalt 01](https://polyhaven.com/a/asphalt_01) | Dario Barresi, Charlotte Baglioni |
| `bark.png` | [Bark Brown 02](https://polyhaven.com/a/bark_brown_02) | Rob Tuytel |
| `birch.png` | [Bark Platanus](https://polyhaven.com/a/bark_platanus) | Dimitrios Savva |
| `boards.png` | [Rough Wood](https://polyhaven.com/a/rough_wood) | Rob Tuytel |
| `bricks.png` | [Red Brick 03](https://polyhaven.com/a/red_brick_03) | Rob Tuytel |
| `canvas.png` | [Denim Fabric](https://polyhaven.com/a/denim_fabric) | Rob Tuytel |
| `carpet.png` | [Dirty Carpet](https://polyhaven.com/a/dirty_carpet) | Rohit Seervi |
| `cast_iron.png` | [Rust Coarse 01](https://polyhaven.com/a/rust_coarse_01) | Dimitrios Savva, Rico Cilliers |
| `chipped_paint.png` | [Green Metal Rust](https://polyhaven.com/a/green_metal_rust) | Rob Tuytel |
| `coal.png` | [Large Pebbles](https://polyhaven.com/a/large_pebbles) | Charlotte Baglioni |
| `cobbles.png` | [Cobblestone Floor 08](https://polyhaven.com/a/cobblestone_floor_08) | Rob Tuytel |
| `concrete.png` | [Concrete Floor 02](https://polyhaven.com/a/concrete_floor_02) | Rob Tuytel |
| `corrugated.png` | [Corrugated Iron](https://polyhaven.com/a/corrugated_iron) | Jenelle van Heerden, Dimitrios Savva |
| `crackle.png` | [Worn Cracked Plaster](https://polyhaven.com/a/worn_cracked_plaster) | Amal Kumar |
| `curtain.png` | [Denim Fabric 03](https://polyhaven.com/a/denim_fabric_03) | colormass, Rico Cilliers |
| `dirt.png` | [Rocks Ground 02](https://polyhaven.com/a/rocks_ground_02) | Rob Tuytel |
| `fabric.png` | [Fabric Pattern 05](https://polyhaven.com/a/fabric_pattern_05) | Rob Tuytel |
| `flagstones.png` | [Large Square Pattern 01](https://polyhaven.com/a/large_square_pattern_01) | Rob Tuytel |
| `foliage.png` | [Forest Leaves 02](https://polyhaven.com/a/forest_leaves_02) | Rob Tuytel |
| `forest_snow.png` | [Asphalt Snow](https://polyhaven.com/a/asphalt_snow) | eye-candy.xyz |
| `glazed_tiles.png` | [Long White Tiles](https://polyhaven.com/a/long_white_tiles) | Jenelle van Heerden, Sergej Majboroda |
| `ice.png` | [Snow Field Aerial](https://polyhaven.com/a/snow_field_aerial) | Rob Tuytel |
| `iron.png` | [Metal Plate 02](https://polyhaven.com/a/metal_plate_02) | Rob Tuytel |
| `linoleum.png` | [Old Linoleum Flooring 01](https://polyhaven.com/a/old_linoleum_flooring_01) | Charlotte Baglioni |
| `marble.png` | [Marble 01](https://polyhaven.com/a/marble_01) | Rob Tuytel |
| `needles.png` | [Forest Floor](https://polyhaven.com/a/forest_floor) | eye-candy.xyz |
| `packed_snow.png` | [Snow Floor](https://polyhaven.com/a/snow_floor) | eye-candy.xyz |
| `paint.png` | [Rusty Painted Metal](https://polyhaven.com/a/rusty_painted_metal) | Amal Kumar |
| `parquet.png` | [Herringbone Parquet](https://polyhaven.com/a/herringbone_parquet) | Jenelle van Heerden, Sergej Majboroda |
| `planks.png` | [Weathered Brown Planks](https://polyhaven.com/a/weathered_brown_planks) | Dimitrios Savva, Rico Cilliers |
| `plaster.png` | [Plastered Wall](https://polyhaven.com/a/plastered_wall) | Amal Kumar |
| `rosewood.png` | [Rosewood Veneer1](https://polyhaven.com/a/rosewood_veneer1) | Jenelle van Heerden |
| `rust.png` | [Rusty Metal 04](https://polyhaven.com/a/rusty_metal_04) | Amal Kumar |
| `sand.png` | [Coast Sand 01](https://polyhaven.com/a/coast_sand_01) | Rob Tuytel |
| `slate.png` | [Roof Slates 03](https://polyhaven.com/a/roof_slates_03) | Rob Tuytel |
| `small_tiles.png` | [Worn Tile Floor](https://polyhaven.com/a/worn_tile_floor) | Dimitrios Savva |
| `snow.png` | [Snow 02](https://polyhaven.com/a/snow_02) | Rob Tuytel |
| `snow_ground.png` | [Snow 03](https://polyhaven.com/a/snow_03) | Rob Tuytel |
| `spray.png` | [~100 grunge brushstrokes and splatters set](https://opengameart.org/content/100-grunge-brushstrokes-and-splatters-set) | Dino0040 |
| `stone.png` | [Medieval Blocks 03](https://polyhaven.com/a/medieval_blocks_03) | Rob Tuytel |
| `tile.png` | [Clay Roof Tiles 02](https://polyhaven.com/a/clay_roof_tiles_02) | Amal Kumar |
| `wallpaper.png` | [Decrepit Wallpaper](https://polyhaven.com/a/decrepit_wallpaper) | Rob Tuytel |
| `wallpaper_alt.png` | [Peeling Painted Wall](https://polyhaven.com/a/peeling_painted_wall) | Dimitrios Savva |
| `wood.png` | [Fine Grained Wood](https://polyhaven.com/a/fine_grained_wood) | Rob Tuytel |
