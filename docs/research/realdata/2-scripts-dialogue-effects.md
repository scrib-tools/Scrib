# Script commands, dialogue conditions and magic effects: what the data uses (lane `quests`)

Read 25 December 2026 from the owner's Morrowind.esm, Tribunal.esm, Bloodmoon.esm; a later file's record replaces an earlier one. Python, `.sessions/night/local/realdata/` on the laptop. Numbers and names only.
Compared with our code on `claude/after` at `13f285ca2` (14:13): by reading its tables, nothing was run. "In work" = already in the unfinished branch `claude/after-quest-commands` at `10295fb70`.
A command counts once per place where it is written, not how often it runs. Test scripts of the makers are in the counts.

## 1. Script commands

1207 scripts and 15852 result texts of 31822 answers hold 25444 calls of 258 different commands. The interpreter runs 23480 of these calls (92 %); **116 commands with 1964 calls have no binding** (`Binding::Unbound` in `mw_script/src/interp.rs`: neutral value, logged).
No command in the data is missing from `functions.txt`. Its `status` column is not what runs: a command marked `live` can be in this table.

| Missing command | calls in scripts | in how many scripts | calls in answers | in work | for example |
|---|---|---|---|---|---|
| AddSpell | 175 | 52 | 59 | yes | `corprusonpc`, `dagothurcreature2` |
| Cast | 126 | 53 | 6 |  | `bill_common_trapped_rug`, `bill_fg_larienna_macrina` |
| PositionCell | 96 | 57 | 19 |  | `amuletaundaescript`, `amuletbernescript` |
| RemoveSpell | 82 | 17 | 9 | yes | `dagothurcreature2`, `diseaseashchancre` |
| HasSoulGem | 85 | 4 | 0 |  | `skinksoul1`, `skinksoul2` |
| PlayGroup | 84 | 29 | 0 |  | `azuraend`, `cavein_script` |
| GetBlightDisease | 67 | 28 | 0 | yes | `bill_tt_bulfim_gra-shugharz`, `diseaseashchancre` |
| ClearInfoActor | 0 | 0 | 54 |  |  |
| GetSpell | 52 | 18 | 0 | yes | `bill_tt_ministryheathen`, `countwizardspells` |
| PlayBink | 52 | 10 | 0 |  | `azuraend`, `hircineringscript` |
| GetSoundPlaying | 48 | 40 | 0 |  | `ghostfencescript`, `lava` |
| RemoveSoulGem | 42 | 2 | 0 |  | `skinksoul2`, `strongsoulremove` |
| PlayLoopSound3DVP | 41 | 39 | 0 |  | `ghostfencescript`, `lava` |
| GetCommonDisease | 37 | 37 | 0 | yes | `assantusscript`, `bill_tt_lette` |
| PlaceAtPC | 30 | 15 | 7 |  | `bill_marksdaedrasummon`, `bill_marksdwvghostsummon` |
| PlaceItem | 37 | 24 | 0 |  | `aspect1script`, `aspect2script` |
| GetTarget | 36 | 15 | 0 |  | `alvisteriscript`, `bill_gts_skeletal_guardians` |
| GetEffect | 32 | 21 | 0 |  | `colonyfalco`, `edras_oril` |
| Random | 27 | 22 | 0 | yes | `almascript`, `colonyreporttimer` |
| DontSaveObject | 25 | 25 | 0 |  | `diseaseascended`, `diseaseashchancre` |
| ClearForceSneak | 19 | 4 | 4 |  | `barassscript`, `colonyuryn` |
| IsWerewolf | 23 | 14 | 0 |  | `cariushuntscript`, `dulkscript` |
| Position | 23 | 14 | 0 |  | `brallionscript`, `colonyassassin` |
| WakeUpPC | 23 | 8 | 0 |  | `dbattackscript`, `dbattackscriptold` |
| BecomeWerewolf | 22 | 18 | 0 |  | `heartfanghuntscript`, `hircineringscript` |
| GetRace | 22 | 3 | 0 | yes | `daedramalacath`, `daric_biellescript` |
| EnablePlayerControls | 20 | 14 | 0 |  | `azuraend`, `cavernincarnatedoor` |
| DisablePlayerControls | 19 | 15 | 0 |  | `azuraend`, `cavernincarnatedoor` |
| Lock | 18 | 18 | 1 |  | `colony_door_uryn`, `gavisscript` |
| ModFactionReaction | 2 | 1 | 17 |  | `moonandstar` |
| Unlock | 17 | 17 | 0 |  | `chargendoorguardtalker`, `gavisscript` |
| Resurrect | 16 | 10 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| PlaySound3D | 15 | 14 | 0 |  | `barassscript`, `bardoor` |
| GetDetected | 13 | 10 | 0 |  | `avslavehunter`, `bill_fg_nchurdamz_centurions` |
| GetPCSleep | 13 | 11 | 0 |  | `dbattackscript`, `dbattackscriptold` |
| GetStandingPC | 13 | 13 | 0 |  | `bill_common_trapped_rug`, `chargenstuffroom` |
| XBox | 13 | 10 | 0 |  | `chargen_ring_keley`, `chargenbed` |
| ChangeWeather | 12 | 5 | 0 |  | `chargen`, `endgame` |
| ForceSneak | 12 | 4 | 0 |  | `barassscript`, `colonyuryn` |
| ModRegion | 12 | 4 | 0 |  | `endgame`, `sotha_sothasil` |
| ModResistParalysis | 12 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| ModResistPoison | 12 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| SetPos | 12 | 8 | 0 |  | `explosion_pushout`, `floatabovestartheight` |
| SetScale | 12 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| FadeIn | 10 | 7 | 0 |  | `hircineringscript`, `mastriusscript` |
| FadeOut | 10 | 7 | 0 |  | `hircineringscript`, `mastriusscript` |
| GetWaterLevel | 10 | 9 | 0 |  | `changewater_-550_400`, `drowned` |
| SetDelete | 10 | 10 | 0 |  | `colony_e_torch`, `explosion_pushout` |
| StopSound | 9 | 6 | 0 |  | `ghostfencescript`, `lorkhanheart` |
| PlayLoopSound3D | 7 | 5 | 0 |  | `lorkhanheart`, `plaguerock1` |
| UndoWerewolf | 7 | 5 | 0 |  | `hircineringscript`, `werechange2script` |
| Drop | 6 | 3 | 0 |  | `abebaalslaves`, `eleedalscript` |
| Face | 6 | 1 | 0 |  | `karrodmovement` |
| ModResistFire | 6 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| ModResistFrost | 6 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| ModResistMagicka | 6 | 6 | 0 |  | `colonyspriggan1`, `colonyspriggan2` |
| PlaceAtMe | 6 | 2 | 0 |  | `hunterscript`, `weretrackerscript` |
| PlaySound3DVP | 6 | 4 | 0 |  | `gg_opengate1`, `gg_opengate2` |
| EnablePlayerFighting | 5 | 5 | 0 |  | `chargendoorexit`, `chargendoorexitcaptain` |
| EnablePlayerMagic | 5 | 5 | 0 |  | `chargendoorexit`, `chargendoorexitcaptain` |
| ExplodeSpell | 5 | 5 | 0 |  | `glenmorilring`, `hroldarring` |
| GetAttacked | 5 | 5 | 0 |  | `drathasnerusscript`, `drathasthugscript` |
| GetWeaponDrawn | 5 | 3 | 0 |  | `bladescript`, `colonyassassin` |
| LoopGroup | 5 | 5 | 0 |  | `forcefieldscript`, `icewallscript` |
| OnKnockout | 5 | 5 | 0 |  | `denegorscript`, `example_npc_stuff` |
| OnMurder | 5 | 5 | 0 |  | `alvisteriscript`, `athynsarethiscript` |
| EnableTeleporting | 4 | 4 | 0 |  | `bloodmoonmain`, `enable_teleport` |
| GetCurrentWeather | 4 | 1 | 0 |  | `outsidebanner` |
| GetLocked | 4 | 4 | 0 |  | `frelenecelldoor`, `nunciusclosetscript` |
| DisableLevitation | 3 | 2 | 0 |  | `bloodmoonmain`, `tribunalmain` |
| DisableTeleporting | 3 | 3 | 0 |  | `bloodmoonmain`, `dagothurcreature2` |
| EnableInventoryMenu | 3 | 3 | 0 |  | `chargendoorexit`, `chargendoorexitcaptain` |
| EnableMagicMenu | 3 | 3 | 0 |  | `chargen_ring_keley`, `chargendoorexit` |
| EnableMapMenu | 3 | 3 | 0 |  | `chargendoorexit`, `chargendoorexitcaptain` |
| EnableStatsMenu | 3 | 3 | 0 |  | `chargenclassnpc`, `chargendoorexit` |
| Fall | 3 | 1 | 0 |  | `fallingscript` |
| GetSpellEffects | 3 | 3 | 0 |  | `bulfimscript`, `example_npc_stuff` |
| GetWerewolfKills | 3 | 3 | 0 |  | `mockchangescript`, `werechange2script` |
| HitOnMe | 3 | 2 | 0 |  | `lorkhanheart`, `valbrandrdraugr` |
| HurtCollidingActor | 3 | 3 | 0 |  | `collide_damage_100`, `collide_damage_kill` |
| SetWaterLevel | 3 | 3 | 0 |  | `changewater_-550_400`, `fluctuatewaterlevel` |
| SetWerewolfAcrobatics | 3 | 3 | 0 |  | `hircineringscript`, `werechange2script` |
| EnableLevitation | 2 | 2 | 0 |  | `bloodmoonmain`, `tribunalmain` |
| ForceRun | 2 | 1 | 0 |  | `colonyassassin` |
| GetCollidingPC | 2 | 2 | 0 |  | `exitblockmessage`, `explosion_pushout` |
| GetInterior | 2 | 2 | 0 | yes | `bloodmoonmain`, `tribunalmain` |
| GetLineOfSight | 2 | 2 | 0 |  | `balynscript`, `bill_fg_hrelvesuu` |
| GetPCSneaking | 2 | 2 | 0 |  | `projectilemine`, `proximitymine` |
| HasItemEquipped | 2 | 2 | 0 | yes | `colonyassassin`, `colonybaro` |
| HurtStandingActor | 2 | 2 | 0 |  | `lava`, `sothahotoil` |
| TurnMoonRed | 2 | 1 | 0 |  | `bloodmoonscript` |
| DisablePlayerFighting | 1 | 1 | 0 |  | `chargen` |
| DisablePlayerJumping | 1 | 1 | 0 |  | `chargen` |
| DisablePlayerMagic | 1 | 1 | 0 |  | `chargen` |
| DisablePlayerViewSwitch | 1 | 1 | 0 |  | `chargen` |
| DisableVanityMode | 1 | 1 | 0 |  | `chargen` |
| EnableBirthMenu | 1 | 1 | 0 |  | `chargenclassnpc` |
| EnableClassMenu | 1 | 1 | 0 |  | `chargenclassnpc` |
| EnableNameMenu | 1 | 1 | 0 |  | `chargennamenpc` |
| EnablePlayerJumping | 1 | 1 | 0 |  | `chargenfatiguebarrel` |
| EnablePlayerViewSwitch | 1 | 1 | 0 |  | `chargenclassnpc` |
| EnableRaceMenu | 1 | 1 | 0 |  | `chargenracenpc` |
| EnableRest | 1 | 1 | 0 |  | `chargenbed` |
| EnableStatReviewMenu | 1 | 1 | 0 |  | `chargenclassnpc` |
| EnableVanityMode | 1 | 1 | 0 |  | `chargenclassnpc` |
| GetChameleon | 1 | 1 | 0 |  | `gaenorscript` |
| GetCollidingActor | 1 | 1 | 0 |  | `explosion_pushout` |
| GetDisposition | 1 | 1 | 0 | yes | `huleeya_disposition_check` |
| GetParalysis | 1 | 1 | 0 |  | `sadrifight` |
| GetSquareRoot | 1 | 1 | 0 |  | `trapprojscript` |
| GetStandingActor | 1 | 1 | 0 |  | `testmoverock` |
| GetWeaponType | 1 | 1 | 0 |  | `colonybaro` |
| ModWaterLevel | 1 | 1 | 0 |  | `torch_lever` |
| PlaceItemCell | 1 | 1 | 0 |  | `sotha_machine1` |
| PlaySoundVP | 1 | 1 | 0 |  | `soundtest` |
| TurnMoonWhite | 1 | 1 | 0 |  | `bloodmoonscript` |

