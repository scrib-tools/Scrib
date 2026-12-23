> **Status, 2026-12-23** (plan for C8e; the spec `superfargoth/docs/specs/combat-delivery.md` wins). All six slices are built (1 and 2: section 9; 4 to 6: the spec, "Ranged fighters (C8e)"), never seen. Section 10 is what was open after slice 3; what is left is section 11. Line numbers of sections 1 to 8 are from 9fc88d984.

# S8 / C8e: enemies that shoot. Plan, read at 9fc88d984 (nothing compiled or run)
`SF`=superfargoth/crates, `MW`=bevyrrowind/crates, `BASE`=bevyrrowind/base. [read] = seen in code, [inferred] = check first.

## 1. An NPC's tick today
- AI drive -> `NpcEngage` + `NpcSteer` (`SF/sf_ai_bevy/src/fighter.rs:181-254`) [read]. A walker asks to be promoted only within `fight.ring_m` (`fighter.rs:223`) = its reach component + `engage_m` (`sf_ai_bevy/src/combat.rs:437`) [read].
- `promote` (`MW/mw_player_bevy/src/npc_fighters.rs`): every `NPC_` gets `PlayerCombat.sheet`, **the sword sheet, whatever it holds**; creatures their rig's. It inserts no `Wielded`, `Stance`, `ReadiedShot` or `CharacterReadiness` [read].
- `fight` (`SF/sf_combat_bevy/src/npc.rs`): delayed view, `react`, `pick`, writes the whole `Command`; `step_tokens` grants, seen by the next tick's pick [read]. Tables: `TacticsBook` by moveset; only the sword's file is loaded (`mw_player_bevy/src/combat.rs:643`, `PlayerFiles.tactics`) [read].
- **Best weapon is a bow**: `mw_actors/src/held.rs:146-188` picks bow + arrow when Marksman leads, and it is what the body holds [read]. The NPC then swings the sword sheet with it, `fit_blades` (`combat.rs:778`) refits the blade to the bow's model, and the arrows are ignored [inferred from the above].
- `defense::held_weapon` (`defense.rs:118`) reads `state.held`, which is `None` for a record's own loadout: it cannot tell what an NPC holds [read]. Use the main-hand `HeldProps` item, as `mw_actors_bevy/src/held.rs:148-151` does.
- Readiness defaults to Sheathed (`mw_actors_bevy/src/held.rs:408`); I found only the player's avatar and the dummy (`dummy.rs:279`) setting it. So a promoted NPC may fight with an **invisible weapon** [inferred: `rg CharacterReadiness` first].

## 2. Player-only today -> per actor
| Where | Now | Becomes |
|---|---|---|
| `combat.rs:835 arm`, `:927 withhold_shot` | `With<PlayerBody>` | fighters get `Wielded` at promotion; `withhold_shot` takes `Or<(With<PlayerBody>, With<NpcFighter>, With<Sparring>)>`; a body without `Stance` counts as drawn |
| `mw_rpg_bevy/src/shot.rs:147 ready` | player, `rpg.state.pc.loadout` | second arm: `Quiver` |
| `shot.rs:195 shooters`, `:201` | `With<PlayerBody>` | no filter |
| `shot.rs:214` | stats of `HOST_KEY` | the shooter's `CombatSheet.owner` -> `StatIndex`, as `defense.rs:173-176` |
| `shot.rs:217` | `Shot::of(.., player: true, ..)` | `Has<PlayerBody>`; else the difficulty scales an enemy's arrow as the player's |
| `shot.rs:243-249` | takes from the player's ammo slot | a player: that; else `Quiver.left -= 1` |
| `shot_aim.rs` | screen and lock | stays the player's; the brain fills `Command.aim` |
| `refuse`, `aiming.rs` | toast, camera | stay the player's |

`land`, `deliver`, flight and look are already per entity; the player is an `ActionBody`, so arrows hit them [read].
**Ammo**: `Quiver { ammo: RecordId, left: u32 }` on the fighter (`mw_player_bevy`), set at promotion from the same `LevelledSeed::BY_RECORD` roll that picked the shown weapon (`mw_actors/src/source.rs:363-369`; counts from `mw_rpg::initial_items`, `levelled.rs:81`). Spent at release. Gaps to log: not taken from the corpse's loot, forgotten on demotion.

