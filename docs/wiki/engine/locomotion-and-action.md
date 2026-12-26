# Locomotion, action, camera

## What it does
Every character (player, NPC) moves by a kinematic capsule mover on a 60 Hz fixed tick. One chooser picks what a
character does next from one `Command` per tick and data move rules. The drawn body is the interpolation of the last
two ticks (`ControllerSystems::Interpolate`, the same `TickPose` mechanism for player and NPCs, `sf_controller::frame`);
the camera follows the drawn body at frame rate and never feeds gameplay.

## How it works
- **Tick**: `TICK_HZ = 60` (`superfargoth/crates/sf_action/src/ids.rs:6`); Bevy `Time<Fixed>`, `physics_in_fixed_timestep`
  pattern (`sf_action_bevy/src/lib.rs:1-30`). Order per frame: `PreUpdate` input (`bevy_enhanced_input`), `Gather`
  (device edges into `InputSampler`), `FixedUpdate` `Sample` then `Command` (AI, scripts, net write theirs) then
  `Step` then `Move`, then `Interpolate` (blend by `overstep_fraction`, plus the render-correction spring), then cameras.
- **Chooser**: `sf_action/src/step.rs` (`step`: pure, one per character per tick; Sekiro-style two-stage buffer (opt-in early buffer: `CharacterParams.accept_early_ticks`, from the player's option or `combat.assist.early_buffer.enabled` latches a press made that many ticks before `accept` opens, the early-buffer assist, C28b2),
  jump buffer and coyote time in ticks, forced landings by impact band; `BodyMemory::fall_height` (`state.rs`, m, not saved) sums each airborne tick's descent, reset on leaving the ground or swimming, and holds the whole fall on the landing tick (game fall damage reads it: `mw_rpg_bevy::fall`); a move whose open `Accept` latches a press it also `Cancel`s into restarts itself, so mashed rolls chain; `ActionOutput::buffering` says what the move latches). Tap/hold buttons (`command.rs` `TapHold`, threshold tunable `move.input.tap_hold_s` 0.30 s) fire the tap on release from neutral but on press while the current move buffers it (dodge during a roll or an attack recovery). Rules: `rule.rs` (`MoveRule` RON compiled
  to a priority-ordered `RuleSet`; `Owner` at `:64`: `Sim`, `Warp`, `Clip`), `BASE_RULES`, `TRAVERSAL_RULES`
  (mantle waist/high, vault), holds (guard), look limits, grip (`grip.rs`) and brace (`brace.rs`; a hand reaching to a used object comes first: `mw_player_bevy/src/use_gesture.rs`). State is plain
  serde with integer clocks and no singleton player (`state.rs`), so it is net-ready.
  A warped traversal moves without collision: one stopped halfway (a blow, a knockdown) is put at the nearest clear
  place between its two ends (`sf_controller/src/clear.rs`, called in `sf_action_bevy` `move_bodies`), and a body
  falling with an edge under a part of it slides off (`sf_controller/src/mover.rs` `slide_off`; live switch `move.edge_slide.enabled`). Any body, the player too.
  The walk button (`PlayerAction::Walk`, `sf_action_bevy/src/input.rs`; Caps Lock in `mw_controls_bevy`) caps the sampled stick just under
  `run_threshold`, so keys walk as a light analog stick does; sprint and sneak keep their gait.
  The resting intent (stick at rest, or a move that does not steer) has zero velocity and keeps the stance's gait:
  `Gait::Sneak` in `Mode::Sneak` (crouch is held by its button, not by speed: the graph's `sneaking` and `sneak_idle`
  follow it), `Walk` in every other mode (`step.rs` `rest`, ROADMAP 2.1f).
  A rule with `Entry.variant` names starts only while the host's `ActionVariant` is one of them (one cast move per way a spell leaves the hand).
  A steering move with `MoveRule.move_scale` below 1 (C32: drinking; casting, `mw_rpg_bevy/src/cast/readied.rs`; later aiming) walks at most (sprint or a
  run stick walk, sneak stays sneak), velocity × the scale (`step.rs` `slowed`); `MoveRule.layer: Upper` asks the host
  to play its clips in the masked upper slot (the action layer never reads it).
- **Moving bases** (IN11a): on ground with a body, `Locomotion::ride_base` (`mover.rs:406`, first in `begin`) moves
  the feet with the base (rotation about its instantaneous centre from `GroundHit` point velocity and yaw rate) and
  turns yaw with it; `moved` excludes it, so an idle rider plays standing. Leaving keeps the base's horizontal
  velocity in `inherited` (`:322`, runtime only), cleared on landing; a jump adds the base's vertical speed (`launch`). A medium's
  drift is `Locomotion::current` (`:336`, m/s world, runtime only, written by the host every tick; FL-5b): `begin` adds its
  horizontal part x dt to the displacement in every mode before the wall sweep, so banks stop it and the intent stays
  relative to the water (nothing writes it until FL-5c's swim system).
  Stage 0 `KinematicMover::carry` (IN11c1, `mover.rs:507`) sweeps the ride (`carry_slide` :717: blocks only on
  closing relative velocity, ignores the base) and applies pushes from `GroundProbe::contacts` (`probe.rs:137`, Jolt
  `CharacterVirtual` style; default none: the physics probe implements it in IN11c2a).
- **Mover**: `sf_controller/src/mover.rs:48` (`MoverParams`), `:214` (`MoverMode`), `:281` (`Locomotion`);
  `KinematicMover::step_batch` springs velocity and facing toward the intent (Holden spring, closed form), blends
  last update's root motion, collide-and-slides statics, steps up/down, predicts the `Trajectory`. All probes go
  through one batched `GroundProbe` call per stage (`probe.rs`). ORCA avoidance runs first (`avoid.rs`).
- **Bevy glue**: `sf_controller_bevy/src/lib.rs:1-40` (`Drive`, `Step`, then `Feed` in `AnimSystems::Probe`: velocity,
  moved delta, turn rate into each `Animator`). `ControllerSettings` `:259` (`moving_speed`, `run_speed`,
  `foot_probes`).
- **Arrivals** (door, trip, load, first spawn): `mw_player_bevy/src/lib.rs` `await_ground` holds the body until the collision is in, then puts it on
  the ground. Nothing below at all: the nearest ground in sight within 32 m (`near_ground`), else once back to where the player last stood
  (`ArrivalSpot`), else any ground near (BG-33). Falls into an interior's void come back through the same path (`guard_fall`), falls
  below the kill height too (`return_fallen`; seen by the engine, `sf_physics_bevy/src/fallen.rs` `report_fallen`).
  All of them run before the fade's cut (`add_ground_guards`), and the body stays held while a travel is still queued
  (`FadeTransition::travel_ahead`). Collision still loading is waited for up to 30 s before it counts as no ground.
- **Player feel**: `bevyrrowind/crates/mw_player_bevy/src/feel.rs:15-33` (accel half-life 0.07 s, brake 0.05 s,
  turn 720/1080/480/540 deg/s walk/run/sprint/sneak, gravity 18). `avatar.rs:213-289` feeds the graph (parameters,
  drive, foot probes) from the **drawn** root; velocity is a finite difference of the drawn root (`:230-252`,
  half-life 0.025 s).
- **Camera**: `sf_camera` is Bevy-free math (orbit rig, sphere-cast arm collision, lock-on scoring and soft aim,
  first-person look limits, comfort shake, view-model projection; `lib.rs:1-30`). `sf_camera_bevy/src/lib.rs:1-30`:
  `Look` before the fixed loop (look goes into the sampler as `Command.view`, the move stick resolves against its
  yaw), `Rig` in `PostUpdate` before transform propagation. Move look limits: `follow_move_look` `:361`,
  `update_look` `:378`.
- **First-person eye**: a fixed eye (`eye_height` 1.62 m, `eye_forward` 0.12 m, pitch +-85 deg;
  `sf_camera_bevy/src/lib.rs:118-131`, used at `:502-518`). It is not yet the head joint and ignores actor height.
- **Zoom and view switch** (`sf_camera_bevy/src/lib.rs` `zoom_button`, `zoom_by`): the wheel zooms the third-person arm; a pad's `CameraZoomHold`
  let go within `camera.zoom.tap_s` switches the view, held longer `CameraZoomStick` (the look stick's vertical axis, read before the look and
  not taken from it) zooms at `camera.zoom.stick_rate` while the look holds still, locked on too. `CameraToggleView` (Tab) switches on press.
- **Who one talks to** (`CameraTalk` beside `PlayerCamera`; maths `sf_camera/src/talk.rs`, `camera.talk.*`): third person eases before the other's
  eyes, the player's back out of the line of sight, walls hold it closer or send it into the player's own eyes; somebody who cannot turn (`CameraTalk::facing`: seated, at work) is shown from
  at most `camera.talk.face_deg` beside their face; first person turns the look. The game's
  part: `mw_rpg_bevy/src/dialogue/talk_camera.rs`.
- **A page before the eyes** (`CameraFrame` beside `PlayerCamera`; maths `sf_camera/src/frame.rs`): the camera eases straight in front of a flat
  rectangle, over the rig, which goes on underneath; look, zoom and view input wait. Within `near` of it `CameraPose::view` says first person
  (the own head is not drawn); `CameraPose::framed` (0..1) is for the host's arms projection. Removing the component eases back.
- **First-person eye rig (written 2026-12-17, never compiled or run; `camera.fp.rig` off = the fixed eye above and the old facing)**:
  the maths in `sf_camera/src/eye.rs` (eye on the head joint, steadied, pushed off walls) and `feel.rs` (landing dip, roll, push,
  footfall pulse, wider view, arms lag), the shell in `sf_camera_bevy/src/lib.rs` `update_rig`, the player host in
  `mw_player_bevy/src/fp_eye.rs` and `fp_feel.rs`. Steps per frame: `RunFixedMainLoop` Gather: `combat.rs` `face_view` sets
  `Command::turn_with_view` in first person; `FixedUpdate`: `camera_tune::tune_bodies` writes `move.view.*` before anyone commands (a fighter then sets its own turn limit for the tick), `sf_action` `step.rs`
  `view_facing` (after `lock_facing`) turns the body to the view, then `fp_feel::landings` reads the fall; `Update`: `camera_tune::tune`
  (only when the store changed or a camera came),
  `near_plane`, and `CameraSystems::Fov` in `sf_camera_bevy`; `PostUpdate`: `lag_arms` (after `AnimSystems::Evaluate`, before `Apply`), `fp_eye::anchor` and
  `fp_feel::foot_plants` (after `Apply`), then `CameraSystems::Rig` `update_rig` (layers added to the eye, then the wall probe,
  roll into the rotation). Spec `superfargoth/docs/specs/first-person-eye.md`; look level `level-first-person` (FP-4).
- **First-person eye of its own** (`camera.fp.own_eye`, on in the game; spec `superfargoth/docs/specs/first-person-steady-eye.md`): `EyeRig::own` stands
  straight above the drawn root at the upright body's head height; only sneaking, landings, the ground and a move with an `eye_follow` (climb, seat: over to the head)
  move it. These eyes do not draw their own body. With it `face_view` sets `Command::straight`: `SpringParams::straight` springs the velocity as a vector, the turn
  rates are for the facing alone, so a reversal stays on its line. Third person and NPCs never set it. How much steps and landings move the view and the hands is the player's
  slider `camera.fp.motion` (`FeelParams::own_eye`): 0 nothing, 0.5 the hands and a little of the view, 1 a full step.
- **Projectiles** (C8a): core `sf_combat/src/projectile.rs` (one swept segment a tick, one end per launch token; a world hit tells
  its surface and whether that can move, the record's `impact` says what is left of it there: vanish, break, drop, stick, bounce: `sf_combat/src/stuck.rs` `Flung`, the item then starts with that velocity and spin in its `physics` blob, `sf_shots_bevy/src/stick.rs`; only surfaces with a name, so test levels so far), shell
  `sf_combat_bevy/src/projectile.rs` (`SfProjectilePlugin<G>`, after `CombatSystems::Step`: `Launch`, `Targets`, `Delivery`). The game's
  target spells fly on it (`mw_rpg_bevy/src/cast/bolts.rs`: launch, walkers as targets, landing, cleared on travel and load),
  behind `magic.bolt.enabled` (off). Bursts: a launch with `burst_m` that strikes names everyone in reach and sight in `ProjectileEnded::reached`
  (`sf_combat/src/area.rs`, `combat.delivery.area.*`); `bolts.rs` lands each entry within its own radius, the caster's own too (`magic.bolt.burst_hits_caster`). Drawn by `cast/bolt_look.rs` (the effect's bolt model or a glowing ball, a light) on `sf_shots_bevy/src/look.rs`, which places, turns and removes every flight's look: a new kind of flight calls its `Drawing` in the set `NewLooks`. Seen in scene `level-spell-range`. A new launcher takes its token from `ProjectileTokens`.
- **Projectiles that stay in bodies** (`sf_shots_bevy/src/body.rs`, `combat.ranged.stick.bodies.enabled`, off; in the game a share is got back from the dead, kept aside in the overlay blob `mw.lodged` until then: `mw_rpg_bevy/src/shot_body.rs`): `impact: (body: (depth_m: ...))` on the record. The host writes the launch's token on
  `Shot::token`; an unguarded `HitLanded` with it on the struck body becomes `ShotTaken` (`CombatSystems::Taken`). The host answers before `CombatSystems::Lodge` with
  `LodgeProjectile { taken, thing, fit, joints, turn }` (`sf_combat_bevy/src/lodge.rs`): joints are all of `SkeletonBinding::joints` in order, `flesh` = in the outfit's skin. The
  thing becomes a child of the joint `sf_combat/src/lodge.rs` picks, with `Lodged`; over `combat.delivery.projectile.max_lodged[_per_body]` the oldest are despawned. Whoever keeps books
  observes `Remove<Lodged>` (also sent when the body goes: put what should outlive it elsewhere before that).
- **Draw and shots** (C8b; the player's bow, see "Shooting" below): a sheet move with `draw` lasts while its button is
  held and, let go late enough, exits into its `loose` move (`MoveRule.hold`, `ExitOn::Released`, `Entry.by_exit`; a button lost with the
  controls or a load, `InputSampler::lose`, is no release and drops it; `sf_combat/src/sheet.rs`
  `DrawSpec`); a `source: Shot` row sends `ShotReleased`, the host launches, `LandShot` lands `sf_combat::Shot` (`sf_combat/src/shot.rs`,
  `step.rs` `land`). A shot's worth is fixed as it leaves (`ShotPower`:
  damage, poise, skill, trait bits; the rules read `Contact.shot`, never what the shooter holds later). Shared moves: a sheet's `include`
  (`SheetDef::resolve`; the game reads every sheet through `mw_player_bevy::PlayerFiles::sheet`). The bow
  (`bevyrrowind/base/combat/movesets/bow.ron`) plays `shoot.bow.draw|hold|loose`, cut at `Max Attack` (`mw_graphs` `attack_part`) and timed from the
  clips' keys (`mw_combat::windows::cook_shot`). An upper-body clip stays on its last frame until its move ends (`SlotRequest.hold_end`),
  so the one-frame hold keeps the bow bent. A draw's `commit` lets a click shoot at `min` (`ActionState.let_go`), its `reload` refuses
  its classes after the shot (`FightState.reloads`, read by `gate`): the crossbow (`crossbow.ron`).
- **Fighters that shoot** (C8e): `sf_combat_bevy/src/npc_shot.rs` draws, holds, aims and
  lets go for `npc.rs`; `sf_combat/src/lead.rs` solves the lead with the projectiles' own integrator. A move's clock stands at the last
  tick's start as commands are written: `npc_shot::played` is how far it got.
  In the game (`mw.combat.ranged.npc.enabled`, off): `mw_player_bevy/src/fighter_arms.rs` gives an NPC the sheet of the weapon it holds and keeps
  its `Quiver`, `mw_rpg_bevy/src/shot.rs` writes the `Launcher`; tables `base/combat/tactics/bow.ron`, `crossbow.ron`,
  `thrown.ron`. People of the world: weapon and quiver come once from the record's own roll, the one its body is dressed from
  (`mw_actors/src/held.rs` `npc_loadout`, `npc_stacks`; `RecordWeapon`). For somebody placed the quiver is the count of its store
  (`shot.rs` `sync_quivers`; `shoot` takes the piece there): saved, searched, not filled again by a body spawned anew. `AiCombatReach` brings them to the band's far edge, where a
  walker is promoted.
  `sf_combat_bevy/src/shot_line.rs` (part of the projectile plugin) says what is in the way (`ShotLine`: world, ally): no draw starts
  without a clear line, a blocked draw waits `lost_hold_s`, then shoots where it last saw its target, or dodges out if it is a friend.
  Out of arrows, or its target within 3 m for 1.5 s (`mw.combat.ranged.npc.melee_{m,s}`): `feel_crowd` and `arm_fighters` put the launcher
  away (`PutAway`) and equip the melee weapon of the roll through `EquippedHeld`; none: bare hands. Room and arrows: back again.
- **Combat at rest**: with nobody fighting, locked, shooting or struck only `gate` and `step` of `sf_combat_bevy` run; one condition per
  group (`sf_combat_bevy/src/rest.rs`). A new input of a resting system belongs in its group's condition.
- **Live combat numbers** (`sf_combat_bevy/src/tuning.rs`): in `PreUpdate`, after the bindings, the registered `combat.*` tunables reach
  `NpcTuning`, `CombatData::lean`, `FlinchFeel`, `ThudFeel`, `BlowSounds`, `LockConfig`, `CombatDifficulty` and `EnemyBarsTuning`, when the
  store changes and when one of these comes later than it (one replaced by `insert_resource` waits for the next change). A game registers the ones it obeys; a resource with none registered stays as
  the game set it. `CombatTuning` and the rules' numbers are the game's own (`mw_player_bevy/src/combat.rs` `read_tunables`).
- **Combat sits on top**: `sf_combat(_bevy)` runs `Gate`, then action `Step` and mover, then combat `Step`
  (`sf_combat_bevy/src/lib.rs:1-25`); the sweep tests the sheet's blade segment (socket space; the sword's runs along
  `Weapon Bone` -Z, BG-124) at 5 sub-steps or more a tick, one per blade radius of its ends' path (`sf_combat/src/shape.rs`
  `sweep_steps`, cap 64). Hurt volumes are per limb where the rig has a cooked ragdoll (character-shapes S1/S2/S5,
  2026-12-01): `sf_combat::HurtSet` (the ragdoll's capsules, `ShapeSet::from_ragdoll`) posed from the playing slot's
  baked joint tracks at the defender's clock (`sf_anim::JointTracks`, built at load; Loco: the drawn one-hand idle's
  first frame), behind an upright bounding capsule (broad phase, holds every limb, a low far one too); else the mover capsule x0.8 + head. With `combat.lean.enabled` (on) a
  moveset with a `lean:` bends blade and body toward a lower or higher target (`sf_combat/src/lean.rs`, `step.rs` `solve_lean`: the
  smallest bend whose blade goes its own radius deep into the target's limbs, where the target will be by then at its present
  speed (stopped where the two bodies touch; the striker's own lunge counted), solved until the first hit window opens, then held; no lock or soft aim: the nearest body within `seek` and `cone`, a
  foe before a bystander). With `combat.lean.view_pitch.enabled` a command that
  points its swing (`Command::swing_pitch`, written in first person only) bends it to the look's pitch instead, followed through the
  windows, never held; spec combat.md "Blows up and down". `level-sparring` has a target 0.75 m above and one below to try both on. The blade is
  refitted per held item and sheet (`WeaponShape::fit`, BG-136, BG-397). An NPC picks a move from as far as that blade lands on its
  target's limbs (`sf_combat/src/npc.rs` `blade_reach`, less `combat.npc.pick.reach_inset_m`; a tactics row's own `reach` wins). Up and down it goes as far as the blade does (`blade_heights`), at least `combat.npc.pick.height_reach_m`. A row that lands on no one logs one `combat whiff:` line
  (`CombatEvent::Whiff`); O (or the sparring kit's hit-shapes row) draws limbs, blade and the last swept blade
  (`sf_combat_bevy` gizmos, feature `debug`). Lock-on in `lock.rs`: every character with `Lockable` (the game's `npc_fighters.rs` gives it to each promoted fighter), one who fights before a bystander, the cone from the camera's distance (`combat.lock.view_back`); soft aim `sf_combat/src/aim.rs:61`, never a bystander; Morrowind sheets
  `bevyrrowind/base/combat/movesets/sword_1h.ron` (windows live on the slot: moves share a slot only with the
  same timing there, else the sheet is a load error, `sf_combat/src/sheet.rs` `merge_slots`, BG-121), player glue
  `mw_player_bevy/src/combat.rs`. Morrowind
  attack text keys cook into sheet windows in `mw_combat/src/windows.rs` (AN33; strike + one follow slot, cut by the
  `mw_graphs` reference forms `<G>@<s>.strike` / `.small|.medium|.large`, `source.rs` `attack_part`); the sword's
  attacks play only these (C4: game-clip slots in `sources.ron`), re-cooked at load from the baked clips' keys
  (`mw_player_bevy/src/combat.rs` `load_sheet`, `windows::cook_sheet`). **Step-in** (C4w): a `Step` Clip window (cooked `Min Attack`..`Hit`) closes the root along the facing toward the lock / soft-aim target, to `stop` short, at most `max` (`sf_action/src/step.rs` `step_in`); Morrowind's cook sets `stop` per swing kind where its blade already lands (slash 1.4, thrust 1.7, chop 1.1 m), and a blade that lands from nearer ends it there (`Sense::held_stop`: the measured `blade_reach` less `combat.step.reach_inset_m`, `sf_combat_bevy/src/lock.rs`, BG-455), and `max` 0.4 m, its speed cap (BG-123). **Live retune** (C-G): `combat::CombatTuning` (clip source retimed / raw, hit feel, cook params) re-cooks the sheet in play (`retune_sheet`); the `level-sparring` lab (`mw_exterior_bevy/src/level/sparring_lab.rs`) drives it with K / N and the live `mw.combat.clips.*` tunables. **Hit feel** (C29, `sf_combat/src/feel.rs`): a landed hit's hit-stop comes from the row's `stop`, else
  the hit feel table by the attacker's weight class (`Outcome.feel`, else the sheet's `defaults.feel`) and tier, x0.8
  guarded (what is heard: [audio.md](audio.md) "Blows"); `sf_combat_bevy/src/feel.rs` turns `HitLanded` into a `HitFeelCue`, the player camera's trauma, a
  first-person attacker's view kick (`sf_camera::ViewKick`) and gamepad rumble (presentation only). Its numbers are
  `CombatTuning::feel`, copied into the table each time they change (`mw_player_bevy/src/combat.rs` `follow_tuning`).
  **Flinch** (`combat.flinch.enabled`, on; BG-195): an unguarded hit poise holds against (`Tier::Additive`) forces no move; it puts a
  `Flinching` on whoever was struck (`sf_combat_bevy/src/flinch.rs`, numbers `sf_combat/src/flinch.rs`), weaker in an own swing.
  `mw_player_bevy/src/flinch.rs` writes its weights into the graph's `flinch.front|back|left|right`: offset poses over everything else,
  from the chest up. Which clip and which moment of it: the graph file, `Hit1@offset35` (the pose 35 % in, as the change from the
  first). The first-person arms take the weights from the body; the view tilts (`PlayerCamera::set_tilt`), not `Command.view` nor
  `CameraPose::aim`. A graph without those poses (creatures) kicks `HitReact`.
  **Without clips**: a weapon's path is a text file of timed points per slot (`sf_combat/src/socket_path.rs`
  `SocketTracks::from_ron`), and `StandardCombat` (`sf_combat_bevy/src/standard.rs`) is the engine's rules as a resource
  (`sf_sample/src/fight.rs` uses both).
  A tactics table's lint (`sf_combat/src/lint.rs` `telegraph`) names every move its sheet lacks, in a row or in its `chain`.
  **Damage packet** (C12, `sf_combat/src/packet.rs`): a hit row's `damage` ratios split its motion value across up to
  3 content `DamageType`s (else the sheet's `defaults.damage`); the rules answer `Outcome.damage` per type and
  `Outcome.buildup` per status (`StandardRules`: one flat absorb for every type, no buildup). `HitLanded.raw` is the blow before
  the defender's guard, armour and resistances, `absorbed` what the armour alone took off; the difficulty scales neither (for
  gear that wears: `bevyrrowind/crates/mw_rpg_bevy/src/wear.rs`). `StruckMaterial::place` is the part of the body a hit met, the same roll as its material.
  The game's rules (resource `mw_player_bevy::combat::ModernRules`) are two sets, `RuleSet` in `mw_combat/src/modern.rs`, picked live by the
  option "Combat rules" (`mw.combat.rules`): **Morrowind** (default, `mw_combat/src/classic.rs`, spec `combat-classic.md`): weapon range by
  the draw, condition, Strength, armour, block, bare hands from fatigue, knockdown, its own difficulty slider; **modern**: the weapon's most x
  the move's motion value, armour `0.8 x AR / (AR + 60)`, the engine's stamina and difficulty. In both the hit chance is a share
  of the damage (`ModernRules::chance`; what touches takes at least 1), and poise and push scale by the weapon. Sheets, records and what
  is in hand arrive each tick (`mw_player_bevy/src/defense.rs`); without a sheet a fighter has its flat `offense.attack`.
  **Poise** (C3a, `sf_combat/src/poise.rs`): with a pool (`Vitals.poise`), an unguarded hit flinches (`Additive`)
  until the pool empties, then breaks one tier up (or the fighter's `break_tier`; `Knockdown` on a big overflow), refills
  it and sets `poise_broken`; move `armor` windows scale poise damage; regen after a delay. No pool: the row's tier.
  **God mode**: `FightState::keeps_health` (copied from the sheet by `mw_player_bevy/src/vitals.rs` `refresh_vitals`): a hit lands, staggers
  and tells its damage, but takes no health and declares no death (`sf_combat/src/step.rs` `land`). Command: rpg-and-scripting.md.
  **Enemy bars** (C30a, `sf_combat_bevy/src/bars.rs`, combat-hud.md): `EnemyBarsPlugin` rebuilds `EnemyBars` each
  frame (PostUpdate, presentation only): target = the player's lock, else its swing's soft-aim target, else its last hit's
  defender (held `combat.hud.target.hold_s`, faded), with a damage trail; what a blow of the player took lights up at its tick (`Taken`, `combat.hud.taken.*`; not on a
  miss or a held guard) before the trail drains; boss = the nearest engaged `BossBar` fighter;
  optional poise meter. Settings `sf.combat_hud_enemy_bars` / `sf.combat_hud_poise`. Nodes (`bar_nodes.rs`): the target bar
  over the enemy through the player camera (both views), the boss bar bottom centre; look from `EnemyBarStyle`.
  **Difficulty** (C28, `sf_combat/src/difficulty.rs`, combat-difficulty.md): the combat step scales landed health damage by `damage_scale` (to / by a player only); a foe's swing runs up to its first hit row at the row's `startup_rate`, or slower against a player with `slow_windups` (`step.rs` `windup_rate`); the game's steps are its own `base/framework/combat/difficulty.ron` (`PlayerFiles::difficulty`, `combat::load_difficulty`); the options screen's Gameplay rows (`sf_combat_bevy/src/settings.rs`) set `CombatData.difficulty`, the player's `CombatAssists` and its early-buffer ticks the frame they change.
  **Knockdown** (C2c1, framework only): a reaction entry with `get_up` compiles to an `Owner::Physics` down move
  (`sf_combat/src/sheet.rs`): its start tick puts `ActionOutput::takeover` (the blow from `ActionState::push`, set by
  `sf_combat` with the forced move), it holds with i-frames and latches nothing until `Sense::handed_back` takes its
  `ExitOn::HandBack` exit into the get-up (i-frames to `roll_out`, Dodge from there). **Those i-frames protect a player only**
  (`combat.down.struck` on, `combat.down.struck_player` off; `sf_combat/src/down.rs` `Movesets::defence`, the one answer for blades,
  shots and areas): anyone else who lies loses health and can die of it, without a reaction or poise loss (`Defence::Lying`). While
  physics holds the body, `takeover.rs` `lay` tells combat its place and limbs (`Combatant::lying`); otherwise the clip poses it. The shell sets the hand-back through
  `sf_action_bevy::PhysicsHandBack`. In the game (C2c2, `mw_player_bevy/src/takeover.rs`) the sword's knockdown (and a
  death, which falls back to it) asks the walkers' takeover hook; it gets up on `mw_walkers_bevy::physics::HandedBack`, or,
  when nothing takes it (the player and the dummies: no walker mover), once Morrowind's `Knockdown` clip has played (a
  death only if refilled). Reaction free points accept and cancel their classes. **Backstep**: a sheet move with
  `still: true` (`Entry::still`) starts only with the stick in the deadzone, ranked above the roll: the sword's
  `backstep` (`pose:backstep`) on a neutral Shift tap. **Roll by load** (C27, `combat-load.md`): a sheet move's
  `load: [..]` (`Entry::load`) starts only in those `LoadClass`es (else `Refused::Load`); the combat gate classifies the
  content's `EquipLoad` ratio by `CombatLoadTiers` (`combat.load.*` 0.30 / 0.70 / 1.0) into `ActionLoad` -> `Sense::load`
  each tick (absent = Light). Sheets with no `load` roll as before. **A fighter's weapon** shows from its first target to its demotion
  (`bring_out`, `mw_player_bevy/src/npc_fighters.rs`). **NPC fighters** (C17a, `mw_player_bevy/src/npc_fighters.rs`): a
  world `NPC_` walker within `mw.combat.npc.promote_radius_m` of a drawn weapon becomes an action character on its own
  entity (`Mover` -> `ActionBody` + `walkers::ActionDriven`, its sheet's health, not hostile); its death sends
  `mw_walkers_bevy::physics::Kill` (dead clip, limp ragdoll), the body blocks nobody any more (`sf_physics_bevy/src/fallen.rs` `lie_down`); left alone `demote_s` it sheds the action components and
  the walkers rebuild it. One that follows or leads somebody walks on as a fighter until it has a fight (nav-and-ai.md, `AiWalks`).
  **Creature fighters** (C6f, `creature_fighters.rs`): a `CREA`/`LEVC` walker is promoted the same
  way on its rig's own sheet (template `combat/movesets/creature.ron` cut to its `Attack1-3`/`Hit1` clips, cooked from
  their keys, reach measured straight ahead from the strike joint's track, `MoveGeometry::measure`; the strike joint is the one that moves most in front of the body); a rig with no attacks is a
  reactions-only target; one whose sheet fails stays a walker.

- **The approach before a sit** (IN2c4): an offered seat whose enter warp would refuse (correction over half the
  clip's travel) starts `interact.sit.approach` (`sf_action/src/approach.rs`, `Owner::Approach`): the action layer
  walks the body to the enter clip's start pose (slot frame minus the clip's whole root travel), turns it in place,
  then `ExitOn::Arrived` chains into `interact.sit.enter`. Stick, Jump, 3 s or a target past 2.5 m end it with one
  `SeatRefused` (`ApproachCancelled | ApproachTimeout | ApproachTooFar`); numbers are rule data in `seat_rules.ron`.
  The seat shell reports it as `SeatStep::Approaching` (game log `seat: player walks to ..`, IN2c5). **The walk
  brakes like a path follower** (IN2c4b): `walk()` commands `ArrivalParams::speed` (`sf_controller/src/path.rs`,
  shared with `PathFollower`: `min(cruise, sqrt(2 a (dist - coast)))`), the coast predicted from the body's sensed
  planar speed; when the plan reads zero, `ApproachState::stopping` latches, the body faces the target yaw and the
  position command stays alive (no circling). The braking numbers are the body's mover's: `step_params`
  (`sf_action_bevy/src/lib.rs`) fills `CharacterParams::arrival` and `halflife_velocity` each tick from
  `ActionBody::params`. Real seats, real clips: every stance sits (`mw_exterior_bevy/src/sit_repro_tests.rs`, ignored).
- **Bodies block each other.** Action bodies among themselves: `sf_action_bevy` `block_actors`. Action bodies and `Mover`s (townspeople)
  block each other both ways through two lists `sf_physics_bevy/src/body_block.rs` fills each tick (`OtherBodies` for the first,
  `BlockingBodies` for the second): whoever walks into the other goes back, one that stands is never pushed (BG-28, BG-431). A mover
  of another worldspace says so with `BodySpace`.
- **Slot aliases and seats** (AN26c): a rule names fixed slots (`interact.sit.enter|loop|exit`, `SEAT_RULES`); a character's
  `ActionAliases` (`sf_action_bevy/src/lib.rs:136`, `sf_action::SlotAliases` in `sf_action/src/alias.rs`) maps a rule slot to the clip
  slot to time and warp with (`Aliased` source in `step_actions`); `ActionOutput::slot` stays the rule's. The seat binder
  (`sf_interaction_bevy/src/seat_clips.rs`: `SeatClipSets::from_names` indexes `<family>.b<cm>.{enter.<side>, loop, exit.<side>}`,
  nearest band, fallback family of the same kind only (`with_fallback`), side else front; the binder takes the family's nearest **whole** chain, else its nearest loop with what that band has (a missing
  enter or exit runs procedurally, `sf_action/src/pose.rs` `PoseBlendPath`, 2026-12-07), else the fallback family's whole
  chain (`resolve_chain`; a bake's cook refusals leave loop-only bands, BG-220); `bind_seat_clips` after the seat offer, before the step, latched while the slot
  plays) writes the three aliases from the seat's `SeatClips`. Game: `mw_exterior_bevy` `player_clips` loads the player's own slots
  plus every graph slot clip of a family the loaded defs name (`mw_player_bevy::pose_clips_to_load`: sit, lie, lean, one warning for unknown families; log `player clips: N of M slot clips baked`);
  `mw_player_bevy` `rules()` gives each seat clip a `SlotInfo` and root path under its own name, `add()` inserts `SeatClipSets`
  (fallback `seat.chair`), and the avatar (`avatar.rs` `traversal`) plays the clip the rule slot resolves to, restarting when the
  alias changes. NPCs: walkers are not action characters yet, so only the player sits.

**Shooting** (`combat.ranged.enabled`, off): `mw_rpg_bevy/src/shot.rs` turns the equipped ammunition into `ReadiedShot` (else
`withhold_shot` refuses the draw). The engine's `sf_shots_bevy/src/flight.rs` does the rest: `loose` turns `ShotReleased` into a launch (runs only on a tick with one; it asks
`ShotItems::shoot`, where `shot.rs` `shoot` takes the piece), `land` and `deliver` turn `ProjectileEnded` into `LandShot`, never for the dead (`sf_controller_bevy::Dead`); a walker it
struck (`sf_combat_bevy::projectile::StruckByShot`, NPC or creature) is promoted first, or the hit is dropped after `combat.ranged.promote_wait_s`; numbers in
`mw_combat/src/ranged.rs`, flight in `projectiles.ron`. The shot carries the skill it left with (`Shot::note`, handed back as
`HitLanded.note`, read by `mw_player_bevy/src/skill_use.rs`): what the shooter holds when it lands does not matter. `Command.aim` is filled by
`mw_player_bevy/src/shot_aim.rs` (lock point, else what the screen's middle covers). `mw_player_bevy/src/aiming.rs` `PlayerAim` decides each
frame whether the player draws or aims (Guard held, over a held lock) and sets `PlayerCamera::aim` (`sf_camera/src/aim.rs`, `camera.aim.*`:
over the shoulder, closer, first person narrower), `Command.aim_view` (the body faces the view, standing too) and the HUD's ring
(`sf_ui_screens` `HudReticle`). `sf_shots_bevy/src/hand.rs` draws the ammunition record's model along the flight (without one `ShotItems::stand_in`, a stick).
A class with `own_ammo` (`thrown.ron`) shoots the weapon in the main hand: `supply` in `shot.rs` picks that stack, only while it is the
`Wielded` one; `LeftHand` (`hand.rs`) hides its prop until the throw's move ends (the arms' copy follows); after the last piece
`arm` goes back to the default class. Seen in scene `level-archery`.
What the world stops (`combat.ranged.stick.enabled`, on, but nothing flies while `combat.ranged.enabled` is off): `sf_shots_bevy/src/stick.rs` `stop` asks the record's `impact` what is left (`sf_combat/src/stuck.rs`), `stick` (runs
only with a queue) waits for the front bound (`ShotItems::bounds`, else the model's), then puts one item placement there at the flight's angle, the piece as worn as it was, taken like any other; it lies
asleep until touched and is `physics.small`. Over `combat.ranged.stick.max` the first goes (`mw.shot` blob = its number), never one still spawning. A piece the
player would miss (`breakable.rs` `missed`, as for a broken container's spill) gets neither that number nor the reset stamp: nothing clears it.
What a shot thing is (what leaves and is spent, model, laid down, spawned, removed, missed, whose it is once a body took it, the number's blob) the game says through the trait `ShotItems`
(`sf_shots_bevy/src/items.rs`, resource `ItemsShot`; the game's: `mw_rpg_bevy/src/shot_items.rs`; the sample's, whose items are shapes without files or physics: `sf_sample/src/shots.rs`).
Three of its methods have defaults: `bounds` (how far the thing reaches; default: its body model's, from `PhysicsBodySource`), `stand_in` (what is drawn without a model; default: a stick; `StandIn::Thing` is a mesh
of the host's), `fallen` (where what drops or bounces off comes to rest; default: physics moves it there). `ShotSystems::Loose` and `Land` are the sets of launch and landing.
The arrow drawn in the air is handed over: `HeldLooks` (`sf_shots_bevy/src/look.rs`, for any kind of flight) keeps it where it was last drawn until the item is placed, puts it at
the item's pose, and drops it on the first tick with the item's `ItemPivot`, at the latest after `combat.ranged.stick.handoff_s` (2 s).

**Held weapon to moves and damage.** `mw_player_bevy/src/combat.rs` `arm` looks the held weapon's type up in
`base/combat/weapon_classes.ron` (sheet, draw and sheathe clips; today all types but bow, crossbow and thrown play the sword sheet) and waits for the
running move, draw or sheathe before it changes (`Wielded`). `defense.rs` `refresh_attack` gives the rules the record's
chop, slash and thrust numbers while `mw.combat.weapon_damage.enabled` is on (default; off: a flat 10). An NPC strikes with the weapon
it was given, else its record's own (`weapon_in_hand`, read off its drawn body), with its own Strength and skill; bare hands do the flat 10.
A creature's own attack deals a value inside its record's range for that attack, even over the range and picked per swing (`NaturalAttacks`, `Contact::luck`; the hit row's `kind` `attack1`..`attack3` in
`creature.ron` names the range) while `mw.combat.creature_damage.enabled` is on (default).
- **Keys to actions**: the player's keymap (`sf_ui::Keymap`) onto `PlayerAction` and `CameraAction`:
  `superfargoth/crates/sf_player_bevy/src/lib.rs` `spawn_player_controls`, `spawn_camera_controls` (axes, dead zone 0.2 on every
  stick; the game names a keymap action for each, or leaves it unbound), over `sf_ui_bevy::bind_action` (inputs, hold / toggle).
  `Rebind` spawns them anew when the keymap changes, with the game's own additions: `mw_player_bevy/src/lib.rs` `spawn_controls`,
  `sf_sample/src/controls.rs` `spawn`.
- **The player's body**: `sf_player_bevy/src/body.rs` `PlayerSpawn` (its components), `view_of` (its camera); `mw_player_bevy/src/lib.rs` `spawn_body`,
  `sf_sample/src/player.rs` `Entrance` add what is theirs.
- **Keys that use things**: `sf_player_bevy/src/interact.rs` (two keys, the list's context, `InteractLatch`); `interaction.md`.
- **Under a screen**: `sf_player_bevy/src/pause.rs` has a switch each for time (`Standstill`), the body's keys (`Hearing`), the held cursor
  (`CursorHold`) and the cursor in menus (`MenuCursor`); the game says when: `mw_exterior_bevy/src/pause_menu.rs` `pause_time`,
  `mw_player_bevy/src/lib.rs` `controls_active`, `grab_cursor`, `menu_cursor.rs`; `sf_sample/src/pause.rs`.
- **Look and lens settings**: `sf_camera/src/player.rs` (`camera.look.*`, `camera.fov_deg`) -> `mw_player_bevy/src/camera_tune.rs` `tune` ->
  `sf_camera_bevy` `LookInput` (scales on `LookDevice` bindings, up/down on the look action) and `ComfortSettings::fov_world`.
  `CameraSystems::Fov` is the one writer of a player camera's `Projection` fov: the setting, wider with speed (camera.md "Player view settings").

**Free run** (`parkour.md`, off: `move.freerun.enabled`): a Sim rule with a `drive` keeps its own speed (`sf_action/src/drive.rs`: `Glide` = slide, long jump,
roll, jump off a wall; `WallRun`). Its `Spent` exit or a class in its `breaks` ends it, never the stick or the clip. Records: `framework/rules/freerun.ron`. The shell
probes a wall only in the air and a ceiling only while the body is low, both only with the switch on (`sf_action_bevy/src/lib.rs` `sense_wall`, `sense_low_ceiling`); a slide
hands the mover a lower copy of its params. Straight sprinting builds up speed (`FreerunState::speed`), turns and hard landings cost it. Players only (`mw_player_bevy/src/freerun.rs`).
The body shows the slot's clip (`mw_player_bevy/src/avatar.rs` `driven_clip`): loops wrap, a move of one clip and a fixed `time` plays all of it in that time, a wall run
takes `<slot>.left` / `.right` by the side of the wall and keeps the record's `gap` from it. No baked clip: the graph's own states show. Scene: `level-parkour`.

## Mounts
Off in the game (`mounts.enabled`), on in the scene `level-ride`. Kinds: `superfargoth/base/framework/mounts/mounts.toml`; a record `mount/<kind>` offers the verb `ride`.
- `sf_mount_bevy/src/lib.rs:258` `climb_on`: an approved use links rider and mount; `:315` `steer`: the rider's command becomes `Reins`, the use key gets off;
  `:375` `step`: the mount's own `KinematicMover`; `:445` `carry`: the rider is `Carried` at the saddle.
- Rules without Bevy: gaits `sf_mount/src/reins.rs:58`, stopping before a drop `sf_mount/src/ground.rs:18` (looked at under its middle and both flanks).
- The game: a mount has no physics body, so the focus ray gets its circles (`mw_player_bevy/src/lib.rs:1450`) and its name from `FocusBodies::insert_loose`;
  who may not get on: `mw_interaction_bevy/src/ride.rs:52`; a level's mounts: `mw_exterior_bevy/src/level/ride.rs:53`.
- Limits: the rider stands in the saddle, townspeople walk through a mount, its place is not saved.

## Bevy features used
`FixedUpdate` and `Time<Fixed>`, `RunFixedMainLoop` sets, `bevy_enhanced_input`, `big_space` grids for `WorldPos`.
Own: mover, chooser, camera rig (Bevy has no character controller).

## Switches and counters
`ControllerSettings::foot_probes` (K), `--off walkers`/`ai`, `physics` (`mw_game_core/src/perf.rs:154-158`).
Headless tests: ticks identical at 30/60/144 fps (`sf_action_bevy/src/tests.rs`).

## Known limits
- Walk and run are separate states switched by a bool; braking is near-instant, there are no start/stop/pivot clips
  ([animation ledger](../../ledger/animation.md) 2026-11-12 audit).
- The capsule turns at 720-1080 deg/s and the free-movement blend follows the local move direction, so sharp turns
  swing the lanes (audit cause 4, unmeasured).
- No look-at, no offset root, no aim pitch layer.
- Moving bases: yaw only (no pitch/roll), vertical ride unswept, no crush handling, kinematic bodies push (IN11c2a), dynamic
  ones don't; a mid-air save drops inherited momentum.
- NPC walkers (ORCA) do not block the player; separation has no wall sweep ([combat ledger](../../ledger/combat-feel.md)).

## Specs
[locomotion.md](../../../superfargoth/docs/specs/locomotion.md), [action.md](../../../superfargoth/docs/specs/action.md),
[camera.md](../../../superfargoth/docs/specs/camera.md), [combat.md](../../../superfargoth/docs/specs/combat.md)
