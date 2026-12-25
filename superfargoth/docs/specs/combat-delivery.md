# Combat: delivery (projectiles, beams, areas, aim modes, cast slot; C8, C14)

Status (2026-11-26): spec C0c, nothing built. Split from [combat.md](combat.md) (size); it adds three `source`s and a few
fields to that spec's pipeline, never a second one. Order and slices: [combat roadmap](../../../docs/roadmaps/combat.md)
Stage 5 (decisions 1, 5, 11, 13, 15, 17, 19; owner answers Q3, Q4). Effects contract: [effects.md](effects.md) "Casting",
"Events", E5. Hurt shapes: [character-shapes.md](character-shapes.md). Research: `../../../docs/research/gameplay-2026-11-25/combat.md`
§3. Ledger `../../../docs/ledger/combat-feel.md` (nothing ranged built or tried).

## Goal

Bows, thrown weapons and spells fly, arc, stick, burst and channel through the same contact order, rules and `Outcome` as a
sword: delivery is the framework's (`sf_combat::delivery`, Bevy-free), effects are the adapter's (`sf_effects` and its
content). Aiming is a per-view input profile; the core sees an aim direction and never the view. Host-authoritative and
deterministic; clients draw a cosmetic copy.

Non-goals: physics-simulated arrows (no rigid bodies in flight, no Avian: one physics, rapier queries only); VFX and spell
visuals (`bevy_hanabi` 0.20, effects lane); effect semantics, magnitudes, resistances (effects.md, adapters); ammo
inventory (adapter); homing and piercing (open questions); view-aware AI (decision 19).

## Sources

