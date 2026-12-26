# Third-party notices

Code ported into superfargoth (and, where marked, into the game under `bevyrrowind/`) from other projects,
with their licences. Dependencies pulled through Cargo carry their own licence files and are not listed here.

## bevy-aqua

- Source: https://github.com/sayhisam1/bevy-aqua, version 0.1.3, commit `98d755ff1ff13c509d8616bd41afeab403ae1409`.
- Licence: MIT OR Apache-2.0 (used here under MIT). The upstream `LICENSE-MIT` has no copyright line;
  the holder is recorded as "bevy-aqua contributors" (maintainer: sayhisam1).
- Ported into: `crates/sf_water/src/spectrum.rs` (JONSWAP peak and alpha relations, integer hash,
  Box-Muller pair), with the changes listed in that file's header.

```text
MIT License

Copyright (c) bevy-aqua contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## skyrim-delirium (game only)

- Source: https://github.com/YoucefNabil/skyrim-delirium, commit `e44cb38d54bd79d8f2b54cc863a0df36df7e0542`:
  `fit-test/examples/make_character.rs` (character generator) and `tools/skel_joints.py` (the Spine3 joint rule).
- Licence: GPL-3.0-only (the full text is the repository's `LICENSE`, identical to the GNU GPL v3 at
  https://www.gnu.org/licenses/gpl-3.0.txt). No copyright line upstream; the holder is recorded as
  "skyrim-delirium contributors" (maintainer: YoucefNabil).
- Ported into: `bevyrrowind/crates/mw_delirium/src/body.rs` (the game, not the framework; the crate is
  GPL-3.0-only), with the changes listed in that file's header. The crate also links delirium-physics
  (github.com/PVCPC/delirium-physics, GPL-3.0-only; since 2026-11-19 through its modified fork
  github.com/ronokopl/delirium-physics-no-game, commit `cb8ccec`, GPL-3.0-only, whose stand-in engine numbers replace
  GTA IV's) as a Cargo git dependency. The game app's `delirium` feature
  (on by default since 2026-11-05, off 2026-11-10 to 2026-11-19, release builds included) links both, so default game binaries are GPL-3.0-only;
  the GPU-vendor permission (`LICENSE-EXCEPTION.md`) doesn't extend to this code.
- Vendored (altered, 2026-11-30): the fork's `crates/delirium` at `cb8ccec` is copied to `bevyrrowind/vendor/delirium`
  with its `LICENSE`; only its `Cargo.toml` changed (Bevy pins `=0.20.0` widened to `0.20`, stated at the top of the
  file); sources unchanged (`bevyrrowind/vendor/README.md`).

## OpenMW Clockwork (sunsoft directional PCSS)

- Source: https://github.com/OursCodeur/openmw branch `clockwork-alpha`, commit `c5e5a9a6362c35512823884753d2d5284af204fa`:
  `files/shaders/lib/light/sunsoft.glsl` (author: Thomas Portal).
- Licence: GPL-3.0-or-later (the full text is identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt).
- Ported into: `superfargoth/vendor/bevy_pbr/src/render/shadow_sampling.wesl` (`sample_shadow_map_directional_pcss`, H2 world-unit sun PCSS with analytic receiver slope and world-meter penumbra scale across cascades), combined with the rotated blocker search kernel from `bevyengine/bevy#22272`.

## OpenMW Clockwork (surface weather)

- Source: https://gitlab.com/OursCodeur/openmw branch `clockwork-alpha`, commit `c5e5a9a6362c35512823884753d2d5284af204fa`:
  `files/shaders/lib/light/surface.glsl` (`surfaceExposure`, `surfaceWater`).
- Licence: GPL-3.0-or-later (the full text is identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt).
- Ported into: `superfargoth/crates/sf_surface_bevy/src/layer.wesl` (shelter exposure: 6-texel tent over nine gathers,
  cover ramp, slope rise; wall streaks, wall and down-facing wetness, wet saturation; constants re-calibrated in meters)
  and its CPU twin `superfargoth/crates/sf_surface/src/layer.rs` (surface-weather.md W3).
- Also W2b (technique, no code): partial leaf shelter (`roofLeaves`, `LEAF_HOLD`) re-done as a separate canopy depth
  map in `layer.wesl`; rain washing ash (`sWashRate`) and quickening snow melt (`apps/openmw/mwrender/clockwork/scene/
  surfaceweather.cpp`) as linear wash rates in `superfargoth/crates/sf_surface/src/lib.rs` (`SurfaceTuning`).
- Also W4: the rain ring profile of `files/shaders/lib/water/rain_ripples.glsl` (`blip`, `blipDerivative`, `circle`,
  trailing rings; GPL-3.0 OpenMW code as Clockwork carries it, same commit) and the shape of `surfaceWater`'s puddle
  height branch, rewritten in WGSL in `layer.wesl` (`surface_ring`, `surface_drops`, `surface_puddle`) with the CPU
  twin in `layer.rs` (`ring`, `blip`, `puddle`); hash, grids and constants are ours, in meters.

## openmw-rtx (albedo de-lighting)

- Source: https://github.com/xorza/openmw-rtx, commit `f2f8b2d5b2cb142d1b454b3bb1815f4552980562`:
  `components/rtx/image/shadingmap.hpp` / `.cpp`, `components/rtx/shaders/shadingmap.h`,
  `components/rtxvulkan/shaders/texture/shadingsum.comp` / `shadingmap.comp`, `components/rtxvulkan/shaders/lib/ground.glsl`
  (`delitTexel`), constants from `components/rtx/shaders/look.h`, `scene.h`, `colour.h`; tests from
  `apps/components_tests/rtx/image/shadingmap.cpp`.
