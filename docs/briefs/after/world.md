**For the owner:** `bash tools/bake-world.sh skerry_sound` (in `scrib-worldgen`, branch `claude/lane-world`), then `bash bevyrrowind/tools/owner_launch.sh scene world-walk` (in Scrib, branch `claude/after`) opens a made-up fjord coast with rivers, lakes, three hamlets, farms, ruins, tracks and fields. **New, bake again first: the tracks cross the rivers on plank bridges.** The nearest is about 125 m north of where you start; the hamlet Fellgate has three. Walk over one from bank to bank: is there a step or a gap? Also look for brooks that lie in the ground, houses standing on it, fields and walls. Houses, crops, walls and bridges are plain shapes.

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
- **Bridges** (WG-BR1, `worldgen-bridges.md`; page `docs/reviews/sheet-bridges-2026-12-25.html`, waits for the owner: planks, stone or by road;
  railings everywhere?). Built is what every answer needs, as planks on posts; kinds are rows in `bridges.toml`. Skerry Sound: 6 bridges of 7 to 14 m, all
  clear of the water, steepest slope 0.34. Ashmother Isle: 8 of 7 to 23 m, all clear, 0.28. Redstep Tableland: 4 of 7 to 12 m, all clear, 0.28.
- BG-581 fixed. Where two streets cross on one brook (Ashmother's village) one deck is built, not two in each other (`share_m` in `bridges.toml`); needs a new bake.

## Known, not done

- Houses are stand-ins. Research, page and spec are done, nothing of it is built: `worldgen-houses.md`, page `docs/reviews/sheet-world-houses-2026-12-25.html`,
  waits for the owner. The town tool we have makes whole houses with doors and rooms; nobody has used that part yet. Crops and field walls: stand-ins without a page. No stone arches, no decks for causeways. Bridges and houses have no switch.
- Research on bridges: only open source could be opened, no source on a shipped game.
- Frame cost not measured: 47,000 to 130,000 crop plants a world, 2,500 to 7,000 wall pieces, 160 to 200 houses.
- `scrib-worldgen`: everything is on `claude/lane-world`; its `main` waits for whoever may merge there. CI never ran.
- **For the laptop, BG-578:** how long until `scene world-walk` is ready now (83 s before `stream.burst.far`)? And `scatter.batched` ("Plants in
  batches") on and off, standing still: which frame time is lower?

**Next:** 1. The laptop's pages: `human-measures.md`, `human-races.md`. New there: scene `level-human-races`, persons with the build and skin of their people. 2. The two numbers above. 3. The answers on houses and bridges: first the houses' file and its reader
(`worldgen-houses.md`, Design 1 and 2, if the answer is A or B), then the stone arch.

Lines to add. Ledger `worldgen.md`: "2026-12-25 | BG-578: `stream.burst.far`; `scatter.batched` | headless, 61.7k far trees: 284 -> 29 frames; batches on llvmpipe
187 -> 242 ms | first on in the scenes, second off; left: both on a real card". `docs/bugs.md`: BG-578 "repair written, waits for the laptop's
time"; BG-581 "fixed 2026-12-25, test `a_runs_catalog_holds_the_generated_worlds_tunables`". CHANGELOG: "Roads of generated worlds cross rivers on bridges, kinds in `bridges.toml`."
