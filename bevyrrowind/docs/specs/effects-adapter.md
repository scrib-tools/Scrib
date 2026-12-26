# Effects adapter: Morrowind's MGEF, SPEL, ALCH, ENCH, INGR on `sf_effects`

Status (2026-11-08): **agreed** (owner 2026-11-08, defaults taken). A1 written 2026-11-08, compiled + unit tests + pedantic clippy 2026-11-09; UNTESTED in game (owner test pass 2026-11-10). A2 potions 2026-11-10 (headless tests; HUD icons not built). A3 start spells 2026-11-10 (headless tests; autocalc spells are A3b). A5a cast rules + host cast path 2026-11-10 (headless tests; cast input is A5b). Framework: `../../../superfargoth/docs/specs/effects.md`.
Ported from OpenMW `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` (paths under `apps/openmw/` unless noted; line numbers
approximate). Magic effect semantics are content mechanics: one implementation, ported 1:1 (ARCHITECTURE §1b; where
OpenMW deliberately differs from vanilla, follow vanilla). Cast chance, resist roll, reflect/absorb rolls, ingredient
eating and magnitude rolls are rules (classic = OpenMW, modern = framework defaults). There is no
`tickableeffects.cpp` at this commit: per-tick logic is in `mwmechanics/spelleffects.cpp` `applyMagicEffect`.

## Crates

- **`mw_effects`** (new, Bevy-free; deps `sf_effects`, `mw_stats`, `mw_records`/`tes3`; hakari `final-excludes`):
  MGEF table, source mapping (SPEL/ALCH/ENCH/INGR → `SourceDef`), magnitude stats, `OpenMwEffectRules` (classic),
  `MwModernEffectRules` (modern defaults with Morrowind numbers), request handlers' pure parts, `MwGmst` additions.
- Glue (no new Bevy crate): `mw_rpg_bevy` (`effects`: table setup, `Effects` on the player, NPCs, creatures at spawn,
  inventory potion use and equipment, save hooks), `mw_scripts_bevy` (MWScript), `mw_player_bevy` (cast input, HUD icons).

## MGEF → `EffectDef`

| MGEF field | `EffectDef` |
|---|---|
| index 0-142 | `key` = OpenMW's `ESM::MagicEffect` RefId name, case-folded (`fortifyattribute`, `drainhealth`); the index is kept for ESM effect lists |
| `school` (skill index) | `school` = the skill's `StatKey` (`destruction` ...) |
| `base_cost` | `base_cost` |
| flags | record flags OR `HardcodedFlags[index]` (`components/esm3/loadmgef.cpp` 13-207): `TargetSkill`/`TargetAttribute` → `arg: Stat(skill/attribute)`; `NoDuration`, `NoMagnitude`, `Harmful`, `AppliedOnce`, `NonRecastable`, `Unreflectable`, `CasterLinked`, `CastSelf/Touch/Target` → `ranges`; `AllowSpellmaking/Enchanting` → `crafting` |
| resistance | `resisted_by` / `weakened_by` from `MagicEffect::getResistanceEffect` / `getWeaknessEffect` (`loadmgef.cpp` 350-500), as magnitude stats; Fire/Shock/Frost Damage also resisted by Fire/Lightning/Frost Shield (`mwmechanics/spellresistance.cpp` `getEffectResistanceAttribute`) |
| particle, cast/bolt/hit/area statics and sounds, icon, colour, speed | `presentation` |

Stacking from the source class (below); `non_recastable` (bound items, summons) refuses a recast while active
(`spellcasting.cpp` `inflict` ~170, `sMagicCannotRecast`).

## Vanilla effects by archetype