A hit row's `source` (combat.md "Moveset sheet") grows from `Sweep | Cone` to `Sweep | Cone | Projectile(ProjectileKey) |
Beam(BeamKey) | Area(AreaKey)`; the row's window is the **release** window (first tick = release tick). Each source makes
`Contact`s with the same fields; step 6 ("The per-tick pipeline") is unchanged:

| Source | Makes a `Contact` when | `point`, `direction` | `strength` |
|---|---|---|---|
| `Projectile` | its swept segment first touches a hurt shape this tick | touch point, flight direction | release strength (draw charge) |
| `Beam` | a pulse ray's first hurt-shape hit | hit point, beam direction | 1 per pulse (row `mv` is per pulse) |
| `Area` | a candidate is inside the radius with line of sight | nearest hurt-shape point, centre → target | `falloff(d / radius)` |

**Order** (new set `CombatSystems::Delivery`, after Sweep, before step 6): spawn this tick's releases and launches, step
live projectiles by id, then bursts, ground areas and beam pulses; all contacts of the tick go to step 6 sorted by
`(source rank: Sweep/Cone 0, Projectile 1, Beam 2, Area 3, Environment 4; origin id; defender id)`. Projectiles carry the
attacker as `Contact.attacker` (stand-in `Fighter` if the owner is gone, like Environment) and `credit` = owner.

## Projectiles (C8a)

- **State** (host, serde, `ProjectileSet { next: ProjectileId(u32), live: BTreeMap<ProjectileId, Projectile> }`):
  `Projectile { id, spec: ProjectileKey, owner: CharacterId, credit: Option<CharacterId>, pos: WorldPos, vel: Vec3,
  born: Tick, row: HitPayload, payload: Option<Delivery>, passed: SmallVec<[CharacterId; 2]>, bounces: u8 }`.
  `HitPayload` is the release row resolved at release (move key, hit index, strength, `mv`, `kind`, flags, `poise`,
  `damage`, `push`, `buildup`), so later sheet patches never change a flying arrow. `payload` = an effects `Delivery`
  (spells, enchanted ammo). Bevy entities exist only for visuals, spawned from the spawn event on host and clients alike
  (one presentation path).
- **Spec** (content record kind `Projectile`): `ProjectileSpec { radius, speed: (min, max) /* by strength */,
  gravity_scale, drag /* 1/m, quadratic */, life_s, impact: (default: Vanish | Break | Drop | Stick(depth_m) | Bounce(off, along, spin), surfaces: {name: Impact}, keep),
  on_block: Break | Drop, visual: TagId }`. `impact` is built (`Impacts`; what is left: `sf_combat::stuck`); bounce is later.
- **Integrate** per fixed tick (dt = 1/60), semi-implicit Euler in this order: `vel += (g × gravity_scale − drag × |vel| ×
  vel) × dt; p1 = p0 + vel × dt`. One segment per tick is exact enough: a parabola's sagitta over one tick is `g dt² / 8`
  = 0.34 mm, and the segment covers the full displacement, so nothing tunnels at any speed (100 m/s = 1.67 m per tick).
- **Characters**: broadphase = segment against each fighter's `ShapeSet.bound` (+ radius), linear scan, skipping the owner
  for `owner_grace_s` and `passed`; narrowphase = segment (radius) against the posed hurt shapes (S5, the same
  `HurtShape::touch` primitive as blades), in the target's frame: `p0` against its pose at t0, `p1` at t1 (relative motion,
  as melee sweeps). Earliest touch along the segment wins; ties to the lower `CharacterId`.
- **World**: `PhysicsWorld::probe(STATIC | TERRAIN | PROP | RAGDOLL).cast(&ProbeQuery::sphere(p0, dir, len, radius))`,
  composed with `TerrainProbe` through `Nearest` (physics.md "Queries: `PhysicsProbe`"); `GroundHit.surface` picks the
  impact, `GroundHit.body` names a prop or a corpse. No new query API.
- **Fate** (read in step 8 from the contact's `Outcome`): landed → `impact` (Stick to the hit shape's joint at
  `(joint, local offset)`, Break, Burst); `guarded` → `on_block`; i-framed → the defender joins `passed`, the projectile flies
  on and may still take a world hit behind it this tick; world hit → the surface's impact (stone breaks, wood sticks, the
  content's table), a prop also gets a C14 contact and an impulse through `sf_physics` (host). Out of `life_s`, beyond the
  active physics world or its cell unloaded → `Expired`.
- **Stuck** (the plan; built otherwise, without a `StuckSet`: see "Stick" and "Stick, in a body" under C8a below): a stuck projectile leaves `live` for `StuckSet` (`(anchor: Joint { who, joint, local } | World { pos, normal }
  | Body { body, local }, spec, since)`). Joint anchors follow the hurt shape, and a ragdoll follows the same shapes
  (character-shapes "one source"), so an arrow stays in the corpse. Caps: `max_stuck` per world and `max_stuck_per_body`,
  oldest removed first; `stuck_life_s`; despawned with its cell; not saved. The adapter may turn a stuck or dropped
  projectile into a pickup (`StuckEnded` event; Morrowind recovery is the adapter's).
- **Events**: `ProjectileSpawned { id, tick, owner, spec, origin, vel, strength }`, `ProjectileEnded { id, tick, at, reason:
  Hit | Stuck | Broke | Burst | Blocked | Expired }`, `StuckEnded { id, reason }`.
- **Determinism**: integer ids from the host counter, `BTreeMap` order, sorted contacts, no `Entity` and no thread RNG;
  same command stream, same projectile bytes.

### C8a, first slice (2026-12-22, by the agents, owner to confirm): built and wired into the game, switched off, its look never seen

**Built:** `sf_combat/src/projectile.rs` (`ProjectileSpec`, `ProjectileSet::{launch, step, clear}`, `Target`, `Ended`, `entry`). As built, against the plan below:
- The caller hands over a list of `Target`s and the world as a closure; a peaceful character (a mover, no `Combatant`) is a target like any other.
- Entry point: the closest approach, then bisection for the first touch (the gap along a line is convex); exact with the capsule's caps, where the
  back-off of the plan holds only for an endless cylinder.
- Every launch ends exactly once with its token (`Character`, `World`, `Expired`, `Cleared`). At the cap the oldest expires (decided by the agents, owner to confirm).

- What the world stops (2026-12-23, decided by the agents, owner to confirm): `Ended.{surface, on_mover}` from the host's `WorldHit`; `Impacts::on(surface name, on_mover, roll)`
  is what is left of it (left out: nothing, so spells stay as they are; in what moves a stick falls; `keep` = share not lost).
- **Stick, the physics half** (same day): no `StuckSet`. What sticks will be an ordinary item placement without a `physics` blob: 8 cm deep in a wall it stays to the millimetre,
  asleep and through an engine wake; touched, it falls and is saved where it fell. The overlay word `physics.small` puts it on `DEBRIS`, so
  feet and later shots pass it.
- **Stick, the thing that is left** (2026-12-24, decided by the agents, owner to confirm): `sf_combat::stuck`. `Rest::of` gives the tip: the point the sphere touched
  (`at - normal * radius`) plus `depth_m` along the flight, so no angle makes it float; what falls starts at the sphere's centre. `Rest::origin(front)` places a model by the
  measured distance from its origin to its tip. `over_cap` picks the first ones over a cap, never one whose entity is still to come (`Streaming::is_pending_spawn`, `in_flight`).
  The host's half: `sf_shots_bevy/src/stick.rs` (the game's items behind `ShotItems`), one item placement a shot, `combat.ranged.stick.{enabled,max}` (on under
  `combat.ranged.enabled`, which is off; 64). Not yet: arrows in bodies (plan A5), a breakable or door that goes from under one.
- **Stick, the hand-over** (2026-12-24, decided by the agents, owner to confirm): the look of the flight outlives it (`sf_shots_bevy/src/look.rs` `HeldLooks`). It
  stays put while the model is measured, takes the item's pose in the frame the item is placed (no last interpolated step: the item can be drawn in that same frame) and
  goes on the first tick that finds its `ItemPivot`. It goes at once with a shot that breaks, a clear or an item that is taken, and after `stick.handoff_s` (2 s, guess).
- **Stick, turned away** (2026-12-24, decided by the agents, owner to confirm): `Impact::Bounce { off, along, spin }`, a word of the record like the others. The flight still ends at
  the touch, once: the bounce is no second flight (it would hit people again and need its own end), what leaves the wall is the loose item, physics' own from there.
  `Ended.speed` is the speed at the touch. `stuck::Flung`: mirrored about the normal, `off` of the speed into the surface and `along` of the speed along it kept (clamped to 0..1, so
  never into the surface, never faster), tumbling as a push on the tip turns it, `spin` rad/s for every m/s the hit changed; straight on, where that push has no
  lever, nose down. `Rest::placed` moves it out along the normal until its whole box is outside. `keep` holds; off a mover it bounces too (a door throws it back, it need not hold it).
  - Velocity and spin go into the `physics` blob of the placement (`ItemMotion`), which carried both already: no new format. Its body has CCD as every moving item: a 0.6 m dart leaving at up to 60 m/s
    stayed in a room of thin walls; at 100 m/s (no shipped value comes near) it went through one.
  - A save in mid-air puts it on the ground below (world-reactions.md "Saved at rest": no save carries a velocity); a cell that unloads keeps the flight.
  - The look waits at the wall until the item is drawn, a few ticks: that stop is there to be judged (CB-26).
  - Data: stone, clay, metal, glass for `arrow`, `bolt`, `thrown` in `projectiles.ron`, all guesses.
  - Limits: in the real game a wall has its word from its textures' names (`texture_surfaces.ron`, unchecked on an install; plan `arrows-stick-and-sound-plan-2026-12-23.md` E), terrain is `default`. A sweep
    reads the surface of triangle meshes only (`sf_physics/src/probe.rs` `surface_near`): a loose thing or a level's `dynamic` box is `default` to a projectile, whatever it is made of.

- **Stick, on what moves** (2026-12-24, decided by the agents, owner to confirm): behind `combat.ranged.stick.movers.enabled` (off; on in
  `level-archery`). Headless only. The item rides the placement it hit (physics.md "Riders"): along with a door or a crate, falling when that is gone.
  - *Which*: `WorldHit::body` and `Ended::body` carry the body struck, also one that never moves. Every placement struck is a host, walls too:
    which one can break is then no question, and one at rest costs nothing. A mover that is no placement carries nothing: the shot falls.
  - *Where*: `sf_shots_bevy/src/stick.rs` takes the host and its pose on the tick of the hit (`PhysicsStreaming::host_of`), for the item's model may still load
    while the door swings on. The item then lies at that place on the host as it is now (`RideHost::ride`).
  - *Known*: until the item is there the arrow that flew stands still in the air where it struck, a few ticks at most once its model is measured.
  - *Test levels*: a loose object and one with a hook are placements to physics (`level.rs`, `PhysicsStreaming::insert_placed`), so they can carry.
- **Stick, in a body** (2026-12-24, decided by the agents, owner to confirm): the engine's half, headless only. `sf_combat/src/lodge.rs`, `sf_combat_bevy/src/lodge.rs`.
  - *Data*: `impact: (body: (depth_m: 0.12))`. A struct and not an option, so a record needs no `Some(...)` and can get more words; left out = nothing stays, as before.
  - *Where*: `Ended.touch` is the point and the direction in the body's own frame at the moment of touch: its hit is accepted a tick or more later and the body has moved on.
    The hurt shape that ended the flight is one capsule, so the limb is looked for among the drawn joints: the first on the flight's line, else the one it passes nearest. A line that
    passes or only grazes is moved sideways to half the radius off the middle (`lodge_off_axis`); the angle stays, because a turned arrow shows more than one moved by centimetres.
    The tip goes `depth_m` in from the skin, never past the limb's middle: nothing comes out behind a thin arm.
  - *Limbs*: the rig's `HurtSet`; without one, capsules between skinned joints (`lodge_flesh_m` thick), never from the root, to a helper or to cloth.
  - *Whether*: `Shot::token` comes back in `HitLanded::token`; only an unguarded hit on the struck body itself counts (`ShotTaken`). Accepted hits, not touches: a dodge, a guard or a spared friend keeps nothing.
  - *Following*: the thing is a child entity of the joint. No list of anchors and no system that moves them: the pose and the ragdoll write the joints' `Transform`s, and it goes with the body.
    Under an unevenly scaled joint the tip, the direction and the length stay exact, only the thickness is off.
  - *Budget*: per body, then all together, the oldest first; checked only when one comes or a cap changes. No `stuck_life_s`: the caps and the body's own end bound it. A thing that goes has its `Lodged` removed (observer).
- **Stick, in a body, the game's half** (2026-12-24, decided by the agents, owner to confirm): `sf_shots_bevy/src/body.rs` (look) and `mw_rpg_bevy/src/shot_body.rs` (got back), behind `combat.ranged.stick.bodies.enabled` (off; on in `level-archery`). Headless only, not seen yet.
  - *Look*: the model that flew becomes the thing on the joint, the same entity, so no gap and no double; it takes the body's render layers. Its look is held exactly as long as its
    hit: the combat step answers on the tick it gets the hit or never, and a hit waits at most `promote_wait_s`. So `stick.handoff_s` has no say here.
  - *Got back*: `fProjectileThrownStoreChance` (25 %) x `mw.combat.ranged.recover.body_mult`, drawn from the token; the piece keeps its condition. Never an enchanted one.
  - *Aside until death*: in the store of the living it would be sold or shot (a quiver is counted from the store). The pieces wait in the overlay blob `mw.lodged` of the body's
    placement (saved) and go into the store as `Dead` comes. A body without a placement shows the shot and keeps nothing.
  - *The player*, hit, shows and keeps nothing: first person hides the body by mesh role, a thing on a joint has none and would hang before the eye.
  - *Taken* from the dead: as many looks of that record go along. A clear (travel, load) takes every look; the pieces stay.

**Built, the shell:** `sf_combat_bevy/src/projectile.rs`, `SfProjectilePlugin<G>`. After `CombatSystems::Step`: `Launch` (messages `LaunchProjectile`,
`ClearProjectiles` in), `Targets` (the host's system; runs only while something flies), `Delivery` (the step). Out: `ProjectileSpawned`, then one
`ProjectileEnded { ended, hit: Option<Entity> }` per launch. All of it (decided by the agents, owner to confirm):
- Targets are every `ActionBody`, with or without a `Combatant`; the host adds bodies outside the action layer (`ProjectileTargets::extra`) and names those
  that are not here (`skip`). An entity that is both is one target, its action body.
- A target's last feet come from its body's tick poses (`prev_feet`), which a teleport resets: no feet kept in the shell, no teleport threshold.
- A clear also ends the launches of the same tick. Any open i-frame lets a projectile through (`HitMask::NONE`: it has no hit row flags).
- `combat.delivery.projectile.max_live` (256, 16-1024, guess), registered and bound by the plugin.
- Every launcher takes its token from `ProjectileTokens` (one count for all) and keeps its own store by token, so an arrow never lands a spell.

**Built, the game's wiring:** `mw_rpg_bevy/src/cast/bolts.rs`; `mw_player_bevy/src/combat.rs` adds the plugin on `Physics`. Headless tests only, not yet seen in
the running game. All of it (decided by the agents, owner to confirm):
- `EffectRequest::Launch(d)` keeps `d` under a token and launches along the command's view from `magic.bolt.height_frac` (0.75, OpenMW's `TorsoHeight`) of the
  body's height. Every end removes the token; a character hit gets `d.inflict()` on the next tick; around it and
  around a wall hit, entries with an area burst ("C8c, bursts of flying spells" below); a miss and a clear land nothing.
- How it flies: the `sf.combat.projectile` record named after the first target effect (`firedamage`), else `spell_bolt` (`bevyrrowind/base/records/projectiles.ron`),
  read at each launch from `LiveRecords`, then `MwStats.db`. A `speed` in the record wins; left out, it is Morrowind's: `fTargetSpellMaxSpeed` x the mean MGEF
  speed of all the spell's effects (`mw_effects::bolt_speed_units`), without OpenMW's race weight factor.
- Targets besides the action bodies: living walkers (`Mover` + `Stats`), id = `ActorKey` folded to 63 bits plus the top bit; whoever's `ActorSpace` is not the
  active worldspace is left out.
- `TravelArrived` (doors, trips, loads) and another `ActiveWorldspace` clear every flight. Flights are not saved.
- **Switch** `magic.bolt.enabled` (live, **off** until the owner has passed look and cost). Off, as before this slice: `readied::leaves_as` does not offer a
  spell of target entries alone, and a `Launch` that comes all the same (a mixed spell, the console) is logged and dropped. A bolt in the air when it goes off
  flies on and lands, so no token is left behind.

**Built, the look:** `mw_rpg_bevy/src/cast/bolt_look.rs` (`BoltLook`) on what it shares with arrows, `sf_shots_bevy/src/look.rs` (`FlightLook`, `FlightBody`). Headless tests of what is spawned and where only: **nobody has seen it**, nor
measured its cost. All of it (decided by the agents, owner to confirm):
- Model: the MGEF bolt static (`BVFX`) of the first target entry's effect, its NIF as `WorldAssetRoot`; the model's front (Morrowind's north, engine -Z) along
  the flight. No static, no model or a failed load: a glowing ball in the effect's colour with the flight's own `radius`, `magic.bolt.ball.glow` (4 x a fully
  lit surface, guess). Each fault warns once a run.
- Light: `LightCalibration::point_light` in the MGEF colour (missing or black: white), radius `magic.bolt.light.radius_m` (0.94, OpenMW's 66 units), no shadows.
  Both tunables are read when a bolt is first seen; the record has no `light` field.
- One look per flight in `Projectiles` after `CombatSystems::Delivery`, under the active worldspace's root, blended between the last two ticks into
  `CellCoord` + `Transform`; gone on the tick the flight is, so the last part of a tick up to the hit is not drawn. Launched and ended in one tick: no look.
- A worldspace is not released while a bolt's look is under its root; leaving it ends the flight on the next tick, and the release is tried every frame.

**Not built:** the bolt's sound and impact (the log says `cast: ... flies at` and `cast: ... ends:`), the look and sound of a burst, the refusal under water, leading a moving target. The plan:

A spell that flies, hits a body or a wall and lands its entries. Arrows (sheet rows, stick, bounce, block) come on top with C8b.

- **`sf_combat/src/projectile.rs`** (Bevy-free): `ProjectileSpec { radius, speed: (min, max), gravity_scale, drag, life_s, owner_grace_s,
  light: Option<{ lumens, range_m }> }`, record kind `sf.combat.projectile` (needs `sf_records`; register it in both lists of `mw_mods/src/lib.rs`).
  A live projectile keeps its spec by value and an opaque `token: u64` of the content instead of the `Delivery`, so combat never depends on effects.
  `step(set, dt, probe, targets)`: one segment per tick against each target's `HurtShape` in the target's own frame (`p0 + feet - prev_feet`), entry point
  = closest point backed off by `sqrt(R^2 - d^2)`, against `ProbeQuery::sphere` for the world; the earliest wins, ties to the lower `CharacterId`. A dodging
  target (`iframes_at(clock).covers(HitMask(0))`) is passed through.
- **`sf_combat_bevy/src/projectile.rs`**: plugin generic over the probe resource like `SfActionPlugin<G>` (the game's `G` is `sf_physics_bevy::Physics`),
  in `FixedUpdate` after `CombatSystems::Step`; messages `LaunchProjectile` in, `ProjectileSpawned` and `ProjectileEnded { token, at, end: Character | World |
  Expired }` out. Targets are the `Combatant`s.
- **Game** (`mw_rpg_bevy/src/cast.rs` `deliver_casts`): `EffectRequest::Launch(d)` keeps `d` under a token and launches from the caster's chest along the
  view; on the end `d.inflict()` lands on the body hit, and entries with an area on the others within it (`OpenMW` `explodeSpell`). `readied::leaves_as` then
  offers target spells. Speed = the record's x the effects' mean MGEF speed (`fTargetSpellMaxSpeed` 1000 units/s = 14.3 m/s).
- **Look**: the MGEF bolt static's NIF as `WorldAssetRoot(assets.load(model))` (particles run at run time) plus a light in the MGEF colour.

## Ranged sheet (C8b)

First step built (S1, 2026-12-22): the game picks a sheet per held weapon type from a data file (`combat-adapter.md` "Weapon
classes as data").

**Built, the core (S2, first half, 2026-12-22; decided by the agents, owner to confirm):** Bevy-free, exact headless tests on a made-up sheet; no
game sheet draws yet and nothing launches a shot.
- `MoveDef.draw: (min, full, floor, loose)`: the move lasts while its button is held (`sf_action` `MoveRule.hold`, any class, not only Guard); let go at
  `min` or later it exits (`ExitOn::Released`) into the move `loose`, which nothing else starts (`Entry.by_exit`). Strength
  `floor + (1 - floor) x (held - min) / (full - min)`; `min == full` (a crossbow) is always 1. A press let go before the move could start is dropped.
  Only a release shoots: a button that is gone without one (the controls went to a menu or a conversation, `InputSampler::lose`; a save was
  loaded) drops the draw and keeps the ammunition, and still down when the controls are back it is no new press. A loose without a timed draw is the least one.
- A hit row with `source: Shot` is not swept: as its window opens, `CombatEvent::ShotReleased` (message `sf_combat_bevy::ShotReleased`) tells the host to
  launch. A stagger, a dodge or death before that: no event, no stamina paid.
- `sf_combat::Shot` is what a flight carries (shooter as it let go, row, strength, damage, blame); the message `LandShot` lands it on the next combat
  step: side and guard arc from the flight's direction, hit-stop on the victim alone, dead or gone shooters still credited. `Contact.shot` holds the
  shot's own numbers (`ShotPower`), the strength counted in. `LandShot.by` names
  the shooter's entity, so `HitLanded` and `CombatantDied` name it also when it fights no more or is gone.
- `SheetDef.include: [(sheet, moves, reactions)]` takes named moves from another sheet, so rolls, the drink and casts are written once.

**Built, the bow's sheet (S2, second half, 2026-12-22; decided by the agents, owner to confirm):** headless tests on made-up clips.
- `bow.ron`: Light and Heavy both draw; roll, backstep, drink, casts and reactions are included from the sword's sheet. No guard: Guard will aim (S4).
- The `Shoot` section is cut at `Max Attack` into `.draw`, `.hold` (one frame) and `.loose`; `cook_shot` takes the least and full draw and the release
  from the clips' keys, and opens the loose's cancels after the release by the melee cook's `mw.combat.clips.cancel.*`.
- `Shot.power` (`ShotPower`) fixes damage, poise, skill and the weapon's trait bits (normal, silver) at the release.
- Sheathing waits for a running draw (as for a drink); only a dodge, a stagger or death breaks it off. This differs from "sheathing cancels" below.

**Built, the shot (S3, 2026-12-22; decided by the agents, owner to confirm):** behind `combat.ranged.enabled` (off), headless tests only, never seen.
- **Off**: a bow swings as the sword does. Switched off during a draw or a flight, that one arrow is finished.
- **A launcher** is a row of `weapon_classes.ron` with `ammo` (the types it shoots). `mw_rpg_bevy/src/shot.rs` does the rest for the player: it must
  be **equipped** (the ammunition slot, as in Morrowind; nothing is picked from the bag), of a listed type, else no draw and a message on the press. One
  piece goes at the release; an early release keeps it.
- **Worth**: chop of bow and arrow at the strength (`mw_combat/src/ranged.rs`), Strength and Marksman terms, whatever `mw.combat.weapon_damage.enabled` says.
  Silver and "normal weapon" are the arrow's alone. Strength already holds `floor`, so the least draw deals and flies at 0.35 of the way from least to most.
- **Speed**: the projectile record's, else the two GMSTs, else 400 to 3000 units/s (not checked against the game's own values).
- **From** 0.8 of the body's height on its axis (`combat.ranged.height_frac`), not the hand's socket: no wall fits between, and nothing drawn decides it.
- **Aim** (S4, first part, 2026-12-22; decided by the agents, owner to confirm): `mw_player_bevy/src/shot_aim.rs` fills `Command.aim` each frame while a
  launcher is out: the lock's point, else what the middle of the drawn picture covers (`sf_combat::shot::aim_point`), in both views, bodies included,
  up to `aim.trace_max_m` past the shooter. The ray starts at the muzzle's depth, so nothing between camera and player is aimed at. The arrow starts
  straight at that point and drops on the way: neither the drop nor a moving target is made up for, locked or not (the lead solver, C8e).
- **A peaceful walker** hit, NPC or creature, becomes a fighter on the next tick (`StruckByShot`), then takes the hit with the shooter's credit (an
  assault, as a blade's). One that is no fighter after `combat.ranged.promote_wait_s` (0.5 s, guess; no sheet, a rig still building or without one) drops
  the hit, with a log line.
- **Look** (2026-12-22; decided by the agents, owner to confirm; never seen): `mw_rpg_bevy/src/shot_look.rs`, the ammunition record's own model along the
  flight, tipping with the drop, no light, gone on the tick the flight ends. No model or a failed load: a thin stick 0.75 m long, one warning. No turn of
  its own: OpenMW flies bolts and ammunition both along the model's +Y (`projectilemanager.cpp:433-449`, ca5e2576), which our importer makes the front.
- **Scene** (2026-12-22; decided by the agents, owner to confirm): `level-archery` (CB-26), targets at 5, 15 and 40 m, a wall beside the first. The level
  field `player_equipped` gives bow and arrows. `combat.ranged.gravity_mult` (1) multiplies the record's `gravity_scale` for the next shot.
- **Aiming** (S4, 2026-12-22; decided by the agents, owner to confirm; never seen): `mw_player_bevy/src/aiming.rs` decides per frame, `sf_camera` `aim.rs`
  frames (`camera.aim.*`, all guesses). Drawing without a lock: 0.4 m over the shoulder, 0.75 of the usual distance; Guard held, drawing or not: 0.5, and
  in first person a view 15 % narrower; half-life 0.08 s. The frame goes through the camera's own wall cast and rests at exactly the old camera.
  - The body faces the view meanwhile, standing and sprinting too (`Command.aim_view`; `move.view.turn_limit_deg` does not hold it back).
  - Guard overrides the lock for the shot, the body and the camera; the lock stays and is back when Guard is let go. An arrow let loose while aiming
    keeps its aim until it has left. The camera stays out through the loose, so it does not swing between two quick shots.
  - Reticle: a ring at the screen's centre in both views, closing in with the draw (held time over full time), another colour at full draw. Drawing at a
    locked target the ring stays in the centre as the gauge and the dot is on the target, where the arrow goes. Look speed is not slowed.
- **Crossbow** (S6, first part, 2026-12-22; decided by the agents, owner to confirm; never seen): `crossbow.ron`, a class row and the record `bolt`,
  behind the same switch; off, it swings as the sword does. Always at full strength: its least and full draw are one key, 0.2 s in.
  - `draw.commit`: a click shoots once at `min`, however early it was let go; held, it aims until let go. A click made just before the draw may start
    counts too. The button lost to a menu, or a load even after a click, drops the draw and keeps the bolt.
  - `draw.reload` (2.5 s): from the moment the shot leaves, the draw's buttons are refused for that sheet; it runs on through dodges and weapon
    swaps; a load clears it (`FightState` is not saved), as does a new body. A press during the reload is dropped, not kept for its end.
  - The ring shows the reload closing in, aiming or not, then vanishes, or stays closed in the full colour while aiming.
  - Guesses: the 2.5 s, the bolt's flight (the arrow's numbers), stamina and slowdown (the bow's). No source was opened for how games let a crossbow
    be held or clicked, nor for a reload that starts by itself. The clip's own reload motion in the loose is unchecked on an install.
- **Throwing weapons** (S6, second part, 2026-12-22; decided by the agents, owner to confirm; never seen): `thrown.ron`, a class row and the record
  `thrown`, behind the same switch; off, they swing as the sword does. The class row's `own_ammo` makes the held weapon its own ammunition.
  - Hold draws, letting go throws. A click throws too (`commit`), at the least draw and half strength: that draw is 0.133 s, longer than a quick
    click, which would often do nothing. So letting go never keeps the piece; a dodge, a lost button (menu) or a load does.
  - One piece leaves the main hand's stack at the release. A weapon swapped in during the draw is not thrown, and nothing is spent. After the last
    piece the hands are bare and the default class plays once the throw has ended, also when another stack of the same weapon is in the pack.
  - Damage: launcher and ammunition are the same record, so its range counts twice. Speed: `fThrownWeaponMinSpeed` to `MaxSpeed` (fallback 300 and
    1000 units/s, 4.3 to 14.3 m/s; not checked on an install), unless the projectile record has its own.
  - The hand's prop, and the first-person arms' copy, is hidden from the release until the throw's move ends or the next draw starts.
  - Guesses: `floor` 0.5, gravity 0.2 (an arrow has 0.35), stamina, slowdown, 0.4 s between throws. It flies as an arrow does, no spin.
- Not yet: an arrow on the string, an arrow that sticks, its sound, enemies that shoot.
- **Sounds of a shot** (2026-12-24): the pull and the release are the clip's own `Sound:` keys, played by the content pack on the shooter's body (wiki audio.md "A shooter's
  clips"); the parts a shot is cut into keep them.
  What clips do not say is the record `sf.audio.flight` (`release`, `loop`, `world` by surface), for any projectile: played by
  `sf_audio_bevy::flight`, sent along by whoever launches (wiki audio.md "Flights"). A shot finds it as it finds `sf.combat.projectile`. A stick,
  a bounce, a drop and a break all sound once; a body hit is hit feel's; a flight that expires, falls to the cap or is cleared only ends its
  loop. The shipped `flight_sounds.ron` names no sound yet: they are picked by ear on an install. Not built: the sounds of flying spells.

**Start values for the bow (guesses to tune; decided by the agents, owner to confirm):** arrow `gravity_scale` 0.35 (slider 0.1-1; OpenMW 0.1), `floor` 0.35
for damage and speed, `move_scale` 0.6 while drawn. Speed: Morrowind's GMSTs when present, else about 50 m/s at full draw (3600 units/s, our conversion).
Gravity and floor come from a secondary source, a Skyrim reimplementation (github.com/Ggargur/skyforge/pull/128, opened 2026-12-24: 3600 units/s, gravity 0.35 read from the game's
data, 35 % damage at the least draw); no statement by the developers was found. A second one (github.com/jjgroenendijk/opensky/pull/2374, same day)
has a weak shot also fall faster: speed 0.2 + 0.8 x power, gravity from 1.75 down to the arrow's own. Ours falls alike at every draw.

- **Draw / charge**: as built above; released before `min`: no shot, ammo kept. `Dodge` or sheathing cancels the draw. `Guard` does not: it will aim (S4).
- **Muzzle**: the release socket's baked track at the release tick (deterministic, like blades), never the evaluated pose.
- **Aim**: the core reads one aim direction from the command: `Command.aim: Option<WorldPos>` (new input field, C8b), the
  point to hit; direction = point − muzzle; `None` = `view`. The profile (`sf_action_bevy` / `sf_camera_bevy`, never
  `sf_combat`) fills it:
  - **third person, locked**: the lock target's core shape, led by the lead solver (C8e) × `aim.lock_lead_frac`;
  - **third person, over the shoulder** (aim held or drawing unlocked): shoulder camera + reticle; the point is a camera
    trace (`ProbeQuery::ray` from the camera through the reticle, `aim.trace_max_m`), so the muzzle shoots at what the
    reticle covers (camera-to-focus; Lyra differs: its trace starts on the camera ray at the weapon's depth and does not go from muzzle to hit point, secondary source github.com/readyplayerme/Lyra-Sample `LyraGameplayAbility_RangedWeapon.cpp`); a point closer than `aim.min_point_m` falls back to the camera direction;
  - **first person**: the same camera trace from the crosshair.
- **Moving while drawing** (owner Q3): `MoveSpec.move_scale` multiplies locomotion while the upper-body move runs (bows and
  small spells `draw.walk_scale`; big spells 0 = rooted); below 1 the gait caps at walk (no run, no sprint), the rule
  and its `sf_action` home in combat.md "Consumables mid-fight (C32)", which builds the field first.
- **Ammo** is the adapter's: `can_start` refuses without ammo (combat.md rules seam), `Released { owner, move_key, tick }`
  tells the adapter to spend one; ammo damage and on-strike enchantments come from its rules at resolve and its `payload`.

## Area and Beam (C8c)

### C8c, bursts of flying spells (2026-12-22, by the agents, owner to confirm): built, behind `magic.bolt.enabled` (off), never seen

**Built:** `sf_combat/src/area.rs` (`reach`, `lifted`, `clear`), `sf_combat_bevy/src/projectile.rs`, `mw_rpg_bevy/src/cast/bolts.rs`. Exact headless tests only.
All of it (decided by the agents, owner to confirm):
- **Asked for at the launch:** `Launch::burst_m`, one radius (a spell's: its farthest entry's). A flight that ends on a character or the world answers in the same
  message, `ProjectileEnded::reached`: entity, id and distance of everyone else in it, from the very targets of that tick. No second request, no second token;
  any launcher (an arrow) can use it. A nova or a ground area will call `area::reach` with its own targets.
- **In reach:** nearest point of the hurt shape within the radius of the sphere's centre at impact, an open i-frame spares, by `CharacterId`. Past
  `combat.delivery.area.max_candidates` (32) the **nearest** stay, before the rays, so it bounds their number.
- **Line of sight:** `combat.delivery.area.los` (on), one ray to the core (middle of the body capsule) from `.area.los_lift_m` (0.3) off what was struck, along its
  normal (`Ended::normal`; off a body: back along the flight), half way to anything nearer. OpenMW has none: its bursts go through walls. We follow the plan below.
- **Entries:** the body hit gets every entry once, whatever its area; everyone else those with `area > 0` whose own radius reaches them, in full: no falloff
  function, nothing would use it. As OpenMW's `explodeSpell` (`apps/openmw/mwmechanics/spellcasting.cpp:41-141`, ca5e2576), which measures to the feet.
- **The caster is hit by its own burst** (`magic.bolt.burst_hits_caster`, on): the "Friendly fire" table below (owner Q4). OpenMW and Morrowind spare it: off.
- **Expired in the air, or cleared: no burst.** OpenMW's bolts have no lifetime; one that leaves the processing range is removed without one
  (`mwworld/projectilemanager.cpp` `cleanupMagicBolt`). It does burst on water, which we do not yet.
- `area` is in metres: `mw_effects::map_effects` converts the record's feet (`FOOT_M` 0.3048; OpenMW rounds up to 22 units, 3 % more).
- Known: rolls go by an entry's place in what is landed, so with a magnitude range a bystander's entry can roll differently from the body hit's. OpenMW rolls per target.

Not built: `AreaSpec` as a record, `AtPoint`, `OnSelf`, `Contact`s of an area (combat damage), beams, the burst's look and sound, areas of touch spells. The plan:

- **Area** `AreaSpec { radius, falloff: None | Linear { inner } | Smooth { inner }, los: bool, hits_owner: bool, row:
  HitPayload, placement: AtImpact | AtPoint { range_max } | OnSelf }`. `AtImpact` = a projectile's `Burst`; `AtPoint` =
  ground reticle: the aim point clamped to `range_max` (no hit inside it: a down ray at the clamped point); `OnSelf` = nova.
- **Overlap**: candidates whose `ShapeSet.bound` lies within `radius` of the centre, capped at `area.max_candidates`, sorted
  by `CharacterId` (effects.md "Area"); `d` = distance to the nearest posed hurt shape; with `los`, a `ProbeQuery::ray` over
  `STATIC | TERRAIN | PROP` from the centre lifted `area.los_lift_m` to the target's core shape must be clear.
  `falloff(u = d / radius)`: None 1; Linear 1 up to `inner`, then `1 − s` with `s = (u − inner) / (1 − inner)`; Smooth `1 − s²(3 − 2s)`. Each passing
  candidate gets one `Contact { source: Area, strength: falloff }`; i-frames and guard (direction from the centre) apply.
- **Beam** `BeamSpec { range_m, radius, rate_hz, row }`: while its hold move runs, every `60 / rate_hz` ticks (phase from
  the move start) one `ProbeQuery::sphere` along the aim plus the hurt-shape test (as a zero-time projectile); first hit
  makes a contact; `BeamPulse { owner, tick }` lets the content charge its pool per pulse and end the beam (a `Cancel`).

## Cast action (C8d)

- **Clips**: upper-body `cast.<sheet>.<move>` over locomotion (as draw/sheathe), timed on the action clock; Morrowind's
  `SpellCast` groups (target, touch, self) are the adapter's slots. New class `ActionClass::Cast` (sf_action vocabulary,
  C8d); the key and the readied-spell stance are effects A5b's.
- **Release tick** (the cast move's release window): touch spells first resolve their target (a `touch.reach_m` sphere
  probe along the aim against hurt shapes), then the shell queues `EffectOp::Cast { source, target, rolls }` (A5a host
  path). The same tick, `EffectSystems` (after combat) answers: self entries land; `Touch { target, delivery }` lands on
  the touch target; `EffectRequest::Launch(Delivery)` comes to `sf_combat_bevy`, which asks the content
  `launch_spec(&Delivery) -> Option<LaunchSpec { projectile: Option<ProjectileKey>, area: Option<AreaKey>, beam:
  Option<BeamKey> }>` and spawns at the next tick's `Delivery` set from the stored release muzzle and aim (one tick of
  latency, effects.md "answers return as ops next tick"). `CastFailed` (fizzle) spawns nothing.
- **Small vs big** (owner Q3): `MoveSpec.move_scale` (small `cast.small_walk_scale`, big 0); which spells are big is the
  adapter's (combat-adapter.md, C0d).
- **Interruption**: the cast move's windup carries `Armor(scale)` (cast armour, combat.md "Poise"); a poise break inside it
  cancels the cast before release: no `Cast` op, no cost (DD2: stagger interrupts the chant; not sourced); after release it is spent.

## The effects contract (`EffectRequest::Launch`)

As built in `sf_effects` (E3): `EffectRequest::Launch(Delivery { source, class, caster, entries, rolls })` carries the
cast's target-range entries; `Delivery::inflict()` makes the `EffectOp::Inflict` for one target.
- **Flight is combat's**: the `Delivery` rides `Projectile.payload` (or the area or beam) until it lands; effects never
  move anything.
- **When `Inflict` runs**: once per target whose contact has `Outcome.deliver` (new field: default `landed && !parried
  && !guarded`; the rules may override, e.g. classic spells ignore guards). Queued as an `EffectCommand` in the contact's
  tick; `EffectSystems` run after combat, so it lands that tick.
- **Areas**: entries with `area > 0` land on the area's passing candidates within that entry's own radius (effects.md
  "Area": candidates sorted by stable id). **Falloff scales the combat packet only** (`Contact.strength`); effect entries
  land at their rolled magnitude (OpenMW behaviour). A magnitude scale on `Inflict` is E5's to add if content wants it.
- **Buildup**: `Outcome.buildup` goes out as `(target, status, amount, credit)` (combat.md "Damage packet"); projectile
  credit = its owner.
- **Reflect**: effects' `Reflected` re-inflicts on the caster directly; no projectile flies back (OpenMW). On-strike
  enchanted ammo: `ItemCast::OnStrike` from the landed outcome (E5).

## Friendly fire (owner Q4)

Per-source policy data, `FriendlyFire { spare_allies, spare_owner }`; `Contact.defender_state.allied` is filled by the
content (companions, faction, party) like `unaware`; a spared contact is skipped before i-frames, the pair stays unspent
(a blade or arrow passes through).

| Source | Allies | Owner |
|---|---|---|
| `Sweep`, `Cone` (melee) | spared | n/a |
| `Projectile`, `Beam` | hit | spared for `owner_grace_s`, then hit (bounces) |
| `Area` (explosions, fire) | hit | hit (`hits_owner`, default on) |
| `Environment` | hit | hit |

**Co-op switch** `combat.delivery.coop_friendly_fire` (host setting, default off, owner Q4): off skips every contact whose
attacker and defender are both players; Environment still hurts, but a player's credit on another player is dropped.
Classic content may set melee `spare_allies: false`.

## Ranged fighters (C8e)

**As built, framework part** (S8 slices 1-2, 2026-12-22; decided by the agents, owner to confirm; never seen):
- **Switch**: a fighter shoots only with a `sf_combat_bevy::npc_shot::Launcher` (the host's: speed, gravity, drag, life, muzzle height)
  and a tactics row whose move has a `draw`; either missing, nothing changes. The launcher gone in mid-draw drops the draw.
- **Shot**: always full strength: held to `full` + `settle_s`, then the release edge. `Command.aim` is written on every tick of
  draw and loose; a target that dies or is lost during the draw ends it, during the loose the shot flies where it was aimed.
- **Token**: held from the press to the tick the shot leaves; a draw broken off gives it back at once; none is asked for in a
  reload. A row's `chain` back to its draw shoots on under one token (`max_chain`), unless the draw reloads.
- **Place**: it stands where it is, `band_margin_m` inside the row's `band` (which a shooting row must have): nearer backs off, further
  closes in, waiting or not. Out of the solver's reach it closes in. It stands still while it draws.
- **Aim**: `sf_combat::lead` at the middle of the body as `Seen` shows it late, moved on by the delay, plus `shot_error`: uniform
  within C6c's magnitude, sideways and up, one roll per draw; its size follows the target's speed.
- **Read by others**: a draw, and a loose until its shot leaves, is `TargetPhase::Casting`, then `Recovery`; no `Swing`.
- **In the game, first part** (S8 slice 3, 2026-12-22; decided by the agents, owner to confirm; never seen): behind `mw.combat.ranged.npc.enabled` (off;
  needs `combat.ranged.enabled`). `mw_player_bevy/src/fighter_arms.rs` gives a fighter the class of the weapon it holds when that class has a
  sheet of its own and a file `combat/tactics/<sheet>.ron`; a launcher also needs a `Quiver { ammo, left }` that fits. Else the sword's sheet, as before.
  - `mw_rpg_bevy/src/shot.rs` serves player and fighters: the shooter's own stats, an NPC's piece from its quiver, never the player's pack.
  - **Out of arrows**: "Hand to hand" below. The quiver outlives a demotion. For somebody placed in the world it counts what
    their store holds, so it is saved and the corpse has what was not shot (2026-12-23); a level's sparring partner has only the quiver.
  - **Skill**: `bow.ron` and `crossbow.ron` leave it to `combat.npc.skill.default` (0.5): +-3 degrees on a standing target, about 0.8 m at 15 m.
  - **Scene** `level-archer` (CB-28): a level's spawn point says what its sparring partner `carries`.
  - **People of the world** (S8 slice 5, 2026-12-23; decided by the agents, owner to confirm; never seen; behind the same two switches):
    what the host gave a person to hold, else the roll its body is dressed from, decides its class; `Quiver` = that roll's real
    count of the best fitting ammunition, or of the thrown weapon. Rolled once, when it begins to fight: demotion gives nothing back,
    nor does streaming out and in. `AiCombatReach` makes the AI's ring the band's far edge less `band_margin_m` (bow
    29 m): there a walker becomes a fighter. Gone when the quiver is empty or a switch goes off. Melee people have none, as before.
    `tactics/thrown.ron`: 3 to 14 m, 2 s between throws (guesses).
  - **The weapon shows** (S8 slice 5, first part, 2026-12-23; decided by the agents, owner to confirm; never seen; no switch, melee and
    creatures too): in the hand from a fighter's first target to its demotion, a corpse keeps it. No draw clip plays yet.
- **Line** (S8 slice 4, 2026-12-23; decided by the agents, owner to confirm; never seen): `sf_combat_bevy/src/shot_line.rs`, run by
  `SfProjectilePlugin`, writes `ShotLine { to, world, ally }` every `los_every_ticks`, staggered by id. Straight from muzzle to core, as
  thick as the shot; allies are the very bodies a flight can hit, bystanders too. No line known or not clear: no draw, it comes closer.
  Blocked in the draw it holds on up to `lost_hold_s` (1 s): behind the world it then shoots where it last aimed with a clear line, behind
  an ally it dodges out to one side, arrow kept. Without the breath for a dodge the draw lapses. Accepted: what steps in is noticed up
  to 6 ticks late, and in the loose (0.1 to 0.2 s) not at all; at the near edge of its band a blocked archer stands (no slots, AI36).
- **Hand to hand** (S8 slice 6, 2026-12-23; decided by the agents, owner to confirm; never seen; behind the same two switches), `fighter_arms.rs`:
  - **When**: nothing left it can shoot; or its target nearer than `mw.combat.ranged.npc.melee_m` (3 m) for `.melee_s` (1.5 s). Back to the
    launcher, with something left to shoot, once the target has been beyond the band's near edge + `band_margin_m` (bow 7 m, never
    less than `melee_m` + that margin) for as long, or is gone. Never in a move of its sheet. All guesses: OpenMW compares the
    weapons' ratings and counts a launcher as ranged only while the enemy is out of its own reach (`weaponpriority.cpp:47-58`, ca5e2576).
  - **What**: the best weapon of its record's roll that does not shoot, and a shield if a hand is free; else bare hands. A sparring partner: bare hands.
  - **How**: `EquippedHeld` on its character, as the player's equipment, so look, blade and numbers follow; taken off, the record's own look is
    back. `PutAway` remembers the launcher. The AI's ring follows what is in its hand, so it changes only with the weapon.
  - **After**: demotion gives the launcher back; a corpse holds what it held last. Accepted: a light it carries stays, but dusk in
    the middle of such a fight lights none; a searched corpse shows its record's weapon.

- **Band**: ranged picker rows (combat-npc.md "Move picker") use `band: (min_m, max_m)` from the projectile's reach
  envelope; inside `min_m` the row is illegal and the fighter backs off (`Wait { ring_m: min_m + ring_margin_m }`) or a
  melee row wins.
- **Pool**: bows, thrown weapons and bolt spells share `TokenKind::Ranged`; bursts with `radius >= big_area_m`, beams and
  charged shots take `Charged`. Reason: the cap limits incoming threats per target, and to the defender an arrow and a
  fire bolt are the same threat (dodge or block a projectile); separate pools would let a mixed group double the volleys.
- **LOS**: a ray from the muzzle to the target's core every `ranged.los_every_ticks` (staggered by id); none, or an ally's
  bound within `ranged.ally_clear_m` of the line, makes the row illegal (`Close`: AI15/AI36 find a slot with a view).
- **Lead solver** `lead::solve(muzzle, speed, g, drag, target_pos, target_vel) -> Option<(dir, t)>`: `t` from distance
  over speed, aim point `target + v t`, low-arc launch angle in closed form, then `ranged.lead_iters` corrections of `t`
  with our own integrator (drag); `None` = out of range (`Close`). NPCs read target position and velocity from the C6c
  delayed `TargetTrace`, lead by `lerp(ranged.lead_min_frac, 1, skill)` and add the C6c aim error, so a fast strafe still
  beats a poor archer. The result is the command's `aim`, like a player's.

## Prop targets (C14)

Projectiles, bursts and sweeps that hit a `PROP` body (`GroundHit.body`) make a prop contact: material × damage type →
prop damage and break stages is the adapter's table (interaction IN1); impulses go through `sf_physics` on the host.
Designed in C14, not here.

## Data model and interfaces

- Hit row: `source` as above; `MoveSpec { …, draw: Option<Draw>, move_scale: f32 /* 1 */ }`; window kind `Release`.
- `Contact.defender_state.allied: bool`; `Outcome.deliver: bool`; `Command.aim: Option<WorldPos>`; `ActionClass::Cast`.
- Content records: `ProjectileSpec`, `AreaSpec`, `BeamSpec` (RON, patchable), keyed `ProjectileKey`, `AreaKey`, `BeamKey`.
- Host state: `ProjectileSet`, `Struck` (flights whose hit is awaited; `StuckSet` is not built), `BeamRun { owner, spec, start, next_pulse }`, `PendingLaunch { delivery,
  muzzle, aim, tick }`.
- Functions: `delivery::step(&DeliveryCtx, &mut ProjectileSet, &mut StuckSet, probe: &dyn GroundProbe, shapes:
  &PosedShapes, out: &mut DeliveryOut)`, `delivery::area(&AreaSpec, centre, …) -> SmallVec<[Contact; 8]>`,
  `delivery::beam_pulse(…)`, `lead::solve(…)`; `DeliveryOut { contacts, spawned, ended, stuck_ended, pulses }`.
- Hooks (content): `launch_spec(&Delivery)`, `allied(a, b)` (fills the flag), surface table in `ProjectileSpec`.

## Tunables (`combat.delivery.*`, net `Gameplay` unless noted)

All `Guess` unless noted; projectile speeds, drag, radii and areas are content data on the specs.
- Projectiles: `.projectile.max_live` (count, 16-1024, 256), `.projectile.max_lodged` (in bodies; count, 0-1024, 128),
  `.projectile.max_lodged_per_body` (count, 0-64, 8), net `Presentation`: `.projectile.lodge_off_axis` (x a limb's radius, 0-0.9, 0.5), `.projectile.lodge_flesh_m` (m, 0.01-0.5, 0.05); `.projectile.owner_grace_s`
  (s, 0-0.5, 0.1).
- Moving: `.draw.walk_scale` (×, 0.2-1, 0.5; Owner 2026-11-26 Q3 for "slowed", value Guess), `.cast.small_walk_scale` (×,
  0.2-1, 0.6).
- Aim (net `Presentation`, input side): `.aim.lock_lead_frac` (0-1, 1), `.aim.trace_max_m` (m, 50-500, 200),
  `.aim.min_point_m` (m, 0-5, 1.5).
- Area and beam: `.area.los` (bool, true), `.area.los_lift_m` (m, 0-1, 0.3), `.area.max_candidates` (count, 8-128, 32), `.touch.reach_m` (m, 0.5-3,
  1.5), `.beam.rate_hz` (Hz, 2-30, 10; specs may override).
- Ranged AI: `.ranged.los_every_ticks` (ticks, 1-30, 6), `.ranged.lead_iters` (count, 1-5, 3), `.ranged.lead_min_frac` (0-1,
  0.3), `.ranged.ally_clear_m` (m, 0-2, 0.4), `.ranged.lost_hold_s` (s, 0-5, 1), `.ranged.big_area_m` (m, 1-10, 4).
- `.coop_friendly_fire` (bool, false; Owner 2026-11-26 Q4).

## Net / co-op

Projectiles, stuck sets, beams, areas, contacts and fates are host state (decision 15); not attacker-claimed. Clients
predict their own draw, cast clip and release (own move starts, combat.md "Co-op") and spawn a cosmetic copy at their
release, matched to the host's `ProjectileSpawned` by `(owner, release tick)`; other actors' copies start from the spawn
event, fast-forwarded by the tick difference. Copies run the same integrator and stop visually on local static geometry,
never make contacts, and end on `ProjectileEnded`. Fast-forwarding a client-fired projectile on the host (Overwatch-style,
capped) is net.md "Hit authority"'s call (C0e).

## Budgets (High, target laptop; all Guess until C8a's `#[ignore = "measurement"]` tests)

