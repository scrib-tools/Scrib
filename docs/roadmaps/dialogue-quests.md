# Dialogue and quests: lane roadmap

Planned 2026-11-25 from `docs/research/gameplay-2026-11-25/dialogue-quests.md` ("note §n"), DECISIONS 2026-11-25,
the wiki and the four specs. No ledger yet. New slices: **DQ**; visual checks: **DJ-** (dialogue/journal), **MS-** (MWScript).

## 1. Player-facing goal

Rewritten 2026-11-30 (owner: dialogue goes past Morrowind in three directions, DECISIONS 2026-11-30).

**Framework (any game on Scrib).** A conversation is gameplay, not a menu: options are gated by skills, stats, reputation and carried
items, the requirement or the odds are visible before you choose, a failed check has a consequence and a rule for when you may try again,
and what you say or fail to say changes what the world knows. The street talks without you: NPCs hold short exchanges you can overhear
(and learn from), companions and guides talk while walking or riding, and the lines they pick follow weather, hour, quest state and what
the town has heard. People remember you: a deed becomes a typed fact that travels NPC to NPC at walking speed, so a town you have never
visited can greet you by what you did elsewhere, saying "I saw it" or "they say" as is true, and you can see what a place thinks of you.
All of it is data (rules, scenes, line tables) on one rule engine; generated lines stay an off-by-default seam that never writes state.

**Morrowind showcase.** *Modern Morrowind (default):* every vanilla quest still works through its own scripts and dialogue; topics stay
the way to ask about the world, persuasion shows its odds, and a handful of optional text-only exchange and recall lines (written for the
showcase, not Bethesda text) let Balmora talk about the thief who robbed a house two days ago. Conversations are staged scenes
(Cinematic) or, while walking, a HUD subtitle conversation. No markers (owner 2026-11-25). *Classic option keeps:* the OpenMW-look topic
window, the book journal, vanilla fame instead of gossip, no new lines.

## 2. Where we are

- **Built, owner-verified:** `sf_rpg` quest store, journal, topics, `DialogueSession`, linker; `mw_rpg` filters,
  macros, result scripts on the native interpreter (rpg-adapter "As built (W3)"); window + journal on J. Fargoth
  ring flow confirmed (**DJ-1**, 2026-10-25). ROADMAP 2.4 `[~]`.
- **Built, unverified in game:** persuasion in the host + menu (**DJ-2** awaiting owner); stat, faction and crime
  functions in results (`statfn`, stats-s7, unit-tested only); dialogue reads real sheets (stats-s6).