Placing commands that are bound (`Rotate`, `Move`, `SetAngle`, `GetPos` and the others in `Builtin::places`) answer only for objects the host can move; not counted here.

### Commands that run, by use

Journal 4220, AddItem 1773, Goodbye 1631, ModDisposition 1623, Choice 1413, GetJournalIndex 1371, RemoveItem 1252, Disable 902, Enable 627, ModPCFacRep 566, ShowMap 529, SetFight 480, StartCombat 438, GetDisabled 436, MessageBox 426, GetDistance 301, MenuMode 297, OnActivate 280, GetDeadCount 247, OnDeath 245, GetItemCount 241, AIWander 239, GetSecondsPassed 238, AddTopic 235, ModReputation 231, StartScript 223, CellChanged 208, Say 182, ForceGreeting 161, SetDisposition 146, Activate 146, StopScript 145, GetPCCell 139, StopCombat 130, GetPos 127, PlaySound 111, AIFollow 111, PCRaiseRank 106, GetAIPackageDone 99, AITravel 96, GetHealth 94, ModFight 93, SetHello 81, SayDone 79, GetButtonPressed 76, SetHealth 59, SetPCCrimeLevel 52, GetCurrentAIPackage 51, Rotate 50, GetPCCrimeLevel 47, GetPCRank 43, PCClearExpelled 28, ModHealth 27, AIFollowCell 20, GetAngle 17, SetAngle 16, PCJoinFaction 15, ModCurrentHealth 12, PCExpell 11, SetFlee 10, ModMercantile 10, GetLevel 10, PayFineThief 10, ModStrength 9, ModFatigue 9, SetAlarm 9, GetFatigue 8, ModSpeed 7, MoveWorld 7, ModRestoration 7, SetFatigue 7, SetAtStart 6, ModWillpower 5, AIEscort 5, Move 5, ShowRestMenu 4, SetMagicka 4, SetMarksman 4, PayFine 4, ModMagicka 3, ModAgility 3, ModEndurance 3, ModMediumArmor 3, ModBlock 3, ModFlee 3, RaiseRank 2, GetStrength 2, ModIntelligence 2, ModPersonality 2, ModLuck 2, GetMagicka 2, GetMarksman 2, ModAxe 2, SetStrength 2, SetWillpower 2, SetAgility 2, SetSpeed 2, SetAthletics 2, SetLongBlade 2, SetBlock 2, SetRestoration 2, ModCurrentFatigue 2, GetSecurity 2, GoToJail 2, ModShortBlade 2, GetSneak 2, GetPCInJail 2, GetPCTraveling 2, GetIntelligence 1, GetWillpower 1, GetAgility 1, GetSpeed 1, GetEndurance 1, GetPersonality 1, GetLuck 1, PCExpelled 1, StreamMusic 1, ScriptRunning 1, ModAthletics 1, ModLongBlade 1, ModHeavyArmor 1, ModSpear 1, ModBluntWeapon 1, ModArmorer 1, ModMarksman 1, SetEndurance 1, SetHeavyArmor 1, SetMediumArmor 1, SetSpear 1, SetAxe 1, SetBluntWeapon 1, SetArmorer 1, GetFlee 1, RotateWorld 1, SetAlchemy 1, SetEnchant 1, SetDestruction 1, SetAlteration 1, SetIllusion 1, SetConjuration 1, SetMysticism 1, SetMercantile 1