| Archetype | Effects |
|---|---|
| `Modify` (arg) | Fortify Attribute, Fortify Skill (Permanent layer for abilities: `Flag_AffectsBaseValues`, `spelleffects.cpp` ~830) |
| `Drain` (arg) | Drain Attribute, Drain Skill (damage on start, restore same on end: stats-adapter "Effect mapping") |
| `Damage` / `Restore` (arg) | Damage Attribute/Skill (capped at modified, `damageAttribute` 87), Restore Attribute/Skill |
| `Pool` | Restore/Damage/Drain/Fortify Health, Magicka, Fatigue; Fire/Frost/Shock Damage, Poison, Sun Damage (Hurt on health; sun scale is a request input) |
| `Absorb` | Absorb Health/Magicka/Fatigue/Attribute/Skill |
| `MagnitudeStat` | Resist and Weakness to Fire/Frost/Shock/Magicka/Poison/Paralysis/Common/Blight/Corprus Disease/Normal Weapons; Reflect, Spell Absorption, Fire/Frost/Lightning Shield, Sanctuary, Fortify Attack, Chameleon, Invisibility, Silence, Sound, Blind, Paralyze, Burden, Feather, Jump, Levitate, Slowfall, Swift Swim, Water Breathing, Water Walking, Night Eye, Light, Detect Animal/Enchantment/Key, Telekinesis, Fortify Maximum Magicka, Stunted Magicka, Charm (disposition) |
| `Cure` | Cure Common/Blight/Corprus Disease, Cure Poison, Cure Paralyzation, Remove Curse, Dispel (`spelleffects.cpp` ~440-475) |
| `Request` | Open, Lock, Soultrap, Mark, Recall, Divine/Almsivi Intervention, Summon * (25), Bound * (11), Calm/Frenzy/Demoralize/Rally Humanoid/Creature, Turn Undead, Command Humanoid/Creature, Disintegrate Weapon/Armor, Corprus, Vampirism, Extra Spell (unused) |

Magnitude stats (`Value`, base 0, hidden group `effect`) are read by their consumers: resistances by the resist
rule; Chameleon/Invisibility by AI detection; Paralyze, Levitate, Jump, Slowfall, Swift Swim, Water Walking,
Feather, Burden by the character controller and carry capacity; Silence and Sound by the cast rule; Sanctuary and
Attack Bonus by combat; Light, Night Eye, Detect by presentation.

### First slice (A1)

Fortify/Drain/Damage/Restore Attribute and Skill; Restore/Damage/Drain/Fortify Health, Magicka, Fatigue; Fortify
Maximum Magicka (into `MwDerived` magicka max); Fire/Frost/Shock Damage; all Resist*/Weakness* as magnitude stats.
Water Breathing (0) and Swift Swim (1) joined as magnitude stats 2026-11-28 (EF-W, for swimming.md SW-8/SW-12),
after the AI settings in the stat table (indices 144, 145) so older indices stay put; Water Walking (2) 2026-11-29
(EF-WW, for swimming.md "Water Walking") at 146. It is a no-magnitude effect: the swim system reads it as running, not
by its magnitude.
Enough for potions, abilities, birthsigns and racial spells, diseases' attribute effects, and stats S8.

## Records → `SourceDef`

| Record | `SourceClass` | Notes |
|---|---|---|
| SPEL type 0 Spell | `Cast` | `cost` from `calcSpellCost` (`spellutil.cpp` 86: autocalc flag → rounded `getTotalCost`, else record cost); flags `F_Always` → `always_succeeds`, `F_PCStart` → `starts_known` |
| SPEL 5 Power | `Power { GameDays(1) }` | `Spells::canUsePower`/`usePower`: 24 game hours since last use (`spells.cpp` 200-216) |
| SPEL 1 Ability | `Innate` | Permanent layer; `ignore_resist` (`activespells.cpp` 115-126, 302) |
| SPEL 3 Disease, 2 Blight, 4 Curse | `Affliction { disease \| blight \| curse }` | cured by tag; Blight cure skips Corprus spells (`spells.cpp` 168-186) |
| ALCH | `Consumable` | all ranges applied to self, no area (`spellcasting.cpp` `cast(Potion)` 315); `Stack` |
| INGR (eaten) | `Consumable` | one effect from rule `mw.effects.ingredient_eat` (`spellutil.cpp` `rollIngredientEffect` 176) |
| ENCH 0 CastOnce, 2 WhenUsed, 1 WhenStrikes | `ItemCast { Once, OnUse, OnStrike }` | charge from `getEnchantmentCharge` (`spellutil.cpp` 118: autocalc × `iMagicItemCharge{Once,Strike,Use}`), cost per cast `getEffectiveEnchantmentCastCost` (96: `cost - cost/100 × (Enchant - 10)`, min 1); thrown/ammo do not spend charge; CastOnce untracked item (never stacks) |
| ENCH 3 ConstantEffect | `ItemConstant` | instance per equipped item `RefNum`; equip breaks Invisibility (`activespells.cpp` 315-345) |

**Stacking** (`activespells.cpp` `addToSpells` 484-501): key = (source record, caster, item). Not stackable:
innate/constant → `Ignore`; temporary → if the new effect indices are disjoint from the old ones they merge into the
old instance, else the old instance ends (`Replace`). Potions and ingredients are `Flag_Stackable` → `Stack`
(`spellcasting.cpp` 320, 395).

