# Handoff: fall-leaves (lane playtest, 2026-12-25)

**To look at: `bevyrrowind scene level-fall-leaves`, switch `fx.leaves.enabled` (on in the scene, off in the game).** Look for: always a few leaves in the
air, a flurry when the wind rises, they lie flat on the slope about 8 seconds and fade. Panel (Insert): on / off, how many, wind and gusts, season, cameras.
Check LEAF-1. **Nobody has seen it**: the look, the colours, the sizes and the numbers are guesses; no real card, no cost measured.

Row `fall-leaves` of `NEXT.md`, branch `claude/after-fall-leaves`, from `claude/after`. Researched, spec and page written, the owner answered (B, lively; seasons
count, but off for Morrowind by default). **Slices 1 to 4 of 5 built.**
Spec: `superfargoth/docs/specs/fall-leaves.md`. Page: `docs/reviews/sheet-fall-leaves-2026-12-25.html`.

**Built**
1. The words of an effect file: `facing: Tumble`, `sway`, `lies_s`; `PlayFx::spread` and `ground` (wiki "Particles", "Leaves, shards").
2. `sf_fx/src/shed.rs` (record `sf.fx.shed`, the rule), `sf_fx/src/crowns.rs` (`SheddingCrowns`), `sf_weather_bevy/src/leaves.rs` (who asks, `SeasonPin`).
3. `sf_bigworld_bevy/src/crowns.rs`: the planted woods' near trees as crowns, from worker threads, while near trees are drawn (`bigworld.mesh.enabled`).
   `ForestSheds` says what a kind sheds and how high the ground is. A level names it: `sheds` of a `scatter` species.
4. `bevyrrowind/base/records/`: `fx/leaf_fall.ron`, `fx/needle_fall.ron`, `falling_leaves.ron` (`broad_leaf`, `conifer`). One more kind of tree: one more entry.
   Pictures: `superfargoth/tools/leaf_cards`. The scene, its panel, the season row for any kit (`level/season.rs`).

**Tested 25th** (CI never ran): on the merge with `claude/after`: clippy of `sf_bigworld_bevy`, `sf_level`, `mw_exterior_bevy` and `mw_fx_bevy` with all
targets; all library tests of `sf_bigworld_bevy` (its ten that need a graphics card were skipped) and of `mw_fx_bevy`; of `mw_exterior_bevy` only the levels' modules
(`fall_leaves`, `forest_lab`, `kit`, `tests`, `weather_pick`, `land_tests`). Counted in the scene's test, any season, before the ceiling: 2 births a second round a camera in
still air, 12 at 8 m/s, 33 at 15 m/s. The scene itself was never opened: this machine has no Morrowind.

**Next, slice 5: Morrowind's own trees.** They are placed objects, not a planted wood: a lister of its own (as `sf_bigworld_bevy/src/crowns.rs`), a file that
names the record per tree model, the crown's size from the model's box, none in interiors or under a roof.
Morrowind's calendar has no seasons (`seasons: []` in `calendar.ron`), so the season switch does nothing there until four are written in.

**Limits:** the ground is a plane under each tree; a leaf is lit as its whole crown is, not by the way it faces; leaves are born in a box round the crown, so a
few start just outside its round shape; a tree at the edge of the reach joins up to a tenth of the reach late.

**Cloud:** `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev` first. The first build takes over 15 minutes on 4 cores.

**ROADMAP line:** falling leaves `[~]`, scene `level-fall-leaves` awaits the owner; next Morrowind's own trees.
