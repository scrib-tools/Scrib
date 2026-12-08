# Ambient life as data: GTA V / RDR2 (RAGE) and Cyberpunk workspots

Date: 2026-12-08. Research only. Every claim carries a source tag opened in this run (list at the end). We copy capabilities, not code. Where a field's meaning is only inferred from its name, it says "by name". The sourced material is much stronger for RAGE than for REDengine: Cyberpunk's workspot internals could not be read from any page I opened (see "Could not source").

Main structural source: the rage-parser dump of GTA V's data schema, plain-text build 2215 [G1], plus the older HTML build 372 [G2]. These list every struct and enum the game's metadata parser knows, so they show exactly what the data files can express, though not the values in the shipped files.

## 1. GTA V scenario system

Layers, from data upward [G1]:

- **Scenario type** (`CScenarioInfo`, subclasses `CScenarioPlayAnimsInfo`, `...VehicleInfo`, `...WanderingInfo`, `...WanderingInRadiusInfo`, `...CoupleInfo`, `...FleeInfo`, `...GroupInfo`, `...JoggingInfo`, `...LookAtInfo`, `...MoveBetweenInfo`, `...SniperInfo`, `...DeadPedInfo`, `...ParkedVehicleInfo`, skiing and ski-lift). One record per activity, in `scenarios.meta` [G4].
- **Scenario point** (`CScenarioPoint`): a placed instance: type index, ped model-set index, interior, required-IMAP, `iProbability`, SP/MP availability, `iTimeStartOverride` / `iTimeEndOverride`, `iRadius`, `iTimeTillPedLeaves`, `iScenarioGroup`, a 31-value flag set, position and heading [G1]. Points are stored per spatial region (`CScenarioPointRegion`) with lookup tables for names, plus clusters, entity overrides (points bound to a prop type at a position) and a chaining graph [G1][G4].
- **Chains**: `CScenarioChainingGraph` has nodes (position, attached entity type, scenario type, has-incoming/outgoing), edges (from, to, action Move / MoveIntoVehicleAsPassenger / MoveFollowMaster, nav mode Direct / NavMesh / Roads, nav speed) and chains with `MaxUsers` [G1].
- **Clusters**: `CScenarioPointCluster` = a sphere of points with `fNextSpawnAttemptDelay` and `bAllPointRequiredForSpawn` [G1]. Groups: `CScenarioPointGroup {Name, EnabledByDefault}`, so script can switch a whole named group of points on or off [G1].
- **Type groups**: `CScenarioTypeGroup` is a weighted list of scenario types (`ProbabilityWeight`); a point may reference a group instead of one type [G1][G4 PR].

What a scenario type record contains (`CScenarioInfo`, fields verbatim) [G1]: Name, PropName, Models, BlockedModels (both refer to ped model sets), SpawnProbability, SpawnInterval, SpawnHistoryRange, MaxNoInRange, PropEndOfLifeTimeoutMS, Range, SpawnPropIntroDict/Anim/Offset/Rotation, StationaryReactHash, TimeTilPedLeaves, ChanceOfRunningTowards, Flags, a world `Condition`, an embedded `ConditionalAnimsGroup`, camera, six blend durations (intro, outro in/out, immediate exit, panic exit), exit probe settings, look-at importance, ped capsule offset and radius.

Ped model sets are separate records: `CAmbientModelSet {Name, Models[{Name, Variations, Probability}]}`, read from `ambientpedmodelsets.meta`; prop sets from `propsets.meta`; vehicle sets from `vehiclemodelsets.meta` [G4][G1]. A real item for `WORLD_HUMAN_AA_COFFEE` shows `Models ref="NULL"` (no restriction), `SpawnProbability 1.0`, `MaxNoInRange 0`, `TimeTilPedLeaves -1`, and a flag list starting `AllowConversations BlockGestures ChangeToSafeTypeOnResume DontSpawnInRain DontTimeoutUntilIdleFinishes` and ending in a male-only flag [G6].

Time of day: per point (`iTimeStartOverride/EndOverride`, defaults 0 to 24 in the editor) [G4][G1]. Weather: world conditions `CScenarioConditionRaining`, `Snowing`, `Sunny`, `Windy`, `Time`, plus type flag `DontSpawnInRain` and point flag `IgnoreWeatherRestrictions` [G1].

