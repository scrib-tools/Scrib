# Swimming and floating

## What it does

Swimming (FL-5c) and floating bodies (buoyancy BY-6) on the water's CPU twin. Overview: [Terrain and water](terrain-and-water.md).

**What a query costs:** the step only moves the sea's clock; the first `WaterQuery::sample` that needs the swell works the wave field out
for that step (`superfargoth/crates/sf_water/src/query.rs`, `DueWaves`). Where the shore field has faded the swell to nothing (on land)
neither the twin nor the shore waves are asked, so a crowd in a town costs no waves. `WorldspaceWater::wave_steps` counts them.

**What people on land cost:** `swim` leaves the bodies that touch water in `InWater` (`sf_swim_bevy/src/swim.rs`); the breath rule
runs only while somebody is in it or holds a `Breath` (`sf_swim_bevy/src/breath.rs`, `anybody_in_water`), the harm only when
somebody drowns (`harm`). No sheet is looked up for Water Walking or Swift Swim while none anywhere has one running (`swim.rs`, `BodyEffects`).

## How it works

**Whose it is (2026-12-24):** the swim and breath systems are the engine's, `sf_swim_bevy::{SwimPlugin<W>, BreathPlugin<W>}`, each works alone.
A game hands in: its water (`SwimWater`: the query, and which worldspace; none is dry), its step ordered before `SwimSystems::Swim`;
the effect keys that change swimming or breathe water (`SwimEffects`, none by default: then no sheet is read); `SheetElsewhere(entity)` on a body whose
sheet is neither on it nor on a child; `Sinks` on a body that never swims (everybody swims by default): it stands, walks and falls under water
as on land, slowed and carried as a wader (`sf_water::swim::sunk`), and is still in `InWater`, so it can drown; `Drowns` on who needs air, the body or a child of it (nobody by default). The harm is a message,
`Drowning { body, damage }`, a tick: `harm` takes it off the sheet's health role before `StatSystems::Apply`; a game that keeps health elsewhere
reads the message. A second user is the sample, `sf_sample/src/pool.rs`: a level's `water` line, `sample.swimmer` records
(who `drowns`, who `sinks`), health without a sheet, no systems at all on a dry level (`cargo run -p sf_sample pool`; tests `tests/it/pool.rs`).
Morrowind's side is `mw_environment_bevy/src/breath.rs` (three observers mark the player's body and `NPC_` records, and unmark
other kinds; the breath settings) and `swim.rs`: `Water` with the exterior to fall back on,
`SwiftSwim`, `WaterWalking` and `WaterBreathing`, the player's link to the `PlayerCharacter` (two observers), `fSwimHeightScale`.

