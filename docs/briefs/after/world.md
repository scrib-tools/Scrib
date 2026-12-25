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
- **Houses**, solid, off the water, with foundations on slopes. **Fields**, pastures, gardens, orchards with crops in rows.
- How and what differs from the plans: "As built" in `superfargoth/docs/specs/worldgen.md`, `sites.md`, `worldgen-landuse.md`.

## Known, not done

- Plain houses, crops and walls are stand-ins, not a design: no research, no page.
- `scrib-worldgen`: everything is on `claude/lane-world`; its `main` waits for whoever may merge there.
- Bridges are gaps in the track (the game draws no decks yet). Field strips have no furrows of their own.
- Frame cost not measured: 47,000 to 130,000 crop plants a world, 2,500 to 7,000 wall pieces, 160 to 200 houses, 7 to 14 MB more ground data. Crops hide with the
  panel's ground plant switch; houses and walls have no switch.
- CI never ran on this branch. Clippy and the named tests of the touched crates ran here.

**BG-578 (a made-up world was ready only after 83 s): a cause found and repaired, not yet timed on the laptop.** A load runs at full speed only until everything within 768 m is in.
The big trees out to 3 km then came at 1 ms of work a frame, 78 % of the trees in the test. Switch `stream.burst.far`, on in the three scenes, off in the game: full speed until they are in too.
Headless, 61,739 trees: 284 frames before, 29 now. The loading screen stays a little longer, nothing drips in after it. **For the laptop: how long until `scene world-walk` is ready now?**
Second switch, off: `scatter.batched` (panel "Plants in batches"): one draw for each kind of plant and cell instead of an entity each. Same pixels (2 of 34,250 differ, software driver), but there each frame
took longer (242 against 187 ms): turn it on and off standing still and compare the frame time. A batch throws no lamp shadow; whether it keeps rain off was not checked.

**Next in this lane:** 1. the laptop's pages: the human's sliders (`human-measures.md`), the peoples (`human-races.md`). 2. The two numbers above. 3. BG-581 (five `worldgen.*` values missing from `CATALOG`).

Tests ran here: `sf_scatter_bevy` and `sf_bigworld_bevy` whole (the second by starting its test program directly, which the test gate does not count), by name `sf_world` burst, `mw_exterior_bevy` worldgen and kit. Clippy of those crates.

Lines to add. Ledger `worldgen.md`: "2026-12-25 | BG-578: `stream.burst.far` (a load burst also waits for the far ring); `scatter.batched` (stand-in plants as slots of one instance batch per kind and cell) | headless, 61.7k far trees: 284 -> 29 frames, 0.45 -> 0.12 s of work; batches alone 284; llvmpipe, 60k plants: last frames 187 -> 242 ms | first on in the scenes, second off; left: both on a real card". `docs/bugs.md` BG-578: "repair written, waits for the laptop's time".
