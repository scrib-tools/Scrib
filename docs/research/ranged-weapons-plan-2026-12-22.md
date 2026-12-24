> **Status, 2026-12-22 (research for C8b and C8e; the spec `superfargoth/docs/specs/combat-delivery.md` wins).** Written at 737a93c9, before the code
> below existed; what has changed since:
> - C8a (flight, `sf_combat::projectile`, `sf_combat_bevy::projectile`) and spell bursts (`sf_combat::area`) are built. Arrows use `LaunchProjectile`,
>   `ProjectileEnded` and one token from `ProjectileTokens`.
> - **S1 is built** (`bevyrrowind/base/combat/weapon_classes.ron`, `mw.combat.weapon_damage.enabled`, off). **Next: S2.** Before a class gets its own sheet:
>   `fit_blades` does not refit when a weapon change in mid-move also changes the sheet, and its cache is not keyed by sheet.
> - New features stay behind a live switch, off by default.
> - **The aim sources in section 3 were never opened** (the hosts were blocked), only search summaries read: open them before the spec calls the aim style decided.

# F5: bows, crossbows, throwing (C8b, then C8e). Plan, read at main 737a93c9

Paths: `SF` = `superfargoth/crates`, `MW` = `bevyrrowind/crates`, `BASE` = `bevyrrowind/base`. Line numbers may drift (another agent edits
combat and magic). Marks: [read] = seen in code this run, [spec] = a doc says so, [inferred].

## 1. What exists

- **Records and slots** [read]: `MW/mw_rpg/src/equip.rs:121-125`: arrow and bolt -> `Ammunition` (whole stack), thrown -> `CarriedRight` (whole stack),
  bow and crossbow -> `CarriedRight`. No check that the ammunition fits the launcher in what I read. NPC choice of launcher + matching ammo exists: `MW/mw_actors/src/held.rs:75-115, 208`.
- **Clips** [read]: slot clips `BowAndArrow@equip|shoot|unequip`, `Crossbow@...`, `ThrowWeapon@...` are in the humanoid graph
  (`BASE/animation/graphs/mw_humanoid.animgraph.ron:607-609`) and the first-person one (`mw_first_person.animgraph.ron:487-489`). First-person equip data: `BASE/animation/first-person.ron:70-94`.
- **Text keys** [read]: `shoot` parses, with `attack.release` and `Shoot Attach` (`MW/mw_anim/src/text_keys.rs:39-62, 251`).
- **Stance** [read]: bow and thrown use `OneHand`, crossbow its own `Crossbow` (`MW/mw_graphs/src/names.rs:215-257`).
- **Sheets are data** [read]: `BASE/combat/movesets/sword_1h.ron`, types in `SF/sf_combat/src/sheet.rs`. `move_scale`, `layer: Upper`, `variant`, `cast: (release)` are built
  (`sheet.rs:200-220`; used by the drink and `cast_*` moves). `draw`, a projectile `source` and `Command.aim` do not exist. `ProjectileSpec` (C8a): no `projectile.rs` at 737a93c9.
- **AN33: done for melee, not for ranged.** `MW/mw_combat/src/windows.rs` cooks strike + follow up to a `Hit` key; `shoot` appears there only in a test comment (`:698`).
  Ranged timings are measured in `combat-clips.md:79-80` [spec]: bow min / max / release 0.933 / 1.333 / 1.467 s, crossbow 0.200 = 0.200 / 0.333, thrown 0.133 / 0.200 / 0.333.
- **Equipping a bow today** [read, not run]: the bow shows in the hand (`mw_rpg_bevy/src/item_use.rs:361 hold_equipped`), but `arm` always sets the sword sheet
  (`MW/mw_player_bevy/src/combat.rs`, `fn arm`, ~:701) and `play_stance` always plays `WeaponOneHand@equip`. So the player **swings the bow like a sword**. Arrows equip and are never used.
