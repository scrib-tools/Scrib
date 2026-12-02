# Delirium: what it can do, what we use, the gap (2026-12-02)

Owner question (2026-12-02): "We use a special fork of Delirium that has open-source weights, but the main repo is progressing and has
features. I don't think we're using it at the max of its abilities." This is the gap list. It extends
`docs/research/delirium-upstream-2026-12-01.md` (which found the partial ragdoll and the 0.7.0 -> 0.9.3 diff); read that for the
partial-ragdoll detail. One correction to it is in "Corrections" below.

## Method and sources (read in this run)

- Upstream: github.com/PVCPC/delirium-physics, cloned to `C:\mbtest\delirium-audit\up`, HEAD `23aea85bc761c11b6d3798725ef42364e31ffeb4`
  (0.9.3, 2026-11-22). `git log 41db26f..HEAD`: 17 commits, releases 0.7.1, 0.7.2, 0.8.0, 0.8.1, 0.9.0, 0.9.1, 0.9.2, 0.9.3.
  Default branch `main`; GitHub `pushed_at` 2026-11-23, no commit in the 10 days since.
- No-game fork: github.com/ronokopl/delirium-physics-no-game, cloned to `...\fork`, HEAD `7d291653a478a7730caa2648997ac5417813a2cc`
  (2026-11-19). Since our pin `cb8ccecd03d8427f43b798a8bcbf6c2fb9c5fa0e` it has two commits, both README/docs wording
  (`15ee2fc`, `7d29165`). It never took 0.7.1 or later (`git log` of the fork; `docs/no-game.md`: "a modified copy of Delirium Physics 0.7.0, commit 41db26f").
  GitHub: 5 stars, 2 forks, 0 issues, last push 2026-11-19.
- Our code: `bevyrrowind/crates/mw_delirium`, `mw_delirium_bevy`; the vendored engine `bevyrrowind/vendor/delirium` (= fork `cb8ccec` `crates/delirium`).
- Engine diff pin vs HEAD: `crates/delirium/src` after normalising CRLF and the `kv!(n)` slot numbers (see "Upgrade path"): `nm.rs` 10 changed
  lines (formatting, `step_group` gains `extra: &mut [Member]`), `collision.rs` 49, `ragdoll.rs` ~1040, `nmrs.rs` 22; every other engine file is a
  formatting or slot-number change. `delirium-sdk/src/lib.rs` +415 lines, `rig.rs` +52; `delirium-data` gains `playerbump.rs` and room/RDR2/GTA readers.
- Upstream policy, read: issue #44 (https://github.com/PVCPC/delirium-physics/issues/44), maintainer answer: "the SDK needs character.xrt and build.txt
  from the player's own GTA IV ... there's no documented way to write those files from scratch ... Any game using it also needs each player's own
  GTA IV data." README "Releases and source code": "A mod built with Delirium has the same requirement". So upstream will never ship a replacement for the
  game data; the no-game fork is the only source of open numbers, and it is frozen at 0.7.0.

## What changed upstream since 0.7.0 (`41db26f`), by release

Source: `CHANGELOG.md` at `23aea85`, and the diffs above.