- **Not running:** object (local), global and start scripts. Only dialogue results and console lines execute; no
  runtime use of `StartScript` (wiki "Known limits"). This is the biggest quest blocker (note §5, §7 #1): 1,207 vanilla
  scripts hold 1,468 `GetJournalIndex`, 286 `OnActivate`, 251 `OnDeath`, 321 `GetDistance` call sites
  (scripting-adapter "The corpus").
- **Stubs:** AI packages, combat, death/hit events, Hello/Fight/Flee/Alarm, `ForceGreeting`, sound/music (events
  only), magic, `ShowMap`, `GetPCInJail`.
- **Not started:** objectives, failed state, tracked quest (journal-ui gap P2), rule-based selection, barks,
  cinematic presentation, scene authoring format, line IDs, LLM seam.

## 3. Decisions

1. **Scripts run on the native interpreter, not Luau.** As built (W3) and Luau parked (owner 2026-10-18). The
   scheduling rules stay those of scripting-adapter "Instances, scheduling, state" (globals in start order, locals by
   `PlacementId`, active cells only, edge flags set before ticks), retargeted from Luau contexts to interpreter
   instances. Reference OpenMW `mwscript/*extensions.cpp`, `mwworld/localscripts.cpp` (cite commit per slice).
   Every command goes through one game API (`mw_rpg::api` over sf_* ops) that Luau binds later (DQ-1, done).
2. **Scripts are only as live as the systems they call** (note §5, OpenMW lesson). This lane binds functions whose
   system exists; AI, combat, crime and magic functions are bound by those lanes' slices (ai-adapter MA2/MA4/MA5/MA6)
   or here as soon as the system lands. A measured coverage number (call sites live / total, by family) gates each
   stage instead of an estimate (note §5).
3. **Main-quest trace test as the lane gauge:** a headless real-data test (like `fargoths_ring`) replays the main
   quest's choices and script ticks and prints the furthest stage per quest (QA walkthrough bots). Measurement only.
4. **Selection becomes a rule database** (Ruskin GDC 2012; Yarn Spinner 3 saliency; note §2): facts query, most-
   specific rule wins, recency-demoted random seeded from the host tick. INFO filters compile to criteria with a
   priority equal to today's OpenMW order, so classic selection is unchanged (equivalence test). Departs from rpg.md
   "first passing response wins". A module of `sf_rpg`, not an `sf_rules` crate (DECISIONS: none until Luau unparks).
   Criteria may also compare two facts (`Test::CmpFact`, DQ-41a, 2026-11-30), for checks and retry locks.
5. **Presentation is a `DialoguePresenter` choice over one session** (note §3): `Classic` (window), `Cinematic` (auto
   camera, choices panel), `Barks` (subtitle only). Cinematic is the Modern Morrowind default (owner 2026-11-25).
   Auto camera: our own shot solver (two-shot / over-shoulder / close by distance and speaker change, physics ray for
   occlusion); shot length and reading speed are tunables (Witcher 3 generated-then-polished scenes, GDC 2016).
6. **Text-only lines get procedural talk** (jaw/head + gesture + gaze); voiced lines a Rhubarb Lip Sync viseme track
   (MIT, offline, not linked). No runtime ML; Audio2Face only as an external tool (note §3.4).
7. **Quests gain objectives, status and aliases in data** (Creation Kit, Witcher 3, Cyberpunk; note §4), exposed as
   facts so dialogue, AI and UI read one source. Markers setting `None | Compass | Guidance`: Morrowind `None`,
   framework `Compass` (owner 2026-11-25). Morrowind's latest journal entry is its one implicit objective.
8. **Authoring: own `DialogueScene` model + Yarn importer**; Ink via `bladeink` later (note §1). Yarn's runtime only
   if it passes the node-group check and reads our state through `VariableStorage`.
9. **Co-op (net-ready):** quest log, journal and topics stay shared host world state (`WorldRpg`, as built; BG3 /
   Divinity co-op share quest progress). `JournalSeen` and the tracked quest are per player. One player drives a
   conversation (`Conversations` claim, as built); others nearby receive its lines. Timed-choice deadlines and rule
   randomness use host ticks. The research note's "per-player" for quests is not taken. Check locks and
   `memory.player.heard.*` are per player; exchanges are host-run, their lines replicated to players in range (2026-11-30).
10. **LLM: seam only, off** (note §6): `LineProvider` returns presentation text with no game effect.

## 4. Stages

### Stage 1: scripts run (main quest as far as scripts allow)

Ends with: the main quest playable from Seyda Neen to Caius Cosades' first orders and every non-combat step after
them; activators, doors, shrines and start scripts work.

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-1 | Spec: rewrite scripting-adapter "Decision", "Instances, scheduling, state", M5 table for the interpreter (spec slice) | docs | – | **done 2026-11-25** (scripting-adapter.md rewrite, §5 "done DQ-1") |
| DQ-2 | Coverage report over scripts + results by family and status (extends `vanilla_corpus_interprets`) | `mw_script` | DQ-1 | **done 2026-11-25:** 62.8 % bound (results 84.9 %) |
| DQ-3 | Main-quest trace test (decision 3) | `mw_rpg`, `mw_rpg_bevy` | DQ-1 | **done 2026-11-25:** 9 of 355 stages (A1_/A2_/B_/C_); `DQ3_QUEST=<id>` explains one quest |
| DQ-3b | New game without chargen applies the chargen captain's "duties" result (journal `A1_1` 1, Caius' package, gold), not only its topics (`mw_rpg_bevy/src/dialogue.rs:522` `skip_chargen`) | `mw_rpg_bevy` | DQ-3 | **done 2026-11-25** (DQ-3 9 → 12 of 355; A1_1 now stops at 18: a Caius INFO gated on `a2_2_6thhouse >= 5` shadows it, already at 49 in the trace: bot or filter question, next DQ-3c) |
| DQ-3c | Diagnose why `a2_2_6thhouse` is at 49 at the start of the trace and A1_1 stops at 18 (Caius INFO shadowing): trace bot or dialogue filter | `mw_rpg` (tests) | DQ-3b | **done 2026-11-25**: bot artefact (it took Dagoth Gares' ungated `Journal A2_2_6thHouse 49` early; Caius' INFO pick matches vanilla). Bot ranks trials (journal → story-sent → sequence break): 12 → 15 of 355 |
| DQ-3d | Trace bot capabilities: level-ups (`PcLevel` gates, A1_1 18 waits on level 4), world item pick-up and object scripts (A1_2 `dwemer_box`, `misc_dwrv_ark_cube00`), refuse sequence breaks unless stalled | `mw_rpg` (tests) | DQ-3c, DQ-5 for object scripts | DQ-3 total rises |
| DQ-4a | Global instances core: `StartScript`/`StopScript`/`ScriptRunning`, start order, step-limit fault, save by name | `mw_script` | DQ-1 | **done 2026-11-25** (10 exact tests) |
| DQ-4b1a | `mw_rpg::api` (`GameView`, serde `GameOp`, overlay, pure rules) extracted from `RunHost`; results host only binds | `mw_rpg` | DQ-4a | **done 2026-11-25** (DQ-3 still 9 of 355; 7 rule tests) |
| DQ-4b1b | Script host on `mw_rpg::api` implementing `mw_script::InstanceHost` | `mw_rpg` | DQ-4b1a | **done 2026-11-25** (3 fixture tests) |
| DQ-4b2a | Game wiring: public world `Env`, SCPT parse, SSCR start at new game, `FixedUpdate` tick applying ops | `mw_rpg`, `mw_scripts_bevy` | DQ-4b1b | **done 2026-11-25** (starts `main` then SSCR, as OpenMW) |
| DQ-4b2b | Script save section `mw/scripts` (`snapshot`/`load`, load replaces new-game instances) | `mw_saves_bevy`, `mw_rpg_bevy` | DQ-4b2a | **done 2026-11-25** (2 tests; a save without the section restarts the start list) |
| DQ-4b2c | Global locals from outside: `scriptid.var` reads, `SetLocal` writes into instances (step limit from the tunable store: later, with DQ-5) | `mw_rpg_bevy` | DQ-4b2b | **done 2026-11-25** (4 tests; script id wins over actor id, OpenMW `getMemberType`) |
| DQ-5a | Local instances core: keyed by caller key, created with zeroed locals on enter, tick in key order after globals, snapshot/load; answer open Q4 (disabled refs) from OpenMW | `mw_script` | DQ-4a | **done 2026-11-25** (10 tests; order = OpenMW: locals before globals) |
| DQ-5b1 | Local scripts in the game: script-active region (tunable cells), SCRI placements get instances (take on leave, never on `Disable`), locals ticked before globals, self = the placement (`Target` reference variant) | `mw_rpg_bevy`, `mw_rpg` | DQ-5a, DQ-4b2c | **done 2026-11-25** (8 tests; region from the player's cell, `Target::Ref`) |
| DQ-5b2 | `ref.var` reads/writes of local scripts' locals (mirror like `ScriptLocals`, rule 7 for base ids) | `mw_rpg_bevy` | DQ-5b1 | **done 2026-11-25** (5 tests; NPC dialogue locals = its script instance) |
| DQ-5b3 | Inventory-stack instances (holder key mapping, self for OnPCAdd/OnPCEquip) | `mw_rpg_bevy` | DQ-5b2 | **done 2026-11-25** (4 exact tests; mw_rpg_bevy 76 pass) |
| DQ-5b4 | NPC and container inventory stacks in active cells (OpenMW `addCell`); a global started from an item's script targets the stack, not a placed ref of its base (rule 7 today); fresh stack instances reported for DQ-6 edge events | `mw_rpg_bevy` | DQ-5b3 | exact per case |
| DQ-5c | Local script state saved: live + parked `LocalInstances` in `mw/scripts` (v2, migration from v1), load/restart restore instead of clearing | `mw_rpg_bevy`, `mw_saves_bevy` | DQ-5b1 | **done 2026-11-25** (4 tests; `mw/scripts` v2 + v1 migration) |
| DQ-5c2 | Spawned references' local scripts (needs the placement family bound: `PlaceAtPC`/`PlaceAtMe`, 0 % in DQ-2), `active_radius` + step limit from the tunable store | `mw_rpg_bevy` | DQ-5c | headless: a spawned scripted ref runs |
| DQ-5d | Bug (found DQ-5b1): `AddItem` on an unopened container (`Target::Ref`) goes to an empty `npc_store`; opening it later may skip seeding its contents (`inventory.rs` `container_store`) | `mw_rpg_bevy` | DQ-5b1 | **done 2026-11-25** (`container_refs` index; `Rpg::character` seeds via `container_store`) |
| DQ-5e | Rule 7 as the one resolver: `Content::target` `Actor(base)` for `AddItem`/`ModDisposition`/`Stats` uses `by_base` (HashMap order), so `"x".var` and `"x"->ModDisposition` can hit different references; `"chest_id"->AddItem` (base id of a container) does nothing (containers aren't registered actors) | `mw_rpg_bevy` | DQ-5b2 | **done 2026-11-25** (2 exact tests; mw_rpg_bevy 72 pass) |
| DQ-5f1 | `GetItemCount` on a container nobody opened reads its record contents (the `&self` view can't seed `container_store`), same count the seeded store gives later | `mw_rpg_bevy` | DQ-5e | **done 2026-11-25** (exact test; mw_rpg_bevy 77 pass) |
| DQ-5f4 | Levelled container entries (LEVI) rolled at seed, deterministic per placement + entry index (OpenMW `ContainerStore::fill`/`addInitialItem`), so `container_count` before opening = the store after; today both skip them (count 0) | `mw_rpg_bevy` | DQ-5f1 | **done 2026-11-25** (8 tests; mw_rpg 127, mw_rpg_bevy 79 pass) |
| DQ-5f5 | Switch the mw_actors LEVI scaffolds (`held.rs:353` `leveled_item_pick`, `source.rs:647` `leveled_pick`: lowest level, no chance none) to `mw_rpg::levelled_item`; delete them | `mw_actors` | DQ-5f4 | **done 2026-11-25** (`initial_items` + `LevelledSeed`; all callers `BY_RECORD` for now) |
| DQ-5f6 | Per-placement LEVI seed for actors: carry `LevelledSeed` (placement key + player level at spawn) in `CharacterState` (`sf_character` gets a game-opaque seed field) so `recipe` / `held_override` roll per actor and keep the roll across dusk swaps and saves | `sf_character`, `mw_actors`, `mw_actors_bevy` | DQ-5f5 | exact: two guards of one base can differ; same guard same pick after reload |
| DQ-5f2 | Facts/filter reads when rule 7 picks a placement that isn't a spawned actor (NPC in the region, not streamed): answer from the record + kept state, not `None` | `mw_rpg_bevy` | DQ-5e | exact |
| DQ-5f3 | Base targets for doors and unscripted activators (`Lock`/`Enable` by base id) in the rule 7 index | `mw_rpg_bevy` | DQ-5e, DQ-7 | exact |
| DQ-6 | [~] `OnActivate`/`Activate` merged 2026-12-23. Edge events: `OnActivate` replacing default activation + `Activate`, `OnPCAdd/Drop/Equip` | `mw_scripts_bevy` | DQ-5, IN31 (activation contract; `Activated` exists) | headless exact; owner MS-4, MS-5 |
| DQ-7 | World functions on the host: `Enable/Disable`, `Lock/Unlock`, `GetDistance`, `Position*`/`SetPos`/`GetPos`, `PlaceAtPC/PlaceItem` | `mw_rpg_bevy` | DQ-5, crime A0/A5 (locks) | headless per function |
| DQ-8 | UI functions: modal `MessageBox` + `GetButtonPressed`, `MenuMode`, `GetSecondsPassed`, `FadeIn/Out` | `mw_scripts_bevy`, `mw_ui` | DQ-5 | headless state machine; owner MS-5 |
| DQ-9 | Dialogue from scripts: `ForceGreeting`, `Choice`/`Goodbye` outside results, real `GetDisposition` | `mw_rpg_bevy` | DQ-5 | headless; owner DJ-3 |
| DQ-10 | Faction/rank/reputation results verified on real data (join Blades, `PCRaiseRank`) | `mw_rpg` | DQ-3 | real-install exact test |
| DQ-11 | Live gate: Balmora 5 min with all scripts: 0 runtime errors (or listed), legacy script ms per frame | `mw_scripts_bevy` | DQ-4..9 | log lines; tunable budget (spec: 0.3 ms) |

Owner check **DJ-3** (after DQ-11): new game, Seyda Neen to Balmora, Caius gives orders, journal updates, a scripted
door and a shrine work. DQ-3 is rerun after every slice; its number goes in the ROADMAP line.

### Stage 2: quests that move the world

Ends with: kill, escort, follow and spell quests advance (main-quest Blades tasks, guild quests). Each slice binds the
script functions once the other lane's system exists; the trace test shows the gain.

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-12 `[~]` (deaths done 2026-12-22; left: `OnMurder`, `OnKnockout`, `OnPCHitMe`) | Deaths feed `OnDeath`, `GetDeadCount`, `OnMurder`, `OnKnockout`; `OnPCHitMe` from hits | `mw_scripts_bevy` | combat lane death/hit events | headless exact |
| DQ-13 | Magic functions: `AddSpell/RemoveSpell`, `Cast`, `GetEffect`, `GetSpell` | `mw_rpg_bevy` | ROADMAP 2.7 A5b | headless per function |
| DQ-14 | Sound/music functions: `Say` (with subtitle), `PlaySound`, `StreamMusic` events to audio | `mw_scripts_bevy` | audio playback | log lines; owner DJ-4 |
| DQ-15 | `ShowMap`, `GetPCInJail`, `PayFine` hooks routed to map and crime; also `PayFineThief`, the two-call `GoToJail`, and the arrest greeting opening an `ArrestSession` (crime-adapter.md "Guards, pay and jail", 88525511) | `mw_rpg_bevy` | crime lane, map | headless; **built 2026-12-01** (DQ-15a-d, bevyrrowind/docs/specs/dialogue-crime-hooks.md); owner check waits for crime LW14/LW15 |

AI functions (`AI*` packages, `StartCombat`, Hello/Fight/Flee/Alarm, `GetDetected`) are ai-adapter MA2/MA4/MA5/MA6.

### Stage 3: quest log and tracking

Ends with: a quest view in the journal (active / finished / failed), one tracked quest pinned on the HUD as text;
framework games get objectives and a compass.

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-16 | Spec: rpg.md "Quests" (objectives, status, aliases, facts, `QuestChanged`), journal-ui "Tracked quest" | docs | – | **done 2026-11-26** (new `superfargoth/docs/specs/quests.md`; rpg.md pointers; journal-ui.md "Tracked quest"; rpg-adapter.md "Quests (DQ-18)"; map.md Compass pointer) |
| DQ-17a | quests.md core: `QuestStatus`, objectives, aliases, `StageFlags.status`, `SetQuestStatus`/`SetObjective`/`FillAlias`, `QuestChanged` deltas, `QuestDb` + `apply_quest`, quest facts, implicit objective, `PlayerQuests`; mechanical caller updates (`mw_rpg`, `mw_rpg_bevy`, `sf_rpg_ui`) | `sf_rpg` | DQ-16 | unit + postcard round trip |
| DQ-17b | Saves: `sf/rpg` v2 (v1 migration), `CharacterSave` v5 with `PlayerQuests` (quests.md "Co-op and saves") | `sf_save_bevy` | DQ-17a | migration + golden tests |
| DQ-18 | Morrowind mapping (rpg-adapter.md "Quests (DQ-18)"): `QuestDb` from journal topics (name, group, listed), QSTF/QSTR to status, restart reopens the group, presets' `quests.*` | `mw_rpg`, `mw_rpg_bevy` | DQ-17a | real-install exact |
| DQ-19 | Quest-list rows (status, groups, `Failed` filter), `QuestDetail`, `tracked_view` (journal-ui.md "Tracked quest") | `sf_rpg_ui` | DQ-17a | unit |
| DQ-20 | Journal quest tab + HUD `hud.quest` tracked line (Modern), book only (Classic) | `sf_ui_screens`, `mw_ui` | DQ-19 | owner DJ-5 |
| DQ-21a | Objective marker source `objective_markers` + `TargetPositions` hook (quests.md "Markers") | `sf_rpg_ui` | DQ-19 | unit |
| DQ-21b | Objective markers drawn by map.md's compass (MAP4), framework example scene; off in Morrowind (`quests.markers = None`) | `sf_ui_screens` | DQ-21a, MAP4 | example scene; owner DJ-6 |

### Stage 4: rule-based selection and barks

Ends with: NPCs bark on hello, combat, flee, theft (Morrowind Voice records) and react to quest state; selection
engine ready for ambient lines.

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-22 | Spec: rpg.md "Dialogue" rewrite (facts, criteria, specificity, priority, once/cooldown, writes) | docs | – | **done 2026-11-26** (new `superfargoth/docs/specs/dialogue-rules.md`; rpg.md "Database"/"Adapter hook" pointers + session contract; rpg-adapter.md "Rule compilation (DQ-24) and Voice barks (DQ-25)"; ai/world-reactions/crime `BarkCue` pointers) |
| DQ-23a | Rule DB + `Facts` trait + selection, indexed by concept (dialogue-rules.md "Facts", "Rules", "Selection") | `sf_rpg` | DQ-22 | exact unit; seeded tie-break |
| DQ-23b | `DialogueMemory` (once, cooldown, recency, `memory.*` writes), `RuleFired`, save section `sf/dialogue` v1 | `sf_rpg`, `sf_save_bevy` | DQ-23a | exact unit; round trip + age rebase |
| DQ-24a | INFO filters compiled to rules with OpenMW-order priority (rpg-adapter "Rule compilation") | `mw_rpg` | DQ-23a | equivalence test: same INFO as `accepts()` across sampled contexts on the real install; µs per query printed |
| DQ-24b | Session, topic list, Info/Service Refusal on the rule DB (rpg.md "Adapter hook"); `accepts` kept only as the test oracle | `sf_rpg`, `mw_rpg`, `mw_rpg_bevy` | DQ-24a | DQ-24a test still exact; DQ-3 unchanged |
| DQ-25a | `sf_rpg::barks`: `BarkCue` queue, dedupe, gates, budget, `BarkLine` out (dialogue-rules.md "Barks") | `sf_rpg` | DQ-23b | headless exact (storm of 20 cues) |
| DQ-25b | Morrowind Voice DIAL on rules (`voice.rs` `select`, choice 0, result script), triggers from AI/combat/crime events, Barks presenter | `mw_audio`, `mw_rpg_bevy` | DQ-25a, DQ-24a, DQ-14 | headless trigger tests; owner DJ-7 |
| DQ-39 | Quick replies (owner 2026-11-25, replaces GTA's greet/antagonise button): when an NPC addresses the player (guard warning, "can I help you?", beggar, hawker), 2-3 short timed replies on screen without the dialogue window (defuse/apologise, pay, retort, ignore); the outcome by temperament (AI49) and rule DB | `sf_rpg`, `sf_rpg_ui`, `mw_rpg_bevy` | DQ-23, DQ-25, AI50 | headless: each reply's outcome, timeout = ignore; owner DJ-15 (was DJ-8, which DQ-29b keeps) |

### Stage 4b: dialogue as gameplay (owner 2026-11-30)

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-40 | SPEC in dialogue-rules.md "Checks and gated options": `Test::CmpFact`, `OptionState`, `Check`/`CheckRules`, retry policy in memory, `check.*` outcome concepts, passive interjections, `player.look.*`; industry comparison from [1]-[5]; append DQ-41..43 rows to the loop plan | docs | DQ-22 | **done** when the section, the "Tests" cases and rows with exact tests exist; DQ-40-REV reviews them against `sf_rpg` as built; **spec written 2026-12-01** (`dialogue-checks.md`, + DQ-42b Morrowind host); **reviewed 2026-12-01** (DQ-40-REV: 13 fixes) |
| DQ-41a | `Test::CmpFact`; option gating: `DialogueSession::options()` returns `OptionState` per choice (`Open`, `Locked{reqs: [{fact, need, have}]}`, `Hidden`); `Choice` and `SceneOption` gain `lock: Show\|Hide` | `sf_rpg` | DQ-23a, DQ-35a | exact: `player.stat.persuasion >= 40`, stat 35 -> `Locked{need 40, have 35}`, stat 40 -> `Open`; `lock: Hide` -> `Hidden`; `CmpFact(>, memory.player.c1.failed_at)` with stat 36 vs 35 -> `Open`; `Missing` per `on_missing`; **done 2026-12-01** (`sf_rpg::options`; `Choice` unchanged, see dialogue-checks.md) |
| DQ-41b | `CheckRules` trait (adapter: modifier, difficulty, formula) + `Check { stat, dc, mode: Roll\|Score, retry }`; `odds()`; seeded roll (`hash(first-attempt tick, speaker, option)`), result and retry lock stored in `DialogueMemory` | `sf_rpg` | DQ-41a, DQ-23b | exact: same inputs, same roll; attempt, save, load, retry -> same result and `Locked`; `OnStatGain` reopens at stat+1 only; `Never` never; odds table for d20+mod vs dc exact for 5 mods; no RNG state outside the seed; **done 2026-12-01** (`sf_rpg::checks`; roll seeded by attempt, not tick: dialogue-checks.md) |
| DQ-41c | Outcomes: queries `check.<id>.pass` / `.fail` (with `event.margin`), `DialogueOutput::Effect` for `AddFact`, `StatOp`, disposition, `RuleFired` writes; passive interjections as `Concept::Named("passive.<scene>")` queried after each NPC line (`Ranked`, `max 2`) | `sf_rpg` | DQ-41b, DQ-25a | exact: fail queries `check.x.fail` once and emits exactly one `AddFact` effect; passive rule fires only at stat >= threshold, cooldown honoured, speaker = the skill cast member; **done 2026-12-01** (`DialogueEffect` data, `answer_check`, `options::passives`: dialogue-checks.md) |
| DQ-42 | UI: option row shows have/need or odds band + number, locked greyed with reason, failed-check line, interjection line; Classic window shows the same text in its list; Cinematic panel | `sf_rpg_ui`, `sf_ui_screens` | DQ-41c, DQ-29a | unit view-model: row text per state; owner **DJ-11** (an arena scene with one gate, one roll, one passive); **done 2026-12-01** (view-model + the dialogue window rows; the Cinematic panel waits on DQ-29a); **DQ-42b done 2026-12-01** (Morrowind host, showcase on Arrille in the talk lab, DJ-11 registered) |
| DQ-43a | Morrowind: `CheckRules` = the host's persuasion formula (Admire/Intimidate/Taunt/Bribe), Modern shows its odds, Classic unchanged | `mw_rpg`, `mw_rpg_bevy` | DQ-41b, DQ-24b | real-install exact: shown odds come from the same function that resolves a try (call both); DQ-24a equivalence and DQ-3 unchanged; **done 2026-12-01** (`[N%]` before each Persuasion option) |
| DQ-43b | `player.look.*` facts: visible attire value (data on items, outer layer per body zone), `bloody`, `groomed`; used by gates | `sf_rpg`, `mw_rpg_bevy` | DQ-41a, equipment as built | exact: a coat over rags uses the coat; unequip changes the fact the same tick; **done 2026-12-01** (`player.look.attire`; `bloody`, `groomed` read `Missing` until a blood or grooming state exists) |

Changes to existing rows: **DQ-35a** (`SceneOption` gets `lock`); **DQ-23a** (`CmpFact` is DQ-41a, kept out of 23a to avoid reopening it);
**DQ-39** replies may carry a check (`reply` rule with `Check`) and an optional in-line window ("interject" during a line, no text hint,
Mass Effect [8]) reusing `Deadline`; **DQ-24b** emits `options()`.
 Rows from `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §5 (sources there).

### Stage 5: cinematic conversations

Ends with: Modern Morrowind talks in staged scenes; Classic keeps the window; conversations break off on threat.

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-26 | Spec: rpg.md + ui "Dialogue presentation" (presenter trait, shot solver, pacing, interrupts) + industry comparison | docs | – | **done 2026-11-26** (56b49233, new superfargoth/docs/specs/dialogue-presentation.md) |
| DQ-27 | Presenter trait; Classic = today's window behind it. Unit: same requests | `sf_rpg_ui`, `mw_rpg_bevy` | DQ-26 | `cargo test -p sf_rpg_ui`; DJ-1 |
| DQ-28a | Camera takeover (blend, cut, look hand-back). Headless: no NaN, eye free | `sf_camera(_bevy)` | DQ-27 | `cargo test -p sf_camera_bevy` |
| DQ-28b | Shot solver, pure. Sanity suite | new `sf_dialogue_stage` | DQ-28a | `cargo test -p sf_dialogue_stage` |
| DQ-28c | Shell: participants, rapier `Occlusion`, writes the takeover. camera.ron | new `sf_dialogue_bevy` | DQ-28b | `cargo test -p sf_dialogue_bevy` |
| DQ-29a | Cinematic + Barks logic: pager, pacing, panel model. Exact | `sf_rpg_ui` | DQ-27 | `cargo test -p sf_rpg_ui` |
| DQ-29b | Subtitle, panel, deadline widgets; theme; Modern default | `sf_ui_screens`, `mw_ui`, `mw_rpg_bevy` | DQ-29a, DQ-28c | `cargo test -p sf_ui_screens`; DJ-8 |
| DQ-30a | Gaze plan + talk signal, pure. Exact | `sf_dialogue_stage` | DQ-28b | `cargo test -p sf_dialogue_stage` |
| DQ-30b | `look_target`, nods, gestures, `TalkRig` (Morrowind `Talking`; drop the `Y` scaffold) | `sf_dialogue_bevy`, `mw_actors_bevy` | DQ-30a, anim lane | `cargo test -p sf_dialogue_bevy`; DJ-9 |
| DQ-31a | `Interrupt`, resume records, `talk.interrupted` cue, save gate. Exact | `sf_rpg` | DQ-25a | `cargo test -p sf_rpg` |
| DQ-31b | `Deadline` on `Choosing`. Exact | `sf_rpg` | DQ-31a | `cargo test -p sf_rpg` |
| DQ-31c | Morrowind triggers + wire the claim. Headless | `mw_rpg_bevy` | DQ-31a, DQ-12 | `cargo test -p mw_rpg_bevy` |
| DQ-32a | `VisemeTrack`, Rhubarb TSV reader, talk from visemes. Exact | `sf_dialogue_stage` | DQ-30a | `cargo test -p sf_dialogue_stage` |
| DQ-32b | Bake: decode, Rhubarb, cache by hash; log counts and seconds | `mw_bake` | DQ-32a | `cargo test -p mw_bake`; DJ-10 |

### Stage 5b: living conversations (owner 2026-11-30)

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-44 | SPEC in dialogue-rules.md "Exchanges" and dialogue-presentation.md "Walking": `ChatCue`, `Exchange`, audibility, overhear effects, truthful gossip lines, `SceneMode::Walking`, `Pause` vs `Interrupt`, escort pace contract; industry comparison [9][12][14][15][16] | docs | DQ-26, DQ-25a | **done 2026-12-01** (new superfargoth/docs/specs/dialogue-exchanges.md; walking is a session mode, so DQ-46a drops DQ-35b; DQ-45c added); **DQ-44-REV done 2026-12-01** (13 fixes, spec "Review") |
| DQ-45a | `sf_rpg::exchange`: `ChatCue{a,b,concept,context}`, `ExchangeRunner` (chain via `then`, gaps, per-line bark gates, `exchanges.max_concurrent`, tick budget, cancel on `can_speak`/`Interrupt`/partner gone) | `sf_rpg` | DQ-25a, DQ-31a | exact: 4-line chain order and gaps; busy speaker delays the next line, never overlaps; partner despawned cancels; 10 cues -> at most `max_concurrent` run and queries stay under budget; **done 2026-12-01** (`sf_rpg::exchange`, dialogue-exchanges.md "As built") |
| DQ-45b | Overhearing: range + LOS falloff per line, partial hearing, `event.overheard`, `memory.player.heard.<id>` once per player, optional `Learned(topic)`/lead from an exchange (subtitles: DQ-45c, the game toast path) | `sf_rpg`, `mw_rpg_bevy` (the `Learn` arm) | DQ-45a | exact: player at 8 m hears all lines, at 30 m none, at the edge only the nearer speaker's; hearing twice writes once; two players hear independently; **done 2026-12-01** (dialogue-exchanges.md "As built") |
| DQ-45c | Morrowind host: `ExchangeHost` over actors (ear ray), runner system, `Learn` -> `AddTopic`, 2 showcase chat chains, talk-lab cue key (added by DQ-44) | `mw_rpg_bevy`, `bevyrrowind` data | DQ-45b | headless real install: the cue key yields 4 lines heard at 8 m, none at 30 m (DJ-16's reachability proof); owner **DJ-16**; **done 2026-12-01**, DJ-16 awaiting owner |
| AI42b (ai.md) | Chatter slots and gossip swaps emit `ChatCue`; the line is built from the swap record (`event.fact`, `event.teller`, `event.hops`) | `sf_ai` | AI42, AI43, DQ-45a | exact: swap result identical with and without an audible player (tier-invariance); every emitted line names a fact the speaker holds |
| DQ-46a | Walking session: `SceneMode::Walking{range_m, pause_m}`, `Pause`/resume on the session, resume record shared with DQ-31a, lines paced to walk time | `sf_rpg`, `sf_save_bevy` | DQ-31a | exact: leaving range pauses without losing history; returning resumes at the next unplayed line; combat `Interrupt` ends and queries `talk.interrupted`; save mid-pause round-trips ; **done 2026-12-01** (dialogue-exchanges.md "As built") |
| DQ-46b | `Walking` presenter (HUD subtitles, reply panel via DQ-39 widgets, gameplay camera untouched) + escort contract: speaker holds `Follow`/`Escort` pace while a walking session is open; mounted leader uses the same mode when travel's mount exists; game host (`OpenWalking`, walk-away skip) | `sf_rpg_ui`, `sf_ui_screens`, `sf_ai`, `mw_rpg_bevy` | DQ-46a, DQ-29b, AI38 (followers) | view-model unit; headless sim: a speaker stays within `walk.pace_range_m` of a player moving at run speed over 60 s; owner **DJ-12** |
| DQ-47 | Morrowind showcase pack (owner question 4): ~12 text-only exchanges per showcase town written to the facts (weather, hour, quest stage, a known deed), one walking scene; flagged "Scrib content" | `bevyrrowind` data, `mw_rpg_bevy` | DQ-45b, DQ-46b, AI42b | reachability test over the real content: every exchange has a context that selects it (CONTRIBUTING "check is proven reachable"); owner **DJ-13** |

Changes: **DQ-25a** unchanged (barks stay single-speaker); **DQ-31a** the resume record also serves `Pause`; **AI42** splits into AI42
(companion remarks) and AI42b; the roadmap sentence "walk-and-talk scenes: queued after Stage 6, seam only" becomes DQ-46a/b.
 Rows from `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §5 (sources there).

### Stage 6: authoring for new content (framework)

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-33 | Research: `bevy_yarnspinner` 0.10 compiler for node groups/saliency, `VariableStorage` fit (separate slice) | research | – | **done 2026-11-26** (7c1fec90, research note dialogue-authoring-2026-11-26.md) |
| DQ-34 | Spec: `DialogueScene` model, stable line IDs, string tables per locale | docs | DQ-33 | **done 2026-11-26** (429a3252, superfargoth/docs/specs/dialogue-authoring.md, own Yarn 3 subset parser) |
| DQ-35a | `DialogueScene` model, `SceneDb`, `validate`, `Response.scene`. Round trip | `sf_rpg` | DQ-34, DQ-23a | `cargo test -p sf_rpg` |
| DQ-35b | `SceneCursor` runner in `DialogueSession`, scene outputs, `SceneWrite`. Exact unit + save mid-node | `sf_rpg` | DQ-35a, DQ-23b, DQ-24b | `cargo test -p sf_rpg` |
| DQ-36a | Own Yarn 3 subset lexer + parser to AST, upstream fixtures + notice. Parse goldens | new `sf_dialogue_yarn` | DQ-34 | `cargo test -p sf_dialogue_yarn` |
| DQ-36b | Lowering to `DialogueScene` + rules, rejection list, deterministic tagger. Testplan goldens + ID stability | `sf_dialogue_yarn` | DQ-36a, DQ-35b | `cargo test -p sf_dialogue_yarn` |
| DQ-37a | `LineTable`: CSV per locale per mod, fallback, override, lock/stale, voice key, `export_base`. Exact unit | `sf_rpg` | DQ-35a | `cargo test -p sf_rpg` |
| DQ-37b | `SceneLine` in the dialogue view-model + journal re-render from `source`. Unit | `sf_rpg_ui` | DQ-37a, DQ-35b | `cargo test -p sf_rpg_ui` |
| DQ-38 | `LineProvider` seam, off by default. Unit: no state writes | `sf_rpg` | DQ-35b | `cargo test -p sf_rpg` |

Ink importer (`bladeink`) and radiant quest templates (alias `Query` fill): queued after Stage 6, seam only today.
Walk-and-talk is built in Stage 5b (DQ-46a/b).

### Stage 7: NPCs remember the player (owner 2026-11-30)

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-48 | SPEC in dialogue-rules.md "Recall" + ai-memory.md pointer: `knows.*` detail keys, per-fact once, template args, recall concepts and order, band variants, `Tell`/`Silence` effects, journal read-out, validator; industry comparison [6][9][10][11][12] | docs | DQ-22, AI0e | **done** when sections, tests and rows exist; DQ-48-REV; **done 2026-12-01** (new superfargoth/docs/specs/dialogue-recall.md; DQ-49b/DQ-50 build on a `RecallSource` seam with a fake source, so only DQ-49a waits for AI13) |
| DQ-49a | Facts `speaker.knows.<kind>.{conf,hops,age_days,value,teller,place}` and `event.fact` resolved from `sf_ai` memory (`impl RecallSource`, dialogue-recall.md; not a `FactResolver`) | `sf_ai` | AI13, DQ-23a | exact: witnessed -> hops 0, conf 255; second-hand -> hops 2 and teller set; retracted or decayed below `ai.memory.forget_below` -> `Missing` |
| DQ-49b | Per-fact once key (`once` scope may include `event.fact`) and fact-driven line macros (`{place}`, `{when}`, `{teller}`); `render` choice "I saw"/"they say" by `hops` | `sf_rpg` | DQ-23b, DQ-49a | exact: a speaker with 3 facts mentions each at most once over 5 greetings; text differs for hops 0 vs 2; unknown macro is a load error; **done 2026-12-01** (`sf_rpg::recall`; the 5-greetings case runs in DQ-50 with `pick`) |
| DQ-50 | Recall flow: `bark.recall.<kind>` on first sight (cooldown per speaker) and greeting order quest > recall > generic, cap one recall per meeting; band variants by `player.rep.here` | `sf_rpg` | DQ-49b, DQ-25a | exact on a fixture town: Hated vs Admired pick different lines for the same fact; one recall per meeting; `speaker.knows` Missing -> generic greeting; **done 2026-12-01** (framework flow; game host binding with DQ-53) |
| DQ-51 | `Tell` and `Silence` as dialogue effects: `Tell` makes the listener hold a `Known{heard_from: player, hops+1}` at a confidence from a check; `Silence` retracts one fact at one holder after a check; true facts only | `sf_rpg`, `sf_ai` | DQ-41c, AI43 | exact: telling a held deed adds it to the listener and the next swap spreads it; telling an unheld fact is refused; silence drops exactly one holder's copy, others keep theirs |
| DQ-52 | Journal "What they say" page: per settlement band and the rumours the player has heard about themselves (from `memory.player.heard.*` and told-by facts), nothing unheard | `sf_rpg_ui`, `sf_ui_screens` | DQ-49a, AI44, DQ-45b | exact view-model: a place's band text; a rumour appears only after it was told or overheard; owner **DJ-14** |
| DQ-53 | Morrowind: quest stages as fact kinds (`deeds.ron`: quest, stage -> kind, value); fact kinds and Classic = fame (MA13); showcase recall lines | `mw_ai`, `mw_rpg` | DQ-50, MA13 | real-install exact: setting a mapped stage writes the deed once (reload does not duplicate); Classic keeps vanilla greeting selection (DQ-24a equivalence) |

Changes: **AI44**/**MA13** expose `ReputationView` read by `player.rep.*` (already named); **DQ-25b** adds `bark.recall` triggers to its
list; **DQ-38** unchanged (a provider may only paraphrase a recall line, never choose one).
 Rows from `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §5 (sources there).


## 5. Spec changes (spec slices before build slices)

- DQ-1 `scripting-adapter.md`: title/Goal/"Decision" (Luau translator) and the M5 status table contradict the as-built
  interpreter and the wiki; rewrite for the interpreter, Luau later binds the same game API (owner 2026-11-25; done DQ-1); register MS-4/MS-5.
- DQ-16 `rpg.md` "Quests" + "World and character state" (status, objectives, aliases, facts); `journal-ui.md` gap P2.
- DQ-22 `rpg.md` "Dialogue" "Database" + "Adapter hook": `accepts` becomes rule compilation; update the agent summary
  ("first passing response wins") and "Research" (challenges §5.3 again: rules + scenes, not one graph).
- DQ-26 `rpg.md` "Dialogue presentation" (new) and `rpg-adapter.md` Co-op (listeners, interrupts).
- DQ-34 `rpg.md` "Authoring" (new); `rpg.md` Open question 2 resolved by line IDs.
- Wiki `engine/rpg-and-scripting.md` "Known limits" updated by DQ-5/DQ-11; a ledger `docs/ledger/dialogue-quests.md`
  starts with DQ-2's first number.

## 6. Dependencies on other lanes

- **Interaction:** activation contract IN31 (DQ-6). **Crime:** `LockState` (crime-adapter A0/A5) for `Lock`/`Unlock` (DQ-7).
- **AI:** MA2 packages + script AI functions, MA4 Hello/Fight/Flee, MA5 detection, MA6 jail (ai-adapter). Gossip
  spreading reputation (owner 2026-11-25) is AI-owned; it writes reputation facts this lane's rules read (DQ-23).
  This lane owns the dialogue side of memory (2026-11-30): `knows.*` detail keys, per-fact once, recall, `Tell`/`Silence`
  (DQ-49a-DQ-51); AI42b emits `ChatCue` from gossip swaps (DQ-45a). DQ-39 waits for AI49/AI50 (AI lane, not built).
- **Combat:** death and hit events (DQ-12); interrupts consume combat start (DQ-31).
- **Crime:** fines/jail hooks (DQ-15); witness reports interrupt conversations (DQ-31).
- **Animation:** look-at, additive talk layer, `PlayGroup` slots (DQ-30).
- **Travel:** `PositionCell`/service travel used by quests (DQ-7 covers the script side).
- **Provides:** running object scripts (scripted doors, traps, AI packages from scripts), quest facts +
  `QuestChanged`, the bark presenter, the `Interrupt` command.

## 7. Owner questions

1. In cinematic mode, Morrowind's topics show as a choice panel beside the framed NPC, and keywords inside a line
   stay clickable? **Recommend yes** (keeps Morrowind's topic play inside a modern scene).
2. Combat, damage or a crime nearby ends a conversation with a bark; talking again later resumes with topics and
   history kept? **Recommend yes.**
3. Text-only lines with procedural talking animation, no text-to-speech voices? **Recommend yes.**
4. Co-op: other players near a conversation see its lines, only the player who started it chooses? **Recommend yes.**
5. Morrowind (no markers): the tracked quest's latest journal line shown on the HUD in Modern, hidden in Classic?
   **Recommend yes.**

Owner answers 2026-11-25: all five yes, as recommended.

**Owner answers 2026-11-30** (research `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §7):
6. A failed check reopens only when something changed (skill rose, a new fact or item, the situation); reloading gives
   the same roll; story-critical checks are one-shot and marked. (DQ-41b)
7. The player may boast about true deeds to spread them faster; no invented rumours; silencing stays (2026-11-26). (DQ-51)
8. New text-only showcase lines: yes, about a dozen exchanges per showcase town, optional, Modern only, off in Classic. (DQ-47)
Decided from the standard, not asked: a walking conversation pauses when you fall behind and resumes at the next line;
a fight or crime ends it with a remark (DQ-46a).
Definition fixes still owed (research §6), for the loop's REV passes: DQ-14's check (DJ-4 vs AU-3/AI-13), vague verify
cells in DQ-5b4, DQ-5f2, DQ-5f3, DQ-6/7/8, DQ-3d, DQ-11, DQ-27, DQ-31a/b, DQ-32b; DQ-35a/b carry DQ-41a's `lock` field.
