# RPG core: items, equipment, quests, journal, dialogue (`sf_rpg`)

Status: **spec + core implemented** (rpg-core slice 1, 2026-10-21: modules `ids`, `item`, `equip`,
`quest`, `link`, `dialogue`, `state`; 19 unit tests incl. postcard round trips; stack split/merge
commands 2026-10-22 for the inventory screen, ui.md U5, 21 tests).
**Challenges ARCHITECTURE §5.3** ("dialogue graph"): dialogue is a rule database (facts, criteria, most specific
wins; [dialogue-rules.md](dialogue-rules.md), DQ-22) plus authored scenes later (DQ-34), with a session state
machine, not one graph (Research below). Adapter: Bevyrrowind
`docs/specs/rpg-adapter.md` (`mw_rpg`). Roadmap: Phase 2.4.

<!-- agent-summary -->
> **Agent summary (2026-10-26).** Status: spec plus core built (`sf_rpg` modules `ids`, `item`, `equip`, `quest`, `link`, `dialogue`, `state`; stack split/merge). ROADMAP 2.4 [~] (next: HUD). Visual checks: DJ-1 confirmed with follow-up, IV-1 partial. Designed, not built: see "Open questions" (journal snapshot vs re-render).
> Crates / key types: `sf_rpg` (Bevy-free), `sf_ids` (`PlayerId`), adapter `mw_rpg` (bevyrrowind `docs/specs/rpg-adapter.md`). Decisions that matter: dialogue lines are picked by a rule database (dialogue-rules.md: highest priority, then most specific, then least recent, then seeded; Morrowind INFO order compiles to priority so classic picks are unchanged), not a graph ("Dialogue", "Research"); state changes only via `RpgCommand` returning `RpgEvent`s ("Commands and events"); no clock or RNG inside `sf_rpg`, no `Entity` ("Co-op").
> Read next: "Data model" for types; "Dialogue" for the session machine; "Adapter hooks" for content packs.
<!-- /agent-summary -->

## Goal

