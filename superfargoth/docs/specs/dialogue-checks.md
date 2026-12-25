# Checks and gated options: dialogue as gameplay (DQ-40)

Status: spec (DQ-40, 2026-12-01), reviewed DQ-40-REV 2026-12-01 (fixes listed under "Review"). Crates: `sf_rpg` (rules, session, checks; Bevy-free),
`sf_rpg_ui` (option rows), `sf_ui_screens` (widgets), `mw_rpg` + `mw_rpg_bevy` (Morrowind adapter and host). Part of
`dialogue-rules.md` (its "Checks and gated options" section points here); split out to keep that spec near its size
guide, as `quick-replies.md` was. Research: `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §2 (sources [1]-[8]
there, not repeated); owner answer 6 (lane roadmap section 7, 2026-11-30).

> **In one paragraph.** A dialogue option can need something (a skill, an item, a fact) and shows **locked** with
> have/need when you lack it; it can be a **check** that compares your skill with a difficulty, shows its odds, rolls
> once on the host and remembers the result, so reloading repeats it and a failed check reopens only when something
> changed; its pass and fail answers and consequences are rules and data; and your skills can **interject** a short
> line on their own when they are high enough. All of it is criteria over the same `Facts` that pick lines today.

## Goal (what the player sees)

- Talking to the trader, an option reads `[Mercantile 35/40] "Your prices are a disgrace."`, greyed: you see what it
  needs and what you have (Cyberpunk [3]). At 40 it turns live.
- `[Speechcraft, 65 %] "Surely we can come to an arrangement."`: you pick it, it passes or fails once; the NPC answers
  in kind; a reload gives the same result; the option stays locked with "failed" until your Speechcraft rises or the
  situation changes (a fact, an item). A marked option (`one chance`) never reopens (owner answer 6).
- Before the options, a line in your skill's voice: *Speechcraft: He is lying about the shipment.* It appears only at
  a high enough skill, once (Disco Elysium's passive checks [2]).
- Morrowind persuasion (Admire, Intimidate, Taunt, Bribe) shows its odds beside each attempt in Modern; Classic is
  unchanged (DQ-43a). Gates may test how you look (`player.look.attire`, KCD2 [5]; DQ-43b).

## Today (verified in code 2026-12-01)

- Criteria compare a fact with a constant only: `Test::{Cmp(CmpOp, f64), Is, IsNot, Present, Absent}`
  (`sf_rpg/src/rules/rule.rs:90-96`, derives serde although no serialized type holds it: `Criterion` and `Rule` don't);
  text form parsed by `Criterion::parse` (`rule.rs:122-154`); `holds(c, value)` sees one value (`rules/mod.rs:486-498`),
  read by the private `RuleDb::read` (memo, event, memory; `:471-483`). `FactKey` has no serde (`facts.rs:17-18`).
- Choices are `Choice { label, value }` (`dialogue.rs:159-162`, built as a struct literal at 54 sites), offered by
  result scripts through `offer_choices` / `offer_choices_timed` (`dialogue.rs:331`, `:344`); `choose` only checks the
  value was offered, then re-asks the topic with `ctx.choice` (`dialogue.rs:372-394`). There is no `options()`, no
  locked state, no option data outside scripts.
- **The session never sees the rule DB:** it selects through the adapter's `DialogueRules::select` (`dialogue.rs:121-
  128`), which returns a response id, not the rule picked. Quick replies learn their set from the bark line instead
  (`BarkLine.replies`, `replies.rs:296-305`).
- `DialogueMemory` writes `memory.*` facts only through a rule's `writes` on `fire` (`rules/memory.rs:173`); a memory
  name may contain dots (`facts.rs:393-401`). Facts are saved in `sf/dialogue` v1 as `(scope, name, i64, expiry)`
  tuples (`sf_save_bevy/tests/shapes/sf.dialogue.v1.json`). Values are `i64` (`MemFact`, `memory.rs:59-62`); scopes are
  `World`, `Speaker(ActorKey)`, `Player(PlayerKey)` (`:52-56`): no player-and-speaker scope.
- `splitmix64` exists for seeds (`rules/mod.rs:142`); `fnv1a64_step` is private to `rule.rs:48` (`Concept::stable_hash`).
  Morrowind persuasion rolls `persuasion_roll` (0-99, seeded by speaker, player index, tick, attempt;
  `mw_rpg/src/persuasion.rs:393`); all four branches pass on `roll <= max(iPerMinChance, target)` (`:252-312`).
- `sf_rpg` does not depend on `sf_stats` (`sf_rpg/Cargo.toml`): it cannot name a `StatOp`.
- Morrowind facts do not answer `player.stat.<id>` yet (`mw_rpg/src/rules.rs:520-524`: items and ranks only); the INFO
  filters already read the player's attributes and skills (`Pc<Skill>`, modified values: `mw_rpg/src/stats.rs:142-175`).
- Pack rules compile beside the INFOs (`MwRules::compile_with`, DQ-39c), and a rule may name a set queried by an
  attach concept (`replies.<concept>`, `quick-replies.md`): option sets below reuse that shape.

## Reuse check (CONTRIBUTING rule 0)

1. **Bevy 0.20:** nothing for dialogue state or dice; the option rows are `bevy_ui` like the other screens.
2. **Crates:** none needed. The only randomness is one uniform die face per attempt, already `splitmix64`
   (`rules/mod.rs:142`); odds are an exact count over the die's faces, not a distribution library's job.
3. **Our own:** criteria, `Ranked` slots, attach queries, memory facts, `Deadline` all exist; this spec adds one
   criterion form, an option state, a check resolver and an output, all in `sf_rpg`.

## Industry comparison

| Behaviour | Shipped reference | Ours | Verdict |
|---|---|---|---|
| Unmet requirement shown, not hidden, with have/need | Cyberpunk 2077: dulled option with a fraction like 4/6 [3] | `OptionState::Locked` with `need`/`have` per requirement; `lock: Hide` per option for secrets | **match** |
| Roll check: d20 + modifier (+ proficiency) vs DC, nat 1 / nat 20 | BG3 [1] | `CheckMode::Roll` (adapter die and formula; framework default `D20Rules` for ability-score stats, proficiency left to the adapter; Morrowind's 0-100 skills use a percentile `MwSkillCheckRules`) | **match** |
| Score check: skill vs value, no dice | Fallout: New Vegas [4] (U, excerpts) | `CheckMode::Score` (pass iff total >= dc, odds 0 or 100 %, shown as have/need) | **match** |
| Odds shown before the pick | BG3 shows the DC and your bonus [1]; KCD2 shows your side always, the opponent's when known [5] | `odds()` from the same function that resolves the try, shown as a band + percent | **match** (opponent knowledge not modelled: later, with AI knows) |
| Retry after the skill rises; one-shot checks marked | Disco Elysium white (retry after a skill point) and red (one-shot) checks [2] (U, excerpts) | `Retry::OnChange` (stat rose, or a named fact or item changed; owner answer 6), `Retry::Never` + `critical` mark | **match**; reopening on any rise avoids the point-hoarding trap [2] |
| No reload re-roll | Owner answer 6 (no shipped source read for this) | seed without the tick: (player key, speaker, check id, attempt index, adapter salt) | **ours** |
| Passive skill interjections | Disco Elysium passive checks [2] (U) | `passive.<concept>` rules, `Ranked` by skill slot, max 2, once | **match** |
| Appearance gates | KCD2: attire, grooming, blood count in persuasion [5] | `player.look.attire` (0-100), `.bloody`, `.groomed` | **match** (bloody/groomed `Missing` until their systems exist) |
| Karmic dice (raise odds after failures) | BG3 option, on by default [1] | not built (feel choice; "Proposed next") | **gap**, logged |
| Interrupt during a line | Mass Effect 2/3 [8] (U) | quick replies may carry a check later (seam, `quick-replies.md`) | **seam** |

## Design

### Gates: `Test::CmpFact`, option sets, `OptionState` (DQ-41a)

- **`Test::CmpFact(CmpOp, FactKey)`**: compares the criterion's fact with another fact read the same way (both through
  `RuleDb::read`: facts, event, memory; both numbers). Text form `"<key> <op> @<other key>"`, e.g.
  `player.stat.speechcraft > @memory.player.bribe_refused_at`. `Missing` on either side follows `on_missing`.
  Specificity counts it like `Cmp`. `holds` gains the second value (read only for `CmpFact`); `Test` drops its unused
  serde derives (`FactKey` is an interned index with no serde, meaningless across loads).
- **Rule fields** (DQ-41a): `Response.options: Option<RecordId>` (beside `replies`); `Rule` and `RuleDef` gain
  `requires` (criteria, same text form), `lock: Lock` (default `Show`), `check: Option<RecordId>`; `RuleDef` fields are
  `#[serde(default)]` (records, not saves; `Rule` is never saved). `requires` does not count in specificity: it never
  takes part in selection.