## Semantics to port (application order)

From `spelleffects.cpp` `applyMagicEffect` (1223-1400) and `applyProtections` (323-392):

1. Reflect and Spell Absorption only for temporary sources from another caster: each **active** Reflect / Spell
   Absorption effect is rolled in order, `roll0to99 < magnitude`; reflect re-inflicts on the caster with
   `ignoreReflect` (`activespells.cpp` 386-430); absorption drops the spell and gives the target magicka (`absorbSpell`
   291). Rule `mw.effects.protect` (one roll per active protection effect as input fields).
2. `onHit` for harmful effects from another actor (AI aggression; combat glue).
3. Resistance (`spellresistance.cpp` `getEffectResistance` 25-70): `x = (Willpower + 0.1 Luck) × fatigueTerm`,
   `x *= 50 / castChance` (caster's uncapped chance for spells), `roll = U[0,1] × 100` (minus resistance for
   `NoMagnitude`), `x <= roll` → 0 else (`NoMagnitude` → 100 or `roll / min(x, 100)`), then `min(x + resistance,
   100)`; multiplier `1 - r/100`; 0 → fully resisted (`sMagicPCResisted`). Rule `mw.effects.resist` (classic).
   Modern: `1 - min(resist - weakness, 100)/100`, no roll; a weakness has no end, as here.
4. Magnitude: `min + rollDice(max - min + 1)` (`roll` 47). OpenMW re-rolls rate effects every frame and multiplies by
   `dt` (clipped `min(timeLeft, dt)`); `AppliedOnce` effects roll once. **We roll once per effect** at creation
   (framework rule 3; owner question 3).
5. Rate effects (not `AppliedOnce`, not `NoMagnitude`): amount per second; minimum duration 1 s (`calcEffectCost`).
6. Removal at duration end reverts `AppliedOnce` effects (`onMagicEffectRemoved` 1403, `removeMagicEffect` ~1110-1200).
7. God mode skips Drain/Damage on the player (debug only; `Debug` cause).
8. Rest / wait / travel: `Skip { hours × 3600 / timescale }` (`actors.cpp` `rest` 1903-1940).

Deferred effects: Recall, Interventions, Invisibility wait for a nonzero tick (`spelleffects.cpp` ~1320). Corprus
worsens on the world clock (`activespells.cpp` `worsen` 186-197, `CorprusStats::sWorseningPeriod`): an `Affliction`
handler that re-applies its harmful effects each period. Levitate is removed where levitation is disabled
(`shouldRemoveEffect` 956).

## Casting rules

| Rule | Classic (`OpenMwEffectRules`) | Modern (`MwModernEffectRules`) |
|---|---|---|
| `mw.effects.cast_chance` | `calcSpellBaseSuccessChance` (`spellutil.cpp` 225-270: per effect `x = max(1,dur) × 0.1 baseCost × avg magnitude + area × 0.05 baseCost`, ×1.5 on target, × `fEffectCostMult`; lowest `2 × school skill - x` picks the school; `chance = skill - cost + 0.2 Wil + 0.1 Luck`), then `getSpellSuccessChance` (272-308): powers 100/0 by recharge, Silence → 0, non-spell 100, magicka check, `F_Always` 100, minus Sound magnitude, × fatigue term, clamp 0-100 | 1 when magicka ≥ cost; Silence refuses spells (nothing spent); Sound raises a spell's cost × (1 + Sound/100); powers ignore both (built A5a) |
| `mw.effects.cost` (content) | `calcEffectCost` (42-84) / `calcSpellCost` (86) | same (spellmaking, spell purchase, NPC AI use it) |
| roll | `roll0to99 >= chance` → fail, `sMagicSkillFail`, cost spent | no roll |
| skill use | `Spellcast_Success` on success, player only, if `spellIncreasesSkill` (332) | same through `UseSkill` |
| `mw.effects.item_charge` | `getEffectiveEnchantmentCastCost` (96) | same |

## Eating an ingredient (INV5)

