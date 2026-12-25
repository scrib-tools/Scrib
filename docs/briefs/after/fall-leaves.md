# Handoff: fall-leaves (lane playtest, 2026-12-25)

Row `fall-leaves` of `NEXT.md`, branch `claude/after-fall-leaves`, from `claude/after`. **Researched, spec and page written, the owner answered (B, lively; seasons
count, but off for Morrowind by default). Slices 1 and 2 of 5 built.** Nothing to look at yet: no kind of tree is shipped, nobody lists crowns.
Spec: `superfargoth/docs/specs/fall-leaves.md`. Page: `docs/reviews/sheet-fall-leaves-2026-12-25.html`.

**Built**
1. The words of an effect file: `facing: Tumble`, `sway`, `lies_s`; `PlayFx::spread` and `ground` (wiki "Particles", "Leaves, shards").
2. `sf_fx/src/shed.rs` (record `sf.fx.shed`, the rule, `Sheds`), `sf_fx/src/crowns.rs` (`SheddingCrowns`), `sf_weather_bevy/src/leaves.rs` (who asks, `SeasonPin`),
   `GameFxPlugin` fills `Sheds` and reloads them. Tunables `fx.leaves.*`; Morrowind's `tunables.ron` turns `fx.leaves.seasons` off.

**Tested 25th** (CI never ran): new tests in `sf_fx/src/shed.rs`, `sf_weather_bevy/src/leaves_tests.rs` and `what_a_tree_sheds_is_a_file` in `mw_fx_bevy`; clippy of
`sf_fx`, `sf_weather_bevy` and `mw_fx_bevy` with all targets; all library tests of the three with `claude/after` merged in, green but for:
**Red, not from this work:** `mw_fx_bevy` `every_shipped_file_is_a_playable_effect` at `smoke_column.ron` ("left 0, right 1"), each time. Likely since the smoke sheet
(5eb7c893a, lane `touch`): the headless test app cannot read `framework/fx/smoke.png`, and an effect whose picture cannot be read is dropped (`picture` in
`sf_fx_bevy/src/pool.rs`). Not repaired; not checked whether the game itself finds the picture.

**Next, slices 3 and 4 together, so that there is something to see**
- `sf_bigworld_bevy`: a new file `crowns.rs`. When `SheddingCrowns::wanted` changes, read `CanopyForest::source.tile(..)` round it and `list` a `Crown` for each tree whose species sheds.
  Size from `CanopySpecies` (`dims`, `rho`, as `sf_bigworld/src/stand_in.rs` places the crown) times the instance's scale. Which kind a species sheds, and the
  ground's height for the plane, come in a resource from the host; without a height a slope looks wrong. Needs `sf_fx` with `bevy` in its Cargo.toml.
- `sf_level` `ScatterSpecies`: a field `sheds`. `bevyrrowind/.../level/scatter.rs` hands it over; `TreeKinds` makes one kind per model, so map through its `Variants::kinds()`.
- Two effects and two `sf.fx.shed` records (broad leaf, needles) in `bevyrrowind/base/records/fx/`, streams (`Rate`), `lies_s` about 8, `max_distance_m` above the reach.
  Leaf and needle pictures: made by a small script beside `superfargoth/tools/fluid_sheet`, into `superfargoth/base/framework/fx/`.
- Level `fall-leaves`, its kit (wind rows as `cloth-lab.kit.ron`; season as a choice that writes `SeasonPin`), `level-fall-leaves` in `scenes.ron` with
  `fx.leaves.enabled`, `fx.leaves.seasons` and `bigworld.mesh.enabled` on; the visual check, and a reach test as `level/sun_glare_tests.rs`.
- Morrowind's calendar has no seasons (`seasons: []` in `calendar.ron`), so the switch does nothing there until four are written in.
Then slice 5, Morrowind's own trees.

**Limits:** the ground is a plane; a leaf is lit as its whole crown is, not by the way it faces.

**Cloud:** `apt-get install mesa-vulkan-drivers libwayland-dev libasound2-dev libudev-dev` first. The first build takes over 15 minutes on 4 cores.

**ROADMAP line:** falling leaves `[~]`, effect words and the shedding rule built, off; next the scene.
