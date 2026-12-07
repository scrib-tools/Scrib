# How shipped games and engines structure character-object interactions

Research pass 2026-12-07 (web only). Every claim has the URL it came from, fetched or searched in this run.
Marking: **[1st]** = first-hand (official docs, developer-written, engine staff); **[2nd]** = second-hand (modding
wiki or forum reverse engineering, fan wiki, news article reporting an interview, search-result summary).
Important limitation: ck.uesp.net, falloutck.uesp.net, en.uesp.net, forums.nexusmods.com, schedule.gdconf.com and
web.archive.org returned HTTP 403 or were blocked for the fetch tool. The Bethesda section therefore rests on
search-result summaries of those pages (marked **[2nd, search summary]**), not on pages read in full. GDC Vault pages
for the talks named below only expose abstracts; no slides were obtained.

---

## 1. Unreal Engine 5

### 1.1 Smart Objects (the object-side data) [1st]
Source: https://dev.epicgames.com/documentation/unreal-engine/smart-objects-in-unreal-engine---overview (fetched).

- (a) Unit of authored content: a **Smart Object Definition**, an immutable data asset with filtering tags (user-required,
  activity, object-activation), default Behavior Definitions, and one or more **slots**. Each slot has an **entry
  location and rotation relative to the parent anchor**, baked from editor placement, overridable user-required tags,
  and an optional per-slot Behavior Definition that replaces the default.
- A Behavior Definition is either Mass Entity data or a **Gameplay Behavior** (the Gameplay Behavior plugin). So the
  object holds *where and who*; the behavior asset holds *what to play*.
- (b) Alignment, as documented: agent calls `FindSmartObjects` (tags, search area) -> `ClaimSmartObject` (slot becomes
  Claimed, claim handle returned) -> `GetSlotLocation/GetSlotTransform` to get the entry point and **navigate there** ->
  `Use` (Claimed -> Occupied, returns the Behavior Definition) -> `Release`. Navigation to the slot transform is the
  first alignment step; the page gives no tolerance values.
- (e) Interruption: an agent can abort at any time but must release the slot; if the object changes state (destroyed) it
  releases all slots and notifies via `OnSlotInvalidatedDelegate`.
