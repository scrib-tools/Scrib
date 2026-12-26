**For the owner:** `bash tools/bake-world.sh skerry_sound` (in `scrib-worldgen`, branch `claude/lane-world`), then `bash bevyrrowind/tools/owner_launch.sh scene world-walk` (in Scrib, branch `claude/after`) opens a made-up fjord coast with rivers, lakes, three hamlets, farms, ruins, tracks and fields. **New, bake again first: the tracks cross the rivers on bridges: planks for a path, stone for a cart road over a wide river.** The nearest is about 125 m north of where you start; the hamlet Fellgate, 1 km to the south-west, has three, one of stone. Walk over one from bank to bank: is there a step or a gap? Does the stone one look like a bridge of stone, and is it right that low ones have no railing? Also look for brooks that lie in the ground, houses standing on it, fields and walls. Houses, crops, walls and bridges are plain shapes.

# World lane, 25 December

```sh
cd /d/Gamedev/scrib-worldgen && git fetch && git switch claude/lane-world      # clone it beside Scrib if it is not there
bash tools/bake-world.sh skerry_sound        # finds Scrib beside it, else: SCRIB=/d/Gamedev/Bevyrrowind bash tools/...
cd /d/Gamedev/Bevyrrowind && git switch claude/after
bash bevyrrowind/tools/owner_launch.sh scene world-walk
```

A bake took 75 to 140 s on 4 cloud cores; the first run also builds the tools. Baked and opened the same way: `ashmother_isle` (scene
`world-walk-volcano`), `redstep_tableland` (scene `world-walk-dry`).

## What is there (proven headless, seen by nobody in the game)

- Rivers, lakes, places, roads, ground materials, solid houses, fields: "As built" in `superfargoth/docs/specs/worldgen.md`, `sites.md`,
  `worldgen-landuse.md`, `worldgen-ground.md`. One more hamlet is five lines in `recipes/worlds/<name>/sites.toml`.
- **Bridges** (WG-BR1, `worldgen-bridges.md`), as the owner chose on the 25th: planks for a path (road up to 2 m), stone arches for a big road (3.5 m or more) over 8 m of water or more,
  timber for the rest; a railing only where the fall is 3 m or more. All of it rows and numbers in `bridges.toml`; one more kind needs a row. Skerry Sound: 6, all clear of the water: five of planks (7 to 11 m) and one of stone, 32 m with
  its ramps over a river of about 9 m, near Fellgate at (-7, -2666); steepest slope 0.34. Ashmother Isle: 8, none stone
  (its rivers under cart roads are too narrow); Redstep Tableland: 4, all planks. All clear, none steeper than its kind allows (at most 0.34).
- BG-581 fixed. Where two streets cross on one brook (Ashmother's village) one deck is built, not two in each other (`share_m` in `bridges.toml`).

## Known, not done

- Houses are stand-ins and stay so: the owner stopped real houses on the 25th ("don't spend any tokens in this"). Page and spec stay as they are; one day: go in, no loading screen.
  Crops and field walls: stand-ins without a page. No decks for causeways. Bridges and houses have no switch.
- Research on bridges: only open source could be opened, no source on a shipped game.
- Frame cost not measured: 47,000 to 130,000 crop plants a world, 2,500 to 7,000 wall pieces, 160 to 200 houses.
- `scrib-worldgen`: everything is on `claude/lane-world`; its `main` waits for whoever may merge there. CI never ran.
- **For the laptop, BG-578:** how long until `scene world-walk` is ready now (83 s before `stream.burst.far`)? And `scatter.batched` ("Plants in
  batches") on and off, standing still: which frame time is lower?

**Next:** 1. The laptop's pages: `human-measures.md`, `human-races.md`. New there: scene `level-human-races`, persons with the build and skin of their people. 2. The two numbers above. 3. The owner's look at the bridges, then the numbers in `bridges.toml`.

Lines to add. Ledger `worldgen.md`: "2026-12-25 | BG-578: `stream.burst.far`; `scatter.batched` | headless, 61.7k far trees: 284 -> 29 frames; batches on llvmpipe
187 -> 242 ms | first on in the scenes, second off; left: both on a real card". `docs/bugs.md`: BG-578 "repair written, waits for the laptop's
time"; BG-581 "fixed 2026-12-25, test `a_runs_catalog_holds_the_generated_worlds_tunables`". CHANGELOG: "Roads of generated worlds cross rivers on bridges of planks, timber or stone, kinds in `bridges.toml`."

State 21:45, after the last cut: nothing of this lane is open, all of it is in `claude/after`. For BG-452 in `docs/bugs.md`: "third time 2026-12-25, `main`'s run 51789308755, test (1): `sf_ui_screens --example start_page` died with 0xc0000005 after 6 of 8 tests had passed; all 8 pass in `ci/after24` (run 51791054775)". So `main` is red twice: by this and by BG-598.
