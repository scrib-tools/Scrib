# Recall: NPCs talk about what they know of the player (DQ-48)

Status: **spec (DQ-48, 2026-12-01; reviewed DQ-48-REV 2026-12-01 against code)**, nothing built. Split out of [dialogue-rules.md](dialogue-rules.md) for size (its
"Recall (DQ-48)" section points here). Lane roadmap `docs/roadmaps/dialogue-quests.md` Stage 7 (DQ-48..DQ-53); owner answer 7
(2026-11-30): the player may boast about true deeds; no invented rumours; silencing stays. Research
`docs/research/gameplay-2026-11-30/dialogue-beyond.md` §4 (sources [n] below are that doc's §9 list, read in its run).
Related: [ai-memory.md](ai-memory.md) (facts, `Known`, gossip, bands; its "Dialogue recall" section points here),
[dialogue-checks.md](dialogue-checks.md) (options, checks, effects), [dialogue-exchanges.md](dialogue-exchanges.md) (gossip
exchanges, `event.fact`, heard memory), [quests.md](quests.md) "Quest facts".

> **Agent summary.** What an NPC knows about the player comes to dialogue through one seam, `RecallSource` (sf_ai's
> memory implements it, DQ-49a), as `KnownView`s: fact ref, kind, hops, confidence, age, value, teller, place. Recall is
> ordinary rules on `talk.recall.<kind>` (greeting) and `bark.recall.<kind>` (first sight), queried once per candidate
> fact with `event.fact` set; `speaker.knows.<kind>.<detail>` reads that fact. A rule's `once` may be **per fact**, so each
> deed is mentioned at most once per speaker. Lines declare a **voice**: `saw` lines require `hops == 0`, `heard` lines
> `hops >= 1` (the builder adds the criterion: an NPC never claims to have seen what it heard). Line text may use `{place}`,
> `{when}`, `{teller}`, `{value}`, expanded from the picked fact. Greeting order: quest greeting > recall > generic, one
> recall per meeting (`dialogue.recall.gap_s` per speaker and player). Band variants are data (`player.rep.here`).
> `Tell` (boast a true deed) and `Silence` (one holder drops one fact) are dialogue effects applied by sf_ai.

## Goal (what the player sees)

A guard who saw you steal says "I saw you lift that purse at the market." A shopkeeper who only heard says "They say you
robbed the Lavas place. Old Ravis told me." A villager in a town that admires you mentions your deed warmly, one in a town
that hates you coldly. Each person brings a deed up once, never in every greeting, and only one per meeting. Nobody knows
what has not reached them yet. You can boast about something you really did to spread it, or pay or scare one person into
keeping quiet. Non-goals: invented or distorted rumours (ai-memory non-goal), text generation (DQ-38 may only paraphrase a
picked line), recall in Classic (Morrowind has fame only, MA13).

## Today (verified in code 2026-12-01)

- **Keys:** `speaker.knows.theft.hops` parses as `FactSpec::Speaker(FactPath { head: knows, arg: "theft", tail: hops })`
  (`sf_rpg/src/rules/facts.rs:429` `path`), so every detail key below is already a valid key; the host's `Facts` answers
  them. Event keys `event.fact` (14), `event.teller` (15), `event.hops` (16) are pre-interned (`facts.rs:288-292`, DQ-45a).
- **Once** is per rule: `RuleDef.once: Option<MemScopeKind>` (`rules/rule.rs:246`, data field at `:346`);
  `DialogueMemory::fire` inserts `(scope key, rule.id)` (`rules/memory.rs:185`); `MemoryView::once_spent(rule, scope)`
  (`rules/mod.rs:47`, checked at `:555`); `RuleFired { rule, ctx, tick }` (`memory.rs:93`) carries no event value and is
  built as a struct literal at 6 sites plus tests (`barks/mod.rs:514`, `exchange.rs:566`, `replies.rs:340,372`, `walk.rs:405`,
  `mw_rpg_bevy/src/dialogue/checks.rs:170`, tests). Saved as `DialogueMemorySave.once: Vec<(MemScopeKey, RecordId)>`
  (`sf/dialogue` v1); `RecordId` is any string folded to lowercase (`sf_records/src/id.rs:14`).
- **Players have actor keys:** `ActorKey::player(PlayerKey)` (`sf_ids/src/lib.rs:54`); `DialogueMemory::player_key(PlayerId)`
  (`memory.rs:164`) maps the session id to the persistent key. Memory facts expire (`MemFact.expires`, `memory.rs:66`);
  code-written facts exist beside rule writes (`record_heard`, `memory.rs:271`).
- **Bark budget:** `TickBudget { max_queries, deadline }` (`barks/mod.rs:128`, `barks.max_queries_per_tick` 8,
  `barks.tick_budget_ms` 0.2); a cue over budget waits a tick.
- **Dependencies:** `sf_ai` already depends on `sf_rpg` (its `Cargo.toml`), so the trait lives in `sf_rpg` and the impl in
  `sf_ai` with no new edge.
- **Text:** `DialogueRules::render(ctx, topic, response)` (`dialogue.rs:138`) is the adapter's; it sees no query facts.
  `BarkLine` (`barks/mod.rs:74`) carries no arguments. `DialogueSession::say` (`dialogue.rs:360`) shows a host-chosen line.
- **Greetings:** Morrowind compiles `Greeting 0..9` to one `Concept::Greeting` with a unique priority per INFO (rpg-adapter
  "Rule compilation"); a `Journal` filter compiles to `quest.<id>.stage` (`mw_rpg/src/rules.rs:253`).
- **sf_ai has no fact store on this branch** (no `Fact`, `Known`, `Memory` types: AI13 not built). `player.rep.*` reads
  `Missing` until AI44.

## Reuse check (CONTRIBUTING rule 0)

- **Bevy 0.20:** nothing for dialogue or knowledge; the whole design is Bevy-free logic in `sf_rpg` with a trait seam.
- **Crates:** none model "who knows what about the player" for dialogue (ai-memory.md "Reuse check": gossip crates solve
  cluster membership). Template expansion is four fixed `{name}` tokens over a `&str`: a crate (`tinytemplate`,
  `handlebars`) would add parsing and escaping we do not need, so a 30-line scanner.
- **Our own engine:** recall reuses the rule DB (concepts, criteria, priority, once, cooldown), option sets and checks
  (DQ-41), effects (DQ-41c) and the bark queue: no new selection path.

## Industry comparison

| Game / work | What it does [source] | Ours |
|---|---|---|
| Kingdom Come: Deliverance | Reputation per town and per group; crimes, answers and speech outcomes move it; guards most sensitive [6] | Band per settlement (AI44) read as `player.rep.here`; recall variants per band are data |
| Watch Dogs: Legion | People remember what you did for or against them; memories spread to friends and enemies; one person can dislike one operative [12] | Per-holder `Known` (ai-memory), recall per speaker from its own memory |
| Dwarf Fortress (adventure) | The player spreads rumours by bringing incidents up or bragging; any rumour an NPC can spread the player can; no false rumours [11] (search excerpt) | `Tell` boasts a true deed; nothing false can be told |
| Talk of the Town (Ryan et al. 2015) | Problem: characters cognizant of the player's deeds before word could spread; knowledge with evidence, strength, forgetting [9] | Recall reads only the speaker's own `Known`, so news never outruns gossip |
| Gossamer (Kreminski 2023) | Single typed facts lose narrative richness; witness, propagation, decay phases [10] | Typed facts kept (no mutation), but `KnownView` carries who, where, when and from whom for the line |
| Skyrim | Generic greetings comment on the player's crimes [18] (search excerpt) | `talk.recall.<kind>` / `bark.recall.<kind>` |
| Valve response rules (Ruskin 2012) | One rule DB, fact criteria, `then` [16] | Recall is rules on concepts, no special path |

Gap kept: no evidence/misremembering model (ToTT [9]); owner AI decision 8 rules out mutation. Logged nowhere else: this
is a non-goal, not an audit gap.

## Design

### The seam: `RecallSource` and `KnownView` (DQ-49a implements it in `sf_ai`)

```rust
// sf_rpg::recall (Bevy-free). Illustrative.
pub struct FactRef(pub u64);                 // the owner's fact id (sf_ai FactId); `event.fact` = FactValue::Int
pub enum RecallVoice { Saw, Heard, Any }
pub struct KnownView {                       // one holder's view of one fact about the player, data, replicated with a line
    pub fact: FactRef, pub kind: RecordId,   // `sf.ai.fact_kind` id
    pub hops: u8, pub conf: u8,              // 0 = witnessed; q8 confidence, 255 certain
    pub age_days: u32, pub value: i32,       // whole game days since the deed (`Fact.last_at`); value as heard
    pub teller: Option<ActorKey>,            // who told it (`Known.heard_from`; a boast: ActorKey::player(..));
                                             // None: witnessed, or told by a script or quest
    pub place: Option<RecordId>,             // `Fact.place` (settlement) as its record id
}
pub trait RecallSource {
    /// `holder`'s live (not retracted, not forgotten) facts whose subject is `player`, best first
    /// (salience x confidence, then fact id), at most `out`'s capacity.
    fn known_about(&self, holder: ActorKey, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
    /// The player's own live deeds (subject = player), for `Tell` and `player.did.*`.
    fn deeds_of(&self, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
}
```

- **Player key, not session id (DQ-48-REV):** facts are about `Agent::Player(PlayerKey)` (ai-memory "Fact store") and
  survive rejoin; the host maps `QueryCtx.player` with `DialogueMemory::player_key` before calling the source.

- **DQ-49a builds the impl** in a new `sf_ai` file over AI13's `Memory` (decay and retraction applied on read, as ai-memory
  "Decay" says); until AI13 exists nothing implements it and every recall reads `Missing` (generic greetings). Correction
  of the roadmap row: this is not a `FactResolver` (that resolves adapter namespaces, `facts.rs:117`); `speaker.knows.*`
  is a framework key answered through the host's `Facts` with the helper below.
