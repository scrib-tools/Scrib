# Skyrim mods, second pass: motion, in-world and VR UI; code-level "do not overlook"; UI skins (2026-12-15)

Closes gaps of [inventory-ui-skyrim-mods-2026-12-15.md](inventory-ui-skyrim-mods-2026-12-15.md) (not repeated). Clones: `%TEMP%\skyrim2-clones\<repo>`
(shallow, nothing run). Images: `shots/ui-research-2026-12-15/mods2/` (8 kept, index in `index.json`; the 15-25 target was NOT met:
most image hosts refuse or serve nothing usable, see C). "Snippet" = known only from a search-result summary, page not read.
Nexus (all pages), Step Mods wiki, TechRaptor, Steam threads, Creations pages: refused or empty to automated fetch; not worked around.
Owner can open: Untarnished UI https://www.nexusmods.com/skyrimspecialedition/mods/75188 , Dear Diary Dark Mode .../mods/60837 ,
Edge UI .../mods/130983 , Immersive Interactions .../mods/47670 , Immersive Interactions Reduce Activation Delay .../mods/169077 ,
VRIK .../mods/23416 , HIGGS .../mods/43930 , PLANCK .../mods/66025 , Step wiki "Dear Diary Dark Mode" page, TechRaptor "Skyrim Mod Gives Game
a Dark Mode for Menus", Oathvein UI .../mods/160916 (built on Edge UI and an unreleased Nordic UI2, snippet).

## A. Motion, in-world and VR UI

**Menus that do not pause the world (the enabler).** Skyrim Souls RE (Vermunds, GPL-3.0-or-later + modding exception, README:74-75,
@efcea27) unpauses every menu, optionally keeps movement and camera control, optionally slows time while a menu is open, and closes
menus automatically when the target is out of range. README: https://github.com/Vermunds/SkyrimSoulsRE (read). Immersive Interactions
needs it for book reading ("will only work if you have Skyrim Souls", snippet of Nexus 47670): the reading animation plays *because*
the world keeps running. Lesson: diegetic verbs and an unpaused world go together; ours should design the open-menu state as "world
keeps ticking, slow-mo is a tunable".

**What happens on screen (Immersive Interactions family, all snippets):** about 30 toggleable animated interactions: loot bodies, pick
pockets, read books standing or sitting, notes standing only (Nexus 47670 snippet); looting also under QuickLoot (96894, snippet); eating
ingredients and applying poison are separate packs (117983, Animated Poisons Redone is MIT: github.com/STB-Team/Animated-Poisons-Redone,
GitHub metadata); full food animations: "Eating Animations and Sounds SE" (42602, snippet), conflicts with any other eat or drink animation mod.

**Slowness is the real complaint (evidence, snippets):** the author says there is "a bit of a delay between the animation and picking up
the object (since its immediate), but it's inevitable" and offers an MCM off switch; a separate add-on "Reduce Activation Delay" exists
because a user "had this delay problem ... waiting a couple of seconds" to open doors and chests (Nexus 169077 posts); a "(Super Fast)
Immersive animated Looting" variant exists for people who want speed (47670 and 107702 snippets); users report getting stuck when
looting an NPC and the reading animation firing only for a split second; a Steam commenter on another mod: "The eating animations are
too long". Convenient Reading (107810, snippet) exists to speed up book open and page-turn. No timing in seconds found anywhere: unsourced.
Design rule that follows: every animated verb needs a skip or a speed tunable and the game effect must not wait for the clip's end.

**Pickup, loot, reward feedback (code, TrueHUD @727e051):** recent-loot toast list: max 10 messages, 5 s each (`src/Settings.h:216-217`),
list direction and position settable (`Settings.cpp:345-355`), hides the vanilla message (`:345`), hidden inside inventory and crafting
menus (`:346-347`); `HUDHandler::AddRecentLootMessage` `src/HUDHandler.cpp:465`. Enemy and boss bars carry a "phantom bar" (the lost chunk
lingers, 0.75 s, `Settings.h:128,152`) and stacking damage numbers (`HUDHandler.cpp:515`). The motion itself lives in Flash SWF files
(`swf/`), so only the parameters are portable, not the animation.