**Swimming (FL-5c, 2026-11-26):** `sf_swim_bevy/src/swim.rs`, `FixedUpdate` in `ControllerSystems::Drive`
after the water's `step`: every awake `Mover` not in `Fly` (NPCs, creatures; system `swim`) and every
`sf_action_bevy::ActionBody` not in `Fly` (the player; system `swim_bodies`, before `ActionSystems::Move`, logs
`swim: body ... starts / stops swimming` only on entering or leaving the water, `swim.rs` `transition`) asks `WaterQuery::immersion` for its capsule in the active
worldspace, the pure rule `sf_water::swim::medium` decides (`swim.enter_fraction`, `swim.exit_fraction` hysteresis), and the
system writes `MoverMode::Swim { surface }` or back to `Ground`, and `Locomotion::current` (the sample's horizontal
velocity x `swim.current.gain`, x `swim.current.wade_gain` x submerged share when wading, capped at
`swim.current.max_mps`; zero when dry). The mover adds the current to its displacement before the sweep, so banks stop
the drift and the intent stays relative to the water. Wading (WD-1, swimming.md "Wading"): the systems also write
`Locomotion::water_drag` = `sf_water` `Medium::drag` (`1 - wade_factor(f)`, f = submerged share: 1 up to
`swim.wade.start` 0.1, smoothstep down to `swim.wade.min_factor` 0.5 at `swim.enter_fraction`; 0 dry, swimming or
flying), and the mover keeps `1 - water_drag` of a walker's intended horizontal speed (`mover.rs`, after
`motion.goals`; not on a water floor, not swimming or traversing; the current and root-motion windows unscaled). One rule for every body in the query: sea, flooded interiors (IP-1, IP-2), lab levels with `water` (WL-1, as a flooded interior), guide lakes
and rivers. Morrowind's `fSwimHeightScale` (0.9) sets `swim.enter_fraction` at the `Mod` layer at start (`water.rs`
`WaterInputs::build`, `swim.rs` `add`); a swimmer floats at 0.75 of its height (`MoverParams::swim_depth`), above the 0.6 exit; one
below that top with no vertical intent floats up to it at `move.swim.rise_mps` (`MoverParams::swim_rise`, SW-2), never past it. Strokes move at `move.swim.speed_scale` 0.5 of the land gait (`MoverParams::swim_speed_scale`, OpenMW `fSwimRunBase`, SW-3; the rise and the current unscaled), times `1 + 0.01 x` the running Swift Swim magnitude (`sf_swim_bevy/src/swim.rs` `swim` and `swim_bodies`, SW-12; a magnitude stat of the game's effect table, EF-W). `Fly`
movers (pure-swimmer creature scaffold, noclip) are skipped. Water Walking (WW-1, WW-2): a non-flying body with a running
`WaterWalking` effect gets `Locomotion::water_floor` (`sf_water::swim::walk_floor`, none deeper than `(enter_fraction + 1)` x
its height) each tick in `swim`/`swim_bodies`; the mover stands it on the surface as one more ground hit and lifts a swimmer
or wader there when the way up is clear; a `Ground` body within `step_up` of its floor never swims; effect gone = floor
gone, it falls in. The action layer senses the swim (`Sense::swim`, filled by
`sf_action_bevy` from `MoverMode::Swim`, none while traversing): `Phase::Swimming` runs base rule `loco.swim`, never
`air.fall` or a coyote jump; water entry ends `air.jump` (touchdown edge, no landing band); a Jump press in water
latches for swim-state rules; Sneak held there is no sneak gait (SW-4). Stamina (SW-13): plain strokes are free; Sprint + stick is `Mode::FreeRun` in water too, so the sprint stroke drains by the land sprint rule (`sf_combat` `vitals`, near a hostile) and winded ends it; breath never reads stamina. Steering (`sf_action` `step.rs` `swim_intent`,
SW-5): Jump held rises and Sneak held dives at `move.swim.vertical_ratio` x the run forward speed, stick or not; once the
feet are `move.swim.pitch_below_m` under the top, the stroke along the view follows the view pitch (flat at the top).
A sneak set to toggle is parked while the player swims (`mw_player_bevy/src/swim_keys.rs`, SW-5b): it clears on entry,
Ctrl dives only while held, and the toggle returns on land once the key is up. The player's animation graph gets
`swimming` from `MoverMode::Swim` (`mw_player_bevy/src/avatar.rs` feed, SW-6), which selects its swim states.
Jump (or Up) with forward at a quay whose lip is 0.72-1.25 capsule heights over the swimmer's feet (just under the
waterline to ~0.9 m above it) starts `traverse.swim.climb_out` (`superfargoth/base/framework/rules/traversal.ron`, SW-10): the high
mantle's clip warped onto the top; the water rule turns the body to `Ground` as the warp lifts it out.
Breath (`sf_water/src/breath.rs` rule, SW-7; `sf_swim_bevy/src/breath.rs` system, SW-8): a submerged body that `Drowns` (the player and NPCs, never a
creature) holds `swim.breath.hold_s`, then loses `swim.breath.damage_per_s` health every tick at 0
(a `StatCommand` before `StatSystems::Apply`), refills over `swim.breath.refill_s` out of the water; a `Breath`
component (`sf_swim_bevy::breath`, seconds left + hold) exists only while submerged or refilling, and the HUD
(`mw_player_bevy/src/hud.rs`, SW-9) shows a `breath` bar after the vitals while it holds less than a full breath; `fHoldBreathTime`, `fSuffocationDamage`, `fSwimHeightScale` set
the Mod layer. Water breathing is the running `WaterBreathing` magnitude on the sheet (a magnitude stat in `mw_effects`
since EF-W). Not built: strokes (ROADMAP 3.6); the bar is teal, OpenMW's drowning colour (owner check WA-18, `scene wa-seyda-swim`). Guide rivers are wade-deep: their surface lies ~0.6 m above uncarved 18 m ground (no bed
yet), so swimming happens in the sea, lakes and pools.

**Floating (buoyancy BY-6, `mw_environment_bevy/src/float.rs`; spec `superfargoth/docs/specs/buoyancy.md`).** The
game runs `sf_buoyancy_bevy::BuoyancyPlugin<Water>` after the water step. Every dynamic body that wakes in a worldspace
the CPU query has water for (the exterior and every interior with a water level, IP-1) gets a `Floater`: items at the adapter's
density from the record weight (`item_density`: weight x 0.5 kg over the body volume, weightless 400 kg/m3, never the
0.2-60 kg simulated clamp), other bodies (dev balls `V`) at mass over volume. Items that never woke stay where they were
placed, even under water. Corpses (BY-7, `attach_corpses`): a death ragdoll (`sf_ragdoll`, not Delirium's) gets one
`Floater` of all its bones at `mw.buoyancy.corpse_density` (1050 kg/m3, BY-7b: corpses sink and settle on the bed), gone with the ragdoll.
Drag uses the velocity a body moved at over the last step (rapier's post-step `linvel` carries ~g dt / 2 of phantom
sink at rest, which lifted dense bodies), and a floated body sinking faster than `buoyancy.wake_sink_speed_mps` stays
awake until it rests (BY-7b, `sf_buoyancy_bevy/src/tick.rs` `float`).
Switch `buoyancy.enabled`. A floating body going into the water writes one `sf_buoyancy_bevy::EnteredWater` (surface
point, downward speed against the water and its own, real mass; BY-8), none while it bobs; the splash particles read it
([particles](particles.md) "Splashes"), no sound yet.
Cost (BY-9, release): 0.10 ms per tick at the full 256-pontoon budget (32 crates on a 12 m/s ocean), 136 us to
build a cooked hull's pontoons at attach.

