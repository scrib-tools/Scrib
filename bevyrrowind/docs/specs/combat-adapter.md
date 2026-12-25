# Combat adapter: what Bevyrrowind adds to the framework's combat

Status: spec (2026-10-27); built: C1b, C1c, C4, C2a (sparring dummy, below). Framework design: `../../../superfargoth/docs/specs/combat.md` (feel layer, sheets,
`CombatRules` seam, build plan C1-C7). Classic requirements: `../research/combat-classic-openmw.md`. ROADMAP 3.5.
C0d (2026-11-26): Morrowind data onto the C0a-C0c fields (classes, poise, damage packet, ranged, skill, creatures, spells,
allies, sneak, props); numbers `Guess` until their slices; sheet windows wait for the anim lane (AN32 measures, AN33 cooks).
2026-11-26: attack, reaction and block clips (AN32a) and creature attack clips (AN32b) are in
[combat-clips.md](combat-clips.md); "Creatures (C6f)" set from AN32b.

## Crates

- **`mw_combat`** (new, Bevy-free, hakari `final-excludes`): weapon record to sheet mapping, text-key window synthesis for
  Morrowind clips, record stats to `Fighter` numbers; data `data/movesets/*.ron`. C1b.
- **Bevy glue in existing crates**: the player in `mw_player_bevy`, NPC combatants and ragdoll routing in `mw_walkers_bevy`
  (it owns NPC walkers and their physics reactions), the test level in `mw_exterior_bevy` (`level/`), clip slots in
  `bevyrrowind/base/animation/sources.ron`, bindings in `mw_controls_bevy`.
- **`mw_rules`** (C5, not before): the classic `CombatRules`, ported from OpenMW (cite file + commit), behind the same seam.

## Weapon classes as data (C3d)

**As built (S1, 2026-12-22; decided by the agents, owner to confirm).** `bevyrrowind/base/combat/weapon_classes.ron`
(`mw_combat::weapon_classes`, read through the VFS): rows of weapon types → sheet, draw clip, sheathe clip, and a `default`
row for every other type. Today every type, bows and bare hands included, plays `sword_1h`. A missing or broken file, a
missing default row or a missing sheet warns and falls back (the shipped file; the sword sheet). The player's `Wielded`
(`mw_player_bevy::combat::arm`) follows the weapon its character holds, once no move of the old sheet, draw or sheathe
runs. NPC fighters and dummies keep the sword sheet (their tactics are written for it). Known gap: a weapon whose
class has another sheet, changed mid-move, keeps that sheet's own blade length until the held model changes again.
The table below is the target.

The equipped weapon's record type picks `ModeState::moveset` through that file. One sheet per Morrowind animation group, because the clips decide the moves (roadmap decision 6); a pack
whose clips add OpenMW's extra groups (`shortbladeonehand`, `bluntonehand`, `blunttwohand`) maps those types to its own
sheets there, no code. Groups: OpenMW `apps/openmw/mwworld/store.cpp` 887-922 (`Store<ESM::WeaponType>::setUp`) @ `4e718b5`.

| WEAP type | Group (`WEAPON_SECTIONS`) | Sheet | Directions |
|---|---|---|---|
| short blade, long blade 1H, blunt 1H, axe 1H | `WeaponOneHand` | `sword_1h` (live) | chop, slash, thrust |
| long blade 2H, blunt 2H close, axe 2H | `WeaponTwoHand` | `greatsword_2h` | chop, slash, thrust |
| spear, blunt 2H wide (staff) | `WeaponTwoWide` | `spear_2h` | by record (below) |
| none | `HandToHand` | `fist` | chop, slash, thrust |
| bow, crossbow, thrown | `BowAndArrow`, `Crossbow`, `ThrowWeapon` | `bow`, `crossbow`, `thrown` | `shoot` ("Ranged weapons") |

- **Swing types** (roadmap decision 7, 2026-11-30: each sheet move names its chop/slash/thrust; the movement keys pick
  nothing): a move's damage reads its type's record min/max. A type is offered when its record max ≥
  `mw.combat.dir_min_frac` × the record's best max (×, 0-1, Guess 0.5); a move whose type is refused plays the best
  (OpenMW's "always use best attack" option, as a rule). A spear with small chop and slash ranges offers thrust only: per record, not per class.
- **Per-weapon numbers** live in the rules' stats table (keyed by `CharacterId`, combat.md "The rules seam"), never in the
  sheet: damage per direction (C13), poise by weight ("Poise"), stamina by weight (`cost` = `base × (.stamina.weight_base
  + .stamina.per_weight × weight)`, `mw.combat.stamina.*`, ×, 0-2, Guess 0.8; per unit, 0-0.05, 0.01; the shape of OpenMW
  `applyFatigueLoss`, `combat.cpp` 532-554); `reach` scales the sheet's blade segment. `offense.attack` holds the slash
  value for code that reads one number.
- **Record `speed`**: modern plays every weapon of a sheet at the sheet's timing (one timing per class, ER; AN34 retimes
  per phase); classic (C5) plays at the record speed, as OpenMW.
- **Windows**: AN33 cooks them from text keys, AN34 retimes them per phase ([combat-clips.md](combat-clips.md)); no window
  numbers here. Missing moves (backstep, 2H guard, parry, riposte, kick) are AN37's key-pose clips.

## Morrowind attack clips

Moved 2026-11-26 to [combat-clips.md](combat-clips.md), with "Morrowind clips as the fallback layer": keys to moves (AN33), per-phase rate and accents (AN34), reactions (AN35), block, sets, missing moves (AN37), creature attack clips, the classic seam, tunables, tests.

## Health, stamina, fatigue

- **Health**: the character's stat sheet (stats.md S5, `mw_player_bevy/src/vitals.rs`): `Combatant` health = sheet
  `health` 1:1 each tick, combat's change goes back as `PoolAdjust` (cause `Combat`); NPCs and creatures from their records
  (NPDT health), the player from the `player` record (chargen skipped), the training dummy set to 100.
- **Stamina (modern)** = sheet fatigue x 0.5 (`mw_combat::STAMINA_PER_FATIGUE`; Morrowind.esm's player: 200 → 100),
  differences back x 2. The HUD's fatigue bar shows the sheet's fatigue (x 2 the stamina); "Fatigue" in the Morrowind
  theme. Stat bands from attributes later (C5).
- **Classic**: fatigue is the Morrowind pool, never gates a start; the fatigue term scales hit chance, block and damage
  inside `mw_rules`.
- **Fists (modern, decision 20)**: hand-to-hand damages health like any weapon (CP2077 close combat), tagged `NonLethal`
  (Q10, owner 2026-11-26), so a brawl ends in a knockout ("Non-lethal and mercy"). **Classic** (C5, named only, not designed
  or built now): Morrowind's fatigue-first rule, fists hurt fatigue unless the victim is knocked down or paralysed, then
  health x `fHandtoHandHealthPer`; werewolf claws always health (OpenMW `apps/openmw/mwmechanics/combat.cpp` 478-530
  `getHandToHandDamage` @ `4e718b5`).

## Poise (modern)

combat.md "Poise" leaves the pool max, row poise and armour windows to content: `mw_combat::poise` computes them at stat
refresh (equip, attribute change) for the rules wrapper. Keys `mw.combat.poise.*`, net `Gameplay`, all `Guess`.
- **Pool max** (player and NPCs alike): `.base + Σ share[slot] × class[piece] + .per_attr × (Strength + Endurance) / 2`.
  Shares are Morrowind's armour-rating weights (cuirass 0.3; shield, helmet, greaves, boots, pauldrons 0.1; gauntlets
  or bracers 0.05; sum 1; OpenMW `mwclass/npc.cpp` 1069-1079 @ `4e718b5`). Weight class as `Armor::getEquipmentSkill`
  (`mwclass/armor.cpp` 114-185): weight ≤ `i<Slot>Weight` × `fLightMaxMod` light, ≤ × `fMedMaxMod` medium, else heavy.
  `.base` (poise, 0-200, 40), `.light` / `.medium` / `.heavy` (poise for a full set, 0-200, 15 / 35 / 60), `.per_attr`
  (poise per point, 0-1, 0.2). Unarmoured average 50, full heavy at 100 Strength/Endurance 120: Veloren's 100-pool
  scale (C-R1, `docs/research/gameplay-2026-11-25/combat-veloren.md` §4), heavy armour about twice a bare body (owner Q2).