## 2. Dialogue conditions

6804 conditions ask a function, 26644 ask a record or a variable (all of those kinds are answered in `mw_rpg/src/filter.rs`). **17 functions with 1614 conditions have no answer**: the rules take 0.

| Missing function | all | topic | voice | greeting | persuasion | journal | in work |
|---|---|---|---|---|---|---|---|
| TalkedToPc | 642 | 19 | 36 | 587 |  |  |  |
| PcVampire | 181 | 87 | 21 | 66 | 7 |  |  |
| SameSex | 151 | 42 | 49 | 31 | 29 |  | yes |
| CreatureTarget | 116 |  | 116 |  |  |  |  |
| SameRace | 113 | 68 | 40 | 5 |  |  | yes |
| PcSex | 91 | 31 | 50 | 10 |  |  | yes |
| Weather | 91 |  | 91 |  |  |  |  |
| PcCommonDisease | 83 |  | 57 | 26 |  |  | yes |
| FriendHit | 80 |  | 80 |  |  |  |  |
| PcBlightDisease | 24 |  |  | 24 |  |  | yes |
| PcCorprus | 16 | 4 | 2 | 10 |  |  |  |
| Attacked | 7 |  |  | 7 |  |  |  |
| Werewolf | 7 |  | 7 |  |  |  |  |
| ShouldAttack | 4 |  |  |  | 4 |  |  |
| ReactionLow | 4 |  | 4 |  |  |  |  |
| Detected | 2 |  |  | 2 |  |  |  |
| ReactionHigh | 2 |  | 2 |  |  |  |  |

