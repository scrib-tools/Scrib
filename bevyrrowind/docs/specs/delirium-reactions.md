# Body reactions on Delirium (Delirium v2)

Delirium is the whole physical body-reaction system: every weapon blow pushes the struck body through Delirium's own hit
pipeline, the body stays on Delirium's partial ragdoll until Delirium's own hard-hit threshold, then a full takeover, on real
world collision. Replaces the tier-gated stagger "tint" layer (`superfargoth/docs/specs/physics-tint.md`: its framework seam stands, its combat tiers are replaced; BG-175, CB-21 FAIL).
System row: `docs/SYSTEMS.md` "Physics, ragdolls, cloth"; wiki `docs/wiki/engine/physics.md`; ledger `docs/ledger/physics.md`;
roadmap 3.2 (stage "Delirium v2", `bevyrrowind/docs/ROADMAP.md`). Research base: `bevyrrowind/docs/research/delirium-upstream-2026-12-02.md`
(capability inventory, gap table #1-#16), verified against the code 2026-12-03 (corrections below).

## Owner decisions (DECISIONS 2026-12-03)

- Delirium "with all bells and whistles", the way Delirium itself is built to be used; tracks upstream PVCPC/delirium-physics.
- Push: authored, data-driven, from the attacker's abilities, the weapon's data and the defender's footing; never physical
  momentum, never Rapier contact impulses; swing speed is animation and never drives the push.
- Partial ragdoll until `Partial::hit`'s hard hit (`HARD_HIT`), then the full takeover. The player's own partial ragdoll while it
  keeps control waits for AN42 (cost + feel).
- Never: learned nets (`walk.net`, `getup.net`, `learned.rs`), GTA IV clips or data, RDR2 bodies. Dismemberment, creature ragdolls:
  out of scope.

## Reuse check

1. **Bevy 0.20** has no active ragdoll, balance controller or hit-reaction behaviour (wiki `bevy/`); physics is Avian/Rapier
   territory and neither ships a balancer or protective behaviours.
2. **Crates:** Delirium (GPL-3.0-only, a Rust port of NaturalMotion's behaviour set on Bevy 0.20 maths) is the one maintained
   active-ragdoll engine with a behaviour library (55 messages, `docs/modding.md` upstream). Already adopted (owner 2026-10-26).
3. **Our own code** stays glue: pose mapping, pooling, host systems, the push formula (game rules), world triangles query.

What Delirium itself provides and we now use as it is meant: `Partial` (`partial.rs`: legs keyframed from the clip, upper body
held by `Hold ub` = `STUMBLE_HOLD`, `hit(ns)` breaks at `HARD_HIT`), the SDK's push path (`nm_agent_apply_impulse`: the impulse at
the part, then `partial_hit(|impulse|)`), the SDK's melee answer (`nm_agent_task_melee_hit`: push, then 70 % `task_flinch` with the
`MELEE` set, else `task_balance`), the stand-in task settings (`taskparams-own.txt`). Read in our fork `no-game-0.9.3`
(`crates/delirium-sdk/src/lib.rs` 1780-1806, 2235-2306, 2948-2965; `crates/delirium/src/partial.rs`).

## Industry comparison (sourced 2026-12-03)