Spawn versus attract (by name; semantics not confirmed): type flags `WillAttractPeds`, `WillAttractVehicles`, `DespawnOnUse`, `DontSpawnIfUnderStreamingPressure`, `DontSpawnWithHighWantedLevel`, `OnlySpawnWithHighWantedLevel`, `SpawnFemalePedsOnly`, `SpawnMalePedsOnly`, `UseRoamTask`; point flags `NoSpawn`, `IgnoreMaxInRange`, `OnlySpawnInSameInterior`, `NoRespawnUntilStreamedOut`, `HighPriority`, `ExtendedRange`, `ShortRange`, `TerritorialScenario`, `EndScenarioIfPlayerWithinRadius` [G1]. There are 84 type flags (values 0 to 83) and 31 point flags [G1].

Breadth: a community list for game version 1.68 holds 247 scenario names, 201 human-side (some vehicle) and 46 animal [G3]. Examples (all from [G3]): WORLD_HUMAN_AA_COFFEE, BINOCULARS, DRINKING, GOLF_PLAYER, JOG, YOGA, SUNBATHE, SWIMMING, WELDING, SUPERHERO, PAPARAZZI, PARTYING, CHEERING, MUSICIAN, TOURIST_MAP, TOURIST_MOBILE, STAND_MOBILE, STAND_IMPATIENT, HANG_OUT_STREET, SMOKING, SMOKING_POT, PUSH_UPS, MAID_CLEAN, GARDENER_LEAF_BLOWER, GARDENER_PLANT, GUARD_PATROL, GUARD_STAND, COP_IDLES, SECURITY_SHINE_TORCH, DRUG_DEALER, DRUG_DEALER_HARD, PROSTITUTE_HIGH_CLASS, PROSTITUTE_LOW_CLASS, BUM_FREEWAY, BUM_SLUMPED, BUM_WASH; PROP_HUMAN_BBQ, ATM, SEAT_BENCH, SEAT_SUNLOUNGER, BUM_BIN, BUM_SHOPPING_CART; CODE_HUMAN_COWER, POLICE_INVESTIGATE, MEDIC_KNEEL; WORLD_VEHICLE_AMBULANCE, POLICE_CAR, CONSTRUCTION_PASSENGERS, TOURIST; animals (dog sitting, cow grazing, shark, whale, pigeon). Variant suffixes (_CLUBHOUSE, _FACILITY, _UPRIGHT) show the same activity re-declared for a location style [G3]. No COUPLE, GANG or CHATTING names exist in that list [G3], although a couple-walk type struct exists [G1].

## 2. Conditional anims (conditionalanims.meta)

Structure (verbatim field names) [G1]:

- `CConditionalAnimsGroup {Name, ConditionalAnims[]}`; one group is embedded in each scenario type (the scenario and its group usually share a name [G6]).
- `CConditionalAnims` = one "variant of the activity": Name, PropSet, Flags, `Probability`, `SpecialCondition` + `SpecialConditionProbability`, `NextIdleTime`, `ChanceOfSpawningWithAnything`, `BlendInDelta/BlendOutDelta`, `GestureClipSetId`, `LowLodBaseAnim`, VFX list (bone, offset, probability), `TransitionInfo`, `Conditions[]`, and ten clip lists: `BaseAnims`, `Enters`, `Exits`, `Variations`, `Reactions`, `PanicBaseAnims`, `PanicIntros`, `PanicOutros`, `PanicVariations`, `PanicExits`.
- `CConditionalClipSet` = one clip-set entry in any of those lists: its own `Conditions[]`, `ClipSet` name, `AssociatedSpeech`, and `ActionFlags` (RemoveWeapons, IsSkyDive, IsArrest, IsProvidingCover, IsSynchronized, EndsInWalk, ConsiderOrientation, MobilePhoneConversation, ReplaceStandardJack, ForceIdleThroughBlendOut).
- Variant flags: SpawnPropInLeftHand, OverrideOnFootClipSetWithBase, DestroyPropInsteadOfDrop, IgnoreLowPriShockingEvents, MobilePhoneConversation, OverrideWeaponClipSetWithBase, ForceBaseUntilIdleStreams, DontPickOnEnter.
- Transition: `CScenarioTransitionInfo {TransitionToScenario, TransitionToScenarioConditionalAnims}` chains one activity into another.

