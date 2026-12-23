# State of the bake rows, for the next session

Done: rows 1 to 8a and the framework half of 8b, and point 1 of the review of 89d67e178 on #35 (a mod that could not be read left a valid stamp). Next: 8b in `run`, then row 9.
Nothing of row 9 is written. A row costs an agent about 245k tokens: one row per fresh agent, with the hints below in its brief.
`cargo install --locked cargo-hakari --root /tmp/cargotools` takes under 2 minutes; `apt-get update` comes before the packages.

What follows is from reading the code, not tried.

## Row 8a: what the wait is for (built)
- Behind the point: far field, rocks, map, running water. Before it: everything else. Reasons: `bake.md` "What bakes when", "Two parts"; mechanism: `sf_bake/src/early.rs`,
  `mw_bake/src/early.rs`.
- For `claude/lane-menu`: `mw_bake::early::may_start(..)` in `run` returns `true` once the game may start (`_may_start` is unused today); `early::opens` is the same test as its
  `first_start.rs` `opens`. Merge: `phase("far", ..)` moves down with `bake_far`, behind the point. After a stop behind the point its check finds a fingerprint that
  is no profile's, so it says "changed", usable.
- A game that runs while the bake goes on read its manifest at the start: it sees later products at the next start only.
- A stop while a changed water is being solved: that water's folder is already the new one, the old solids are listed, so the game leaves the water out until the next bake.
- Not seen: a real bake, its time before the point, the game on the first manifest. `run` itself has no test without an install.
- The navmesh away from the start waits for `claude/lane-people`'s rows 3c and 3d (`live-tiles-3c-3d.md` on its branch).

## Row 8b: chains side by side (framework built, `run` not)
Built: `Baker: Clone` (one session, steps register late as today, so no key moves), retries that forget only their own failures, tests, a
measurement (ledger `build.md` 2026-12-23): gain only over serial work on a chain's own thread or one long last product.
Not built: the overlap in `run`; not measured: the serial share of each real chain. First step: time and CPU of each `bake_*` on made-up records,
serial = (4 x wall - CPU) / 3 on 4 cores; NIFs can be written with `tes3::nif::NiStream::save_bytes` (`mw_nif/src/tests.rs`).
- What each reads: models: files. Exterior: `model.info`. Nav: exterior, `collision.cook`. Items: `world.page`, `body.cook`. Interact, lamps, actors,
  scripts, de-light: only files or records. Cook: de-light. Scene: terrain, alpha classes. Demand: cook, index. Catalog: cook, alpha, rigs. Behind the
  point far, rocks, map and water read nothing of each other (map and water read nav and terrain).
- Serial by reading: `MwWorldSource::build` (twice, exterior and nav), `nav_world`, `ScriptCorpus::new`, `mwscript.coverage`, `plan_cook`, the far and scene
  sources, file reads of `interact.defs`, `lamps`, `terrain.layers`. `TerrainBake::bake` goes stage by stage because of a deadlock that `sf_bake` no longer has.
- Likely shape, to be measured: models; then {exterior, nav, items} | {de-light, cook} | {interact, lamps, actors, scripts}; scene, demand, catalog
  when terrain and textures are there; join all, `may_start`; then {far} | {rocks, map, water}. The water solve has a pool of its own.
- Then: `bake_actors` must return its lines, printed after the join; `BakeSummary` takes `report.steps`, so models stay alone; `drop_shared` after demand and
  far stays right (nobody beside them reads models); memory of `texture.cook` beside `terrain.layers` (2.3 GiB) is not calculated.
- `claude/lane-menu`: a phase then belongs to a group, not to `run`; one stop flag for all, the error returned after the join; `Gate::shut` is one switch
  for the whole bake, so chains with a different `stops` need a gate each.

## Open from rows 1 to 7
- Row 6 gained little on made-up content: `lod.l1`'s time is the simplifier (`sf_lod`), not decoding. That is the next thing to look at for `lod.l1`.
- Each node or cell still reads the small `lod.policy` and `mesh.uv_density` products from disk per model; `Decoded` could hold them.
- Later steps that use the same texture each read it once more; authored overrides are read twice.
- `load_content` was not touched: with many loose files it may take more than the 3 s of row 1.
- Review points 2 (hard-linked mod files) and 3 (no test of the command's own skip with a real `load_content`) are open.
- `docs/tunables-index.md` lacks `terrain.layers.bake_floor_px`: it needs `bevyrrowind tunables --md`.

## From the review of c1b853be4 (0 to fix, all later)
- After a bake at Medium, a restart at High with 63 or fewer ground layers keeps the 1024 ground and only the log says so: a line on the options page (owner's call).
- `bevyrrowind mods` says "up to date" after a bake that missed a file: `bake_status` compares only the profile fingerprint.
- `mw_bake/src/anim.rs` drops a body-part model it cannot read (`vfs.read(..).ok()`) without telling `Leftovers`: a valid stamp can follow.
- No test follows a failed read as far as the stamp, and none opens a damaged `.bsa`. By reading, the `tes3` crate reports damage as `InvalidData`, which counts as lasting.