## 3. Lead solver: `SF/sf_combat/src/lead.rs` (Bevy-free)
```rust
pub struct Ballistics { pub speed: f32, pub gravity: f32 /* m/s2, scale counted in */, pub drag: f32, pub life_s: f32 }
/// Unit launch direction and time of flight; None: cannot reach in life_s.
pub fn solve(b: &Ballistics, to: Vec3 /* target - muzzle */, vel: Vec3, iters: u32) -> Option<(Vec3, f32)>
```
Our integrator is semi-implicit (`projectile.rs`, `step`), so after t the drop is `g t (t + dt) / 2`, dt = 1/60. With `P(t) = to + vel t + up g t (t+dt)/2`:
`t0 = |to|/s; t <- |P(t)|/s` (iters times); `dir = P(t)/(s t)`. Contracts while `(|vel| + g t)/s < 1`; else, or `t > life_s`, or the last step moved t by > dt: `None`. Low arc by construction. Drag > 0: fly our own integrator for t, add the miss vector to P, repeat; arrows have none today (`BASE/records/projectiles.ron`).
- Gravity = 9.81 x `gravity_scale` x `mw.combat.ranged.gravity_mult`, so the slider must reach the solver.
- **The shot leaves 0.134 s after the button** (`bow.ron` loose): solve every tick of draw *and* loose. `shot.rs:218-221` reads the command at the release, so `Command.aim = muzzle + dir x max(|to|, min_point)`, `view` = dir with its pitch (`shot_direction` drops a point behind the view).
- Target = core at 0.6 of its height. `Seen` (`npc_react.rs:169`) has no position or velocity: add `pos`, `vel`. Estimate = `pos + vel x delay`, lead with `vel x lerp(lead_min_frac, 1, skill)`.
- **Error**: `aim_error` (`npc_react.rs:400`) always returns full magnitude, only the sign is random. For arrows that means always missing far, always hitting near. New `shot_error(..) -> (yaw, pitch)`: same magnitude formula, uniform in [-m, m] each, own salts, keyed on the draw's start tick (steady per shot).

## 4. Behaviour
Host writes a generic `sf_combat_bevy::npc::Launcher { speed: (f32,f32), gravity, drag, life_s, radius, muzzle_m }`; without it nobody shoots.
- **Start**: row `draw`, token `Ranged`, band, plus the line of sight. Request and grant as for melee.
- **Draw**: `fight` only sets `pressed` today; a hold move ends next tick without `held`. Add a branch before the picker for a running move with `spec.draw`: `held` + `hold_ticks` each tick, until `full` (or the shot's rolled strength) + `settle_s`, then stop holding.
- **Token faults to fix here** [read]: a draw has no hits, so `accept_open` is true at once and the token is released on the draw's first tick; the loose's window runs to `End`, so its recovery never comes and a committed token waits for `hold_max_s` (6 s). Rule: hold through draw, release (`Recovery`) on the loose's first hit tick. Find the row by `draw.loose == mov`.
- **Moving** [read]: `Close { to_m }` is the band's **midpoint**, also when only the arc is wrong; `own_reach` ignores `band`, so an archer waiting for a token would walk to ~2 m. For a row with `band.0 > 0`: `to_m` and the ring = `dist.clamp(band.0 + margin, band.1 - margin)`. Too close then means backing off (the standoff steer already goes outward, `fighter.rs:100`), in band it stands and turns. No navmesh on that steer: it can back into a wall [inferred].
- **Line**: system `shot_lines::<G>` beside `SfProjectilePlugin<G>` (`NpcFightPlugin` has no probe) writes `ShotLine { world: bool, ally: bool }` every `los_every_ticks`, staggered by id: `probe_one(ProbeQuery::sphere(muzzle, dir, len, radius))` to the core; allies by `projectile::entry` with `ally_clear_m`. Ally = any living character but the two. Straight line: the arc's sag is ~0.15 m at 30 m. Blocked at start: no draw, close in. World lost while drawn: wait `lost_hold_s`, then shoot at the last seen point. Ally in line while drawn: hold on, then press Dodge (the draw's only cancel, `bow.ron`), never shoot.
- **Out of arrows, or crowded** (target under `melee_m` for `melee_s`): best non-launcher from `best_weapon`, else bare hands (class default = sword sheet). Set `Wielded`, moveset, held item only in the idle move. Back to the bow past band min + margin, with arrows left.
- **Telegraph**: the draw itself (0.933 to 1.333 s) plus `settle_s`; at most 2 shooters per target (`combat.npc.tokens.ranged`). There is no draw sound yet: that is the main gap when the archer is off screen.

