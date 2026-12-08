# Lane roadmap: NPC life (schedules, activities, scenes, reactions; the code that clips drop into)

Owner 2026-12-08: "push forward until we have life in the game": characters that do their schedules, follow complex
plans and actions (all animated, with animated sub-tasks), coordinate with each other and react to what the player
does. The bar is GTA 5 / GTA 6: a very wide array of behaviours, never one inn scene. **This lane is code and data
only: no clip generation, no clip tuning.** When it is done, generating clips is all that is left.

Design: `docs/research/ai-animated-life-2026-12-07.md` (the contract, sections 3-5), how other games declare this as
data: `docs/research/ambient-life-rage-redengine-2026-12-08.md`. Audit this plan starts from:
`docs/reviews/life-audit-2026-12-08.html`. Specs it drives: `interaction-activities.md`, `ai.md`, `ai-schedules.md`,
`world-reactions.md`. It takes over rows L1-L8 of the research doc and ACT2b-ACT7, and the open rows of `ai.md` Stage 2-4
that are about a day in town (marked row by row in `ai.md` and `interaction.md`, 2026-12-08).

## 1. Goal

What the player meets, anywhere in the world, with no code written per case:

| Family | Examples (each is a few records) |
|---|---|
| A day | work in the morning, a meal, an errand, an evening out, home, bed; different by class, person, weekday, weather |
| Work | knead, hammer, saw, sweep, scrub, stir, write, sort, weigh, stock shelves, tend plants, fish, chop wood, guard a post, patrol, light lamps |
| Rest and leisure | sit, lean on a wall, smoke, read, drink, eat, warm hands, watch the sea, nap, play dice or music, pray |
| On the move | carry a load, eat while walking, walk and talk in pairs, follow, deliver, do a round |
| Together | chat, argue, greet in passing, hand over, trade across a counter, serve a table, share a bench, gather around something |
| Reacting | glance, nod, step aside, stop working and watch, back away, flee, call out, fetch a guard, come and look, go back to work when it is over |
| Reacting to the player | weapon drawn, standing too close, following, staring, taking their things, sitting in their seat, breaking into a chat, a fight nearby, a body found |

**Done means:** every row above can be authored by saving files while a dev build runs; every move the records name is
either played from a clip or shows a stand-in and is on the wanted list; dropping a clip and its sidecar into the
library replaces the stand-in with no other edit.

## 2. Where we are (2026-12-08, from the audit)

- **Runs in towns:** schedules (two acts: stay, use a bed), wander, perception, the concern table, greetings, gaze,
  shelter, far-away simulation, the 20 everyday gestures, the performer (one owner of pose, hands, mouth, gaze).
- **Runs only in the object-use test level:** the activity runner and its one activity; hand-over; errands.
- **Not built:** anything in a town that starts an activity; goals; prop state; place offers; scenes; reactions as
  performances; activities that survive distance; method files; stand-ins; the wanted list.
- **Still code per routine:** sitting and lying (`slot_use.rs`), the lamp round, errands, door passing, greeting,
  reactions: one host each, with content names in Rust.

## 3. The model (what every row builds toward)

One direction: **occasion -> choice -> place -> performance -> moves**. Nothing below decides what comes next.

| Record | Says | Words it needs |
|---|---|---|
| schedule | windows of a day: an occasion kind (a tag: work, meal, leisure, duty, rest), a place, what to do | `Stay`, `Use`, **`Do(task or activity)`** |
| task, method | ordered ways to honour an occasion, across places (a table, else the bar, else home; buy, carry, put away) | exists in the planner; needs files |
| place | offers: an activity or scene, for which occasion and whom (criteria), weight, how many at once, hours, how long people stay; offers sit in groups a quest, a script or the calendar switches (a market day, a festival); proposes scenes to who is present | new |
| activity | one actor visibly busy: what the body must be in (**base**), roles (slots, world props, **own props**), a **goal** read off the world, weighted **moves** chosen one at a time | replaces steps / repeat / wait |
| base | where the body is while riders run: in a slot (seat, bed, lean, counter), standing at a spot, or **moving** (walk, carry, follow, a round) | pose families and their way in and out as data |
| move (use) | one clip-sized act: parts (enter, loop, variations, exit, fast exit), channels, marks, the effect at each mark, alternatives by condition | exists as `sf.interact.use`; gains parts, effects, alternatives |
| scene | several actors: roles with filters, a formation (facing pair, side by side, ring, across a surface), shared marks, a goal | new |
| response | what an event or a concern level makes this kind of person perform (a move, an activity, a scene, a directive) and how they leave what they were doing (borrow, unwind, fast exit): chance by who caused it (player, friend, threat, stranger), distance gates, cooldown, a line to say | replaces the reaction rungs in Rust |
| traits | per person: pace, boldness, sociability; the seed of every weighted choice | new, small |
| clip sidecar | written by the tool that made the clip: start and end pose family, loop, marks, channels | new (after the clip-end work of the animation session) |