Conditions are a class hierarchy of boolean tests (`CScenarioCondition`, each with a Result), combinable with `SetOr` / `Set`. Examples [G1]: IsMale, Model, Affluence, TechSavvy, Raining, Snowing, Sunny, Windy, Wet, Time, InInterior, InVehicleOfType, InVehicleSeat, HasProp, HasNoProp, AttachedToPropOfType, EquippedWeapon, IsTwoHandedWeaponEquipped, HasHighHeels, IsPanicking, IsReaction, IsPlayer, DistanceToPlayer, Health, OutOfBreath, JustGotUp, Speed, MovementModeType, OnStraightPath, PedHeading, PlayingAnim, Crouched, InCover, RoleInSyncedScene, HeadbobMusicGenre, IsRadioPlaying, PhoneConversationAvailable/Starting, WorldPosWithinSphere.

How a pick works: conditions filter candidates, `Probability` weights them, and each clip entry has its own conditions. RDR2's README states the rule: a native may name a variant; if it fails its requirements a random acceptable one plays; if none qualifies the ped ignores the scenario or may get stuck [R1].

Idle / one-shot: `Variations` are the idle breaks played over the base loop; `NextIdleTime` and the global `DefaultTimeBetweenIdles` set their pacing [G1]. Probability sits on the variant and the point; "one-shot" is not a field name I could find, so the one-shot behaviour is unconfirmed (see Could not source). Exit has three speeds by action: normal, immediate, threat/combat/coward exit (section 3) [G1].

## 3. Events, shocking events, decision makers

Event catalogue (GTA V): 48 `CEventShocking*` classes [G5], among them GunshotFired, GunFight, Explosion, PotentialBlast, Fire, DeadBody, InjuredPed, PedShot, PedRunOver, PedKnockedIntoByPlayer, CarCrash, CarPileUp, CarChase, CarAlarm, CarOnCar, SeenCarStolen, SeenNiceCar, SeenConfrontation, SeenGangFight, SeenInsult, SeenMeleeAction, SeenPedKilled, Mugging, VisibleWeapon, WeaponThreat, NonViolentWeaponAimedAt, DangerousAnimal, MadDriver, DrivingOnPavement, BicycleOnPavement, HornSounded, EngineRevved, Siren, HelicopterOverhead, PlaneFlyby, ParachuterOverhead, PropertyDamage, RunningPed, RunningStampede, WeirdPed, WeirdPedApproaching, VehicleTowed, StudioBomb [G5]. RDR2 has 135 `EVENT_SHOCKING_*` hashes [R3], including the GTA ones plus lasso, hogtie, lock picked, mask equipped, strange outfit, player duel, trespassing, ransack, item/mount stolen, looted/robbed/intimidated ped, law arresting criminal, witness call for law, horse reared, train whistle, toxic moonshine, and a graded "BEAT_*" family (insignificant, interesting, amusing, surprising, disturbing, alarming, dangerous, terrifying) [R3].

Per-event tuning (`CEventShocking__Tunables`, one set per event class) [G2]: LifeTime, VisualReactionRange, AudioReactionRange, CopInVehicleVisualReactionRange, GotoWatchRange, StopWatchDistance, MinWatchTime/MaxWatchTime (and hurry-away variants), ChanceOfWatchRatherThanHurryAway, MinPhoneFilmTime/MaxPhoneFilmTime, ChanceOfFilmingEventOnPhoneIfWatching, PedFearImpact, ShockingSpeechChance and speech hashes (including a film-speech hash), Priority, ReactionMode (NO / SMALL / BIG), AmbientEventType, DuplicateDistanceCheck/TimeCheck, flags: CanCallPolice, WatchSayShocked, WatchSayFightCheers, HurryAwayWatchFirst, FleeIfApproachedByOtherEntity, MobileChatScenarioMayAbort, StopResponseWhenExpired, VehicleSlowDown, CausesVehicleAvoidance, AddPedGenBlockedArea (blocks pop-gen near the event) [G2]. Other event tunables: gunshot has a delay window and `GunShotThresholdDistance`; potential-get-run-over has dive speeds and chance to dive versus casual step; request-help has radio range [G2].