`Alarmed` is answered only for people the crime system has alarmed. Answered, by use: Choice 2775, SameFaction 537, PcExpelled 416, PcHealthPercent 295, HealthPercent 277, PcClothingModifier 206, PcCrimeLevel 197, FactionRankDifference 137, RankRequirement 131, PcLevel 73, Reputation 47, PcReputation 23, PcHealth 16, PcSpeechcraft 14, Alarmed 14, PcIntelligence 9, Level 6, PcAgility 4, PcMercantile 3, PcSneak 2, PcBluntWeapon 2, PcLuck 2, PcHandToHand 2, PcPersonality 1, PcStrength 1

Never asked by the data: PcMagicka, PcFatigue, PcBlock, PcArmorer, PcMediumArmor, PcHeavyArmor, PcLongBlade, PcAxe, PcSpear, PcAthletics, PcEnchant, PcDestruction, PcAlteration, PcIllusion, PcConjuration, PcMysticism, PcRestoration, PcAlchemy, PcUnarmored, PcSecurity, PcAcrobatics, PcLightArmor, PcShortBlade, PcMarksman, PcWillpower, PcSpeed, PcEndurance, Fight, Hello, Alarm, Flee, WerewolfKills.

Records and variables: Journal 11726, Global 6762, NotLocal 2646, Item 1712, Dead 1605, Local 885, NotId 563, NotClass 238, NotRace 190, NotCell 176, NotFaction 141.

