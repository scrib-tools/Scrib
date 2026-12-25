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

**Built: FS-L4, the lamps' shadows.** `shadow.lamp.enabled` (on), in the engine (`sf_sky_bevy/src/lamp_shadow_switch.rs`): off, every lamp's shadow
fades out, then the whole chain sleeps (budget, bias, lamp cache, atlas policy); on, it starts from nothing. It sleeps at `shadow.lamp.count` 0 too
(Low, Extremely low), where the budget and the cache still ran every frame. The atlas textures stay allocated. Changed beside it: the atlas settings
are written only when they change, not every frame.

**To try them:** Ctrl+F3: "Lamp shadows", "Rain, snow and ash in the air", "Flames, smoke and steam of the models", "Lamps and torches (local lights)"; or the
console, `ab light.local.enabled on,off`, `ab shadow.lamp.enabled on,off`, camera still. `--off particles` and `--off lights` still leave them out of a run (switch: "not built").

**Tested,** Linux, headless: FS-L4, on the merge with `main` 238dcb31e: `sf_sky_bevy` whole (172; three new: nothing runs once off, a wall moved meanwhile
casts from its new place, on again in mid-fade), `mw_devtools_bevy` tunables and part switches (21), clippy on both. Before that merge: FS-L6 `sf_precip_bevy` (16) and its clippy; FS-L7 `mw_assets` particles (24); FS-L8 `sf_sky_bevy` local lights, shadow
budget, quality (10), `mw_devtools_bevy` part switches and tunables (21); clippy on these three crates, the censuses, the wiki check.
Not run: the tests of `mw_exterior_bevy` and `sf_weather_bevy`, the app's build, `cargo hakari`, `cargo deny` (`sf_precip_bevy` gained `sf_tunables`
and `sf_tunables_bevy`). Nobody has seen any of it run. What each saves is not known: only the laptop can measure.

**Next,** one switch per slice, each with a test that nothing runs when off:
1. What is left of FS-L4: a switch for the redraw of what moves. `--off movershadows` sets `bevy_pbr::ShadowMoverRefresh`, which only the old cube maps
   read; the lamps run on local shadows v2 (`local_shadows.rs`), where a moving caster is a "dynamic" layer. So it belongs into `sf_sky::local_shadows`
   (hold a dynamic layer at its last draw), not into the old resource.
2. FS-L5 water: `mw_environment_bevy/src/water.rs`; `claude/after-sea` and `claude/after-shore` change it, so last.

**The row `lamps` of `NEXT.md`:** taken by lane gaps (`claude/after-lamps`).

**Lines for the shared files.** CHANGELOG: Rain, the models' flames and smoke, all lamps and their shadows can be switched off and on in the running game (FS-L4, L6 to L8).

**Merge:** `main` 238dcb31e (batch 18) is merged in, no conflict. Tried on 25 December, 08:09: clean with `origin/claude/ui`; `claude/after-lamps` only
`Cargo.lock`; `claude/after-particles` two files.
With `claude/after-particles`: in `sf_precip_bevy/src/occlusion.rs` keep both (its `tell_landing` must go on running when the switch is off, so that it
sees the empty map). In `mw_assets/src/lib.rs` the particle systems moved into `particles::add_update`: put its `gpu_particles::switch` and `refresh`
there, after `sync_materials`, and let `stop_particles` despawn its `EitherPath` children, or GPU emitters outlive the switch.
**Lane solid:** the interface part `pause` is done and in `claude/ui` (`docs/briefs/ui/pause.md` there). `claude/after-dev-panel` is done, its handoff is
there; from 16:00 it merges `main` (`AFTER-V1.md` 3).
