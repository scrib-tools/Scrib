# Feet that wade splash (row `wading`, lane playtest)
Branch `claude/after-wading`: `claude/after` at 5c374c4b1 with `claude/after-splashes` merged in (no conflict). **Nothing new is built and nothing was compiled here yet:** a player sees no difference.
The rule for one foot is there and tested (`sf_fx/src/wade.rs`, by 16 tests on its own branch); nobody calls it. What is missing, and what falls into water: `splashes.md`.

## Read against the code on 25 December, ready to build
1. **Switch** `fx.wading.enabled` (off) in `sf_fx/src/settings.rs`, beside `FX_WATER` and in `TUNABLES`; not `water.wading` as `splashes.md` says: every asker's switch is `fx.<who>.enabled`.
2. **Engine system** `sf_water_fx_bevy/src/wading.rs`: `WadingPlugin` (needs no renderer) and a resource the host fills each frame: per foot a key, its place (`DVec3`), the water's height there
   (`Option<f64>`), the body's girth, and the rules. One `WadingLimb` per key; a key not fed goes. A `WadeCue` becomes `PlayFx { size: cue.size * girth, dir, .. }` at `FxPlace::World`.
   The crate needs `sf_fx` with the feature `bevy`, `sf_coords`, `bevy_time`: then `cargo hakari generate`.
3. **Where feet are**, a function in `sf_controller_bevy/src/lib.rs` beside `FootProbes`: for each `animator.asset.graph` leg with `support`,
   `frame.to_world((output.model.translation(leg.effector()) - Vec3::Y * leg.sole) * scale)`, only if `animator.posed()`. Not `output.probe_origins`.
   Tests: `walk_asset()` in that crate's `tests.rs` gives an animator with a synthetic walk.
4. **Game feeder** `mw_environment_bevy`, in `PostUpdate` like `reactive_bodies::add`, the same people: `ActionBody` (frame: `CharacterFrame::new(body.frame_origin.offset(transform.translation), Mover::yaw_of(transform.rotation))`,
   scale from the animator's own `Transform`) and `Mover` without `Dormant` (`drawn_frame()`, `body_scale`, `mover.animator`); an `ActionBody` wins; skip `ViewArms`. The distance to the
   eye before the water is asked. Worldspace: `crate::swim::worldspace`. Rules: `LiveRecords`, then `Loaded`, as `Asks` in `water_fx.rs`. It must run after the pose of the frame; the order against `AnimSystems` was not looked up.
   Off, or no `wade` in the record: returns before any query.
5. **Data:** `wade:` in `base/records/water_fx.ron`; `base/records/fx/wade_throw.ron` and `wade_drip.ron` after the pattern of `splash_small.ron`.
6. **Scene** `level-wade`, level `wade`: the pool and ramp of `water-lab.ron` (depth 0 at 1.3 m, 0.5 m at 3.5 m, 1 m at 5.7 m along the ramp), without its Morrowind lamps and bubbles. Somebody walks to and fro by
   `actors: [(.., path: Some((points: [..], mode: PingPong, speed: 1.4, wait: 1.5)))]`, one more with `run: true, speed: 4.0` (`robe-walk.ron`); whether a path leads through water was not tried. Panel: `particles.kit.ron` is the pattern. Flags `--set fx.enabled=true --set fx.wading.enabled=true`.
7. Tests in the game: as `water_fx_tests.rs` (`asking`, `Seen`), a made-up record, one person through the lake: asks while the feet are wet, none on dry ground, none while off.
8. The wiki's "Splashes" and its known limits, a ledger line, a visual check, this file's first line in the owner's words. Then into `claude/after` with a line in `moves.md`.

## Also this lane's, not begun
`claude/after-sea` (storm sea) goes into `claude/after`: a trial merge on 25 December, 10:03, had no conflict with it (5c374c4b1; the shore branch came in since). To do: merge, compile, its named tests (`sea.md`), push, the line in `moves.md`.
How the owner tries it is in `sea.md`: `scene level-open-sea` and `scene level-swash`.
