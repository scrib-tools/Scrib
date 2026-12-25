**For the owner:** `bash tools/bake-world.sh skerry_sound` (in `scrib-worldgen`, branch `claude/lane-world`), then `bash bevyrrowind/tools/owner_launch.sh scene world-walk` (in Scrib, branch `claude/after`) opens a made-up fjord coast with rivers, lakes, three hamlets, farms, ruins, tracks and fields. You start beside the hamlet Alderstead. Look for: brooks that lie in the ground and reach the lake or the sound; houses along the streets and standing on the ground; fields and walls round them. Houses, crops and walls are plain shapes. **New: bake again, then** the ground is made of different materials (heath, scree, gravel by the water, ploughed soil, trodden earth round the houses), and the panel's switch "Grass" now really shows grass.

# World lane, 25 December

Exact steps on the laptop (Git Bash):

```sh
cd /d/Gamedev/scrib-worldgen && git fetch && git switch claude/lane-world      # clone it beside Scrib if it is not there
bash tools/bake-world.sh skerry_sound        # finds Scrib beside it, else: SCRIB=/d/Gamedev/Bevyrrowind bash tools/...
cd /d/Gamedev/Bevyrrowind && git switch claude/after
bash bevyrrowind/tools/owner_launch.sh scene world-walk
```

The bake took 75 to 130 s a world on 4 cloud cores, most of it rocks and plants; the first run also builds the tools (some minutes).
Two more worlds, baked and opened the same way:
- `ashmother_isle`, scene `world-walk-volcano`: a volcano island with a crater, a harbour village, flat-roofed houses.
- `redstep_tableland`, scene `world-walk-dry`: mesas and canyons with rivers, three villages.

## What is there (all proven headless, nothing seen by anyone in the game)

- **Rivers and lakes.** `water-check` at the end of each bake: no river uphill, none through a hill, every one ends in sea,
  lake, river or at the map's edge, none buried; about 1 % of the length lacks a bank. Same files on a second run.
- **Places and roads.** `scrib-worldgen/recipes/worlds/skerry_sound/sites.toml` says which and where; one more hamlet is
  five lines there. 31 km of tracks reach all of them.
- **Ground materials** (WG-GM1, spec `superfargoth/docs/specs/worldgen-ground.md`): `<world>.materials.toml`, made by the bake's step `world-ground`; which of Morrowind's land textures
  stands for each: `bevyrrowind/base/worldgen/ground_materials.toml` (read at load; a missing record is named in the log and shows a plain colour).
- **BG-580, the grass that did not show:** repaired. It waited for ground layers that such a world did not list; the rows of the file were right all along.
- **Grass** (the other lane's) grows between the houses, not in fields, on tracks or in water.
- **Houses**, solid, off the water, with foundations on slopes. **Fields**, pastures, gardens, orchards with crops in rows.
- Code: Scrib `sf_worldgen` (`water_beds`, `water_check`, `buildings`, `landuse`), `mw_worldgen/src/world_scatter.rs`,
  `world_walk.rs`; tools: `crates/{water,sites,roads,houses,landuse,recipe}`. Why and what differs from the plans: the "As built"
  parts of `superfargoth/docs/specs/worldgen.md`, `sites.md`, `worldgen-landuse.md`.

## Known, not done

- Procedure: water, places, roads and fields follow specs with their sources (`worldgen.md`, `sites.md`,
  `worldgen-landuse.md`, November). Plain houses, crops and walls are stand-ins, not a design: no research, no page.
- `scrib-worldgen`: everything is on `claude/lane-world`; its `main` waits for whoever may merge there.
- All of this shows only in the three made-up worlds, never in Morrowind's; so there is no switch for it.

- Bridges are gaps in the track (the game draws no decks yet). Field strips have no furrows of their own.
- Frame cost not measured: 47,000 to 130,000 crop plants a world, 2,500 to 7,000 wall pieces, 160 to 200 houses, 7 to 14 MB more ground data. Crops hide with the
  panel's ground plant switch; houses and walls have no switch.
- Farmyards on slopes are not levelled (14 of 15 pads refused: more than 3 m to cut).
- CI never ran on this branch. Clippy and the named tests of the touched crates ran here.

**Next in this lane:** 1. the laptop's page for the human's sliders (`human-measures.md`). 2. BG-578: a made-up world is ready only after 83 s, because every plant is an entity: one mesh a model for scattered
plants, the far ones as `sf_bigworld` draws forests (`mw_exterior_bevy/src/worldgen.rs`, scaffold `WorldgenPlacementStatics`). 3. BG-581 (five `worldgen.*` values missing from `CATALOG`).