## 3. Magic effects

139 of the 143 effects are used. 53 have a kind in `archetype()` (`mw_effects/src/mgef.rs`), **86 have none** and do nothing through the effects table. Whether another crate handles one by itself was not checked. A number = how many different records of that sort carry the effect (item = weapon, armour, clothing, scroll).

| Missing effect | no. | people and creatures who have it | spells | abilities, powers, curses | diseases, blights | potions | ingredients | items |
|---|---|---|---|---|---|---|---|---|
| Reflect | 68 | 215 | 8 | 11 |  | 5 | 5 | 26 |
| Burden | 7 | 143 | 18 |  |  | 5 | 5 | 6 |
| Shield | 3 | 130 | 10 | 3 |  | 1 |  | 30 |
| SpellAbsorption | 67 | 139 | 6 | 1 |  | 5 | 4 | 14 |
| Paralyze | 45 | 96 | 10 | 1 | 1 | 5 | 12 | 35 |
| Dispel | 57 | 95 | 7 |  |  | 1 | 5 | 12 |
| Feather | 8 | 75 | 5 |  |  | 4 | 4 | 12 |
| Chameleon | 40 | 54 | 9 | 4 |  | 6 |  | 17 |
| AbsorbAttribute | 85 | 43 | 23 |  |  |  |  | 18 |
| CureCommonDisease | 69 | 53 | 9 | 1 |  | 6 | 8 | 5 |
| AbsorbHealth | 86 | 65 | 6 |  |  |  |  | 6 |
| DetectAnimal | 64 | 51 | 2 | 1 |  | 1 | 5 | 4 |
| Levitate | 10 | 36 | 6 |  |  | 5 | 4 | 11 |
| Invisibility | 39 | 34 | 5 | 1 |  | 5 | 6 | 10 |
| DetectKey | 66 | 50 | 3 |  |  | 1 | 5 | 2 |
| AlmsiviIntervention | 63 | 56 | 1 |  |  | 1 |  | 2 |
| CurePoison | 72 | 36 | 6 |  |  | 3 | 9 | 5 |
| Blind | 47 | 31 | 6 |  |  |  | 2 | 19 |
| Recall | 61 | 51 | 1 |  |  | 1 | 1 | 3 |
| DivineIntervention | 62 | 52 | 1 |  |  |  |  | 3 |
| SummonSkeletalMinion | 107 | 47 | 2 |  |  |  |  | 6 |
| Mark | 60 | 50 | 1 |  |  | 1 |  | 3 |
| Telekinesis | 59 | 42 | 1 |  |  | 2 | 3 | 3 |
| AbsorbFatigue | 88 | 38 | 5 | 1 |  |  |  | 5 |
| Sanctuary | 42 | 32 | 7 | 3 |  |  |  | 6 |
| TurnUndead | 101 | 38 | 7 |  |  |  |  | 3 |
| FortifyAttack | 117 | 15 | 5 | 7 |  | 2 | 2 | 17 |
| DemoralizeHumanoid | 53 | 31 | 3 | 1 |  |  |  | 7 |
| NightEye | 43 | 15 | 2 | 1 |  | 6 | 12 | 6 |
| Jump | 9 | 33 | 2 |  |  | 5 |  | 2 |
| SlowFall | 11 | 34 | 1 |  |  | 3 |  | 4 |
| CalmCreature | 50 | 35 | 2 |  |  |  |  | 2 |
| CureBlightDisease | 70 | 21 | 8 |  |  | 1 | 3 | 5 |
| SummonBonewalker | 108 | 34 | 1 |  |  |  |  | 2 |
| RallyHumanoid | 55 | 28 | 2 |  |  |  |  | 4 |
| SummonAncestralGhost | 106 | 22 | 2 |  |  |  |  | 9 |
| SummonGreaterBonewalker | 109 | 32 | 1 |  |  |  |  |  |
| DisintegrateArmor | 38 | 18 | 6 |  |  |  |  | 9 |
| CommandHumanoid | 119 | 25 | 3 |  |  |  |  | 5 |
| DetectEnchantment | 65 | 23 | 2 |  |  | 1 | 4 | 3 |
| Light | 41 | 13 | 1 |  |  | 5 | 3 | 8 |
| RallyCreature | 56 | 23 | 2 |  |  |  |  | 2 |
| Open | 13 | 16 | 5 | 1 |  |  |  | 4 |
| DemoralizeCreature | 54 | 18 | 2 |  |  |  |  | 6 |
| SummonScamp | 102 | 21 | 1 |  |  |  |  | 3 |
| DisintegrateWeapon | 37 | 16 | 6 |  |  |  |  | 3 |
| CalmHumanoid | 49 | 19 | 2 |  |  |  |  | 3 |
| CureParalyzation | 73 | 14 | 1 |  |  | 1 | 4 | 2 |
| Lock | 12 | 14 | 2 |  |  |  |  | 4 |
| BoundShield | 130 | 17 | 1 |  |  |  |  | 1 |
| SummonStormAtronach | 116 | 13 | 3 |  |  |  |  | 3 |
| BoundDagger | 120 | 12 | 1 |  |  |  |  | 4 |
| BoundHelm | 128 | 14 | 1 |  |  |  |  | 2 |
| Charm | 44 | 8 | 2 | 1 |  |  |  | 5 |
| SummonFlameAtronach | 114 | 10 | 3 |  |  |  |  | 3 |
| BoundMace | 122 | 13 | 1 |  |  |  |  | 1 |
| BoundLongbow | 125 | 11 | 1 |  |  |  |  | 3 |
| BoundBoots | 129 | 11 | 1 |  |  |  |  | 3 |
| AbsorbMagicka | 87 | 10 | 2 |  |  |  |  | 3 |
| CommandCreature | 118 | 5 | 2 | 1 |  |  |  | 6 |
| BoundCuirass | 127 | 10 | 1 |  |  |  |  | 3 |
| BoundGloves | 131 | 9 | 1 |  |  |  |  | 4 |
| SummonClannfear | 103 | 13 | 1 |  |  |  |  |  |
| BoundLongsword | 121 | 9 | 1 |  |  |  |  | 3 |
| BoundSpear | 124 | 9 | 1 |  |  |  |  | 3 |
| FrenzyHumanoid | 51 | 7 | 2 |  |  |  |  | 4 |
| BoundBattleAxe | 123 | 9 | 1 |  |  |  |  | 2 |
| FrenzyCreature | 52 | 7 | 2 |  |  |  |  | 2 |
| SummonDremora | 105 | 7 | 1 |  |  |  |  | 2 |
| SummonFrostAtronach | 115 | 7 | 1 |  |  |  |  | 2 |
| SummonBonelord | 110 | 6 | 1 |  |  |  |  |  |
| SummonDaedroth | 104 | 4 | 2 |  |  |  |  | 1 |
| SummonHunger | 112 | 6 | 1 |  |  |  |  |  |
| Corprus | 132 | 2 | 3 |  | 1 |  |  |  |
| SummonGoldenSaint | 113 | 1 | 1 |  |  |  |  | 1 |
| SummonWingedTwilight | 111 | 2 | 1 |  |  |  |  |  |
| CureCorprusDisease | 71 |  | 2 |  |  |  |  |  |
| Vampirism | 133 |  |  | 1 |  |  | 1 |  |
| SunDamage | 135 |  |  | 1 |  |  |  | 1 |
| SummonWolf | 138 | 1 | 1 |  |  |  |  |  |
| SummonBear | 139 | 1 | 1 |  |  |  |  |  |
| StuntedMagicka | 136 |  |  | 1 |  |  |  |  |
| SummonCenturionSphere | 134 |  | 1 |  |  |  |  |  |
| SummonBonewolf | 140 |  | 1 |  |  |  |  |  |
| AbsorbSkill | 89 |  |  |  |  |  |  | 1 |
| SummonFabricant | 137 |  |  |  |  |  |  | 1 |

