# The ground of a generated world (`WG-GM1`, takes in WG-LU2b)

Heath, scree, river gravel, ploughed soil: which material lies where in a world made from text files. Until now such a world had no ground layers: one default texture everywhere,
tinted by height and slope (`FALLBACK_LOOK` in `sf_worldgen/src/tiles.rs`, a named scaffold: "removal path: every guide carries ground layers"), and a field showed by its crops alone.

## Owner
- 2026-12-25, 09:40: "Same for world generation etc.": as much of it as possible today. 2026-11-26, land use: "use as much Magna Urbis as we can"; ground layers of fields are WG-LU2b, answered that day
  (`worldgen-landuse.md`, "Owner answers"). There is nothing to choose for a player here: it fills in what the plan left bare, so it has no page. The look is the owner's to judge.

## Industry comparison
Opened 2026-12-25:
- [Luanti `lua_api.md`](https://github.com/luanti-org/luanti/blob/15baa4508b1ccec45034bf2d054f92c679a78e19/doc/lua_api.md) "Biome definition": a biome is a row of data with its own top material, stone and riverbed
  (`node_top`, `node_stone`, `node_riverbed`), chosen by heat, humidity and height. **Taken: rows of data, the river bed as a case of its own.**
- [Veloren `world/src/column.rs`](https://github.com/veloren/veloren/blob/7534cf6630c8a670aa5b5e21090ec59cd4479d25/world/src/column.rs) lines 950-1060: ground colour from temperature and humidity in code, cliffs a stone of
  their own, two noises mixing near kinds so no area is one colour. **Taken: patches of a second material inside a kind. Not taken: rules in code.**
- [Terrain3D `shader_design.md`](https://github.com/TokisanGames/Terrain3D/blob/ea9067bfcecf8f91d2db0cf96697b4ff7010f5a7/doc/docs/shader_design.md): the autoshader picks from slope and height in the shader, live. **Not taken:** climate, rock, water
  and fields are not in our shader, and footsteps, grass and trails read the same layer maps on the CPU. A small map (4 m cells) is made once instead.

## Reuse check
- Ours, all in use for the 10x map: `sf_worldgen::layers` (`layers.json`, `layers.u16`: a grid of materials, blended by distance, with its graphics card twin and far colour), `LayerField`, the layer arrays of the game's
  bake. **Only the writer was missing.** Water distance (`WaterMask`), roads and houses (`Clearings`), fields (`LandUse`), rock and climate maps: as the grass file reads them (`world/cover.rs`).
- Crates, Bevy: nothing to take; this is a table over our own maps.

## The file (`<world>.materials.toml`, named by the recipe's `materials`)
Copied into the world folder as `materials.toml`; format and words: `sf_worldgen/src/world/materials.rs`. `[material.<name>]` gives each its colour; the first `[[ground]]` row that fits a point says what lies there: by climate
class, rock, mapped cliff, slope, distance to inland water, height over the sea, distance to a road, near houses, kind of worked land, and a share of patches. Borders between climates and rocks wander by noise, so the
8 m grid never shows. One more material needs: two entries in the file.

Made by `scrib-worldgen world-ground <folder>` after water, roads, houses and fields, before rocks and plants (`scrib-worldgen/tools/bake-world.sh`); by `world` itself when it bakes everything.

**A game's own textures.** The names are the world's. A game says which of its terrain layers stands for each: `bevyrrowind/base/worldgen/ground_materials.toml`, by the world's name, first record that the bake has. A material without one
keeps its colour: far ground shows it exactly, near ground is the default texture in that colour. Read at load, no bake of the world.

## Tests
On a small made-up world: each row's material exactly where its condition holds; the same files twice; unknown class, rock or material refused; without the file no layers and the old look; a renamed material takes the record, an unknown one its colour.

## Open
- Nobody has seen it. Every number and colour is a guess. No frame cost measured: 4 M cells, 8 MB on disk a world.
- No live switch: it is part of the made-up world (take `materials` out of the recipe and bake: the old look). Morrowind's map is not touched.
- Snow and wet ground come from the weather, not from here. Bridges, yards and field ways: `sites.md`, WG-LU2e.
