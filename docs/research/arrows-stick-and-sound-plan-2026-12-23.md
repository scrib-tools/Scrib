> **Status, 2026-12-23** (plan for S5 and S7 of C8b; **built: A1, A2, A3** (section D), A4 onwards not; the spec `superfargoth/docs/specs/combat-delivery.md` wins). All decisions by the agents, owner to confirm.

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

## D. State and what is left (2026-12-24, after building A1 to A4)
**Built.** A1: `sf_combat::projectile::{WorldHit, Impact, Impacts}`, `Ended.{surface, on_mover}`, `ProjectileSpec.impact`; `projectiles.ron` has no `impact` yet, so nothing changes in play.
A2: no hold blob needed (a test shows it). `sf_physics_bevy::SMALL_STATE_OWNER` (`physics.small`, empty blob) = `DEBRIS`.
A3 (2026-12-24): `sf_combat::stuck` (`Rest`, `over_cap`), `RPG/shot_stick.rs`, `projectiles.ron` `impact` of arrow, bolt, thrown. Where it differs from A and C:
- The tip is the touched point (`at - normal * radius`) plus `depth_m` along the flight: a cap on the angle floated for hits flatter than cos 0.1.
- `Flying.spent` carries `impact`, `radius` and the piece as a `LooseItem`; extra properties go with it. It breaks when its condition is no number, its stack has a script's memory,
  its model has no body, or the app has no overlay or physics.
- Over the cap the first go, but not one that `Streaming::is_pending_spawn` or whose cell is `in_flight`; `StoppedShots.over` keeps `stick` running until those have gone too.
- What falls is `physics.small` as well.

A4 (2026-12-24): `flight_look.rs` `HeldLooks`, `mw.combat.ranged.stick.handoff_s` (2 s), `stick.enabled` on (`mw.combat.ranged.enabled` stays off). Where it differs from A and C:
- The look takes the final pose at once, not over a tick: the `ItemPivot` spawns in the frame the item is placed, so an interpolated last step showed the arrow 0.3 m behind the item.
- `handoff_s` counts from the placement on; the wait for the model's front does not use it up. An item taken out of the overlay before its pivot was seen ends the hold too.

B1 (2026-12-24): `mw_audio_bevy/src/clip_sounds.rs`. Where it differs from B: no weight gate (a montage fires each key once, and a key in the first 0.05 s of
`blend_in` would be lost), but only keys of a montage. The parts keep their keys (`the_parts_of_a_shot_keep_their_sounds`); one exactly on `Max Attack` would be in all
three and sound again: `sounds_of_the_shooting_clips` (mw_anim, ignored, needs an install) prints how far each is from it.

B2, B3 (2026-12-24): `sf_audio/src/flight_records.rs`, `sf_audio_bevy/src/flight.rs` (feature `projectiles`), the lookup in `RPG/shot.rs`; as built in combat-delivery.md
"Sounds of a shot". Where it differs from B: the mechanism is the engine's, not `RPG/flight_sound.rs`; the loop is on an entity of its own, placed from the flight itself, not on the
`FlightLook`, so neither a look's first frame nor a held look matters; the tunable is `audio.flight.max_loops`, beside its record's crate; no `burst` field (B4). The shipped records are
empty: ids are to be picked on an install.

A5 (2026-12-24): engine `sf_combat_bevy/src/lodge.rs`, game `RPG/shot_body.rs`; as built in combat-delivery.md "Stick, in a body, the game's half".

Stone turns arrows away (2026-12-24): `Impact::Bounce`, as built in combat-delivery.md "Stick, turned away".

**Proposal, not built: a surface word for real walls.** Per material, in the bake: `mw_bake/src/collision.rs` adds every mesh with `SurfaceId::DEFAULT`, though a triangle has room for its own.
Name it there from the mesh's texture file by a record table (keyword to word, as `mw_world/src/terrain.rs` `SURFACE_RULES` does for land, but as data; mods patch it) and store the names in the file: `SurfaceId`s count per run, so `COLLISION_FORMAT` goes up by one and loading maps them.
Per object (`ItemContent::surface`, `mw_walkers_bevy/src/item_surfaces.rs`) stays for items: one word for a house of stone, wood and straw is wrong, and the bodies of triangle meshes do not ask it.

