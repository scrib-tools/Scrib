# State of the bake rows, for the next session

Done: rows 1 to 7, and point 1 of the review of 89d67e178 on #35 (a mod that could not be read left a valid stamp). Next: row 8.
Nothing of rows 8 and 9 is written. A row costs an agent about 245k tokens: one row per fresh agent, with the hints below in its brief.
`cargo install --locked cargo-hakari --root /tmp/cargotools` takes under 2 minutes; `apt-get update` comes before the packages.

What follows is from reading the code, not tried.

## Row 8a: what the wait is for
- `mw_boot_bevy/src/bake.rs` `run` makes everything, then saves the manifest once, near its end. The world map, the rock libraries (no consumer yet) and the
  solved waters stand last and look like the first candidates to go behind a "the game may start" point: `with_running` (`mw_environment_bevy/src/water.rs`) leaves out a water that is not
  solved. Check what the game does without a map, and without the far field, before moving more.
- Save the manifest at that point, then again at the end. Row 1's stamp is written at the very end only: a bake stopped in between looks again, which is right.
- The memo (`inputs.save()`) belongs to both saves. `Finishing::left` collects from the map and the water: keep that when they move.
- Who starts the game: `claude/lane-menu` builds the first start's screen; the game starts itself again when it is done. Its slice 2 also edits `run`: give it one plain signal, in a small commit.
- A game that runs while the bake goes on read its manifest at the start: it does not see later products until the next start. Say so in the pull request.
- The navmesh away from the start waits for `claude/lane-people`'s rows 3c and 3d (`live-tiles-3c-3d.md` on its branch).

## Row 8b: chains side by side
- `Baker::bake` takes `&self`; the `bake_*` functions of `mw_bake` take `&mut Baker` because they register their steps: split each into register and bake.
- All chains share rayon's pool, so the gain is only where a chain is serial or waits: measure that first.
- `forget_store_failures` (the second try of `bake`) walks every product of the session, those of other chains too: check it when two bakes run at once.
- `Baker::drop_shared` (row 6) empties the models of every step: with chains side by side it must wait for the last one that reads models.
- The report and the errors at the end of `run` must print in today's order. `BakeReport::steps` is cumulative over the baker, so its numbers change when chains overlap.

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