Rules of the model:

1. **Brain states, performer reconciles.** Each decide tick the brain writes what it wants (`Wanted`: a base, riders,
   how to leave). The performer makes the body match and reports (`Seeking`, `Running`, `Paused`, `Done`, `Failed(why)`,
   `Unwound`). The brain alone decides what follows.
2. **Done is a fact about the world** (portion left, work done, lamp lit, partner gone) or the occasion's end. State
   lives on props and directives, so resuming after any interruption costs nothing.
3. **Two things at once = channels fit.** Riders run over any base, also a moving one. Nobody writes a clip or a rule
   per pair of activities.
4. **Three strengths of interruption:** borrow (lend gaze and mouth, go on), displace (unwind politely), abort (fast
   exit). One mechanism for a greeting, a schedule change, a drawn sword.
5. **An effect happens at a mark,** through one path that takes its cause. Out of view it happens at the same time,
   logically, and the body is placed mid-activity when it comes into view.
6. **One condition language.** Every `when` (offers, alternatives, responses, schedule rules) is a list of criteria
   over facts, the form dialogue rules already use (`sf_rpg::rules`: `"<key> <op> <value>"`, with namespaces for self,
   other, place, prop, world, event). No new fixed `when` struct; the gestures' one is moved over.
   Criteria combine with all, any and not.
7. **Stand-ins.** A move without a clip plays a generic stand-in: the base's loop, a reach to the grip or the mark by
   IK, its marks on the record's own timing, a dev label. One switch (`perform.stand_ins`): on in dev builds and test
   levels, off in a shipped game, where the rule stays "no clip, not offered". Nothing in this lane waits for a clip.
8. **The wanted list.** One report from the loaded records: every move with no clip per body, with what the clip must
   be (pose family at both ends, length, marks, prop class, heights), in a file the generator can read.
9. **Only a loop is required.** A base or a move is playable with its loop alone; enter, exit, variations, reaction and
   fast exit are optional lists of alternatives, each with its own criteria, one picked among those that pass. A
   missing part is a blend whose time is data. (The shape GTA V and RDR2 ship: research doc of 2026-12-08, section A.)

## 4. Rows, in order

Each row: mechanism in the framework, a made-up-name test for every new word of a format, the Morrowind side as data.
"Seen" is what the stage shows in `level-village` (a small synthetic village with a day-speed key), then in a town.

### Stage 1: the spine (a town that works, on stand-ins)
| Row | What | Agent |
|---|---|---|
| LF-1 | **Done 2026-12-08 (ab87e318, 470e6121; `sf_interaction/src/life/`, `sf_rpg::rules::Condition`; a base is a `clip_family` with `base`, a move a `use` with new optional fields, no new record kind).** Activity model 2 in the core: base + riders (`Wanted` / `Report`), goal, weighted moves, prop state, own props, criteria as the condition language. Old records migrated. (was L2, ACT2b) | engineer |
| LF-2 | **Stopped 2026-12-09 (A e8e93ab0, B d20f5214, C1 fae5db2a, C2a f9c737ae, settle of a base 5c497321, standing base dd500de5, clipless base a04fbdea done; left: own props drawn and stowed, host facts, moving bases).** The walker host on that contract: sitting, lying, leaning, standing at a counter are **base** records (no family names in Rust); hand uses are riders; stand-ins (rule 7). (ACT3 follow-up, ACT5) | engineer |
| LF-3 | **Built, `level-village` (01de2d96) awaits the owner's look; left: the wanted list.** The chain closed: schedule occasion kind and `Do`; place records with offers; `can_perform` and the offer table; the wanted list (rule 8). `level-village`. (was L3) | engineer |
| LF-4 | **Parked (owner 2026-12-09: the towns lack the props the catalogue assumes; check the game data first).** Breadth as data, against stand-ins: about 40 activities and their moves across the families of section 1, schedules by class, place offers for the Morrowind towns. | builder |
**Seen:** a village day on fast-forward: a dozen kinds of work, meals, an evening, beds. Balmora the same.

### Stage 2: one path for effects, special hosts become records
| Row | What | Agent |
|---|---|---|
| LF-5 | Effect cause path and its counter ("effects without a mark" reads 0 in view). (research doc section 4) | engineer |
| LF-6 | A round (a route of places with an activity at each) as a record; the lamp round becomes one and its host goes. Errands (AI31) become activities, started by schedules, quests and scripts (AI32). Door passing becomes a move with a reach. Dusk torches and shop locks are done by a person. | builder, engineer on escalation |