## 5. Shipped games (opened this session)
- **OpenMW** `ca5e2576`, GPL-3: `aicombat.cpp:371` line of sight before attacking; `:673, :712` rolls a random strength and holds the attack until reached (we take this); `:699` pause = base delay + up to 0.99 s random (capped at base + 0.9); `aicombataction.cpp:111-113` equips ammunition with the weapon; `:124-130` range from `fCombatDistance` and `fProjectileMaxSpeed`. I did not find its target-leading code in these two files, so no claim about it.
- **Veloren** `master`, HEAD 35a75d57, GPL-3: `server/agent/src/attack.rs:36-42` flat range from speed and height, `(w/2 + u sqrt(w/2 + 2 g h))/g`; `:293, :369` ranged attack only with line of sight. Its aim helper was not located.
- **Daggerfall Unity** `master`, HEAD 509126a0, `EnemyMotor.cs:700-731`: sphere cast along the *predicted* direction and checks which entity it meets first = our line test. Licence not opened: idea only, no port.
- Band edges, back-off and switch-to-melee rules: no source opened; ours are guesses.

## 6. Tunables and data
`combat.delivery.ranged.*` (`lead.rs`, spec's list; Gameplay, Live, all Guess): `los_every_ticks` 1-30, **6**; `lead_iters` 1-8, **5** (spec 3, max 5: raise); `lead_min_frac` 0-1, **0.3**; `ally_clear_m` 0-1 m, **0.4**; new `settle_s` 0-2 s, **0.25**; `lost_hold_s` 0-5 s, **1.0**; `band_margin_m` 0-5 m, **1.0**.
`mw.combat.ranged.npc.enabled` bool, **false** (also needs `mw.combat.ranged.enabled`; off = today's sword swing); `.npc.melee_m` 1-10, **3**; `.npc.melee_s` 0-10, **1.5**. Declare in `ALL_TUNABLES`, read in `read_tunables`; catalog test.
Data: `BASE/combat/tactics/bow.ron`, loaded as `combat/tactics/<sheet>.ron` for every class sheet (a map in `PlayerFiles`, like `creature_tactics`); no table = the fighter only steers.
```ron
(sheet: "bow", skill: 0.5, react: (dodge: (0.05, 0.25)), geometry: (sweep_m: 0.0, arc_deg: 20.0),
 rows: [(move: "draw", token: Some(Ranged), weight: 1.0, band: (6.0, 30.0), cooldown_s: 1.5)])
```
Scene: `BASE/levels/archer.ron` + `scenes.ron`; panel: switch, skill, gravity, settle.

## 7. Slices (one commit each)
1. **Solver.** `lead.rs`, `shot_error`. Tests: still and constant-speed targets (0, 3, 6 m/s, across and away) at 10-60 m, s 42, g 3.4: flown with `ProjectileSet::step`, each hits; too far or faster than the arrow: `None`; skill 1 against a still target: error 0; 1000 rolls fill both halves of the range.
2. **The brain draws and lets go** (`sf_combat_bevy`): `Launcher`, tactic rows with `draw`, token rule, clamp of band and ring, `Seen.pos/vel`, `phase_of` (section 8). Tests on the "twanger" sheet: `ShotReleased` once, at strength 1; token held in every draw tick, free on the shot's tick; third archer with 2 tokens waits inside its band; target at 2 m -> steers outward; no `Launcher` -> no press. Existing sword tests unchanged.
3. **FIRST LOOK: a sparring partner shoots the player.** Section 2's table for `Sparring` bodies only (`dummy.rs` already gives a held item, drawn readiness, `NpcEngage`): `Wielded`, `Quiver`, `bow.ron`, switch, level. Test: made-up "zorp_bow" and "blunt twig" over the real level file: standing player hit within 5 s, credit is the shooter, quiver 3 -> 2, player's own stack untouched, switch off = sword sheet. **Stop here for the owner.**
4. **Line and allies**: `shot_lines`. Tests: wall -> no draw; wall gone -> draws; ally between -> no shot ever; ally steps in mid-draw -> dodge, no `ShotReleased`.
5. **World NPCs**: `promote` takes the class of the main-hand `HeldProps`; readiness; the AI reach (`combat.rs:437`) = the band's far edge minus margin so archers are promoted at range. Tests: NPC with a bow gets the bow sheet, one with a blade the sword's; promoted at 20 m, not at 40; a bake test that male, female and beast graphs hold `shoot.bow.*`.
6. **Out of arrows, crowded -> melee, and back.** Tests: `Quiver` 1: one shot, then the melee sheet; no melee weapon -> default class; no switch in mid-draw; no flip-flop at the edge.

Risks: another agent has `defense.rs`, `tests_npc.rs`, `modern.rs` modified; more sheets per re-cook (`retune_sheet`); arms do not pitch (no aim layer), so high or low shots look level; arrows through the archer's own group rest on slice 4, so keep slice 3 to one archer.

## 8. Faults in the code as it is
1. `phase_of` (`sf_combat_bevy/src/npc.rs`): a **player's draw** (Attack, no hits) reads as `Recovery` with endless ticks, so NPCs take the x3 punish bonus while the player draws. Use `Casting`.
2. Same place: the player's **loose** is an incoming swing with the reader's own sword reach: a fighter within ~1.5 m guards or dodges it as a blade. Rows with only `Shot` hits must give no `Swing`.
3. `NpcState.aim_err_deg` / `aim_error` are never read outside their own module: every NPC aims perfectly, melee too.
4. The token faults of section 4 (harmless until a bow table exists).

## 9. As built: slices 1 and 2 (669c9b6ca, 6184d5e23). What the host does (paths under superfargoth/crates)
1. While the fighter has a launcher and ammunition: insert `Launcher { flight: Ballistics, muzzle_m }` (`sf_combat_bevy/src/npc_shot.rs:16`). `flight` =
   `Ballistics::of(&spec, full_strength_speed)` (`sf_combat/src/lead.rs:87`), the spec with `gravity_mult` already applied; rewrite it when a slider changes.
   `muzzle_m` = `ShotAimSettings::muzzle`'s height over the feet. Remove it when out of arrows; removal mid-draw drops the draw and frees the token.
2. `TacticsBook::insert(sheet, tactics)` (`sf_combat_bevy/src/npc.rs:173`) sets the `shoots` flag: tables must go through it. The row needs `move: "draw"`,
   `token: Some(Ranged)`, a `band` (without one it silently never shoots) and `geometry.arc_deg` > 0.
3. The brain fills `Command.aim` and `view` every tick until the shot leaves; host gets `ShotReleased { who, strength: 1.0 }` and launches with
   `shot_direction(muzzle, command.aim, ..)`. Example: `host` in `sf_combat_bevy/src/tests_npc_shot.rs:56`.
4. `FighterIntent` stays `Hold` through the draw; `Close`/`Wait` carry the distance clamped inside the band.
5. Tunables in `ALL_TUNABLES` reach the brain through `NpcTuning::from_values`: `combat.delivery.ranged.{lead_iters,lead_min_frac,settle_s,band_margin_m}`.
Clock trap: while commands are written `state.clock.elapsed` stands at the last tick's start; use `npc_shot::played`. `NpcFightPlugin` must be in the app.
`Launcher` has no `radius` yet (slice 4). Untested: the AI's `NpcSteer` with an archer (tests use `DuelistSteer`), real sheets.

## 10. Left after slice 3 (7b70886d9), with seams
- **Slice 5, world NPCs.** Weapon: `mw_player_bevy/src/fighter_arms.rs:75` uses `held_weapon`, `None` for a record's own loadout: fall back to the main-hand
  `HeldProps` item. `arm_fighters` runs after `promote` (`npc_fighters.rs:152`), which needs no class logic. Quiver: insert at promotion from the roll that chose the
  weapon (`mw_actors/src/source.rs:363`). Drawn: by grep only the player's avatar and the dummy are ever set to `Drawn`, so world NPCs probably fight with a hidden
  weapon, melee too (not run). Reach: `AiCombatReach` (`sf_ai_bevy/src/combat.rs:255`) seems never to be constructed, so every NPC's reach would be 0; check.
- **Slice 4, line of sight and allies**: the archer shoots into walls today. `Launcher` needs a `radius`.
- **Slice 6, out of arrows or crowded**: today it goes back to the sword sheet and swings the bow. No `tactics/thrown.ron`, so throwers swing.

## 11. Left, for the next builder (read at 56cdd1445, not built)
- **A landed shot trains the wrong skill**: `combat_uses` (`mw_player_bevy/src/skill_use.rs`) asks for the weapon held when the hit lands, so a weapon changed in flight, or the last
  thrown piece (hand-to-hand), counts wrong. Suggested: an opaque `Option<TagId>` on `sf_combat::Shot`, carried by `CombatEvent::HitLanded` (built in `sf_combat/src/step.rs`, passed on in
  `sf_combat_bevy/src/lib.rs`) and mapped to a skill in `combat_uses`. `Flying` in `mw_rpg_bevy/src/shot.rs` knows the record. About ten places build `HitLanded`, mostly tests.
- **Not tested**: a melee hit landed by an archer who changed weapons (the rig's made-up clips land no blade, a plain swordsman's neither), the refit of its blade, the torch in the off hand.
- **Then**: `arrows-stick-and-sound-plan-2026-12-23.md` (A1 first), then `enemy-casters-plan-2026-12-23.md`; its decision 6 (keep the distance while a cast cools down) is not covered by slice 6.