- **Hit poise**: rows carry `poise` on that scale; Bevyrrowind sets `combat.poise.per_mv` 20 (`Mod` layer) so a 1H light
  ≈ 20 (a bare body breaks on the third light, full heavy on the sixth). The rules multiply by weapon weight
  `(weight / .ref_weight)^.weight_exp` (`.ref_weight` 20 weight units, a longsword; `.weight_exp` 0-1, 0.5: dagger ≈
  0.45, warhammer ≈ 1.7), direction `.chop` / `.slash` / `.thrust` (×, 0.5-2, 1.2 / 1.0 / 0.8), blunt `.blunt_mult` (×,
  1-2, 1.25; Veloren `Crushing`) and charge `lerp(1, .charged_mult, strength)` on Heavy rows (×, 1-3, 2.0); heavy rows are
  authored at `.heavy_mult` × their light (×, 1-3, 1.5).
- **Framework values** (`Mod` layer, from Veloren's ladder): `combat.poise.regen_delay_s` 1.0 (its 1 s re-stun buffer),
  `.regen_per_s` 0.1 (its 10/s cap on a 100 pool, flat where Veloren ramps), `.broken_s` 1.5 (its `Dazed` stun, the
  deepest standing one and its crit window), `.knockdown_overflow` 0.5. Its thresholds (50/30/15/5 of 100) are not
  modelled (our pool breaks once and escalates by row tier); its stuns 0.4 / 0.7 / 1.5 / 3.0 s are the target lengths of
  the Small / Medium / Large / Knockdown reactions handed to AN35 (reaction map), not tunables here.
- **Creatures** (by size): `.base × (h / h_human)^.size_exp + .per_attr × (Strength + Endurance) / 2`; `h` = the
  skeleton's `Bounding Box` height × record scale (the box the mover capsule uses), `h_human` the same for
  `base_anim.nif`; `.size_exp` (0-3, 2). At `h / h_human ≥ .stance_size` (×, 1-5, 2) `break_tier: Knockdown` (ER stance
  break). Not level (late small creatures would shrug off any blade) nor soul (magic power). Overrides: `poise_mult`.
- **Cast armour**: the cast windup's `Armor(.cast_armor_small)` (scale, 0-1, 1: none) for small spells and
  `Armor(.cast_armor_big)` (0-1, 0.5) for big ones ("Spells"); a break inside it cancels the cast (combat-delivery.md).
- **Classic**: no pool (`poise: None`); knockdowns stay `applyStagger` (C5).
- As built 2026-12-01 (C3a-mw): `mw_combat::poise` (`PoiseParams`: pool formula, `ArmourPart` shares) and
  `mw_player_bevy::poise` (`PoiseOutfit` from the avatar's `NPC_` worn outfit; pool + `spec()` in the vitals refresh
  from the sheet's modified Strength/Endurance; `follow_tuning` copies `tuning()` into the movesets). BG-126: the
  framework values are `combat.poise.*` themselves, set by the builtin mod's `sf.tunable` records
  (`bevyrrowind/base/records/tunables.ron`: per_mv 20, regen_delay_s 1, regen_per_s 0.1, broken_s 1.5); the combat plugin
  registers and reads them (`mw_player_bevy::combat::read_tunables`), no `mw.` copy. Not yet: weapon weight / direction / blunt / charge multipliers on hit poise (C13 rules wrapper), creatures,
  cast armour, the player's own equipment (a player avatar that is no `NPC_` record is bare).
- As built 2026-12-01 (CB-10 scene): `mw_player_bevy::poise::PoiseOverride` (test scenes only): `on` false gives no
  combatant a pool; `dummy` dresses the sparring dummies own / bare / full heavy (`ArmourPart::full_set`), each change
  refilling them. `level-sparring` keys L (armour) and U (poise), the line shows the dummy's pool.

## Roll by load (C27)

Framework: [combat-load.md](../../../superfargoth/docs/specs/combat-load.md) (spec + review 2026-12-01). Bevyrrowind
supplies each fighter's `EquipLoad` ratio at the same refresh that sets its poise pool (`mw_player_bevy::poise`): the
same `hit_feel::with_npc_worn` lookup, summing `Armor.data.weight` of the worn pieces (`outfit_pieces` keeps only the
weight class, so the build adds the weight sum beside it). The worn list holds armour and clothing only (`Item` enum),
so no weapon (below).
- **Ratio** = worn armour and shield weight / (Strength × `fEncumbranceStrMult` × `mw.combat.load.equip_share`).
  Capacity is Morrowind's own (`mw_stats::derived::capacity`, OpenMW `getCapacity`); the share (0.2-2, 0.85, `Guess`)
  makes it an equip-load capacity. Full vanilla sets (helm, cuirass, 2 pauldrons, greaves, boots, 2 gauntlets; shield
  apart), weights from UESP "Morrowind:Base Armor" (raw wikitext read in full 2026-12-01): glass 45 (light), bonemold
  81.4 (medium), steel 103, ebony 206, daedric 309 (heavy). At Strength 50 (equip capacity 212.5): glass 0.21 Light,
  bonemold 0.38 and steel 0.48 Medium, ebony 0.97 Heavy, daedric 1.45 Over (rolls from Strength 73, Heavy). That is the
  intended trade (Souls: the heaviest set needs the stat); the build's measurement test prints every full set at
  Strength 30 / 50 / 80 and CB-19 asks the owner whether the Daedric line feels right.
- **Overburden**: carrying more than capacity is Over whatever the worn ratio: Morrowind's own rule (OpenMW
  `apps/openmw/mwclass/npc.cpp` 890-892 and 920-921 @ `388d36c`: move speed and jump 0 when normalized encumbrance > 1).
  Joins once the inventory carries weight (`mw_rpg_bevy` inventory leftover "weight and encumbrance").
- Weapon weight joins when the held weapon has a gameplay source (C29w's blocker). Creatures: no load (Light).
- *As built C27b (2026-12-01)*: `mw_combat::load` (`LoadParams::ratio`, `EQUIP_SHARE`, `OVERBURDENED` = `f32::MAX` so
  the tiers read it Over); `mw_player_bevy::poise::WornWeight` set with the outfit (`npc_outfit_and_weight`; 0 for the
  dummies' synthetic override sets) plus `EquipLoad`; the vitals refresh writes the ratio from `Role::CarryCapacity` /
  `Role::Encumbrance`; `CombatTuning.{load, load_tiers}` live, copied into `CombatLoadTiers`; sword `roll_mid` / `roll_heavy`
  on their own slots `dodge.roll.mid` / `dodge.roll.heavy` (sources.ron: UAL1 `Roll`, as `dodge.roll.fwd`; re-bake).
- **CB-19 sets** (C27c): the player cycles bare / glass / bonemold / ebony / daedric by real record ids (weights from the
  db), not the dummy L key's synthetic `full_set` (weight classes only, no weights).
- **Sword sheet** (`sword_1h.ron`): `roll` `[Light]` as today; `roll_mid` `[Medium]` same clip (own slot `dodge.roll.mid`: windows live on the slot, BG-121) and i-frames, `root_scale`
  0.65, `Cancel` windows +0.06 s; `roll_heavy` `[Heavy]` rate 1.3, `root_scale` 0.55, i-frames 0.02-0.37 s (DS3's 12 of
  13 frames), cancels +0.15 s; `backstep` `[Light, Medium, Heavy]`. Values `Guess`, sheet data (live-tunable like the
  other sheet moves), judged at CB-19. Checked against the roll clip (root travel stops at clip 0.867 s, sheet comment):
  at rate 1.6 travel ends at move 0.54 s, so `roll_mid`'s cancels (0.62 / 0.64 / 0.66 s) are pure extra recovery; at
  1.3 it ends at 0.67 s, `roll_heavy`'s cancels (0.71 / 0.73 / 0.75 s) follow it. Accept stays 0.25 s on all three.

## Damage types, armour and resistances (C13)

- **Types** (`DamageType` ids): `mw.physical`, the default (weapons, fists, creature attacks, thrown bodies); `mw.fire`,
  `mw.frost`, `mw.shock`, `mw.poison`, `mw.magicka` for typed hazards (lava, traps, IN28) and creature rows a pack types.
  No physical subtypes: Morrowind armour has one rating and nothing resists by blade kind; the direction stays the row's
  `kind`. Spell and enchantment damage is never a packet: it lands as effects (effects-adapter.md).
- **Physical packet** (modern `mw_combat::ModernRules`, wrapping `StandardRules`): `max[kind] × condition / max condition
  × str_term × skill_term × mv × strength`. `max[kind]`: the WEAP chop/slash/thrust max; creatures `Attack[n]` max for
  `attack1..3`; fist: Hand To Hand × `fMaxHandToHandMult` (OpenMW `getHandToHandDamage`, `combat.cpp` 478-485).
  `str_term` = `fDamageStrengthBase + Strength × fDamageStrengthMult × 0.1` (`adjustWeaponDamage`, `combat.cpp`
  452-476; 1 at 50); `skill_term` in "Skill mapping". The max, not a roll: modern has no hit roll; charge is `mv` and
  `strength`.
- **Armour → `defense.absorb`**: `.absorb_max × AR / (AR + .ar_half)`, `mw.combat.armor.absorb_max` (0-1, 0.8;
  Reference Skyrim's 80 % cap), `.ar_half` (AR, 10-200, 60; Reference Veloren `p/(60+p)`), on `mw.physical` only. AR is
  Morrowind's skill-adjusted, condition-weighted sum (`Npc::getArmorRating`, `npc.cpp` 1025-1080: piece armour × skill /
  `iBaseArmorSkill`, bare slots `fUnarmoredBase1/2`, plus Shield); creatures: Shield + species `armor` (OpenMW gives them
  Shield only, `creature.cpp` 565-569). Not Morrowind's `damage / (damage + AR)` (`omw/combat/common.lua` 167-171): it cuts
  small hits by up to 75 % and big ones little, so armour's worth depends on the hit; ER negation and Skyrim take a fixed
  share, and heavy armour's job against light hits is poise. Classic keeps OpenMW's.
- **Resistances** (`1 − clamp(resist − weakness, −100, 100) / 100`, effects' modern resist, no roll): Resist/Weakness to
  Normal Weapons on `mw.physical` from a normal weapon (not Silver, Magical or enchanted: `isNormalWeapon`,
  `resistNormalWeapon`, `combat.cpp` 180-207); Resist/Weakness Fire, Frost, Shock, Poison, Magicka on typed entries.
  Silver on werewolves: `fWereWolfSilverWeaponDamageMult` (`combat.cpp` 209-222), both rule sets.
- **On-strike enchantments** (`ItemCast::OnStrike`, instant, owner Q6): at a contact with `Outcome.deliver`, the weapon's
  or ammo's WhenStrikes entries go to `sf_effects` as `Inflict`: Touch and Target entries on the struck target, Self on
  the attacker (on the target for projectiles); never a bolt (OpenMW `spellcasting.cpp` 299-310 with
  `launchProjectile` false, `applyOnStrikeEnchantment` `combat.cpp` 49-69). Elemental shields (`applyElementalShields`,
  `combat.cpp` 352) hit melee attackers the same way. Poisons later, on this path; `Outcome.buildup` stays empty.
- As built 2026-12-01 (C13a): `mw_combat::modern::ModernRules` (`StandardRules` + a `CharacterId` stats table of
  `AttackStats` / `DefendStats`), the physical packet, armour absorb, typed and normal-weapon resistances, silver x
  werewolf and hit poise x weight / direction / blunt as above; type ids are the sheets' (`physical`, `fire`, ...: a
  sheet's default is `physical`), not `mw.`-prefixed. No stats = exactly `StandardRules`. Not wired yet: the record
  mapping (C13b), on-strike (C13c), the charge multiplier (C3b) and stamina by weight wait.
- As built 2026-12-01 (C13b): `mw_player_bevy::defense`: `WornArmour` from the avatar's `NPC_` outfit; each tick a
  combatant with a sheet gets `DefendStats` (AR from the pieces' effective ratings + unarmored bare slots, resist −
  weakness from the sheet's effect magnitudes, normal weapons) and the GMST silver multiplier; `weapon_stats` maps a WEAP
  record. `ModernRules` is now the game's rules resource. The Shield effect (no sheet stat), held shields and werewolves add nothing yet.

- As built 2026-12-22 (S1; decided by the agents, owner to confirm): `defense::refresh_attack` writes `AttackStats` from the
  held weapon (Strength and weapon skill terms as above, condition full), behind `mw.combat.weapon_damage.enabled`, **on** since 2026-12-23 (owner; `m2.py` passed with it): off,
  every hit is the flat 10. On, it also changes hit poise and push (weight, direction, blunt). Bare hands
  keep 10. Since 2026-12-25 a person strikes with its record's own weapon too (`weapon_in_hand`), with its own Strength and skill. Creatures (BG-423): `NaturalAttacks`, a value inside the record's `Attack[n]` range
  (`min + (max - min) x Contact::luck`, one even roll per swing, as OpenMW's AI strength: `aicombat.cpp` 673, `creature.cpp` 315) by the
  row's `kind`, a 0 range takes the best one; no Strength term; `mw.combat.creature_damage.enabled`, **on**. Our blows have no dice, so a
  creature's is worth its damage times the original's hit chance (`getHitChance`: combat skill, Agility and Luck against the
  victim's Agility, Luck and Sanctuary, both rested): `mw.combat.creature_damage.hit_roll`, 1 = all of it, 0 = full damage (BG-433).

## Hit feel (C29)

Framework: [combat-hit-feel.md](../../../superfargoth/docs/specs/combat-hit-feel.md) (table keyed by weight class, tier and
material). Morrowind fills the two keys it owns, `mw.combat.feel.*`:

- **Weight class** (`Outcome.feel`, from the attacker's equipped weapon record): `HandToHand` and creatures without a weapon
  `unarmed`; else by record weight, `light` below `.light_max_wt`, `heavy` from `.heavy_min_wt`, `medium` between (weight
  units, 0-100, Guess 10 / 25: daggers and short blades light, two-handers heavy; checked against the record table at build).
- **Material** (`HitMaterial`, presentation): OpenMW's rule (`files/data-mw/scripts/omw/combat/local.lua` 20-47 @ `388d36c`):
  one armour slot of the defender picked at random; a light, medium or heavy armour piece there gives `light_armor`,
  `medium_armor`, `heavy_armor` (its armour skill), another armour item `armor`, an empty slot `flesh`. The pick hashes
  (hit tick, attacker, defender, hit row), so peers agree. A blocked hit: the shield's armour class (`combat.cpp` blocker
  sound, same commit). Creatures: the record's blood type, `(FLAG >> 10) & 7` (`components/esm3/loadcrea.cpp` 151 @
  `47de293`), 0 `flesh`, n `blood_<n>` (`hit_feel::blood_material`); OpenMW's names: 1 skeleton, 2 metal sparks (`files/openmw.cfg` 199-200).
- **Sound** (adapter, `PlaySound` at the hit point): `light_armor` -> `Light Armor Hit`, `medium_armor` -> `Medium Armor
  Hit`, `heavy_armor` -> `Heavy Armor Hit`, `armor` -> `Hand To Hand Hit`, `flesh` -> none; then `Health Damage` when the hit
  took health (OpenMW `local.lua` 100-110). VFX tag `blood` when it took health (OpenMW spawns blood at the hit point).

**As built (C29m, 2026-12-01).** Material and sound only: `mw_player_bevy::hit_feel` gives each combatant whose avatar is an
`NPC_` record a `HitMaterial` with one material per armour slot (8 slots, `EquipRules::weight_class`, `flesh` when empty),
picked per hit by the framework hash; `HitFeelCue` -> `mw_combat::feel::hit_sounds` -> `PlaySound` on the struck body (no
`Health Damage` on a guarded hit). Not built: the weapon class (no gameplay equipment source yet for the player or the
dummies; the 1H sheet's default `medium` holds, row C29w parked), the shield material (no shield block before C2d), blood VFX.

## Ranged weapons (C8b data)

- **Draw** (`MoveSpec.draw`, cooked by AN33 from the `shoot` keys, numbers from AN32): `min_s` = `shoot min attack` −
  `shoot start`, `full_s` = `shoot max attack` − `shoot start`, release at `shoot release`. Crossbow: `full_s = min_s`
  (full strength once loaded, ER and Skyrim crossbows). `move_scale` = `combat.delivery.draw.walk_scale`.
- **Ammo**: a bow needs an equipped arrow, a crossbow a bolt (`store.cpp` 914-918); `can_start` refuses without;
  `Released` spends one. Thrown weapons spend the stack itself.
- **Damage**: launcher chop range + ammo chop range, each `min + (max − min) × strength` (`combat.cpp` 253-261); a thrown
  item counts twice, as in OpenMW (projectile = weapon; vanilla thrown records are balanced on it); C13 terms after.
- **Speed** (`ProjectileSpec` per launcher): `fProjectileMinSpeed + (fProjectileMaxSpeed − fProjectileMinSpeed) ×
  strength`, thrown `fThrownWeaponMinSpeed..MaxSpeed` (`mwrender/weaponanimation.cpp` 133-163), units/s ×
  `mw_world::convert::UNIT_METERS_F64` (400-3000 u/s = 5.7-43 m/s). Gravity and drag `Guess` on the spec until C8a.
- **Recovery**: a non-enchanted arrow that hits an actor lands in its inventory at `fProjectileThrownStoreChance` %
  (`combat.cpp` 297-310); one stuck in the world is a pickup while in the `StuckSet` (modern). Enchanted ammo is spent.

## Skill mapping

- **NPCs and creatures → `skill`** (combat-npc.md "Skill reactions"): `clamp((W + 0.2 Agility + 0.1 Luck − .skill_lo) /
  (.skill_hi − .skill_lo), 0, 1)`, W = the equipped weapon's skill (Marksman for ranged; creatures: the record's Combat
  skill), the attack term of OpenMW `getHitChance` (`combat.cpp` 316-350); `mw.combat.skill_lo` / `.skill_hi` (points,
  0-200, Guess 20 / 115: 115 = skill 100, Agility 50, Luck 50). Refreshed with stats, × `DifficultyRow.skill_scale`.
- **Player** (modern feel, existing seams only): weapon skill → `skill_term` = `.skill_dmg_base + .skill_dmg_per × W`
  (Guess 0.75, 0.005: 1 at 50, 1.25 at 100); Block → `defense.guard_stability` = `.block_base + .block_per × Block` (Guess
  0.6, 0.008); armour skills through AR, Strength through `str_term`, Strength and Endurance through poise. Agility, Speed
  and Luck get no combat term (no new framework seams).

## Creatures (C6f)

- **Sheet per rig**: one move per `Attack1-3` group the skeleton has (`kind` `attack1..3`); keys, windows, the moves
  without a `Hit` key and the 11 rigs without these groups: [combat-clips.md](combat-clips.md) "Creature attack clips".
  Damage from the record's `Attack[n]` (C13). Tactics in `mw_combat/data/creatures/<skeleton>.ron` (record
  `CreatureCombat { tactics: Tactics, armor, poise_mult, hit_s, overrides }`): records on one rig share it.
- **Generated default** (no file): each move a `Melee` row of weight 1. At most ONE move per sheet becomes `Charged`
  with `whiff: WallStagger`: the one with the longest baked `MoveReach.travel_m` (root travel `Start` to `Hit`), if that
  is ≥ `combat.creature.lunge_m` (framework tunable in `sf_combat`; m, 0.25-2, 0.75, source AN32b, net `Gameplay`). One, because a creature whose
  every bite is a telegraphed charge has no quick attack left (babelfish, slaughterfish, daedroth, hircine and the
  kagouti have two moves over the threshold).
- **Why 0.75 m** (AN32b, 225 keyed moves of 75 rigs, ledger animation): 64 travel < 0.1 m, 48 < 0.25, 69 < 0.5, 27 <
  0.75, 11 < 1.0, 6 ≥ 1.0 (largest 1.42); the first Guess, 1.5, selected nothing. 0.75 marks 12 rigs: centurion spider
  `Attack3` 1.42, durzog and collared durzog `Attack3` 1.16, hircine `Attack2` 1.12, babelfish `Attack2` 1.05,
  slaughterfish `Attack2` 1.04, daedroth `Attack3` 0.98, spriggan `Attack2` 0.97, kagouti (`leastkagouti`) `Attack1`
  0.97, alit (`duskyalit`) `Attack3` 0.84, udyrfrykte `Attack1` 0.82, frost giant `Attack3` 0.77. A file overrides it.
- **Overrides** by record id: `skill`, `poise_mult`, `armor`, `tactics` (another file), `phases` (boss phases per
  combat-npc.md, `HealthBelow` / `PoiseBreaks`); content adds them per id, this spec lists no bosses.
- **Classic** (C5): OpenMW picks uniformly among the consecutive `Attack1..N` that exist and reads attack 1 / 2 / 3 as
  the record's chop / slash / thrust damage pair (combat-clips.md "Creature attack clips"); no tactics rows.

Example (kagouti, rig `leastkagouti`: `Attack1` is the lunge, 0.97 m; `Attack3` travels 0.81, `Attack2` 0.61):

```ron
Tactics(
  sheet: "leastkagouti", skill: 0.4,
  react: (guard: (0.0, 0.0), dodge: (0.05, 0.2), parry: (0.0, 0.0), counter: (0.1, 0.3)),
  rows: [
    (move: "attack1", token: Charged, weight: 1.0, band: (2.0, 6.0), cooldown_s: 5.0, whiff: WallStagger),
    (move: "attack2", token: Melee, weight: 2.0, bias: [(TargetPhase(Recovery), 2.0)]),
    (move: "attack3", token: Melee, weight: 1.0, cooldown_s: 2.0),
  ],
  phases: [],
)
```

## Spells (C8d data)

- **Slots**: `SpellCast@self|touch|target` as `cast.<sheet>.<move>`, release at `<range> release` (OpenMW
  `character.cpp` 1164).
- **Big (rooted) or small (slowed)**: big when a Touch or Target entry has area ≥ `mw.combat.cast.big_area` (record area,
  0-50, Guess 10) or the spell's cost (`mw.effects.cost`) ≥ `mw.combat.cast.big_cost` (magicka, 0-500, Guess 60). Area and
  cost are the record's own size of a spell (a fireball against a fire bite); Skyrim roots master-level casts, ER slows
  big incantations. Big: `move_scale` 0 and `Armor(cast_armor_big)`; small: `combat.delivery.cast.small_walk_scale`. A
  `#[ignore = "measurement"]` test prints the vanilla split at C8d.
- **`launch_spec(&Delivery)`**: Target entries make a `ProjectileSpec`, speed `fTargetSpellMaxSpeed` × the mean MGEF
  `speed` of the entries (OpenMW `mwworld/projectilemanager.cpp` 67-79, 145-170) × `UNIT_METERS_F64` (1000 u/s ≈ 14.3
  m/s); per effect, not per school (MGEF carries it); race weight scaling off (OpenMW's normalised race speed option).
  An entry with area adds `AreaSpec { placement: AtImpact, falloff: None, los: true }` at the largest entry radius (unit
  conversion as effects.md "Area"); entries land at their own radii. No beams in vanilla.

## Non-lethal and mercy (C22, C23)

Framework side: combat.md "Non-lethal and mercy" (C20, C21); Q10-Q15 answered as recommended (owner 2026-11-26).
- **Tags** (C22, Q10): `weapon_classes.ron` marks `HandToHand` and the blunt types (blunt 1H, blunt 2H close, blunt 2H
  wide) `NonLethal`; a record-id override list in the same file adds "subdue" items or a pack's own; blades, axes,
  spears, ranged and creature attacks stay `Lethal`. Spell damage is never a packet (effects-adapter.md): it kills.
- **Essential NPCs** (NPC_ flag) get `always_recover`: they always go down, never die, and no Finish is offered. Vanilla
  lets them die with a warning (`sKilledEssential`, OpenMW `apps/openmw/mwmechanics/actors.cpp` 1835 @ `4e718b5`):
  modern departs (Q13), Classic keeps vanilla.
- **Yield** (Q11): humans only (NPC records); creatures, daedra and undead never yield (AI37 sends `Yield`, AI lane).
- **Clips**: Morrowind's `Knockdown` / `Knockout` groups (and their swim variants) are the Knockout down and get-up clips
  through the reaction map (AN35; no numbers here); no Morrowind group fits `react.yield`: a key-pose clip (AN37 kind).
- **Crime** (C23, Q14): a hit that downs a non-hostile is Assault (C16's `actorAttacked`); `Finished` or a lethal hit on a
  Yielded or non-hostile victim with a witness is Murder (`actorKilled`); Yielded counts as non-hostile; foes already
  hostile (bandits, attackers) cost nothing.
- **Quests**: framework quest hooks read `Downed` as defeated; ported MWScript `GetDead` and `OnDeath` stay death-only
  (vanilla semantics), so a vanilla kill quest still needs a kill (the Finish prompt).

## Allies, friendly fire, crime (C16)

- **`allied(a, b)`**: either sides with the other, OpenMW `Actors::getActorsSidingWith` (`actors.cpp` 2149-2240 @
  `4e718b5`): a current Follow or Escort package (or one behind only Wander packages) on the other, transitively through
  followers; companions side with the player. A shared faction is not an alliance (vanilla). Melee spares allies in both
  rule sets; arrows, spells and areas hit them (combat-delivery.md "Friendly fire").
- Followers forgive the player's first three hits outside combat (OpenMW `friendlyHit`, `combat.cpp` 783-803; C16).
- **C16**: `HitLanded` with credit on a non-hostile → crime's `actorAttacked` (Assault), `Died { killer }` → `actorKilled`
  (Murder) (crime-adapter.md "`reportCrime` (A2; MM 1227-1507)"); push credit counts as the attacker.

## Unaware and sneak attacks

- **Feed**: MA5 ports `awarenessCheck` (`mechanicsmanagerimp.cpp` 1603) as `DetectionModel` Classic (ai-adapter.md);
  AI15's glue writes `UnawareOf` from its bands (combat-npc.md). Morrowind's sneak critical needs the victim out of combat
  and failing `awarenessCheck` (`npc.cpp` 643-649): the `Unaware` / `Curious` bands of a victim not engaged.
- **Multiplier**: a player's `Backstab` on an unaware victim uses `fCombatCriticalStrikeMult` (default 4,
  `apps/opencs/model/world/defaultgmsts.cpp` 1654; read from the GMST) through `Contact.critical`; Morrowind gives it to
  player melee only (`npc.cpp` 636-649; `projectileHit` has none). NPC and back-cone backstabs keep
  `combat.crit.backstab_mult`.

## Prop targets (C14)

The table is `mw_interaction`'s `DestructionRules` (interaction-adapter.md "Breakables (IN38; bash IN37)"), keyed
`(material, DamageType, hit class)`; combat supplies the type and a hit class from the record (blunt, blade, arrow,
thrown, fist). Example: `(material: "clay", damage: "mw.physical", hit: Blunt, mult: 1.0)`. The shell's `PropDamage` carries one `kind` tag and looks up `(kind, material)` (interaction-destruction.md
"Shell and game"): C14's writer folds (`DamageType`, hit class) into that tag (IN1-REV 2026-11-27).

## Difficulty (decision 16)

Modern: `DifficultyRow`s in `mw_combat/data/difficulty.ron` (tokens, skill, telegraph, damage; Guess, Doom shape).
Classic: OpenMW `scaleDamage` (`difficultyscaling.cpp` 10-37, `fDifficultyMult`) on damage to and from the player.

## Classic resolution (C5, `mw_rules`)

`ClassicCombat: CombatRules`, ported from OpenMW `4e718b5` (research note §1): `begin_swing` = hit chance at swing prep
(`combat.cpp` `getHitChance`, hashed 0..99 roll), strength from the `Charge` window; `resolve_contact` = `Npc::hit` damage
(min/max by strength, condition, strength term), block (`blockMeleeAttack`: shield, angle band, block chance), armor
(`adjustDamageForArmor`), knockdown odds (`applyStagger`: tier hint `Knockdown` or `Small`); `can_start` always true;
`cost` = `applyFatigueLoss` at the hit; `regen` = fatigue regen. Moves use `source: Cone` (reach x `fCombatDistance`, cone
`fCombatAngleXY`); sheets leave i-frames, armor and poise empty; the Classic mode profile turns lock-on and hit-stop off.
A new game picks the rule set (ARCHITECTURE §1b).

## Ragdoll routing (Hit, Knockdown, Death)

Design: the framework's `PhysicsTakeover { impulse, point }` goes to the Delirium takeover when the skeleton is human,
else the walkers' powered-ragdoll knockdown (`mw_walkers_bevy/src/physics.rs`, get-up from `Knockout@tail`'s first
frame). Death: the same hook (kind `Death`): Delirium's terminal mode for humans, else the graph's `dead` state, then
limp ragdoll (`DEATH_HANDOFF`). Hand-back ends the forced move in `sf_action`. Cosmetic `HitReact` springs
stay on every landing (Additive tier).

*As built C2c2 (2026-12-01):* the sword sheet's `(Knockdown, Front)` is `react.knockdown` (Morrowind `Knockdown`) with
get-up `react.knockdown.get_up` (`Knockout@tail`, roll-out / free `mw.combat.clips.knockdown.{roll_out_s,free_s}`); a death
falls back to it (terminal). `mw_player_bevy/src/takeover.rs` turns `ActionOutput::takeover` into the walkers' hook (kind
`Knockdown`/`Death`, impulse = direction x mv x `mw.combat.knockdown.impulse_per_mv`, the root's or its avatar's body) and
sets `sf_action_bevy::PhysicsHandBack` on `mw_walkers_bevy::physics::HandedBack` (the powered ragdoll's get-up, Delirium's
forwarded by the host). Nothing takes it (action characters today: the layers need a walker's mover): hand-back once the
down clip played, a terminal one only if alive again (a refill). Gap: a taken action character isn't held or re-placed.
The sheet's `backstep` (`still`, `pose:backstep`) answers a neutral dodge tap. Tests: `mw_player_bevy` `tests_sparring`
(4: no layer, layer holds until its hand-back, killing blow on a refilled fighter, neutral tap vs directed); real
install `mw_bake` `the_sword_knockdown_and_backstep_play_baked_clips` (Knockdown 2.667 s, `Knockout@tail` 1.6 s).

*As built C2c3 (2026-12-01, owner check CB-3c):* `mw_player_bevy::dummy::KnockdownBlow` (armed by `I` in `level-sparring`)
makes the player's next unguarded hit a knockdown: while armed every player body's least tier is `Knockdown` and its
poise pool is set aside (after `CombatSystems::Stats`, so the vitals refresh can't put it back); the first knockdown
that lands disarms it and restores the least tier. Test: `the_armed_knockdown_blow_lands_once_then_disarms`.

As built 2026-11-05 (hits and deaths of walkers: the `RagdollTakeover` hook, Delirium `HitRules`, measured pushes, corpses;
PH-15, PH-16): [archive/combat-adapter-history.md](archive/combat-adapter-history.md#ragdoll-routing-as-built-2026-11-05).

### Creature fighters: design (C6f second half, 2026-12-18; as built 2026-12-18, headless, not seen by the owner)

**As built** (`mw_player_bevy/src/creature_fighters.rs`, `npc_fighters::promote`; the generator, the file-wins merge and the rig-sheet build live in the engine, `sf_combat/src/creature.rs`, and take clip knowledge as closures; `mw_combat/src/creature.rs` keeps the route, `tactics_path`, `shipped_tactics` and `cook_attack_clip`, Morrowind's text-key cook): as below, plus what the first run
found. The generated rows had no `sweep_m` / `arc_deg`, so no attack was ever legal (`|bearing| <= arc/2 = 0`): each kept
attack's reach is now measured at promotion (combat-npc.md "Baked reach") by `sf_combat::npc::MoveGeometry::measure` from
the strike joint's socket track (`sf_combat_bevy::strike::measure_strike`, engine) over the cooked hit window (sweep = farthest horizontal point + strike radius, arc = yaw
span + `defaults.turn` x startup) and carried in `RigMove.sweep_m` / `arc_deg` (a species file replaces it). `Target`
rigs get a reactions-only sheet (struck, react, die, never attack); a rig whose sheet fails (bad template or species
file) stays a walker, logged once, never a panic. Tests: `tests_npc::a_struck_creature_fights_back_with_its_own_attacks_and_dies`,
`..._is_a_target_that_reacts`, `..._rig_sheet_fails_stays_a_walker`; vanilla `attack_windows_real_install::vanilla_creature_rigs_build_their_sheets`
(kagouti 0.97 / 0.61 / 0.81 m, one lunge = attack1; draugr hits synthesised). `Hit1`, `Knockdown`, `Knockout@tail` in the
creature graph's `slot_clips` need a re-bake before a creature reacts on its own clips in the game.


Read in code the same day; the next builder builds against it. Facts it rests on: creature walkers spawn and animate
(`mw_walkers_bevy/src/walkers.rs:611`, graph `mw_creature.animgraph.ron` with a `full` montage slot and `Attack1-3` in its
`slot_clips`); a baked creature `Attack<n>` clip spans `Start`..`Stop` and carries `attack.hit` (payload `""`) at its `Hit`
key (`mw_anim/src/text_keys.rs:232`); `windows::cook_creature_attack` exists with no game caller; rules are keyed
`<sheet id>.<move>` so several sheets share one `ActionRules`, but `SlotTable`, `SocketTracks` and `AvatarSlots` are keyed by
slot name alone, and `Aliased` resolves timing through aliases (`sf_action/src/alias.rs:73`): per-rig slots need their own names.

- **Template sheet as data:** `combat/movesets/creature.ron` (`mw_combat::CREATURE_SHEET_PATH`, in `PlayerFiles`): a normal
  `SheetDef` with moves `attack1..3` (slots `["Attack1"]`..; classes Light, Heavy, Offhand: the brain starts a move by
  pressing its first class, `sf_combat_bevy/src/npc.rs:512`, so each needs its own entry class, `from: [Any]`), hit rows,
  `root_scale: 1` (the lunge travels), reactions on `Hit1`, `Knockdown` + get-up `Knockout@tail`, a strike `weapon`
  (zero-length segment, radius in metres: the bite or claw volume). Add `Hit1`, `Knockdown`, `Knockout@tail` to the creature
  graph's `slot_clips` (re-bake before CB-11).
- **Engine, generic:** `sf_combat` `for_rig(template, id, has_clip) -> (SheetDef, Vec<(slot, clip)>)`: each slot becomes
  `<id>/<clip>`, moves and reactions whose clip the rig lacks are dropped (and chain links to them). `sf_combat_bevy`
  `strike_joint(skeleton, clip, hit_s)`: the joint (not the root) whose root-space position moves furthest from the clip's
  first frame to its hit (bite = head, claw = forelimb, sweep = tail); its `sample_socket_track` is the slot's socket.
- **Travel (`RigMove.travel_m`):** read from the baked clip's root motion at run time (`RootPath::root_at(hit) - root_at(0)`,
  horizontal length), the same quantity AN32b surveyed. Not a bake product: nothing to keep in sync, and a mod's clips give
  their own travel.
- **Adapter (`mw_combat::creature`):** `route` on the rig's groups (the graph's `slot_clips` with a bound clip); weapon flag
  passed `false` until the Weapon route lands (an armed weapon creature fights with its own attacks meanwhile); `Rig` and
  `Target` are promoted, `Weapon` and `Fist` wait (logged once). Per kept attack move: `CreatureKeys { 0, duration, hit }`
  -> `cook_creature_attack` -> windows and hit row; tactics from `tactics_for` with the file `combat/creatures/<skeleton>.ron`
  (all read once through `vfs.read_dir` into `PlayerFiles`).
- **Host (`mw_player_bevy`, new `creature_fighters.rs`):** promotion takes `CREA`/`LEVC` walkers too; the sheet per skeleton
  is built once from the walker's own `Animator` asset (`graph.slot_clip`, `asset.clips`), cached, and registered by one
  world command: `CombatData.movesets` + sockets, `TacticsBook`, `AvatarSlots` (slot -> graph clip name, a new
  `with_clip`), and `ActionRules` rebuilt with every rig sheet (`rules_with` gains extra sheets; `retune_sheet` keeps them).
  Health from its `Stats` as NPCs; death is `npc_fighters::bury` (`Kill`; Delirium declines non-humans).
- **Left after it:** Weapon and Fist routes, damage from the record's `Attack[n]` (C13), wall stagger at run time,
  `phases`, the `CreatureCombat` wrapper, hurt limbs (capsule until then), per-species strike radius.

## NPC fighters (C17a)

Design 2026-12-01, reviewed against the code the same day (C17a-R; build rows C17a1-C17a3). A world NPC is a walker: an
`sf_controller_bevy::Mover` driven by the wander scaffold, with no `ActionBody`, so `sf_combat_bevy::step` (it queries
`Combatant` + `ActionCharacter` + `ActionBody`) never sees it. C17a makes humanoid NPCs fighters without any AI: they take
hits, react and die. MA15 (a hit turns the NPC's sight check due) and DQ-12 (`OnDeath`, `OnPCHitMe`) read the NPC's own
entity, so it must keep it.

- **Promotion in place, not a migration.** A walker near a drawn weapon becomes an action character on the **same
  entity** (the dressed root: `Character`, `CharacterBody`, its `Stats`, `AiActor` and sight observer stay): its `Mover`
  (same `Locomotion`, `MoverParams`, `frame_origin` as an `ActionBody`) is replaced by an `ActionBody` in **one command**
  with `walkers::ActionDriven` (`walkers::attach` rebuilds a walker for any dressed record without `Mover` or
  `ActionDriven`), plus `ActionCharacter`, `Combatant` and the marker `NpcFighter`. Every walker system that queries
  `Mover` (wander, ORCA, doors, greetings, head-track, poses, processing range) then skips it; `sf_action_bevy`'s step,
  move and `interpolate` and the walkers' `action_capsules` take any `ActionBody` (its `CharacterCapsule` carries over).
  Demotion removes the action components and `ActionDriven`; `attach` then rebuilds the walker where it stands (a fresh
  `Mover`, `Dormant` until `processing_range`, a fresh `Walker`: the wander plan restarts rather than resumes).
  Industry: UE5 Mass swaps an agent's representation (instanced mesh, low- or high-resolution actor) by LOD distance
  ([Mass overview](https://dev.epicgames.com/documentation/unreal-engine/overview-of-mass-gameplay-in-unreal-engine);
  City Sample's high-res actors are a character class plus a Mass agent component: forum report, U); OpenMW stacks a
  combat package in front of the AI sequence and suspends the running one until `stopCombat`
  ([`aisequence.hpp`, 0.49.0](https://sources.debian.org/src/openmw/0.49.0-1/components/esm3/aisequence.hpp), U: via
  search summary). Migrating every walker to an action character (one class for player and NPCs, as UE's `ACharacter`)
  is the end state but rewrites the walkers' drive, avoidance and door passes: not C17a.
- **When.** Without AI the trigger is distance to a drawn weapon: a living, non-`Dormant` `NPC_`-kind walker is promoted
  while a body whose `combat::Stance` is `Drawn` or drawing stands within `mw.combat.npc.promote_radius_m` (m, Guess 6:
  sword reach + step-in + a roll, so the fighter exists before a swing can reach it); it is demoted after
  `mw.combat.npc.demote_s` (s, Guess 5) with none within the radius + `mw.combat.npc.demote_margin_m` (m, Guess 2,
  hysteresis), alive, not `Downed`, in its idle move. Promotion order is by `AiActor` key (deterministic). Creatures: C17b.
- **Fighter.** `mw_combat::fighter` with health and fatigue from its own sheet, **not hostile** (`Fighter::hostile` only
  makes sprinting and jumping cost stamina within `sf_combat::step::HOSTILE_RANGE`; any living unit can be struck
  whatever its flag; the AI sets it when the NPC fights back), capsule from its `MoverParams`. Moveset: the humanoid sheet
  the player's combat loaded (without AI only its reactions are used; per weapon and rig: C17b, C13d). `CharacterId`: a
  session counter from `NPC_FIGHTER_IDS` = `1 << 32` (above any level's dummies), never reused. Not saved as a fighter (a
  save during a fight loads walkers; gap). The modern rules' stats table entry is refreshed like a dummy's
  (`defense::refresh_defense`) and left stale after demotion (harmless: keyed by an unused id).
- **One lookup for "the combatant's dressed character".** Five places assume it is a child (the dummy's avatar):
  `vitals::link_sheets` (`Stats`), `defense::dress_armour`, `poise::dress_poise`, `hit_feel` (each `Query<(&ChildOf,
  &Character)>` keyed on the parent) and `avatar::link`. C17a2 adds one helper: the entity's own dressed character when it
  has one, else its avatar child's, and uses it in all five.
- **Look.** The avatar feed and the slot player (`avatar::feed`, `grip`: filters `Or<(With<PlayerBody>,
  With<TrainingDummy>)>`) gain `NpcFighter`; promotion inserts `PlayerFeed { animator: Some(own body) }` directly (no
  child link). The walkers' own feed skips it (no `Mover`). Reactions are the same forced Clip moves as the dummies'.
- **Physics.** Delirium declines a body without a walker mover (`mw_delirium_bevy` `knockdown_reaction` /
  `death_reaction`: `mover && HUMAN_SKELETONS`), so a promoted fighter's combat knockdown is the C2c fallback
  (Morrowind's `Knockdown` clip, then the get-up), never taken by a layer: C2c2's "taken action character" gap stays
  closed by construction. Capsule impacts (balls, thrown props) on a promoted root (its `CharacterBody` is on the root,
  so the walkers' `knockdown` would match it) only kick the graph's `HitReact`: no hook, no powered-ragdoll knockdown
  (combat owns its falls). Superseded for knockdowns and deaths by "As built BG-168" below: Delirium takes fighters.
- **Death.** The takeover's `Death` asks the hook (declined as above), then sends `mw_walkers_bevy::physics::Kill {
  root, point, impulse }`, which the walkers answer with `kill` (the graph's `dead` clip, then the limp ragdoll after
  `DEATH_HANDOFF`; `kill` reads no `Mover`). The root gets `Dead`; the tick after its `CombatantDied` it loses
  `ActionBody`, `ActionCharacter` and `Combatant` but **keeps `ActionDriven`** (else `attach`, which doesn't filter
  `Dead`, would rebuild a walker on the corpse). Visible difference from a walker's death: the limp ragdoll, not
  Delirium's fall (human NPCs, until Delirium takes action bodies).
- **Build rows.** C17a1 (`mw_walkers_bevy`): the `Kill` message answered by `kill`; `knockdown` gives a root with an
  `ActionBody` the `HitReact` kick only. Test: headless walkers (a `Kill` on a mover-less dressed root plays `dead` and
  inserts the limp `Ragdoll`; an impact over `KNOCKDOWN_IMPULSE` on an action root asks no hook and knocks nothing down).
  C17a2 (`mw_player_bevy` `npc_fighters.rs` + the five lookups): promotion, demotion, fighter from the record, feed,
  death to `Kill`, corpse cleanup. Test: headless, a walker near a drawn player is promoted (same entity, sheet health),
  struck, reacts, dies (`Dead`, `CombatantDied` naming its entity, `ActionDriven` kept, no new `Mover`); one left alone
  for `demote_s` out of range is a walker again. C17a3: owner check in a test level (an NPC to strike, both views),
  reachability over the real record.

*As built BG-168 (2026-12-01, owner: "why isn't Delirium plugged into this?"):* Delirium takes action characters.
`PhysicsTakeover::mover` became `placed` (a walker's `Mover` or an `ActionBody` the layer can hold and place again);
`takeover::take_over` asks `placed` for every dressed fighter, and a killing blow on a fighter alive again by then (the
sparring bout, the dummies: refilled on the blow's tick) asks a `Knockdown`, not a `Death`. `mw_delirium_bevy` finds the
`ActionBody` on the root (promoted fighter) or its parent (the player's avatar), inserts `sf_action_bevy::PhysicsHeld` (the
mover skips it like `AwaitingGround`: no gravity, input, root motion or actor blocking) and at the hand-back puts it where the
body lies (`placement`: the yaw-only root that keeps the body, the avatar's local kept; `ActionBody::teleport`). Combat's
get-up move plays the get-up, so an action body is offered `Knockout@tail` only and the graph's `knocked_out` flag stays
off. A death needs no placement: `npc_fighters::bury` marks a taken death `Dead` and strips the action components without the
walkers' `Kill`; the corpse is Delirium's (dying window, fall, frozen). Capsule impacts on a fighter still only kick
`HitReact` (C17a1). Tests: `sf_action_bevy` `a_body_a_physics_layer_holds_keeps_its_pose_and_lands_where_it_is_placed`,
`mw_delirium_bevy` `hand_back_places_the_action_body` (player avatar and fighter root), `mw_player_bevy` sparring
`a_knocked_down_fighter_is_held_until_the_physics_layer_hands_it_back` (asked placed), `tests_npc`
`a_fighter_death_taken_by_the_layer_leaves_no_limp_ragdoll`.

*As built C17a1 (2026-12-01):* `mw_walkers_bevy::physics::Kill { root, point, impulse }` (registered by the physics
plugin) is answered by the public system `kills` through `kill` (a dead or missing root is skipped); `knockdown` gives a
root with an `ActionBody` the `HitReact` kick only (strength capped at 1, no hook, no powered ragdoll). Tests:
`physics_tests` `an_impact_on_an_action_root_never_knocks_it_down`, `a_kill_request_on_an_action_root_dies_limp`.

*As built C17a2 (2026-12-01):* `mw_player_bevy::npc_fighters` (tunables `mw_combat::npc`, live through `CombatTuning::npc`):
`promote` / `demote` before `ActionSystems::Command`; the death is marked (`Dying`, after `VitalsSystems::Deaths`) and
buried the next tick after `takeover::take_over` (the `Kill` carries the death move's push, else none at the chest).
A walker with no stat sheet or none at 0 health is never promoted. `npc_fighters::Dressed` is the one lookup (sheet
link, armour, poise outfit, hit materials, `avatar::link`); promotion forces the body's animation tier to A0, demotion
frees it. Tests: `tests_npc` (promoted, struck, reacts next tick, dies to a corpse; demoted after `demote_s`).

*As built C17a3 (2026-12-01, owner check CB-17a):* `levels/sparring.ron` has two townspeople (Morrowind.esm commoners,
standing level actors) 4 m east of the start, inside the promote radius; the knockdown blow (I, `dummy::KnockdownBlow`)
now primes NPC fighters as well as the player. Tests: `tests_npc` `the_armed_knockdown_blow_knocks_an_npc_fighter_down_and_it_gets_up`,
`mw_exterior_bevy` `real_install_the_townspeople_to_strike_are_reachable`.

## Consumables (C32)

combat.md "Consumables mid-fight". The sword sheet (and every humanoid sheet) gets a `use` move: `classes: [Item]`,
slot `use.drink` = an AN37 key-pose `PoseSeq` (`mw_graphs::poses`: left hand to the mouth, head tilt, lower), `rate` 1,
`use_item: (sip: 0.8)`, `move_scale: Some(0.5)`, `armor: [(0.0, End, 0.5)]`, `Cancel([Move, Dodge, Guard], 1.1, End)`, length
1.4 s (all Guess, authored data; ER's flask timing is not sourced). The quick item is the inventory host's: it keeps
`mw_player_bevy::combat::QuickItem { ready }` on the player body while its quick stack has a piece (`withheld` holds
`Item` back otherwise) and answers `combat::PlayerItemUse` (the framework's `ItemUse` / `ItemUseCancelled` of a player
body) with the inventory's `UseItemRequest { player, stack }` (`mw_rpg_bevy::item_use`: host checks, one piece off,
`map_potion` → `inflict` on the drinker, `ItemUsed` with the `Drink` sound). The host can't live in `mw_player_bevy`:
`mw_rpg_bevy` depends on it. `spend` alone and `apply` alone (the `spend_on_start` arm) need the host to take and apply
separately: not in `item_use` yet (its owner's row). Who binds the quick item in play: Morrowind's quick keys (UI, not
built). Until then a level whose `player_items` hold `p_restore_health_s` (`level-sparring`, `level-archery`) runs a named scaffold (`mw_exterior_bevy::level::sparring_drinks`:
`QuickItem` while one is left, the drink answered; removal path in its docs).

Host details (review C32-R, 2026-12-01, against the code):
- **Key**: no control presses `Item` yet (`mw_controls_bevy::Control` has none). C32b adds `UseItem`: default X on
  keyboard (Cyberpunk 2077's "Use Consumable"; Elden Ring's R is our heavy attack), d-pad down on a gamepad (Guess: the
  face buttons and bumpers are taken; since 2026-12-23 it draws and sheathes the weapon, so `UseItem` needs another one:
  [ui-adapter.md](ui-adapter.md) "Gamepad in play"), hold-free tap.
- **Upper slot**: the avatar plays action moves in the full-body slot (`avatar.rs` `start`, `TRAVERSAL_SLOT`); a
  `layer: Upper` move goes to the graph's `upper` slot on its slot playhead (a Sim move has no warp or clip progress).
  The player's body plays the humanoid graph in both views (first person hides the head), so the slot is in
  `mw_humanoid` only. Draw and sheathe are not action moves but stance clips in that same slot (`combat.rs`
  `play_stance`), so the two never overlap: `Item` is withheld while the stance changes, and a ready-weapon press is
  ignored during an upper-body move (as during a draw).
- **`withheld` is shared**: `combat.rs` `set_stance` sets the attack bits and keeps the `Item` bit, which
  `withhold_item` owns (fixed tick, before the gate). Drinking works sheathed too (`Item` is not in `ATTACKS`).
- **Pose**: `data/animation/poses/drink.pose.ron` + a `POSES` entry, slot `use.drink` (`sources.ron`, the humanoid
  graph), the left hand to the mouth (the right holds a drawn weapon); re-bake before a live check. On the real
  skeleton the hand is 0.20 m from the head at the sip (`mw_bake` `every_pose_move_bakes_and_spans_its_keys`). No potion
  in the hand (no item attachment yet): the check says so.
- *As built C32b (2026-12-01)*: all of the above except the key: `Control` is the stopped interaction lane's crate
  (`mw_controls_bevy`), so `UseItem` (X / d-pad down), its overlay entry and owner check CB-17 are row C32c. Tests:
  `mw_player_bevy` `a_ready_quick_item_drinks_and_sends_one_item_use`, `an_upper_body_move_plays_in_the_upper_slot_on_its_playhead`;
  `mw_combat` sheet test; `mw_exterior_bevy` `real_install_the_sparring_potion_is_a_restore_health_drink`.

## Weapon skills (C24)

Framework: [combat-skills.md](../../../superfargoth/docs/specs/combat-skills.md) (spec 2026-12-01; build gated on CB-1r).
Morrowind has no weapon skills: they are a modern-rules addition, Classic refuses the class. The player's fighter gets
`focus: Some(Pool { max: 100 })` (Guess), NPCs `None`. Each weapon sheet carries one `Skill` move; the sword's
(`sword_1h.ron`) is a lunging thrust from Morrowind's own one-hand thrust clip, retimed with AN34 `phases`, forward root
motion, `Thrust`, `mv` 2.4, poise ×2, `focus` 30 (AN37 key poses if the clip reads wrong). Other classes get theirs with
their sheet (C11). Binding `Control::WeaponSkill` (`key:KeyG`, `pad:LeftTrigger2`) in `mw_controls_bevy`; a fourth HUD
bar "Focus" in `mw_player_bevy::hud` reads `Combatant` (not a stat role). Owner check CB-20 in `level-sparring`.

## Events and combat noise (C15)

Other systems read the framework's events (combat.md "Non-lethal and mercy" Events): `HitLanded` (with `credit` and the
damage/buildup packets) then `CombatantDied { who, killer }`, on the hit's tick, naming the roots' entities (a promoted
NPC's own root). A stat drain's death (`vitals::deaths`) has no killer. Combat noise is the game's: each `HitLanded` is
one perception `NoiseEvent` at the hit point (`mw_player_bevy::combat_noise`), the footsteps' vocabulary: reach
`mw.combat.noise.hit_m` (20 m) or `.clash_m` (30 m, a guarded hit: weapon on weapon or shield), both Guess (above a
sprinting step, 18 m); source = the credit (player body → the host player, a fighter with `AiActor` → that actor, a
level dummy → none), revealed when known; kinds `noise.hit` / `noise.clash` from id 0x200 until `NoiseKind` records
exist; heard on the next perception tick (the interaction noises' order). Swings that miss make no noise yet.
*As built C15 (2026-12-01):* tests `mw_player_bevy` `combat_noise::tests`, `sf_combat` / `sf_combat_bevy`
`a_killing_hit_*`. `Downed`, `Spared`, `Finished` come with the state that makes them (C20, C21).

## Character shapes (Morrowind)

Design 2026-11-05 (nothing built; framework spec `superfargoth/docs/specs/character-shapes.md`, slices S0-S7). Why
balls pass through a Delirium-held body (PH-15): `Held` brings `Dormant`, `sf_physics_bevy` `capsules()` drops the
mover capsule of a `Dormant` mover, and Delirium's parts live in delirium-physics, so no `PhysicsEvent::Hit` is ever
made for it and the `live_only` routing above never runs. The same hole covers frozen corpses (and corpse drag).

- **Source**: Morrowind has no per-bone collision for actors (the root `Bounding Box` node sizes the actor box, OpenMW's
  actor shape; we keep it for the mover capsule and the shape set's `bound`). The shape set is the framework's
  `ragdoll.cook` from the rig profile of `base_anim.nif` / `base_anim_female.nif` and each creature skeleton, radii fit at
  bake to the race's default skinned body parts (armour and clothing ignored: the set is per rig, not per outfit; a
  per-race scale comes from the actor's height/weight as for ragdolls).
- **Delirium as proxy holder** (S3): `mw_delirium_bevy` registers its takeovers as `ProxyHolder::Layer`; proxies follow
  the shown pose after its copy-back (not Delirium's own 21 part boxes), so balls hit what the player sees. An impact's
  shape → joint → Delirium part: the part whose `table.parts[k].joint` is the joint or its nearest ancestor; the push is
  `Takeover::hit(part, at, impulse x HitRules::gain, React)` directly, every contact start of at least 1 N·s, no
  per-frame dedup (rapid balls each push). Proxies leave with the hand-back (the mover capsule returns with `Dormant`
  removed).
- **Animated walkers** (S4): the walkers' `knockdown()` passes the shape's joint in `PhysicsTakeover { joint }`;
  `hit_reaction` uses it as `DeliriumHit::part` (mapped as above) instead of `nearest_part`; `HitReact` gets `joint`.
- **Corpses** (S6, owner question 1 in the framework spec): `DeliriumCorpse` either becomes a sleeping limp
  `sf_ragdoll` at rest (drag and wake as before 3.2b) or keeps static proxies over the frozen pose.
- **Classic rules** (C5): OpenMW's melee hit is a reach and angle test with no per-bone shapes; the classic resolver
  keeps that (bound capsule only); hurt shapes serve the modern rules.

*As built (BG-395, wear) (2026-12-22, headless tests; look: WR-1, scene `level-gear-wear`, awaiting owner):* `mw_rpg_bevy/src/wear.rs`, tests `wear_tests.rs`; ported from OpenMW `ca5e2576`
(files in the module docs). Behind `mw.rules.item_wear`, off. Weapon by its blow, shield by the blow it held, armour by what it took off, on
the piece the hit met (`StruckMaterial::place`: eight equal places, where OpenMW weighs them and may pick the shield). Decided by the agents,
owner to confirm: only the player's gear wears; a toast at 0 (OpenMW says nothing); a swing that misses wears nothing; a broken guard counts
as a hit on the armour; no creature's blow wears armour, a skeleton's sword included, because every creature strikes with its own attacks here.
Not built: a worn piece still hits and protects as a new one (`weapon_stats` gives `condition: 1.0`, `defend_stats` ignores it).

As built C1b, C2a, C2b (still the running code; CB-1/CB-2, CB-3a, CB-3b): [archive](archive/combat-adapter-history.md#as-built-pointers-moved-from-combat-adaptermd-2026-11-26).

## Reuse check (C0d mappings)

Bevy 0.20 and crates.io (2026-11-26): nothing maps game records onto combat numbers. OpenMW @ `4e718b5` (GPL-3.0, cite
file + commit where ported): weapon groups, armour rating and weight class, normal-weapon resistance, on-strike
inflict, projectile and bolt speeds, arrow recovery, siding, sneak critical, difficulty. Veloren (C-R1): poise scale and
stun lengths as `Guess` only. Reused: effects' modern resist, interaction's `DestructionRules`.
Ours: the poise, absorb and skill formulas (modern rules have no Morrowind source).

## Industry comparison (C0d mappings)

| Mapping | Industry | Ours |
|---|---|---|
| Weapon classes | ER: class = moveset (dagger, straight sword, greatsword, spear, fist), numbers per weapon [M] | match: sheet per Morrowind group, numbers per record |
| Damage types | ER: physical standard/strike/slash/pierce + magic, fire, lightning, holy [M]; Skyrim: one physical + elemental resists [M] | Skyrim-like: Morrowind data has no physical subtypes |
| Armour curve | Morrowind `d/(d+AR)`; Skyrim about 0.12 % per point, cap 80 % [M]; ER flat defence + % negation [M] | saturating share, cap 80 %, same for every hit |
| Poise | ER: from armour weight, hyper-armour on swings [V]; Veloren: body base + armour | match: weight class × slot shares + attributes |
| Creature stance | ER: authored per enemy, stance break on bosses [M] | size rule + per-species and per-record overrides |
| Sneak critical | Morrowind ×4 player melee on unaware victims; Skyrim ×3 one-handed, ×2 bows, perks up to ×15 [M] | Morrowind's GMST through `Contact.critical` |
| Allies | OpenMW siding set; Skyrim followers spared by melee [M] | match (combat-delivery.md "Friendly fire") |

## Build plan (C0d data)

Rows and verification: combat roadmap §4. **C3d** `weapon_classes.ron`, directions,
`greatsword_2h` / `spear_2h` / `fist` sheets once AN33 cooks windows; **C3a** values from "Poise"; **C13** `ModernRules`
(packet, absorb, resistances, on-strike); **C17** record-driven NPC and creature fighters; **C6f** creature files and the
generated default; **C8b** ranged sheets, ammo, speeds, recovery; **C8d** cast slots, the big rule, `launch_spec`;
**C14** prop keys; **C16** crime hooks; **C22** non-lethal tags, essential, downed clips; **C23** downed offences. Tests: exact on synthetic records, vanilla rows `#[ignore = "needs Morrowind.esm"]`.

## Open questions

Questions 1 and 2, answered 2026-11-26: [archive](archive/combat-adapter-history.md#open-questions-answered-moved-from-combat-adaptermd-2026-11-26).

3. Veloren's ramping regen and re-stun buffer need framework fields: only if CB-10 shows stun-locks (C3a).
4. Creature attack travel (C6f, technical): the lunge rule assumes the clip's root travel moves the creature
   (`MoveReach.travel_m` is root-motion travel, combat-npc.md). 204 of 234 creature moves end where they started,
   30 end displaced (centurion spider `Attack3` 1.86 m forward). Whether OpenMW applies an attack clip's root travel
   to a creature's position is not verified: read it before C6f; it sets the Classic side and whether the 30 keep
   their end offset.