Have a kind, by use: FortifySkill 383, DrainAttribute 375, FortifyAttribute 320, RestoreHealth 262, ResistFrost 237, Poison 234, ShockDamage 205, ResistPoison 200, FireDamage 194, ResistShock 185, ResistFire 179, FrostDamage 175, DamageHealth 171, DrainFatigue 168, ResistMagicka 143, ResistCommonDisease 137, RestoreAttribute 125, DrainHealth 113, WeaknessToFire 101, RestoreFatigue 95, DrainMagicka 93, WeaknessToShock 87, WeaknessToFrost 85, ResistNormalWeapons 85, WeaknessToPoison 83, LightningShield 81, DamageAttribute 81, FortifyHealth 80, WeaknessToMagicka 79, ResistBlightDisease 77, ResistParalysis 77, DrainSkill 76, FireShield 73, FortifyMagicka 63, FrostShield 61, DamageFatigue 53, Silence 47, Soultrap 47, Sound 46, FortifyFatigue 40, SwiftSwim 35, ResistCorprusDisease 29, WeaknessToCorprusDisease 28, RestoreMagicka 24, WaterBreathing 21, WeaknessToBlightDisease 21, DamageMagicka 20, WaterWalking 18, WeaknessToCommonDisease 10, FortifyMaximumMagicka 8, RestoreSkill 8, DamageSkill 1, WeaknessToNormalWeapons 1

Used by nothing: RemoveCurse, ExtraSpell, SummonCreature04, SummonCreature05.

## 4. Also counted

288 levelled item lists, 174 levelled creature lists, 27 factions, 24 common diseases, 5 blight diseases.
