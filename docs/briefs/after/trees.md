# Trees that look the same near and far: state (branch `claude/after-trees`, after version 1)

The order: `people.md` on `claude/orders`, "AFTER V1". Spec: `superfargoth/docs/specs/big-world-rendering.md`; tried and measured: `docs/ledger/bigworld.md`.
The branch is `main` 01880ee3e (batch 12) plus the climb lane's #35 at 07a614c9a, merged in because the near trees with real models exist only there. **CI never ran on it.**

**Row 1: the laptop's version** (`render.foliage.light_through`, e19e8f78b of `night/batch14`) is in; its line in `docs/bugs.md` comes with `main`.

**Row 2, built: one light near and far.** `bigworld.impostor.mesh_light`, live, off in the game, on in `level-forest`; panel, "Tree pictures": "Lit like the near trees".
Spec "One light near and far"; GPU test `tests_gpu.rs` `cards_answer_the_sun_as_the_meshes_do` (`-- --ignored`, 3 minutes).
Try it: `bash bevyrrowind/tools/owner_launch.sh scene level-forest`, camera `glade` or `wood`, towards the sun, Insert, flip the switch: do the trees behind the change-over keep the brightness of
those before it? Does a card's leaf pattern flicker while you walk? Nobody has seen it.
Not in it:
- Normal maps and roughness textures of the materials; a mod's trees with `_n` or ORM maps differ by them.
- The far forest on the ground (third tier) has its own light still.
- Seen, not touched: the statics' far pictures (`capture`) mix the empty texels' normal (0, 0, 0) into their mips, which pulls far normals towards (-1, -1, -1). `capture_lit` weights by coverage;
  the bake of `lod.impostor` could do the same (its version goes up).

**Row 3, built: a soft change.** `bigworld.mesh.fade_out`, live, off in the game, on in `level-forest`; panel, "Tree pictures": "Near trees fade out as their pictures come in", with the slider
"Share of the near trees' reach they come in over" under it and "Drawn while at least this tall" (Near trees) for the distance. Spec "A soft change". Try it: scene `level-forest`, share at 0.5,
walk towards the wood: does a tree still jump? Nobody has seen it. Its shadow still goes at once. The first frame of a new or grown batch draws none of its
trees, as before this row (`upload.rs` `publish`): one frame of flicker is possible.
How shipped games do it: not read (blocked in the cloud).

**Row 2, second half, built: the shade of a crown on itself.** `bigworld.impostor.crown_shade`, live, off in the game, on in `level-forest`; panel, "Tree pictures": "Crowns shade themselves in the
pictures". Card / mesh in a sun with shadows: 0.84 to 1.21, without it 1.12 to 2.45 (same GPU test, which now checks it). Spec "Shade of a crown on itself". Try it: `glade`, hour 7 or 18, towards the
sun: are the far trees as dark as the near ones? Nobody has seen it; no ms and no capture time measured. Open: far cards still cast nothing on each other or the ground.
Checked: clippy and the tests of `sf_lod`, `sf_lod_bevy`, `sf_bigworld_bevy`; `forest_lab` in `mw_exterior_bevy`. Merges clean with main 01880ee3e.

**Row 4, next:** near trees have no wind. Read in the code: the shared wind is `sf_wind_bevy` (`WindBuffer`, `wind_sample`, `wind_sample_prev`); the cloth lane adds shelter on `claude/lane-gaps`. Spec:
`weather/wind.md`, "Consumers" and "Bake-time wind data". The near trees are plain `StandardMaterial`s (`near.rs` `Part`), so wind needs a material of their own (an `ExtendedMaterial` with vertex stages for main,
prepass and shadow); cards bend in `card_vertex`. **Row 5:** not looked at.

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; with the last one the ignored GPU tests run on the processor.
`CARGO_INCREMENTAL=0`, debug info off. The first build takes long.

**Lines to add when merged**
- CHANGELOG: Far tree pictures can take the light as the near trees do (`bigworld.impostor.mesh_light`, off; on in `level-forest`).
- CHANGELOG: Near trees can fade into their pictures (`bigworld.mesh.fade_out`, off; on in `level-forest`).
- CHANGELOG: Far tree pictures can take the shade of their own crowns (`bigworld.impostor.crown_shade`, off; on in `level-forest`).
- `docs/bugs.md`: Far pictures of statics: empty texels pull the normals of small mips (`sf_lod/src/impostor.rs` `mip_chain`), above.