**VR physical inventory (all read this run):**
- HIGGS: pull gestures, hands and items collide, over-the-shoulder stash (Road to VR, 2021-01-27, https://roadtovr.com/skyrim-vr-mod-higgsvr-hand-gravity-gloves/ ;
  The Gamer says "no Skyrim VR player should mod their game without" it, via Hackernoon https://hackernoon.com/the-best-skyrim-vr-mods-and-how-to-get-them-working).
- VRIK holsters: calves, thighs, hips, forearms, upper arms, chest, stomach, shoulders; "hold your weapon over the appropriate holster
  (you should feel a haptic signal) and press grip", draw by holding grip and pulling away; MageVR: loot is dragged by hand from the container
  to the backpack, the backpack "can be popped on and off with a gesture" (Librum feature page
  https://github.com/apoapse1/Librum-for-Skyrim-VR/blob/main/source/features/3_3_vr.rst ; https://www.thegamer.com/must-have-mods-skyrim-vr/).
- Body Pouches (Vhodnoylogin, licence not stated, https://github.com/Vhodnoylogin/body-pouches): a VRIK slot becomes a potion pouch: assign by
  releasing a potion inside the zone, draw by closing an empty hand inside it and pulling away, drink via HIGGS, return by releasing.
  Poison rejected; shows a preview of the next matching potion. Author notes the two hands reach the zone at different points (ergonomics open).
- Open proposal, Nov 2026 (HIGGS issue #7, no maintainer reply): a public API for body interaction zones that generalises the mouth and
  shoulder spheres (https://github.com/adamhynek/higgs/issues/7). Confirms the zone idea is the community's extension point.
- Praise: "does a lot for immersion" (VRIK, Hackernoon). Complaint of the base game: "players can't even see the armor they wear".
- Seen (`vr-thegamer/07`, `10`, `11`): a parchment map standing in the world with a compass on an open palm; gem-ring stat emblems on the backs
  of gauntlets; a spell glyph drawn in the air. All real captures.

**Flat-screen physical bags and camps:** Campfire (Chesko) shows tents and bedrolls as the rolled bedroll on a backpack, keyword driven;
a Tentapalooza-style mod places a bedroll inside a dropped tent and returns both on pickup (search snippets, Nexus pages unread; PC Gamer article
https://www.pcgamer.com/camping-gets-deep-with-skyrim-mod returned only its headline). Carry weight rules unconfirmed.

**Menu sounds (snippets):** paper-style sound packs for inventory, journal, map and favourites open/close: one made "with Untarnished UI in mind"
(Nexus 83178), "Jotted Down" pencil sounds matched to Dear Diary (39017), a broad paper replacer (104140). No praise or complaints found. Item icon
packs: see first pass (I4 rule JSON; Wheeler packs).

## B. Open-source mods read at code level

All GPL-3.0-or-later WITH Modding Exception and GPL-3.0 Linking Exception unless noted (README "License" section plus `COPYING` and `EXCEPTIONS`;
no per-file headers in the files I opened). Their code is C++ on the Skyrim engine (Havok, CommonLibSSE): we port the ideas and the data formats,
rewritten in Rust, not the code. Exception text read: `OpenAnimationReplacer/EXCEPTIONS`.

1. **Open Animation Replacer** @f4e7688. Remarkable: any clip is swapped at run time by a priority-sorted list of condition trees, plus variants
   (random, sequential, blended), per-replacement blend time, and a full trace log of why each condition failed. How: hook `hkbClipGenerator::Activate`
   (`src/Hooks.cpp:40-53`) creates an ActiveClip; `AnimationReplacements::EvaluateConditionsAndGetReplacementAnimation` walks the replacements in
   priority order and returns the first whose `ConditionSet::EvaluateAll` is true (`src/ReplacerMods.cpp:1337-1355`, `BaseConditions.cpp:136-172`;
   sorted at `OpenAnimationReplacer.cpp:171`); conditions are classes (ORCondition, ANDCondition, IsEquipped, ...) built from JSON by
   `CreateConditionFromJson` (`Conditions.h:10-12`, `Conditions.cpp`, 4,923 lines); trace per step (`BaseConditions.cpp:143-165`). Port: the
   model itself (clip choice = data rule, first match by priority, conditions as a closed set of Rust kinds with a JSON/RON form, trace of the
   failing condition). Fits our "which clip is data" rule exactly.
2. **Precision** @9ef45e0. Remarkable: melee hits come from a capsule on the weapon swept during animation-driven windows, with hit-stop and camera
   shake. How: animation events `Collision_AttackStart` / `weaponSwing` start a collision (`src/PrecisionHandler.cpp:66-110`); the capsule is a
   keyframed Havok rigid body made per weapon node (`AttackCollision.cpp:585-640`, length and radius from weapon data `:260-261`); hit-stop is a
   per-actor timer: `hitstop += length`, time multiplier = `slowdown + (1 - slowdown) * (1 - fractionOfFrameLeft)`, received hit-stops decay by
   `0.5^count` (`src/ActiveActor.cpp:184-240`); defaults NPC 0.07 s, other 0.035 s, slowdown 0.1, power attack x1.3, two-hand x1.2
   (`Settings.h:168-176`). Port: the hit-stop maths and diminishing returns (as tunables), annotation-driven hit windows, per-weapon capsule dims as data.
3. **True Directional Movement** @57b913a. Remarkable: Souls-like decoupling of camera and body, lock-on with soft target, leaning, 180-degree turn
   event. How: input vector is rewritten camera-relative and the character turns toward `_desiredAngle` at a speed read from the game's movement-type
   data (`src/DirectionalMovementHandler.cpp:964-1074`, `:1137-1200`); `TDM_Turn_180` fired when dot < -0.8 (`:1050-1055`); input nearly zeroed when
   pivoting backwards so the character stops, not slides (`:1068-1071`); lock-on target chosen by `Closest`, `Center` or `Combined = distance * (1 - dot)`
   with a race-size multiplier on range (`:1742-1836`, `:1600`); camera moves behind target (`:2595-2640`); analog-stick bounce fix (`:2471`).
   Port: the three selection scores, the pivot-stop rule, rotation speed from a movement record.
4. **TrueHUD** @727e051 (see A): phantom bar, stacking damage numbers, widget registry with a mod API (`HUDHandler.cpp:557-578`).
   Port: parameters only; animation is Flash.
5. **Light Placer** @94a2c0c, licence GPL-3.0 (`LICENSE`, README:`## License`, "or later" not stated). Remarkable: lights attached to meshes, nodes,
   effects, by JSON, with no plugin edits. How: `Data\LightPlacer\*.json` read by `LightManager::ReadConfigs` (`src/Manager.cpp:3-14`); schema `schema.json`:
   attach by model path / form id / attach point / node (`:16-85`), white and black lists by reference, base object, cell (`:94-103`), conditions
   re-evaluated every second (`:184`), flags (`Shadow`, `InverseSquare`, `RandomAnimStart`, `CenterOnBounds` ...) (`:218-240`), keyframe controllers
   for colour, radius, fade, position with interpolation (`:257-380`, `LightControllers.h`). Port: the schema shape (rule matches a model, adds
   lights), keyframe controllers, once-per-second condition tick. Fits "content is a file, add one more".
6. **HIGGS** @93bf67b, GPL-3.0 (`LICENSE`; README names no "or later"). Hand state machine of 15 states: Idle, SelectedFar, SelectedClose,
   SelectionLocked, Pulled, HeldInit, Held, HeldBody, two-handed ... (`include/hand.h:127-144`); body zones are HMD-relative spheres in config
   (`src/config.cpp:216-223`); a pull gesture needs hand speed over `pullSpeedThreshold` (`src/hand.cpp:3301`); stash and eat gates in first pass
   (`hand.cpp:1920-1975`). Port: state names, zone-plus-speed-gate pattern as a flat-screen context verb (hold item at mouth zone = use). Needs Havok
   headers it does not provide (README): no code.
7. **PLANCK** = repo `adamhynek/activeragdoll` @e5f62cc, GPL-3.0 (`LICENSE`). (Search sources disagree on the author, snippet; the repo is adamhynek's.) Remarkable:
   NPC bodies are physical rigid bodies pulled to the animation pose by motors, so characters are pushable, slappable, and feel weight. How:
   hooks around `hkbRagdollDriver::driveToPose` (`src/main.cpp:4979`, `:5513`, `:5769`); per-bone motor gains `hierarchyGain`, `velocityGain`,
   `positionGain` set on the control data every frame (`:5338-5343`, `src/config.cpp:372-374`) plus a short snap controller with large limits right after
   adding to the world (`:5334-5346`); "stress" per bone read from the pose delta (`:730-749`, `:3095`) used for a foot-yank test (`:873-874`). Port: the
   physical-animation recipe (PD drive to pose, gains as tunables, snap phase, stress = delta). Needs Havok headers: no code.
8. **Skyrim Souls RE** @efcea27 (A): unpause menus. `src/SlowMotionHandler.cpp:8-63` multiplies the global timescale by a clamped 0.01-1.0 factor while
   any slow menu is open, optionally only in combat, and divides it back on close with a safety clamp; auto-close tracks distance to the menu's target
   and closes on death, deletion, or range exceeded only when distance is still rising (`src/AutoCloseManager.cpp:7-90`). Port: both rules as design.
9. **Dynamic Collision Adjustment** (ersh1) @d9ae436. The character-controller shape is resized per state (sneak, swim) and a "enough space to stand"
   check stops standing up under a ceiling (`src/AdjustmentHandler.cpp:26`, `:302-323`). Small, directly useful for a character capsule.
10. **Contextual Crosshair** (doodlum) @e26580d, GPL-3.0-or-later with exceptions (COPYING + EXCEPTIONS.md present; README not read): cloned, not read. Listed
    only as a candidate for what the crosshair shows per target.

Also found and not read: **Pandora Behaviour Engine+** (GPL-3.0, GitHub metadata): a behaviour-graph patcher, merging many mods' graph edits; the
idea (data patches to an animation graph merged at install) matches OAR; **Mudcrab-Team/mudcrab** (GPL-3.0, "Open-source rewrite of Skyrim, built
with Bevy in Rust", pushed 2026-12-13) and **Mudcrab-Team/skyrim_decomp**: same stack as ours, already approved as a source in CONTRIBUTING; not read this pass;
**SkyCraft** (MIT) replaces a whole HUD paradigm; **PerkeleRim** (MIT) runs a car simulation inside Skyrim. **Avoid:** Mantella (AGPL-3.0), SmoothCam
(no licence), Prisma UI (custom licence), SkyrimNet and Tilted/skymp (NOASSERTION).

## C. Untarnished UI, Dear Diary, Edge UI, Nordic UI

Pictures: no clean in-game gallery was reachable. Kept: four video thumbnails (promotional layouts with small real captures; `untarnished-ui/01`,
`edgeui/01`, `skyui-vs-tk/01`, `ui-roundup-2025/01`). `untarnished-ui/01` shows three plain dialogue lines at the left edge over the street, one with a
grey highlight bar and no box. `edgeui/01` shows gold-ruled panels, sparse item rows with white icons, gold count 97437. YouTube auto frames are 120x90: discarded.
Nordic UI: no image at all.

What is known (snippets unless marked): Dear Diary Dark Mode (uranreactor) is a dark replacement for SkyUI menus, needs SkyUI and SkyHUD, warm or
white text variants, settings in `interface/deardiary_dm/config.txt`; Untarnished UI is "a flat and modern interface replacer based on" it and is the
one recommended for ultrawide in a Steam thread; Edge UI is built on SkyUI "and other mods" and looks "to be a reskin of existing UI mods, not
something done from scratch" (Steam commenter), 16:9 and 21:9 only (first pass); Nordic UI: "works just fine ... since 1.6" against a report that HUD
broke at the Anniversary update (Steam). Oathvein UI draws on Edge and Nordic and adds a custom notification system and enchantment bar. Untarnished 1.1.6
dropped the inventory slide animation (first pass snippet). Skyrimodding.com lists Dear Diary and Nordic UI among dialogue-menu replacers for which
"Instantly Skip Dialogue" has versions, no descriptions (https://www.skyrimodding.com/instantly-skip-dialogue/, read).
Praise and complaints: none sourced beyond the above; unsourced: ratings, endorsement counts, performance, controller feel.

## Portable code and formats
| Source | Licence read | Take | Verdict |
|---|---|---|---|
| OAR condition model | GPL-3.0-or-later + exc (README:49) | priority-first-match rules, variants, trace | idea, rewrite in Rust |
| Precision hit-stop | same (README:34) | maths, diminishing returns, event windows | idea, tunables |
| TDM | same (README:29) | lock-on scores, pivot stop, camera-relative input | idea |
| TrueHUD | same (README:29) | phantom bar, loot toast params | parameters |
| LightPlacer | GPL-3.0 (LICENSE) | JSON schema, keyframe controllers | idea, schema |
| HIGGS, PLANCK | GPL-3.0 (LICENSE), Havok headers missing | state machine, zone + speed gate, PD pose drive | design only |
| Skyrim Souls RE | GPL-3.0-or-later + exc (README:74) | slow-mo menu, auto-close rule | idea |
| DynamicCollisionAdjustment | GPL-3.0 (COPYING) | state-based capsule | idea |
| Animated Poisons Redone, SkyCraft, PerkeleRim | MIT (metadata, LICENSE read for SkyCraft) | not read | unknown value |
GPL-3.0 without "or later" mixed into our GPL-3.0-or-later project makes the result GPL-3.0-only; avoid code copies of HIGGS, PLANCK, LightPlacer.

## Gaps
- Image goal not met (8 of 15-25); no clean captures of Untarnished, Dear Diary, Nordic UI.
- No measured durations (seconds) for any animation mod; no praise/complaint threads read (all behind Nexus).
- Mudcrab, Contextual Crosshair, Pandora, SkyCraft code, Skyrim-Upscaler (MIT, 2022; cloned, not read) not read; Fallout, Oblivion, Starfield UI not covered this pass.
