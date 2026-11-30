# Checks and gated options: dialogue as gameplay (DQ-40)

Status: spec (DQ-40, 2026-12-01), review DQ-40-REV pending. Crates: `sf_rpg` (rules, session, checks; Bevy-free),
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
  (`sf_rpg/src/rules/rule.rs:90-96`); text form parsed by `Criterion::parse` (`rule.rs:122-154`).
- Choices are `Choice { label, value }` (`dialogue.rs:159-162`), offered by result scripts through
  `offer_choices` / `offer_choices_timed` (`dialogue.rs:331`, `:344`); `choose` only checks the value was offered
  (`dialogue.rs:372-385`). There is no `options()`, no locked state, no option data outside scripts.
- `DialogueMemory` writes `memory.*` facts only through a rule's `writes` on `fire` (`rules/memory.rs:173`); a memory
  name may contain dots (`memory.player.check.c1.result`: `facts.rs:393-401`). Facts are saved in `sf/dialogue` v1.
- `splitmix64` exists for seeds (`rules/mod.rs:142`); Morrowind persuasion rolls `persuasion_roll` (0-99, seeded by
  speaker, player, tick, attempt; `mw_rpg/src/persuasion.rs:393`) and passes on `roll <= target` (`raise`, `:252-254`).
- Morrowind facts do not answer `player.stat.<id>` yet (`mw_rpg/src/rules.rs:520-524`: items and ranks only).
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
| Roll check: d20 + modifier vs DC, nat 1 / nat 20 | BG3 [1] | `CheckMode::Roll` (adapter die and formula; framework default d20 with nat 1/20) | **match** |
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
  `Facts` / memory, both numbers). Text form `"<key> <op> @<other key>"`, e.g. `player.stat.speechcraft >
  @memory.player.check.c1.stat_at`. `Missing` on either side follows `on_missing`. Specificity counts it like `Cmp`.
- **Option sets** (data, like reply sets): a rule's response may name `options: <set>`; an **attach query**
  `options.<concept>` (e.g. `options.topic.<topic id>`) does it for lines the pack does not own (Morrowind INFOs), as
  `replies.<concept>` does. The set is queried `Ranked` on `option.<set>`: one winning rule per `slot`, at most
  `dialogue.options.max`, in rank order. A rule's `criteria` decide whether its option is **listed**; its new
  **`requires`** list (criteria in the same text form) decides whether it is **open**; `lock: Show | Hide` (default
  `Show`) decides whether an unmet option is shown locked or hidden. `check: <id>` makes it a check (below).
- **Offering:** script choices win: options from a set are offered only when the shown line asked for no script
  `Choice`. Each listed option becomes a `Choice { label, value, gate }` with `value` = slot order + 1 and
  `gate: Option<Gate { rule, check, lock }>`; script choices have `gate: None` (always `Open`).
- **`DialogueSession::options(db, facts, mem, now) -> Vec<(Choice, OptionState)>`**:

