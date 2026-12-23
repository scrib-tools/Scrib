> **Status, 2026-12-23** (plan for S5 and S7 of C8b; **built: A1, A2** (section D), A3 onwards not; the spec `superfargoth/docs/specs/combat-delivery.md` wins). All decisions by the agents, owner to confirm.

# Plan: arrows that stick (S5), shot and bolt sounds (S7)
Written before anything was built. `RPG` = bevyrrowind/crates/mw_rpg_bevy/src, `PL` = .../mw_player_bevy/src, `SC` = superfargoth/crates. OpenMW: raw files of
https://github.com/OpenMW/openmw/tree/ca5e2576. Every decision: (decided by the agents, owner to confirm). Game wikis are blocked here: Skyrim etc. rest on search summaries = guess.

## A. Stick and pick up
**Other games.** OpenMW: an arrow in the world is deleted (`apps/openmw/mwworld/projectilemanager.cpp:591-633`); in an actor but the player, unenchanted, it joins the inventory with
`fProjectileThrownStoreChance` % (`mwmechanics/combat.cpp:295-309`; fallback 25, `apps/opencs/model/world/defaultgmsts.cpp:1793`). Guess: Skyrim 33 % from bodies; Breath of the Wild
gives misses back, never hits; Elden Ring: nothing found.

**Exists**
- Drop: `drop_stack` (RPG/item_drop.rs:246) -> `place_loose` (RPG/breakable.rs:275: overlay placement + `physics` blob `DROPPED` + `mw.loose` blob) -> `spawn_live` (:320). Save, cell
  streaming and worldspace are the overlay's; take and prompt the normal ones (`apply_takes`, RPG/inventory.rs:297).
- Clean-up: `ResetClass::Ephemeral`, 24 game hours (SC/sf_world/src/reset.rs:101-104), as spills.
- Fixed until grabbed: `BodyKind::Held` (SC/sf_physics/src/body.rs:130), chosen by `ItemBody.hold` (SC/sf_physics_bevy/src/stream.rs:877-888); `item_body` sees no overlay.
- No theft: a spawned placement has no law (SC/sf_crime_bevy/src/host.rs:904-909), whoever shot it.
- Missing: `Ended` (SC/sf_combat/src/projectile.rs:125) has no surface or body; `GroundHit` has (SC/sf_controller/src/probe.rs:98-111); the shell drops them
  (SC/sf_combat_bevy/src/projectile.rs:241).

**Decisions**
1. World: sticks at its flight angle as an ordinary item placement, Held. Save, prompt, streaming come free.
2. Moving host (`hit.body` is Some: door, prop): falls as a dropped item. A parented placement would be a new system.
3. Body: vanishes; by chance it is in the loot. Bone anchors later. The player gets none.
4. Chance: world 1.0 (record `keep`; lost = breaks), body = the GMST x a multiplier, enchanted never.
5. Ephemeral; cap 64, oldest removed (each is an entity, a collider and a save entry). Expired or cleared: no item. No light; Bevy batches the meshes, measure 64 in view once.
6. Behind `mw.combat.ranged.enabled`; `.stick.enabled` is the A/B arm.

**Data**: `ProjectileSpec` gets `#[serde(default)] impact` (left out: vanishes, so bolts of spells stay as they are):
`impact: (default: Stick(depth_m: 0.08), surfaces: {"stone": Break}, keep: 1.0)`, `enum Impact { Vanish, Break, Drop, Stick { depth_m } }`. Surface words as in `surface_fx.ron`, whose
header says the real game is all `default` today. Ship arrow, bolt, thrown with `Stick` alone.

**Tunables** (Gameplay, Live, Guess; in mw_combat/src/ranged.rs, bound in `shot::add` RPG/shot.rs:123, in `CATALOG`): `mw.combat.ranged.stick.enabled` bool, on |
`.stick.max` count 0-256, 64 | `.stick.handoff_s` s 0-2, 0.5 | `.recover.body_mult` ratio 0-4, 1.