`map_ingredient(fx, ingr, chance, roll)` (OpenMW 0.49.0 `675146bd`, `rollIngredientEffect`): only the first effect; none or no MGEF record: refused, nothing used up. Chance `(alchemy + 0.2 int + 0.1 luck) x fatigue term`; a roll 0 to 99 above it: no effect, the piece used up (`sNotifyMessage50`). Else `y = roll / min(chance, 100) x 0.25 chance`, duration `int(y)` (1 for NoDuration), magnitude `floor(0.05 y / (0.1 cost))` (`floor(y / (0.1 cost))` for NoDuration), at least 1, 1 for NoMagnitude. A 0/0 in `y` is 0. No Alchemy experience: that path does not exist in OpenMW.

## Potion use

Inventory "use" on an ALCH: glue removes one from the stack and sends `Inflict { source: alch id, caster: self,
entries: all ranges as self, area 0 }`; `Stack` (built A2: "As built (A2)"). Ingredient eat: `mw.effects.ingredient_eat` (`(Alchemy + 0.2 Int +
0.1 Luck) × fatigueTerm` vs `roll0to99`; duration and magnitude from `y = roll / min(x,100) × 0.25 x`), then
`Inflict` of the first effect only; failure → `sNotifyMessage50`. Both are `CastSpell::cast` (`spellcasting.cpp`
315-420). Item-use skill gain: `Enchant_UseMagicItem` for WhenUsed (`spellcasting.cpp` ~280).

## MWScript semantics

Bound in `mw_scripts_bevy` on the host, synchronous (scripting-adapter.md "MWScript semantics"). The slice pins line
numbers in OpenMW `mwscript/statsextensions.cpp` and `mwscript/miscextensions.cpp`.

| Function | Semantics → op |
|---|---|
| `AddSpell id` | `Learn` (book add; Ability/Disease/Curse start their instance at once, resistances ignored) |
| `RemoveSpell id` | `Forget` (book remove; its innate/affliction instance ends; unselect if selected) |
| `RemoveSpellEffects id` | `EndBySource { id }` (active instances from that source on the reference) |
| `RemoveEffects effect` | `Cure { Archetype(effect) }` without a roll |
| `GetSpell id` | book contains `id` |
| `GetSpellEffects id` | active set has a running source with record `id` (`ActiveSpells::isSpellActive`) |
| `GetEffect effect` | `ActiveSet::magnitude(effect, any) > 0` |
| `Cast id target` | scripted cast from the reference: no chance, no cost, no book check (`mScriptedSpell`); self entries on the caster, touch on `target`, target entries `Launch` toward `target` |
| `ExplodeSpell id` | scripted cast landing at the reference itself: self and touch entries on it, area entries exploded at its position |
| `GetMagicka`/`ModCurrentMagicka`... | stats (stats-adapter "Consumers") |
| `GetResist*` (`GetResistFire` ...) | magnitude stat value |
| `ModResist*` / `SetResist*` | `ModBase`/`SetBase` on the magnitude stat (base is script-owned) |

## Saves

Player: framework `sf.character` v4 `effects`; the init hook for `None` builds the book from race, birthsign and
class/record spells (`Spells::setSpells`, `addAutoCalc`, `spells.cpp` 307-333) and selects nothing. NPCs: overlay
blob `effects` v1 holds the book delta from the record plus running temporary sources. Vanilla ESS import is out of
scope. OpenMW stores used powers as timestamps (`spells.cpp` 243, 303): ours as `GameTime`.

## Classic vs modern

| Content (one implementation) | Rules (modern first, classic = OpenMW) |
|---|---|
| Effect semantics per archetype, flags, resist mapping, stacking key, cure filters, power 24 h, Corprus period, spell/enchant cost and charge, ability Permanent layer | cast chance and fizzle, resist roll, magnitude roll, reflect/absorb rolls, ingredient eating |

## Tests (exact, synthetic records unless marked)

MGEF flags OR hardcoded table; resist mapping per effect; each A1 archetype's ops; drain then restore then expiry
returns to base; potion stacks, same spell from same caster replaces, from two casters stacks; ability on
`AddSpell` and gone on `RemoveSpell`; power refused within 24 game hours; classic cast chance, resist and charge
against hand-computed OpenMW values with vanilla GMSTs; real install: every SPEL/ALCH/ENCH maps without unknown
effects.

## Build plan

