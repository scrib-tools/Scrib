# `claude/after-switches`: live switches for what needed a restart (lane solid, 2026-12-25)

Row `switches` of `docs/briefs/lanes/NEXT.md`, `superfargoth/docs/specs/feature-switches.md` FS-L4 to FS-L8. Not for version 1. CI never ran on
this branch.

**Built: FS-L6, what falls.** `weather.precip.enabled` (on): rain, snow, ash and dust in the air. Off, neither system that places the drops or
decides on their occlusion map runs, nothing is drawn, the map is not redrawn. The weather goes on: wetness, sound, lightning, rings on the water.

**Built: FS-L7, the models' particles.** `mw.particles.enabled` (on): flames, smoke, steam. Off, the emitter instances are gone and none of the
module's systems runs; on, each burns at once as if it had all along. What tells creatures' emitters when to emit still runs (`gate_particles`).

**Built: FS-L8, local lights.** `light.local.enabled` (on), in the engine: every point and spot light, spells and torches too. Off, a light reads
hidden, so clustering, shadow budget, lamp cache, GI list and flicker skip it; one small system looks only at lights that changed. On, each is as its
host wants it by then. Flames, glowing meshes and far light sprites stay. Sneaking does not read these lights, so it is unchanged.

**To try them:** Ctrl+F3: "Rain, snow and ash in the air", "Flames, smoke and steam of the models", "Lamps and torches (local lights)"; or the
console, `ab light.local.enabled on,off`, camera still. `--off particles` and `--off lights` still leave them out of a run (switch: "not built").

**Tested,** Linux, headless: FS-L6 `sf_precip_bevy` (16) and its clippy; FS-L7 `mw_assets` particles (24); FS-L8 `sf_sky_bevy` local lights, shadow
budget, quality (10), `mw_devtools_bevy` part switches and tunables (21); clippy on these three crates, the censuses, the wiki check.
Not run: the tests of `mw_exterior_bevy` and `sf_weather_bevy`, the app's build, `cargo hakari`, `cargo deny` (`sf_precip_bevy` gained `sf_tunables`
and `sf_tunables_bevy`). Nobody has seen any of it run. What each saves is not known: only the laptop can measure.

**Next,** one switch per slice, each with a test that nothing runs when off:
1. FS-L4 lamp shadows: `shadow.lamp.count` 0 already turns them off live; left are a switch of that name and one for the redraw of what moves
   (`with_mover_shadows`, `apps/bevyrrowind/src/main.rs`). `claude/after-lamps` changes `shadow_budget.rs`: look there first.
2. FS-L5 water: `mw_environment_bevy/src/water.rs`; `claude/after-sea` and `claude/after-shore` change it, so last.

**The row `lamps` of `NEXT.md`:** taken by lane gaps (`claude/after-lamps`).

**Lines for the shared files.** CHANGELOG: Rain, the models' flames and smoke, and all lamps can be switched off and on in the running game (FS-L6 to L8).

**Merge:** clean with `main` 01880ee3e, `origin/ci/batch18` (0 conflicts) and `claude/after-lamps`; two files with `claude/after-particles`.
With `claude/after-particles`: in `sf_precip_bevy/src/occlusion.rs` keep both (its `tell_landing` must go on running when the switch is off, so that it
sees the empty map). In `mw_assets/src/lib.rs` the particle systems moved into `particles::add_update`: put its `gpu_particles::switch` and `refresh`
there, after `sync_materials`, and let `stop_particles` despawn its `EitherPath` children, or GPU emitters outlive the switch.
**Lane solid:** #17 is at 38e6cd9a2, green, reviewed with 0 to fix, in batch 18. Its review names five "later" points, all about a place that is
gone; not touched. `claude/after-dev-panel` is done, its handoff is there.
