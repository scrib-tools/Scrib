# Cloth in the wind: state (branch `claude/lane-gaps`, after version 1)
**Sheet:** `docs/reviews/sheet-cloth-2026-12-24.html`, awaiting the owner (A wind only, B wind + touch near the player, C real cloth for all near; B advised). The answer comes in `gaps.md` on `claude/orders`.

**Built:** the sheet only. No code yet, nothing compiled, CI never ran. `origin/main` c60d8ec2c is merged.

**Next, needed by every option. A plan, not checked by a build; one commit each:**
1. **Shelter in the one wind.** The field exists: `sf_wind` (CPU and WESL twins, gusts, 32 local sources), `sf_wind_bevy` (`WindField`, `WindBuffer`, `wind_sample`, `wind_sample_prev`). Grass, precipitation and particles use it. Shelter is missing. Proposal: a fixed array of zones (box, turn, factor, soft edge) at the end of `WindData`, applied in `wind_sample*` and in `WindFrame::sample`. It scales the weather's wind, not the local sources. Keep it in `WindField`, not in `WindState`: that one is saved. Update `DATA_VEC4S`, `pack` and `sf_wind/tests/wgsl_twin.rs` (skips without a graphics card).
2. **A cloth record**, crate `sf_cloth` (no Bevy): size or mesh part, held edges or points, weight, stiffness, flutter, light-through, in a file. Plus the bend as a pure function with its CPU twin: moves more the further from the held edge, keeps its length, hangs in a lull, faces the wind. Out of step per object. New crates need hakari (CONTRIBUTING "Adding a crate"); `cargo-hakari` is not installed here.
3. **A cloth material**, `sf_cloth_bevy`: `ExtendedMaterial<StandardMaterial, _>`, two-sided, `diffuse_transmission`. Pattern to copy: `sf_groundcover_bevy/src/material.rs` (wind binding 101, prepass stage for shadows and motion vectors, `quantise_hz`) and its `shader_tests.rs` (wesl + naga, no graphics card). `bevy_light/src/lib.rs:278`: a transmitting surface needs `TransmittedShadowReceiver` and a matching `thickness`.
4. **Test level `cloth-lab`**: flag on a pole, hanging banner, tent wall, sail, lamp behind cloth, a sheltered corner; wind strength on the panel. Pattern: `bevyrrowind/base/levels/particles.ron` + `.kit.ron`, `level/effects.rs` + `effects_tests.rs`, `level-particles` in `scenes.ron`, a visual-checks entry. Off in the game (`cloth.enabled`, in `CATALOG`).

**Solver (B or C):** the robe one (`sf_anim/src/cloth.rs`) has sound parts (length, tethers, capsules, 1/240 s steps), but pins only row 0, is driven by a walking root, and takes wind as one acceleration for all particles, so a flag leans and never flutters. A new one for world cloth, same method, wind force per triangle. Robes stay untouched. Its hard part: the change from bend to simulation must not show.

**Morrowind:** the repository lists no exact model names for banners, tents or sails, only word tokens (`interaction-adapter.md` 403: `banner`, `tapestry`, `curtain`). For the laptop: list the model files whose names hold `banner`, `flag`, `tent`, `sail`, `awning`, `curtain`, and whether the cloth is its own shape.

**Sources:** only GitHub opens from here. gdcvault, blog.playstation.com, 80.lv, fxguide, havok and mamoniem are blocked, so Ghost of Tsushima, God of War, Assassin's Creed and Sea of Thieves are not in the sheet. Read DagorEngine's `rendinst_flag.dshl` for ideas; check its licence before any port.

**Machine:** `apt-get update`, then `libwayland-dev libxkbcommon-dev libudev-dev libasound2-dev`.
**Lines for ROADMAP, CHANGELOG, DECISIONS:** none yet.