| Topic | Shipped practice (source) | Ours |
|---|---|---|
| Behaviour-driven reactions | Rockstar: Euphoria "to enhance the physics-based reactions of both humans and animals" (Phil Hooker, RDR2; https://wccftech.com/rockstar-euphoria-evolved-rdr2/amp/); Euphoria runs "fast simulations of the game character's actual motor control, muscles and biomechanics" (GTA IV, https://www.gamedeveloper.com/pc/product-i-grand-theft-auto-iv-i-using-naturalmotion-s-euphoria); characters "use sensors to get information about the environment" (https://www.psu.com/news/psu-interviews-naturalmotion/) | Delirium's balancer, flinch and balance tasks answer every blow; world collision (slice D3) gives it the environment |
| Partial ragdoll on a hit | UE5: "physics blend weight controls how much influence the Physics Asset will have"; its "Hit-Based Reaction" workflow raises the struck bone's simulation to 1 and blends back (https://dev.epicgames.com/documentation/en-us/unreal-engine/physics-driven-animation-in-unreal-engine); EA GDC 2018 "driven ragdolls that are able to follow animation and react believably to interactions" (https://gdcvault.com/play/1025210/Physics-Driven-Ragdolls-and-Animation, abstract) | `Partial::Legs`: the clip owns legs and root motion, the upper body is held toward the clip and gives along the push |
| Push strength is authored data | GTA IV `weaponinfo.xml` per-weapon `<physics force=…>` (pistol 50, sniper 100; https://gta.wiki/w/WeaponInfo.xml/GTAIV); GTA V `weapons.meta` `ForceHitPed`: "the amount of 'push' that will be applied to NPCs" (https://github-wiki-see.page/m/5mods/tutorials/wiki/Basic-Editing-of-Weapons.meta); Delirium's own table `WEAPONS_DEFAULT` 25-90 N s (SDK, our fork) | `mw_combat::push`: a data formula, weights as tunables |
| Ragdoll on the real world | Euphoria's environment sensing (above); everything else unsourced in this run (logged as a gap) | D4: each body's own collision world holds the static triangles around it (a 6 m patch, taken again as it moves) |

Gap kept open (`superfargoth/docs/specs/industry-audit.md`): no fetched source yet for the standard static-geometry query radius
around a ragdoll; Delirium's own docs recommend triangles within ~15 m (`docs/modding.md` line 439 upstream), for one world shared by a
street of walkers. D4 sized ours from our own travel and cost measurements instead (below).

## Design

### D1 Engine pin (done 2026-12-03)

Our fork `lihogloglo/delirium-physics-no-game`, branch `no-game-0.9.3` = upstream 0.9.3 `23aea85` + the no-game stand-ins
(`unlock_own`, SDK `nm_unlock_own`/`nm_own_character`, character, task settings). The stand-in table is renumbered by
`tools/no-game/renumber_kv.py` there: each 0.7.0 slot is matched to the identical `kv.map` record of 0.9.3 (same number, same place
in the program), so the move is exact, not aligned from source lines (the audit's estimate "+1 after ~70, five +6" was right in kind;
the exact map: +1 from 69, +2..+9 past 577, one slot moved from 1093 to 578). Slots new in 0.9.3 that only `Rules::Rdr2` reads
(580, 582, 583, 586) stay unset; the default `Rules::Gta4` never reads them. Test: `mw_delirium` `sim::tests` (HARD_HIT 50, the
upper-body hold 14, the stumble time 0.8 read from their 0.9.3 slots). Vendored engine `bevyrrowind/vendor/delirium` = that branch's
`crates/delirium` (manifest widened to Bevy 0.20.x only). Only API break met: `Agent::step_group` gained `extra`.

### D2 The push (`mw_combat::push`, framework carries `sf_combat::Outcome::push`)

The rules compute the push like damage, per landed contact; the framework only carries it (`Outcome::push` ->
`CombatEvent::HitLanded::push` -> `sf_combat_bevy::HitLanded::push`, N s; `StandardRules` models none: 0). Morrowind's modern rules:

`push = base × (mv × charge) × weapon × attacker / footing`, clamped to `[0, max]`:
- `mv × charge`: the move row's motion value and the swing's strength (sheet data: heavies push more);
- `weapon`: `ModernParams::poise_mult` (weight against the reference weight ^ exponent, swing type, blunt): the weapon's own data;
  1 until attack stats are wired (C3: no gameplay equipment source yet, `mw_player_bevy::defense` "Not yet");
- `attacker`: `(Strength / ref)^str_exp × skill^skill_exp` (`skill`: the hit chance's attack term over an average one's, 81.25);
- `footing` (defender): `(Agility / ref)^agi_exp × (tired + (1 - tired) × stamina share)`, at least 0.1. Agility and low reserves
  are Delirium's own inputs for a weak reaction (`nm::balance_set(agility, health, ..)`, `weapon_set(w, agility)`).

Strength and Agility reach the rules as `CombatStats::body` (`mw_player_bevy::defense`, modified values from the sheet); the
stamina share is the defender fighter's pool at the contact. Tunables `mw.combat.push.*` (base 35, max 120, ref 50, exponents
1 / 0.5 / 0.5, tired 0.6; all Guess): a light (mv 1.0) from an average attacker is 35 N s, under Delirium's `HARD_HIT` 50 (a stagger of
the upper body); a heavy (mv 1.8) is 63 (the full takeover); a Strength-100 attacker doubles it. The modern rules' tunables are now
rebuilt from the store (`mw_player_bevy::combat::read_tunables`; they were declared but never read before).

### D3 Every hit on Delirium's partial ragdoll