Per fixed tick: typical fight 8 live projectiles ≈ 0.02 ms; stress 64 live × (one sphere cast ~3 µs + bound scan of 150
fighters + 1-2 narrowphase sets) ≈ 0.25 ms; an area burst with 32 candidates and LOS rays ≈ 0.06 ms once; a beam pulse
< 0.01 ms. Over 0.1 ms in the bound scan → a uniform grid. Stuck projectiles cost only their visuals (instanced, render lane).

## Tests

Exact, Bevy-free (`sf_combat`), synthetic fixtures; probe = `StaticWorld` oracle (physics.md):
- **No tunnelling**: 100 m/s and 300 m/s at a 2 cm-thick wall and a 5 cm limb capsule, 1 000 seeded offsets: every one
  hits on the right tick, the touch point within radius + 1 mm.
- **Integrator**: gravity-only arc matches the closed form within 1 mm at 50 m; drag halves speed at the expected tick.
- **Stuck arrow persists**: joint anchor follows the posed shape over 300 ticks and after death (ragdoll pose); world anchor
  outlives `life_s`; cap evicts the oldest; cell unload ends it.
- **Fate**: i-frames → `passed` and a wall hit behind; guarded → `on_block`; surface table picks Stick vs Break; `Burst`
  makes exactly one area.
