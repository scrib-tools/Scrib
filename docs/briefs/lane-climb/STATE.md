# State of the bake rows, for the next session

Done: rows 1 to 8a and the framework half of 8b, and point 1 of the review of 89d67e178 on #35 (a mod that could not be read left a valid stamp); 8b in `run`; row 9 (measured, packs not built).
A row costs an agent about 245k tokens: one row per fresh agent, with the hints below in its brief.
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

## Row 8b: chains side by side (built)
`run` (`mw_boot_bevy/src/bake.rs`) lists its chains for `sf_bake::run_chains`; limit `bake.chains_at_once` (4; 1 = today's order). What waits for
what, memory: bake.md "Execution". Choices (decided by the agents, owner to confirm): names of what to wait for instead of fixed groups; textures wait
for the ground (memory with 4096² packs); catalog beside scene and demand; `NavSetup` is read before the chains, so its error comes sooner.
Not tested: `run` itself (needs an install); its times and peak memory. With a limit over 1 the summed `run` seconds of a step may include work its
threads took from other chains, and a product two chains want at once counts twice (`mesh.rest`).
- `claude/lane-menu`: `phase(..)` between statements no longer works there: chains overlap. `models` stays before `run_chains`. A phase then is a
  chain: `ground`; `nav`; `actors` (its `objects` + `actors`); `items`; `scripts`; `textures` (`light` + `textures`); `scene` (`scene` + `demand`);
  `catalog` (`warmup`); behind the point `far` | `rocks, map, water`. Begin it as the first line of the closure; ask for a stop there and leave the cell
  empty, then return `Stopped` after `run_chains` and before `ended(..)`, which expects a full cell. `Gate::shut` is one switch for the
  whole bake: chains that differ in `stops` (`nav`, `textures`: true) need a gate, so an `Inputs`, each.

## Row 9: one file per product or packs (measured, not built)
On Linux 250,000 files cost 85 µs of a thread a product and packs 59, beside about 4 ms of step work: not worth it by the rule written before
the numbers (bake.md "Store layout", with the design of the packs, for whoever builds them). On Windows other people measured 3 to 10 ms
a file under Defender, which would be worth it. **The laptop settles it**, a few minutes, nothing else running:
1. (through `cargo_turn.sh`) `STORE_LAYOUT_PRODUCTS=10000 cargo test -p sf_bake --lib store_layout -- --ignored --nocapture`. Last line: "packs save N µs"; over 400: build
   the packs. "close" says what the scanner takes; "full look, packs" whether it reads a grown pack again (then packs need another look).
2. The same with `TEMP` and `TMP` set to a folder that Defender leaves out (`target/` is one): the difference is the scanner.
3. Its "read" lines are right after the write, so warm. What a cold open costs the running game: the same command cannot show it.
Found by reading, not fixed: nothing is flushed to the disk, so after a power cut a product can be a file of zeros, which `Store::get`
gives back as zeros without an error; the trace still holds, so only deleting the file
(or the store) helps. `Store::verify` would see it; the bake does not call it.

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
