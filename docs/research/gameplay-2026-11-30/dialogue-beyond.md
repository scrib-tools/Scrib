# Dialogue beyond Morrowind: checks, living conversations, memory (research, 2026-11-30)

Scope: owner decision 2026-11-30 (DECISIONS last dialogue bullet). Input to `docs/roadmaps/dialogue-quests.md`; docs only. "[n]" = Sources
at the end. Sources were read this run; where only a search excerpt was seen it says so. Claims I could not source are listed under
"Not sourced, dropped". Repo facts cite spec headings or row IDs.

## 1. Player-facing goal (paste over roadmap section 1)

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

## 2. Direction 1: dialogue as gameplay

### What shipped games do
- **BG3:** an option's check is d20 + ability modifier (+ proficiency) vs a predetermined DC; natural 1 fails and natural 20 succeeds;
  "Add Bonus" before the roll lets the party add spells/items; "Karmic Dice" (default on) tracks dialogue debt and raises auto-success
  chance after failures [1]. Larian's design intent: dice are central, a deliberate contrast to greyed-out options (secondary report, [1]).
- **Disco Elysium:** white checks can be retried after the related skill gains a point or a thought is researched; red checks are one-shot;
  passive checks run automatically in the background. Retry by skill-up encourages hoarding skill points and fails for a maxed skill [2]
  (search excerpts).
- **Cyberpunk 2077:** attribute, life-path and money gates; an unmet option is dulled, not hidden, with a fraction such as 4/6 (have/need);
  a met one is bold with the requirement beside it [3].
- **Fallout: New Vegas:** score-based speech checks (no probability); a failing option shows red, and a check that will fail has a
  humorously weak reply while a passable one has a good argument; non-speech skills gate lines too. Fame and Infamy per faction set
  attitudes [4] (search excerpts). Known pitfall: dialogue checking only one reputation axis [4].
- **KCD2:** success compares your ability with the opponent's, not a fixed value; weakening the opponent's side (poison, separating a
  guard) improves odds; attire, grooming and reputation count; strength, weapons and visible blood make intimidation; bribes work like
  haggling; your values always show, the opponent's only if you know them well [5]. Reputation is per town and per demographic and
  moves prices, refusals and guard searches [6].
- **Mass Effect 2/3:** timed Paragon/Renegade interrupts appear outside the wheel during a line, no text hint [8] (search excerpt).

### Canonical technique
A gated option is a **criterion over the same fact store** that selects lines (Ruskin; our `Facts`), not a separate quest-script layer.
Three kinds, all seen above: **gate** (deterministic requirement, shown locked with have/need: Cyberpunk [3]), **check** (compare a
modifier total with a difficulty; roll or score; odds shown: BG3 [1], KCD2 [5]) and **passive interjection** (a skill "speaks" when its
score clears a threshold, no click: Disco [2]). Retry is a policy stored in memory, never a reload.

### What we already cover
- Criteria over `player.stat.<id>`, `player.item.<id>`, `player.faction.<id>.rank`, `player.rep.here`, `player.rep.faction.<id>`,
  `speaker.knows.<kind>`, quest and `memory.*` facts, with weights, `once`, cooldown, `writes` to `memory.*` (dialogue-rules.md
  "Facts", "Rules", "Memory").
- Timed choices: `Deadline` on `Choosing` (DQ-31b); quick replies with `slot`, `Ranked`, `reply.*` and timeout = ignore (DQ-39,
  dialogue-rules.md "Seams for quick replies").
- Effects on other state go through the response's result script or commands (`StatOp`, `AddFact`; rules never write outside
  `memory.*`). Morrowind persuasion (Admire/Intimidate/Taunt/Bribe) is built in the host (DJ-2 awaiting owner).
- Authored branches: `SceneOption`, `SceneLine.cond`, `Once`, `Set` (dialogue-authoring.md "Model").

### Missing
1. Criteria compare a fact only to a **constant** (`Test::Cmp(CmpOp, f64)`), so "retry when the stat is above what it was when I failed"
   cannot be written. Needs `Test::CmpFact(CmpOp, FactKey)`.
2. An option has **no locked state**: `offer_choices(Vec<Choice{label,value}>)` and `SceneOption` are show/hide only. Needs
   `OptionState { Open, Locked(reqs), Hidden }` with have/need per requirement.