- Licence: GPL-3.0 ("GPLv3, as upstream" OpenMW; the full text is the repository's `LICENSE`, identical to the GNU GPL v3
  at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the openmw-rtx and OpenMW contributors (maintainer: xorza).
- Ported into: `superfargoth/crates/sf_texture/src/delight.rs` (the shading grid estimate and its apply step) and its
  tests, with the changes listed in that file's header.

## OpenMW (character stats)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwclass/npc.cpp` (`autoCalculateAttributes`, `autoCalculateSkills`, `round_ieee_754`,
  `Npc::ensureCustomData`, `getCapacity`), `apps/openmw/mwclass/creature.cpp` (`ensureCustomData`, `getSkill`,
  `getCapacity`), `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp` (`buildPlayer`), `apps/openmw/mwmechanics/
  npcstats.cpp` (`updateHealth`), `apps/openmw/mwmechanics/creaturestats.cpp` (`recalculateMagicka`, fatigue in
  `setAttribute`, `getFatigueTerm`), `apps/openmw/mwmechanics/stat.cpp` (`DynamicStat::setCurrent`) and
  `apps/openmw/mwmechanics/spelleffects.cpp` (`damageAttribute`/`damageSkill` cap); stats S3:
  `apps/openmw/mwmechanics/actors.cpp` (`calculateRestoration`, `getRestorationPerHourOfSleep`,
  `restoreDynamicStats`), `apps/openmw/mwworld/class.cpp` (`getNormalizedEncumbrance`),
  `files/data-mw/scripts/omw/playerskillhandlers.lua` (skill progression and level-up options),
  `files/data/scripts/omw/skillhandlers.lua` (`skillUsed` gain), `apps/openmw/mwmechanics/npcstats.cpp` (`levelUp`,
  `getLevelupAttributeMultiplier`, `hasSkillsForRank`), `apps/openmw/mwgui/levelupdialog.cpp` (picks, cap 100),
  `apps/openmw/mwdialogue/filter.cpp` (faction rank skill/reputation requirements, `RankRequirement`); stats S6: `filter.cpp`
  (`getSelectStructInteger`, `testSelectStructNumeric`, `getSelectStructBoolean`, `testPlayer`: the PC and speaker stat
  functions), `apps/openmw/mwclass/armor.cpp` and `clothing.cpp` (`getValue`, for `PcClothingModifier`); stats S7
  (2026-11-08): `apps/openmw/mwscript/statsextensions.cpp` (attribute, skill, dynamic, level, crime and faction
  opcodes, `modStat`, `getDialogueActorFaction`), `apps/openmw/mwscript/dialogueextensions.cpp` (`Op*Reputation`),
  `npcstats.cpp` (`setFactionRank`, `setReputation`), `stat.cpp` (`DynamicStat::getRatio`); disposition and persuasion
  (2026-11-08): `mechanicsmanagerimp.cpp` (persuasion ratings, `getDerivedDisposition`,
  `getPersuasionDispositionChange`), `apps/openmw/mwdialogue/dialoguemanagerimp.cpp` (`persuade`), and GMST defaults
  from `apps/opencs/model/world/defaultgmsts.cpp`.