```rust
pub enum OptionState { Open, Locked { reqs: SmallVec<[Req; 2]>, failed: bool }, Hidden }
pub struct Req { pub fact: FactKey, pub op: CmpOp, pub need: f64, pub have: Option<f64> }  // have None = Missing
pub enum Lock { Show, Hide }
```

  `Locked.reqs` are the failing `requires` criteria (for `CmpFact`, `need` is the other fact's value); `failed` is set
  when a check's retry lock holds it (below). A locked `Hide` option is `Hidden`.
- **`choose` validates the state:** a `Locked` or `Hidden` value is refused (`DialogueError::Locked(value)`); a client
  never decides it (co-op: the host evaluates, CONTRIBUTING "Net-ready").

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
pub trait CheckRules {                // the adapter's formula (Morrowind: persuasion, DQ-43a)
    fn faces(&self, check: &Check) -> u32;                                  // die faces; Score: 1
    fn pass(&self, check: &Check, stat: f64, roll: u32) -> (bool, i32);    // outcome + margin
    fn salt(&self) -> u64 { 0 }                                             // per-game seed part, if the game has one
}
pub fn odds(rules: &dyn CheckRules, check: &Check, stat: f64) -> u32       // permille: passing faces * 1000 / faces
```

- **Framework default rules (`D20Rules`):** `faces` 20; `pass`: roll 1-20 (`roll + 1`), natural 20 passes, natural 1
  fails, else `roll + modifier >= dc` with `modifier = floor((stat - 10) / 2)` ([1]); margin = total - dc. `Score`:
  `faces` 1, passes iff `stat >= dc`, margin = stat - dc. An adapter replaces both by its own `CheckRules`.
- **Odds** are counted over every face with the same `pass` that resolves the try, so the shown number is the real
  one (DQ-43a's test calls both).
- **Roll:** `roll = splitmix64` folded over (salt `"CHECK"`, `rules.salt()`, the player's `PlayerKey`, the speaker's
  `ActorKey`, `fnv1a64(check id)`, the attempt index) modulo `faces`. No tick: reloading and trying again, even from a
  save made before the first try, gives the same roll (owner answer 6). Changed from the roadmap row's
  "first-attempt tick" for that reason. The attempt index counts this player's tries of this check with this speaker,
  so a reopened check rolls anew. A profile replaying a new game meets the same rolls unless the adapter gives a
  per-game salt (Morrowind: none; logged as a limit, not a bug).
- **Memory** (player scope, saved in `sf/dialogue` v1 as ordinary facts, no version bump: new keys, not a new field):
  `check.<id>.<speaker>.result` (1 pass, -1 fail), `.attempts`, `.stat_at` (the tested stat at the try), and per
  `OnChange` fact `.f<i>` (its value at the try). Written by a new `DialogueMemory::record_check` (the only write path
  besides rule `writes`).
- **Retry lock:** a passed check is spent (its option leaves the list, as `once`). A failed one is `Locked { failed:
  true }` until: `Never` (or `critical`): never; `Always`: next attempt at once; `OnChange`: the stat now `>` `.stat_at`,
  or any listed fact (an item count, a quest stage, a world fact) differs from its `.f<i>`. Evaluated in `options()`
  with the same reads as `CmpFact`.

### Outcomes and effects (DQ-41c)

- Picking a check option resolves it on the host, records it, then queries `check.<id>.pass` or `check.<id>.fail`
  (`Concept::Named`) with `event.margin` (new pre-interned event key) and `event.choice`; the winner's line is the
  NPC's answer (a `DialogueOutput::Line`, pack text through the adapter's text hook). An open option without a check
  queries its rule's `then` concept the same way.
- **Effects are data on the answering rule**: `RuleDef.effects: Vec<EffectDef>` become `DialogueOutput::Effect(
  DialogueEffect)` after the line, in order, applied by the host: `Disposition(i32)` (on the speaker toward the
  player), `Stat { key, delta }` (a `StatOp` through the stat owner), `Fact { key, value }` (a world or AI fact the host
  routes: Morrowind a global variable; `sf_ai` `AddFact` once the AI lane exposes it), `Gold(i64)`. Rules still never
  write outside `memory.*` themselves; the host applies effects (same split as result scripts). DQ-39c's pack
  `effects` map moves onto this form when DQ-41c lands.
- **Order of one pick:** record -> answer line -> effects -> `RuleFired` (memory writes, once) -> passive query (below)
  -> the new option list. Deterministic for replay.

### Passive interjections (DQ-41c)

- After each NPC line in a session, the host queries `passive.<concept>` (the line's concept: `passive.topic.<id>`,
  `passive.greeting`) `Ranked`, one winner per `slot` (the skill's stat id), at most `dialogue.passive.max` (2).
  Typical rule: criteria `player.stat.speechcraft >= 60`, `once: player`. Output `DialogueOutput::Interjection { skill,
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

- **Facts:** `player.stat.<id>` answers the player's attributes and skills by their stat ids (`MwSheets`, base +
  modifiers as the sheet shows them).
- **Showcase content** (`bevyrrowind/data/dialogue/checks.ron`, Modern only): option sets on a few talk-lab topics
  (one gate, one roll, one passive), their check records, answer lines and effects. Classic preset offers none (no
  preset exists yet: until then the pack is on, as DQ-39c's replies).
- **Persuasion (DQ-43a):** `MwPersuasionRules` implements `CheckRules` with `faces` 100 and `pass(roll) = roll <=
  target` from `persuasion_change`'s own branch (same GMSTs, same inputs), so Modern labels each attempt with its
  odds; the attempt itself still rolls `persuasion_roll` and applies OpenMW's outcome (retry `Always`, as Morrowind:
  every press is a paid attempt). Classic shows no odds.
- **Look (DQ-43b):** zones head, torso, legs, feet, hands; layers: clothing 1, armour 2, robe 3 (robe covers torso and
  legs); value = the item record's gold value mapped by `mw.look.attire_full_gold` (log scale, 100 at that value).

## Tunables

| Key | Default | Range | Unit | Net | Source |
|---|---|---|---|---|---|
| `dialogue.options.max` | 4 | 2-8 | count | Gameplay | Guess (Cyberpunk shows 2-5 options, [3] U) |
| `dialogue.passive.max` | 2 | 0-4 | count | Gameplay | Roadmap DQ-41c (`max 2`) |
| `mw.look.attire_full_gold` | 1000 | 50-50000 | gold | Gameplay | Guess (Morrowind fine clothes cost hundreds) |

`const`: `faces` of `D20Rules` (20, the d20 system's die, [1]), the d20 modifier formula, the seed salt, the concept
names `option.<set>`, `options.<concept>`, `check.<id>.pass/.fail`, `passive.<concept>`, the memory key layout.

## Tests

- **Exact (sf_rpg, DQ-41a):** `requires: ["player.stat.persuasion >= 40"]`: stat 35 -> `Locked{need 40, have 35}`,
  stat 40 -> `Open`; `lock: Hide` -> `Hidden`; `CmpFact(Gt, memory.player.c1.stat_at)` with stat 36 vs 35 -> `Open`,
  35 vs 35 -> `Locked`; `Missing` on either side per `on_missing`; `choose` of a locked value -> `DialogueError::Locked`;
  a script `Choice` pending -> no set options; slots capped at `dialogue.options.max` in rank order.
- **Exact (sf_rpg, DQ-41b):** same inputs, same roll; attempt, save memory, restore, retry -> same result and
  `Locked{failed}`; a try from a save made before the first try rolls the same; `OnChange`: stat +1 reopens, an
  unchanged stat does not, a listed item count change reopens; `Never` and `critical` never reopen; `Always` reopens
  at once; `D20Rules` odds exact for modifiers -2, 0, +3, +5, +9 vs dc 15 (nat 1 / nat 20 included); `Score` odds 0 or
  1000; the roll uses no RNG state outside the seed.
- **Exact (sf_rpg, DQ-41c):** a fail queries `check.x.fail` once with `event.margin` and emits exactly one
  `Effect(Fact)`; a pass queries `.pass`; effects follow the line in order; a passive rule fires only at stat >=
  threshold, once, at most 2 per line, and its output is an `Interjection` naming the skill.
- **Unit (sf_rpg_ui, DQ-42):** row text per state: open, locked with have/need, locked failed, check with odds band +
  percent, `critical` mark, interjection line.
- **Headless real install (mw_rpg_bevy, DQ-42b):** the talk-lab NPC's topic offers the showcase set: one `Locked`
  gate with the real stat, one check with odds, one passive at a high stat; a pick resolves and answers.
- **Real install exact (mw_rpg, DQ-43a):** for each attempt kind and a sweep of stats, the shown odds equal the count
  of rolls 0-99 for which `persuasion_change` succeeds; DQ-24a equivalence and the DQ-3 trace unchanged.
- **Exact (DQ-43b):** a robe over a shirt uses the robe; unequipping it shows the shirt the same tick; a bare zone is 0.

## Verification (owner)

**DJ-11 checks and gated options** in the `talk-lab` test level (scene `level-talk-lab`; keys on screen: one to raise
the tested skill by 5, one to reset the checks, each with a confirmation line). (1) Is it clear what a locked option
needs and what you have? (2) Do the odds next to a check feel honest after a few tries (reset between)? (3) After a
failure, does the option stay closed until you raise the skill, then reopen? (4) Is the skill's interjection readable
and clearly your own thought? One persuasion attempt with odds shown is part of the same visit.

## Slices

| ID | Deliverable + test | Crates / files | Depends |
|---|---|---|---|
| DQ-41a | `Test::CmpFact` + `@` text form; `RuleDef.requires`, `lock`, `check`, `options`; option sets (`option.<set>` Ranked, attach `options.<concept>`); `Choice.gate`; `OptionState`, `Req`; `DialogueSession::options()`; `choose` refuses locked. Exact tests above | `sf_rpg` (`rules/rule.rs`, `rules/mod.rs`, `dialogue.rs`, new `options.rs`) | DQ-23a, DQ-24b |
| DQ-41b | `CheckDef`, `Check`, `CheckMode`, `Retry`, `CheckRules`, `D20Rules`, `odds`, seeded roll, `DialogueMemory::record_check`, retry lock in `options()`. Exact tests above | `sf_rpg` (new `checks.rs`, `rules/memory.rs`) | DQ-41a, DQ-23b |
| DQ-41c | Check and option outcomes (`check.<id>.pass/.fail`, `event.margin`), `RuleDef.effects` -> `DialogueOutput::Effect`, passive interjections -> `DialogueOutput::Interjection`. Exact tests above | `sf_rpg` (`checks.rs`, `dialogue.rs`, `rules/facts.rs` event key) | DQ-41b, DQ-25a |
| DQ-42 | Option row view-model (have/need, odds band + percent, locked reason, failed, `critical` mark, interjection line) + the dialogue window's rows. Unit tests above | `sf_rpg_ui` (new `option_rows.rs`), `sf_ui_screens` (dialogue choices) | DQ-41c |
| DQ-42b | Morrowind host: `player.stat.<id>`, option sets and checks in the session (`CheckRules` = `D20Rules` for pack checks), effects applied, interjections shown; `data/dialogue/checks.ron` showcase; talk-lab keys (skill +5, reset checks); DJ-11 registered. Headless real install above | `mw_rpg` (`rules.rs`), `mw_rpg_bevy` (new `dialogue/checks.rs`), `bevyrrowind/data/dialogue/checks.ron`, `mw_exterior_bevy/src/level/talk_lab.rs` | DQ-42 |
| DQ-43a | `MwPersuasionRules: CheckRules`; Modern persuasion labels show odds. Real install exact above | `mw_rpg` (`persuasion.rs`), `mw_rpg_bevy` (`dialogue/persuasion.rs`) | DQ-41b, DQ-42b |
| DQ-43b | `player.look.*` (`LookRules`, outer layer per zone), Morrowind zones and layers. Exact tests above | `sf_rpg` (new `look.rs`), `mw_rpg` (`rules.rs`) | DQ-41a |
| later | karmic dice; checks on quick replies; opponent-side odds (KCD2 [5]); `bloody`/`groomed` sources | | AI, combat |