- **Weapon records do not feed damage at all** [read]: nothing writes `CombatStats.attack`; `defense::weapon_stats` is called only by the sparring lab and tests, so every
  player hit uses `DEFAULT_ATTACK` 10 (`mw_combat/src/lib.rs`). `defense.rs:18` still says the slot is empty: stale since 24efe8b1. Slice 1 needs this link.
- **HUD** [read]: crosshair in first person only; "TODO: a reticle while aiming" (`mw_player_bevy/src/hud.rs:20-26`). **Camera**: `shoulder_offset` exists, 0 by default (`SF/sf_camera/src/orbit.rs:71-94`).
- **Not possible without new clips**: bow walk and idle sets (the one-hand set plays), a separate crossbow reload, a held draw while rolling. **No aim pitch layer** either
  (wiki "Known limits"): the arrow can go up, the arms will not. That is graph work, not a clip. Nothing here blocks a first shot.

## 2. Seams

| Seam | Where | Change |
|---|---|---|
| Input | `SF/sf_action/src/command.rs` `Command`, `InputSampler` | `aim: Option<WorldPos>`. No new key: Light draws, Guard (right mouse, L1, `mw_controls_bevy/src/lib.rs:215`) aims |
| Hold | `ClassSet::HOLD` is Guard only (`command.rs`), used by `CompiledRule::holds` | a rule can name its held class, so Light holds the draw |
| Sheet | `sheet.rs` `MoveDef`, `MoveSpec`, `compile` | `draw: (min, full)`, `loose: (projectile)` |
| Combat step | `SF/sf_combat/src/step.rs` `vitals`, `resolve` | latch strength; take contacts that have no swing |
| Rules | `SF/sf_combat/src/rules.rs` `Contact`; `MW/mw_combat/src/modern.rs` `ModernRules` | launcher + ammo damage |
| Shell | `SF/sf_combat_bevy/src/lib.rs` `step` | `ShotReleased` message, like `CastCue` |
| Player glue | `MW/mw_player_bevy/src/combat.rs` `arm`, `load_sheet`, `StanceClips`, `play_stance`; `lib.rs` `player_slots_with`; `mw_exterior_bevy/src/exterior.rs:2099 player_clips` | several sheets, not one constant |
| Inventory | `mw_rpg_bevy/src/item_use.rs`; `Loadout::take` (`SF/sf_rpg/src/equip.rs:230`) | spend one, readiness component like `QuickItem` |
| Save | the loadout is already in the RPG state | nothing new; flying and stuck arrows are not saved [spec] |

**Three traps in `resolve`** (`step.rs`, item 6) [read]: it returns if the attacker has no `SwingState` or is dead, it takes the hit side and guard arc from the
attacker's position, and it applies hit-stop to both. A projectile contact must carry its own payload, use the flight direction and freeze only the victim.

## 3. Aim style

> Checked 2026-12-24 against opened pages: Elden Ring's hold-to-aim, two-handed (confirmed) and Skyrim's 65 % loss at the least draw (confirmed, secondary). Not sourced: Elden Ring's first-person view, its R1 and its crossbow, Skyrim's 0.2 s. Result: `docs/reviews/sheet-aiming-2026-12-24.html` and `superfargoth/docs/specs/combat-delivery.md`.

