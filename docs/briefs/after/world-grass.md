# Grass on generated worlds (row `world-grass`, lane playtest)
**For the owner:** scene `world-walk` (Skerry Sound), panel (Insert), switch "Grass" (`groundcover.blades.enabled`, off by default). The world must be baked again first, with the command in the scene's text. Look for:
meadow on the low ground, moss and ferns under the trees, short tufts on the fells; none in water, on roads or on cliffs. The dry world: the same command with `redstep_tableland`.

Branch `claude/after-world-grass`, from `claude/after` cb6ad2d88. In `claude/after`. CI never ran; clippy of the crates it touches and the tests `world::` (13), `groundcover` (31), `terrain_ground` (7) are green.

## Built
- One text file per world, `<world>.cover.toml` beside its species file (format: `sf_worldgen/src/world/cover.rs`): looks, kinds of grass, and rows "climate class + rock gives these kinds, so dense". The recipe names it (`cover = "..."`);
  a bake checks it against the world's own classes and rocks and copies it into the folder. Nothing is baked: change `cover.toml` in the folder and open the world again. One more kind needs: a file.
- Kinds thin into each other over one map sample (8 m). Inland water, roads (`road_m`), building sites and mapped cliffs stay bare; each kind has its steepest slope and its distance from water.
- Engine: `GroundFields` (`sf_groundcover`), `TerrainGround::with_fields` (`sf_groundcover_bevy`): any host whose terrain has no layer maps can say what grows. The data of a grass look and its translation moved, unchanged, from the game to `sf_groundcover::styles` and `sf_groundcover_bevy::styles`.
- Game: `view world:<folder>` takes the folder's file instead of Morrowind's land textures; without one all is as before.

## Not known
- Nobody has seen it: no graphics card here. All numbers in the two files are guesses. No cost measured.
- Grass grows through rocks and tree trunks: the scattered rocks are not exclusions yet (`OverrideSet::exclusions`; the game's `groundcover_statics` reads baked models only).
- Blades only, no plants with a model. Grass does not know the shade of the trees above it, only the class.
- The live filter (`worldgen.filter`) changes the ground's heights; standing grass keeps its old ones until its block is left.

## Next
1. The rocks and trunks near the walker as exclusions. 2. The sample's generated world (`claude/after-sample-world`, `sf_world_host_bevy`) grows the same file: `build_world` in `mw_exterior_bevy/src/groundcover.rs` is what moves there.
3. Trails and fields (`claude/after-world`) as rows of their own.

For `docs/ledger/groundcover.md`: "2026-12-25: a generated world's grass by climate class and rock, from a file; tested without a picture, off, unseen."