**Left:** B4, B5 (the sounds of flying spells, noise for the AI), and the ids in `flight_sounds.ron`. The focus ray is thin and has no tolerance (mw_player_bevy/src/lib.rs `focus_ray`): measure on a 2 cm shaft.

## E. A surface word for real walls: the proposal of D checked against the code (2026-12-24, reading only). Where it differs, this wins
**Two changes.** The bake stores texture names, not words: words are looked up at load, so saving the table needs no rebake. And `COLLISION_FORMAT` stays: nav tiles record the collision products
(`mw_bake/src/nav.rs:801`) and mods' `.sfcol` would become unreadable. The names go into a side product; an old bake loads as before, unnamed.
**Facts**
- `CollisionMesh.surfaces` is one `SurfaceId` a triangle already (`sf_controller/src/statics.rs:31-37`), `MeshShape.surfaces` at runtime (`sf_physics/src/shape.rs:28-32`). The bake writes DEFAULT
  (`mw_bake/src/collision.rs:215`; `support.cook`: `sf_physics/src/steps.rs:290`).
- Sphere casts (arrows), rays (swings) and contacts read the triangle's (`sf_physics/src/probe.rs:167-218`, `world.rs:762`); capsule casts return DEFAULT on purpose. Footsteps ask only the footwear.
- Terrain hits are always DEFAULT; `SURFACE_RULES` says `rock` where `projectiles.ron` says `stone`. Share the words, not the table, for now.
- `nif.materials[mesh.material].base_texture` is a normalized path (`mw_nif/src/material.rs:46`). 3,168 models collide with an authored `RootCollisionNode`, often without a texture (guess).
- In play nothing changes: arrows, swing effects (`fx.enabled`) and impact sounds (`audio.impact.enabled`) are all off. No code was found where friction, climbing or steps read a surface.

**Slices**
1. *Names in the bake.* `statics.rs`: `SurfaceSheet { names, triangles }` with bytes, `CollisionMesh::name_surfaces(&sheet, FnMut(&str) -> SurfaceId)`, nothing when the counts differ. `steps.rs`: step
   `collision.surface`. `mw_bake/src/collision.rs`: the palette is the texture's file stem, the report counts unnamed triangles per `Source`. `collision.cook`'s bytes stay the same.
2. *Table and loading.* Record `sf.surface.texture`, id = keyword, `(surface: "..")`, the longest keyword wins, ties by id. `mw_walkers_bevy/src/physics.rs` applies it; all words are interned first
   (shapes load off the thread); a saved file also reaches models that are loaded (`PhysicsStreaming.shapes` caches).
3. *Only if slice 1's count on an install shows them:* an untextured collision triangle takes the name of the nearest textured one it is drawn with.

**Needs an install:** the share of untextured triangles (first; it decides slice 3), the keywords that fit the real names, bake time and size. Short keywords misfire ("ash" in "wash").

**Slice 1 as built (2026-12-24)**
- `sf_controller/src/surface_sheet.rs` (`SurfaceSheet`: origin, names, a place per triangle, 0 = none), step `collision.surface` in `steps.rs`, `CollisionRules::sheet`, `mw_bake/src/collision.rs`
  `named_collision_of`. The builder takes the palette's ids as surfaces, so weld and dedupe cannot shift them. `collision.cook` and nav untouched.
- One parse for both steps in a bake that cooks the mesh (`Sheets`, by file digest); the first bake after this change parses each model once more, as its meshes are cached.
- `CollisionReport` was only printed by an example and parsed every model again. It reads products only now and `bevyrrowind bake` prints it, with the unnamed triangles by origin.