- **Falloff**: Linear `inner` 0.5, radius 4: d = 1 → 1, d = 3 → 0.5, d = 4 → 0; Smooth at d = 3 → 0.5; LOS blocked by a wall
  → no contact; candidates in id order.
- **FF matrix**: every source × {ally, owner in grace, owner after grace, co-op player with switch off/on} gives the table.
- **Charge release**: release at `min_s` → strength 0, at `full_s` and later → 1, before `min_s` → no projectile, ammo event
  not sent; muzzle = baked socket at the release tick.
- **Cast**: poise break in cast armour → no `Cast` op; release → `Launch` → projectile next tick → `Inflict` on hit, same
  tick as the contact; fizzle → nothing spawned.
- **Lead**: a target at constant velocity is hit by a perfect-skill shot (no error) at 10-60 m; out of range → `None`.
- **Determinism**: shuffled spawn order within a tick → identical `ProjectileSet` bytes; serde round trip.

## Reuse check

Bevy 0.20: no projectile, ballistics or delivery system (gameplay is ours; Bevy gives `FixedUpdate` and messages).
Crates (crates.io 2026-11-26): `bevy_ballistics` 0.1.0 (Avian 0.7, Bevy 0.19, 2026-07: Avian rigid bodies, our one-physics
rule rejects it); `bevy_ballistic` 0.8.0 (MIT, `bevy_math` ^0.20, 2026-10-19: launch-angle math only, no drag or moving
target; its formula is the textbook one we reuse, no dependency for ~40 lines); `bevy_diesel` 0.2.0 (ability framework,
Bevy 0.19); `ballistics-engine` 0.50.1 (firearm ballistics, heavy deps, not a game delivery layer). `bevy_rapier3d`: not
used; we query our own `sf_physics` world (`PhysicsProbe`, rapier3d 0.36.1), which the movers, activation and crosshair
already share. So: our own Bevy-free module in `sf_combat`, on existing query and hurt-shape primitives.