- Licence: GPL-3.0 (OpenMW: "GNU General Public License version 3"; the full text is the repository's `LICENSE`,
  identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_stats/src/{init,derived,progression,faction,gmst}.rs`, `mw_rpg/src/{stats,equip}.rs` (S6),
  `mw_rpg/src/script_stats.rs` (S7), `mw_rpg/src/{disposition,persuasion}.rs` (the game; f32 arithmetic in OpenMW's order,
  differences listed in the module docs) and, for the two stat semantics only, `superfargoth/crates/sf_stats/src/ops.rs`
  (`set_current`, capped `StatOp::Damage`).

## OpenMW (character creation)

- Source: https://github.com/OpenMW/openmw, commit `00c983a732bc910914db6693f82f9d4a0664ba89`:
  `apps/openmw/mwgui/charactercreation.{hpp,cpp}` (the stage `CSE`, `spawnDialog`, `handleDialogDone`, the Back and
  review handlers), `textinput.cpp` (`onOkClicked`), `race.cpp`, `class.cpp`, `birth.cpp`, `review.cpp` (what each window
  shows) and the sizes of `files/data/mygui/openmw_chargen_*.layout`.
- Licence: GPL-3.0, as above. Holder: the OpenMW contributors.
- Ported into: `superfargoth/crates/sf_rpg/src/chargen/walk.rs` (the order of windows, for any list of them), `questions.rs` (the
  walk through questions) and `build.rs` (values that change places) beside it,
  `bevyrrowind/crates/mw_rpg_bevy/src/chargen_windows.rs`, `chargen_ways.rs`, `chargen_questions.rs` (and its tests: the table of
  results) beside it, `bevyrrowind/base/records/chargen.ron` and `chargen_questions.ron` (that table as data);
  `superfargoth/crates/sf_ui/src/turn.rs` (the slider that turns the figure, `race.cpp`).

## OpenMW (combat formulas)

- Source: https://gitlab.com/OpenMW/openmw, commit `4e718b5`: `apps/openmw/mwmechanics/{combat,creaturestats,actors,character,difficultyscaling}.cpp`,
  `apps/openmw/mwclass/{npc,creature}.cpp`, `files/data-mw/scripts/omw/combat/{common,local}.lua`.
- Licence: GPL-3.0, as below. Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_combat/src/classic.rs` (each function names its source).

## OpenMW (eating an ingredient)

- Source: https://github.com/OpenMW/openmw, tag openmw-0.49.0, commit `675146bd`: `apps/openmw/mwclass/ingredient.cpp`
  (`Ingredient::use`), `apps/openmw/mwmechanics/spellutil.cpp` (`rollIngredientEffect`) and
  `apps/openmw/mwmechanics/spellcasting.cpp` (`CastSpell::cast(const ESM::Ingredient*)`);
  gear wear (`mw_rpg_bevy` `wear.rs`): `apps/openmw/mwmechanics/combat.cpp` (`reduceWeaponCondition`, the shield in
  `blockMeleeAttack`), `files/data-mw/scripts/omw/combat/local.lua` (`applyArmor`) and
  `files/data/scripts/omw/mechanics/globalcontroller.lua` (`onModifyItemCondition`).
- Licence: GPL-3.0 (OpenMW: "GNU General Public License version 3"; the full text is the repository's `LICENSE`,
  identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_effects/src/source.rs` (`map_ingredient`, `ingredient_chance`; the game; behaviour
  and f32 arithmetic in OpenMW's order, one difference in the docs: a 0/0 in `y` is 0).

## OpenMW (alchemy)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwmechanics/alchemy.cpp` (`toKey`, `listEffects`, `applyTools`, `updateEffects`, `addPotion`,
  `getAlchemyFactor`, `countPotionsToBrew`, `addIngredient`, `knownEffect`, `createSingle`) and
  `components/esm3/loadingr.cpp` (arguments an effect does not take are cleared).
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_crafting/src/alchemy.rs` (the game; Rust, f32 arithmetic in OpenMW's order, the
  differences in the file's header).

## OpenMW (spellmaking)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwgui/spellcreationdialog.cpp` (the known effects, a new entry and its limits, the cost and the price,
  `onBuyButtonClicked`'s refusals) and `apps/openmw/mwmechanics/spellutil.cpp` (`calcEffectCost`, `PlayerSpell`).
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_crafting/src/spellmaking.rs`, `bevyrrowind/crates/mw_effects/src/source.rs` and, the
  purchase, `bevyrrowind/crates/mw_rpg_bevy/src/dialogue/spellmaking.rs` (the game; Rust, f32 arithmetic in OpenMW's
  order, the differences in the first file's header).

## OpenMW (weather ambient by time of day)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwworld/weather.cpp` (`TimeOfDayInterpolator::getValue`, `lerp`, the `TimeOfDaySettings` set up in
  `WeatherManager::WeatherManager`, the ambient blend in `calculateTransitionResult`) and
  `apps/openmw/mwworld/weather.hpp` (`TimeOfDaySettings::addSetting`).
- Licence: GPL-3.0 (OpenMW: "GNU General Public License version 3"; the full text is the repository's `LICENSE`,
  identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_weather/src/ambient.rs` (the game; differences in the module docs: linear decode and
  luminance normalisation after OpenMW's gamma-space interpolation).

## OpenMW (moons)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` (the moon code is
  unchanged on master as of 2026-11-17): `apps/openmw/mwworld/weather.cpp` and `weather.hpp` (`MoonModel`:
  `calculateSettings`, `buildCycle`, `calculateState`, `hoursUntilVisible`, `hoursUntilInvisible`, `hourOfDay`,
  `dayOfCycle`, `riseHour`, `handoverHour`, `rotation`, `angle`, `phase`, `shadowBlend`, `hourlyAlpha`,
  `earlyMoonShadowAlpha`, `safeDivide`, its constants), `apps/openmw/mwrender/skyutil.cpp` (`Moon::setState`
  direction, `CelestialBody` quad size, `Moon::setPhase` texture names), `apps/openmw/mwrender/sky.cpp` (moon scale
  `Moons_*_Size / 115`) and `files/shaders/compatibility/sky.frag` (`paintMoon` blend).
- Licence: GPL-3.0 (OpenMW: "GNU General Public License version 3"; the full text is the repository's `LICENSE`,
  identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_weather/src/moons.rs` (the game; f32 arithmetic in OpenMW's order) and its use in
  `bevyrrowind/crates/mw_environment_bevy/src/night_sky.rs`.

## OpenMW (book markup)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwgui/formatting.cpp` (`BookTextParser::next`, `parseTag`, `BookFormatter::markupToWidget`, `handleDiv`,
  `handleFont`), `components/misc/resourcehelpers.cpp` (`correctBookartPath`, `correctResourcePath`) and
  `components/fontloader/fontloader.cpp` (`getFontForFace`).
- Licence: GPL-3.0 (OpenMW: "GNU General Public License version 3"; the full text is the repository's `LICENSE`,
  identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_ui/src/book.rs` (the game; deviations in the module docs: `<FONT>` restyles inline
  instead of breaking the line, malformed tags are repaired instead of throwing).

## OpenMW (magic effects)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `components/esm3/loadmgef.cpp` (HardcodedFlags, effect names, GMST ids, resistance and weakness maps),
  `apps/openmw/mwmechanics/spellutil.cpp` (`calcEffectCost`, `getTotalCost`, `calcSpellCost`),
  `apps/openmw/mwmechanics/spellresistance.cpp` (`getEffectResistanceAttribute`) and `apps/openmw/mwworld/esmstore.cpp`
  (effect-list validation); potions (adapter A2, 2026-11-10, behaviour only): `apps/openmw/mwgui/inventorywindow.cpp`
  (`useItem`), `apps/openmw/mwclass/potion.cpp` (`use`, the `Drink` sound), `apps/openmw/mwworld/actionapply.cpp`,
  `apps/openmw/mwclass/actor.cpp` (`consume`), `apps/openmw/mwmechanics/spellcasting.cpp` (`cast(Potion)`) and
  `apps/openmw/mwmechanics/activespells.cpp` (`addToSpells`: stackable sources); start spells (adapter A3, 2026-11-10):
  `apps/openmw/mwmechanics/spells.cpp` (`addSpell`, `setSpells`, `addAllToInstance`), `apps/openmw/mwclass/npc.cpp` and
  `creature.cpp` (`getCreatureStats`: race powers, record spells) and `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp`
  (`buildPlayer`: race powers, birthsign spells); casting (adapter A5a, 2026-11-10): `spellutil.cpp`
  (`calcSpellBaseSuccessChance`, `getSpellSuccessChance`, `getSpellSchool`, `spellIncreasesSkill`), `spellcasting.cpp`
  (`cast(Spell)`: the fizzle roll), `apps/openmw/mwworld/worldimp.cpp` (`startSpellCast`: magicka check and deduction),
  `spells.cpp` (`canUsePower`, `usePower`) and `apps/openmw/mwmechanics/creaturestats.cpp` (`getFatigueTerm`); soul trap
  (2026-12-23): `apps/openmw/mwmechanics/actors.cpp` (`soulTrap`, `killDeadActors`), `apps/openmw/mwclass/misc.cpp`
  (`isSoulGem`, `getToolTipInfo`) and the `fSoulgemMult` default of `apps/opencs/model/world/defaultgmsts.cpp`;
  recharging (2026-12-23): `apps/openmw/mwmechanics/recharge.cpp` (`rechargeItem`), `apps/openmw/mwworld/actionsoulgem.cpp`
  and `apps/openmw/mwgui/recharge.cpp`.
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_effects` (the game; written 2026-11-08, untested; `book.rs` A3, `cast.rs` A5a),
  `bevyrrowind/crates/mw_rpg_bevy/src/item_use.rs` (A2), `effects.rs` / `stats.rs` (A3 start spells), `cast.rs` (A5a) and
  `cast/souls.rs` with `bevyrrowind/crates/mw_rpg/src/souls.rs` (soul trap), `recharge.rs` with
  `bevyrrowind/crates/mw_effects/src/enchant.rs` (recharging).

## OpenMW (barter and service prices)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `apps/openmw/mwmechanics/mechanicsmanagerimp.cpp` (`getBarterOffer`, 563-590), `apps/openmw/mwgui/tradewindow.cpp`
  (38-114, 447-457, 608-645), `trainingwindow.cpp` (118-121, 172-191), `travelwindow.cpp` (50-83, 203-213),
  `spellbuyingwindow.cpp` (54-59), `merchantrepair.cpp` (64-83); GMST defaults from
  `apps/opencs/model/world/defaultgmsts.cpp`.
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_rpg/src/services.rs` and GMST defaults in `bevyrrowind/crates/mw_stats/src/gmst.rs`
  (the game; written 2026-11-08, untested).
- Merchant rules (2026-11-08, services A2a): `apps/openmw/mwclass/npc.cpp` and `creature.cpp` (`getServices`,
  `getBaseGold`), `mwclass/*.cpp` (`canSell`), `mwclass/misc.cpp` (`isGold`), `components/esm3/loadnpc.hpp` (service
  bits, `AllItems`), `apps/openmw/mwgui/dialogue.cpp` (`updateTopicsPane`, `onSelectListItem`, restock),
  `mwbase/dialoguemanager.hpp` (`ServiceType`), `mwdialogue/dialoguemanagerimp.cpp` (`checkServiceRefused`),
  `mwgui/tradeitemmodel.cpp` (`update`), `mwgui/tradewindow.cpp` (`onOfferButtonClicked`),
  `mwmechanics/mechanicsmanagerimp.cpp` (`isBoundItem`), `mwworld/containerstore.cpp` and
  `mwgui/containeritemmodel.cpp` (restocking counts); ported into `bevyrrowind/crates/mw_rpg/src/barter.rs`.
- Persuasion menu (2026-11-08): `apps/openmw/mwgui/dialogue.cpp` (`PersuasionDialog`) and
  `files/data/mygui/openmw_persuasion_dialog.layout` (labels); ported into
  `bevyrrowind/crates/mw_rpg_bevy/src/dialogue/persuasion.rs`.
- Barter in the game host (2026-11-10, services TR1): `apps/openmw/mwgui/dialogue.cpp` (`updateTopicsPane`,
  `onSelectListItem`), `mwdialogue/dialoguemanagerimp.cpp` (`checkServiceRefused`, `applyBarterDispositionChange`),
  `mwdialogue/filter.cpp` (`testDisposition` inverted, `testSelectStruct` choice gate, `list`),
  `mwgui/tradewindow.cpp` (`onOfferButtonClicked`), `mwworld/containerstore.cpp` (`fill`); ported into
  `bevyrrowind/crates/mw_rpg_bevy/src/dialogue/services.rs` and `bevyrrowind/crates/mw_rpg/src/filter.rs`.
- Training (2026-11-10, services A3): `apps/openmw/mwgui/trainingwindow.cpp` (`setPtr` 75-104, `onTrainingSelected`
  163-210, `onTrainingFinished` 217-228, `getSkillForTraining` 230-235), `mwgui/timeadvancer.cpp`,
  `mwmechanics/actors.cpp` (`rest`), `mwworld/worldimp.cpp` (`advanceTime`), `mwworld/datetimemanager.cpp`
  (`advanceTime`, `setHour`, `setDay`, `getDaysPerMonth`), `files/data/scripts/omw/skillhandlers.lua`
  (`skillLevelUp` sources); ported into `bevyrrowind/crates/mw_rpg/src/training.rs` and
  `bevyrrowind/crates/mw_rpg_bevy/src/dialogue/services.rs`.
- Calendar globals (2026-11-23, clock C3b/C3c): `apps/openmw/mwworld/datetimemanager.cpp` (66-143 `setHour`, `setDay`,
  `setMonth`, `advanceTime`; 196-222 `setGlobalFloat`/`setGlobalInt`); ported into `bevyrrowind/crates/mw_rpg/src/calendar.rs`
  (`globals`, `apply_written`) and `mw_rpg_bevy/src/dialogue/services.rs` (`sync_clock`).

## OpenMW (MessageBox formatting)

- Source: https://github.com/OpenMW/openmw, commit `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f`:
  `components/misc/messageformatparser.cpp`, `components/interpreter/miscopcodes.hpp`,
  `components/compiler/lineparser.cpp`, `components/compiler/generator.cpp`; test vectors from
  `apps/openmw_tests/mwscript/testscripts.cpp`.
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_ui/src/message.rs` (the game; written 2026-11-08, untested).

## OpenMW (names and keys in a text)

- Source: https://github.com/OpenMW/openmw, commit `5ce1fd46087352ddd8d5425dc53005287799f647`:
  `components/interpreter/defines.cpp` (`fixDefinesReal`: what each word stands for with and without a speaker, the action
  words).
- Licence: GPL-3.0 (as above). Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_rpg/src/text.rs`, `mw_ui/src/message.rs` (`expand_actions`) and
  `mw_rpg_bevy/src/dialogue/key_words.rs` (the game).

## OpenMW (AI packages)

- Source: https://github.com/OpenMW/openmw, commit `b8285cc95d19e080fe0532f9f5154b0c3f727735`:
  `apps/openmw/mwmechanics/aiwander.cpp` (`getRandomIdle`, wander goals; `fastForward`, `fillAllowedPositions`,
  `addNonPathGridAllowedPoints`, `addPositionBetweenPathgridPoints`, `setCurrentPositionToClosestAllowedPosition`,
  `getNeighbouringNodes`) and `pathgrid.cpp` (`PathgridGraph::isPointConnected`, `getNeighbouringPoints`); commit
  `5f3aafb010a26b789b6a5e590b4e218d1ddf0cd9`: `apps/openmw/mwmechanics/aisequence.cpp` (`AiSequence::fill`, `stack`, `execute`'s repeat),
  `aipackage.hpp` (`Options`), the `makeDefaultOptions` of `aicombat.hpp`, `aiwander.hpp`, `aitravel.hpp`, `aiescort.hpp`, `aifollow.hpp`, `typedaipackage.hpp`, the constructors and duration/destination rules of `aiwander.cpp`,
  `aitravel.cpp`, `aiescort.cpp`, `aifollow.cpp`, `aiactivate.cpp`, `components/esm3/aipackage.hpp`, and the Fight rating of `combat.cpp` (`getFightTerm`, `getFightDispositionBias`, `getFightDistanceBias`, `getAggroDistance`, `isAggressionCapable`, `isAggressive`) with the aggression branch of `actors.cpp` (`Actors::engageCombat`), and the Flee rating and flee decision of `aicombataction.cpp` (`vanillaRateFlee`, `makeFleeDecision`, `prepareNextAction`'s anti-flee ratings, `ActionFlee`) and `aicombat.cpp` (`AiCombat::execute`, `attack`, `updateFleeing`), and the greeting of `actors.cpp` (`Actors::updateGreetingState`, `turnActorToFacePlayer`, `mTimerUpdateHello`), `actor.hpp`, `greetingstate.hpp` and `steering.cpp` (`smoothTurn`'s epsilon test).
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_ai/src/wander.rs`, `bevyrrowind/crates/mw_ai/src/fast_forward.rs`, `bevyrrowind/crates/mw_ai/src/packages.rs`, `bevyrrowind/crates/mw_ai/src/policy.rs` and `bevyrrowind/crates/mw_ai/src/settings.rs` (the game).

## OpenMW (start spells)

- Source: https://github.com/OpenMW/openmw, commit `5f3aafb010a26b789b6a5e590b4e218d1ddf0cd9`:
  `apps/openmw/mwmechanics/autocalcspell.cpp` (`autoCalcPlayerSpells`, `autoCalcNpcSpells`, `attrSkillCheck`, `calcWeakestSchool`,
  `calcAutoCastChance`).
- Licence: GPL-3.0, as for "OpenMW (book markup)". Holder: the OpenMW contributors.
- Ported into: `bevyrrowind/crates/mw_effects/src/autocalc.rs`.

## Veloren (erosion)

- Source: https://gitlab.com/veloren/veloren master commit `6c99b292e0c3cbb5ab9c76e2c2f83a3ce73b295c` (2026-11-10):
  `world/src/sim/erosion.rs` (`erode`, `get_lakes`, `get_multi_rec`, `get_multi_drainage`; file last changed in
  `07840f06fa49df612eccb9258099393bdd900eac`), itself a port of fastscapelib-fortran (GPL-3.0) and of Cordonnier, Bovy,
  Braun 2019. Read for comparison, not ported: fastscapelib `include/fastscapelib/flow/sink_resolver.hpp`,
  `basin_graph.hpp` (GPL-3.0, github.com/fastscape-lem/fastscapelib commit `b85cc6b1341241cbe4a1d3458ed7e3fa5a857f48`).
- Licence: GPL-3.0-or-later (the full text is identical to the GNU GPL v3 at https://www.gnu.org/licenses/gpl-3.0.txt).
- Ported into: `superfargoth/crates/sf_worldgen/src/lem/` (`mod.rs`: multi-receiver implicit stream power swept along
  the multi stack, lake water levels, local Newton for n != 1, Roering tangent diffusivity; `route.rs`: basin graph,
  lowest-pass tree, fill re-routing of flooded nodes, water surface, multiple receivers with the `0.5 + 0.6 S` exponent,
  multi stack, drainage), altered: steepest-slope receivers, fixed-order single-threaded reductions, one outside basin,
  breadth-first fill, sea and grid edge as fixed base level, optional fixed (anchor) cells, monotone line-split implicit
  diffusion instead of ADI, no sediment, soil or bedrock layer.

## wgpu-core (vendored, altered)

- Source: wgpu-core 30.0.2 (crates.io, 30.0.1 until 2026-11-30; https://github.com/gfx-rs/wgpu).
- Licence: MIT OR Apache-2.0 (`vendor/wgpu-core/LICENSE.MIT`, `LICENSE.APACHE`). Holder: the gfx-rs developers.
- Used in: every renderer crate through Bevy, as the copy in `vendor/wgpu-core`, which we altered: the
  `superfargoth patch` hunks in `src/command/` add an opt-in, default-off switch so a render pass walks each bind
  group's textures once, plus walk counters (`vendor/patches/superfargoth-wgpu-core-bind-group-walk-once.diff`).

## wgpu-hal (vendored, altered)

- Source: wgpu-hal 30.0.2 (crates.io; https://github.com/gfx-rs/wgpu).
- Licence: MIT OR Apache-2.0 (`vendor/wgpu-hal/LICENSE.MIT`, `LICENSE.APACHE`). Holder: the gfx-rs developers.
- Used in: every renderer crate through Bevy, as the copy in `vendor/wgpu-hal`, which we altered: the `superfargoth patch`
  hunks carry upstream pull request #11416 (commit `21e3c474`), staging buffers in host memory, with a switch of ours.

## wesl, wgsl-parse (vendored, altered)

- Source: wesl 0.6.0 and wgsl-parse 0.6.0 (crates.io; https://github.com/webgpu-tools/wesl-rs, tag `v0.6.0`).
- Licence: MIT OR Apache-2.0 (`vendor/wesl/LICENSE-MIT`, `LICENSE-APACHE`, `COPYRIGHT`; same files in
  `vendor/wgsl-parse`). Holder: the webgpu-tools contributors.
- Used in: shader composition, through Bevy's `bevy_shader`, as the copies in `vendor/wesl` and `vendor/wgsl-parse`,
  which we altered: the `superfargoth patch` hunks carry upstream pull request #320 (commit `7372b438f`), which links
  imported modules in a fixed order.

## infinitier_bik_decoder (vendored, altered)

- Source: infinitier_bik_decoder 0.1.0 (crates.io; https://github.com/ufoscout/infinitier), a port of FFmpeg's Bink decoder.
- Licence: GPL-3.0-or-later (our own licence text, `LICENSE`). Holder: Francesco Cina.
- Used in: `crates/sf_video` (video.md), through the copy in `vendor/infinitier_bik_decoder`, which we altered: the
  `superfargoth patch` hunk in `src/video.rs` refuses a block outside its plane.

## navmesh-rs / recastnavigation (vendored, altered)

- Source: navmesh-rs 0.2.6 (crates.io; https://github.com/Tavrin/navmesh-rs), a translation of recastnavigation
  (https://github.com/recastnavigation/recastnavigation) at commit `9f4ce64458dfae86e1239c525ddc219c4e9e06f1`.
- Licence: navmesh-rs's own code MIT OR Apache-2.0; the translated Recast and Detour sources zlib (below, also
  in `vendor/navmesh-rs/NOTICE`).
- Used in: `crates/sf_nav_recast` (nav.md NV2), through the copy in `vendor/navmesh-rs`, which we altered: the
  `superfargoth patch` hunks in `src/detour/query.rs` and `src/detour/mod.rs` make `DetachedQuery` public
  (`vendor/patches/superfargoth-navmesh-rs-detached-query.diff`), and the detail mesh keeps its work between the
  points it adds (`src/recast/detail.rs`, `vendor/patches/superfargoth-navmesh-rs-faster-detail-mesh.diff`; zlib clause 2: marked as altered here and there).
  `sf_nav_recast/src/build.rs` follows the Recast demo's `Sample_TileMesh::buildTileMesh` stage order and settings.

```text
Copyright (c) 2009 Mikko Mononen memon@inside.org

This software is provided 'as-is', without any express or implied
warranty.  In no event will the authors be held liable for any damages
arising from the use of this software.

Permission is granted to anyone to use this software for any purpose,
including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:

1. The origin of this software must not be misrepresented; you must not
claim that you wrote the original software. If you use this software
in a product, an acknowledgment in the product documentation would be
appreciated but is not required.
2. Altered source versions must be plainly marked as such, and must not be
misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution.
```

## cloudscape (clouds)

- Source: https://github.com/Fishypants/cloudscape, `index.html`, commit `3bd765e12016e016c66c17efe46278ca639da3a3`.
- Licence: MIT, Copyright (c) 2026 Michael Cook.
- Ported into: `crates/sf_atmos/src/noise2.rs` (CL-1: `pcg3d`, Perlin, Worley and Alligator cell noise, the
  shape, detail and curl bakes), with the changes listed in that file's header. Later slices CL-2..CL-5
  (`docs/specs/weather/clouds.md` "Port source: cloudscape") add the density and lighting ports here.

```text
MIT License

Copyright (c) 2026 Michael Cook

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## cloud-lab (sculpted cloud forms)

- Source: https://github.com/lovisdotio/cloud-lab, `engine/forms.mjs`, commit `ca81df11147cdfc32b9a65cac83fc8c7dc6e5ba3`.
- Licence: MIT, Copyright (c) 2026 Lovis Odin.
- Ported into: `crates/sf_atmos/src/forms.rs` (the seeded generator, the ellipsoid distance, the smooth union and the
  surface billows), and the layout of its eight cloud recipes as forms in the game's
  `weather/clouds.ron`, rescaled and reworked.

```text
MIT License

Copyright (c) 2026 Lovis Odin

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## ByroRedux (texture streaming)

- Source: https://github.com/matiaszanolli/ByroRedux, commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2` (owner
  decision 2026-11-30: port its texture streaming as directly as the language allows).
- Licence: MIT, copyright "2026 ByroRedux contributors".
- Ported into: `crates/sf_texture/src/stream/` (from `crates/renderer/src/texture_registry/{residency,budget,mod,upload,release}.rs`,
  `crates/renderer/src/texture_registry_tests.rs`, `crates/renderer/src/mesh.rs` texel density, `byroredux/src/texture_streamer.rs`)
  and `crates/sf_texture_bevy/src/stream*.rs` (the stream pool and the GPU level copy of `texture_streamer.rs` and
  `upload.rs`), with the changes listed in each file's header.

```text
MIT License

Copyright (c) 2026 ByroRedux contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## RayEngine (foam look: bubbles, lace, cover, whitewater)

- Source: RayEngine, commit `fee796c`, `shaders/surface/Waves.hlsli` (`FoamPattern`, `FoamLace`, `FoamCellPoint`,
  `FoamBubbleWalls`, `FoamDetail`), `shaders/water/Foam.h` (`FoamCover`, `FoamThickness`, `WhitewaterCover`),
  `shaders/surface/Ocean.hlsli` (`OceanWhitewaterSlope`), `shaders/library/Water.surface.hlsl` and `shaders/SceneAccess.hlsli`
  (how the cover is shaded).
- Licence: Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0). Its `NOTICE`: "RayEngine / Copyright 2026 Tyler Ray /
  Licensed under the Apache License, Version 2.0 (LICENSE)."
- Adapted into: `crates/sf_water/src/rayengine_foam.rs` and `crates/sf_water_bevy/src/shaders/water_foam.wesl` (`re_*`), used by
  `water_material.wesl` and `water_fall.wesl`; rewritten in Rust and WESL with the changes the module docs list (lattices wrap at
  the water's noise period, an integer hash for the lace, one whitewater height, our foam share mapped to its amount).

## Overgrowth

- Source: https://github.com/WolfireGames/overgrowth, commit `245fe4828631c84c0023d29d1525f5716ccb6106`,
  `Source/Objects/movementobject.cpp` (`DoHipIK`).
- Licence: Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0). Copyright 2022 Wolfire Games LLC. No `NOTICE` file.
- Adapted into: `crates/sf_anim_graph/src/body.rs` (the hips go to the mean height at which each leg keeps its animated
  length), rewritten in Rust with the changes its module docs list.

## bevy_elements (lightning bolts)

- Source: https://github.com/bevy-coven/bevy_elements, commit `2502eac` (0.8.1), `src/lightning/bolt.rs` (`grow`, `generate`, `Strokes`).
- Licence: MIT OR Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0).
- Adapted into: `crates/sf_weather/src/bolt.rs`, with the changes its module docs list.

## bevy_elements (heat haze)

- Source: https://github.com/bevy-coven/bevy_elements, commit `2502eac` (0.8.1), `src/heat_haze/{mod,gpu}.rs`, `src/heat_haze/haze.wesl`, `src/noise.wesl` (`pcg3d`, `lattice_gradient`, `perlin3`).
- Licence: MIT OR Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0).
- Adapted into: `crates/sf_heat/src/choose.rs` and `crates/sf_heat_bevy/src/{gather,pass}.rs`, `src/shaders/haze.wesl`, with the changes the docs of `sf_heat` and the head of the shader list.

## Sierra Water (soft waterline, river ripples, river current)

- Source: https://git.patch.gg/rehan/sierra-water.git, commit `f154e614c21097bb628c3a3f6ab4616e44db8ed8`, `src/waterline.js` (`glassLine`), `src/water.js` (`flowGain`, `shadeRiver`), `src/hydro.js` (`updateConveyance`, `solve`).
- Licence: MIT (code). Its art and sounds (CC BY 4.0) are not used.
- Adapted into: `crates/sf_water/src/waterline.rs` (`soft_*`) and `crates/sf_water_bevy/src/shaders/water_lens.wesl` (`soft_line`); `crates/sf_water/src/flow_normals.rs` (`weights`, `gain`, `offset`) and `crates/sf_water_bevy/src/shaders/water_material.wesl` (`ripple_layer`); `crates/sf_water/src/flow_field.rs`.

```
MIT License

Copyright (c) 2026 Rehan and Sierra Water contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Crest dynamic waves and Sierra Water wakes (reacting water)

`sf_water_bevy/src/shaders/water_reactive.wesl` follows ideas of Crest's `UpdateDynWaves.compute` (MIT: wave speed held under the grid's, waves carried by the
current, dry ground reflects) and of Sierra Water f154e61 `src/wake.js` (MIT: finite depth, harmonic mean at a face, whole-texel moves, absorbing rim). Their
copyright and licence texts are in the two projects' sections of this file.

## Crest Ocean System (foam cut and bubble layer, through bevy-aqua)

- Source: https://github.com/wave-harmonic/crest, as reimplemented by bevy-aqua `98d755f` `crates/bevy-aqua-foam/src/{shade,foam}.wgsl`; here `sf_water_bevy` `water_foam.wesl`, `water_foam_field.wesl`, `sf_water` `foam_pattern.rs`.
- Read directly at `03cad68`: `OceanEmission.hlsl` "Approximate subsurface scattering", ported in `sf_water_bevy` `water_crest_light.wesl`.

```text
MIT License

Copyright (c) 2019 Wave Harmonic and contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## tekano/shoreline (foam born from the water's turbulence, carried by its current)

- Source: https://github.com/tekano/shoreline commit `c567748`, `src/simulation.js:121-159`; here `sf_water_bevy` `water_foam_field.wesl`.

```text
MIT License

Copyright (c) 2026 Rob Chapman (tekano)
Portions copyright (c) 2026 Techartist (Saltreach) and (c) 2026 ai_impl (reality-js);
see third_party/ for their licence texts.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## ocean-renderer-godot-csharp (foam tiling, ageing, generated foam texture)

- Source: commit `bea668b`, `foam_composite.gdshaderinc`, `foam_field.glsl`, `FoamDetail.cs`; here `sf_water_bevy` `water_foam.wesl`, `water_foam_field.wesl`, `sf_water` `foam_pattern.rs`.

```text
MIT License

Copyright (c) 2026 Andrei Pop

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Swash (shallow-water beach: solver, surf, foam, swell, sea; assets)

- Source: Swash (https://github.com/Zicore/swash), commit `339d120` (ported from `3ff9796`, synced 2026-12-19). Code ported: `src/sim/water.wgsl`, `src/sim/surf.wgsl`,
  `src/sim/Water.ts`, `src/sim/World.ts`, `src/sim/SolidMap.ts`, `src/ocean/longwaves.ts`, `src/ocean/seaSample.ts`,
  `src/shaders/foam.wgsl`, `src/shaders/noise.wgsl`, `src/app/contracts.ts`, `src/app/quality.ts`, later slices the files
  `superfargoth/docs/specs/shore-sim.md` lists. Rewritten in Rust and WESL in `crates/sf_shore` and `crates/sf_shore_bevy`;
  each module doc cites its Swash file; the changes are listed in the spec ("Where we differ from Swash").
- Licence: MIT. "Copyright (c) 2026 Zicore". Full text below.
- Assets (later slices, when copied): stones, shells and driftwood from Poly Haven scans (CC0, https://polyhaven.com/license),
  reshaped by Swash's pipeline; pebbles, scallop, cockle and snail shells and `detail.ktx2` procedural (MIT, Swash); plants grown
  by TreeGen Studio (MIT, Copyright (c) 2026 SamG-Coder and contributors), fern = Poly Haven fern_02 (CC0). Per Swash's
  `CREDITS.md`.

```
MIT License

Copyright (c) 2026 Zicore

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## DejaVu Sans (font, unmodified)

- Source: https://github.com/dejavu-fonts/dejavu-fonts, release `version_2_37`, `ttf/DejaVuSans.ttf`, copied to
  `base/framework/ui/fonts/fallback/DejaVuSans.ttf`: the font asked for signs a theme's font lacks (`crates/sf_ui_bevy/src/font_fallback.rs`).
- Licence: the Bitstream Vera and Arev font licences (free to use, copy, embed and sell as part of a larger package, not by
  itself); DejaVu's own changes are in the public domain. Full text: `base/framework/ui/fonts/DejaVuSans-LICENSE.txt`.

## Hookshot (the mods page's rules)

- Source: Hookshot (https://github.com/ItsNotRexed/hookshot), commit `38b90df`, `builder/HookshotBuilder/ModList.cs`. Its rules for order,
  switches, clashes, new mods and copying a mod in, written anew in Rust over our manifests and profiles: `crates/sf_mods/src/list.rs`.
- Licence: GPL-3.0-or-later, as this repository.

## bevy_framegen, sp-fidelity, AMD FidelityFX SDK (temporal upscaler)

- Sources: `bevy_framegen` 0.1.2 (crates.io; `src/fsr/`, `tests/fsr.rs`), whose backend comes from `sp-fidelity-wgpu` 0.3.3
  (https://github.com/stevepryde/sp-fidelity), a port of AMD's FidelityFX SDK 1.1.4 (FSR 3.1.4).
- Licence: MIT, all three.
- Ported into: `crates/sf_upscale/src/backend.rs`, `fsr.rs`, `fsr_tests.rs`, with the changes listed in each file's header; the input copy
  (`src/inputs.wgsl`) and the wait before a rebuild (`src/camera.rs`) into `crates/sf_upscale_bevy/src/`. The shaders
  and AMD's host code are the unmodified crate `sp-fidelity` 0.3.3, compiled into the game: its notices are here too.

```text
MIT License

Copyright (c) 2026 vanlueckn
Copyright (c) 2026 Steve Pryde

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

```text
This file is part of the FidelityFX SDK.

Copyright (C) 2024 Advanced Micro Devices, Inc.

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files(the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and /or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions :

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## GNM (Google) face points

`superfargoth/base/framework/records/human.ron` holds 24 of the 68 face points (vertex numbers and weights) of
[google/GNM](https://github.com/google/GNM), `gnm/shape/data/landmarks/head_sparse_68.txt`, commit
`69a73d4e70c0daacdb2af9e71cc8e52260868781`, rewritten as records. Copyright Google LLC, Apache License 2.0
(<https://www.apache.org/licenses/LICENSE-2.0>). The model itself is not in this repository.

## Renzora engine (sun glare)

- Source: https://github.com/renzora/engine, commit `b16ad202f`, `crates/renzora_atmosphere/src/glare.{rs,wesl}`.
- Licence: MIT OR Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0); Copyright (c) 2025 Nixi Studios.
- Adapted into: `crates/sf_sky_bevy/src/sun_glare.rs`, `src/shaders/sun_glare.wesl`, with the changes the head of the shader lists.

## Quaternius, Universal Animation Library (the sample's person)

- Source: https://quaternius.itch.io/universal-animation-library, the copy in `bevyrrowind/assets/animation/quaternius/` (`UAL1_RM.glb`, its `PROVENANCE.md`).
- Licence: CC0 1.0 Universal (public domain dedication); credit is not asked for and gladly given.
- Used as: `crates/sf_sample/base/assets/models/person.glb`, the figure and eight of its clips, cut down by `tools/make_sample_person.py`.

## OpenGothic (night vision)

- Source: https://github.com/Try/OpenGothic, commit `4e8de8717019`, `shader/lighting/purkinje_shift.glsl`: the two matrices.
- Adapted into: `vendor/bevy_core_pipeline/src/tonemapping/night_vision.wesl` and its twin `crates/sf_sky_bevy/src/view_patch_tests.rs`.
- Licence: MIT.

```
MIT License

Copyright (c) 2019 Try

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## MaterialX and ltc-sheen (the soft edge of cloth)

- Source: https://github.com/AcademySoftwareFoundation/MaterialX, commit `9c46eb27d3ec`, `libraries/pbrlib/genglsl/lib/mx_microfacet_sheen.glsl` (Copyright Contributors to the
  MaterialX Project), which adapts https://github.com/tizian/ltc-sheen: the fitted formulas of the lobe and of its share of the light.
- Adapted into: `vendor/bevy_pbr/src/render/pbr_sheen.wesl` and its twin `crates/sf_cloth_bevy/src/sheen_tests.rs`. Changed: WESL, the share kept within 0 and 1.
- Licence: Apache-2.0 (http://www.apache.org/licenses/LICENSE-2.0), both.

## Community Shaders (skin and hair light)

- Source: https://github.com/doodlum/skyrim-community-shaders, commit `dd2677fc4020db1da91b39cebef3dbfbe8913983`,
  `features/Skin/Shaders/Skin/Skin.hlsli`, `features/Hair Specular/Shaders/Hair/Hair.hlsli`. None of its textures.
- Licence: GPL-3.0 with the additional permissions of its `EXCEPTIONS.md`.
- Adapted into: `crates/sf_skin_bevy/src/shaders/body_light.wesl`, `src/profile.rs`.

## GNM (Google)

- Source: https://github.com/google/GNM, commit `69a73d4e70c0daacdb2af9e71cc8e52260868781`: the meaning of the arrays of `gnm_body.npz`
  (`gnm/shape/` `gnm_data_schema.py`, `gnm_common.py`, `gnm_deformation_rig.py`, `README_BODY.md`) and the table of texture tiles (`gnm_udim.py`).
- Licence: Apache-2.0, Copyright 2026 Google LLC; a part (tongue meshes) MIT, Copyright (c) 2022 Salvador Medina. Full text:
  `crates/sf_human/src/convert/GNM-LICENSE.txt`, which the converter also writes beside every model it cooks.
- Ported into: `crates/sf_human/src/convert/` (feature `convert`). The model file itself is not in this repository.

## bevy_hanabi

- Source: https://github.com/djeedai/bevy_hanabi, crates.io 0.20.0, by Jerome Humbert.
- Licence: MIT OR Apache-2.0 (`superfargoth/vendor/bevy_hanabi/LICENSE-MIT`, `LICENSE-APACHE2`).
- Vendored (altered, 2026-12-26) in `superfargoth/vendor/bevy_hanabi`: one own patch (`superfargoth/vendor/README.md`), without its examples, GPU tests and assets.