Mapping event to response: `CEventDataManager {eventDecisionMaker[], eventDecisionMakerResponseData[], eventResponseTaskData[]}` [G2]:

- Decision maker = Name, parent ref (inheritance), list of response names. A ped type points at one.
- Response (`CEventDecisionMakerResponse`) = Name, event type, `Cooldown {Time, MaxDistance}`, list of `Decision`s.
- Decision = `TaskRef`, four chances by who caused it (`Chance_SourcePlayer / Friend / Threat / Other`), `DistanceMinSq/MaxSq`, `SpeechHash`, validity flags (on foot / in car / heli / bicycle, not valid in or only valid in a complex scenario, crosswalk, only for drivers or passengers, source has or lacks a gun, inside or outside scenario radius, friendly or not with target, and others) and flee flags (DisableCrouch, DisableHandsUp, DisableCover, DisableVehicleExit, AllowVehicleOffRoad, IsShortTerm) [G2][G1].

Responses that exist (task names) [G2]: Agitated, Combat, Cower, DuckAndCover, EscapeBlast, EvasiveStep, ExhaustedFlee, Explosion, FlyAway, GrowlAndFlee, GunAimedAt, HandsUp, HeadTrack, LeaveCarAndFlee, ScenarioFlee, SharkAttack, Threat, WalkAway, WalkRoundEntity, WalkRoundFire, Crouch, Flee, TurnToFace, AggressiveRubberneck, FriendlyAimedAt, FriendlyNearMiss, PlayerDeath, PoliceTaskWanted, SwatTaskWanted, DeferToScenarioPointFlags, and shocking-specific: BackAway, Goto, HurryAway, React, ReactToAircraft, StopAndStare, ThreatResponse, Watch, NiceCar, PoliceInvestigate [G2][G5]. The "film with phone" and "call police" outcomes are in the shocking tunables (above) [G2].

While a ped is inside a scenario, a separate trigger table decides how it leaves: `CScenarioActionTrigger {Conditions[], Action, Probability}`. Actions: Flee, HeadTrack, TempCowardReaction, CowardExit, ShockReaction, ThreatResponseExit, CombatExit, NormalExit, NormalExitThenRespondToEvent, ImmediateExit, ScriptExit. Conditions: event type, in range, close or recent, is cop / gang / security ped, response task, response type, has coward react, has shocking react, currently responding to another event, can do quick blend-out, force action, Not [G1].

RDR2 keeps the same decision shape in its AI folder (events, flee attributes, combat, relationship, blackboards) [R5].

## 4. Ped task model

Not recoverable from the schema alone: the task tree (primary / secondary / movement slots) and its interruption rules. What the data does show:

- Ambient clips are a task over scenarios: `CTaskAmbientClips` tunables hold default time between idles, chance of standing while moving, max vehicle and bike speed for ambient idles, time since get-up, time after a gunshot before idles resume, hangout distance to the player, hangout chat distance, argument distance and probability [G1].
- `CTaskUseScenario` tunables: approach, final approach, attachment break thresholds, exit phase thresholds, time-to-leave randomness, cower reaction rates, extra-cash range, find-prop-in-environment distance [G1].
- Upper-body animation and controllable-while-playing are script-level flags (UPPERBODY 16, ENABLE_PLAYER_CONTROL 32, REPEAT 1) [G7]. This is the "walk + phone" and "sit + drink" mechanism at script level; the clip sets also carry `MobilePhoneConversation` flags and conditions `PhoneConversationStarting/Available` [G1].
- Scenario to scenario handover: `WanderScenarioToUseAfter` on a play-anims scenario, `TimeBetweenMoving` on move-between scenarios, and transitions [G1].
- RDR2 exposes the same through natives: start scenario in place by hash, use scenario point, force scenario transition, activate ped command [R1][R4]. "Ped commands" are named triggers (e.g. `EAFOR_A_L_ANGRY`, `DYNAMIC_KNEEL_SLOW_EXIT`) that pick an Enter, Base or Exit variation: 36 entries, 32 of them exit [R4].

## 5. Ped-to-ped ambient systems