## Industry comparison

| Technique | Industry | Ours |
|---|---|---|
| Delivery × effect | Skyrim CK: delivery Self / Contact / Aimed / Target Actor / Target Location; projectile types Missile, Lobber, Beam, Flame, Cone, Arrow [CK] (not sourced); ER, DD2 the same split (not sourced) | match (`Sweep/Cone` touch, `Projectile`, `Beam`, `Area` at impact, point or self; effects separate) |
| Projectile movement | UE `UProjectileMovementComponent`: speed, gravity scale, bounce, homing, sub-stepped sweeps of its collider [Epic] | match (one exact segment per fixed tick); homing behind (open) |
| Ability carries the effect | UE GAS: ability spawns a projectile holding a `GameplayEffectSpec`, applied on hit [Epic] | match (`Delivery` payload, `Inflict` on landing) |
| Camera-to-focus aim | UE Lyra ranged weapons trace along the camera ray from the weapon's depth, not from muzzle to hit point (readyplayerme/Lyra-Sample, secondary, opened 2026-12-24) | match (over-shoulder, 1P) |
| Stuck arrows | Skyrim: arrows stick in actors and world, recoverable (not sourced) | match (bone anchors, caps; recovery adapter's) |
| Cast over locomotion, interrupt | ER, Skyrim: upper-body casts, slowed; DD2: stagger breaks the chant (not sourced) | match (owner Q3; cast armour) |
| Morrowind reference | OpenMW `apps/openmw/mwworld/projectilemanager.cpp`: magic bolts (speed from `fTargetSpellMaxSpeed`) and fired/thrown projectiles, whose speeds come from `apps/openmw/mwrender/weaponanimation.cpp` `releaseArrow` (`fProjectileMinSpeed`/`MaxSpeed`, `fThrownWeapon*`); read at ca5e2576, 2026-12-24 | match for the classic mapping (adapter, cite file + commit at C8a; effects.md pins `ca5e2576`) |
| AI lead | Doom/Halo-style lead with accuracy by skill and target speed (not sourced) | match (delayed trace, C6c error) |

## Build plan

Rows, depends and verification: combat roadmap Stage 5 and C14 in Stage 6.
- **C8a** projectiles (state, integrator, segment vs hurt shapes and `PhysicsProbe`, fates, stuck set, events), after S5.
- **C8b** ranged sheet (draw, `Release`, `move_scale`, `Command.aim`, the three aim profiles, ammo events).
- **C8c** areas (placement, falloff, LOS) and beams (pulses).
- **C8d** cast action (`ActionClass::Cast`, cast clips, release → `Cast` → `Launch` → C8a/C8c, cast armour), after A5b.
- **C8e** ranged fighters (band, shared `Ranged` pool, LOS, lead solver).
- **C14** prop targets in sweeps and projectiles (adapter material × damage type table).

## Open questions

1. Homing and piercing projectiles (Skyrim-style seekers, ER piercing bolts; not sourced): fields on `ProjectileSpec` when content asks.
2. Deflecting projectiles with a parry (Sekiro; not sourced): projectile rows default `NoParry`; a deflect fate later.
3. Saving stuck and flying projectiles: not saved (dropped on load, Skyrim resets cells; not sourced); revisit if players complain.
4. Magnitude falloff for area effects: needs an `Inflict` scale in `sf_effects` (E5), not taken by default (OpenMW).
5. Which Morrowind spells are "big" (rooted), ammo recovery chance, bolt speeds per school: C0d (combat-adapter.md).
6. Host fast-forward of client-fired projectiles and its cap: C0e (net.md "Hit authority").
   Answered 2026-11-26 (C0e): fast-forward by the client's half RTT, capped at `net.combat.projectile_ff_max_ms` (150 ms,
   Guess); net.md "Hit authority".