| Release | Engine / SDK behaviour | Room / plugins only |
|---|---|---|
| 0.7.1 | Follow-up moves a ragdoll queues for itself (catch fall after a stagger, pedalling) were never sent outside the Playroom: now sent in SDK and plugins (the Playroom-only bug does not affect us: we call `Agent::step` directly) | Endless floor, shoulder camera, portals |
| 0.7.2 | none | crash fixes |
| 0.8.0 | "Engine synced to the latest exact GTA IV port (a contact point fix among others)"; `nm_world_set_walls` (solid static boxes), `nm_player_bump` (GTA IV's answer when a walker bumps someone: nothing / shove / flinch / knocked over), `nm_scene_save` / `nm_scene_replay` (save a shot character, replay without the game, flags a body starting off the ground, sinking, flying, spinning), `nm_set_carry_pushes`, `nm_set_get_up_needs_floor`, `nm_agent_collide_agents`, `nm_agent_get_joint_angle`, `nm_world_set_mesh` (replace a piece of level by id), `nm_init_marge`; fast part vs thin level wall fix; rig fixes for skeletons with fewer than four spine bones (`nm_rig_joints`, `nm_rig_check`); a keyframed body sits exactly on its animation; dead body wakes when another character comes within 1.5 m | Hero plays the bump answers |
| 0.8.1 | none for the engine (opens more GTAIV.exe packings) | |
| 0.9.0 - 0.9.3 | Engine: `Rules::Rdr2` solver mode (friction cone, warm-started limit/contact rows, `rage_drag`), `tether_rope`, `set_part_scales`, `set_vel`, contact `edge_law` (ghost-edge drop), `fit_capped` joint snap, `Obstacle.cap`, `step_group(.., extra)`; `Rig::own` removed (`ragdoll.rs` diff) | Quadruped brain on RDR2's body (horse, cow, zebra, llama, pig, sheep, pug), model bodies, level editor, damage settings, UI. `crates/rdr2-data` and `delirium-room/src/horse_body/*.xml|txt` (RDR2-derived bodies, one 42 023-line `physicstasks.xml`) |

Perf: the changelog has no engine-speed entry after 0.7.0 (the speed lines are the room's: 0.5.2 sky 3.5x, 0.9.3 model Homers 18 -> 65 FPS,
`CHANGELOG.md` lines 11, 344). Bevy: engine crate pins `bevy_math/transform/tasks/ecs =0.20.0` (`crates/delirium/Cargo.toml`), same as ours
(we widen to `0.20` in the vendored manifest, `bevyrrowind/vendor/delirium/Cargo.toml`); the room is on `bevy =0.20.0`. No Bevy version gap.

## Capability inventory (engine at our pin; HEAD differences marked)

From `docs/how-it-works.md`, `docs/modding.md` ("Hitting it", "Message reference") and the vendored source. 55 messages
(`msg.rs` core 30; `extras.rs` electrocute, hardConstraint, injury; `extras_fall.rs` teeter, stumble, staggerFall, smartFall,
balancerCollisionsReaction, injuredOnGround, learnedCrawl; `extras_held.rs` yanked, dragged, dangle, carried, buoyancy, animPose, armsWindmill,
spineTwist, wave, breathe, softKeyframe, splitBody, shootDodge, armHang, crushReaction).

| Area | What exists (module / message) | Pin | HEAD |
|---|---|---|---|
| Balance and stepping | `bodyBalance` (catch steps, stance, lean, `armsOutOnPushTimeout`), `configureBalance`, `stayUpright`, `leanInDirection/ToPosition/TowardsObject`, `nmdbm.rs` | yes | same |
| Hit response | `shot` behaviour + `shottask.rs` `ShotTask` (reach for wound, shock spin, spine pain, somersault, collapse wound leg, head look at attacker, lean, relax period by health), `bullet()` velocity, `nm::task_shot`, weapon/agility sets (`nm::weapon_set`, `balance_set`: WEAK sets by agility and health) | yes | same |
| Melee response | `meleetask.rs` (balance_start, flinch_start, flinch_control); the SDK's melee hit = `Ragdoll::push` at the point, then 70 % `task_flinch` set `MELEE` / 30 % `task_balance` (`delirium-sdk/src/lib.rs` `nm_agent_task_melee_hit`) | yes | same |
| Protective reflexes | `catchFall`, `braceForImpact` + `task_brace` (thrown object, car), `upperBodyFlinch`, `shootDodge`, `crushReaction`, `balancerCollisionsReaction`, `smartFall`, `highFall` + `task_high_fall`, `fallOverWall`, `rollDownStairs`, `task_jump_roll`, `bodyRollUp`, `bodyFoetal` | yes | same |
| Grab / hang / carry | `grab` + `grabhelper.rs`, `climbgrab.rs`, `armHang`, `dangle`, `carried`, `dragged`, `yanked`, tackle (SDK) | yes | same |
| Down and hurt | `bodyWrithe`, `pedalLegs`, `bodyRelax`, `injury`, `injuredOnGround`, `learnedCrawl`, `softKeyframe`, `breathe` | yes | same |
| Blended modes | `partial.rs` `Partial` (`Mode::Legs`, `Mode::Upper`; `keep_running`, `breaks`; events Knocked, Stumbled, Fell, Recovered, Resumed, Dropped); `Agent::keyframe/hold/follow/incoming`; `activePose`, `animPose`; FOLLOW mode (`step_follow`: Delirium as the brain only) | yes | same |
| Environment | `Collision` (`add`, `add_chunk` / `remove_chunk` streaming, `add_chunk_faces`, rays, `ground*`, holes), `Obstacle` moving boxes with velocity, spin, mass, inertia (`ragdoll.rs:420`), `others` (other characters' capsules), `step_group` (crowd), water `buoyancy`, stairs detection, `Walker` | yes | `edge_law` ghost-edge drop, `Obstacle.cap`, walls as `id < 0` obstacles (SDK), `set_part_scales`, `tether_rope`, `set_vel`, `Rules::Rdr2` |
| Tasks | `explosion.rs` (+ `NMExplosion` windmill/pedal/rollup set), `onfire.rs` (burning panic, spread), `electrocute`, `playerctl.rs` (stick + wander: the "drunk stick"), `bump.rs` (ped-bump damage and reaction), `jump.rs`, `jumproll.rs`, `nmsit.rs`, `nmpose.rs`, `nmscript.rs`, `learned.rs` | yes | + `delirium-data/playerbump.rs` (decision table, 0 `kv!` slots) |
| Body | `Build::scaled`, `nm_build_fit*`, presets Small..Brute, `sever` (`Ragdoll::sever`, a limb flies off), `set_strength` | yes | same, + `fit_capped` |
| Tools | none | no | `nm_scene_save/replay` regression capture |

## What we call today (`mw_delirium`, `mw_delirium_bevy`)

Read from `src/takeover.rs`, `sim.rs`, `tint.rs`, `body.rs`, `pose.rs`, `proxies.rs`, `mw_delirium_bevy/src/lib.rs`:

- Setup: `delirium_data::kv::unlock_own`, `nmrs::set(HOMER ..)`, `Build::scaled`, `Ragdoll::new`, `Agent::new`, `Collision::default()` + `add_floor` (8 m flat,
  `sim::FLOOR_HALF_M`), `Agent::step(build, world, dt, &[], &[])` (no obstacles, no other characters), `doll.impulse`.
- Messages sent: only `bodyBalance`, `catchFall`, `stopAllBehaviours`, `bodyRelax`, `setStiffness` (5 of 55). Plus `Partial::new(Mode::Legs)` with
  `start/step/hit/die` and the `Agent` fields `keyframe`, `hold`, `follow`, `incoming` (tint).
- Not called at all: any `task_*` (shot, flinch, melee, balance, brace, high fall, explosion, on fire), `ShotTask`, `TaskParams`, `shot`, `injury`, `stumble`,
  `staggerFall`, `teeter`, `grab`, `braceForImpact`, `windmill`, `pedalLegs`, `bodyWrithe`, `Obstacle`, `others`, `step_group`, `Mode::Upper`, FOLLOW mode,
  `bump`, `playerctl`, `learned`, `Walker`, `sever`, water.
- Our own layers on top: balancer-then-`catchFall` knockdown, dying window, roll-over before the get-up, hand-back blend (`Rules`, `takeover.rs:44-120`);
  stagger requests at 15 / 25 N s for Medium / Large hits only (`mw_player_bevy/src/hit_tint.rs`, ledger 2026-12-01 AN41a).
- Cost we measured (ledger `docs/ledger/physics.md`): a balancing body 0.44-0.53 ms/tick, build 5.75 ms (pooled), floor of 20 000 triangles 5.7 ms to
  build (8 m: 0.2 ms), takeover start 0.27 ms.

## Gap table

Effort: S under a day in one crate, M a few days across crates, L a lane. "GTA IV data" = needs numbers or clips from a GTA IV install, which we cannot use.
Everything marked "no" is runnable on the fork's stand-in numbers (`kv-own.txt`) and `taskparams-own.txt` or the engine's own fallbacks.

| # | Capability | Where (pin / HEAD) | Used? | What it gives the player | GTA IV data? | Effort, crate |
|---|---|---|---|---|---|---|
| 1 | **Physical weapon hits through Delirium's own hit pipeline** (CB-21): every blow = impulse at the struck part at the hit point, then `task_shot` (bullets / spells) or push + `task_flinch`/`task_balance` (melee, sets `MELEE`, `MELEE_BASEBALL`); stat sets `weapon_set(w, agility)` / `balance_set(agility, health)` | pin `nm.rs:2300-2375`, `shottask.rs`, `meleetask.rs`; HEAD same | no (we send `bodyBalance` + `applyImpulse` only, and only Medium/Large) | every sword, mace, arrow, bolt visibly shoves the target; wounded, weak or low-agility fighters react worse; the owner's "a blow pushes the character through Delirium" | no: `taskparams-own.txt` in the fork's `delirium-room/src` has `NMShot_Standing MELEE` and `MELEE_BASEBALL`; engine fallbacks cover the rest | M: `mw_delirium` (new `hit()` wrapper over the engine tasks), `mw_player_bevy/hit_tint.rs` (route every `HitLanded`), tunables for impulses and sets as data |
| 2 | **Real world collision instead of the 8 m flat floor**: `Collision::add` / `add_chunk` with the static triangles near the body (terrain, stairs, walls, rocks, props); `remove_chunk` as it moves | pin `collision.rs:245-340` (streaming chunks exist); HEAD adds `edge_law` | no (`add_floor` only) | knockdowns land on slopes and stairs instead of the invented plane; bodies stop at walls and fall over rails; `rollDownStairs`, `fallOverWall`, `task_fall_down` become reachable; removes the PH-12 / PH-13 class (floor hole, drop-on-load) from the Delirium side | no | M: a generic "static triangles within R of p" query in `sf_physics_bevy` (no Delirium types, framework side), `mw_delirium_bevy` converts and feeds; cost basis: 20 000 triangles = 5.7 ms (ledger AN40c), a 15 m disc of Morrowind terrain is a few thousand |
| 3 | **Hit-specific reaction behaviours** (the part of #1 that makes it read as a reaction, not a slide): reach for wound, shock spin, head-look at the attacker, lean, collapse of a wounded leg; `upperBodyFlinch`; explosion set (windmill, pedal, roll-up) | pin `shottask.rs`, `meleetask.rs`, `explosion.rs`; HEAD same | no | hits look like fights, not pushes; fire and shock spells throw people | no (stand-in sets exist for `NMExplosion`, `NMShot_Standing`) | M (shares work with #1): `mw_delirium` |
| 4 | **Partial ragdoll beyond the legs mode**: `Mode::Upper` (guard-up fighter, animation drives the top, Delirium the legs), `keep_running`/`breaks` per NPC, partial for the player (we refuse the player today), `Partial::hit` threshold (HARD_HIT = kv79 = 50 N s) as the knockdown rule | pin `partial.rs`; HEAD identical bar slot numbers | `Mode::Legs`, walkers and fighters only | fighters keep moving while hit; player stays in control while being hit (owner answer 2 of physics-tint.md still stands: waits for AN42) | no | S-M: `mw_delirium/tint.rs`, `mw_delirium_bevy/tint.rs` |
| 5 | **Injured, drunk, tired locomotion** (AN41b): `bodyBalance` + `leanInDirection` is the Playroom's "drunk" (`delirium-room/src/main.rs:3396`); `injury`, `stumble`, `staggerFall`, `teeter`, `armsWindmill`; one leg keyframed and one free for a limp (`a.keyframe` takes any part indices); lower `hold ub` for a sagging upper body | pin `extras*.rs`, `partial.rs`, `playerctl.rs` | no | drunk and wounded NPCs weave, stumble and catch themselves from physics, with no authored clip | no | M: `mw_walkers_bevy` triggers + `mw_delirium` presets as data. The learned drunk walk (`learned.rs` + `walk.net`) is not an option (see Corrections) |
| 6 | **Characters and props as contacts**: `others` (other characters' capsules) and `Obstacle` (moving box: velocity, spin, mass, inertia) in `Agent::step`; a swung weapon, a shield, a thrown crate or a boat as an obstacle pushes the ragdoll with Delirium's own contact solver; `step_group` for bodies in one world (they push each other) | pin `ragdoll.rs:420`, `nm.rs:1258-1300`; HEAD `step_group` gets `extra` | no (we pass `&[]`, `&[]`; loose objects reach it as impulses through per-part proxies, ledger 2026-11-05) | a knocked-down body no longer clips through the fighter next to it; a swung blade or a rolling barrel hits with its own mass | no | S-M: `mw_delirium_bevy` collects capsules and boxes; the grouped step costs more than the fan-out under 6 bodies (ledger AN38d/e) so keep fan-out |
| 7 | **Falls from height and ledge catches**: `highFall`, `task_high_fall`, `fallOverWall`, `jump_roll`, `grab` / `climbgrab` | pin `highfall.rs`, `nm.rs:2571`, `grabhelper.rs`, `climbgrab.rs` | no | falling NPCs and the player flail, protect their heads and land; ledge grabs on rails | no, but needs #2 (a flat floor hides a fall) | M: `mw_delirium` + `mw_walkers_bevy` (fall detection) |
| 8 | **Explosions, fire, shock, water**: `explosion.rs`, `onfire.rs` (burning panic, spreads to touching bodies), `electrocute`, `buoyancy` (floats face up once down in water) | pin same; water logic is in the SDK layer (`nm_agent_set_water`, `delirium-sdk/src/lib.rs:3352`), the message is engine | no | fireball, shock and area spells throw and burn bodies; drowned corpses float | no (stand-in `NMExplosion`, `NMOnFire` sets exist) | M: `mw_delirium` + spell effect hooks in the magic crates |
| 9 | **NPC shoves and bumps** (`playerbump.rs`: nothing / shove / hit response / fall and get up by speed, facing, weakness, friend) and `bump.rs` ped-vs-ped damage | HEAD `delirium-data/src/playerbump.rs` (333 lines, 0 `kv!` slots, so portable as it stands); pin `bump.rs` | no | crowds and guards shove, sprinting into someone knocks you or them down | no (decision table is code; response animations are GTA's, we map to ours) | S: new file in `mw_delirium`, GPL as is, cite file + commit; walker contact hook in `mw_walkers_bevy` |
| 10 | **Corpse drag, carry, hang**: `dragged`, `carried`, `yanked`, `dangle`, `tether` (pin) / `tether_rope` (HEAD) | pin `extras_held.rs`, `ragdoll.rs:1983` | no | dragging bodies, carried unconscious NPCs, hanging | no | M: `mw_delirium` + interaction crate |
| 11 | **Stat-scaled reactions**: `Agent.strength`, `weapon_set`/`balance_set` WEAK sets, `Partial` thresholds as tunables | pin | no | fatigue, strength and agility change how far a blow moves you (ledger 2026-11-05 note: fall threshold "should later scale with Strength/Agility/Fatigue") | no | S once #1 exists |
| 12 | **Dismemberment** (`Ragdoll::sever`: a limb flies off, a leg gone means down) | pin `ragdoll.rs:2284` | no | not requested | no | M, scope is the owner's: not proposed |
| 13 | **Scene save / replay** (`nm_scene_save`, `nm_scene_replay`: save a character at the shot, replay headless, report starting off the ground, sinking, flying, spinning) | HEAD SDK only | no | a regression harness for #1 and #2 (BG-175 style complaints become a reproducible file) | no | S-M to port the idea into `mw_delirium` tests; it is a test tool, not a feature |
| 14 | `Rules::Rdr2` solver, quadruped brain (horse, cow, pig...), model bodies, `rdr2-data`, level editor | HEAD only | no | creature bodies (guar, kagouti, nix-hound) would be the use | RDR2 install and RDR2-derived body files: yes, plus provenance risk (`horse_body/physicstasks.xml`) | L, not proposed; Morrowind creatures would need our own brain on the engine's generic parts (`horse_ours.rs` is the pattern) |
| 15 | Learned get-up and walk nets (`learned.rs`, `getup.net`, `walk.net`) | pin and HEAD | no | none: see Corrections | the nets are not game data, but upstream calls the get-up a failed experiment and the walk nets trained on LAFAN1 (CC BY-NC-ND 4.0) | do not use |
| 16 | GTA get-up clips and `getup.rs` data, melee anims, hero fight moves | `delirium-data/getup.rs`, `melee*.rs` | no | | yes, game animation clips | blocked; our get-up is Morrowind's `Knockout@tail` |

## The four flagged items

- **Real world collision (#2).** The engine already supports it at our pin: `Collision::add` (triangles + materials), `add_chunk(key, ..)` /
  `remove_chunk(key)` for streaming, one-sided triangles (modding.md "Walls": wind faces outward or a body walks through; a single thin sheet
  lets a fast part through, `docs/modding.md` line 541, 0.8.0 fixes a 15 m/s case at the SDK level), the recommended radius is "triangles within ~15 m"
  (`docs/modding.md` line 439). Nothing in Delirium needs GTA IV for this. The blocker is on our side: a query that returns static collider triangles
  near a point. Two risks: (a) the 8 m floor was a deliberate cost cut (ledger AN40c), so the radius must stay near the body's reach (the ledger measured 2.9 m
  worst-case travel at 150 N s), not 15 m; (b) HEAD's `edge_law` and the 0.8.0 contact fix matter exactly when real trimeshes replace a plane, which is an argument
  for the upgrade path below once #2 is built.
- **Physical weapon hits (#1, CB-21).** Delirium's own tables are far above our asks: its default weapon table is `pistol 30, smg 25, rifle 45, shotgun 90`
  N s of push (`delirium-sdk/src/lib.rs:2416` `WEAPONS_DEFAULT`, format `name=set:push:damage..`), the Playroom's own table gives bats and knives 50
  (`delirium-room/src/main.rs:662`), and `Partial::hit` breaks the animation at 50 N s (`HARD_HIT`, kv79). We ask 15 / 25 N s (`hit_tint.rs`), and only for
  Medium and Large. Delirium treats the push as an authored game force, not a physical momentum (a 2 kg sword at 8 m/s is 16 N s); the ledger's own note that
  the impulses sit "far under the walkers' band" (2026-12-02) is the same observation. Its melee response is not a bare impulse either: push, then flinch (70 %) or balance
  (30 %) with the `MELEE` set. What the owner called sloppy (`.sessions/delirium-combat.md` "Review") is a tier-gated cosmetic layer; the engine pieces for the
  alternative are all in the pin. Needs an owner decision: authored force values per weapon (data, tunable) vs physically derived momentum.
- **Stumble / balance for drunk and injured (#5).** `bodyBalance` with `armsOutOnPushTimeout` plus `leanInDirection` is what Delirium calls drunk; with a
  free body it steps and recovers itself. For a body that keeps its walk clip, `Partial` plus a lower `hold ub`, or one keyframed leg only. Everything is in the
  pin. The design question is blend: a fully physical drunk walk looks like Delirium, not like Morrowind's clips, so AN41b should choose partial
  (clip legs, physical upper body) first. Cost per body is the tint's 0.44-0.53 ms/tick, so the cap AN42 measures still bounds how many NPCs can be hurt at once.
- **NPC reactions (#1, #3, #6, #9, #10).** All engine-side, none blocked. The one new upstream file we would want is `playerbump.rs`.

## Upgrade path

**Verdict: do not re-pin the whole engine to 0.9.3 now. Cherry-pick, and treat a re-pin as a follow-up to the world-collision work.**

What a re-pin to upstream HEAD `crates/delirium` + `delirium-data` would involve (all measured by diff above):

1. **Bevy 0.20: no problem.** Both pin `=0.20.0`; the same manifest widening we already carry applies.
2. **The stand-in numbers break.** `delirium-data` grew from 1096 to 1107 `kv` slots (`kv.rs` diff `const N`), and one slot was inserted near 70, so about 491 of the
   542 slot numbers the engine uses move by +1 and five by +6 (my alignment script over `crates/delirium/src`, e.g. `partial.rs` `STUMBLE_HOLD` kv126 -> kv127, `HARD_HIT` kv79 -> kv80). The fork's
   `kv-own.txt` (553 lines, keyed by the old numbers) would feed the wrong numbers to every behaviour until it is renumbered. That renumbering is mechanical (a script
   plus a read of the handful of newly read slots; the engine crate references roughly 6-12 slots the pin did not, my estimate, noisy where `ragdoll.rs` lines moved), but it
   makes us the maintainer of a second fork of the stand-in table, with its provenance rules (every value worked out from source, none from GTA IV).
   The fork's author stopped on 2026-11-19.
3. **API breaks we would meet:** `Agent::step_group` gains an `extra` parameter (we do not call it); `Rig::own` removed (not used); `Obstacle` gains `cap`
   (not constructed by us); `Ragdoll` gains fields (we use `Ragdoll::new`, unchanged); the character file format (`delirium-sdk/src/character.rs`) did not change
   in the diff, so our body asset stays valid. Expect compile fixes only in `mw_delirium` glue.
4. **Behaviour drift:** 0.8.0's "engine synced to the latest exact GTA IV port" changes contact handling for the default `Rules::Gta4`; every measured number in our ledger
   (tint cost, push travel, 2.9 m at 150 N s) would need re-measuring. No engine perf change is claimed.
5. **Data crates:** HEAD's `delirium-data` drags in readers for GTA IV and RDR2 assets (new `rdr2-data`, policescanner, trackerrooms ...). We already depend on the fork's
   `delirium-data` at the pin; we would add more unused GPL code, not more data.

What we gain from HEAD that the pin lacks: contact `edge_law` and the contact fix (relevant once #2 puts trimeshes under a body), `set_part_scales` (per-part friction and floor scale),
`tether_rope`, `set_vel`, `step_group(extra)`, `playerbump.rs`, scene save/replay. None is on the player's critical path today.

**Recommended order:** (1) build #1/#3/#2/#6 on the pin, all of which exist there; (2) copy `playerbump.rs` into `mw_delirium` for #9 (S, no slots);
(3) once real collision is in and measured, decide the re-pin on evidence (edge law vs measured trimesh artefacts), and if yes, ask the fork's author for a 0.9.3 sync or do the renumbering ourselves in our backup fork
`lihogloglo/delirium-physics-no-game`. Wait for an owner go before step 3 (it creates a maintained fork of numbers).

## Corrections to `delirium-upstream-2026-12-01.md`

- It recommended `learned.rs` + `walk.net` for a true drunk walk ("check licence"). Checked: `walk.net` and `getup.net` in the repo root date from 0.2.5
  (`git log -- walk.net getup.net` -> `d02230a`, 2026-10-27); upstream's own docs call the learned get-up "an experiment that failed: do not use it in a mod"
  (`docs/modding.md` line 1041) and `CREDITS.md` (lines 28-33) says the walk, fast walk and jog networks were made from LAFAN1 (CC BY-NC-ND 4.0, non-commercial) and
  removed from the repo because "the licence doesn't allow sharing modified versions". Provenance of the root `walk.net` is therefore unclear: do not ship it.
  Our own memory note already prefers Kimodo / Morrowind clips over LAFAN1.
- It said "nothing else since 0.7.0 is engine behaviour we lack". Mostly right for behaviours; but 0.8.0's `playerbump.rs` (shove decisions) and the
  contact/edge fixes are real additions, listed above.

## Owner decisions needed

1. Weapon push: authored per-weapon force values (Delirium's way: 30-90 N s defaults, data and tunable) or physically derived momentum from blade mass and swing speed
   (16 N s for a 2 kg sword at 8 m/s: far too small to read without a game-feel multiplier). This sets the whole of #1.
2. Whether every hit goes through a full takeover once past a threshold, or the target stays on a partial ragdoll until a hard hit: scope of #1 vs #4 and the AN42 cost cap.
3. Whether to take on a maintained renumbered fork of the stand-in table for a 0.9.3 re-pin (not before real collision is measured).
4. Dismemberment (#12) and creature bodies (#14) are in the engine's reach but are new scope: not proposed.
