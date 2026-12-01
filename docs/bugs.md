# Bugs

**The one list of known bugs** (owner 2026-11-29): regressions, broken behaviour, failed or rejected owner checks,
flaky tests and tool bugs, for both parts. Nothing else holds bug lines: the ROADMAP holds features and planned fix
passes, `bevyrrowind/docs/visual-checks.md` holds checks awaiting the owner's eyes, `bevyrrowind/docs/hard-problems.md`
holds briefs for the hardest ones (tagged `H<n>` here).

## Rules

- **One line per bug:** `BG-<n> | status | what (who saw it, when, exe or scene) | evidence (visual-check entry, log,
  path:line, ledger) | old IDs`. Keep it under ~400 bytes; detail goes in the visual-check entry, ledger or spec.
- **Status:** `open` (not diagnosed), `diagnosed` (cause known, say it), `fixing (<session>)`, `fix built, awaiting
  owner (<check ID>)`, `stale?` (code changed since, re-check before work).
- **New bug:** next free number (the highest `BG-` here or in the archive, +1), in its system's section (section names =
  `docs/SYSTEMS.md` rows). Diagnose before fixing (CONTRIBUTING "How we decide" 5).
- **Fixed and confirmed** (or a headless-only fix that is verified): move the line to
  [`archive/bugs-fixed.md`](archive/bugs-fixed.md) with the date and commit. A failed check becomes a bug line here;
  its entry in `bevyrrowind/docs/visual-checks/<system>.md` stays as the repro.
- **A fix pass** for several bugs gets one ROADMAP line that names the BG IDs (e.g. ROADMAP 3.3, the physics pass).
- Old IDs (`ROADMAP 1.36`, `SH-13`, owner-bugs `#15`) stay in the line so a grep for them lands here. The lines as they
  were before this file: [`archive/bugs-sources-2026-11-29.md`](archive/bugs-sources-2026-11-29.md).

## Shadows
- BG-120 | open | Lamp shadows run in full daylight: 7 lamps cast shadows at noon on the `balmora_walk` bench (about 0.2 ms GPU plus render-thread time, lamp shadow code), where the sun should outweigh them (`shadow.lamp.day_gate` meant to drop them). Check the gate (contrast vs sun, per lamp) on the v2 path once it is the default. | another session's perf reading 2026-11-30 (balmora_walk, noon) | ROADMAP 1.4

Wiki `engine/shadows.md`, ledger `shadows.md`, hard problem H2.