3. **No check resolver**: odds, a roll seeded by host tick + speaker + option id (so a save/load cannot re-roll), a margin for the
   outcome, a retry policy (`Never | OnStatGain(stat) | OnChange(fact) | Always`) written to `memory.player.check.<id>.*`.
4. **No outcome concepts**: `check.<id>.pass/.fail` queries so the failure line, the consequence (reputation fact, disposition, a guard
   called) and the retry lock are data.
5. **No `player.look.*` facts** (visible attire value, bloodied, dirty) for appearance gates (KCD2 [5]).
6. UI: requirement and odds on the option, a failed-check line, passive interjections (a small "voice" line before the options).

### Decisions (from sources, not owner questions)
- Default presentation of an unmet option is **locked and visible** with have/need (Cyberpunk [3]); `hide_if_unmet` is per option for
  secrets. Odds are shown as a band plus number for rolls; scores show have/need.
- Checks resolve **on the host**, seeded (`hash(host tick of first attempt, speaker, option)`), result stored so reload repeats it.
- Retry default `OnStatGain` for social checks (Disco [2]); a pack may set `Never` for story beats. Retry does not require a skill point
  to be spent: any rise of the tested stat reopens, which avoids the hoarding trap [2].
- A check is `Roll` (BG3 style) or `Score` (FNV/Cyberpunk style); the framework ships both, an adapter picks by data. Karmic dice are a
  tunable (`dialogue.check.karma`, default off in the framework; it is a feel choice, see BG3 [1]).

## 3. Direction 2: living conversations

### What shipped games do
- **Valve (L4D):** each survivor has a large line database chosen by activity and state; a line can trigger an automatic response from
  another character, so conversations are generated from shared history, and the game checks who is present before choosing a
  conversation that includes whoever is around [16] (developer commentary and a talk summary).
- **BG3:** "banter" is overheard conversation between two or more companions outside cutscenes, with fewer variants than cutscenes,
  "when travelling" [14].
- **Dragon Age:** in Inquisition a banter or conversation interrupted by combat or a cutscene could not be resumed; Veilguard picks it up
  where it left off [15] (search excerpt; Inquisition banter plays at specific points of missions, [15]).
- **Talk of the Town (research):** nearby characters may eavesdrop on a statement or lie at a set probability; what two characters talk
  about is chosen by the salience of what they know, the count set by relationship strength and extroversion [9].
- **ESO ambient dialogue:** NPCs comment on quests you completed and tell you what they have heard of your actions [17] (search
  excerpt, ESO, a data point only).
- Not sourced, dropped: RDR2 pair conversations and the greet/antagonise inner workings, KCD2 NPC-to-NPC chat, Cyberpunk holocalls
  while driving, Witcher 3 riding conversations (see end).

### Canonical technique
Two NPC lines are two queries on the same rule DB: speaker A queries `chat.<kind>`; the winning rule's `then` (a follow-up concept with
`who: Listener`) makes B answer (Ruskin [16]); the pair is picked by the AI's meeting logic, the topic by facts. Overheard = audibility
gate toward a player listener, with an optional probability (ToTT eavesdrop [9]). Walk-and-talk = the same session with a presenter that
keeps the gameplay camera and pauses, not ends, when a participant drops out.

### What we already cover
- `Response.then: FollowUp { concept, delay_ticks, who: Speaker | Listener }`, `Concept::Named`, `listener.*` facts with `is_player`
  (dialogue-rules.md "Rules", "Facts").
- Barks pipeline: `BarkCue`, urgency, dedupe, gates (one line per actor, range, `max_concurrent`, budget), `BarkLine`, `Barks`
  presenter, subtitle only (dialogue-rules.md "Barks").
- AI side: `Converse` drive (ai.md row 3), paired-slot chatter cues and companion remarks (AI42), `UseSlot` (AI14), gossip meetings at
  scene/slot/NPC-to-NPC `Converse` (ai-memory.md "Gossip"), `Follow`/`Escort` that holds the leader's pace (followers.md).
- Interrupt and resume records (DQ-31a), `Deadline` (DQ-31b), presenters incl. `Barks` (dialogue-presentation.md "Presenter seam").

### Missing
1. `BarkCue` has **one speaker**; no `ChatCue { a, b, concept, context }` and no runner that plays a chain across two actors with gaps,
   cancels on `can_speak`, interrupt, or one partner leaving (`Exchange`).