- `mw_player_bevy::hit_tint`: every landed, not held, reaction-tier blow (Additive, Small, Medium, Large) with a push asks for a
  `Stagger` tint carrying `push × mw.tint.hit.scale` at the hit point along the blow, intensity 1. Knockdowns and deaths stay the full
  takeover's (BG-168 path). Scale 0 = no request: the reaction clip alone (the owner's A/B arm). Never the player (AN42).
- `mw_delirium_bevy::tint` (provider): the blow is Delirium's `applyImpulse` on the nearest part (`TintAgent::hit`: impulse, then
  `Partial::hit(|impulse|)`), at Delirium's own upper-body hold (a `Stagger` never dips it). Every body breaks on Delirium's rule
  (HARD_HIT, the head drifting off the clip): `Knocked`/`Stumbled`/`Fell` promote to the full takeover, which starts from the shown
  pose, pushes the same blow again (the partial agent's momentum does not cross over) and answers with Delirium's melee response
  (`Takeover::melee`: `Rules::flinch_share` 0.7 flinch task `MELEE`, else balance task, head toward 2 m back along the blow; the SDK's
  own split and heuristic). Action characters (dummies, fighters) promote too: `PhysicsHeld` holds the capsule, the hand-back places
  them where the body stands (BG-168 machinery).
- Log lines (for checks, no picture): `delirium: tint on <e> took <N> N·s on <part>`, `delirium: tint on <e> broke (<event>):
  promoted`, `hit push: <N> N·s asked on <e>`.

### D4 Real world collision (built 2026-12-04)

- Framework: `sf_physics::PhysicsWorld::static_triangles(centre, half, layers, out)` (`superfargoth/crates/sf_physics/src/near.rs`):
  the fixed bodies in `layers` whose bounds meet the box, as triangles relative to the centre, world axes, wound outward. Meshes and
  heightfields give only their triangles in the box (their BVH / grid), boxes, hulls and compounds every face; moving bodies (dynamic,
  kinematic: doors, items) never (they are D6's contacts). No ragdoll or Delirium types.
- Game core: `mw_delirium::ground` (`Patch`, `Ground`, `build`): the patch is one chunk of the body's own collision world in place of
  the flat floor (`remove_chunk` of Delirium's fixed key, `add_chunk`). `Takeover::adopt_ground` / `TintAgent::adopt_ground` take a
  world built off the frame; `Takeover::start_on` / `set_ground` load in place (tests). On the real ground a takeover's floor is the
  ground under the pelvis, followed every step (its fall detection, the frame's height, the hand-back's placement); a tint's floor is
  the patch's bottom (a part under it left the known world: the agent's check fails it).
- Host: `mw_delirium_bevy::ground`: at the start of a takeover or tint, the active physics world's `Layer::WORLD` triangles around
  the pelvis (query on the frame), turned into sim space, a collision world built on `AsyncComputeTaskPool` and adopted when ready
  (a frame or two: the flat floor at the ground until then); asked again once the pelvis is half a patch from the last centre. No
  physics world or an empty patch: the flat floor stays. `DeliriumStats.ground_{patches,adopted,triangles,query_us}`; log line
  `delirium: <e> on the real ground: N triangles, floor ±z m`.
- Size: patch 3 m each way, 3 m up and down (`ground::PATCH_HALF_M`, `PATCH_DEPTH_M`: capacities, `// tunables: const`, the same
  footing as the old `FLOOR_HALF_M`), recentred at half: a limb's reach (1 m) plus the recentre's latency on every side. Cost grows
  with the triangles twice: the load and every step (Delirium's contact grid has 8 m cells that each part scans; its neighbour cache
  is rebuilt per chunk change). Measured (ledger 2026-12-04): query 28 µs for ~700 triangles; load 32 µs for 512, 0.64 ms for 2 000
  (off the frame); takeover step 0.67 ms flat, 0.75 on 512 triangles, 1.05-1.26 on 2 000. Later, if dense patches show in the counters:
  hand Delirium precomputed `Face`s (`add_chunk_faces`: no neighbour search) and clip big statics to the box.
- 0.9.3's contact `edge_law` and the 0.8.0 contact fix apply as they are. Contacts are soft: under a 150 N s blow into a wall a part
  sinks up to 7.7 cm for a few steps, a landing 6 cm into the floor (Delirium's own margin, the same on its flat floor).

### Later rows (plan for a loop; ROADMAP 3.2 stage "Delirium v2")

D5 hit-specific reactions (`task_shot` for arrows and bolts, spell blasts `explosion.rs`, `upperBodyFlinch` from a guard), the
`WEAK` set from the defender's health share; D6 characters and props as contacts (`others` capsules, `Obstacle` boxes in
`Agent::step`), `playerbump.rs` shoves (copy, no `kv!` slots); D7 knockout rule (fatigue < 0: Delirium collapse until it recovers),
knockdown push = the rules' push (unify `mw.combat.knockdown.impulse_per_mv`); D8 injured / drunk / tired locomotion (`Partial`
with a lower hold, `leanInDirection`, `stumble`); D9 falls from height and ledge catches (`highFall`, `grab`; needs D4); D10
explosions, fire, shock, water (`explosion.rs`, `onfire.rs`, `electrocute`, `buoyancy`); D11 corpse drag / carry (`dragged`,
`carried`, `tether_rope`); D12 player partial ragdoll after AN42; D13 regression capture in the spirit of upstream `nm_scene_save`.

## Tunables

| Name | Default | Unit | Source | Where |
|---|---|---|---|---|
| `mw.combat.push.base_ns` | 35 | N s | Guess (Delirium's 25-90 band, HARD_HIT 50) | `mw_combat::push` |
| `mw.combat.push.max_ns` | 120 | N s | Guess | same |
| `mw.combat.push.ref_attr` | 50 | attribute | Guess (Morrowind 0-100) | same |
| `mw.combat.push.{str,skill,agi}_exp` | 1, 0.5, 0.5 | ratio | Guess | same |
| `mw.combat.push.tired` | 0.6 | ratio | Guess | same |
| `mw.tint.hit.scale` | 1 | ratio | Guess (0 = A/B arm) | `mw_combat::tint` |
| `anim.tint.stagger.impulse_gain` (framework, 0.5) | 1 | ratio | decision: the rules' push is applied whole | base mod `bevyrrowind/base/records/tunables.ron` |
| `Rules::flinch_share` | 0.7 | ratio | Delirium SDK | `mw_delirium::takeover` (GPL crate: not in the catalog, the same gap as `Rules`/`HitRules`) |

Removed: `mw.tint.{medium,large}.{intensity,impulse_ns}` (the tier tints).

## Performance

Budget: a tint costs a balancing body's step, 0.44-0.53 ms per body per tick at 0.7.0 (ledger AN38); the cap (`anim.tint.cap`,
AN42) bounds how many at once. The real world (D4) adds to each step with the patch's triangles (D4 "Size"). Re-measured on 0.9.3: ledger `docs/ledger/physics.md` 2026-12-03. Every hit now asks, so the cap
matters more: refused requests play the framework fallback kick.

## Tests

- `mw_delirium` `sim::tests::the_stand_in_table_matches_the_engine_slots`, `tasks::tests` (stand-in melee set read).
- `mw_combat` `push::tests` (formula, abilities, override), `modern::tests::the_push_follows_abilities_and_weapon`, `tint::tests`.
- `mw_player_bevy` `hit_tint::tests` (every tier with a push asks; scale wired).
- `mw_delirium_bevy/tests/tint_hit.rs`: real skeleton, provider and pool from a written hit (reachability); D4: a knockdown 0.3 m
  from a 0.5 m step's edge (fixed boxes in the physics world) adopts its patch, lands and is placed on the lower ground; a stagger on
  the real world adopts its patch and never fails.
- D4: `sf_physics` `near_tests` (meshes, heightfields, rotated boxes, moving bodies excluded; cost), `mw_delirium` `ground::tests`
  and `takeover_real_install` `a_body_knocked_off_a_step_lands_on_the_lower_ground`, `a_body_pushed_into_a_wall_stops_at_it`,
  `ground_patch_cost` (measurement); `mw_exterior_bevy` `sparring_lab` `the_townspeople_stand_by_a_ledge_and_a_wall_the_ground_query_sees`.

## Verification (owner)

Test scene `level-sparring` (kit tab "Push": hit push scale, push per blow): CB-22 in `bevyrrowind/docs/visual-checks/combat.md`;
D4: CB-23 (the townspeople, one on a 0.4 m ledge, one before a wall).

## Corrections to the research base

- The stand-in renumbering is exact by `kv.map` record (D1), not by source-line alignment.
- `HARD_HIT` is kv80 at 0.9.3 (was kv79), `STUMBLE_HOLD` kv127 (was kv126): values unchanged (50, 14).