- Slot-level and object-level **activity tags** are used for search; merging policy decides how they combine
  (https://dev.epicgames.com/documentation/en-us/unreal-engine/python-api/class/SmartObjectDefinition, via search result [1st]).

### 1.2 The slot as the authored contact point [2nd, tutorial blog]
Source: https://christiansantori.com/blog/unreal-engine-smart-objects (fetched).

- "The slot transform becomes the authored interaction point": position sets where feet land, forward vector sets facing.
- Recommends enter / loop / exit phases for animation-driven interactions (bench: Sit_Enter, Sit_Loop, Sit_Exit); the
  NPC flow is: move to slot transform, start behavior, play montage, finish, release slot.
- Lists the usual failure modes: slot placement near collision, **sit animation authored for a different chair height**,
  wrong facing; asks whether different character sizes can share one slot and whether IK is needed for chairs and
  counters. "If the slot is wrong, no amount of clever AI will save the interaction."

### 1.3 Contextual Animation plugin (multi-actor scenes) [mixed]
- Epic staff (James Keeling, 2024-05-03): "Contextual Animation is in a half-finished state that we plan to get back to
  active work on eventually"; **Gameplay Interactions combines Contextual Animation, Smart Objects and StateTree**; the
  plugin is experimental and Epic does not want to publish documentation that would go stale. Staff also said the
  Unreal Fest 2023 session content "is available in the gameplay interactions and Contextual Animation plugins".
  **[1st]** https://forums.unrealengine.com/t/talks-and-demos-state-trees-and-smart-objects-data-driven-state-machine-workflows-for-open-world-ai-designs-unreal-fest-2023/1656473 (fetched)
- Detailed behavior from a community write-up (vorixo) **[2nd]** https://vorixo.github.io/devtricks/contextual-anim (fetched):
  - A **Roles Asset** names participants (Interactor, Target). A Contextual Anim Scene (CAS) has a Primary Role.
  - Every participant has a `ContextualAnimSceneActorComponent`; only the initiator needs a `MotionWarpingComponent`.
  - (b) **Alignment is done with Motion Warping** to a shared transform: the initiating montage has root motion and a
    Motion Warping notify-state with a warp target name; "Warp Point Definitions" on the scene create the point on the
    target. A shorter warp window makes the character reach the target faster.
  - **Non-animated participants (a chair) can be roles** in the scene.
  - (a) Content unit: an **AnimSet** = one montage per participant, with per-montage "Mesh to scene" transforms,
    collision and attachment settings.
  - (d) Variety: a CAS holds several AnimSets; at runtime they are tried in random order and **the first passing all
    Selection Criteria plays** (built-in criteria: Cone, Distance, Trigger Area; custom in C++/BP).
  - Runtime: two calls to play, delegates for events, `EarlyOutContextualAnimScene` to end early. No prediction.
- Epic API pages for the scene asset and warp points returned empty bodies to the fetch tool, so field-level API detail is
  unconfirmed.

### 1.4 Motion Warping [1st]
Source: https://dev.epicgames.com/documentation/unreal-engine/motion-warping-in-unreal-engine (fetched).

- Warping windows are **Anim Notify States** in a montage (start/end around the part where alignment matters, e.g. a
  hand contact). Each has a Root Motion Modifier (Scale or **Skew Warp**) and a Warp Target Name.
- Gameplay code calls Add/Update Warp Target (location and rotation) with that name on a Motion Warping Component, then plays
  the montage. Skew Warp warps root motion so that it ends at the target's location and rotation by the end of the window.
- The animation must have root motion enabled. The page lists **no tolerance or threshold**.

### 1.5 Game Animation Sample Project (GASP) [1st]
Source: https://dev.epicgames.com/documentation/unreal-engine/game-animation-sample-project-in-unreal-engine (fetched).

- Traversal (vault, climb, drop) uses **montages injected through the Default Slot**; Motion Matching "can be used to
  select montages and entry frames for gameplay actions"; animation playback "scales to fit" obstacle sizes.
- **Chooser tables** filter which Pose Search Databases motion matching may search, by gameplay context.
- The page does not mention Contextual Animation, and does not explain the vault alignment mechanism. It notes a known
  issue that release + motion warping in a montage can cause undesired movement.
- (Search snippet only) 5.5 version: over 300 animations (https://www.unrealengine.com/en-US/blog/game-animation-sample
  lists "over 500 free animations" for the original; see search results, not fetched).

### 1.6 Unreal summary
Object holds slot transforms + tags; a behavior asset holds the montage; **navigate to the slot, then Motion Warp the
montage's root motion onto the slot transform** (or run a multi-actor scene with a shared warp point). Contact is authored
to fit; IK is left to the user. Epic's own multi-actor system is unfinished.

---

## 2. Cyberpunk 2077 / REDengine workspots

All of this is **[2nd]** (modding wiki reverse engineering); the only first-hand item is the GDC 2025 talk title.

- CDPR GDC 2025: "Cyberpunk 2077: Hacking the Secrets of Its Cinematic Animation", David Cordero Iglesias, Cinematic
  Animation Lead. The blog lists only title and speaker. https://www.cdprojektred.com/en/blog/140/the-game-developers-conference-2025-experience (fetched) [1st, title only]. An X post invitation (via search, not fetched) says the talk uses the RED Workspot System and thousands of animations; no slides found.
- (a) Content unit: a **`.workspot`** resource holds `workSequence`s, each holding `workAnimClip` entries (with `idleName`
  and `animName`); it is played by an **entity** that references it through a `workWorkspotResourceComponent`; one can
  "jump" between animations inside a workspot. https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/animations/abusing-workspots (fetched)
- Tree path in the file: `workWorkspotResource > workWorkspotTree > worldEntry > workSequence > entries named work...Anim`
  https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/quest/how-to-remove-an-animation-and-potentially-replace-it (fetched). Search summaries add: `finalAnimsets` link clips to **rigs** (per-rig clip sets), the root is sequence 1 and idle loop is a later sequence.
- In-world placement: an **AISpot node** defines a workspot location for NPCs from "communities"; needs a unique NodeRef;
  `Supported Rigs` limits which body rigs a workspot works for ("clipping or other visual issues" otherwise); **props may
  only show after compile**; `Is Infinite` false means the NPC moves to the next AISpot after one run.
  https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/ai-and-npcs/placing-aispot-nodes (fetched)
- (b)/(c) Alignment: a workspot is placed with **one anchor transform** (position + yaw); props that take part in the
  animation are aligned to that same anchor (helper group "Workspot_Position_And_Rotation" plus prop elements); props not
  used by the animation can go anywhere. So the **prop is animated/authored relative to the character, both hung on one
  anchor**. https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/native-interactions-framework/interactions-with-props (fetched)
- A player sit workspot (modded couch): two markers (icon position, animation position + yaw); entry and exit durations are
  fixed numbers (`entryTime` 6.75 s, `exitTime` 3.3 s in that mod), camera slides, look-limit yaw/pitch while seated.
  Trial-and-error yaw. https://wiki.redmodding.org/cyberpunk-2077-modding/modding-guides/world-editing/archived-guides/scripted-interactions/sit-on-couch-interaction-workspot (fetched)
- (f) The player and NPCs both use workspots (the player via `PlayInDevice` on a spawned entity in the example above;
  NPCs via AISpots). Same resource type, different triggers. [2nd]
- Gap: entry/loop/exit phases, reactions, device sync are **not documented** on the pages fetched.

---

## 3. Bethesda Creation Engine (Skyrim, Fallout 4)

**All [2nd, search summary]**; the CK wiki pages themselves were not fetchable (403). Use as leads.

- Furniture is a base object whose **markers** lock an actor to a position and animation when interacted with; each
  marker holds one actor at a time. A marker has a keyword/animation type and **entry points per direction** (Front,
  Behind, Right, Left, Up; and a flag that appears to mean "leaning"). Search summaries of
  https://ck.uesp.net/wiki/Furniture, https://en.uesp.net/wiki/Skyrim_Mod:Mod_File_Format/FURN and
  https://falloutck.uesp.net/wiki/Furniture.
- (a) Authored unit: per furniture type, at least three clips: **EnterFromStand, a PoseA_Idle loop (several idles for
  variety), ExitToStand**, tied to named events set in the furniture dialog; scripted exit via `PlayIdle(FurnitureExitToStand)`
  or the "IdleChairExitStart" event. https://forums.nexusmods.com/topic/12948471-where-are-animation-entry-points-definedcreated (search summary)
- (b) Alignment: the **entry position is the root coordinate of the first frame of the enter animation**; the interact
  point sets where the enter clip ends; pathing to it is "hardcoded"; keywords `FurnitureAllowEnterThroughGeometry` /
  `...ExitThroughGeometry` help when blocked. So alignment = navigate to the entry pose, then play a clip whose root motion
  carries the actor into the seat. Same threads.
- (c) Contact precision: authored to fit. Entry point and seat position are tied to the animation: "you can't move the entry
  point marker without completely remaking the animations" (https://forums.nexusmods.com/topic/10242203-remaking-the-furniture-entry-points, search summary). Furniture meshes must match a fixed seat height. Bethesda's answer to
  per-side entry was to **ship variants of each furniture object with different entry directions enabled**
  (CommonWritingChair01L/R/LR) (ck.uesp.net/wiki/Furniture, search summary).
- (d) Variety: multiple idle markers/animations per furniture; sandbox packages pick eligible furniture
  (GECK wiki https://geckwiki.com/index.php/Bethsoft_Tutorial_NPC_population, search summary: sandbox = wander the area and use
  eligible objects; a furniture flag can exclude it from sandboxing).
- **AnimObjects**: props created by an animation (hoe in a raking idle): ID, NIF model, animation, unload event.
  https://ck.uesp.net/wiki/AnimObject (search summary). The prop is spawned and attached by the clip, not by the object.
- (e) Exit: scripted exit events can leave actors stuck when sent without a condition check (forum summary).
- (f) Player and NPC use the same furniture; the player activates the object, NPCs through packages (SitTarget packages).
- Not found: Fallout 4/Starfield internals, entry tolerances, official Bethesda statements.

---

## 4. Other studios

### 4.1 Witcher 3 (REDkit docs) [1st, official CDPR modding docs]
https://redkitwiki.cdprojektred.com/actionpoints.htm (fetched); https://cdprojektred.atlassian.net/wiki/spaces/W3REDkit/pages/6328487/TOOL+Job+Tree+editor (fetched, partial).

- (a) An **Action Point** entity (CActionPoint + CActionPointComponent) links a **Job Tree** (`.jt`). The tree: an enter
  animation at the root, child nodes, a leave animation; nodes name an animation **category** (animation set) and an
  anim name; `Selection Mode` SM_SEQUENCE or SM_RANDOM, `Iterations`, left/right **item**, blend in/out, `Is Lookat
  Enabled`.
- Settings: items **removed at end** or **dropped on break** per hand, `Can React` (can the NPC react to the player during
  the action), `Disable Path Agent` (NPC not pushed off a desk seat by collision).
- **Pre/post animations**: separate flags for an NPC that spawns at the point and one that takes over an occupied point;
  with both off the NPC spawns already seated (the standard cheat when the player is not looking).
- Categories (valid for schedules) are used by the **community timetable**: action point category -> schedule slot.
- Not documented: entry slide/teleport and directions.

### 4.2 Rockstar (GTA V / RDR2 / GTA VI)
- GTA V / RDR2 scenario points: only community lists and native names were found (`TASK_USE_NEAREST_SCENARIO...`,
  `CTaskUseScenario`, scenarios.meta, clip_sets.ymt). Mod thread: "a scenario attaches and spawns the object by default";
  players can be given NPC scenarios (and the prompt hides if an NPC occupies it). **[2nd]**
  https://www.rdr2mods.com/forums/topic/914-using-scenarios-with-objects/ (search summary); https://gtamods.com/wiki/META (search summary);
  https://gta5.photography/manuals/scenarios (search result). No source documents the enter/base/exit structure.
- GTA VI public statements **[2nd, press reports of interviews]**:
  - Rob Nelson (Rockstar North): a system **retargets animations dynamically** to body proportions and nearby objects "so
    no separate animation set is needed for each combination"; hands missing contacts, floating feet, clipping through furniture
    are the stated problems. A Take-Two patent (US20250095261A1) matches the description (Rockstar did not confirm). https://80.lv/articles/behind-the-incredible-new-tech-and-systems-rockstar-built-to-make-gta-6-feel-alive/ (fetched)
  - Mike Jones: **every item interaction has three versions**: both hands free, only right free, only left free. https://80.lv/articles/gta-6-developers-made-3-versions-of-all-item-interactions-for-jason-lucia (fetched)
  - Mark Tennant: **"close to a thousand animation sets for ambient activities"** plus hundreds of one-off events; the
    hip-opened door "took months of development". https://techradar.com/gaming/there-are-close-to-a-thousand-animation-sets-for-ambient-activities-how-rockstars-gameplay-animation-makes-gta-6-a-fully-living-and-breathing-world-from-breathtaking-foot-chases-to-details-like-how-characters-open-a-door (fetched)
  - (g) Volume: reportedly 600,000+ animations vs 55,000 in GTA V and about half as many in RDR2; a dedicated LA team art-directs
    NPCs (same 80.lv article).

### 4.3 Guerrilla (Horizon Forbidden West) [2nd, trade write-up of GDC 2023 talk by Espen Sogn]
https://www.gamedeveloper.com/marketing/adding-texture-to-the-people-and-places-of-horizon-forbidden-west (fetched)
- Tribe-specific animations, deliberately limited in use. Variety/repetition cheat: **one long looping animation** (an
  NPC paints along a wall and reverses) or **two states with a long pause** (crate moved from table to floor, later moved
  back). No animation count given.

### 4.4 Warhorse (KCD) [2nd, developer forum interview, 2017-era "Weekly Torch"]
https://forum.kingdomcomerpg.com/t/warhorse-studios-weekly-torch/29593/3 (fetched, first 100k chars)
- AI programmer: "putting behaviors into the environment", inspired by The Sims; NPCs request behavior injections from
  areas, objects and quests. Animators supply the animations per profession and scripts connect them. Far NPCs use hard LOD
  (animations stop, teleport-like movement). Adaptive Animations were in development to "respond more fluidly to surroundings".
- GDC talks on KCD/KCD2 NPCs exist (schedule listing via search), abstracts only; no animation detail found.

### 4.5 Naughty Dog, IO Interactive, Ubisoft
- Naughty Dog: the GDC 2021 TLOU2 talk covers motion matching adoption; the abstract does not mention interactions,
  alignment or props. https://gdcvault.com/play/1027118/Motion-Matching-in-The-Last (fetched) **[1st, abstract]**. No Uncharted/TLOU interaction
  alignment talk found.
- IO Interactive: GDC Vault "Creating the AI for the Living, Breathing World of Hitman: Absolution" (abstract only via search); nothing on props or seats retrieved.
- Ubisoft: GDC "Virtual Insanity: Meta AI on Assassin's Creed: Origins" (abstract: objects with needs push behaviors) via
  search; nothing on animation alignment.

---

## 5. Canonical pattern (what the sources agree on)

1. **Data lives on the object as a slot/anchor with a transform and tags** (UE slot entry location/rotation; Bethesda marker
   with entry points; Cyberpunk workspot anchor + yaw; Witcher 3 action point). The agent's AI claims a slot, **navigates to
   the anchor, then a clip takes over**.
2. **The unit of animation is a phased clip set: enter -> loop(s) -> exit** (Bethesda EnterFromStand/Idle/ExitToStand;
   Witcher 3 enter/leave nodes + sequence/random children; Epic's recommended Sit_Enter/Loop/Exit; Cyberpunk sequences of
   clips). Variety comes from **several loop idles chosen randomly or in sequence**, long loops, and pre/post flags that skip
   the transition (spawn already seated).
3. **Alignment is carried by the enter clip's root motion**: Bethesda's entry point is the first-frame root of the enter clip;
   UE uses Motion Warping (Skew Warp) of the enter montage onto the slot/warp point. Nobody publishes a tolerance value; the
   approach is "get close by navigation, let the authored clip absorb the residual".
4. **Contact precision is authored to fit**: furniture is built to a seat-height standard and the clip is authored to that
   height (Bethesda: moving the entry point means remaking the animation; UE guide: height mismatch is the top failure).
   Runtime IK is an add-on (Epic lists it as a question; Rockstar's GTA VI retargeting patent is the only shipped-AAA runtime
   adaptation claim found, unconfirmed as the shipping system).
5. **Props are bound to the interaction, not to the NPC's logic**: attached by the clip (Bethesda AnimObjects), by the
   workspot anchor (Cyberpunk), or by the job tree item slots with explicit remove-at-end / drop-on-break flags (Witcher 3).
6. **Reactions and exit are explicit flags/events**: `Can React`, drop-on-break (Witcher 3); abort-and-release (UE); scripted
   exit events (Bethesda).
7. **The player uses the same asset path as NPCs** (Bethesda furniture; Cyberpunk workspots; RDR2 scenarios are usable by the
   player via mods; UE Smart Objects are agent-agnostic).
8. **Variety by multiplying content, not blending**: GTA VI has about 1,000 ambient animation sets and 3 hand-state versions of
   every item interaction; Bethesda ships entry-direction variants of furniture. Volume is simply large.

## 6. Not found
- Official Bethesda documentation or talks on furniture entry tolerances, Starfield furniture alignment (CK pages 403).
- Slides of the CDPR GDC 2025 workspot talk; any official description of workspot entry/loop/exit phases or device sync.
- Any Rockstar document on GTA V/RDR2 scenario entry/base/exit structure or alignment; official RDR2 statements.
- Naughty Dog (Uncharted 4/TLOU2) talk on contextual-object alignment.
- Epic API field-level docs for ContextualAnimSceneAsset (pages rendered empty); "sections" in a CAS unexplained.
- Warhorse animation-side pipeline for smart objects; IO Interactive prop/seat details; Ubisoft interaction alignment.
- Any numeric tolerance for "arrived at the entry point" in any engine.