| Slice | Deliverable | Test |
|---|---|---|
| **A1** table + first slice | `mw_effects`: MGEF table, magnitude stats in the stat table, A1 archetypes, SPEL/ALCH mapping | mapping and ops tests; real-install sweep |
| **A2** potions | inventory use → `Inflict`, stack, consume; HUD icon list | drinking a Restore Health potion heals over its duration |
| **A3** abilities + book init | race/birthsign/class spells, `Learn`/`Forget`, Permanent layer; stats S8 round trip | fortified attribute equal after a save round trip |
| **A3b** autocalc spells | `autoCalcPlayerSpells` (`F_PCStart`, after the birthsign): built 2026-12-22, `mw_effects/src/autocalc.rs`, `MwStats::skill_spells`; the dev start's `player` record (every skill 5) gets none, a chargen mage 8. `autoCalcNpcSpells` (autocalc NPCs, before race powers): built 2026-12-22, `auto_npc_spells`, `MwStats::actor_spells`, once when the NPC gets its sheet; OpenMW's "cheapest of any school" quirk kept, so an NPC may know more than the school limits' sum. An NPC whose effects were saved before this keeps its old book | spell picks against hand-computed OpenMW results |
| **A4** MWScript | the table above `live` | interp tests per function |
| **A5a** casting rules + host (built) | `OpenMwEffectRules` + `MwModernEffectRules`, `CastRequest`, self/touch casts, powers, console `cast` | chance formulas; power recharge |
| **A5b** cast input | cast action + selected spell (`mw_player_bevy`), HUD spell slot and fail messages, first-person spell hand (FP-3) | headless input → `CastRequest` |
| **A6** enchantments | constant effect on equip, on use, on strike (combat), charge | charge spent; constant follows the loadout |
| **A7** afflictions + requests | diseases, curses, cures, dispel; first requests (Open/Lock, Levitate, Paralyze) | cure removes by tag; dispel chance |

### A5b, as decided (2026-12-22, by the agents overnight, owner to confirm)

The drink's path (C32) is the pattern, so nothing new is invented.