### Stage 3: interruption and reactions as performances
| Row | What | Agent |
|---|---|---|
| LF-7 | Borrow at safe marks, polite unwind, fast exit with an animated put-down; resume from world state. Covers the three interruption failures as a class. | engineer |
| LF-8 | Response records: a concern level maps to a performance per kind of person. The notice rungs in Rust (glance, bark, investigate) become records. Reactions to the player from section 1. | engineer |
| LF-8b | The rungs that were never built (today they stand in as Investigate, `sf_ai/src/notice.rs`): confront; report = a witness walks to a guard on crime's `ReportState`, and a stopped one files nothing (AI22); tidy = put a moved thing back (AI24), on `Relocate` (IN9c). | engineer |
**Seen:** draw a weapon in a busy room; walk through a workshop; take a tool and give it back.

### Stage 4: together
| Row | What | Agent |
|---|---|---|
| LF-9 | Scene records and their runner: roles, formation, shared marks, one leaves and all end. The exchange runner gets bodies. | engineer |
| LF-10 | The place proposes scenes to who is present and free (no negotiation between NPCs). Chat, greeting in passing, hand-over (item passes hand to hand at the shared mark, IN45b), trade across a counter, serving. | engineer |
| LF-11 | Moving bases: riders while walking; pairs and groups walking together; follow and escort driven. | engineer |

### Stage 5: a world that is already busy
| Row | What | Agent |
|---|---|---|
| LF-12 | Activities progress by time when far, and start part-way when the body appears. Rings: full, reduced, loop only, logical. An errand ends the same far away as near (AI32). | engineer |
| LF-13 | Scale run: 200 performers in the village, one measured run, ms per preset. | engineer |

### Stage 6: reactions that spread, days with plans
| Row | What | Agent |
|---|---|---|
| LF-14 | An incident spreads by distance: flinch, turn, gather in a ring, leave, talk about it after. | builder on LF-8 + LF-9 |
| LF-15 | Method files: alternatives and chains across places, appointments, deliveries. Traits and per-person variety. | builder, engineer for planner gaps |

### Clips (waits for the animation session's clip-end work; never tuned here)
| Row | What |
|---|---|
| LF-C1 | Sidecar per clip and a scanned library folder: a clip named for a move is picked up with no table row by hand. |
| LF-C2 | Repair and grade, never drop: a failing take plays with runtime correction at a lower grade; one report, worst first. |

## 5. How the lane is run (owner 2026-12-08)

- **This session coordinates** and holds this file; it writes each brief, spawns one agent per row, and refuses any
  work on a named clip. A defect seen on a clip is a class (one line for the animation session) or a bad take (the list).
- **One builder at a time, in the main checkout,** after the session that holds the build frees it.
- **While a row is built:** compile in the check lane on the touched crates (warm, seconds) and run the Bevy-free
  core's own tests. Nothing else.
- **At the end of a stage, once:** the dev build, the run of `level-village` through the real path with its log read,
  the owner's look, then one wide test run, one review, one fix round.
- **A row is one commit-sized deliverable per agent.** The agent stops at a compiling commit and reports: what the
  formats can now say, what it left, one line on what it decided and why.
- Guardrails of CONTRIBUTING stand: content as files, tunables wired, no Morrowind in the framework, no visual
  verdicts by agents.

## 6. Dependencies

- Animation session (2026-12-08): hips and lean, clips that start and end in the pose they join. LF-C1 starts from it.
- Navigation: `level-village` needs a navmesh from level objects (BG-249); doors between loaded cells (BG-162).
- Dialogue: scenes that speak use the bark and exchange runners; text stays Fluent.
- Stay in their own lanes: guard pursuit and search (AI29), suspicion, memory, gossip, reputation (AI13, AI23, AI25, AI43, AI44),
  companion commands and combat rules (AI39-AI41), the player's workstation menu (IN42). LF-14's "talk about it after" is the
  performance only; what people then know is AI43.
- Out of this lane, parked by the owner: simulated needs, an anonymous filler crowd, creatures, clip generation.

## 7. Decisions taken here (2026-12-08)

- Stand-ins in dev, "no clip, not offered" in a shipped game: the owner asked for a system that is complete before
  its clips exist; the 2026-12-07 decision (a missing clip means the action does not happen) stays the shipped rule.
- The steps list of `interaction-activities.md` "Model" is replaced by goal + moves (research doc section 5).
- One condition language, the dialogue criteria, instead of one `when` struct per record kind.
