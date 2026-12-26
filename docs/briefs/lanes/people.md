**FIRST, 25th 12:55: the row `human-rig` of `NEXT.md`, before every other row** (owner: tonight). Read `human.md` beside it. Branch `claude/after-human-rig` from `origin/claude/after`; the types are there (`superfargoth/crates/sf_human`, `docs/briefs/after/human-core.md`). `after-parkour`: push what you have (nothing came since 11:49), go on with it afterwards. The real model file: the cloud may not reach huggingface.co (12:46). Try it once; refused: build and test on `sf_human::sample::made_up()`, and write into the handoff the one command that the laptop runs on `target/human/gnm_body.npz`; the coordination runs it and sends you what comes out.

# AFTER V1 (2026-12-24, evening): trees that look the same near and far, and move
`AFTER-V1.md` first. Branch for this: `claude/after-trees`, from `origin/main`. #24 (`claude/lane-people`) only gets repairs. "lane DONE" does not end the lane.
**The owner looked at `level-forest` on 24 December: "yes it's very cool"**, and named these faults. The causes were read in the code, nothing was measured: check each.
1. **Not yours: the light through leaves becomes a live tunable** (`LEAF_DIFFUSE_TRANSMISSION`, `mw_assets/src/lib.rs`, slider in `level-forest`). The laptop builds it for version 1 (17:35). If you have begun it, leave it out of your branch; take it from `main` or `night/batch14` when it is there. Start with row 2.
2. **One look near and far.** Near trees use the game's material (`mw_exterior_bevy/src/tree_models.rs`): normal map, light through leaves. The far picture (`sf_bigworld_bevy/src/shaders/tree_impostor.wesl`) has colour, one normal, one roughness and no light through leaves. Make the same light model answer for both, from the same values, in the engine. A test on made-up trees compares the light of both for several sun directions.
3. **A soft change** between them, no pop: the parked fade of BW-5. Read how shipped games do it (opened sources). Switch and distance on the panel.
4. **Wind** in trunk, branches and leaves, near and far alike: `superfargoth/docs/specs/weather.md`, WD2 and WD3. The cloth lane writes the shared wind (`gaps.md`): read it, build no second one.
5. **Rain**: leaves and bark take the wet layer that other surfaces have.
All in `level-forest`, each with a switch, off in the game.

---

# Lane `claude/lane-people`
Your order: `docs/briefs/lane-people/ORDER.md` on the branch `claude/lane-people`, with the rows below BEFORE what is left of it. If that file is gone and the rows below are done, end at once.

# New rows (2026-12-23, 14:35), first: the preparation of the game's data, made fast
Your six rows are built; the four small repairs left in #24 come after these. A player's first start takes 1156 s on the owner's laptop (`bevyrrowind bake`, 16 threads). The owner: "20 minutes is absolutely bonkers,
even 10 is wayyy too much. None of that has ever been optimized." Aim: about 2 minutes before one can play, 3 at the very most. It counts for version 1: each row READY for itself, by 2026-12-24 20:00.
`claude/lane-climb` has the other half (ground, textures, far field, scenes, the order of the steps in `mw_boot_bevy/src/bake.rs`): do not touch those. Read first `docs/wiki/engine/content-pipeline.md`, the wiki pages of
navigation, physics and water (`docs/wiki/index.md`), and grep `docs/ledger/` for each step.

The causes come from reading the code and one measured log, not from trials: check each in the code first; a wrong one goes into the pull request with what is true. Each row prints its seconds before and after on made-up
content of a realistic size (`#[ignore = "measurement: ..."]`); the laptop measures the real ones, so never claim a real number. Where products change, the step's `VERSION` goes up and the pull request says what a player would see.

1. **Shapes of falling things, `body.cook` (63 s), with a fault in it.** `sf_physics/src/cook.rs` :43-60 and :268-276: V-HACD at resolution 64 with at most 8 pieces; the library splits four levels deep, up to 16 pieces, and
   `.take(8)` seems to drop the rest, so some things may lack a part of their collision. Prove it with a made-up concave mesh first. Then: nothing dropped, at most 8 pieces by three levels, resolution 32 if the shape stays within
   a stated distance of the mesh. Tests: the pieces cover the mesh; a cup, a stool, an arch.
2. **Walking tiles nobody uses (about 55 s):** the `large` agent (the game keeps only `HUMANOID`, `mw_walkers_bevy/src/nav.rs` about :75) and `nav.coarse` (no reader outside `sf_nav`, `sf_nav_bake`; `nav.md` already plans its deletion).
   Which agents are prepared becomes data of the game; the kind stays possible.
3. **Missing walking tiles are built during play** (NV10c in `superfargoth/docs/specs/nav.md`, "Runtime rebuild"): on a worker off the frame, nearest first, saved to disk, never a stall, within a budget of threads and
   milliseconds (tunables; the budgets in the spec are about six times too low: a tile takes about 23 ms of one thread, not 3.75). Until a tile is there, people use what they use today without it. Then only the start area has to be
   ready before playing. Tests: the same bytes as the offline bake; a walk into an area without tiles; stopped and gone on.
4. **The river (359 s):** `sf_water` `flow.rs` `step`, `lu.rs` `finish`, `solve`: about 1000 time steps, a new sparse LU about four times in each, at 0.5 m cells from the first step on. Solve at 2 m, then 1 m, then 0.5 m, and carry levels and speeds
   over (the spec names it, untried; older numbers: 0.6 s at 2 m, 5.8 s at 1 m). Same equations, same test for being at rest. Reusing the factors as the solve was tried and failed (ledger). Also find out why nearly the same solve took 93 s on 17 December
   (`docs/ledger/water.md` about :184): suspects are a buffer zeroed at each split of the parallel loop (`for_each_init`) and too many threads for small work.
5. **The cost of one walking tile (185 s for the whole world):** first time the stages (rasterise, regions, contours, detail mesh) on made-up terrain with buildings. Suspect: the detail mesh, a sample every 0.9 m with 0.1 m error (`build.rs` :31-32). Then:
   no seabed far below swimming depth (about a third of the tiles), buffers used again, the detail loosened within what feet can hide.
6. **`items.check` (20 s):** each lying thing is simulated in a world that holds its whole page. A small world of what is near it, and none at all where a cast downwards settles it. The verdict of every thing stays the same on made-up pages.
Then the four small repairs of #24.