- **Facts helper** `recall::knows_fact(source, &QueryCtx, &FactPath, event_fact: Option<FactRef>) -> FactValue` answers
  `speaker.knows.<kind>[.<detail>]` (the host's `Facts::get` calls it for `head == knows`):
  - the fact read is the one named by `event.fact` when the query carries it **and** it is of `<kind>`; otherwise the
    speaker's best fact of `<kind>` (first in `known_about` order); none: `Missing`;
  - no detail: `conf` (today's meaning, best confidence); details `conf`, `hops`, `age_days`, `value` (Int), `teller`
    (Id of the teller's base record through the host, `Missing` when none or when the teller is a player: `{teller}` still
    names a player through `RecallNames::actor`), `place` (Id, `Missing` when none). Unknown detail: load error.
  - `player.did.<kind>` (new, same helper over `deeds_of`): the player's best live deed of `<kind>`, `value`; `Missing`
    when the player did nothing of that kind. Gates boasting options.

### Recall concepts and the candidate loop

- Concepts (`sf_rpg::rules::concepts`): `talk.recall.<kind>` (said as the greeting), `bark.recall.<kind>` (said on first
  sight). `<kind>` is the fact kind id. Rules on them are ordinary rules (criteria, priority, cooldown, effects).
- **`recall::pick(concept_prefix, ctx, source, db, facts, mem, params) -> Option<RecallPick>`**: gets the speaker's
  candidates (`known_about`, at most `dialogue.recall.max_candidates`), and for each, in order, runs `Best` on
  `Named("<prefix>.<kind>")` with `event.fact`, `event.hops` and `event.teller` set (`event.teller` = 1 when a teller is
  known, absent otherwise: rules test presence; the name reaches the text through `{teller}`). The first candidate with a winner is the pick:
  `RecallPick { pick: Pick, known: KnownView }`. Queries stop at the first winner, so a greeting costs at most
  `max_candidates` queries (~50 µs each worst case, dialogue-rules "Storm budget").
- **Meeting cap:** a pick writes the speaker-scope memory fact `recall.<player key, hex>` = 1 expiring after
  `dialogue.recall.gap_s`; while it is live `pick` returns `None` for that player (no query). So a first-sight bark and the
  greeting a moment later are one meeting, one recall. The name is per player (co-op: each player gets their own). Written
  and read by two new code paths beside `record_heard`: `DialogueMemory::mark_recall(speaker, player, gap_ticks, now)` and
  `recall_live(speaker, player, now) -> bool`; no rule reads the name, so nothing is interned, and it saves as an ordinary
  memory fact (`sf/dialogue` shape unchanged).

### Per-fact once (DQ-49b)

- `RuleDef` gains `once_per: OncePer { Rule, Fact }` beside `once: Option<MemScopeKind>` (data: a sibling field
  `once_per: fact`, default `rule`, so every existing `once: speaker` keeps parsing unchanged; DQ-48-REV chose a sibling
  field over restructuring `once`). `Fact` marks `<rule id>@<fact ref, hex>` instead of `<rule id>`.
- `Pick` gains `fact: Option<FactRef>`, set by `select` from the query's `event.fact`; `RuleFired` gains the same field
  (filled from the pick, `None` at sites with no fact); `MemoryView::once_spent` gains the argument. DQ-49b updates every
  `RuleFired` literal listed in "Today", including the one line in `mw_rpg_bevy/src/dialogue/checks.rs:170`. A `once_per:
  fact` rule queried **without** `event.fact` never matches (load warning if its concept is not a recall or `chat.gossip`
  concept).
- **Save:** the mark is a `RecordId` like any other (`DialogueMemorySave.once`), so `sf/dialogue` keeps shape and version:
  old saves hold plain rule ids, which mean `per: Rule` exactly as before. The `sf/dialogue` shape golden must stay
  unchanged (DQ-49b runs `test -p sf_save_bevy`).

### Honest voice: saw vs heard (DQ-49b)

- Every rule on a `*.recall.*` concept declares `voice: saw | heard | any` (load error when absent). The builder appends
  the criterion `speaker.knows.<kind>.hops == 0` to `saw` rules and `>= 1` to `heard` rules. A `saw` line can therefore never
  be picked by someone who only heard (the ToTT problem [9], research §4 "Decisions"). `any` is for lines that claim neither.
- So "text differs for hops 0 vs 2" is two rules, not a code branch: content writes "I saw you..." under `saw` and "They
  say you..." under `heard`. A pack with one `any` rule per kind is valid.

### Line arguments (DQ-49b)

- Recall lines may use `{place}` (settlement display name), `{when}` (age in words), `{teller}` (teller's display name),
  `{value}` (the fact's value, e.g. a bounty). `recall::expand(text, &KnownView, names: &dyn RecallNames) -> String` runs after
  the adapter's `render`, only for lines picked through recall (Morrowind INFO text is never scanned, so a literal `{` in
  vanilla text is safe).
- `RecallNames` (adapter): `place(&RecordId) -> String`, `actor(ActorKey) -> String`, `when(age_days) -> String` (the
  adapter's words: "today", "yesterday", "a few days ago", "last month"), `someone() -> String` (an unknown teller or place).
- **Validator at load** (`recall::check_text(text, voice) -> Result<(), MacroError>`, the game calls it for every line a
  recall rule references): an unknown `{name}` or an unclosed brace is a load error; `{teller}` in a `saw` line is a load
  error (a witness has no teller).
- **Where args travel:** `DialogueSession::open_recall(db, rules, ctx, &RecallPick, names)` opens a conversation with the
  recall line as its greeting (same outputs as `open`: line, learned topics, result, effects); `BarkLine` gains
  `recall: Option<KnownView>` so the presenter expands bark text the same way (data, replicated with the line).

### Order and band variants (DQ-50)

- **Greeting (Modern):** the host runs `Best` on the greeting concept. Recall replaces the winner only when it is a
  **plain greeting**: `RuleDb::yields_to_recall(rule)`, computed by the builder, true when the rule has no effects, no
  `then`, `replies` or `options`, and no criterion or `requires` on `quest.*` or `player.crime`; the host also keeps any
  winner whose response runs an adapter result script. Anything else is shown: quest greetings win, and so do functional
  ones (DQ-48-REV: Morrowind's guard arrest greeting reads the crime level and runs a script; DQ-15 opens `ArrestSession`
  from it, so a recall line must never take its place). For a plain winner `recall::pick("talk.recall", ..)`; a pick opens
  with `open_recall`; no pick shows the generic winner. One framework function holds this order:
  `recall::greeting(winner, yields, || pick) -> Greeting { Rule(Pick) | Recall(RecallPick) }`.
- **First sight:** the bark host, given a `bark.greet` cue and a `RecallSource`, first tries `recall::pick("bark.recall",
  ..)` with the same gates as the cue (speaker free, range, budget); a pick plays as a `BarkLine` with `recall`, else the
  cue goes on as `bark.greet`. Each candidate query counts against the tick's `TickBudget` like any bark query; when the
  budget runs out mid-try the cue waits a tick, as any cue over budget does, and the try restarts (so 20 simultaneous
  first sights still cost at most `barks.max_queries_per_tick` queries a tick). Who sends `bark.greet` and when stays AI's (ai.md AI30, MA4 hello); DQ-25b's trigger list
  gains `bark.recall` through this path, no new emitter.
- **Bands:** variants per band are criteria on `player.rep.here` (-2 Hated .. 2 Admired, AI44) in recall rules; with
  `Missing` (before AI44) only band-free rules match. Example data, one fact kind, three rules: `rep.here <= -1` cold,
  `>= 1` warm, no band criterion as fallback (lower priority).
- **Classic:** `dialogue.recall.on` is false in the Classic preset: no recall query at all, so vanilla greeting selection is
  untouched (DQ-24a equivalence holds; DQ-53 asserts it on the real install).

### `Tell` and `Silence` (DQ-51)

- New `DialogueEffect` variants (the game's exhaustive effect map gets its arms in the same slice, as DQ-45b did):
  - **`Tell { kind }`** (boast): the host takes the player's best live deed of `kind` (`deeds_of`); none: the effect is
    refused (a new `TellRefused::NoSuchDeed` returned by the sf_ai command and logged by the host; nothing told: "telling an
    unheld fact is refused"). Otherwise the AI side adds to the **speaker** a `Known { fact, hops: 1, heard_from:
    Some(ActorKey::player(key)), confidence: dialogue.tell.confidence }` unless
    it already holds it at a higher confidence. Gated in content by an option whose `requires` test `player.did.<kind>`
    and `speaker.knows.<kind>` Missing, usually behind a `check` (persuasion or the pack's skill): a failed check answers
    with disbelief and carries no `Tell`. Only true facts exist, so only true deeds can be told (owner answer 7).
  - **`Silence { kind }`**: the speaker drops its own copy of the fact named by the query's `event.fact`, or its best fact
    of `kind` about the player; other holders keep theirs; the fact itself is not retracted (ai-memory "Retraction" stays
    the owning system's). Gated by a check (bribe, intimidate) in content.
- Both are applied by sf_ai commands (`Memory::learn`, `Memory::forget_one`), so DQ-51 needs AI13 and AI43 on this branch:
  until then it is parked. No type change is asked of AI13: `heard_from: Option<ActorKey>` already names a player through
  `ActorKey::player` (DQ-48-REV); the next swap spreads a told fact like any other.

### Journal read-out (DQ-52, parked on AI44)

The journal's "What they say" page lists, per settlement the player visited, its band (AI44 `ReputationView`), and the
rumours about the player that **the player has heard**: a recall line said to them, or a heard exchange line carrying
`event.fact` (DQ-45b gains a `heard.fact.<ref>` memory name for such lines in DQ-52). Nothing the player has not heard is
listed (KCD shows standing [6]; we show only what reached the player).

### Content validator (DQ-50)

`recall::validate(kinds: &[(RecordId, bool /* shareable */)], db: &RuleDb, silent: &BTreeSet<RecordId>) -> Vec<RecallIssue>`:
every shareable kind has at least one `talk.recall.<kind>` rule or is listed silent in the pack; a recall rule names a kind
that exists; every recall rule declares a voice. The game runs it at load and logs issues (warnings: content gaps never
stop a load); the showcase pack must be clean (DQ-53 test).

### Co-op and net

Host-only: candidates, picks, once marks and the meeting cap are host state keyed per player (`PlayerId` in queries,
`PlayerKey` in memory names). `KnownView` replicates with a line to the players who hear it, nothing else does. Recall is
about the context player only: a speaker never tells player B about player A in a recall line (that is gossip, AI43).

## Tunables

Prefix `dialogue.recall.` / `dialogue.tell.`; Net G (gameplay, host). Defaults by base-mod record.

| Name | Default | Range | Unit | Source |
|---|---|---|---|---|
| `dialogue.recall.on` (preset) | true | bool | - | Classic false (Morrowind has no recall, MA13) |
| `dialogue.recall.gap_s` | 300 | 0-7200 | s | Guess (one recall per meeting; sim ticks as every dialogue timer) |
| `dialogue.recall.max_candidates` | 4 | 1-16 | count | Guess (cost: one query each, ≤ 0.2 ms) |
| `dialogue.tell.confidence` | 192 | 1-255 | q8 | Guess (below a witness's 255: hearsay from the doer) |

`const`: the four macro names, `KnownView` inline capacity 8.

## Tests (exact unless marked)

- **DQ-49a** (`sf_ai`, fixture memory): witnessed -> `hops` 0, `conf` 255; second-hand -> `hops` 2 and `teller` set;
  retracted, or decayed below `ai.memory.forget_below` -> not listed, `speaker.knows.<kind>` `Missing`; `known_about` order =
  salience x confidence, then fact id.
- **DQ-49b** (`sf_rpg/src/tests_recall.rs`, fake `RecallSource`; no `pick` yet, so direct `Best` queries with `event.fact`
  set): a `once_per: fact` rule queried twice for each of 3 facts fires once per fact (each second query `Empty`), and the
  marks are `<rule>@<fact hex>`; without `event.fact` it never matches; `once_per` absent keeps today's behaviour (one mark
  per rule); `knows_fact` reads the `event.fact` fact when its kind matches, else the best one, and each detail; a `saw` rule never wins for `hops` 2, a `heard` rule never for `hops` 0, so the text differs for hops 0 vs 2;
  `expand` fills `{place}`, `{when}`, `{teller}`, `{value}` and `someone()` for an unknown teller; `check_text` refuses
  `{bogus}`, an unclosed `{`, `{teller}` in a `saw` line; a recall rule without `voice` fails the load; the `sf/dialogue` shape
  golden unchanged (`test -p sf_save_bevy`).
- **DQ-50** (`tests_recall.rs`, fixture town of 3 speakers): a speaker with 3 facts mentions each exactly once over 5
  meetings past `gap_s` (the 4th and 5th fall to the generic greeting); Hated vs Admired pick different lines for the same
  fact; a quest greeting, and a greeting with effects or a `player.crime` criterion (the arrest shape), beat a recall;
  20 first-sight cues in one tick run at most `max_queries_per_tick` queries; one recall per meeting (bark at first sight, then the greeting is generic within `gap_s`,
  recall again after it); `speaker.knows` `Missing` -> generic greeting with 0 recall queries; `max_candidates` bounds the
  queries; `recall.on = false` -> no recall query at all; `validate` reports a shareable kind without rules and passes it
  when listed silent.
- **DQ-51** (`sf_rpg` + `sf_ai`, after AI43): telling a held deed adds it to the listener (`hops` 1, `dialogue.tell.confidence`)
  and the next swap spreads it; telling a deed the player never did is refused and changes nothing; silence drops exactly
  one holder's copy, others keep theirs, the fact is not retracted.
- **DQ-53** (real install, after MA13): Classic greeting selection unchanged (DQ-24a equivalence); the showcase pack
  validates clean.

## Verification (owner)

- **DJ-17 recall** (registered by DQ-53 on the talk lab, after AI13/AI44/MA13; the lab gains a "commit a deed" key and a
  witness): (1) Does the witness say they saw it, and a second NPC who only heard say "they say", naming who told them?
  (2) Does each bring it up once, not in every greeting? (3) Do a hostile and a friendly town word it differently?

## Slices

| ID | Deliverable + test | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-49a | `impl RecallSource` over AI13 memory (new file), host `Facts` arm via `knows_fact` | `sf_ai` (new file), `sf_rpg` (`recall::knows_fact`) | AI13 | `test -p sf_ai -p sf_rpg` |
| DQ-49b | `sf_rpg::recall` types, `knows_fact` (fake source), `once_per`, `Pick.fact` + `RuleFired.fact`, `voice` + implied criterion, `expand`, `check_text`, `RecallNames`. Tests DQ-49b | `sf_rpg`, one line of `mw_rpg_bevy/src/dialogue/checks.rs` (`RuleFired` literal) (+ `sf_save_bevy` golden check) | DQ-23b | `test -p sf_rpg -p sf_save_bevy`; clippy `sf_rpg` dependents |
| DQ-50 | `recall::pick`, meeting cap (`mark_recall`, `recall_live`), `RuleDb::yields_to_recall`, `recall::greeting`, `open_recall`, `BarkLine.recall` + bark-host recall try in `TickBudget`, `recall.on`, `validate`. Tests DQ-50 | `sf_rpg` | DQ-49b, DQ-25a | `test -p sf_rpg -p sf_save_bevy`; clippy dependents |
| DQ-51 | `Tell`/`Silence` effects + game arms + sf_ai commands | `sf_rpg`, `sf_ai`, `mw_rpg_bevy` (arms) | DQ-41c, AI13, AI43 | parked until AI43 |
| DQ-52 | Journal "What they say" | `sf_rpg_ui`, `sf_ui_screens` | DQ-49a, AI44, DQ-45b | parked until AI44 |
| DQ-53 | Morrowind deeds, showcase recall lines, DJ-17 | `mw_ai`, `mw_rpg` | DQ-50, MA13 | parked until MA13 |

DQ-49b and DQ-50 build against the trait with a fake source, so they do not wait for AI13 (roadmap order adjusted: DQ-49a is
the AI-backed impl and may land last).

## As built

- **DQ-48-REV (2026-12-01, docs):** checked against `sf_rpg` and `sf_ids` code: `PlayerKey` source, no AI13 type ask
  (`ActorKey::player`), `once_per` sibling field, `Pick.fact`/`RuleFired.fact` sites, `mark_recall`/`recall_live`, recall
  inside the bark `TickBudget`, plain-greeting rule (`yields_to_recall`) so arrest greetings are never replaced.
- **DQ-49b (2026-12-01):** `sf_rpg/src/recall.rs` (types, `knows_fact`, `KnowsKey`, `expand`, `check_text`, `RecallNames`),
  `RuleDef/Rule.once_per` + `voice`, `Rule::once_mark`, `Pick.fact` -> `RuleFired.fact`; tests `tests_recall.rs`. Deviations:
  `Facts::get` never sees the query's events, so `RuleDb::read` routes `speaker.knows.*` to a new default method
  `Facts::knows(ctx, &KnowsKey, event fact)`; `MemoryView::once_spent` keeps its signature (eval passes the composed mark);
  a last segment that is no detail belongs to a dotted kind (`speaker.knows.my.theft`), so an unknown detail is not a load
  error; `player.did.*` moves to DQ-51 with `Tell`; the per-fact-once warning is `RuleDbBuilder::fact_once_elsewhere()`.
- **DQ-50 (2026-12-01):** `recall::{pick, greeting, validate}`, `RecallParams` (`dialogue.recall.on/gap_s/max_candidates`),
  `DialogueMemory::{mark_recall, recall_live}`, `RuleDb::yields_to_recall` (computed per call, not stored),
  `DialogueSession::open_recall`, `BarkLine.recall`, `BarkQueue::run_with_recall` (`run` = no recall); tests
  `tests_recall_flow.rs`. `pick` commits (fires the rule, starts the cap). Caveat: a cue whose try spends the whole budget
  restarts next tick, so `barks.max_queries_per_tick` must exceed `max_candidates` (defaults 8 > 4). Tunables are not yet
  bound in the game (DQ-53 host).