2. **Audibility** for the player: range and LOS falloff, partial overhearing (first lines missed), and what overhearing *does*
   (`memory.player.heard.<id>`, a topic or lead via `Learned`, a journal "heard" entry; compare Caves of Qud's journal tab for gossip [13]).
3. **Truthful gossip lines**: what is said must be a swap that is really happening. ai-memory swaps are the simulation truth; the chat
   is its presentation (`event.fact`, `event.teller`, `event.hops`). Tier-invariance must hold: a swap yields the same result whether or
   not a player hears the line (ai-memory "Gossip", tier-invariant).
4. **Walking session mode**: a scene flag `Walking { range_m, pause_m }`, a `Pause`/resume state distinct from `Interrupt`, a presenter
   with no camera takeover and the reply panel on the HUD, and an AI contract that an escort/guide keeps pace while speaking.
5. Content: Morrowind has no NPC-NPC chat; the showcase needs a small authored pack (owner question 4).

### Decisions
- Exchanges are **cosmetic and bounded**: global `exchanges.max_concurrent`, `audible_range_m`, tick budget like barks; no exchange
  changes simulation state except through the player hearing it (`memory.player.*`), which is per player.
- Gossip exchanges are generated from the swap record, never invented; a line that names a fact must be backed by a `Known` in the
  speaker's memory (`speaker.knows.*`), checked by a validator test.
- Interrupt vs pause: combat/crime/damage still **end** a session with `talk.interrupted` and a resume record (DQ-31a); leaving the
  walking range **pauses** it with the same resume record (DA Veilguard resume [15]).
- Mounted walk-and-talk is the same mode; range uses the leader's speed; it needs travel's mount, so the row says "when travel's mount
  exists" (no timeline claim).

## 4. Direction 3: NPCs remember the player

### What shipped games and research do
- **KCD:** reputation is per town and per demographic (soldiers, villagers, monks); crimes, dialogue answers, refusing tasks, speech and
  intimidation outcomes move it; guards are most sensitive; no decay numbers are published [6].
- **Watch Dogs: Legion:** characters "remember things you've done for them or against them" and the memories spread to their friends and
  enemies; hospitalising someone disrupts their schedule and ripples to their circle; a character can dislike one operative without
  disliking the whole faction; extreme hate blocks recruitment and can trigger revenge missions [12].
- **Dwarf Fortress adventure mode:** the player can spread rumours by bringing up incidents or bragging in front of witnesses
  (summarising works better); any rumour an NPC can spread, the player can; rumours spread off-screen when a holder is offloaded; no
  false rumours spread (except with secret identities) [11] (search excerpt of the wiki).
- **Talk of the Town / Gossamer (research):** ToTT's stated problem is characters who "appear cognizant of the player's behavior in
  another area before word of it could have spread"; its knowledge has evidence, strength, mutation and forgetting [9]. Gossamer
  argues typed single facts lose "informational and narrative richness" and proposes witness, reflection, propagation and decay phases
  with a weight that decays and culls memories [10]. Ours keeps typed facts without mutation (owner AI decision 8) but must carry enough
  structure (who, what, where, when, from whom) to narrate.
- **Caves of Qud:** gossip is a kind of secret kept in a journal tab; factions reward gossip about themselves [13]. **Skyrim:** greeting
  lines that comment on your crimes exist (UESP generic dialogue, search excerpt [18]).
- **Nemesis (Shadow of Mordor/War):** no readable primary source this run (the GDC 2018 talk page is a blurb [19]); ai-memory's
  "Relations and vendettas" stays on its own sources.
- **FNV, KCD:** reputation in dialogue is checked per faction/town [4][6].

### Canonical technique
Per-holder typed knowledge (`Known`: heard_from, hops, confidence), swapped at meetings, aggregated per settlement into a band (ai-memory
"Gossip", "Reputation per settlement and per faction"). Dialogue **reads** it through facts and **speaks** it through rules: a recall is
a normal rule on a concept, gated by `knows`, `once` per fact per speaker, with variants per band and per hop count. The player gets a
read-out of what they have *heard*, and verbs to spread true deeds (DF [11]) or suppress one (owner 2026-11-26: bribe/intimidate makes one
holder drop one fact; no lies).

### What we already cover
- ai-memory.md: `Fact`/`Known`, witnessed vs heard (`hops`, `confidence`), no mutation, retraction, decay, bounds, gossip swaps incl.
  travellers (witness 0, local 1, traveller 2, next town 3), settlement score and bands (Hated..Admired), faction reputation as
  `Membership.reputation`, `Wanted` and `Jailed` facts, `ConsequenceRules` (prices, bans, grudges), Classic = fame, saves `sf/aimemory`.
  Rows AI13, AI43, AI44, AI25, MA13, AI46.
- Dialogue side: `speaker.knows.<fact_kind>` (best confidence), `player.rep.here` (band), `player.rep.faction.<id>`, `memory.*`
  with once and cooldown, `bark.thief`/`bark.witness`, `OffenceDef.say` (dialogue-rules.md "Facts", "Barks").

### Missing
1. Fact detail for lines: `speaker.knows.<kind>.hops / .age_days / .value / .teller / .place` and `event.fact` ("I saw" vs "they say";
   "a traveller told me"). Today only best confidence is a key.
2. **Per-fact once**: `once` is per rule id; a speaker with three known deeds needs "mention each at most once", i.e. a once key that
   includes `event.fact`.
3. **Template arguments** from a fact (place, age, teller name) in `render`, so one rule serves all deeds of a kind.
4. **Recall flow**: a standard concept family (`bark.recall.<kind>`, `talk.recall.<kind>`) queried on first sight and at greeting, with a
   cap (one recall per meeting) and an order (quest > recall > generic).
5. **Player verbs**: `Tell` (the player conveys a deed they hold; confidence from a check; creates `Known{heard_from: player}`) and
   `Silence` (a check ends with one holder retracting one fact). These are ai-memory commands plus dialogue options (direction 1).
6. **Player read-out**: a journal view of what each place thinks (band) and the rumours the player has heard about themselves.
   Without it the system is invisible, which KCD's per-town reputation avoids by showing standing [6].
7. **Deeds from quests**: Morrowind quest stages as fact kinds (a stage can write a "deed" fact once).

### Decisions
- Recall lines are **data**, not code; written per kind with band variants; the framework ships concepts and a validator ("every
  fact kind with `shareable` has a recall rule or is listed as silent").
- "I saw" iff `hops == 0`; otherwise "they say" with `teller` when known. This is the one mechanical rule that keeps lines honest
  (ToTT [9] problem statement).
- The player may only tell facts they actually hold (no planting lies; ai-memory open question 6 answered 2026-11-26).

## 5. Proposed rows (roadmap table format)

Numbering continues DQ-39. SPEC rows first in each group. Stages: checks (4b, after DQ-24b/35b), exchanges and walking (5b, after
DQ-25a/31a), recall (7, after the AI lane's AI13/AI43/AI44). All `sf_*` rows are game-agnostic; `mw_*` rows are adapters.

### Stage 4b: dialogue as gameplay

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-40 | SPEC in dialogue-rules.md "Checks and gated options": `Test::CmpFact`, `OptionState`, `Check`/`CheckRules`, retry policy in memory, `check.*` outcome concepts, passive interjections, `player.look.*`; industry comparison from [1]-[5]; append DQ-41..43 rows to the loop plan | docs | DQ-22 | **done** when the section, the "Tests" cases and rows with exact tests exist; DQ-40-REV reviews them against `sf_rpg` as built |
| DQ-41a | `Test::CmpFact`; option gating: `DialogueSession::options()` returns `OptionState` per choice (`Open`, `Locked{reqs: [{fact, need, have}]}`, `Hidden`); `Choice` and `SceneOption` gain `lock: Show\|Hide` | `sf_rpg` | DQ-23a, DQ-35a | exact: `player.stat.persuasion >= 40`, stat 35 -> `Locked{need 40, have 35}`, stat 40 -> `Open`; `lock: Hide` -> `Hidden`; `CmpFact(>, memory.player.c1.failed_at)` with stat 36 vs 35 -> `Open`; `Missing` per `on_missing` |
| DQ-41b | `CheckRules` trait (adapter: modifier, difficulty, formula) + `Check { stat, dc, mode: Roll\|Score, retry }`; `odds()`; seeded roll (`hash(first-attempt tick, speaker, option)`), result and retry lock stored in `DialogueMemory` | `sf_rpg` | DQ-41a, DQ-23b | exact: same inputs, same roll; attempt, save, load, retry -> same result and `Locked`; `OnStatGain` reopens at stat+1 only; `Never` never; odds table for d20+mod vs dc exact for 5 mods; no RNG state outside the seed |
| DQ-41c | Outcomes: queries `check.<id>.pass` / `.fail` (with `event.margin`), `DialogueOutput::Effect` for `AddFact`, `StatOp`, disposition, `RuleFired` writes; passive interjections as `Concept::Named("passive.<scene>")` queried after each NPC line (`Ranked`, `max 2`) | `sf_rpg` | DQ-41b, DQ-25a | exact: fail queries `check.x.fail` once and emits exactly one `AddFact` effect; passive rule fires only at stat >= threshold, cooldown honoured, speaker = the skill cast member |
| DQ-42 | UI: option row shows have/need or odds band + number, locked greyed with reason, failed-check line, interjection line; Classic window shows the same text in its list; Cinematic panel | `sf_rpg_ui`, `sf_ui_screens` | DQ-41c, DQ-29a | unit view-model: row text per state; owner **DJ-11** (an arena scene with one gate, one roll, one passive) |
| DQ-43a | Morrowind: `CheckRules` = the host's persuasion formula (Admire/Intimidate/Taunt/Bribe), Modern shows its odds, Classic unchanged | `mw_rpg`, `mw_rpg_bevy` | DQ-41b, DQ-24b | real-install exact: shown odds come from the same function that resolves a try (call both); DQ-24a equivalence and DQ-3 unchanged |
| DQ-43b | `player.look.*` facts: visible attire value (data on items, outer layer per body zone), `bloody`, `groomed`; used by gates | `sf_rpg`, `mw_rpg_bevy` | DQ-41a, equipment as built | exact: a coat over rags uses the coat; unequip changes the fact the same tick |

Changes to existing rows: **DQ-35a** (`SceneOption` gets `lock`); **DQ-23a** (`CmpFact` is DQ-41a, kept out of 23a to avoid reopening it);
**DQ-39** replies may carry a check (`reply` rule with `Check`) and an optional in-line window ("interject" during a line, no text hint,
Mass Effect [8]) reusing `Deadline`; **DQ-24b** emits `options()`.

### Stage 5b: living conversations

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-44 | SPEC in dialogue-rules.md "Exchanges" and dialogue-presentation.md "Walking": `ChatCue`, `Exchange`, audibility, overhear effects, truthful gossip lines, `SceneMode::Walking`, `Pause` vs `Interrupt`, escort pace contract; industry comparison [9][12][14][15][16] | docs | DQ-26, DQ-25a | **done** when sections, tests and rows exist; DQ-44-REV |
| DQ-45a | `sf_rpg::exchange`: `ChatCue{a,b,concept,context}`, `ExchangeRunner` (chain via `then`, gaps, per-line bark gates, `exchanges.max_concurrent`, tick budget, cancel on `can_speak`/`Interrupt`/partner gone) | `sf_rpg` | DQ-25a, DQ-31a | exact: 4-line chain order and gaps; busy speaker delays the next line, never overlaps; partner despawned cancels; 10 cues -> at most `max_concurrent` run and queries stay under budget |
| DQ-45b | Overhearing: range + LOS falloff per line, partial hearing, `event.overheard`, `memory.player.heard.<id>` once per player, optional `Learned(topic)`/lead from an exchange | `sf_rpg`, `sf_rpg_ui` | DQ-45a | exact: player at 8 m hears all lines, at 30 m none, at the edge only the nearer speaker's; hearing twice writes once; two players hear independently |
| AI42b (ai.md) | Chatter slots and gossip swaps emit `ChatCue`; the line is built from the swap record (`event.fact`, `event.teller`, `event.hops`) | `sf_ai` | AI42, AI43, DQ-45a | exact: swap result identical with and without an audible player (tier-invariance); every emitted line names a fact the speaker holds |
| DQ-46a | Walking session: `SceneMode::Walking{range_m, pause_m}`, `Pause`/resume on the session, resume record shared with DQ-31a, lines paced to walk time | `sf_rpg` | DQ-31a, DQ-35b | exact: leaving range pauses without losing history; returning resumes at the next unplayed line; combat `Interrupt` ends and queries `talk.interrupted`; save mid-pause round-trips |
| DQ-46b | `Walking` presenter (HUD subtitles, reply panel via DQ-39 widgets, gameplay camera untouched) + escort contract: speaker holds `Follow`/`Escort` pace while a walking session is open; mounted leader uses the same mode when travel's mount exists | `sf_rpg_ui`, `sf_ui_screens`, `sf_ai` | DQ-46a, DQ-29b, AI38 (followers) | view-model unit; headless sim: a speaker stays within `walk.pace_range_m` of a player moving at run speed over 60 s; owner **DJ-12** |
| DQ-47 | Morrowind showcase pack (owner question 4): ~12 text-only exchanges per showcase town written to the facts (weather, hour, quest stage, a known deed), one walking scene; flagged "Scrib content" | `bevyrrowind` data, `mw_rpg_bevy` | DQ-45b, DQ-46b, AI42b | reachability test over the real content: every exchange has a context that selects it (CONTRIBUTING "check is proven reachable"); owner **DJ-13** |

Changes: **DQ-25a** unchanged (barks stay single-speaker); **DQ-31a** the resume record also serves `Pause`; **AI42** splits into AI42
(companion remarks) and AI42b; the roadmap sentence "walk-and-talk scenes: queued after Stage 6, seam only" becomes DQ-46a/b.

### Stage 7: NPCs remember the player

| ID | Deliverable | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-48 | SPEC in dialogue-rules.md "Recall" + ai-memory.md pointer: `knows.*` detail keys, per-fact once, template args, recall concepts and order, band variants, `Tell`/`Silence` effects, journal read-out, validator; industry comparison [6][9][10][11][12] | docs | DQ-22, AI0e | **done** when sections, tests and rows exist; DQ-48-REV |
| DQ-49a | Facts `speaker.knows.<kind>.{conf,hops,age_days,value,teller,place}` and `event.fact` resolved from `sf_ai` memory (impl of `FactResolver`) | `sf_ai` | AI13, DQ-23a | exact: witnessed -> hops 0, conf 255; second-hand -> hops 2 and teller set; retracted or decayed below `ai.memory.forget_below` -> `Missing` |
| DQ-49b | Per-fact once key (`once` scope may include `event.fact`) and fact-driven line macros (`{place}`, `{when}`, `{teller}`); `render` choice "I saw"/"they say" by `hops` | `sf_rpg` | DQ-23b, DQ-49a | exact: a speaker with 3 facts mentions each at most once over 5 greetings; text differs for hops 0 vs 2; unknown macro is a load error |
| DQ-50 | Recall flow: `bark.recall.<kind>` on first sight (cooldown per speaker) and greeting order quest > recall > generic, cap one recall per meeting; band variants by `player.rep.here` | `sf_rpg` | DQ-49b, DQ-25a | exact on a fixture town: Hated vs Admired pick different lines for the same fact; one recall per meeting; `speaker.knows` Missing -> generic greeting |
| DQ-51 | `Tell` and `Silence` as dialogue effects: `Tell` makes the listener hold a `Known{heard_from: player, hops+1}` at a confidence from a check; `Silence` retracts one fact at one holder after a check; true facts only | `sf_rpg`, `sf_ai` | DQ-41c, AI43 | exact: telling a held deed adds it to the listener and the next swap spreads it; telling an unheld fact is refused; silence drops exactly one holder's copy, others keep theirs |
| DQ-52 | Journal "What they say" page: per settlement band and the rumours the player has heard about themselves (from `memory.player.heard.*` and told-by facts), nothing unheard | `sf_rpg_ui`, `sf_ui_screens` | DQ-49a, AI44, DQ-45b | exact view-model: a place's band text; a rumour appears only after it was told or overheard; owner **DJ-14** |
| DQ-53 | Morrowind: quest stages as fact kinds (`deeds.ron`: quest, stage -> kind, value); fact kinds and Classic = fame (MA13); showcase recall lines | `mw_ai`, `mw_rpg` | DQ-50, MA13 | real-install exact: setting a mapped stage writes the deed once (reload does not duplicate); Classic keeps vanilla greeting selection (DQ-24a equivalence) |

Changes: **AI44**/**MA13** expose `ReputationView` read by `player.rep.*` (already named); **DQ-25b** adds `bark.recall` triggers to its
list; **DQ-38** unchanged (a provider may only paraphrase a recall line, never choose one).

Loop plan (`.ralph/fix_plan.md`): DQ-40..44 and DQ-48 are SPEC + REV items for the same loop after DQ-39-REV; builds follow the table
order. The loop's PLAN item is the place to append them, as it already allows "SPEC rows appended".

## 6. Definition check of the existing roadmap

- **DJ-8 collides:** DQ-29b and DQ-39 (and the loop plan's "CHECK DJ-8") all claim it. Give DQ-29b DJ-9 and renumber the rest, or give
  quick replies a new ID. Also DQ-30b/DJ-9, DQ-32b/DJ-10 already use DJ-9/DJ-10: renumber all in one pass.
- **DQ-14 verify** says "owner DJ-4", the loop plan says the gate is AU-3/AI-13: pick one.
- **Vague verify cells:** DQ-5b4 ("exact per case"), DQ-5f2 ("exact"), DQ-5f3, DQ-6/7/8 ("headless exact"/"per function": name the
  cases), DQ-3d ("DQ-3 total rises": give the number it must reach or say measurement only), DQ-11 ("0 runtime errors (or listed)"),
  DQ-27 ("same requests"), DQ-31a/b ("Exact": list the cases), DQ-32b ("log counts and seconds" is a log, not a test).
- **Spec rows with no test list:** DQ-39 has no row-level tests until the loop's DQ-39-S writes them; DQ-39 depends on AI49/AI50
  (ai.md has them, undone): the lane cannot start it before the AI loop, which the loop plan does not say.
- **Contradiction with the new direction:** section 1 describes conversations only as staged topic scenes (no checks, no exchanges, no
  recall); section 4 "Ink importer, radiant quest templates and walk-and-talk ... seam only" (walk-and-talk now built, DQ-46); section 6
  "Gossip ... AI-owned; it writes reputation facts this lane's rules read" is too thin: the lane also owns `knows.*` detail keys,
  per-fact once, `Tell`/`Silence` (DQ-49..51); decision 4 says selection tests a fact against constants only (needs `CmpFact`).
- **Decision 9 (co-op)** needs one line: `memory.player.heard.*` and check locks are per player; exchanges are host-run, lines
  replicated to players in range.
- **Missing dependency:** DQ-35a/b (scenes) must wait for the option lock (DQ-41a) or carry a stub field; ordering note in Stage 6.
- **Stale status text:** section 2 "Not started: rule-based selection, barks" is correct for code, but the roadmap's 2.4 mark and
  the loop plan disagree on whether DQ-14 sits in Stage 2 or 4; keep one.

## 7. Owner questions (player terms; at most four)

1. After you fail a persuasion or intimidation attempt, can you try again? **Recommend:** yes, but only once you have improved the skill
   (or the situation changed: another town, a different reputation), never by reloading the save; a few story-critical moments are
   one-shot and marked as such.
2. May you spread your own fame: boast to townsfolk about deeds you really did (or pay a bard) so word reaches the next town, as well as
   silence a rumour? **Recommend:** yes, true deeds only, no invented rumours (silencing was already answered yes on 2026-11-26).
3. When a companion or guide talks while you walk or ride, and you fall behind, does the talk wait and continue where it stopped?
   **Recommend:** yes; a fight or a crime ends it with a remark and it can be resumed later (as already answered for conversations).
4. May we write a small set of new text-only lines for the Morrowind showcase (street chatter between townsfolk and "I heard you...",
   no voices, clearly Scrib content, optional and off in Classic) because vanilla has none? **Recommend:** yes, a dozen exchanges per
   showcase town, no more.

## 8. Not sourced, dropped

RDR2: pair conversations at scenario points and the internals of greet/antagonise (search results gave only honor and schedules; two
article fetches returned no body). KCD2 NPC-to-NPC overheard chat (search found none). Cyberpunk holocalls during driving (search found
none). Witcher 3 riding or walking conversations (search found nothing usable). Nemesis memory structure (only the GDC blurb). Ruskin's
slides were too large to fetch this run; their content is taken from the developer commentary and a talk summary [16] and from the
repo note `docs/research/gameplay-2026-11-25/dialogue-quests.md` section 2 (read earlier, cites the slides).

## 9. Sources

[1] BG3 wiki, Skill check, https://bg3.wiki/wiki/Skill_check (fetched); and search excerpt of PC Gamer, "I love that Baldur's Gate 3
makes you roll a die for big decisions", https://pcgamer.com/i-love-that-baldurs-gate-3-makes-you-roll-a-die-for-big-decisions
[2] Gamepressure, "Disco Elysium: Can skill checks be repeated?", https://www.gamepressure.com/disco-elysium/can-skill-checks-be-repeated/zee405
(search excerpt; Steam developer FAQ cited by it, not opened)
[3] Outsider Gaming, Cyberpunk 2077 dialogue icons guide, https://outsidergaming.com/cyberpunk-2077-dialogue-icons-guide-everything-you-need-to-know/ (fetched)
[4] Fallout wiki, New Vegas skills, https://fallout.fandom.com/wiki/Fallout:_New_Vegas_skills and reputations,
https://fallout-archive.fandom.com/wiki/Fallout:_New_Vegas_reputations (search excerpts); Nexus mod page on reputation dialogue fixes,
https://www.nexusmods.com/newvegas/mods/98934 (excerpt)
[5] KCD wiki, Speech and Persuasion, https://kingdomcomedeliverance.wiki.gg/wiki/Speech_and_Persuasion (fetched)
[6] KCD wiki, Reputation, https://kingdomcomedeliverance.wiki.gg/wiki/Reputation (fetched)
[8] TechRadar, Mass Effect's dialogue system, https://www.techradar.com/news/mass-effects-dialogue-system-started-with-real-promise-and-went-downhill-from-there (search excerpt)
[9] Ryan, Summerville, Mateas, Wardrip-Fruin, "Toward Characters Who Observe, Tell, Misremember, and Lie", AIIDE 2015 workshop,
https://cdn.aaai.org/ojs/12825/12825-52-16341-1-2-20201228.pdf (read as text)
[10] Kreminski, "Toward Better Gossip Simulation in Emergent Narrative Systems", CoG 2023, https://mkremins.github.io/publications/Gossamer_CoG2023.pdf (read as text)
[11] Dwarf Fortress wiki, Rumor, https://dwarffortresswiki.org/index.php/Rumor (search excerpt; direct fetch returned 429)
[12] Game Developer, "How Watch Dogs: Legion's Play-as-Anyone simulation works", https://www.gamedeveloper.com/design/how-watch-dogs-legion-s-play-as-anyone-simulation-works (fetched)
[13] Caves of Qud wiki, Secret (Gossip redirect), https://wiki.cavesofqud.com/wiki/Gossip (fetched); Faction, https://wiki.cavesofqud.com/wiki/Faction (search excerpt)
[14] BG3 wiki, Banter, https://bg3.wiki/wiki/Banter (fetched)
[15] OpenCritic, "Dragon Age: The Veilguard fixes Inquisition's problem with party banter", https://opencritic.com/news/5572/dragon-age-the-veilguard-fixes-inquisitions-problem-with-party-banter
(search excerpt)
[16] Game Developer, "Speak to Me!", https://www.gamedeveloper.com/game-platforms/speak-to-me- ; L4D developer commentary,
https://left4dead.fandom.com/wiki/Developer_Commentary_(Left_4_Dead) (search excerpts); Ruskin GDC 2012 slides,
https://cdn.fastly.steamstatic.com/apps/valve/2012/GDC2012_Ruskin_Elan_DynamicDialog.pdf (too large to fetch)
[17] UESP, Online: Ambient Dialogue, https://content2.uesp.net/wiki/Online:Ambient_Dialogue (search excerpt; direct fetch 403)
[18] UESP, Skyrim: Generic Dialogue, https://en.uesp.net/wiki/Skyrim:Generic_Dialogue (search excerpt)
[19] 80.lv, "GDC: Helping Players Hate (or Love) Their Nemesis", https://80.lv/articles/gdc-helping-players-hate-or-love-their-nemesis (fetched: blurb only)
Repo: `superfargoth/docs/specs/{dialogue-rules,dialogue-presentation,dialogue-authoring,ai-memory,followers}.md`, `docs/roadmaps/{dialogue-quests,ai}.md`,
`D:/Gamedev/scrib-wt/dialogue/.ralph/fix_plan.md`, `docs/research/gameplay-2026-11-25/{dialogue-quests,gta6}.md`.