**Commits**
- **A1** engine: `Ended.{surface, on_mover}`; `ProjectileSet::step`'s closure returns a struct; `Impact`. Fix callers (`burst`, tests).
- **A2** engine: overlay owner `physics.hold` (empty blob) read in `activate` (stream.rs:425) into `Pending.hold`, OR-ed at :884; an awake motion still wins. `write_moved` (:525)
  must clear it, else a moved arrow hangs where it next comes to rest.
- **A3** game, `RPG/shot_stick.rs`: `shot::land` (:352) sends `ShotStopped`; an exclusive system rolls (hash of the token) and places: split `place_loose` so the caller picks DROPPED or hold;
  count 1, not owned, Ephemeral, mark blob `mw.shot` (sequence no.); position `at + dir * depth_m`, rotation as `flight_look::face`. Cap by `overlay.states_of("mw.shot")` (survives a
  load), removal by `take_placement` (inventory.rs:348) or `overlay.remove`. `Flying` keeps the spec.
- **A4** look: `follow_flights` (RPG/flight_look.rs:115) despawns on the end tick, the item appears later. Keep the look still until its `ItemPivot` exists or `handoff_s` is over;
  `land` runs before it.
- **A5** body: in `deliver` (shot.rs:379), once a hit is accepted: roll, `body_store(..)` (RPG/body_loot.rs:170) add 1.
- **A6** scene: extend `level-archery` (CB-26).

**Tests** (made-up names): surface "zorpstuff" = Break, else Stick; a mover = Drop. Hold blob: still there after 120 ticks over nothing, an impulse frees it, a reload keeps it. "zing_dart" at
a wall: one placement, angle within 1e-3, a take gives 1, no crime; `max` 2 with 3 shots removes the first; switches off: 0. Loot: mult 0 gives 0, GMST 100 gives 1, player's body 0.

**Risks**: `depth_m` counts from the model's origin, unchecked on an install (tip or middle?): look at one first, else use the mesh's front bound. Focus on a ~2 cm collider unchecked.
A stolen arrow comes back clean (`LooseMark.leave` runs on drops only, item_drop.rs:277): bugs.md. `body_store` now seeds living NPCs: check barter reads the same store.

## B. Sounds
**Exists**
- `PlaySound { cue, at: Listener|Point|Entity|Offset }` (SC/sf_audio_bevy/src/lib.rs:111, :154), positional, capped per cue; `LoopEmitter` (:161) dies with its entity, but has no cap
  (:545). `Point` is render space: convert as sf_audio_bevy/src/physics.rs:31. Every SOUN is a cue under its id (wiki audio.md).
- Melee: hits by `play_hit_sounds` (PL/hit_feel.rs:221), ids in Rust (mw_combat/src/feel.rs:21-36). Arrows land by `LandShot`, so should sound too: confirm by test. Swings are silent.
- Clip keys: `Sound: <id>` -> event `sound`, `SoundGen` -> `footstep|land|sound_gen` (mw_anim/src/text_keys.rs:329-342); only `footstep` is played (mw_audio_bevy/src/lib.rs:217).
  `BowAndArrow` has `BowPull` and `BowShoot` (mw_anim/tests/it/real_install.rs:72-73); that table names none for the crossbow or throwing, so check those.
- Spells: cast sound plays at the Listener, player only (RPG/cast/readied.rs:398-411). `bolt_sound`, `hit_sound`, `area_sound` are imported (mw_effects/src/mgef.rs:430-434); no flight or
  impact plays them (bolts.rs docs).
- AI: `NoiseEvent` per landed hit, 20 m, guarded 30 m, reveals the attacker (PL/combat_noise.rs; mw_combat/src/noise.rs:8, :18).

**OpenMW**: `Sound:` keys play on the actor (`mwmechanics/character.cpp:1011-1016`) = draw and release. A thrown weapon plays its item-up sound as it is shown (`mwrender/weaponanimation.cpp:66-77`).
Arrows: no flight or world-impact sound (`projectilemanager.cpp:433-463`, `:591-633`). Bolts: each effect's bolt sound loops, else the school's (:158-165, :413-419); area sound at the
impact (`mwmechanics/spellcasting.cpp:83-92`), hit sound on the target (:509-517).