**(a) Framework, built (headless tests in `sf_combat/tests/combat.rs` `a_cast_plays_the_move_of_the_readied_variant_...`):**
`ActionClass::Cast`; a sheet move's `cast: (release: s)` (class `[Cast]`) and `variant: ["name", ...]`; `Sense::variant` from the
component `sf_action_bevy::ActionVariant` picks the move (names are the game's); `sf_combat_bevy::CastCue { who, at: Start | Release |
Cancelled }`. The host latches what it casts at `Start`, casts at `Release`.

**(b) Host, built 2026-12-22** (`mw_player_bevy` `combat.rs` `ReadiedCast`, `withhold_cast`; `mw_rpg_bevy` `cast/readied.rs`; tests `the_cast_key_plays_the_readied_spells_move`, `the_readied_spell_is_cast_at_the_moves_release`; in the game: a self power and a heal). Release 0.93 s of a 2.0 s clip, the same for the three. A cast that would be refused withholds the move and the press says why (the step plans again at the release). One more way to cast needs: a file. Left: casts tried on an NPC, hostility and crime of a harmful touch, a glow. As planned:
- **`mw_player_bevy/src/combat.rs`**: component `ReadiedCast { variant: Option<TagId> }` like `QuickItem`; `withhold_item` also withholds
  `Cast` without one or while `Stance::Changing`, and writes `ActionVariant`; `set_stance` and `arm` keep the `Cast` bit as they keep `Item`'s.
- **Sheet** `sword_1h.ron`: `cast_self`, `cast_touch`, `cast_target` (variants `self`, `touch`, `target`), copied from `use`; slots
  `cast.self|touch|target` in `base/animation/sources.ron` as `use.drink`, fallback `Clip("SpellCast@self|touch|target")`. Release times: the
  clips' own `events::CAST_RELEASE` key (`mw_anim`), read them first. `mw_combat/src/lib.rs` tests count slots (26) and list clip
  lengths. Re-bake afterwards.
- **`mw_rpg_bevy/src/cast/readied.rs`** (new; the crate gets `mw_player_bevy`, already in its graph through `mw_scripts_bevy`; the other
  direction is a cycle): the readied spell is the book's own `selected()` (saved already), changed by `EffectOp::Select`; default = the
  first castable (`SourceDef::is_castable`) whose entries are not all `Range::Target`; the variant is the first entry's range, as OpenMW.
  `CastCue::Release` -> `CastRequest`; the touch target is the nearest `CombatSheet` body in a reach and cone (tunables, `CATALOG`).
- **Keys**: `Control::Cast` X / `LeftTrigger2`, `Control::NextSpell` Z / `DPadLeft` (free in play; UI uses them in menus only), bound in
  `spawn_controls`, `keybind-gameplay-*` strings.
- **Feedback**: `HudMarks` id `spell` (the name, a few seconds after a switch or cast), `Toasts` for `CastFailReason` (Fluent). Refuse a
  press the magicka does not cover before the clip plays: today's plan only runs at the release.
- **Something to cast**: a new player knows only race powers and birthsign spells; the start spells by skill are A3b (built).

**(c)** C8a projectiles for target spells (now dropped by `deliver_casts`; until then not offered). **(d)** The magic window: built (ui-adapter.md U-P6; `PickSpell`).
- **Later, on top**: spells as words (`docs/reviews/magic-brainstorm-2026-12-20.html`, ways A then B).

Later: bolts and area (with projectiles), summons, bound items, Mark/Recall/Interventions, Corprus, Vampirism, disease transmission on creature hits (`fDiseaseXferChance`; source location to find).
Soultrap: built, off by default (crafting-adapter.md "Soul capture").

## As built (A1, A2)

Moved to [archive/effects-adapter-history.md](archive/effects-adapter-history.md) (A1 table and mapping choices, A2
potions; HUD icon list not built: `HudView.effects` per effect key as `MWGui::SpellIcons`, glue `mw_player_bevy::hud`).

## As built (A3)

2026-11-10, headless tests (`mw_effects` 3, `mw_rpg_bevy::effects::tests` 3 + 1 ignored bug, `mw_saves_bevy` 1); not
run in game. `mw_effects/src/book.rs`: `MwSource::source_def` (affliction → cure tag `disease`/`blight`/`curse`,
`Recharge::GameDays(n)` → `GameMinutes::days(n)`, spells and powers take their first effect's school as `skill`, A5
picks the caster's weakest school per cast; `cost` stays `calcSpellCost`, `auto_cost` the record flag),
`source_table` (every SPEL in record order, first record of an id) and `start_spells` (lists in order, each id once,
ids without a SPEL skipped and warned: `spells.cpp` `addSpell` 85-89, `addAllToInstance` 317-326). Glue:
`effects::add` inserts `SourceTableRes` (spells made in play join it: `show_made_spells`); `EffectLoad::learn` / `learn_in_world` run `Learn` ops through
`apply_book` at spawn and return the owner's modifiers, applied on the building sheet before it settles (new
character: full pools at the fortified max, as `buildPlayer`'s current = modified). Lists (`stats::MwStats`):
`actor_spells` = NPC race powers then record spells (`npc.cpp` 311-374), creature record spells (`creature.cpp`
154-156); `player_spells` = the `player` record's race powers then the birthsign's spells, never the record's own list
(`mechanicsmanagerimp.cpp` `buildPlayer` 154-176). Birthsign: `stats::PlayerBirthsign` (chargen's choice; none in the
dev start; not saved, the book holds it). The race is always the record's (OpenMW adds race powers only once a race
is chosen; our dev start skips chargen with the record's race).

Saves (owner: the whole active set, never re-learned on load): player `None` effects (a v3 save, a save from before
A3) learns the start spells, `Some` restores only; the player's effects are now saved even when empty, so a book
emptied in play stays empty. NPC: saved effects restore (with or without a saved sheet: an untouched sheet with
abilities has only its `effects` blob, now built from the record plus the restored modifiers); no saved effects learns
the record's lists. Verified: Strength 50 (40 + birthsign 10) and an NPC's 45 (40 + 5) equal after a round trip, not
60 / 50. Fortify Maximum Magicka 5 (The Mage style) gives magicka 60 from 40 and leaves on `Forget`.

**Fixed 2026-11-10 (pool fortifies):** an ability's Fortify Magicka (lost on the derived pool: 40 / 40 before, after
`Learn` and after `Forget`) is a `Permanent` `AddModifierShift` (60 / 60, kept through Intelligence changes, `Forget`
takes 20 off max and current); temporary Fortify Health / Magicka / Fatigue map to `PoolMode::Boost` (OpenMW
`adjustDynamicStat`: 40 / 40 + 40 reads 80 / 40, the end takes 40 back, below zero allowed). Tests: `mw_rpg_bevy`
`an_ability_fortify_magicka_raises_the_maximum`, `a_temporary_pool_fortify_...`, `mw_saves_bevy`
`pool_fortifies_survive_a_save_round_trip`. Gaps: an NPC that forgets every start spell and has nothing
active writes no blob when it had none, so it relearns on respawn (A4 `RemoveSpell` must write an empty blob);
`NewGameSheets` (dialogue without an app) has no abilities.

## As built (A5a)

2026-11-10, unit tests (`mw_effects::tests_cast`, 8) and headless tests (`mw_rpg_bevy::cast::tests` 3, `mw_saves_bevy`
`a_used_power_still_recharges_after_a_save_round_trip`); not run in game. `mw_effects/src/cast.rs`: classic
`OpenMwEffectRules { fx, effect_gmst, gmst }` and modern `MwModernEffectRules` (the game's, `effects::add`), both
`CastModel` with `LandModel` / `ItemModel` delegated to `StandardEffectRules` until A6/A7. Rules as pure fns:
`base_success_chance` (`calcSpellBaseSuccessChance`: weakest school from the entries in record units, areas back to
whole feet), `success_chance` (`getSpellSuccessChance`, capped), `roll_chance` (OpenMW's `roll0to99 < chance` is exactly
`u < ceil(chance)/100`), `modern_cast`, `spell_school` (for the S9 skill use). Classic plan: `NoMana` when a cost above
0 exceeds current magicka (`startSpellCast`, nothing spent), else the cost and the chance; Silence = chance 0, so a
silenced caster fizzles **with the cost spent**, as OpenMW; a power is 100 (silenced or not); fatigue term from
`MwGmst` (`fFatigueBase` 1.25, `fFatigueMult` 0.5), `fEffectCostMult` 0.5 (vanilla values as `MwGmst::vanilla`,
not checked against an install here). Modern plan: chance 1, Silence refuses spells (`Silenced`, nothing spent), Sound
raises a spell's cost × (1 + Sound/100), powers free of both. Silence and Sound became magnitude stats
(`mw_stats::MAGNITUDE_STATS` 24, appended; MGEF 46 / 48 `MagnitudeStat` defs). Verified: two-school spell 57.375 %
→ 58 % roll; fizzle spends 12 of 50; refused at 2 < 12; power used at 0, refused at `DAY - 1`, cast at `DAY`; ability
and disease `NotCastable`; modern Sound 50 → 18 for 12.

Host (`mw_rpg_bevy/src/cast.rs`): `CastRequest { player, source, target }` (Update) → `EffectCommand(Player(HOST_KEY),
[Cast])` with seed `tick << 32 | 1 << 31 | n`, host player only; `deliver_casts` (`EffectSystems::Requests`): `Touch`
→ `Inflict` on the contact (one tick later), `Launch` logged and dropped (no projectiles); `report_casts` logs the
player's outcomes; `console_cast` behind the dev console's `cast <spell>` (`mw_devtools_bevy`; learns first if unknown;
touch at the click-selected actor). Not built: fatigue loss per cast (`fFatigueSpellBase`/`Mult`, 0 in vanilla per the
OpenMW source), god mode, `Spellcast_Success` skill use, failure sound and message boxes, the rule-set choice (classic
is selectable only in code), MWScript `Cast` (A4), the cast input (A5b).

## As built (A6, worn items)

2026-12-22, headless tests (`mw_rpg_bevy::worn::tests`), not run in game. `mw_effects/src/enchant.rs` maps every ENCH type
with trigger, cost and full charge; `mw_rpg_bevy/src/worn.rs` makes constant ones act on the player while worn. The
item key is the loadout's `StackId`. `magic.worn.enabled` is off until tried (decided by the agents, owner to confirm).
The table follows records made in play, a load and a reloaded record file (`worn::follow_records`, called by `created`,
which also builds the equip rules `PcEquip` again, else nothing made in play could be worn); a worn item keeps its running effect until it is put on again. Worn healing does not revive (stats.md "Operations").
Left: breaking Invisibility, NPCs (no `Loadout` while alive).

## As built (A6, items cast by hand)

2026-12-22, headless tests (`mw_rpg_bevy::cast::items_tests`), not run in game. `mw_rpg_bevy/src/cast/items.rs`: `PickItem` or
the next-spell key puts a cast-on-use item or a scroll in the spell's place, the cast move's release sends
`ItemCastRequest` -> `EffectOp::UseItem`, and `ItemUsed` takes the charge (`mw.charge`, off one piece) or the scroll and
trains Enchant (`UseMagicItem` 1). Cost: `mw_effects::cast_charge`, both rule sets. Refill: `fMagicItemRechargePerSecond`
per second of play, read off the game clock (one game minute at a time), so rest and waiting count. OpenMW does the same
each frame (`engine.cpp` 296) and for skipped hours / time scale (`worldimp.cpp` 802-814). A dropped item keeps its charge
(`mw.loose` v2; v1 blobs still load).

Decided by the agents, owner to confirm: `magic.items.enabled` off until tried; the cast move plays (OpenMW casts items
at once); the key passes over items not worn, so it never swaps rings; the choice is not saved, a load goes back to the
book's spell (stack ids mean nothing in another bag). The magic window lists them (ui-adapter.md "Magic window"). Left: items in containers and on the ground
refilling (OpenMW refills loaded ones), breaking Invisibility, a failure sound.

## As built (A6, weapons that cast when they strike)

2026-12-22, headless tests (`mw_rpg_bevy::cast::strikes_tests`), not run in game. `mw_rpg_bevy/src/cast/strikes.rs`: a
landed melee blow (`HitLanded`) of the player, an NPC or a creature pays the weapon's charge (`cast_charge`, the attacker's
own Enchant) and casts its "cast on strike" enchantment: self entries on the attacker, touch and target entries on the
victim, no bolt. The player trains Enchant (`CastOnStrike` 3) and is told once per weapon that the charge is short. A guarded blow
casts too, a miss or a dodge does not. OpenMW `ca5e2576`: `mwmechanics/combat.cpp` 49-69, `spellcasting.cpp` 221-313,
`mwclass/npc.cpp` 573-675. The weapon: the player's `Wielded`; another's store, else what it holds after dark, else its record's. A living
NPC keeps the charge on its body (`StrikeCharge`), and its corpse holds the weapon as it was left. What lands on someone the blow killed
still lands (a soul trap will need it), but is no new attack (`cast/harm.rs`), else each such kill added an assault to the murder.

Decided by the agents, owner to confirm: `magic.strikes.enabled` off until tried; a blow that strikes several bodies casts on each and
pays for each while the charge lasts (OpenMW has one victim per swing); an NPC's weapon is full again after an unload or a load.
Left: arrows, bolts and thrown weapons (the combat lane calls `strikes::lands(.., ammunition: true)` and pays nothing), an entry's
area (only the victim is hit, as with touch spells), a failure sound, elemental shields, weapons enchanted in play (the
player's `DefenseRecords` do not follow records made in play, so such a weapon strikes as bare hands).

## As built (A6, what an item says of its magic)

2026-12-22, headless tests through the real screens (`mw_rpg_bevy` `inventory_ui::item_magic_tests`), not run in game. No switch of its own: it only
informs. `mw_rpg_bevy/src/item_magic.rs`: `ItemMagic::over` wraps a window's own catalog, so the bag (Carry and Wear), containers
and trade say the same: how it is cast, the charge left of full when it keeps one (`charge_of`: on strike, on use), a line per
effect in the magic window's words (`Page::item`). For every enchanted record, made in play too. A constant one names no time and
no target (OpenMW `ca5e2576` `mwgui/widgets.cpp` 443). While the switch of its kind is off (`magic.items.enabled`,
`magic.strikes.enabled`, `magic.worn.enabled`) the first line says that it does nothing yet, and follows the switch live.

Decided by the agents, owner to confirm: the charge stands with the text as "charge 12 / 80", not as an `inv.stat` number, which
would be one number without its full; containers and trade show it in their tooltip (`ItemInfo::line`, which it left out before).
Left: potions keep their list of names, without strength and time.

## Open questions (owner)

1. Modern casting never fizzles (Sound raises cost instead), classic keeps the roll: agreed? Owner 2026-11-08: default taken.
2. Modern resist deterministic, classic OpenMW's willpower/luck roll: agreed? Owner 2026-11-08: default taken.
3. Roll magnitude once (vanilla behaviour as we read it) rather than OpenMW's per-frame re-roll of rate effects? Owner 2026-11-08: default taken.
4. NPC temporary effects resume after unload (proposed) or are purged (OpenMW `ActiveSpells::unloadActor`)? Owner 2026-11-08: default taken.
5. `ModResist*` writes a magnitude stat's base: fine, or a script-owned modifier source instead? Owner 2026-11-08: default taken.
6. Modern Sound: a spell costs × (1 + Sound/100) (spec default "Sound raises cost"; vanilla lowers the chance): fine?
7. Modern Silence refuses the cast with nothing spent; classic keeps OpenMW (fizzle, magicka spent). Powers ignore both, as OpenMW: fine?
8. Classic rules are built but only selectable in code: wire a per-new-game rule-set choice now or with the classic option (ROADMAP `[p]`)?