The generic, Bevy-free data and state machines a content pack needs to run a quest from
dialogue: item stacks and inventories, equipment, a quest store, a journal, known topics and a
dialogue session. **No rules and no content format**: formulas (disposition, persuasion,
prices, weight), filter semantics, text macros and scripting live in the adapter (ARCHITECTURE
§5.3: `sf_rpg` primitives, the content pack's rules plugin). Everything is plain serde data so the
same values are saved (`sf_save`, M7) and replicated (net.md).

Out of scope here: stats/skills/magic/factions (M7, separate spec), barter, containers' UI
(ui.md; the dialogue window's view-model is `sf_rpg_ui`, ui.md "Dialogue window view-model"; the journal screen's is `journal-ui.md`), the Bevy plugin (`sf_rpg_bevy`, when the UI slice needs it), the script runtime.

## Research (2026-10-21)

**Industry models.**
- *Condition-filtered response databases* (Morrowind DIAL/INFO, Oblivion/Skyrim topic info
  conditions; Valve's response rules, Ruskin GDC 2012 "AI-driven Dynamic Dialog through Fuzzy
  Pattern Matching"). Dialogue is a table: per topic an ordered list of responses, each with
  conditions on speaker, player and world; the engine picks one. Bethesda picks the **first**
  response whose conditions all pass (authored order is priority); Valve picks the
  **most specific** (most criteria matched). Both are one rule database ranked by priority then
  specificity (dialogue-rules.md, DQ-22, 2026-11-26): Bethesda's order becomes priority, Valve's
  count becomes specificity, and one engine also serves barks, reactive lines and quick replies.
  ARCHITECTURE §5.3 challenged again: rules for selection plus authored scenes (Yarn-like, DQ-34)
  for linear writing, not one graph.
- *Authored graphs* (Yarn Spinner, Ink, Dialogue System for Unity, articy). Conversations are
  node graphs with jumps and inline commands. Good for linear writing; they don't model "any NPC,
  any time, ask about any known topic" without a database layer on top.
- *Keyword hyperlinks* (Morrowind, Ultima VII, Wizardry 8): topic names found in response text
  become clickable and are learned. Standard implementation: a multi-pattern matcher over the
  topic names, case-insensitive, **leftmost-longest**, with word-boundary checks.
- *Quests*: Bethesda's quest = id + current stage index (integer) + finished flag; stages carry
  journal text; the journal is a dated, append-only log grouped by quest. Unreal/Unity quest
  plugins use the same id → stage/objective model.
- *Inventories*: stacks keyed by item definition plus per-instance data (condition, charge,
  enchantment, soul, owner); two stacks merge only when the instance data is equal (Skyrim
  "extra data", OpenMW's `ContainerStore::stacks`). Equipment is a slot map whose slot set and
  occupancy rules (two-handed blocks shield) are game data.

**Co-op (net.md "Quest model").** Quests, journal and known topics are *world* state (host, shared);
inventory and equipment are *character* state (per player). Results go to the context player.
One conversation per NPC (a claim).

## Reuse (Bevy → crates → own)

1. **Bevy** has no RPG, inventory, quest or dialogue features (0.20).
2. **Crates.**
   - `bevy_yarnspinner` (Yarn Spinner, MIT/Apache): authored node graphs; documented for Bevy
     0.13-era releases, no 0.20 release found. Wrong model: our content is ~37k filtered
     responses (Morrowind + expansions), not graphs, and the plugin couples state to Bevy.
   - `bevy_talks` 0.6: graph-of-entities dialogue, "API young and will change", Bevy-coupled.
     Same mismatch.
   - Ink (`bladeink`): story graph runtime; same mismatch, and saves its own state format.
   - Inventory/quest crates on crates.io are small, Bevy-coupled or abandoned; none has per-instance
     stack identity or data-driven slots.
   - **Used:** `aho-corasick` 1.1 (MIT/Unlicense; already in the lock through `regex`) for topic
     linking; `serde`, `smallvec`, `thiserror`, `sf_records::RecordId`.
3. **Own:** the data model and session state machine (~1k lines), Bevy-free so it compiles
   in seconds and is unit-testable without an app.

Projects: OpenMW implements this for Morrowind (GPL: behaviour reference for the adapter only,
never read for this crate). Mudcrab (Skyrim on Bevy) has no dialogue system yet.

## Data model

All ids are `RecordId` (case-folded strings) unless noted. All types derive
`Clone, Debug, PartialEq, Serialize, Deserialize`.

### Players and actors

- `PlayerId(u8)`, 0..`MAX_PLAYERS` (4): the wire/session id (net.md "Players"). `PlayerKey(u128)`:
  the persistent profile key used in saves.
- `ActorKey(u128)`: a stable actor id (the world's `PlacementId` or spawn id; `sf_rpg` does not
  depend on `sf_world`). Never a Bevy `Entity`.
- `Holder`: `Player(PlayerId)` or `Actor(ActorKey)`; who an inventory command targets.

### Items, stacks, inventories

- `ItemStack { id: StackId, item: RecordId, count: u32, attrs: Attrs }`. `StackId(u32)` is unique
  inside one inventory (monotonic) and survives saves; equipment refers to it.
- `Attrs`: a sorted small map `RecordId → AttrValue` (`Int(i64)`, `Float(f32)`, `Id(RecordId)`)
  for per-instance data the adapter defines (`condition`, `charge`, `soul`, `owner`...). Floats
  compare by bit pattern for stack identity, so identity is exact and serde-stable.
- **Stack identity**: two stacks merge iff `item` and `attrs` are equal and neither is held by a
  split-equipped slot (below). `Inventory::add` merges into the first identical stack, else
  appends (insertion order = display order; sorting is the UI's).
- `Inventory::remove(item, n)` takes from **plain stacks (no attrs) first**, then the rest in
  order, and fails without change if fewer than `n` exist (`RemoveError::NotEnough`). Scripted
  removal by id needs no instance choice; UI removal uses `take(StackId, n)`.
- `count(item)`, `stacks()`, `get(StackId)`, `split(StackId, n) -> StackId`. A count past
  `u32::MAX` is an `Overflow` error with no change, never a wrap.

### Loot lists

`sf_rpg/src/loot.rs`, record kind `sf.rpg.loot`: what a chest, a body or a trader holds, from text files. Built 2026-12-24;
the sample's chest and dead creatures are filled from it (`sf_sample/src/search.rs`), the adapter's not yet.

```ron
define(kind: "sf.rpg.loot", id: "cave-chest", value: (pick: All, entries: {
  "pearls": (item: "pearl", count: (2, 5)),
  "tool": (list: "tools"),
  "key": (item: "key", when: ["player.level >= 3", "quest.gate.stage >= 10"]),
})),
```

- **List:** `rolls: (1, 1)` (how often it is drawn from), `nothing: 0.0` (percent of the draws that give nothing), `pick: One | All |
  Highest` (one by weight, each, or one by weight among those of the highest `level`), `when: []`, `entries`.
- **Entry:** an `item` or a `list`, `count: (1, 1)` (of a list: how often it is drawn from), `weight: 1`, `level: 0` (from this level on),
  `when: []` (the condition language of dialogue and magic). Weight 0 is as if the entry were not there, whatever the pick, also for a ring.
- **A mod** touches one entry by its name: `merge: {"entries": {"drill": (item: "drill")}}`, `set: {"entries.rake.weight": 0}`,
  `remove: ["entries.saw"]`. Two mods that add an entry each do not collide.
- **Checked at load** (`LootTables::build`): an unknown item or list, a condition that does not read, and an entry that closes a ring of lists
  are left out and named; the rest of the list stays. So a draw cannot fail, and `MAX_ROLLS` ends one whose lists multiply each other;
  a list that can reach it is named too (`harmless`: a host warns and goes on). A ring costs the source that closed it its entry, and each report names the source that wrote the field.
- **Seed** (`loot::seed`): the host gives the numbers that tell this draw from every other (the game's own, the chest's id, how often it was
  filled). The same words give the same loot on every machine. Every list draws from its own stream, so a mod that changes one list does
  not move what its neighbours give. The host draws once, at the first opening, and saves what is left, never the seed's result again.
- **Reuse check** (crates.io, 2026-12-24, by their registry entries): `lootr` 0.7.0 (last release 2023), `rna` 0.1.2 (2020, a script language of
  its own), `praeda` 0.2.1 (generates items' properties), `liblootz` 0.1.1 (a month old). None says it reads our records, our conditions
  or mod patches, so this is our own code, on `rules::Condition`. The picks are those of the levelled lists that `mw_rpg/src/levelled.rs`
  ports from OpenMW (chance of none, all or only the highest level, once per piece = `rolls`), named for any game.
- **Next:** the adapter (`docs/briefs/lane-items/ROWS-5-6.md`, 2d).

### Meters

`sf_rpg/src/meter.rs` (the number), `sf_effects/src/item.rs` (what moves it): fuel, an edge, a charge, growth. Built 2026-12-24; the
sample's blade and lamp use it (`sf_sample/src/meters.rs`), the adapter's wear and charge not yet.

```ron
define(kind: "sf.effects.item", id: "lantern", value: (   // the id is the item's
  meters: { "fuel": (title: "Fuel", unit: "s", max: 300.0, warn_below: 60.0, gives: { "light": (0.0, 1.0) }) },
  changes: { "burns": (on: Every(1.0), meter: "fuel", by: -1.0) },
)),
```

- **Meter:** `max`, `starts` (not named: full), `warn_below`, `at_zero: Stay | TakeOff | UseUp`, `gives`: numbers of the host, from empty to
  full, even in between; several meters that give one number multiply. Care is a meter whose empty end gives 1.0, so use never makes
  an item worse than normal; growth is one that `starts: 0.0` and that blows fill.
- **Change:** `on` is a moment of the triggers (`sf_effects::When`, magic.md), `by` below 0 empties. The host says which moments it answers;
  another one, an unknown meter, two meters whose names differ only in capitals or a number that makes no sense is refused at load, with
  who wrote it.
- **Where a piece stands** is a `Float` attribute of its stack under the meter's name (an `Int` is read too), so saves and stacking know it. At
  its start it is not written, so unused pieces stay one stack; the first change takes one piece out of the stack. What a removed meter
  left on a piece stays there: a mod switched off for one evening loses nothing (decided by the agents, owner to confirm).
- `Every` keeps to the tick's number, the same on every machine. `warned` and `emptied` are said once, at the crossing.
- **Next:** effects while worn, what an item casts at a moment for a price, a use that refills (`docs/briefs/lane-items/ROWS-5-6.md`, row 5).

### Equipment

- Slot set is data: `SlotTable` (ordered slot names from the adapter, ≤ 64). `SlotId(u8)` indexes it.
- `EquipRules` (adapter trait): `placement(&ItemStack) -> Option<EquipPlacement>`, where
  `EquipPlacement { slots: SmallVec<[SlotId; 2]>, whole_stack: bool }`: every slot the item
  occupies (a two-handed weapon names weapon + shield) and whether the whole stack equips
  (ammunition, thrown weapons) or one piece is split off (rings, armour).
- `Loadout { inventory, equipped: BTreeMap<SlotId, StackId> }` owns both, so removal and
  equipment can't disagree:
  - `equip(StackId, &rules) -> Result<EquipChange>`: clears every occupied slot (displaced
    stacks are unequipped and merged back where identical), splits one piece off unless
    `whole_stack`, records the stack in each slot. `EquipChange` lists equipped/displaced stacks
    so the adapter can fire its equip events (`OnPCEquip`).
  - `unequip(SlotId)`; `remove`/`take` unequip what they empty. Split-equipped stacks never take
    merges; whole-stack-equipped stacks do (picking up arrows tops up the quiver).
- Requirements (skills, race, beast feet) are rules, checked by the adapter before `equip`.
- `split(StackId, n)` / `merge(from, into)` (UI stack commands, ui.md U5): split-equipped stacks never
  split or merge (`Equipped`); merging a whole-stack-equipped stack moves its slots to `into` (a quiver
  merged into loose arrows stays equipped); two equipped stacks never merge; `can_merge` and
  `merge_targets` let the UI grey out what the host would refuse. `into` keeps its id and position.

### Quests

Full model in [quests.md](quests.md) (DQ-16): status, objectives, aliases, quest facts, `QuestChanged`, the
tracked quest and markers. Here only the stage store it extends:

- `QuestLog: BTreeMap<RecordId, QuestState>`; as built `QuestState { stage: i32, finished: bool }`
  (`quest.rs:11`), DQ-17 `{ stage, status: QuestStatus, objectives, aliases, updated }`. An absent quest is
  stage 0, not started.
- `set_stage(quest, stage, flags)`: stages may go up or down (Bethesda scripts set lower stages; the journal
  never forgets). As built `StageFlags { finish, restart }`; DQ-17 `StageFlags { status: Option<QuestStatus> }`
  (finish = `Done`, restart = `Active`, fail = `Failed`); a closed quest stays closed unless the flags reopen it.

### Journal

- `Journal { entries: Vec<JournalEntry>, next_seq }`, append-only.
  `JournalEntry { seq, quest: Option<RecordId>, stage: Option<i32>, source: Option<RecordId>,
  text: String, time: GameTime }`. `source` is the adapter's entry id (an INFO key) so the UI can
  re-read localised text; `text` is the snapshot with macros expanded at write time (the fallback
  when a mod removed the source).
- `GameTime { day: u32, minute: u16 }`: days since the game start and minute of day. The calendar
  (month names, year) is the adapter's.
- Queries: `entries()`, `for_quest(id)`, `quests()` (quests with entries, in first-entry order).
- **Known topics**: `Topics: BTreeMap<RecordId, KnownTopic { learned: u32, heard:
  Vec<HeardLine> }>`; `learned` is the journal sequence clock at learning (stable ordering);
  `heard` holds the responses shown under this topic (`source`, `text`, `speaker` name), the
  journal's "topics" tab.

### World and character state

- `WorldRpg { quests: QuestLog, journal: Journal, topics: Topics }`: shared, host-owned. Quest status,
  objectives and filled aliases live in `quests` (quests.md "Data model"), so every player and every reader
  (dialogue rules, AI, UI) sees one state; saved as `sf/rpg` (v2 with DQ-17, quests.md "Co-op and saves").
- `QuestDb` (quest definitions, `sf.quest` records): built at load like `DialogueDb`, never saved.
- `CharacterRpg { loadout: Loadout }`: one per player character (and per NPC that carries items).
  Stats arrive in M7.
- `PlayerQuests { tracked }`: per player, presentation only (the tracked quest), saved in that player's
  `CharacterSave`, never a fact (quests.md "Tracked quest").

## Commands and events (net rules 2, 5, 8)

State changes go through `RpgCommand`, applied by the host on its tick; each application
returns `RpgEvent`s (data) for UI, replication and scripts.

| Command | Effect | Events |
|---|---|---|
| `SetStage { quest, stage, flags, entry: Option<EntryDraft> }` | quest stage + optional journal entry | `StageChanged` (DQ-17: `QuestChanged`), `JournalAdded` |
| `SetQuestStatus`, `SetObjective`, `FillAlias` (DQ-17) | quest status, objectives, aliases | `QuestChanged { quest, delta }` (quests.md "Commands and events") |
| `AddTopic(id)` | learn a topic (idempotent) | `TopicLearned` (first time only) |
| `HearLine { topic, line }` | append a heard response (learns the topic) | `TopicLearned` (first time only) |
| `AddItem { holder, item, count, attrs }` / `RemoveItem { holder, item, count }` | inventory change | `ItemsChanged { holder, item, delta }` |
| `SplitStack { holder, stack, count }` | split pieces off into a new stack after it | `StackSplit { holder, source, new }` |
| `MergeStacks { holder, from, into }` | move every piece of `from` into identical `into` | `StacksMerged { holder, from, into }` |

`WorldRpg::apply` handles world commands; item commands are applied to the target
`CharacterRpg` by the caller, which resolves `Holder` (the Bevy layer owns the holder map).
Script results (MWScript, Lua) and UI requests produce commands; nothing mutates state
directly. Events carry the stable ids (`Holder`, quest, topic), never entities.

## Dialogue

### Database

`DialogueDb` (built by the adapter at load, not saved):
- `topics: IndexMap<RecordId, TopicEntry { kind: TopicKind, name: String }>` (names, kinds, links) and
  `rules: RuleDb` (dialogue-rules.md "Rules"): each topic is `Concept::Topic(id)`, all greetings one
  `Concept::Greeting`, barks `Concept::Named`. As built until DQ-24b: `TopicEntry.responses: Vec<RecordId>` in
  priority order and `greetings: Vec<RecordId>` (`dialogue.rs:29`, `:38`).
- `TopicKind`: `Conversation` (listed and linkable), `Greeting`, `Service` (persuasion and
  service replies: admire, bribe, refusal), `Bark` (voice, outside the session).

### Adapter hook

Session-facing contract (DQ-24b; selection itself is dialogue-rules.md "Selection"):

```text
trait DialogueRules: Facts {                       // Facts: dialogue-rules.md "Facts"
    fn render(&self, ctx: &ConversationCtx, line: &LineRef) -> String;
    /// A line when nothing under `topic` passed; `near_miss` = a rule failed only on soft
    /// criteria (Morrowind: disposition -> Info Refusal). Such a topic still counts in
    /// `available_topics`. Not for greetings.
    fn fallback(&self, ctx: &ConversationCtx, topic: &RecordId, near_miss: bool) -> Option<LineRef>;
    fn voice(&self, line: &LineRef) -> Option<RecordId> { None }   // a voice cue (barks, DQ-25)
}
```

`ConversationCtx { player: PlayerId, speaker: ActorKey, speaker_base: RecordId, choice:
Option<i32> }` becomes the query's `QueryCtx` plus `event.choice` and `event.topic`. The adapter's facts
read world and character state (quests, inventories, globals, its own NPC state); `sf_rpg` ranks. `render`
expands text macros. Selection: `ask(topic)` = `Best` on `Concept::Topic(topic)`; `open` = `Best` on
`Concept::Greeting`; `available_topics` = `Exists` per known topic (or a near miss with a fallback). Session
steps take `SelectEnv { tick, memory: &DialogueMemory }` and emit `DialogueOutput::Fired(rule)` when the
pick needs `RpgCommand::RuleFired` (once, cooldown, writes, tie group). As built until DQ-24b: `accepts(ctx,
topic, response) -> bool` and the first accepted response in list order (`dialogue.rs:88-97`, `:112`);
afterwards the Morrowind `accepts` survives only as DQ-24's test oracle.

### Session state machine

`DialogueSession` (serde; one per conversation): `Greeting → Talking ⇄ Choosing → Ended`, with a
`Goodbye` sub-state (only "goodbye" allowed).

- `open(db, rules, ctx)` selects a greeting; `ask(topic)` selects a response under a topic;
  `choose(value)` stores the choice in the context and re-asks the **current topic** (the
  Bethesda convention: the choice is a filter input), then clears it; `goodbye()` ends.
- Each step returns `Vec<DialogueOutput>`: `Line { topic, response, text }` (show, append to
  history, `HearLine`), `RunResult { topic, response }` (the host runs the response's result
  script as the speaker, context player = `ctx.player`), `Learned(topic)` (topic names linked in
  the text: emit `AddTopic`), `NoResponse { topic }`.
- Result scripts call back: `offer_choices(Vec<Choice { label, value }>)` → `Choosing`;
  `force_goodbye()` → `Goodbye`. Asking a topic while `Choosing` or `Goodbye` is an error.
- `available_topics(db, rules, known)`: known `Conversation` topics with at least one accepted
  response for this speaker, in name order (the topic list).
- `history`: the shown lines (scrollback), kept for the UI and for net replication of the
  conversation to its player only.

**Co-op:** `Conversations` is the host's claim table: `claim(speaker, player)` fails with `Busy`
if another player talks to that NPC (net.md "Concurrency"); `release` on goodbye/disconnect.
Sessions run on the host; the client sends `ask/choose/goodbye` requests and receives outputs.

### Topic links

`TopicLinker::new(names, LinkRules { word_start: bool, word_end: bool })` builds an Aho-Corasick
automaton over topic display names, ASCII case-insensitive. `link(text) -> Vec<TopicSpan {
range, topic }>`: all matches, filtered by the boundary rules (a boundary = text edge or a
non-alphanumeric char), then **leftmost-longest without overlap**. Built once per database
(learned/unknown filtering is the caller's: the session links against all `Conversation` topics,
learns what it finds and the UI styles spans). Non-ASCII case folding is not applied (content
topics are ASCII; revisit for localised packs).

### Presentation

How a session is shown (`DialoguePresenter`: Classic window, Cinematic shots + subtitles + choice panel, Barks),
the shot solver, pacing, gaze and talk, `Interrupt { reason }` with resume, timed choices (`Deadline` on `Choosing`)
and the viseme bake: [dialogue-presentation.md](dialogue-presentation.md) (DQ-26). The session stays presentation-free.

### Authoring

New content writes Yarn Spinner 3 subset files, imported by our own parser (`sf_dialogue_yarn`) into a serde
`DialogueScene` that a `SceneCursor` in this session steps; node and line groups select through the rule DB. Stable
`LineId`s key per-locale CSV string tables (lock hash, voice), overridden per mod; the `LineProvider` seam is off:
[dialogue-authoring.md](dialogue-authoring.md) (DQ-34). Morrowind's DIAL/INFO keeps its own path.

## Adapter hooks (summary)

| Hook | Supplies |
|---|---|
| `DialogueDb` builder | topics, kinds, names, ordered responses, greeting order |
| `DialogueRules` + `Facts` | fact values for rule criteria, text macros (`render`), refusal fallback, voice cue |
| rule compiler | the pack's filter format as `Rule`s (Morrowind INFO, rpg-adapter "Rule compilation") |
| `EquipRules` + `SlotTable` | slot set, item placement, whole-stack rule |
| `LinkRules` | word-boundary policy for topic links |
| attribute keys | what per-instance data exists (`Attrs` keys) |
| result scripts | turn `RunResult` into `RpgCommand`s and session callbacks |

## Co-op (net-ready rules)

1, 4: no clock or RNG inside `sf_rpg`; `GameTime` comes from the caller. 2, 5: commands and
host-applied requests only. 3: plain serde data, no presentation. 6: `PlayerId` in every context;
no singleton player. 7: `ActorKey`, `StackId`, `RecordId`, never `Entity`. 8: `RpgEvent` is data.
`PlayerId` lives in the serde-only `sf_ids` crate (2026-10-21); `sf_rpg` and `sf_action` re-export
it, and `sf_net` (N2) will re-export it rather than own it. Quests (quests.md "Co-op and saves"): progress, objectives and aliases are shared world
state; the tracked quest and `JournalSeen` are per player and never feed gameplay. Conversations: the claimant
drives, nearby players receive its lines as listeners (dialogue-presentation.md "Co-op, saves, accessibility").

## Tests

Unit tests per module: stack merge identity (attrs, float bits), remove order and failure
atomicity, split, equip/displace/whole-stack/merge-back, quest flags, journal ordering and
queries, topic learning idempotence, linker (longest match, boundaries, overlap, case), session
greeting order/selection/choice re-ask/goodbye/claim (rule selection tests: dialogue-rules.md "Tests"), postcard round-trips of every saved type.

## Open questions

1. (Resolved 2026-10-21: `PlayerId` lives in `sf_ids`.)
2. (Resolved 2026-11-26, DQ-34: entries re-render from `source` when it names a line ID in the active string tables;
   the snapshot stays the fallback (unknown ID, removed mod, slotted line). dialogue-authoring.md "Journal re-render".)