**Decisions**
1. Draw, release, reload = the clip's own `Sound:` keys, for bodies whose class shoots. In sync, a mod's clips just work.
2. What clips do not say (whoosh, surface, throw) is a record. Arrow whoosh ships empty, as OpenMW; no ids made up.
3. Bolts: MGEF's sound, else `<school> bolt|hit|area`; a record overrides. One loop per bolt (first entry), for the voice count.
4. A body hit stays hit feel's, no second sound.
5. AI noise is separate from audio: release reveals the shooter, a wall impact does not (a lure).

**Data**: kind `sf.audio.flight` in `sf_audio`, file `bevyrrowind/base/records/flight_sounds.ron`, registered in both lists of mw_mods/src/lib.rs (:138, :561):
`define(kind: "sf.audio.flight", id: "arrow", value: (release: "..", loop: "..", world: {"default": ".."}, burst: ".."))`, all optional, `"none"` = silent, an unknown cue warns once.
Lookup as the projectile record (own id, else type or `spell_bolt`), from `LiveRecords`. Pick real ids on an install.

**Tunables** (Guess): `mw.combat.noise.shot_m` m 0-100, 10 | `.shot_impact_m` m 0-100, 15 (Gameplay) | `combat.delivery.sound.max_loops` count 0-64, 12, nearest first (Presentation).

**Commits**
- **B1** `anim_sounds` beside `anim_footsteps`: event `SOUND`, weight >= 0.5, body or first-person arms, not both. Test first that the sections `.draw/.hold/.loose` keep events (unchecked).
  Switch off = the sword's sheet plays, nothing changes.
- **B2** the record kind and lookup.
- **B3** `RPG/flight_sound.rs`: `ProjectileSpawned` -> release on the shooter, `LoopEmitter` on the `FlightLook` (off at the end, A4 keeps the look); `End::World` -> `world[surface]` (needs A1).
- **B4** bolts: loop, area sound at the point, hit sound on the target; share `cast_sound`'s fallback.
- **B5** noise: two kinds in `KIND_NAMES` (combat_noise.rs), from `ShotReleased` and `ProjectileEnded`.

**Tests** (`SfAudioPlugin { playback: false }`, read `AudioEvent`): key `Sound: zorp_pull` = one cue, with arms still one, a blade none; "zing" at "zorpstuff" = "zorp_clack", else `default`, a
patched record counts at the next shot; a bolt's loop ends with its flight and on a clear; a wall noise has no source and its reach follows the override.

**Risks**: release twice (clip and record): ship `release` empty for the bow. A loop on a fast arrow may click; only the owner can hear.
Not here (bugs.md): melee swish, NPC cast sound, hit_feel ids in Rust.

**Order**: A1 A2 A3 A4, owner looks, B1 B2 B3, A5 B4 B5 A6.

## C. Part A checked against the code at b6ffba8a2 (reading only). Where it differs from A, this wins
`PJ` = sf_combat/src/projectile.rs, `SH` = sf_combat_bevy/src/projectile.rs, `ST` = sf_physics_bevy/src/stream.rs.
**Holes in part A**
- **A4 would freeze the arrow short of the wall**: an ended flight has left `Projectiles`, so `FlightLook.curr` is the last tick's position, up to 0.8 m back. Move the look to the final pose.
- **Layer**: `item_layer` (ST:759) makes an item of 0.6 m or more a `PROP`, which feet and probes hit: later arrows would stick to an arrow in mid-air. A stuck one must be `DEBRIS` (still in `FOCUS_LAYERS`).
- **Breakables are fixed bodies**: `hit.body` is `None`, so arrows stick in crates and hang in the air once the crate is gone.
- **Condition is lost**: `loose` drops what `loadout.take` returns; read health and charge from the stack before it.
- `sf_combat` has no `sf_controller`: carry the surface as a plain `u16`, named through `Surfaces` (sf_controller_bevy). combat-delivery.md:48 and :63 say `on_impact`, `stick_depth_m`, `StuckSet`: update them.

