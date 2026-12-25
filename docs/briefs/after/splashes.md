# After version 1: splashes (row `splashes`, lane playtest)
Branch `claude/after-splashes`, from `main` 01880ee3e; merges clean with it, with `origin/ci/batch18` and with `claude/after-particles`, which changes `sf_fx` too. CI never ran. Rows WH-1 to WH-4: `bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:164. TIDAL 07 has no licence; its code was not opened here.

## Found
WH-1 is half built on `main`: bodies and things that FALL into water splash (`sf.fx.water`, `mw_environment_bevy/src/water_fx.rs`, wiki `particles.md` "Splashes"). Missing: legs that wade.

## Works: the rule alone, nothing plays it yet
`superfargoth/crates/sf_fx/src/wade.rs`: the optional field `wade` of the record `sf.fx.water` (`Wade`: `goes_in`, `pushes`, `comes_out`, `drips`, `reach_m`, `max_size`) and `WadingLimb::step`, one foot. By the foot's own speed, so a wave over a standing foot does nothing; size = speed / `from_mps`.
Tested: `sf_fx` whole (16), clippy on it with `bevy`; `sf_fx_bevy` and `sf_water_fx_bevy` compile, the game's crates were not built. In the game nothing changes: no record has the field.

## Next, in this order
1. **Engine system** `sf_water_fx_bevy/src/wading.rs`, its own `WadingPlugin` (the crate's `WaterFxPlugin` needs a renderer, this one must not): a resource the host fills each frame, as `WaterBodies` (`sf_water_bevy/src/reactive.rs`): per foot a key, its place, the water's height there, the body's girth (1 = a person, times the size), and the rules. It keeps a `WadingLimb` per key (drop those not fed), writes `FxRequest`. Switches `water.wading` (off in the game) and `fx.enabled`; off must cost nothing.
2. **Where feet are:** `sf_controller_bevy`, beside `FootProbes`: from an `Animator` (`posed()`), its drawn `CharacterFrame` and scale, each support `Leg` of the graph (`sf_anim_graph/src/compiled.rs`): `output.model.translation(leg.effector())`, less `leg.sole`, times the scale, `frame.to_world`. NOT `output.probe_origins`: they are led by one update and hold the toes too.
3. **Game:** only a feeder in `mw_environment_bevy`: from the animator up its parents to the `ActionBody` (frame: `frame_origin.offset(transform.translation)`, as `mw_player_bevy/src/avatar.rs` `feed`) or `Mover` (`drawn_frame()`, `body_scale`); an `ActionBody` wins over a `Mover` on one entity; skip `ViewArms`; stop at `reach_m` before the water is sampled. Rules from `LiveRecords`, as `Asks` in `water_fx.rs`.
4. **Data:** `wade:` in `base/records/water_fx.ron`, effects in `base/records/fx/` (thrown water, drips); scene `level-wade`: steps from ankle to chest depth, somebody who walks to and fro, the switches on the panel.
5. The wiki's "Splashes", a ledger line, the known limit "wading: nothing". Then WH-2 to WH-4; WH-4 (wet band) and spray at the shore touch `claude/after-shore`, look there first.

## Lines to add
None yet: nothing a player can see.

## Draft of step 1 (touch, 25th 10:15 Bangkok), never compiled
`docs/briefs/after/splashes-draft/wading.rs.txt` and `wading_tests.rs.txt` go to `sf_water_fx_bevy/src/`: `WadingPlugin`, `WadingFeet` (the host lists the feet each frame), `Wading`
(the feet that are followed; `busy(key)` = still drips, go on listing it). They need `sf_fx` (feature `bevy`), `sf_coords`, `sf_records` (tests) and `bevy_time` in the crate's manifest, `cargo hakari generate`.
Step 2, read in the code: go by `animator.output.posed`, not `posed()`, which is false in every frame a far body's animation skips, so its feet would be forgotten.
Before building: merge `claude/after` in; it holds the particles, and this branch meets them in `sf_fx/src/lib.rs` alone.
