# Skill use call sites: OpenMW vs Scrib (2026-12-20, for BG-341)

OpenMW read at `ca5e2576` (gitlab.com/OpenMW/openmw, checked out, paths below relative to its root). Scrib at the working tree
(HEAD of `fix/swash-port`; `skill_use.rs` from `36ab93e0`). Use indices: `files/data/scripts/omw/skillhandlers.lua:176-198`.

## 1. OpenMW call sites

All go through `Class::skillUsageSucceeded` -> `LuaManager::skillUse` (`mwclass/npc.cpp:1020-1023`; `mwlua/luamanagerimp.cpp:694`)
-> Lua `_onSkillUse` (`skillhandlers.lua:233`). Note: the **Jump** site is C++, not Lua; only **Armor** is Lua.

| Skill / use | Index | Call site | Condition |
|---|---|---|---|
| Acrobatics Jump | 0 | `mwphysics/physicssystem.cpp:56-66` (`handleJump`, called 680) | player; actor's movement z input != 0 (jump requested); called only if the simulation runs (`willSimulate`). Not gated on being grounded here |
| Acrobatics Fall | 1 | `mwmechanics/character.cpp:2276` | player; landing from a jump (`mJumpState==InAir && !flying && solid && wasInJump`, 2244-2245); `healthLost > 0` (2250) **and** `healthLost <= acrobatics*fatigueTerm` (2269-2272, else knocked down, no use). Not when `inwater` (healthLost forced 0, 2247) |
| Athletics Run/Swim | 0/1 | `character.cpp:2136-2153` | player, horizontal move input != 0; swim: `inwater`; run: `isrunning && !sneak`; one use per whole second |
| Sneak AvoidNotice | 0 | `mwmechanics/actors.cpp:2012` (loop 1950-2020) | player sneaking (`MechanicsManager::isSneaking`, `mechanicsmanagerimp.cpp:372-383`: stance Sneak and on the ground, or airborne); timer `mSneakSkillTimer` (2008) accumulates `duration` unless detected; a use each time it exceeds `fSneakUseDelay` (2009-2011). Needs `avoidedNotice`: at least one living, non-allied observer within `min(fSneakUseDist, actorsProcessingRange)` and in line of sight who failed `awarenessCheck` (1985-2000). Any observer who notices resets the timer to 0. No observer -> no use (avoidedNotice stays false), but the timer still accumulates. Editor defaults: delay 1.0, dist 500 (`apps/opencs/model/world/defaultgmsts.cpp:1807-1808`; real values come from the game's GMST records) |
| Sneak PickPocket | 1 | `mwgui/pickpocketitemmodel.cpp:132` | player; a pickpocket attempt that was not detected (`pick()` false) |
| Security PickLock | 1 | `mwmechanics/security.cpp:68` | roll `roll0to99 <= x` succeeded; `x = (0.2*agi + 0.1*luck + sec) * pickQuality * fatigueTerm + fPickLockMult*lockLevel` (50-58); lock level > 0, tool has uses. Failure: no use |
| Security DisarmTrap | 0 | `security.cpp:119` | probe roll success; `x = ((0.2*agi + 0.1*luck + sec) + fTrapCostMult*trapCost) * probeQuality * fatigueTerm` (104-106). Failure: no use |
| Spellcast_Success | 0 | `mwmechanics/spellcasting.cpp:374-375` | `!mScriptedSpell`, caster is player, `spellIncreasesSkill` (type Spell and not flag Always, `spellutil.cpp:332-335`), after the success-chance roll passed (350-356; not checked under godmode). School = `getSpellSchool(spell, caster)` (`spellutil.cpp:325-330`), i.e. the school `getSpellSuccessChance` reports (school body not read: unconfirmed which effect it picks) |
| Armor HitByOpponent | 0 | `files/data-mw/scripts/omw/combat/local.lua:21-29` | in `applyArmor`, only when `healthDamage > 0`; the piece is `I.Combat.pickRandomArmor()`; skill from `getArmorSkill` (`combat/common.lua:98-112`: weight vs `fLightMaxMod`/`fMedMaxMod` times the armour type's GMST; no piece -> `unarmored`) |
| Block Success | 0 | `mwmechanics/combat.cpp:173` | blocker is the player, block succeeded |
| Weapon hit | 0 | `combat.cpp:276` | attacker is player, `validVictim` |

### Fall damage (`mwmechanics/character.cpp:282-312`, `getFallDamage`)
```
if h >= fFallDamageDistanceMin:
  x = max(0, (h - fFallDamageDistanceMin) - (1.5*acrobatics + jumpEffectMagnitude))
  a = fFallAcroBase + fFallAcroMult*(100 - acrobatics)
  dmg = (fFallDistanceBase + fFallDistanceMult*x) * a
```
Applied at 2253-2262 as `dmg * (1 - 0.25*fatigueTerm)` (skipped in godmode). Fall height `h` = sum of downward position
deltas while airborne: `mtphysics.cpp:259-267` (`addToFallHeight(-heightDiff)`; reset by `land()`, `creaturestats.cpp:387-395`, also when flying,
underwater or slow-falling). Editor default GMSTs: AcroBase 0.25, AcroMult 0.01, DistanceMin 400, DistanceBase 0, DistanceMult 0.07
(`defaultgmsts.cpp:1700-1704`; Morrowind.esm values were not read here: unconfirmed). Units are game units (h in units).

## 2. Scrib: does the trigger exist?

| Use | Status | Where |
|---|---|---|
| Acrobatics Fall | needs fall damage first. The landing signal exists: `sf_action` emits `EventKind::Land` with the impact speed `-state.body.air_vspeed` (`superfargoth/crates/sf_action/src/step.rs:437`, `:1063`), read today only by the camera (`mw_player_bevy/src/fp_feel.rs:60-69`) and combat feel (`sf_combat_bevy/src/feel.rs:55`). There is **no fall height** (only speed; no height accumulator) and no fall-damage code or GMST read anywhere (grep `fFallDamage|fall_damage`: nothing). Needs: a fall-distance accumulator (or speed->height via `v^2/2g`, a deviation to decide) plus the formula in `bevyrrowind/` (rules adapter), a health op and knockdown; then the use at the "wire" point in `movement_uses` (`skill_use.rs:149`) or a `Land` reader |
| Sneak | needs the seam. Sneak gait is known: `Gait::Sneak` (`mw_player_bevy/src/avatar.rs:164-166`). The per-observer check exists as a pure fn `mw_ai::awareness::awareness_check` (`mw_ai/src/awareness.rs:188`) but **nothing calls it** (grep over `bevyrrowind/crates` outside that file: no caller). Needs: observer query (range `fSneakUseDist`, LOS, non-allied, alive), a roll, the `Sneaker`/`Observer` inputs; then the timer + use in `skill_use.rs` |
| Sneak PickPocket | needs the seam: no pickpocket action found (unconfirmed; only a `Lockpick`/`Probe` verb class in `mw_interaction/src/activation.rs:65-66`) |
| Security | needs the seam only, partly. `superfargoth/crates/sf_crime/src/lock.rs:250-257` already returns `Attempt.skill: Option<SkillUse>`, but pick/probe requests are not handled by the host (`sf_crime_bevy/src/host.rs:391` "`Pick`/`Probe` come with `LW11`") and the rules' `skill` is `None` at `host.rs:121`. Wire: set the skill id from the sheet, and apply `Attempt.skill` as `StatOp::UseSkill` when LW11 lands |
| Spell schools | wire now. The cast exists: `mw_rpg_bevy/src/cast.rs:62-81` (`apply_cast_requests`), doc line 24 says the use is not yet there; `mw_effects::spell_school` exists (`mw_effects/src/cast.rs:242`, lib.rs:29). Needs only the success result of the roll (see open question) and the `spellIncreasesSkill` filter (type Spell, not Always) |
| Armor, Block, Jump | built; see 3 |

## 3. Disagreements in `skill_use.rs`

- **Jump** (`skill_use.rs:173`): ours fires on `Jump` pressed while grounded in Ground mode; OpenMW (`physicssystem.cpp:62-66`) on any jump request when the simulation runs, no ground test. Ours is stricter; harmless, arguably better. The module doc (line 16) calls the site Lua: it is C++.
- **Armor** (`skill_use.rs:11-13,127-131`): OpenMW grants only when `healthDamage > 0`, and picks the piece at random (`pickRandomArmor`), the skill by the piece's weight vs `fLightMaxMod/fMedMaxMod`. Ours fires on every un-held hit cue whatever the damage, by the cue's material. Zero-damage hits would grant a use. The doc line 12 "call site is in the Lua combat script, not read" is now read: `local.lua:29`.
- **Block** (`skill_use.rs:120-124`): OpenMW only if the blocker is the player and `blockerStats.setBlock` path ran (`combat.cpp:173`): matches.
- **Athletics run** (`skill_use.rs:164`): OpenMW needs input `vec.x/y != 0` and `isrunning && !sneak` (`character.cpp:2134,2147`); ours needs velocity > 0.1 and gait Run/Sprint: close. Swim ours requires velocity > 0.1; OpenMW uses `inwater` + input: equal in practice.
- **Security use kinds** (`sf_crime/src/lock.rs:251-254`): Pick -> 0, Probe -> 1. OpenMW: `Security_DisarmTrap = 0`, `Security_PickLock = 1` (`skillhandlers.lua:193-194`; `loadskil.hpp:69-70`). **Reversed**: pick must be 1, probe 0. Fix before wiring.
- `skill_use.rs` has no `kind` constants for Acrobatics Fall (1), Sneak (0/1), Security, Spellcast (0) yet.

## Open questions
- Which effect's school `getSpellSuccessChance` returns (`spellutil.cpp`, not read to the end): needed to confirm `mw_effects::spell_school` agrees.
- Fall height vs speed: OpenMW accumulates height per frame; Scrib has speed only. A faithful port needs the accumulator (the owner's "modern" rule allows a speed-based formula, but then the GMST tuning differs).
- Real GMST values from Morrowind.esm for the fall and sneak settings (the loader reads them via the records; not checked here).