- **Option sets** (data, like reply sets): a rule's response may name `options: <set>`; an **attach query**
  `options.<concept>` (e.g. `options.topic.<topic id>`) does it for lines the pack does not own (Morrowind INFOs), as
  `replies.<concept>` does. The set is queried `Ranked` on `option.<set>`: one winning rule per `slot`, at most
  `dialogue.options.max`, in rank order. A rule's `criteria` decide whether its option is **listed**; its
  **`requires`** decide whether it is **open**; `lock` whether an unmet option is shown locked or hidden. `check: <id>`
  makes it a check (below). A locked option still wins its slot over a lower-ranked open one (the player sees what
  they lack, Cyberpunk [3]).
- **Which set a line carries:** the session cannot see the rule picked (Today), so the adapter tells it: new hook
  `DialogueRules::option_set(ctx, topic, response) -> Option<RecordId>` (default `None`). The framework helper
  `options::line_set(db, picked, facts, mem, q)` answers it for an adapter on the rule DB: the picked rule's
  `response.options`, else the attach query's winner. The session stores the set when it shows a line (`show`) and
  clears it on the next `ask`, `choose` or `pick_option`.
- **Offering, non-modal:** set options are a list beside the topics, not a `Choosing` state: the session stays
  `Talking`, the player may pick an option or ask a topic (which drops the list). Script choices (Morrowind `Choice`)
  stay modal and win: a line that offered script choices carries no set options. `Choice` is unchanged (no 54-site
  churn; the roadmap row's "`Choice` gains `lock`" is met by the option rows instead); script choices are always open.
- **`DialogueSession::options(&self, env: &OptionEnv) -> Vec<OptionRow>`**, with `OptionEnv { rules: &RuleDb, facts:
  &dyn Facts, mem: &dyn MemoryView, checks: &CheckDb, check_rules: &dyn CheckRules, now, max }` (DQ-41a takes the
  first three plus `now`, `max`; DQ-41b adds the check fields):

```rust
pub struct OptionRow { pub value: i32, pub rule: RecordId, pub label: LineRef, pub check: Option<RecordId>, pub state: OptionState }
pub enum OptionState { Open, Locked { reqs: SmallVec<[Req; 2]>, failed: bool }, Hidden }
pub struct Req { pub fact: FactKey, pub op: CmpOp, pub need: f64, pub have: Option<f64> }  // have None = Missing
pub enum Lock { Show, Hide }
```

  `value` = rank order + 1. `Locked.reqs` are the failing `requires` criteria (for `CmpFact`, `need` is the other
  fact's value; text through `FactTable::text`), from a new `pub(crate) RuleDb::failing(criteria, q, facts, mem)` that
  reuses `read`/`holds`; `failed` is set when a check's retry lock holds it (below). A locked `Hide` option is `Hidden`.
- **`DialogueSession::pick_option(value, env_mut) -> Result<Vec<DialogueOutput>, DialogueError>`** (env with
  `mem: &mut DialogueMemory`) re-evaluates the state on the host: a `Locked` or `Hidden` value is refused
  (`DialogueError::Locked(value)`), an unknown one is `InvalidChoice`. A client never decides it (co-op: the host
  evaluates, CONTRIBUTING "Net-ready").

### Checks: `CheckDef`, `CheckRules`, odds, roll, retry (DQ-41b)

```rust
pub struct CheckDef {                 // record `sf.dialogue.check` (RON, mod-patchable by id)
    pub id: RecordId,
    pub stat: String,                 // fact key text, e.g. "player.stat.speechcraft"
    pub dc: i32,
    pub mode: CheckMode,              // Roll | Score
    pub retry: Retry,                 // default OnChange { facts: [] }
    pub critical: bool,               // "one chance": shown marked; forces Retry::Never
}
pub enum Retry { Never, OnChange { facts: Vec<String> }, Always }
pub enum RetryRule { Never, OnChange(SmallVec<[FactKey; 2]>), Always }  // `Retry` compiled
pub struct Check { pub id: RecordId, pub stat: FactKey, pub spec: CheckSpec, pub retry: RetryRule, pub critical: bool }
#[derive(Clone, Copy)] pub struct CheckSpec { pub dc: i32, pub mode: CheckMode }
pub trait CheckRules {                // the adapter's formula (Morrowind: persuasion, DQ-43a)
    fn faces(&self, spec: CheckSpec) -> u32;                                  // die faces; Score: 1
    fn pass(&self, spec: CheckSpec, stat: f64, roll: u32) -> (bool, i32);    // outcome + margin; roll in 0..faces
    fn salt(&self) -> u64 { 0 }                                               // per-game seed part, if the game has one
}
pub fn odds(rules: &dyn CheckRules, spec: CheckSpec, stat: f64) -> u32       // permille: passing faces * 1000 / faces
```

- `CheckDef::compile(table, resolver) -> Check` interns `stat` and the `OnChange` keys like `RuleDef::compile`; a
  `CheckDb` holds them by id (mod-patchable, `sf_records`). `CheckRules` takes a small `CheckSpec`, not the record, so
  an adapter formula with no check record (persuasion) needs no dummy.
- **Framework default rules (`D20Rules`)**, for stats on an ability-score scale (1-30, [1]): `faces` 20; `pass`: roll
  1-20 (`roll + 1`), natural 20 passes, natural 1 fails, else `roll + modifier >= dc` with `modifier = floor((stat -
  10) / 2)` ([1]; BG3's proficiency bonus is the adapter's, folded into its own rules); margin = total - dc. `Score`:
  `faces` 1, passes iff `stat >= dc`, margin = stat - dc. An adapter whose stats use another scale brings its own
  `CheckRules` (Morrowind's 0-100 skills: `MwSkillCheckRules`, below; `D20Rules` there would give Speechcraft 65 a +27
  and pass every check).
- **Odds** are counted over every face with the same `pass` that resolves the try, so the shown number is the real
  one (DQ-43a's test calls both).
- **Roll:** `roll = splitmix64` folded over (salt `"CHECK"` in ASCII, `rules.salt()`, the player's `PlayerKey` and the
  speaker's `ActorKey` (each as two u64 halves, as `persuasion_roll`), `fnv1a64(check id)`, the attempt index) modulo
  `faces`. `fnv1a64(bytes)` becomes a `pub(crate)` helper in `rule.rs` (the same constants `Concept::stable_hash` uses).
  The `PlayerKey` comes from `DialogueMemory::key(MemScope::Player(id))`. No tick: reloading and trying again, even
  from a save made before the first try, gives the same roll (owner answer 6). Changed from the roadmap row's
  "first-attempt tick" for that reason. The attempt index counts this player's tries of this check with this speaker,
  so a reopened check rolls anew. A profile replaying a new game meets the same rolls unless the adapter gives a
  per-game salt (Morrowind: none; logged as a limit, not a bug).
- **Memory** (player scope, saved in `sf/dialogue` v1 as ordinary facts, no version bump: new keys in the existing
  `(scope, name, i64, expiry)` tuples, not a new field). Memory has no player-and-speaker scope, so the speaker is in
  the name: `check.<id>.<speaker>.result` (1 pass, -1 fail), `.attempts`, `.stat_at` (the tested stat at the try), and
  per `OnChange` fact `.f<i>` (its value at the try), `<speaker>` = the `ActorKey` as 32 lowercase hex digits. Values
  are `i64`: numbers stored as `round(v * 1000)` (const fixed-point scale, a format), an `Id` fact as
  `fnv1a64(id text)` cast to `i64`, `Missing` as no key. No expiry (live facts are never evicted: `memory.rs`
  "enforce"). Written by a new `DialogueMemory::record_check` (the only write path besides rule `writes`). Rules see a
  check's result through the outcome query (`check.<id>.pass/.fail`, `event.margin`, below), never the per-speaker key.
- **Retry lock:** a passed check is spent (its option leaves the list, as `once`, read from `.result`). A failed one is
  `Locked { failed: true }` until: `Never` (or `critical`): never; `Always`: next attempt at once; `OnChange`: the stat
  now `>` `.stat_at` (both in fixed point), or any listed fact (an item count, a quest stage, a world fact) differs
  from its `.f<i>` (encoded the same way). Evaluated in `options()` with `RuleDb::read`.

### Outcomes and effects (DQ-41c)

- Picking a check option resolves it on the host, records it, then queries `check.<id>.pass` or `check.<id>.fail`
  (`Concept::Named`) with `event.margin` (new pre-interned event key) and `event.choice`; the winner's line is the
  NPC's answer (a `DialogueOutput::Line`, pack text through the adapter's `render`). An open option without a check
  queries its rule's `then` concept the same way, at once (an option's answer ignores `delay`).
- **Effects are data on the answering rule**: `RuleDef.effects` / `Rule.effects: Vec<DialogueEffect>` become
  `DialogueOutput::Effect(DialogueEffect)` after the line, in order, applied by the host. `DialogueEffect` is plain
  data (serde, `Eq`; named apart from `sf_ai::htn::EffectDef`): `Disposition(i32)` (on the speaker toward the player),
  `Stat { stat: String, delta: i32 }` (the host makes its `StatOp`: `sf_rpg` has no `sf_stats` dependency and gains
  none), `Fact { key: String, value: i64 }` (a world or AI fact the host routes: Morrowind a global variable; `sf_ai`
  `AddFact` once the AI lane exposes it), `Gold(i64)`, `Weather {..}` and `WeatherEnds` (weather over the player for a time, `weather/patches.md`). Rules still never write outside `memory.*` themselves; the
  host applies effects (same split as result scripts). DQ-39c's pack `effects` map (`mw_rpg/src/replies.rs:36-38`)
  moves onto this form in DQ-42b (its crate), not DQ-41c.
- **Order of one pick:** record -> answer line -> effects -> `RuleFired` (memory writes, once) -> passive query (below)
  -> the new option list. Deterministic for replay.

### Passive interjections (DQ-41c)

- After each NPC line in a session, the host calls `options::passives(env, rules, ctx, concept)` (the session has no rule
  DB, Today), which queries `passive.<concept>` (the line's concept: `passive.topic.<id>`, `passive.greeting`)
  `Ranked`, one winner per `slot` (the skill's stat id), at most `dialogue.passive.max` (2), and reports each pick to
  `DialogueMemory::fire`. Typical rule: criteria `player.stat.speechcraft >= 60`, `once: player` (a `cooldown`
  works too: ordinary rule memory). Output `DialogueOutput::Interjection { skill,
  topic, response, text }`, shown before the options, in the skill's name; it is the player's own thought, not the
  NPC's line (no voice; never in the NPC's history as his line).

### `player.look.*` (DQ-43b)

- `player.look.attire` (0-100): mean over the adapter's body zones of the **outermost** worn item's look value (0 for a
  bare zone). Adapter hook `LookRules { zones(); item(item) -> Option<(zone, layer, value)> }`; the item with the
  highest `layer` in a zone covers the others (a coat over rags shows the coat). Read on demand from the loadout, so an
  unequip changes it the same tick.
- `player.look.bloody`, `player.look.groomed` (0/1): `Missing` until a blood or grooming state exists (no such system
  today; combat DQ-12 parked); criteria on them say `?pass` or `?fail` as authored.

### Morrowind (DQ-42b, DQ-43a, DQ-43b)

- **Facts:** `player.stat.<id>` answers the player's attributes and skills by their lowercase names
  (`player.stat.speechcraft`, `player.stat.personality`), reading the same modified sheet values as the INFO filters'
  `Pc<Skill>` / `Pc<Attribute>` functions (`mw_rpg/src/stats.rs:142-175`); unknown ids are refused at load.
- **Skill checks (`MwSkillCheckRules`, DQ-42b):** Morrowind's skills run 0-100 and its own rolls are percentile
  roll-under (`roll0to99 <= target`, `persuasion.rs:252-312`), so pack `Roll` checks use the same shape: `faces` 100,
  pass iff `roll < clamp(50 + (stat - dc) * k, 0, 100)`, i.e. `dc` is the skill at which the odds are 50 %, `k` =
  `mw.check.percent_per_point`; margin = target - roll. `Score` checks use the framework's (`stat >= dc`).
- **Showcase content** (`bevyrrowind/base/dialogue/checks.ron`, Modern only): option sets on a few talk-lab topics
  (one gate, one roll, one passive), their check records, answer lines and effects. Classic preset offers none (no
  preset exists yet: until then the pack is on, as DQ-39c's replies).
- **Persuasion (DQ-43a):** `MwPersuasionRules { input: PersuasionInput, gmst }` is built per attempt and implements
  `CheckRules` with `faces` 100 and `pass(_, _, roll) = persuasion_change(&PersuasionInput { roll, ..input }, g)
  .success` (it ignores `stat` and `dc`: its sides are in `input`), so Modern labels each attempt with its exact odds,
  `iPerMinChance` included; the attempt itself still rolls `persuasion_roll` and applies OpenMW's outcome (retry
  `Always`, as Morrowind: every press is a paid attempt). Classic shows no odds.
- **Look (DQ-43b):** zones head, torso, legs, feet, hands; layers: clothing 1, armour 2, robe 3 (robe covers torso and
  legs); value = the item record's gold value mapped by `mw.look.attire_full_gold` (log scale, 100 at that value).

## Tunables

| Key | Default | Range | Unit | Net | Source |
|---|---|---|---|---|---|
| `dialogue.options.max` | 4 | 2-8 | count | Gameplay | Guess (Cyberpunk shows 2-5 options, [3] U) |
| `dialogue.passive.max` | 2 | 0-4 | count | Gameplay | Roadmap DQ-41c (`max 2`) |
| `ui.dialogue.odds_unlikely_below` | 350 | 1-999 | permille | Presentation | Guess (band edges from the odds, so any stat scale reads alike) |
| `ui.dialogue.odds_likely_from` | 650 | 1-999 | permille | Presentation | Guess |
| `ui.dialogue.standing` | false | bool | - | Presentation | Guess (off until the owner's look; `ui-adapter.md` "Dialogue and journal") |
| `mw.look.attire_full_gold` | 1000 | 50-50000 | gold | Gameplay | Guess (Morrowind fine clothes cost hundreds) |
| `mw.check.percent_per_point` | 1.0 | 0.25-5 | % per skill point | Gameplay | Guess (1:1 as Morrowind's percentile rolls, `persuasion.rs`) |

`const`: `faces` of `D20Rules` (20, the d20 system's die, [1]), the d20 modifier formula, the percentile die (100), the
seed salt, the concept names `option.<set>`, `options.<concept>`, `check.<id>.pass/.fail`, `passive.<concept>`, the
memory key layout and its fixed-point scale (1000, a format).

## Tests

- **Exact (sf_rpg, DQ-41a):** `requires: ["player.stat.persuasion >= 40"]`: stat 35 -> `Locked{need 40, have 35}`,
  stat 40 -> `Open`; `lock: Hide` -> `Hidden`; `CmpFact(Gt, memory.player.refused_at)` with stat 36 vs 35 -> `Open`,
  35 vs 35 -> `Locked`; `Missing` on either side per `on_missing`; text form `@` parses and a bad `@` key is refused;
  `pick_option` of a locked value -> `DialogueError::Locked`, unknown -> `InvalidChoice`; a line with script choices ->
  no set options; asking a topic drops the list; the set comes from `response.options`, else the attach query; slots
  capped at `dialogue.options.max` in rank order, a locked high-rank option keeps its slot.
- **Exact (sf_rpg, DQ-41b):** same inputs, same roll; attempt, save memory, restore, retry -> same result and
  `Locked{failed}`; a try from a save made before the first try rolls the same; `OnChange`: stat +1 reopens, an
  unchanged stat does not, a listed item count change reopens; `Never` and `critical` never reopen; `Always` reopens
  at once; `D20Rules` odds exact for modifiers -2, 0, +3, +5, +9 vs dc 15 (nat 1 / nat 20 included); `Score` odds 0 or
  1000; the roll uses no RNG state outside the seed; two speakers keep separate results (key per speaker); a stat of
  35.4 recorded then read back compares in fixed point (35.4 does not reopen, 35.5 does); an `Id` fact in `OnChange`
  reopens when the id changes; `test -p sf_save_bevy` stays green (no shape change).
- **Exact (sf_rpg, DQ-41c):** a fail queries `check.x.fail` once with `event.margin` and emits exactly one
  `Effect(Fact)`; a pass queries `.pass`; effects follow the line in order; a passive rule fires only at stat >=
  threshold, once (and a `cooldown` rule honours its cooldown), at most 2 per line, and its output is an
  `Interjection` naming the skill.
- **Unit (sf_rpg_ui, DQ-42):** row text per state: open, locked with have/need, locked failed, check with odds band +
  percent, `critical` mark, interjection line.
- **Headless real install (mw_rpg_bevy, DQ-42b):** the talk-lab NPC's topic offers the showcase set: one `Locked`
  gate with the real stat, one check with odds, one passive at a high stat; a pick resolves and answers;
  `player.stat.speechcraft` equals the `PcSpeechcraft` filter's value; `MwSkillCheckRules` odds at stat = dc are 500
  permille and move 10 permille per point at `k` = 1; the moved reply effects still apply (DQ-39c's test unchanged).
- **Real install exact (mw_rpg, DQ-43a):** for each attempt kind and a sweep of stats, the shown odds equal the count
  of rolls 0-99 for which `persuasion_change` succeeds; DQ-24a equivalence and the DQ-3 trace unchanged.
- **Exact (DQ-43b):** a robe over a shirt uses the robe; unequipping it shows the shirt the same tick; a bare zone is 0.

## Verification (owner)

**DJ-11 checks and gated options** in the `talk-lab` test level (scene `level-talk-lab`; keys on screen: one to raise
the tested skill by 5, one to reset the checks, each with a confirmation line). (1) Is it clear what a locked option
needs and what you have? (2) Do the odds next to a check feel honest after a few tries (reset between)? (3) After a
failure, does the option stay closed until you raise the skill, then reopen? (4) Is the skill's interjection readable
and clearly your own thought? One persuasion attempt with odds shown is part of the same visit.

## Review (DQ-40-REV, 2026-12-01)

Checked against `sf_rpg` as built (`a9d4ed0d`) and research §2; 13 fixes folded into the sections above (session never
sees the rule DB, `Choice` left alone, per-speaker fixed-point memory keys, percentile Morrowind checks, effects as
data). The full list is in the DQ-40-REV commit message.

## As built

- **DQ-41a (2026-12-01):** `sf_rpg::options` (`MAX`, `line_set`, `rows`, `OptionEnv`, `OptionRow` with the rule's
  `RuleIdx`, `OptionState`), `rules::Req` (key, `Test`, `have`, `other`; `need()`/`have()` numbers: a generalised
  `{fact, op, need, have}` so `Is`/`Present` gates fit), pub `RuleDb::failing`; `pick_option` returns `OptionPicked {
  out, fired }` (the host reports `RuleFired`, as selection does) instead of taking `&mut DialogueMemory`. Insert
  validates `CmpFact` and `requires` keys. Tests `sf_rpg/src/tests_options.rs` (8).
- **DQ-41b (2026-12-01):** `sf_rpg::checks` (`CheckDef`/`Check`/`CheckDb`, `CheckRules`, `D20Rules`, `odds`, `roll`,
  `encode`/`fixed`, `check_key`, `recalled`, `lock` -> `CheckLock {Ready, Spent, Failed}`, `resolve` -> `CheckTry`,
  refused unless `Ready`; a stat that is not a number is `CheckError::NoStat`), `DialogueMemory::{record_check,
  player_key}`, `RuleDb::read_fact`. `OptionEnv::with_checks` turns the lock on in `rows` (spent dropped before the cap:
  queried at `u8::MAX`, then capped). Tests `sf_rpg/src/tests_checks.rs` (10).
- **DQ-41c (2026-12-01):** one pick is two host calls: `pick_option` on a check option returns `OptionPicked.check`
  (nothing answered), the host runs `checks::resolve` (it needs `&mut DialogueMemory`, which an adapter holding a
  memory view cannot share), then `answer_check(tried)` queries `checks::outcome_concept` with `event.margin` (new
  `FactKey(10)`; `speaker.can_speak` moved to 11) + `event.choice`. `RuleDef/Rule.effects: Vec<DialogueEffect>` follow
  the answer line as `DialogueOutput::Effect`; `OptionPicked.answered` names the concept for `options::passives(env,
  rules, ctx, line)` (`PASSIVE_MAX`, returns `Interjection`s + rules to fire, as selection). Tests `tests_outcomes.rs` (6).
- **DQ-42 (2026-12-01):** `sf_rpg_ui::option_rows` (`option_row` -> `OptionRowView { value, label, tags, enabled, band
  }`, `[tag] label`; bands Impossible/Unlikely/Even/Likely/Certain from the odds; `OptionLabels`; score checks as
  have/need; `interjection_line` = `SKILL - text`). `DialogueView::{set_options, options, set_skill_names}`,
  `DialogueFocus::Option`, `DialogueRequest::PickOption(value)` (host routes it; `apply` is a no-op),
  `EntryKind::Interjection`; the window numbers option rows after choices (1-9 keys), greys locked ones. Tests
  `sf_rpg_ui/src/tests_option_rows.rs` (6) + `sf_ui_screens` `dialogue_option_rows_are_numbered_greyed_and_pickable`.
- **DQ-42b (2026-12-01):** `mw_rpg::checks` (`DialoguePack` = rules + checks + line text, replies and checks load as
  one; `MwSkillCheckRules`; `stat_function`, `unknown_stats` -> `PackRuleError::UnknownStat` at load; `stat_names` from
  the GMSTs), `MwFacts` answers `player.stat.<id>` through `MwKey::Function(Pc<Stat>)`, `MwRules.checks` + pack ids,
  `MwRuleDialogue::option_set` (pack line's rule, else attach) and pack-line `render`. Host `mw_rpg_bevy::dialogue::checks`:
  `Rpg::pick_option` (pick, resolve, answer, report, effects as result ops via `effect_op`), `options_tick` per frame
  (passives of new lines, rows); DQ-39c reply effects moved onto `RuleDef.effects`. Showcase on Arrille; talk-lab keys
  `=`/`-` (`LabCommand`). Tests `mw_rpg` `tests_checks.rs` (4) + `checks_tests.rs` real install (DJ-11's proof).
- **DQ-43a (2026-12-01):** `mw_rpg::MwPersuasionRules { input, gmst }` (margin = the roll's `temp_change`) and
  `persuasion_odds(input, g)` (permille through `checks::odds`); host `Rpg::persuasion_odds` shares `attempt_input` with
  `persuade`, `persuasion_action(player, speaker, sheets)` labels `[62%] Admire` while `Rpg::show_persuasion_odds` (on
  until a rules preset; Classic off), `refresh_actions` takes the sheets. Tests: `tests_disposition.rs` sweep + host real install.
- **DQ-43b (2026-12-01):** `sf_rpg::look` (`LookRules { zone_count, item -> LookItem { zones: bit mask, layer, value } }`:
  a mask, not one zone, so a robe is one entry; same layer: the finer item shows; `attire`, `worn(&Loadout)`,
  `look_fact`), `sym::LOOK`. `mw_rpg::look::MwLookRules` (new file, not `rules.rs`), `MwView::look` (default `Missing`)
  answered by the host from the loadout; `mw.look.attire_full_gold` bound live. Tests `sf_rpg` `tests_look.rs` (3), `mw_rpg` look, host `dialogue/look.rs`.

## Slices

| ID | Deliverable + test | Crates / files | Depends |
|---|---|---|---|
| DQ-41a | `Test::CmpFact` + `@` text form (`Test` drops serde); `Rule`/`RuleDef` `requires`, `lock`, `check`, `Response.options`; option sets (`option.<set>` Ranked, attach `options.<concept>`, `options::line_set`); `DialogueRules::option_set` hook; non-modal set list in the session; `OptionEnv`, `OptionRow`, `OptionState`, `Req`; `DialogueSession::options()`, `pick_option` refusing locked (no check yet: open options answer through `then`). Exact tests above | `sf_rpg` (`rules/rule.rs`, `rules/mod.rs`, `dialogue.rs`, new `options.rs`) | DQ-23a, DQ-24b |
| DQ-41b | `CheckDef`, `Check`, `CheckSpec`, `CheckMode`, `Retry`, `CheckDb`, `CheckRules`, `D20Rules`, `odds`, `fnv1a64` helper, seeded roll, `DialogueMemory::record_check` (per-speaker keys, fixed point), retry lock in `options()`. Exact tests above + `test -p sf_save_bevy` | `sf_rpg` (new `checks.rs`, `rules/memory.rs`, `rules/rule.rs`) | DQ-41a, DQ-23b |
| DQ-41c | Check and option outcomes (`check.<id>.pass/.fail`, `event.margin`) in `pick_option`, `Rule.effects: Vec<DialogueEffect>` -> `DialogueOutput::Effect`, `options::passives` -> `DialogueOutput::Interjection`. Exact tests above | `sf_rpg` (`checks.rs`, `options.rs`, `dialogue.rs`, `rules/rule.rs`, `rules/facts.rs` event key) | DQ-41b, DQ-25a |
| DQ-42 | Option row view-model (have/need, odds band + percent, locked reason, failed, `critical` mark, interjection line) + the dialogue window's rows. Unit tests above | `sf_rpg_ui` (new `option_rows.rs`), `sf_ui_screens` (dialogue choices) | DQ-41c |
| DQ-42b | Morrowind host: `player.stat.<id>` (same reads as `Pc<Skill>`), `MwSkillCheckRules` for pack checks, `option_set` on `MwRules`, option sets and checks in the session, effects applied (DQ-39c `effects` map moved onto `DialogueEffect`), interjections shown; `bevyrrowind/base/dialogue/checks.ron` showcase; talk-lab keys (skill +5, reset checks); DJ-11 registered. Headless real install above | `mw_rpg` (`rules.rs`, `replies.rs`, new `checks.rs`), `mw_rpg_bevy` (new `dialogue/checks.rs`), `bevyrrowind/base/dialogue/checks.ron` + `replies.ron`, `mw_exterior_bevy/src/level/talk_lab.rs` | DQ-42 |
| DQ-43a | `MwPersuasionRules: CheckRules`; Modern persuasion labels show odds. Real install exact above | `mw_rpg` (`persuasion.rs`), `mw_rpg_bevy` (`dialogue/persuasion.rs`) | DQ-41b, DQ-42b |
| DQ-43b | `player.look.*` (`LookRules`, outer layer per zone), Morrowind zones and layers. Exact tests above | `sf_rpg` (new `look.rs`), `mw_rpg` (`rules.rs`) | DQ-41a |
| later | karmic dice; checks on quick replies; opponent-side odds (KCD2 [5]); `bloody`/`groomed` sources; the Cinematic option panel (roadmap DQ-42, needs DQ-29a); `SceneOption.lock` (roadmap DQ-41a, needs DQ-35a): both Stage 5, outside this lane's scope today | | AI, combat, DQ-29a, DQ-35a |
