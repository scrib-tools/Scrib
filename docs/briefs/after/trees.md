# Trees that look the same near and far: state (branch `claude/after-trees`, after version 1)

The order: `people.md` on `claude/orders`, "AFTER V1". Spec: `superfargoth/docs/specs/big-world-rendering.md`; tried and measured: `docs/ledger/bigworld.md`.
The branch is `main` fc49efd78 plus the climb lane's #35 at 07a614c9a, merged in because the near trees with real models exist only there. **CI never ran on it.**

**Row 1, done: light through the leaves of near trees.** `bigworld.leaf.light_enabled` (on) and `bigworld.leaf.light` (0.5, 0 to 1), live; panel of `level-forest`,
"Near trees": "Light shines through leaves", "How much light shines through". The start is today's look. It reaches only the forest's near trees; every other plant keeps
`LEAF_DIFFUSE_TRANSMISSION` in `mw_assets`. `--off foliagetransmission` still wins.
Try it: `bash bevyrrowind/tools/owner_launch.sh scene level-forest`, camera `glade` or `wood`, Insert, move the slider while looking towards the sun. Nobody has seen it.
At 0 or off the material changes its shader once, so the first change may take a moment.
Checked: clippy on `sf_bigworld`, `sf_bigworld_bevy`, `mw_exterior_bevy`; their named tests (`tests_models`, `tests_near`, `forest_lab_tests`); the cooked tree on a software device.

**Row 2, next: one light near and far. Read in the code, nothing measured yet:**
- The far card (`tree_impostor.wesl`) sets base colour, normal and one roughness (`bigworld.canopy.roughness`). Not set: `diffuse_transmission`, `thickness`, `reflectance`; the
  game's leaves have their own values of all three. The order's cause is right.
- The card's light through leaves also needs the shader def `STANDARD_MATERIAL_DIFFUSE_TRANSMISSION` in `TreeImpostorMaterial::specialize`, and `TransmittedShadowReceiver` on its batch.
- Leaf or bark is not in the pictures. The alpha of `normal_depth` holds depth, which `octa.wesl` samples and nothing uses: a place for the leaf share, but the far field shares the format.
- `capture` (`sf_lod/src/impostor.rs`) uses vertex normals only, no normal map, and turns them to the viewer. The mean normal is normalised, so its length, which says how much the leaves differ, is lost.
- `TreeModel::leaves` names the leaf materials. The values for the pictures should come from the same `StandardMaterial`s, not from a second list.
- Cards cast no shadow and get none from their own crown, near trees do: likely a large part of the difference. Measure with the sun's shadows off (the light alone) and on.
- The test: `tests_gpu.rs` has a made-up cooked tree (`leafy`) and draws the same trees as meshes and as cards. Do it lit, for several sun directions, and print the mean light of both.

**Row 3:** the card already comes in dithered under the mesh (`canopy_fade_in_level`, `bigworld.fade_band`); the mesh goes away at once. The slot's tag is free on mesh batches (always 0).
**Row 4:** near trees have no wind. The shared wind is `sf_wind`; the cloth lane adds shelter to it on `claude/lane-gaps`. The spec for trees: `weather/wind.md`, "Consumers" and "Bake-time wind data".
**Row 5:** not looked at.

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; with the last one the ignored GPU tests run on the processor.
`CARGO_INCREMENTAL=0`, debug info off. The first build takes long.

**Lines to add when merged**
- CHANGELOG: The light that shines through the leaves of a forest's near trees has a switch and a slider (`bigworld.leaf.*`), on the panel of `level-forest`.