- Synced scenes: several actors and props are registered to one scene handle with its own origin; each ped gets its own clip from a dictionary; a camera clip can join [G8]. Clip-set flag `IsSynchronized` and condition `RoleInSyncedScene` tie this into conditional anims [G1].
- Pairs and groups: `CScenarioCoupleInfo {MoveFollowOffset, UseHeadLookAt}`; chain edge action `MoveFollowMaster`; `CScenarioGroupInfo`; point groups and clusters (section 1) [G1]. Agitation conditions reference leaders: HasLeader, IsLeaderTalking, IsLeaderFighting, IsFollowing, HasFriendsNearby [G2].
- Talking: `AllowConversations` type flag, `maxHangoutChatDistSq`, argument distance and probability in ambient clips, `IsFriendlyTalking`, `IsRanting` agitation states [G1][G2].
- Social roles exist as scenario types (dealer, prostitutes, musician, paparazzi, guards, tourists, bums) [G3]. How a dealer or prostitute exchanges with the player or other peds is not in the files I read.
- Agitation (ped versus ped or player): conditions IsInsulted, IsFlippingOff, IsConfronting, IsHarassed, IsGriefing, IsIntimidate, IsGunAimedAt, IsBumped, IsDodged, CanCallPolice, IsCallingPolice, IsFleeing, IsHostile, IsTerritoryIntruded, plus numeric tests (angry and fearful thresholds, time hostile, random chance, friends nearby) [G2]. Personality picks an `AgitatedPersonality`, `AgitationTriggers` and `WitnessPersonality` [G2].
- Police reacting to other peds: `CODE_HUMAN_POLICE_INVESTIGATE`, `CODE_HUMAN_MEDIC_KNEEL` scenarios [G3] and the `ShockingPoliceInvestigate` response [G2]. Pursuit logic itself: not sourced.

## 6. Population and variety

- Personality (`CPedModelInfo__PersonalityData`, about 50 fields) [G2]: PersonalityName, Bravery, Criminality, AgitatedPersonality, AgitationTriggers, WitnessPersonality, AmbientAudio, MovementModes, DefaultWeaponLoadout, Affluence, TechSavvy, IsMale/IsHuman/IsGang/IsSecurity/IsWeird, PopulationFleeMod, motivation, driving ability and aggressiveness ranges, damage and stamina modifiers.
- Bravery (`PersonalityBravery`) holds flags, take-down probability, fight-versus-flee weights per threat (unarmed, melee, armed) and flee-during-combat chance [G2].
- Movement modes: per weapon, named movement and idle clip sets, with idle transitions [G2]. This is how one personality gets a different gait.
- Same activity, different ped: model sets with per-model probability and component restrictions [G1]; conditions on gender, affluence, tech savvy [G1]; clip-set lists picked by probability; per-use randomness in tunables (`TimeOfDayRandomnessHours`, `TimeToLeaveRandomAmount`, `AdvanceUseTimeRandomMaxProportion`, random heading flag) [G1]. By name, these produce different durations, entry times and clips.

## 7. RDR2 beyond GTA V

Sourced only from the community research repo [R1]-[R7]:

- Same two-level model (scenario type, conditional anims) with two additions: `Active looks anim` (clips for a passer-by attracting the ped's attention) and explicit conditional-anim transitions (a conditional anim fading into another, with from and to lists) [R1].
- Reactions have their own enter and exit clip lists: reaction enter on an interesting or threatening event, reaction exit back to base [R1].
- Prop handling is data: attached props list with bone suffix (banjo, bottle, cigar, hammer, shovel, trumpet) [R7].
- Scenario types are plentiful and themed: WORLD_HUMAN (broom, trumpet, dancing, knock door, shopkeeper, pee, crouch inspect), PROP_HUMAN (piano, grindstone, chair reading, clean rifle, passed out), WORLD_CAMP and PROP_CAMP (fire seated, jack sky, guard cold, stew serving), MP band scenarios, animal scenarios [R2].
- A flag like `ScenarioExitNearPlayer` shows distance to the player as a data condition [R1].
- Relationship groups: every ped model in a default group, 10 relation types (including WANTED, DISGUISE, THIEF); the README describes group attitudes, not per-ped memory [R6].
- Greet / antagonize prompts, per-ped memory of deeds, camp chores and day routines: not sourced (Could not source).

## 8. Cyberpunk workspots

What I could read [C1][C2][C3][C4][C6][C7]:

- A workspot is "a location at which an NPC will play a set of animations" [C2]. The `.workspot` file holds `worksSequence` entries, each with `workAnimClip` entries named by `idleName` and `animName`; one workspot can hold several animations and the game can jump between them by name [C1]. Path through the file: workWorkspotResource, workWorkspotTree, entry handle, workSequence, entries with the `work...Anim` clips [C6].
- Played through an entity with a workspot-resource component that names the file [C1]. Quest side: a UseWorkspot node with `entryId`, `exitEntryId`, `jumpToEntry`, `teleport`, `enableIdleMode`, `isWorkspotInfinite`, `changeWorkspot`, `movementType`, `playAtActorLocation`; the first section's sockets 0 and 1 are entry and exit [C4].
- Ownership and choice (open world): an `AISpot` node in the world with a unique NodeRef and an "Is Infinite" flag (if false the NPC moves to the next spot of its community entry when done) [C2]. A community entry = NPC template; its period (by hour) sets Quantity, Markings (tags matching any spot with that tag) and spot NodeRefs; if quantity is below the number of spots, spots are picked at random each time the sector loads; "Is Sequence" cycles spots in order [C3].
- Rig compatibility is part of choosing: spots list "Supported Rigs" and mismatches clip [C2][C7].
- Props appear only in the compiled game for some spots (football example) [C2]; workspot file names encode archetype, stance, surface, prop, action and variant, with `_npc1` / `_npc2` pairs that suggest two-actor spots (inference from names) [C5].

Not readable from these pages: loop versus exit node types, idle variations, reactions, fast exit, prop sync (see below).

## A. Capability checklist (engine-neutral)

1. An activity is a named record, separate from where it is used [G1].
2. An activity has several alternative "variants", each with its own conditions and probability [G1].
3. A variant has parts: enter, base loop, idle variations, exit, reaction, plus a panic set (intro, base, variations, outro, exit) [G1].
4. Each part is a list of alternative clips, each with its own conditions, picked at random among those that pass [G1][R1].
5. Conditions form a library of tests (gender, model, affluence, weather, time, in interior, in vehicle seat, prop held, weapon, health, speed, movement mode, being a cop) combinable with and, or, not [G1].
6. Clips carry action flags (remove weapons, synchronized, arrest, provides cover, ends in walk, phone conversation) [G1].
7. Idle breaks over the loop are paced by a next-idle time and a global default [G1].
8. Blend durations per transition (intro, outro, immediate exit, panic exit) are data [G1].
9. A variant can name a prop set and which hand holds it [G1].
10. A variant can spawn a ped already "in the middle" of it (chance of spawning with the prop) [G1].
11. A variant can chain into another activity (transition info) [G1][R1].
12. A scenario can hand a ped to a follow-up wander scenario [G1].
13. Reaction clips enter and exit on an interesting or threatening event [R1].
14. "Active look" clips make the ped notice a passer-by while staying in the activity [R1].
15. Named commands pick a variation, for example a slow exit or an angry exit [R4].
16. An activity lists allowed and blocked ped model sets, each model weighted [G1].
17. An activity has spawn probability, spawn interval, spawn history range, max in range, and lifetime before the ped leaves [G1].
18. Time window per placed point, with randomness in hours [G1].
19. Weather conditions on the activity (rain, snow, sun, wind) [G1].
20. Placed points have flags: no spawn, ignore max in range, same interior only, high priority, range scale, territorial [G1].
21. Points belong to named groups that scripts can enable or disable [G1].
22. Clusters of points spawn together, optionally requiring all points [G1].
23. Weighted type groups let a point pick among several activities [G1].
24. Chains of points with edges (move, follow master, enter vehicle as passenger), nav mode and speed, and a max user count [G1].
25. Entity overrides attach points to prop types wherever they are placed (benches, ATMs) [G1].
26. Activities can be authored per location style as variants of the same activity (clubhouse, facility, upright) [G3].
27. Couples walking together with a follow offset and head look [G1].
28. Synced scenes: several actors, props and camera against one origin; each actor has its own clip [G8].
29. A role condition inside a synced scene [G1].
30. A world event catalogue with life time, audible and visible range, priority, duplicate suppression, and small or big reaction mode [G2].
31. Reaction outcome as a weighted decision: watch, hurry away, back away, stop and stare, go to, react, threat response, police investigate, film on phone, call police [G2].
32. Chance depends on who caused the event: player, friend, threat, other [G2].
33. Decisions are gated by on foot, in car, on bike, driver, passenger, source armed, inside or outside the scenario radius, friendly with target [G2].
34. Per-response cooldown by time and distance [G2].
35. Decision makers inherit from a parent and are assigned per ped type [G2].
36. Speech lines attach to reactions, to decisions, to clips (`AssociatedSpeech`) and to shocking events [G2][G1].
37. Leaving an activity has its own trigger table: conditions, action, probability (flee, head track, coward exit, shock reaction, threat exit, combat exit, immediate, normal then respond, script) [G1].
38. A reaction can block pop-gen near an event [G2].
39. Personality records: bravery, criminality, affluence, tech savvy, agitation, witness, movement modes [G2].
40. Bravery sets fight-versus-flee weights by threat armed state [G2].
41. Agitation as a state machine of conditions (insulted, bumped, gun aimed, territory intruded, friends nearby, leader fighting) [G2].
42. Movement and idle clip sets per personality and per weapon [G2].
43. Scenario usage randomness: leave time, time-of-day randomness, use-time proportion [G1].
44. Ambient clips also run while walking, in vehicles, and during phone calls, gated by speed and steering limits [G1].
45. Props can be found in the environment instead of spawned (`UsePropFromEnvironment`) [G1].
46. Exit validation: probe checks, ragdoll on panic exit, finish exit anim before leaving [G1].
47. Activity can give small rewards (extra cash) [G1].
48. Conditional-anim distance gates, for example exit when the player is near [R1].
49. Per-ped relationship groups and relation types between groups [R6].
50. Workspot-style spots with markings, random pick at load, sequence order, finite versus infinite, and rig-compatibility lists [C2][C3].

## B. Minimal data per activity

Smallest playable set (from the GTA schema [G1][R1], and what workspots expose [C1][C6]):

1. One base loop clip (a `BaseAnims` entry). Everything else is optional in the schema: the other nine lists are arrays that may be empty [G1].
2. Place data: where the ped stands or sits and faces (point plus heading) and, if there is a prop, a prop set [G1].
3. One condition-free variant, so something always qualifies. RDR2: with no qualifying variant the ped ignores the scenario or can get stuck [R1].

Normal full set: enter, base, 1 to N idle variations, exit, reaction pair. Panic set: intro, base, variations, outro, exit (all optional) [G1].

What the games do when a part is missing:

- Missing variant: ignored scenario or a stuck ped (RDR2, sourced) [R1].
- Missing exit or panic clips: the schema has substitutes as data: `ImmediateExitBlendOutDuration`, `PanicExitBlendInDuration`, action types ImmediateExit and ThreatResponseExit, the condition `CanDoQuickBlendout`, flags `DoSimpleBlendoutForEvents`, `RagdollPanicExit`, `UseNMGetupWhenExiting` [G1]. That a missing clip falls back to these is unconfirmed (by name only).
- Missing low-LOD base: `LowLodBaseAnim` is its own field and `LowLodBaseClipSetId` has a global default in ambient-clip tunables [G1].
- Missing idles: `ForceBaseUntilIdleStreams` flag keeps the base running until idle clips are loaded [G1].
- Workspots: a rig without a matching animset clips or stands still ("Judy may just stand still") [C2]. Loop, exit and fast exit are not sourced.

## Sources

- [G1] rage-parser dump, GTA V build 2215, plain text (schema of metadata structs and enums): https://alexguirre.github.io/rage-parser-dumps/dumps/gta5/b2215.txt
- [G2] rage-parser dump, GTA V build 372, HTML (events, decision makers, personality, agitated conditions): https://alexguirre.github.io/rage-parser-dumps/dumps/gta5/b372.html
- [G3] Community scenario list, version 1.68 (247 names): https://github.com/DioneB/gtav-scenarios
- [G4] CodeWalker, Scenarios.cs and scenario type groups PR: https://github.com/dexyfex/CodeWalker/blob/master/CodeWalker.Core/World/Scenarios.cs and https://github.com/dexyfex/CodeWalker/pull/53
- [G5] FiveM game events list: https://docs.fivem.net/docs/game-references/game-events/
- [G6] cfx.re forum thread with scenarios.meta excerpts: https://forum.cfx.re/t/streaming-overriding-scenario-ymt/136666?page=2 and https://forum.cfx.re/t/streaming-overriding-scenario-ymt/136666?page=3
- [G7] Animation flags (REPEAT 1, UPPERBODY 16, ENABLE_PLAYER_CONTROL 32): https://gta5modhelp.blogspot.com/2024/01/scripting-animation-flags.html
- [G8] Networked synchronised scenes how-to: https://forum.cfx.re/t/how-to-working-with-networked-synchronised-scenes/5146522
- [R1] RDR2 scenarios README: https://github.com/femga/rdr3_discoveries/blob/master/animations/scenarios/README.md
- [R2] RDR2 scenario types with conditional anims: https://raw.githubusercontent.com/femga/rdr3_discoveries/master/animations/scenarios/scenario_types_with_conditional_anims.lua
- [R3] RDR2 shocking events: https://raw.githubusercontent.com/femga/rdr3_discoveries/master/AI/EVENTS/shocking_events.lua
- [R4] RDR2 ped commands for variations: https://raw.githubusercontent.com/femga/rdr3_discoveries/master/animations/scenarios/ped_commands_for_selecting_anim_variations.lua
- [R5] RDR2 AI folder listing: https://github.com/femga/rdr3_discoveries/tree/master/AI
- [R6] RDR2 relationship README: https://github.com/femga/rdr3_discoveries/tree/master/AI/RELATIONSHIP
- [R7] RDR2 scenario attached props: https://raw.githubusercontent.com/femga/rdr3_discoveries/master/animations/scenarios/scenario_attached_props.lua
- [C1] RED wiki, play animations with workspots: https://wiki.redmodding.org/cyberpunk-2077-modding/for-mod-creators/modding-guides/animations/abusing-workspots
- [C2] RED wiki, placing AISpot nodes: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/placing-aispot-nodes
- [C3] RED wiki, creating communities: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/creating-communities
- [C4] RED wiki, Johnny glitching (UseWorkspot fields): https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/quest/johnny-glitching-and-talking-with-v
- [C5] Workspot file list: https://raw.githubusercontent.com/DoctorPresto/Cyberpunk-File-Types/main/workspot.txt
- [C6] RED wiki, remove an animation (tree path): https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/quest/how-to-remove-an-animation-and-potentially-replace-it
- [C7] RED wiki, VendorsXL: https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/npcs/vendorsxl

## Could not source

- Values (probabilities, ranges, counts) in the shipped GTA V `scenarios.meta` and `conditionalanims.meta` beyond one coffee item [G6]; the struct dump gives shape only. Count of conditional-anim variants per scenario.
- The exact count of "scenario types" in the game files; 247 is a community list for one version [G3], and `CScenarioInfo` is absent from the build 372 dump [G2], so field list comes from build 2215 [G1].
- What "one-shot" idles mean in data (no such field found).
- GTA V task tree: primary, secondary and movement task slots and interruption and resumption rules. Only script-level animation flags and ambient task tunables found.
- Which decision maker each ped type uses, and the shipped decision tables (events.meta values), including the ped-type to response mapping.
- How dealers, hookers, buskers and onlookers interact with peds or the player, ped group walking, and police pursuit of other peds.
- RDR2: greet / antagonize prompts on every ped, ped memory of deeds, camp chores, day routines. A forum search result mentioned prompts only on non-mission peds, but I did not open it.
- Multi-ped synced scene examples (only single-ped example opened) [G8].
- Cyberpunk workspot internals: loop, exit, fast exit, idle variation nodes, reactions, prop sync, who owns a workspot at runtime. The wiki pages I opened do not document them; one search snippet claimed "root is sequence 1, idle is the looping sequence" but I did not open that page, so it is dropped.
- Any Rockstar or CDPR conference talk (GDC Vault) on these systems: none found.