Page fetches of eldenring.wiki.fextralife.com, en.uesp.net and dev.epicgames.com all failed (hosts outside this session's network). What follows is **search-result text only**, not opened pages:
- Elden Ring (https://eldenring.wiki.fextralife.com/Bows): R1 shoots, holding L1 (right mouse) gives first-person aim; bows only fire two-handed. Crossbows (https://eldenring.wiki.fextralife.com/Crossbows): ready, then fire, two presses a bolt.
- Skyrim (https://en.uesp.net/wiki/Skyrim:Archery): damage grows with how long the bow is drawn; a minimal draw costs up to 65 %; the first 0.2 s is the minimum draw.
- Dropped, no source found: Lyra's camera-to-focus trace, Skyrim's crosshair and recovery chance, speed while drawn. The spec's own Lyra line is marked [M] (memory).

**Decision** (decided by the agents, owner to confirm):
1. Hold attack to draw, release to shoot; longer draw = more damage and speed (Skyrim). Released before the minimum: no shot, arrow kept.
2. First person: shoot at the crosshair. Third person: hold Guard to aim over the shoulder with a reticle; without it the shot goes to the lock target, else where the body faces.
   We stay in the player's chosen view, where Elden Ring switches to first person: the game supports both views fully.
3. The arrow leaves the hand and flies to the point under the reticle.
4. Guard therefore no longer cancels a draw (the spec says it does): Dodge or putting the weapon away cancels.

## 4. OpenMW, read at commit `ca5e2576` (raw files; the full hash was not retrieved)

- **Draw strength**: `apps/openmw/mwmechanics/character.cpp:1236-1251`: `clamp((t - min attack) / (max attack - min attack), 0, 1)`.
- **Speed**: `apps/openmw/mwrender/weaponanimation.cpp`, `releaseArrow`: `min + (max - min) x strength` from `fProjectileMinSpeed/MaxSpeed`, thrown `fThrownWeaponMinSpeed/MaxSpeed`.
  Direction = the actor's orientation, start = the arrow node. One item leaves the stack at release; a thrown weapon removes itself.
- **Gravity**: `apps/openmw/mwworld/projectilemanager.cpp:570-572`: 0.1 x actor gravity.
- **Damage**: `apps/openmw/mwmechanics/combat.cpp:236-263` `projectileHit`: a `getHitChance` roll, then launcher chop + ammo chop, each `min + (max - min) x strength`; thrown counts twice; then `adjustWeaponDamage`.
- **Recovery**: `combat.cpp:298-309`: victim is not the player and no enchantment applied -> `fProjectileThrownStoreChance` % to land in the victim's inventory.
- We drop the hit roll (modern rules have none). Speeds of 400-3000 units/s are the adapter spec's; I did not read the GMST values.

## 5. Slices (each compiles, is committed, and has its own tests)

**Before: C8a** (`combat-delivery.md` "C8a, first slice"): `sf_combat/src/projectile.rs`, `sf_combat_bevy/src/projectile.rs`. The magic agent needs it too: one owner, check who has it.

**S1. The held weapon picks its sheet, and its numbers count.**
- `mw_combat/src/lib.rs`: replace the `SWORD_1H_DRAW/SHEATHE` constants by a data file `BASE/combat/weapon_classes.ron` (weapon type -> sheet, equip clip, unequip clip). `mw_player_bevy/src/combat.rs`: `PlayerCombat` holds a map; `arm` and `StanceClips` follow the held class; `lib.rs player_slots_with` takes all sheets.
- `defense.rs`: write `CombatStats.attack` from `CarriedRight`. **This changes sword damage too**, from the flat 10: say so in the commit and get an owner look.
- Tests: class "zorp" in a made-up file picks sheet "zorp"; changing the weapon mid-draw keeps attacks withheld; record range 4-12 reaches the contact.
- Risk: weapon change during a swing (refuse until the move ends); other weapon types still fall back to the sword sheet, on purpose.

**S2. Draw, hold, loose (Bevy-free).**
- `mw_graphs/src/source.rs attack_part`: forms `<G>@shoot.draw` (`Start`..`Max Attack`), `.hold` (one frame at `Max Attack`), `.loose` (`Max Attack`..end). `mw_combat/src/windows.rs`: `cook_shot`. `sources.ron`: `shoot.bow.*`.
- `sf_action`: held class on a rule. `sf_combat/src/sheet.rs`: `draw`, `loose`. `step.rs`: strength latched in `FightState`, event `ShotReleased { who, move, strength }`.
- Data: `BASE/combat/movesets/bow.ron` (upper body, `move_scale` 0.5; roll, backstep, drink and casts must be shared, not copied: a sheet `include`, else four copies drift).
- Tests (sheet "twanger"): release at min -> 0, at full or later -> 1, before min -> no event; a stagger cancels; crossbow (min = max) always 1.
- Risk: needs a re-bake before a live run; two agents in `sheet.rs`.

**S3. THE PLAYER SHOOTS (first person and body direction). First owner look.**
- `Command.aim`; `mw_player_bevy/src/combat.rs`: fill it from the camera ray (`ProbeQuery::ray`, exclude the own body); new `mw_player_bevy/src/shot.rs`: `ShotReleased` -> `LaunchProjectile` from the baked socket at the release tick; arrow mesh from the ammo record.
- `sf_combat/src/step.rs`: `resolve` split so a projectile contact lands without a swing (traps in section 2). `modern.rs`: launcher + ammo ranges.
- `mw_rpg_bevy/src/ammo.rs` (new): `ReadiedShot { ready }`, spend one through `Loadout::take`, toast "no arrows" (Fluent). Withheld in the gate as `withhold_item` does.
- Data: `BASE/records/projectiles.ron` (`sf.combat.projectile`: radius, gravity, drag, speeds), one more arrow kind = one more row. Scene: `BASE/levels/archery.ron` + `scenes.ron`, targets at 5, 15, 40 m, sliders for gravity and draw.
- Tests: ammo "blunt twig" goes 3 -> 2 on a shot, stays 3 on an early release; launcher (2-10) + ammo (1-5) at strength 0.5 = 6 + 3; shooter dead in flight still lands and is credited; shooter gets no hit-stop; the bow offers no shot with bolts equipped.
- Risk: at strength 0 a rule that multiplies by strength gives 0 damage: use the range, not a factor. Near walls the muzzle can be inside: cast from the chest first.

**S4. Aiming in third person.** Guard held on a ranged sheet = aim: shoulder offset and arm length blended (`sf_camera_bevy`), reticle (`hud.rs`), body faces the view (`face_view`), lock target as fallback. Tunables `combat.delivery.aim.*` declared **and** registered in the catalog.
Tests: the aim point is the same from both views; a point nearer than `min_point_m` falls back to the view direction; Guard on the sword still guards.

**S5. Arrows stick and come back.** `StuckSet` (world and joint anchors, caps), `StuckEnded`; adapter: world arrow = pickup, body arrow by `fProjectileThrownStoreChance`, enchanted ammo spent. Tests: cap evicts the oldest; recovery with a fixed seed; an enchanted "glow twig" never returns.

**S6. Crossbow and throwing.** Mostly data: `crossbow.ron`, `thrown.ron`, class rows, projectile rows. Code only for "the weapon is the ammo" (spend from `CarriedRight`, hide until the next piece). Tests: last knife thrown -> bare hands; thrown damage counted twice.

**S7. Marksman, sound, noise.** Skill use on hit (`skill_use.rs:65` maps it already), launch and impact sounds, `combat_noise`. An arrow at a peaceful person must file the same assault as a blade: test through `HitLanded.credit`.

**S8. C8e, archers.** `sf_combat/src/lead.rs`; band and line-of-sight in `npc.rs`; `BASE/combat/tactics/bow.ron`; `npc_fighters.rs` promotes with the class sheet from `mw_actors::held`; the `Ranged` token pool exists (`tokens.rs:32`). Tests: a constant-speed target is hit at 10-60 m; too close -> backs off; an ally in the line -> no shot; the archer runs out of ammo -> melee.
Then an aim pitch layer in the graph, as its own slice.

## Owner to confirm (all "decided by the agents, owner to confirm")
The four aim picks in section 3; half walk speed while drawn; arrow gravity (full gravity to start, OpenMW uses a tenth; slider in the scene); no hit roll; thrown damage twice; recovery chance from the game data; S1 changing sword damage.
