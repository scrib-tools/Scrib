# Trees that look the same near and far: state (branch `claude/after-trees`, after version 1)

The order: `people.md` on `claude/orders`, "AFTER V1". Spec: `superfargoth/docs/specs/big-world-rendering.md`; tried and measured: `docs/ledger/bigworld.md`.
The branch is `main` fc49efd78 plus the climb lane's #35 at 07a614c9a, merged in because the near trees with real models exist only there. **CI never ran on it.**

**Row 1: the laptop's version** (`render.foliage.light_through`, e19e8f78b of `night/batch14`) is in; the branch's own `bigworld.leaf.*` is gone, as the order asks.
Its line in `docs/bugs.md` was left out: it comes with `main`. Kept from ours: `TreeModel::leaves`, and leaves take shadows from behind (`TransmittedShadowReceiver`).

**Row 2, built: one light near and far.** `bigworld.impostor.mesh_light`, live, off in the game, on in `level-forest`; panel, "Tree pictures": "Lit like the near trees".
The cards take roughness, shine and light through leaves from the near trees' own materials, by the share of leaves in their picture (spec "One light near and far").
On made-up trees, sun without shadows, six directions, two kinds of leaf normals: card / mesh 0.90 to 1.03, and 1.20 with the sun overhead on upright cards; without the switch 0.03 to 2.24
(`tests_gpu.rs` `cards_answer_the_sun_as_the_meshes_do`, `-- --ignored`; it allows 0.25).
Try it: `bash bevyrrowind/tools/owner_launch.sh scene level-forest`, camera `glade` or `wood`, towards the sun, Insert, flip the switch: do the trees behind the change-over keep the brightness of
those before it? Does a card's leaf pattern flicker while you walk? Nobody has seen it.
Not in it:
- **Shade.** Cards cast no shadow and take none from their own crown; near trees do. The test has shadows off, so with them on the cards are likely brighter. Next: the same test with shadows on, then
  a shade term in the picture if it shows (read how shipped impostors do it first).
- Normal maps and roughness textures of the materials; a mod's trees with `_n` or ORM maps differ by them.
- The far forest on the ground (third tier) has its own light still.
- Seen on the way, not touched: the statics' far pictures (`capture`) mix the empty texels' normal (0, 0, 0) into their mips, which pulls far normals towards (-1, -1, -1). `capture_lit` weights by coverage;
  the bake of `lod.impostor` could do the same (its version goes up).

Checked: clippy on `sf_lod`, `sf_bigworld`, `sf_bigworld_bevy`, `mw_assets`, `mw_exterior_bevy`; the named tests of all but `sf_bigworld` (none of its own changed);
all six GPU tests on a software device. **Next: the shade of row 2 (first point), then row 3.**

**Row 3:** the card already comes in dithered under the mesh (`canopy_fade_in_level`, `bigworld.fade_band`); the mesh goes away at once. The slot's tag is free on mesh batches (always 0).
**Row 4:** near trees have no wind. The shared wind is `sf_wind`; the cloth lane adds shelter to it on `claude/lane-gaps`. The spec for trees: `weather/wind.md`, "Consumers" and "Bake-time wind data".
**Row 5:** not looked at.

**Machine:** `apt-get install libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev mesa-vulkan-drivers`; with the last one the ignored GPU tests run on the processor.
`CARGO_INCREMENTAL=0`, debug info off. The first build takes long.

**Lines to add when merged**
- CHANGELOG: Far tree pictures can take the light as the near trees do (`bigworld.impostor.mesh_light`, off; on in `level-forest`).
- `docs/bugs.md`: Far pictures of statics: empty texels pull the normals of small mips (`sf_lod/src/impostor.rs` `mip_chain`), above.