**Slice 2 as built (2026-12-24)**
- `sf_controller/src/surface_table.rs`: record `sf.surface.texture`, `SurfaceTable`, `TriangleSurfaces` (shared by `StaticShape` and `MeshShape`; `with_surfaces` refuses another count of triangles).
- Simpler than designed: not a palette per model and a list of the live ones, but one atomic number per texture name, held by every shape that uses it. A loader takes its numbers under the table's
  lock, a reload rewrites all under it: nobody is missed, no weak references. The table keeps a name and a number, never a shape; names no shape holds go at the next reload. Cost: names x keywords
  per save; a hit reads one number more, without the lock.
- Found on the way: a ball cast read the surface of triangle 0 or 1 of a mesh, whatever it hit (`surface_near` took parry's feature, the side of the triangle, for its number). Unseen while every
  mesh had one surface. It reads `subshape` now, and an edge or corner counts for its triangle instead of `default`.
- `mw_walkers_bevy/src/texture_surfaces.rs`: the shape source reads the sheet; reload in `mw_exterior_bevy/src/item_surfaces.rs`. Data: `texture_surfaces.ron`, 10 words, none checked on an install.
- Not covered: `StaticWorld` of the walkers (`walkers.rs` `CollisionSource`, used with physics off) stays unnamed.
- With `audio.impact.enabled` on, a thing whose surface has no sound of its own now sounds as the wall it hits (`wood`, `metal`), no longer as `default`. Off in the game.
- `support.cook` meshes (shelves that items stand in) have no sheet: they stay default, where arrows stick.

## F. The host of a shot moves into the engine (order of 2026-12-24): the cut
**Crate:** `sf_shots_bevy` beside `sf_combat_bevy`, which stays free of physics streaming, the overlay and materials (`sf_ai_bevy`, `sf_death_bevy`, `sf_playtest_bevy` take it). Over
`sf_combat_bevy`, `sf_physics_bevy`, `sf_world_bevy`, `sf_character_bevy`; `sf_audio_bevy` from step 4 on.

**The hook:** one trait `ShotItems`, one resource with it. What is shot is a `RecordId` and its own properties (`sf_rpg::Attrs`), nothing more is known of it. Methods:
- `shoot(world, released)` (step 4): the flight's spec and speed, its `Shot`, the item, the piece taken from whoever shot it, its sounds; or why nothing flies.
- `model(world, item)` as drawn, `body_model(world, item)` as physics asks for it.
- `missed(world, item, piece)`; `lay(world, overlay, ..)`, `show(world, ..)`, `remove(world, id)`: an ordinary item of the game, put down, spawned, taken away.
- `keep(world, taken, item, piece)`: a body took it; whose things it is among now, if anybody's.
- `mark()`: the overlay owner of the cap's number. A stored key, so the game names it: `mw.shot` stays.

| Now | Goes to |
|---|---|
| `flight_look.rs` whole | `look.rs`. The glow's exposure weight comes from the caller (it was `mw_assets::set_emissive`) |
| `shot_stick.rs` whole | `stick.rs` |
| `shot_body.rs`: `BodyShots`, `settle`, `hang`, `clear`, `KeptPiece`; `STICK` of `shot_look.rs` | `body.rs` |
| `shot_body.rs`: chance, `mw.lodged`, `hand_over`, `take_out` | stay |
| `shot.rs`: `Flying`, `ShotsInFlight`, `loose`, `land`, `deliver`; `shot_look.rs` | `flight.rs`, `hand.rs` (step 4) |
| `shot.rs`: `sync_quivers`, `ready`, `write_launchers`, `refuse`, `Flights`, `Making`, `take_piece` | stay, behind `shoot` |
| `mw_player_bevy`: `StruckByShot`, `Dressed` | `sf_combat_bevy::projectile` (step 4), `sf_character_bevy`; the old paths re-export them |

**Tunables:** the definitions go to `sf_combat::ranged`: `combat.ranged.` + `enabled`, `height_frac`, `promote_wait_s`, `gravity_mult`, `stick.enabled`, `stick.bodies.enabled`, `stick.movers.enabled`,
`stick.max`, `stick.handoff_s`. Defaults as they are, so the game overrides none of them. The game's own, as their readers stay: `mw.combat.ranged.recover.body_mult`, `.npc.enabled`, `.npc.melee_m`, `.npc.melee_s`.

**Order, a commit each:** 1. the crate with `look.rs`. 2. The tunables' names. 3. `stick.rs` and `body.rs` together, for each needs the other's queue. 4. `flight.rs`, `hand.rs`. 5. The sample.

**Open for step 4:** `land` asks `Has<PlayerBody>` (no shot is shown in the body one plays; the engine has `sf_action_bevy::PlayerInput`) and `deliver` asks `Without<Dead>` of `mw_walkers_bevy`, which the engine does not have.

**For step 3** (steps 1 and 2 are done, 2026-12-24):
- The switch `combat.ranged.enabled` is bound by the engine too (`ShotSettings::enabled`), and `Stopping`, `stick`, `strike` ask that instead of `CombatTuning::ranged`. `Field` in `shot_stick_tests.rs` sets
  `CombatTuning` by hand in two places: those lines set the engine's as well, after the first update.
- The piece is `Attrs` in the engine: a fixture says `loose_attrs(&worn(3))` where it said `worn(3)`. The game turns it back with `loose_of` in `lay` and `keep`, so the blobs in a save stay the same.
- `hang` cannot ask the hook (it takes no world): `settle` becomes exclusive under its `run_if(due)`, asks `keep`, `model` and `body_model` and stores the answers in the queue.
- The game's tests read `StoppedShots.queue`, `Fronts.0`, `marks`, `BodyShots::len`: these become public.

**As built, step 3** (2026-12-24), where it differs from the above:
- `ShotSettings` moved whole now, not in step 4: `enabled` beside the three it had; the engine's plugin `SfShotsPlugin` binds them. The game reads it from there.
- The resource with the trait is `ItemsShot`. `lay` takes the world too (the records are in it), `body_model` a path as text. The game's: `mw_rpg_bevy/src/shot_items.rs`, which also holds the tests of `stick.rs`.
- `Measuring::ask` is given the body model by the caller: it runs in an ordinary system, which cannot ask the hook. The same will hold for `loose` in step 4 unless that becomes exclusive.
- `land` stands in the set `ShotSystems::Land`; `stick` runs after it. In step 4 it can be ordered after `land` itself.
- The draw of a bounce is the engine's own function with the values it had (`sf_rpg::rules::splitmix64`).
- `Dressed` is in `sf_character_bevy`; `StruckByShot` waits for step 4.
- Fixture lines changed beyond the two named: `loose_attrs(&worn(3))` twice, the engraved piece sets its `Attrs` directly, `land.in_set(ShotSystems::Land)`, a local `marks` with the game's word, imports.

**As built, step 4** (2026-12-24), where it differs from the above:
- `shoot` answers with a `Loosed` (record, its own spec, speed, `Shot`, piece, whether it was the thing in the hand, sounds). Where it leaves, its way, the drop of now (`ShotSettings::flown`), token and messages are the engine's.
- `loose` is exclusive under `on_message::<ShotReleased>`, in the new set `ShotSystems::Loose`; the game's `refuse` stands before it as it did. The game answers by a cached system, so `Making` stayed as it was.
- **The played body** is `sf_action_bevy::PlayerInput`: the game spawns it with `PlayerBody` on one entity and never takes either off alone. It means "played on this machine", so another player's body keeps its shots.
- **The dead:** the engine had only the player's own cycle (`sf_death_bevy::Dead`) and a fighter's health, which a walker lacks. So the marker `Dead` itself moved, to `sf_controller_bevy` beside the `Held` it requires; `mw_walkers_bevy::physics::Dead` re-exports it.
- `combat.ranged.height_frac` is bound twice, as `enabled` is: `ShotSettings` (launch) and the game's `ShotAimSettings` (aim).
- `Flying` carries the model it is drawn as, asked for at the launch: `draw_arrows` is an ordinary system and cannot ask.
- `Measuring` became the function `measure`. `shot_look.rs` is gone, `mw_rpg_bevy::shot_look` is a re-export of `hand`.
- Fixture lines changed: `Field` adds neither `land` nor `ShotsInFlight` (the plugin does), one `Flying { .. }` says `model: None`, three imports.