- BG-116 | fixed, owner OK 2026-11-30 (dynamic layers never wait for the draw budget, spec §3.4; re-check: carried item and NPC shadows smooth) | Local shadows v2: the shadow of a carried item moves in steps instead of every frame; v1 was smooth (owner 2026-11-30, SH-46 re-run, `scene census-lamps-v2`, 16:52 dev exe; log shows physics carry Grabbed/Dropped). Blocks v2 as default: carried torches and lanterns will step too. Suspect: a moving caster's redraw waits in v2's draw queue / caster budget (handoff: queued ~20, oldest_wait <= 5 frames) instead of being drawn the frame it moves | SH-46 | -
- BG-1 | open | Owner 2026-11-29: "still a big bug with shadows", not to fix now; details to come from the owner (may be BG-2 or BG-3). | - | -
- BG-2 | fix built, owner OK 2026-11-29 (SH-35, wt/shadows bb0d3285; awaiting merge) | Sun shadows shimmer as the sun moves (owner 2026-11-26, exe 1c699df9, Seyda Neen hour 12). Diagnosed 2026-11-29: the sun transform is rewritten every frame, unstepped (`sf_sky_bevy/src/lib.rs:737`); texel snapping cancels translation, not rotation; the crawl grows with distance from the floating origin. | `docs/reviews/shadow-audit-2026-11-29-verify.html` | ROADMAP 1.32
- BG-3 | fix built, awaiting owner (SH-36, SH-37, SH-38, wt/shadows) | Shadows not updating properly and many lamp shadows very blocky (low resolution) (owner 2026-11-27, exe 5b29ccaa, Seyda Neen, Arrille's Tradehouse interior). Diagnosed 2026-11-29: not updating = BG-70..73; blocky = BG-75 (lamps), BG-76 (sun). | `docs/reviews/shadow-audit-2026-11-29-verify.html` | ROADMAP 1.36, owner-bugs #15
- BG-70 | fixed under v2 (SH-44 PASS 2026-11-30); v1 path has the same fix, re-check SH-36 only if v1 stays: second cause found 2026-11-30, a face drawn at load before Bevy's GPU preprocessing compiled was empty yet confirmed (both lamp paths now check it); dd3a98d7 alone did not fix it | owner check FAILED 2026-11-29 (SH-36 `level-shadow-lab-lantern`, wt/shadows exe 3022cf7f: a standing lantern cast no shadow until carried; Tab A/B no difference; owner options sg.shadows medium; owner: the original bug showed in rooms with many objects, Seyda Neen Census office; diagnosis queued after F8) | A moved lamp keeps its old shadow: `lamp_moved` votes over non-batched statics only, its own meshes vote "still" (`lamp_cache.rs:1314-1328`); a failed vote updates the position without recapture (`:1134-1144`). Real path: physics carry of a carryable light (only `HeldTorch` gets `CarriedLight`). | audit 2026-11-29 | -
- BG-71 | fix built, awaiting owner (SH-36, `level-shadow-lab-lantern`, wt/shadows d3415b26) | A carried/moving lamp settles too early: its settle reference is the first non-batched static (`lamp_cache.rs:298-303`, `:733`), which can be its own mesh; it re-admits after 1 s at fade 0 (shadow vanishes, fades back). | audit 2026-11-29 | -
- BG-72 | fix built, awaiting owner (SH-37, `shadow-door-balmora-guild-night`, wt/shadows a5be26c8) | Cached lamp captures miss streamed scene geometry: cell commits rewrite GPU batch ranges but the lamp cache only watches batch `InheritedVisibility` (`lamp_cache.rs:1172-1182`); the cell messages (`sf_scene_bevy/src/shadows.rs`) go to the disabled F6 crate; the groundcover casting ring is never invalidated. Stale until a tier change or re-admission. | audit 2026-11-29 | -
- BG-73 | fix built, awaiting owner (SH-37, `shadow-door-balmora-guild-night`, wt/shadows a5be26c8) | No door-fade hold for lamp atlas captures: `shadow_captures_at_black` is registered only on the dead F6 path (`mw_environment_bevy/src/render.rs:241-246`); interiors fill their lamp shadows in view. | audit 2026-11-29 | -
- BG-74 | diagnosed (owner decision kept) | Not a bug as such: the owner rejected the short unshadowed reach on 2026-11-05 (ledger shadows: towns darkened), so full reach stays; the leak is mitigated by giving the lamps near the viewer a shadow (F4). Lamps waiting for (or without) a shadow slot light at full reach through walls: `range_scale` = `unshadowed_range_scale` = 4.0 (`mw_assets/src/lights.rs:129-130`), so "reach follows shadow state" does nothing. | audit 2026-11-29 | -
- BG-75 | fix built, awaiting owner (SH-38, `level-shadow-lab-cage`, wt/shadows 9de86f8f) | Lamp shadows blocky: atlas capacity holds ~5-6 lamps at 512 px (a batch is a static on all six faces), failed upgrades are silent, tiers follow eye distance only (512 <= 10 m, 256 <= 24 m, 128 to the 45 m fade), up to 48 lamps (preset's 8 ignored, `shadow_budget.rs:603`), 4-tap radius-1 PCF. | audit 2026-11-29 | -
- BG-76 | owner check FAILED 2026-11-29 (SH-39: λ 0.92 looks worse than the old split, especially far; revert queued, wt/shadows b33f75a9; default reverted wt/shadows d5c54e48) | Sun shadows blocky near the camera: 3 cascades of 2048² over 205 m on High = 2.15 / 6.4 / 23.6 cm texels at 60° FOV (~3x3 internal DLSS pixels per texel at 5 m). 4096² was +1.4 ms (ledger shadows 2026-10-19). | audit 2026-11-29 | -
- BG-77 | owner check FAILED 2026-11-29 (SH-40: the old temporal kernel looks much better, the stable kernel grain is very noticeable; revert default; default reverted wt/shadows 5ee5fea3, code behind `shadow.filter.stable`) (was: SH-40 `level-shadow-lab-kernel`, SH-41 `level-shadow-lab-cage-kernel`, wt/shadows 3022cf7f) | Shadow penumbrae boil under DLSS: `auto` picks the Temporal filter, every kernel (sun PCSS, far path, lamp PCF) re-seeds IGN with `frame_count`; the PCSS 4-tap blocker early-out adds its own noise. | `shadow_sampling.wesl:152-160`, `:425-427`; `shadows.wesl:127-130` | -
- BG-78 | fix built, awaiting owner (SH-42 `level-shadow-lab-movers`, wt/shadows 185ce318) | Mid-distance animated sun shadows step: the cascade hold starts at cascade 1 (15.6 m), redrawn every 4th frame. | `sf_sky/src/cascade_hold.rs` defaults | SH-26
- BG-119 | built 2026-11-30, SH-52 awaiting owner (bake `mw.lamp.emitters`: 41 of the 42 lamp models without the node light from their glowing mesh or particle flame, only that part out of the lamp's own shadow; `light.attach.emitter`, off = old); owner decision 2026-11-30: the light goes at the lamp's glowing geometry (not the hook). Also (owner SH-48): the lamp's parts outside its glowing geometry (holder, bracket) must cast its shadow; today the whole fixture is left out (texel arm) or clipped (old arm) | A lamp model with no `AttachLight` lights from its root (`mw_assets::lights::attach_lights`, as OpenMW `lightutil.cpp` 388d36cd): 42 of 138 lamp models, 13 hanging below it, so their light sits at the hook or ceiling above the lamp (street light 0.70 m, `light_com_lamp_01/02` up to 2.0 m, sconces, 6th House candles); without `shadow.lamp.fixture_out` the lamp body shadows its own light (a dark patch under every street light). Fix to weigh: light at the emissive geometry | app test `lamp_models_attach_census` | -
- BG-80 | open | Suspect for the RO-20 hill swimming: each floating-origin recentre (256 m cell) moves light space by a distance that is not a multiple of the cascade texel size, so static shadows re-alias once per recentre (found by shadow-fix F1, 2026-11-29; untraced). | ledger shadows 2026-11-12 RO-20 | RO-20
- BG-82 | open | Contact shadows may still boil under DLSS: Bevy's contact-shadow march seeds its noise with `frame_count` (vendored `bevy_pbr` `pbr_functions.wesl` ~361-365); found in F6 (shadow-fix), not fixed there. | shadow-fix F6 report 2026-11-29 | -
- BG-4 | fix built, awaiting owner (SH-38 question 4, wt/shadows 9de86f8f: screen-size tiers, preset lamp count) | Night, Balmora: lamp shadows on some buildings appear only within ~10 m and fade in (owner 2026-11-16; likely the 8-map High budget, not verified). | visual-checks/shadows.md SH-27 | SH-27
- BG-5 | stale? | Point-light (lamp) shadows (owner 2026-11-15: shadow code changed since, re-check). | visual-checks/shadows.md SH-13 | SH-13, H2
- BG-6 | stale? | Contact-shadow bands at object edges (re-check). | visual-checks/shadows.md SH-14 | SH-14
- BG-7 | stale? | Very short shadow flickers in Balmora (2026-11-11; re-check). | visual-checks/rendering.md RO-19 | RO-19
- BG-8 | stale? | Exterior fps halves after leaving the Census office, not the GI (2026-11-02; re-check). | visual-checks/shadows.md SH-22 | SH-22
- BG-9 | open | Many shadowed lights indoors: rejected. | visual-checks/shadows.md SH-9 | SH-9
- BG-10 | open | Point-light shadows, torch-bearers: rejected (2026-11-01 audit: player and torch lights on layer 0, lamps on the worldspace layer). | visual-checks/lights.md LT-3; `research/shadows/2026-11-01-audit.md` | LT-3
- BG-11 | diagnosed | Equal-importance lamps can swap shadows: ties broken by query order (`shadow_budget.rs:383` breaks ties by "holds a slot", not entity, against `lamp_cache.rs:800`) (logged 2026-11-23, feature-toggles). | - | ROADMAP 1.12
- BG-12 | fix parked | Choppy character shadows: fix in `superfargoth/vendor/parked/` (edits vendored Bevy, full rebuild), apply when no lane builds. | visual-checks/shadows.md SH-20; hard-problems "Not for the strong agent" | SH-20

## Sky, lighting, DLSS, AO

- BG-13 | open | Rug-edge black bands under RT. | visual-checks/rendering.md DL-4 | DL-4
- BG-14 | open | Far-field L1/L2/L3 F5 tint: rejected, all green to the horizon, L2/L3 never selected (2026-10-30). | visual-checks/rendering.md FF-2; hard-problems second tier | FF-2
- BG-15 | open | F7 wireframe drawn away from the model (2026-10-30). | visual-checks/rendering.md RO-13 | RO-13
- BG-115 | fixed `b11fa1ac` (awaiting the profiling+dlss build and the new perf baseline) | DLSS Super Resolution renders below its quality mode: our facade's `render_resolution()` returns NGX's minimum dynamic size, not the optimal one (`vendor/dlss_wgpu/src/super_resolution.rs:210`); Bevy sets `MainPassResolutionOverride` from it (`bevy_anti_alias` 0.20.1 `dlss/prepare.rs:111`) while the feature is created for the optimal size (`:72`). Upstream fix: dlss_wgpu 6.0.1 (found 2026-11-30, UP-5). DLSS perf numbers so far may be at the lower size. | `.ralph/upstream/dlss_wgpu-6.0.0-to-6.0.1.diff`; vendor/README.md dlss_wgpu row | -
- BG-83 | open | `mw_actors::held::DayCycle` claims to come from `Morrowind.ini` `[Weather]` (`Sunrise Time`, `Sunset Time` + `Sunset Duration`), but nothing reads it: the only caller passes `DayCycle::default()` (`mw_actors_bevy/src/held.rs` 210), so a modded INI day length never moves torch (or, from AI27d, lamp) hours (found 2026-11-29, AI27-REV). | ai-freetime.md section 1 | -

## Weather: clouds, fog, wind, precipitation

- BG-16 | open | No fog at distance on the Ghostfence, a sail and ground foliage; the rest is fogged (owner 2026-11-26, exe 1c699df9). | scenes `ghostfence-far`, Seyda Neen; `%TEMP%/bw-owner-2026-11-26-1955`, `-2011` | ROADMAP 1.31
- BG-17 | open | Weather fog vanishes at night (2026-10-30). | visual-checks/weather-sky.md FG-8 | FG-8
- BG-18 | open | World very dark under a passing cloud shadow and in rain (owner 2026-11-24; exposure or overcast fill). | visual-checks/weather-sky.md WE-17 | WE-17
- BG-19 | open | Local storm from outside: shimmer on everything behind fog and clouds, storm not over water (fix 1 failed 2026-11-06; owner 2026-11-12). | visual-checks/weather-sky.md WE-10 | WE-10
- BG-20 | open | Rain turns grainy while the camera moves (2026-10-30). | visual-checks/weather-sky.md WE-6 | WE-6
- BG-21 | open | Rain curtain stops in front of distant water (2026-10-30). | visual-checks/weather-sky.md WE-7 | WE-7
- BG-22 | open | No visible god rays at sunrise in fog (2026-11-02). | visual-checks/weather-sky.md FG-10 | FG-10
- BG-23 | open | Not sure foliage moves in the wind; it should (owner 2026-11-27). Check first whether wind animation exists (groundcover, trees). | - | owner-bugs #16

## Water

- BG-24 | open | Surf failed: no surf at Seyda Neen, foam painted and wrong scale, no wet sand (2026-11-17). | visual-checks/terrain-water.md WA-9 | WA-9
- BG-25 | open | Generated rivers rejected as a whole: hard cut, z-fighting, constant width, floating, no groove, no flow (owner 2026-11-26 evening). Fix = the parked rivers refactor (ROADMAP Phase 4 World generation). | visual-checks/terrain-water.md WA-13; `docs/reviews/owner-sitting-2026-11-26-evening.md` | WA-13

- BG-81 | fix built 2026-11-29 (`sf_water_bevy` lib.rs registers it; guard test `every_shader_is_registered`), owner WA-19 | Water caustics shader never loads: `ERROR bevy_asset::server: Path not found: sf_water_bevy\shaders/water_caustics.wesl` at every launch (seen in level-cloud-lab, 2026-11-29); `caustics.rs:438` calls `load_embedded_asset!` but no `embedded_asset!` registers that file (grep). | owner launch log bw-owner-2026-11-29-180641/last.log:272 | -
## Swimming

Buoyancy loop (`wt/buoyancy`), spec `swimming.md`.

- BG-26 | open | No diving: can't swim down (owner 2026-11-27). | ROADMAP 3.6; `mw_environment_bevy/src/swim.rs` | owner-bugs #4
- BG-27 | open | No swimming animation plays (owner 2026-11-26 evening, WA-16). | visual-checks/terrain-water.md WA-16 | owner-bugs #5
- BG-86 | open | Swimming at the surface floats the body too high: the waterline sits at the belly button, swimmers usually ride with it around the shoulders (owner 2026-11-29, level-water, WA-22/23 sitting). Likely the swim surface depth (`sf_water` swim.rs `Medium` surface vs body height) or the swim root offset. | visual-checks/terrain-water.md WA-23 | -
- BG-87 | open | The waterline (camera at the surface, the line between above and below water) looks "a bit wonky" (owner 2026-11-29, WA-24 + WA-19): a gap can open between the underwater volume fog and the actual water line, and the line itself is a hard white line (water hitting the lens?), not a soft blurry waterline; owner: a nitpick, later. | visual-checks/terrain-water.md WA-24, WA-11 | -
- BG-88 | open | No climbing out of the water onto ledges: in the flooded Vivec Underworks the player swims and climbs out at the walkway, but cannot climb up onto higher ledges from the water (owner 2026-11-29, WA-21). | visual-checks/terrain-water.md WA-21; swimming.md SW-10 mantles | -
- BG-89 | open | An NPC in the Vivec Foreign Quarter Underworks walks onto the canal water and gets stuck there (the navmesh does exclude the water; owner 2026-11-29, WA-21). NPCs do not swim; owner of the fix: NPC AI / swimming, cause not diagnosed. | visual-checks/terrain-water.md WA-21 | -
- BG-91 | open | Underwater light shafts are too grainy (noise visible in the beams; owner 2026-11-29, wa-shafts High, WA-20: "super nice, very pretty, but a bit too grainy"). | visual-checks/terrain-water.md WA-20; water-shafts.md | -
- BG-92 | open | Caustics on the sea bed move very fast (owner 2026-11-29, wa-shafts; owner guess: the high-frequency wavelets drive them). | visual-checks/terrain-water.md WA-19, WA-20; water-caustics.md | -
- BG-93 | open | Under water the sky shows no clouds: in a storm the sun suddenly appears through the surface (owner 2026-11-29, wa-shafts). Likely the underwater view of the sky / key light ignores cloud cover (parked U6d atmosphere skip, U3-T key light). | visual-checks/terrain-water.md WA-20 | -
- BG-109 | open | Swimming characters settle onto the water surface in many small bumps instead of one smooth motion: the float height snaps in steps, where games usually smooth it (owner 2026-11-29). | owner report | -

## Physics, ragdolls, cloth

The physics fix pass (ROADMAP 3.3, session `physics-pass`, `specs/physics-fix-plan.md`) is on BG-28 to BG-31.

- BG-28 | open (the physics pass ended without a fix; no commit names BG-28) | The player walks through NPCs (owner 2026-11-26, exe 1c699df9, Seyda Neen hour 12; again 2026-12-01 in `level-sparring`). Code: `sf_action_bevy` `block_actors` separates `ActionBody` bodies only; walkers are `sf_controller_bevy::Mover`s, not in the world casts. | `%TEMP%/bw-owner-2026-11-26-2011/last.log` | ROADMAP 2.1d
- BG-29 | fixing (physics-pass) | Props jump on room entry (diagnosed 2026-11-28: fix plan slice 12, S1-b). | physics-fix-plan.md | ROADMAP 3.3
- BG-30 | fixing (physics-pass) | Held object vs the player capsule (PH-H). | physics-fix-plan.md | ROADMAP 3.3
- BG-31 | fixing (physics-pass) | Holes in the world still seen (owner 2026-11-29), incl. the walkable hole in the Census Office floor (again 2026-10-30). | visual-checks/physics.md PH-12, PH-11 | PH-12, ROADMAP 3.3
- BG-32 | open | Player and NPCs drop onto the ground when a cell loads (2026-10-30). | visual-checks/physics.md PH-13 | PH-13
- BG-33 | open | Fix plan leftovers (2026-10-26): drag slow-down only on the free camera (`carry_feedback`); arrival spot over a hole loops with a warning; fade `gate_max` 1.5 s may show the frozen body; overlap deeper than step_up (0.45 m) not recovered; doorless link ends ignore `PlayerMode.paused`. | physics-fix-plan.md "Status" | -
- BG-34 | open | Per-worldspace physics worlds may never be freed (`sf_physics world.rs:979`). | ROADMAP 1.1 | -
- BG-35 | open | Delirium: crouch-landing slide; player/dummy takeover hold (logged 2026-11-19). | ROADMAP 3.2b | -
- BG-98 | open | A seated NPC's capsule is pinned on the seat frame (AI14d) but the seat's collider is no contact exception for it (none exists for the player either): in the game a chair's collision may push a seated NPC off its seat. Headless tests have no colliders (2026-11-29, npc-ai loop). | ai-slots.md "As built" AI14d, `mw_walkers_bevy/src/slot_use.rs` `pin` | -

## Locomotion, action, controller

- BG-123 | open | Player slides forward during sword attacks (owner 2026-12-01, `level-sparring`, CB-1r Q2; leads: C4w step-in window, no `ik.feet` curves on swings, B5 never built) | visual-checks/combat.md CB-1r | -
- BG-124 | open | Sword hits often not registered both ways: the partner's blade passes through the player with no hit, and player swings miss (owner 2026-12-01, `level-sparring`, CB-1r Q3; leads: AN33 hit windows vs sweep ticks, retimed rates, hurt capsules) | visual-checks/combat.md CB-1r | -
- BG-37 | open | Arms extend sideways whenever the character brushes past a wall; should only brace when glued to a wall for long or before an impact (owner 2026-11-27). | ROADMAP 3.1 (AL-11) | owner-bugs #3
- BG-121 | diagnosed | Two moveset moves on one animation slot silently share one move's windows: `sf_combat::compile` pushes each move's slot windows under the slot key, the last wins (combat loop 2026-12-01, C27b: the light roll chained at the medium roll's cancel). Worked around with one slot per roll variant; the compiler should reject a shared slot. | `superfargoth/crates/sf_combat/src/sheet.rs` ~787-795; ledger combat-feel 2026-12-01 C27b |
- BG-38 | open | Player run looks sideways: runs on a diagonal to its travel (owner 2026-11-15); many generated takes don't go straight either (owner 2026-11-26). | visual-checks/player-ui.md PL-9 | PL-9

## Animation

- BG-39 | open | Clip browser mirror preview (X): the mirrored pose is twisted, limbs wrong (owner 2026-11-26 evening). AN46d mirror maths or the retarget of a mirrored take. | visual-checks/anim.md ANIM-6c | ANIM-6c
- BG-40 | open | The player sits on a bench but fails on the stool and on a chair pushed in at a table (owner 2026-11-26 evening). | visual-checks/anim.md ANIM-11 | ANIM-11

## Interaction, smart objects

- BG-41 | waits for a slice | Snuff is never offered: E is "Take" on carryable candles and lanterns (Arrille's Tradehouse), so IN-19 is untestable. Owner 2026-11-29: fixed by a new contextual-actions slice (verb filtering, second verb, hold list, gamepad), not a patch; research `superfargoth/docs/research/interaction-prompts-2026-11-29.md`. | visual-checks/interaction.md IN-19 | owner-bugs #7
- BG-42 | fix built, awaiting owner (IN-38) | `Delete` broke nothing on the dock crates: `CONT` classed by `contain_*` prefixes that are model names, not ids (no container listed), and the dock crates (chargen's) refused as named by `CharGenClassNPC`'s `->disable`. Now by model stem, `->Disable`-only mentions ignored | visual-checks/interaction.md IN-38, ledger/interaction.md BG42 | owner-bugs #8
- BG-97 | open | An owned book is taken with a tap: its prompt is "Read" (verb `read`, default action Take until a reader exists), and the hold-to-commit rule (`commit_rules`, take `IfOwned`) is per verb, so the theft is not held as other owned items are (IN47c2). Fix with the reader, or `read` IfOwned while it takes. | `mw_interaction_bevy/src/input.rs` `commit_rules` | IN47c2
- BG-43 | open | Quick actions on objects (take, interact, ...) need a proper design (owner 2026-11-27). | interaction lane prompt/verbs | owner-bugs #6
- BG-99 | diagnosed | A swing door opened by an NPC (no `ActionBody`) swings to the default side: `door_default` takes the user's position only from an `ActionBody`, else the doorway (`sf_interaction_bevy/src/door.rs:259`). Harmless for Morrowind (all one-way); a `both_ways` pack door would swing into NPCs. Found by AI14-REV 2026-11-29. | `superfargoth/docs/specs/ai-slots.md` section 5 | -
- BG-100 | diagnosed | A swing door opened by an NPC on its way to a chair (AI14f, found 2026-11-29) never closes behind it: the walker already holds its chair claim and the claim table allows one hold per user (`Refusal::UserBusy`, `sf_interaction/src/claims.rs` check_claim), so it opens without the doorway claim, and close-behind arms only on that claim's release (`sf_interaction_bevy/src/door.rs` plan). | `mw_walkers_bevy/src/door_pass.rs` module docs "Claim"; ai-slots.md As built AI14f | -
- BG-85 | diagnosed | Balmora's street lamps cannot be relit, so AI27f gives Balmora no lamp round (found 2026-11-29): its 37 `light_de_streetlight_01_223` are glow lights (no `FIRE` flag) and only fire lights get a light def (`mw_interaction/src/light.rs` "Which lights", IN19c). A street-lamp def needs a rule in interaction. Seyda Neen's lanterns are fire lights. | `bevyrrowind/data/ai/lamp_rounds.ron` | AI27f
- BG-44 | open | The navmesh bake skips `ACTI` obstacles (`mw_bake/src/nav.rs:138`), left from the ACTI fix (2.1c). | - | ROADMAP 2.1c
- BG-102 | open | A snuffed candle or lantern keeps its flame particles: the light goes out but the flame/glow emitters stay (owner 2026-11-29, IN-47 in Arrille's Tradehouse, exe merge 70d5d447). | visual-checks/interaction.md IN-19 Q2 | IN-19
- BG-103 | open | The same verb shows on both E and Q at once: "Lean" (Arrille's Tradehouse) and "Sit" (The Eight Plates) (owner 2026-11-29, IN-47, AI-20; primary and secondary not deduplicated). | IN-47 | -
- BG-104 | open | The hold-E action list repeats one word on every row instead of naming each action (owner 2026-11-29, IN-47). | IN-47 | -
- BG-105 | open | The hold-E action list has no pointer selection: moving the mouse or the gamepad stick does not pick a row, only the list keys do (owner 2026-11-29, IN-47; the industry radial/list pattern selects by cursor direction). | IN-47 | -
- BG-106 | open | The player cannot sit on The Eight Plates' benches and stools: the prompt offers Sit but nothing happens (owner 2026-11-29, AI-20, exe merge 70d5d447). | AI-20 | -
- BG-107 | open | AI-20 is unreachable in the game: with the console open, clicking an NPC (or anything) selects nothing, no outline, no console line, so `ai.use seat` has no target; the check's reachability proof was headless only (owner 2026-11-29). | visual-checks/ai.md AI-20 | AI-20

## UI, screens, CSS theme

- BG-125 | open | Test scenes are unusable (owner 2026-12-01, `level-sparring`): a big overlay at the top repeats global dev info (snow, ash, terrain textures, clouds) in every scene, and the scene keys collide with game bindings (J = journal and ANIM-13's move key). Overhaul: research + spec of a test-scene panel kit | visual-checks/combat.md CB-1r | -
- BG-45 | fixing (ui-pass): equip/take off built, awaiting owner (UI-2); drop, read, eat, weight limit open (ui-adapter.md Parity audit) | Inventory not finished ("absolutely terrible"): many actions missing (drop items on the ground, etc.) (owner 2026-11-27). | ROADMAP 2.2 (`sf_rpg_ui`) | owner-bugs #9
- BG-46 | cursor: fix built, awaiting owner (UI-1); gamepad on every screen: open (UI parity audit) | Message boxes show no mouse cursor (cause: `menu_open` saw the Menu layer only, a lone Modal box kept the grab); everything must be gamepad compatible (owner 2026-11-27). | ROADMAP 2.1b, 2.2 | owner-bugs #10
- BG-90 | open | No screen feedback for damage or drowning (no hurt or asphyxia overlay) while the breath runs out (owner 2026-11-29, WA-21; "for later"). | visual-checks/terrain-water.md WA-21 | -
- BG-94 | open | Test-level keys collide with game bindings: `I` sways the lantern in the shadow lab and also opens the inventory (owner 2026-11-29, SH-38); `rock_lab.rs:462` and `texture_lab.rs:281` bind `I` too. Lab keys must avoid the game's bindings (test-levels.md). | visual-checks/shadows.md SH-38 | -
- BG-110 | fixed (SH-44 PASS 2026-11-30: B carries the lantern) | Shadow lab lantern corner: `B` no longer carried the lantern (owner 2026-11-30, SH-44 run). Cause: `move_lantern` picked the `CarriedLight` root of smallest local z; the F8 candle is a carryable light under an item pivot, root at local 0, so B carried the candle out of view. Now world z (dd3a98d7). | test `the_lantern_keys_move_the_lantern_corner_light_only` | -
- BG-111 | open | Scene A/B line says `(compiling shaders)` the whole run (owner 2026-11-30, SH-44, both arms), while the render world's own watcher logged `0 compiling` and no new pipeline after 18:04:25 (last.log bw-owner-2026-11-30-010309). So the flag (`PendingDraws::gpu().pipelines`, `scene_ab.rs:205`, filled by `sf_diag_bevy` `count_pending`) disagrees with `PipelineCache::waiting_pipelines`; not diagnosed. Owner 2026-11-30 re-run (after dd3a98d7): the label now clears after a short while. | owner screenshots ShareX bevyrrowind_e2BREDviUq.jpg, _9G4Tse6WkQ.jpg | -
- BG-112 | fixed (SH-45 PASS 2026-11-30; the `unconfirmed=` running total remains, cosmetic) | Shadow lab lantern corner never exercises the static lamp layer: its boxes have no `LampShadowMobility::Static`, no batch, no `NoCpuCulling`, so v2 counts every caster dynamic (live log 2026-11-30: static fill 0%, live 44%) and SH-44 checks only the live path. Also `local shadows: unconfirmed=` is a running total, not per frame (`sf_sky/src/local_shadows/mod.rs:311`). | dev run 2026-11-30 | -
- BG-113 | fixed 2026-11-30 (`mw_viewers_bevy::view` marks every placed model but doors `Static`, NIF-animated nodes `Movable`; test `viewer_marks_placed_models_static_but_doors`) | The single-cell viewer (`--single-cell`, `mw_viewers_bevy::view`; scenes `census`, `census-rt`) marks no world statics for the lamp shadows: under `shadow.lamp.v2` every wall is a dynamic caster, the Live Atlas overflows and lamps lose their shadows (dev log 2026-11-30: static fill 0 %, live 100 %, no_tile=18). The streamed game path is fine (`exterior::lamp_shadow_mobility`). Needs the same marks before v2 becomes the default, or the viewer retired. | dev run 2026-11-30 (SH-46) | -
- BG-95 | open | `--quality high` does not give High: the options menu saves each category (`sg.shadows medium`, ...) at SetBy::User, which outranks the levels a preset driver writes (SetBy::Preset), so owner checks "on High" ran shadows/water/post on the saved Medium (2026-11-29: SH-38, SH-40, SH-41 lamp shadows missing). Fix: `--quality` (and scene presets) write the categories at CommandLine, or owner_launch passes them; workaround `--set sg.<category>=high` for each. | sf_tunables SetBy (lib order), graphics_page.rs:181-186 | -
- BG-96 | fix built, re-check (likely the second SH-44 cause: load-time faces drawn before GPU preprocessing compiled) | Likely the SH-44 cause: lamp faces drawn at load were confirmed without casters whose meshes were not uploaded yet. | On the Medium shadows level the shadow-lab street light casts no lamp shadow at all (Medium allows 16 lamp shadows); on High its bar shadows show (owner 2026-11-29, SH-41, worktree exe acda27be). Same family as BG-70 (a standing lamp gets no shadow until moved). | visual-checks/shadows.md SH-41 | -
- BG-122 | open | The options screen's Gameplay page (combat difficulty and assists, C28c `sf_combat_bevy::settings`) has no Fluent strings: `set-page-gameplay`, `set-combat-difficulty` (+ `-story` / `-normal` / `-hard`, `-desc`), `set-combat-assist-{slow-windups,wide-parry,early-buffer}`, `set-combat-hud-{enemy-bars,poise}` (C30a; + `-desc`) read as their ids made readable. The game's strings live in `mw_controls_bevy/l10n/en/bevyrrowind.ftl` (interaction lane; the combat loop may not edit it). | combat-difficulty.md "As built (C28c)" | -

## RPG, dialogue, quests

- BG-47 | fix built, awaiting owner (UI-1) | A hovered dialogue keyword stays highlighted after the mouse moves away (owner 2026-11-27). | ROADMAP 2.4 | owner-bugs #11
- BG-48 | fix built, awaiting owner (UI-1) | Some keywords have different colours but can't be clicked (cause: names the speaker has nothing on were drawn greyed, `LinkState::Unavailable`; now plain text as OpenMW) (owner 2026-11-27). | ROADMAP 2.4 | owner-bugs #12
- BG-49 | fix built, awaiting owner (UI-1; headless) | The NPC or the player can walk away during a dialogue and the window stays open (owner 2026-11-27). | ROADMAP 2.4 | owner-bugs #13
- BG-50 | open | Flaky test `mw_rpg_bevy` `training_raises_the_skill` (`service_list_screen.rs:728`, (21,21) vs (20,21)): failed once, passed on rerun (2026-11-24, groundcover session); again once on 2026-12-01 (dialogue loop DQ-15a, wt/dialogue, same values), passed on rerun. | `.sessions/groundcover.md` | -
- BG-122 | diagnosed | Dialogue filter `Alarmed` reads 0 for everyone except a guard crime sent to arrest the player (dialogue loop DQ-15d, 2026-12-01): an NPC alarmed by a crime it witnessed (OpenMW sets it in commitCrime and on a guard's pursuit) is not known to dialogue until crime or AI exposes its alarm state. | dialogue-crime-hooks.md "Arrest hand-off"; `mw_rpg_bevy/src/dialogue.rs` `View::function` | -

## Audio

- BG-51 | open | Third-person listener sits in the character's head, not the camera (2026-10-30). | visual-checks/audio.md AU-6 | AU-6
- BG-121 | diagnosed | Script `Say` and `StreamMusic` reach audio as `ScriptSay` / `ScriptMusic` messages (DQ-14, dialogue loop 2026-12-01) but nothing plays them: no consumer maps a `sound/` voice path to a cue on the speaker (with OpenMW's `.mp3` fallback), and `sf_audio`'s `MusicPlayer` has no "play this track now" request. Subtitles show (toast). | `mw_rpg_bevy/src/dialogue/script_audio.rs`; scripting-adapter.md "Function status" | -

## Textures (cook, residency, normal maps)


## Coordinates, streaming, world

- BG-52 | open | Door travel held 10 s at black: the reveal gate waits on pending pipelines (455 into Karlirah's house, 12 into Arrille's, 17 Census office) (owner 2026-11-26). Fix belongs to 1.5b W4b3/W5/W6 + a startup shader compile step and an on-disk pipeline cache. | `%TEMP%/bw-owner-2026-11-26-2011`, `-2003` | ROADMAP 1.30
- BG-53 | open | Streaming Upload budget multiply-charges a multi-frame stage (latent, not live; `sf_world_bevy/src/stream.rs:814`); fix when any stage first spans frames. | `superfargoth/docs/DECISIONS.md:1725` | ROADMAP 1.19
- BG-54 | open | Flaky test `sf_world_bevy` `tests::reload_resident_respawns_cells_from_the_loaded_overlay` (`tests.rs:398`): order- or timing-dependent under the full parallel run (2 of 3 on 2026-11-15, CI 45799749773, 1c699df9); also `park_tests::the_street_parks_while_inside_and_comes_back_whole` once (2026-11-24). 2026-11-30 (crates loop UP-2, wt/crates): failed 3 of 3 full lib runs (passed in the UP-1 run an hour before), also with `--test-threads=1` (so an earlier test, not parallelism), passes alone; `Discards` stays 0 after the reload. UP-3 run: `park_tests::flipping_live_indoors_and_a_late_spawn_unpark` failed once instead (serde-reflection bump, not in sf_world_bevy's tree), the reload test again on the re-run. | - | ROADMAP 1.21, 1.12

## World generation

- BG-56 | open | The 10x generated world takes ~4 min from launch to first frame, every launch (owner 2026-11-27). Time each `world:` load step headless, cache the slow ones. | - | owner-bugs #2
- BG-57 | open | Generated world (x10hs-b2w-e2): many mushrooms float: trunk fungi placed as ground flora. | visual-checks/worldgen.md WG-E2 | owner-bugs #17
- BG-58 | open | Generated world: no groundcover or grass (not wired on `world:` arms). | groundcover lane | owner-bugs #18
- BG-59 | open | Generated world rocks very sparse; measure density and its causes first. | visual-checks/worldgen.md WG-E3 | owner-bugs #19
- BG-60 | open | Some generated-world trees have no foliage (owner: likely the assets). | visual-checks/worldgen.md WG-E2 | owner-bugs #20
- BG-61 | open | `worldgen-roads` never reads the stamps (routes on generated ground under kept towns); `worldgen-water` carves under stamps (`scrib-worldgen/crates/water/src/run.rs:249-261`; water fixed by WG-W1b, roads need a row); tool recipes are game data in the tool repo; 4 m road meets a ~2 m lane at the S-2c join. | ROADMAP World generation | -
- BG-62 | stale? | Scatter v1 bugs (2026-11-26): runs at every world load, no rocks under 14 m, water excluded by sea level only. Scatter v1 was deleted 2026-11-27 (E2i, `dead/scatter-v1`): re-check on scatter v2. | WG-E2j, WG-E3, WG-E2g | -
- BG-63 | open | Interior water levels are not in the WaterWorld (render-only pools, `mw_environment_bevy/src/water.rs:150-157`, `:278`), so the swimmer scaffold (`mw_walkers_bevy/src/walkers.rs:444`) can't go; not queued until the owner picks it. | - | -
- BG-64 | open | Eroded scarps: near faces get a jagged sawtooth (owner 2026-11-22). | visual-checks/worldgen.md LF-2b | LF-2b
- BG-65 | open | Sharp terrain stack: LOD-change bug (owner 2026-11-22). | visual-checks/worldgen.md WG-SHARP | WG-SHARP

## Diagnostics, perf, gates
- BG-126 | partly fixed (2abf6405, wt/hardcode-fix) | Combat tunables declared but not wired (audit 2026-12-01). Fixed: every sf_combat/mw_combat def in `CATALOG` and registered by the combat plugin, `CombatTuning` read from the store by the plugin (not the lab), `mw.combat.poise.*` copies replaced by base-mod records over `combat.poise.*`. Left: framework structs still built from `Default` (FeelTuning, AssistTuning, TargetTuning/TrailTuning, TokenTuning, ReactTuning, PickTuning, TelegraphFloors, UseTuning); `EnemyBarStyle` -> `ui.theme`; difficulty table, sword moveset, AnimSet poses, settings rows via the VFS; `KNOCKDOWN_IMPULSE`, `TRAVERSAL_BLEND_*`, unit-less feel names, feel.rs:36 doc, lab data to `sparring.ron`, census C rows (`.sessions/hardcode-fix.md`) | `sf_combat_bevy/src/settings.rs:56`, `bar_nodes.rs:75`, `sf_combat/src/difficulty.rs:45` | -
- BG-127 | fix built (2abf6405, wt/hardcode-fix) | Dialogue hardcoding (audit 2026-12-01): memory tunables bound, `mw.persuasion.show_odds`, row words/templates + quick-reply labels in Fluent, packs read through the VFS (mod file wins), single SAY_CHOICE, derived lab skills. Not changed: the showcase checks/chat packs still load game-wide (they gate on their lab NPCs) | `mw_rpg_bevy/src/dialogue/words.rs`, `mw_rpg/src/checks.rs` | -
- BG-108 | open | The dev console does not pause the game while open (owner 2026-11-29: it should, like OpenMW's). | AI-20 session | -

- BG-66 | open | Performance took a massive hit (owner 2026-11-27, "to be confirmed"). Confirm with one `perf suite` run against the last ledger numbers, then an optimization pass (ROADMAP 1.22, 1.25). Evidence 2026-11-30 (texstream_ab base arm, streaming off, quiet, 80bd545a+): `balmora_walk` 13.77 ms median, main busy 11.9 ms (PostUpdate 6.5), render busy 9.9, GPU 94 %; `run` 15.30 ms; last ledger `balmora_walk_night` 9.9 ms (2026-11-22). | `docs/ledger/perf.md`, `benchmarks/runs/texstream_ab` | owner-bugs #1

## Bake

- BG-67 | open | A bake whose nav tiles are all cache hits still spends 390 s in the nav step (humanoid: 110885 tiles, 1 built) (2026-11-26, exe 1c699df9). | `bake.log` / `bake2.log` (meta-7) | ROADMAP 1.34
- BG-84 | open | `mw_exterior_bevy` `real_install_eight_plates_has_slots_npc_bodies_can_play` (AI14c) fails on the current shared bake cache: "body male: 0 loadable seat clips" (48 loaded at bc767ea7 earlier on 2026-11-29), so the AI14h tavern-seat check has no playable seats until the cache is rebaked or the seat clip sets come back; a rebake by another session is the likely cause (found 2026-11-29 by the npc-ai loop at AI27d3, which touches no clips or bake). | `mw_exterior_bevy/src/npc_slots_reach_tests.rs` 112-128; ledger ai.md AI14c line | -
- BG-114 | diagnosed | `mw_bake` `anim_sources_real_install::mantle_clip_retargets_onto_the_humanoid_skeletons` fails on the owner's machine (90 library clips vs 243 expected; crates loop UP-1, 2026-11-30): `mw_bake::sources::default_dir()` (`<repo>/../animation packs`) is missing for both checkouts, so only the 30 bundled Quaternius slots bake; the test assumes every manifest slot's library is present. Not Bevy-related. | `mw_bake/tests/it/anim_sources_real_install.rs:166`, `mw_bake/src/sources.rs:29` | -


## Net, co-op

- BG-101 | diagnosed | The net join handshake compares the mod profile fingerprint (net.md "Join handshake"), but that fingerprint keys on-disk mod files by (path, size, mtime) (`sf_mods/src/load.rs:130-170`): two machines with byte-identical mods would differ and be refused. Join needs a content hash of record files (and VFS inputs), not stat keys. Spec-only, net not built (IN48-REV 2026-11-29). | `superfargoth/docs/specs/net.md:99-102` | -