**A1** `PJ::step`'s closure returns `Option<WorldHit { distance, normal, surface: u16, on_mover: bool }>`; `Ended` gains both; `ProjectileSpec.impact` defaults to Vanish; `burst` only reads `Ended`. Literals and closures to fix
are in the tests of sf_combat, sf_combat_bevy, `cast/bolt_look_tests`, `cast/bolts_tests`, `effects.rs`.
**A2, first try without it**: an item placed with no `physics` blob goes in as `Dynamic { asleep: true }` (motion_tests.rs:151) and stays until touched. Prove it first: 8 cm deep in a static box, 120 ticks, also after an
engine wake, moved < 1 mm. The layer still needs a per-placement word. If it fails: `HOLD_OWNER = "physics.hold"` read beside `motion` (ST:447), cleared by `write_moved`.
**A3** `place_loose(.., lie: Lie)` (`Falls`, `Stays`); `land` writes `ShotStopped` for `End::World` only; exclusive `stick` after `land`, before `follow_flights` (a new set), shaped as `apply_item_drops`; one `stuck_pose(at, dir,
depth)`. Evict by `breakable::remove_broken`, never one still queued (cap at least 8). Next number = the highest in the overlay + 1.
**A4** `stick` records token -> (placement, final pose) only when it placed something; the look goes in the frame its `ItemPivot` exists, or after `handoff_s` (2 s rather than 0.5).
**Later**: a removing `Destroyed` frees arrows stuck in the broken body. The focus is one thin ray: a 2 cm shaft may be hard to aim at, test the tolerance.

## D. State and what A3 and A4 need (2026-12-23, after building A1 and A2)
**Built.** A1: `sf_combat::projectile::{WorldHit, Impact, Impacts}`, `Ended.{surface, on_mover}`, `ProjectileSpec.impact`; `projectiles.ron` has no `impact` yet, so nothing changes in play.
A2: no hold blob needed (a test shows it). `sf_physics_bevy::SMALL_STATE_OWNER` (`physics.small`, empty blob) = `DEBRIS`.
**A3**, checked in the code, nothing written:
- `loose` (RPG/shot.rs) reads the piece's `Attrs`: the player's from what `loadout.take` returns; an NPC's from a copy of its stacks taken before `remove`, by the first `StackId` that returns.
  `Flying` keeps `impact`, `radius` and `Option<LooseItem>`; share the attribute check of `drop_stack` (an NPC's `ATTR_RESTOCK` is ignored, any other extra property: the arrow breaks).
- `land` queues the `End::World` ones (a clear empties the queue); exclusive `stick`, run only with a queue, after `land`, before `follow_flights`. Roll = `spill_draw(token, 0, 0)`.
- **Depth from the tip**: the model's front bound is `-shape.aabb[0].z` of `PhysicsBodySource.loader(model)`: a file read, so on the task pool, kept per model, the shot waits in the queue. So the model's origin does not matter.
- **Grazing hits would float**: `at` is the sphere's centre, `radius` off the surface. Tip = `at + dir * (radius / max(-dir . normal, 0.1) + depth_m)`; a `Drop` puts the tip at `at` and falls (`DROPPED`), so it is never inside what it hit.
- Cap: remove the lowest `mw.shot` numbers by `remove_broken`, never more than leaves `Streaming::pending_spawns()` of the newest: one still queued would come back as a ghost.
- `stick.enabled` stays off until A4 is in.
**A4**: `FlightLook` keeps its last tick's place; `stick` leaves token -> (final pose, placement, ticks left) for looks that exist. `follow_flights` moves the look there (`prev = curr`, `curr` = final) and drops it on the first
tick that finds the `ItemPivot`: a frame of both at one pose instead of a gap. A clear drops the entries. The focus ray is thin and has no tolerance (mw_player_bevy/src/lib.rs `focus_ray`): measure on a 2 cm shaft.
