# Quick replies: answering an NPC who addresses you, without the dialogue window (DQ-39)

Status: spec (2026-12-01, DQ-39-S; reviewed DQ-39-REV, see "Review"). Lane roadmap `docs/roadmaps/dialogue-quests.md` row DQ-39 (owner 2026-11-25: quick
replies replace GTA's greet/antagonise button). Builds on `dialogue-rules.md` (`Ranked`, `slot`, `Response.replies`,
`then`, barks) and `dialogue-presentation.md` (`Deadline`, DQ-31b). Crates: `sf_rpg` (Bevy-free core), `sf_rpg_ui`
(view-model), `sf_ui_screens` (widget), `mw_rpg_bevy` + `bevyrrowind/base/dialogue/replies.ron` (Morrowind host and
content).

> **In short.** When an NPC's bark addresses the player (a greeting, "can I help you?", a guard's warning), the bark
> rule (or a `replies.<concept>` rule attached to that bark's concept) names a reply set. The host asks the rule database for the best reply per slot
> (`Ranked`, at most `dialogue.replies.max`), and the player sees 2-3 short replies under the subtitle with a shrinking
> bar, keeps walking, and taps one or lets the bar run out (= ignore; walking away is ignoring too). The pick fires its
> rule (memory writes, once, cooldown) and its `then` concept becomes the speaker's answer, chosen by the rule database
> from the speaker's facts (temperament once AI49 exists). A `ReplyResolved` event tells AI (leave or escalate, AI50) and
> the adapter (disposition, gold, open the dialogue window) what happened. One open offer per player; no window, no
> camera, no pause.

## Goal (what the player sees)

- A guard calls "What do you want?" as you pass. Under the subtitle: `1 Just passing through.`, `2 Mind your own
  business.`, `3 I'd like a word.`, with a thin bar. You keep moving.
- Tap 1: the guard nods it off ("Move along, then."). Tap 2: he answers coldly; his disposition drops. Tap 3: the dialogue
  window opens with him, as if you had activated him. Do nothing, or walk out of earshot: the bar runs out and he may
  mutter after you.
- Later, with AI rows: a guard warning about a drawn weapon offers "Sorry, putting it away" / "Make me"; a beggar
  offers "Here's a coin" (only shown if you have the gold) / "Not today". The outcome depends on the NPC's temperament.

## Today (verified in code 2026-12-01)

- `Response.replies: Option<RecordId>` and `RuleDef.replies` exist (`sf_rpg/src/rules/rule.rs:184`, `:299`); `Mode::Ranked
  { max }` picks one winner per `slot` (`rules/mod.rs:409`). Nothing reads `replies`: `BarkQueue::run` emits
  `BarkLine { speaker, listener, concept, rule, line, urgency, tick }` (`barks/mod.rs:63`) and drops it.
- `Deadline { at_tick, default }` exists on `DialogueSession` (DQ-31b) with `remaining`/`due`.
- `FollowWho::Listener` follow-ups are not handled by the bark queue (speaker only, `barks/mod.rs:445`).
- No game code loads `sf.dialogue.rule` records: the Morrowind rule DB holds only compiled INFOs (`mw_rpg::rules`).
  Built-in pack data follows the `mw_ai::lamp_rounds` pattern (`include_str!` of `bevyrrowind/data/...ron`).
- Morrowind greetings play as barks on `bark.greet` (DQ-25b, `mw_rpg_bevy/src/dialogue/barks.rs`).

## Reuse check (CONTRIBUTING rule 0)

1. **Bevy 0.20:** nothing for dialogue or timed prompts; the HUD widget uses `bevy_ui` like the bark subtitle.
2. **Crates:** Yarn Spinner has no built-in option timer; its docs ship a "Make Options Timeout" sample that does it in
   the presenter ([docs.yarnspinner.dev](https://docs.yarnspinner.dev/next/yarn-spinner-for-unity/samples/make-options-timeout),
   title only, U). Our own `Deadline` (DQ-31b) already does this on the host tick, which co-op needs.
3. **Ours:** the rule DB (`Ranked`, `slot`, memory, `then`) and the bark queue already carry every decision; DQ-39 adds
   one small host type (`ReplyOffers`), one event, a view-model and a widget. No new selection mechanism.

## Industry comparison

| Behaviour | Industry | Ours | Verdict |
|---|---|---|---|
| Social verbs outside a menu, player keeps moving | RDR2: hold L2 on an NPC, then Greet/Defuse or Antagonize on face buttons ([rdr2.org wiki](https://www.rdr2.org/wiki/nonplayable-characters-npcs/), U; [Twinfinite](https://twinfinite.net/guides/red-dead-redemption-2-talk-to-npcs-start-fight-how/), U); GTA 6 hold L2 to greet or antagonise (`gta6.md` §1) | HUD replies under the subtitle, no window, no camera, no pause | **match** |
| Defuse after a provocation, pay or refuse | RDR2 defuse or antagonize further (rdr2.org wiki, U); a stranger asks to be paid, refusing starts a fight (hands-on preview, [Alienware Arena](https://www.alienwarearena.com/ucf/show/1928428/boards/gaming-news/News/red-dead-redemption-2s-stranger-npc-encounters-can-take-unexpected-turns), search excerpt, U) | slots `defuse`, `pay`, `retort`; outcome concepts; `ReplyResolved` to AI | **match** |
| NPC addresses the player first ("can I help you?") then leaves or escalates by temperament | GTA 6 ladder notice -> verbal -> aggressive or leave, per-NPC temperament (`gta6.md` §1, IGN/Nelson) | the offer rides on the bark; escalation is AI50's ladder reading `ReplyResolved`; temperament AI49 | **match** once AI49/AI50 exist |
| Timed choice, timeout picks a default or nothing; NPCs react to how long you take | Cyberpunk 2077: timed prompts, expiry lets the scene proceed with a default or no answer ([PowerPyx, Playing for Time](https://www.powerpyx.com/cyberpunk-2077-playing-for-time-walkthrough/), forum reports; search excerpts, U); Mass Effect interrupts appear during a line with no text hint (`dialogue-beyond.md` [8]) | `Deadline` with default = ignore, `reply.<set>.ignored` lets the NPC react | **match** |
| Reputation colours the answer | RDR2: honourable players get praised when greeting (rdr2.org wiki, U) | outcome rules read `player.rep.*`, `speaker.disposition` like any rule | **match** |

## Design

### Where the reply set comes from

A `BarkLine` asks for replies when either its winning rule has `Response.replies = Some(set)` (authored barks) or,
when it has none, a `Best` query on `Named("replies.<line concept>")` (e.g. `replies.bark.greet`) with the line's
speaker and player picks a rule whose `replies` is the set. The second form lets a pack attach replies to lines it does
not own (Morrowind greetings are compiled INFOs) with plain rules: criteria on speaker class, disposition, crime; a
`cooldown` (scope `Speaker`, the pair) keeps an NPC the player has answered from asking every pass. The attach rule is fired into
memory with the pick (BG-129): an offer that ran out, was walked away from or was cancelled costs nothing and comes back
with the next greeting, held only by `dialogue.replies.gap_s`. One mechanism, mod-patchable by id.

`BarkLine` gains `replies: Option<RecordId>`, filled by the queue from the pick (the attach query runs in the reply host,
not in the queue, so the queue's budget is unchanged).

### Offer (`sf_rpg::replies`, host, Bevy-free)

```rust
pub const REPLY_IGNORE: i32 = -1;                       // the Deadline default
pub struct ReplyOption { pub value: i32 /* 0.. */, pub slot: RecordId, pub rule: RecordId, pub label: Option<LineRef> }
// The offer also keeps, host-side only, each option's `RuleIdx` and the query's `QueryCtx` (the pick's `RuleFired`
// needs both, `rules/memory.rs:89`); offers never outlive the loaded rule DB (not saved).
pub struct ReplyOffer { pub id: u32, pub speaker: ActorKey, pub player: PlayerId, pub set: RecordId,
                        pub urgency: BarkUrgency, pub options: SmallVec<[ReplyOption; 4]>, pub deadline: Deadline }
pub struct ReplyOffers { /* per player: Option<ReplyOffer>; last offer tick per player (gap); next id */ }   // Resource behind `bevy`
pub enum ReplyEnd { Picked(RecordId /* slot */), Ignored, Cancelled }
pub struct ReplyResolved { pub speaker: ActorKey, pub player: PlayerId, pub set: RecordId, pub rule: Option<RecordId>, pub end: ReplyEnd, pub tick: DialogueTick }  // Message
```

`ReplyOffers::offer(line, set, db, facts, mem, now, params)`:
1. Refused (no offer, the line still plays) when the player has a dialogue session open, or an open offer of equal or
   higher urgency, or the last offer to that player started less than `dialogue.replies.gap_s` ago, or the player is
   already farther than `dialogue.replies.leave_m` from the speaker (a greeting heard in passing).
2. Query `Ranked { max: dialogue.replies.max }` on `Named("reply.<set>")`, speaker = the line's speaker, player = its
   listener. Fewer than 1 winner: no offer. Winners become options `0..n` in rank order; `label` = the rule's `line`.
3. A lower-urgency open offer is replaced: it ends `Cancelled` (no outcome; a guard's warning outranks a greeting).
4. `deadline = Deadline { at_tick: now + dialogue.replies.window_s, default: REPLY_IGNORE }`.

The selection is pure; nothing fires until the player picks.

### Resolve

- **Pick** (`ReplyCommand::Pick { player, offer, value }`, input as a command, host-validated: offer id current, value
  offered): the picked rule's `RuleFired` goes to memory (once, cooldown, `memory.*` writes such as
  `memory.speaker.insulted`); its `then` (who = `Speaker`) becomes a `BarkCue { speaker, concept: then.concept,
  urgency: Reaction }` with `event.reply` = the slot id and `event.reason` = the set, delayed `then.delay`
  (`event.reply` joins the pre-interned event keys, `rules/facts.rs` `event`, so the emitter needs no table); the reserved
  outcome concept `talk.open` instead opens the dialogue window with that speaker (the session's normal open path).
  `ReplyResolved { end: Picked(slot), rule: Some(id) }`.
- **Too far to talk** (BG-153): a pick whose outcome is `talk.open` is refused while the speaker is farther than
  `dialogue.interrupt.leave_range_m`, where a conversation ends; the offer stays open and other replies still work. The row is muted
  meanwhile (`ReplyOption::too_far`).
- **Ignore:** on `deadline.at_tick`, or when player and speaker are farther apart than `dialogue.replies.leave_m`
  (walking away is ignoring, as Left ends a conversation; not the conversation's 6 m `leave_range_m`, since a bark may
  address the player from farther than that): a `BarkCue` on `reply.<set>.ignored` (urgency `Reaction`), and
  `ReplyResolved { end: Ignored, rule: None }`.
- **Cancel** (no outcome cue): the speaker can no longer speak (`speaker.can_speak = 0`, dead, gone), its line was cut
  by a more urgent bark of the same speaker, combat or a crime interrupt involves either (DQ-31a reasons), the player
  opens any dialogue session, or a higher-urgency offer replaced it. `ReplyResolved { end: Cancelled }`.
- **Effects beyond memory** belong to the adapter reading `ReplyResolved` (rule ids are stable): Morrowind maps reply
  rules to disposition and gold changes in `replies.ron` (see below). AI reads it for AI50 (leave, escalate). One writer
  per state, as in dialogue-rules.md "Rules".

Outcome lines are ordinary bark rules on the `then` concepts. Rules that should vary by temperament test
`speaker.temperament` (AI49) with `?pass` so they hold until AI49 lands; nothing in DQ-39 waits for it.

### Presentation (`sf_rpg_ui::replies` view-model, `sf_ui_screens` widget)

- Under the bark subtitle, bottom-centre: one row per option, `<key> <label>`, and one shrinking bar from
  `deadline.remaining(now)` over the offer's full window. A pick highlights its row for `ui.replies.confirm_s` before
  the panel closes (visible confirmation, CONTRIBUTING "Tests and visual checks"); ignore fades it.
- Look (2026-12-25, decided by the agents, owner to confirm): the rows stand on one dark plate, for the world behind may be light; the
  answers begin under each other whatever their keys are called; the bar is as wide as the plate; after a pick the others step back.
- Player control is never taken: no cursor, no camera, no pause (RDR2, GTA 6). Keys are keymap actions `reply_1` ..
  `reply_4` (rebindable) in their own input context `quick_replies`, live only while an offer is open, with
  `consume_input`, at a `ContextPriority` above on-foot and below the interaction list (`LIST_CONTEXT_PRIORITY`,
  `mw_controls_bevy/src/lib.rs:339`; precedent interaction-actions.md "Bindings"). Keyboard `1`-`4` (no on-foot
  binding uses digits today). Pad: D-pad left, up, right, down: every face button is taken on foot (Jump South, Sprint
  East, Use West, Inventory North, `mw_controls_bevy/src/lib.rs:186-193`), and RDR2 can use face buttons only because a
  held focus (L2) remaps them, which our left trigger (Guard) rules out. While an offer is open, toggle-view (DPadUp)
  and use-secondary (DPadRight) pause, at most `window_s`. No source for a keyboard standard: Guess, rebindable.
- Labels: `LineRef` resolved by the adapter's text hook. Morrowind: `replies.ron` carries the label text per rule id
  until string tables (DQ-37a) exist; then the label becomes a `LineId` and the table holds the text (named scaffold,
  removal path DQ-37a).
- Classic preset: no offers (Morrowind has none); the lines play as plain barks.

### Co-op, saves

Offers are per player (the line's listener), host-run on host ticks; the offer is replicated to that player only, other
players see only the subtitle. `ReplyCommand` is a client command. Offers are not saved (like sessions and bark lines); a
load starts with none. An open offer does not block saving.

### Morrowind content (`bevyrrowind/base/dialogue/replies.ron`)

```ron
(rules: [ /* RuleDef records: replies.bark.greet attachers, reply.<set> options, outcome lines */ ],
 labels: { "reply.guard.pass": "Just passing through.", ... },        // until DQ-37a
 effects: { "reply.guard.retort": (disposition: -5), "reply.beggar.pay": (gold: -5, to_speaker: true) })
```

Loaded at content load into the Morrowind rule DB: `MwRules::compile` (`mw_rpg/src/rules.rs:290`) builds the DB once
from INFOs, so it gains the pack's `RuleDef`s and the host tick rate and calls `RuleDbBuilder::insert_def` with its own
`KeyResolver` before `build()` (pack rules beside compiled INFOs, `PRIORITY_CONTENT`); an invalid rule fails the
load test. Sets shipped first, on greetings only (reachable today): `guard` (`speaker.class is guard`) and `common`
(everyone else, `speaker.disposition >= 30`). No merchant set: no fact says an NPC offers services (the Morrowind facts
answer `class`, `disposition`, not service flags, `mw_rpg/src/rules.rs:431-436`). Weapon warnings, beggars and hawkers
need AI cues (AI28 `WeaponDrawn`, AI50) and are added with those rows.

## Tunables

| Key | Default | Range | Unit | Net | Source |
|---|---|---|---|---|---|
| `dialogue.replies.max` (exists in dialogue-rules.md) | 3 | 2-4 | count | Gameplay | Owner (2026-11-25: 2-3) |
| `dialogue.replies.window_s` | 5 | 1.5-15 | s, host time | Gameplay | Guess (Cyberpunk timers "a few seconds", U) |
| `dialogue.replies.gap_s` | 20 | 0-300 | s | Gameplay | Guess (no offer spam on a crowded street) |
| `dialogue.replies.leave_m` | 15 | 4-40 | m | Gameplay | Guess (past a greeting's reach; under `barks.range_m` 40) |
| `ui.replies.confirm_s` | 0.4 | 0.1-1.5 | s | Local | Guess |

`const`: `REPLY_IGNORE`, the reserved concept names `reply.<set>`, `reply.<set>.ignored`, `replies.<concept>`,
`talk.open`, the 4-option capacity.

## Tests

- **Exact (sf_rpg):** an offer per slot in rank order, capped at `max`; attach query used only when the bark rule has no
  set, and fired with the pick (its cooldown holds the greeting after an answer, not after an ignored offer); refused when a session is open, during the gap, beyond
  `leave_m`, or under an equal/higher offer; a higher-urgency offer cancels
  the lower; pick fires memory and cues `then` with `event.reply`; `talk.open` asks the host to open a session, no cue;
  timeout on `at_tick` and not before = ignored cue; walking past range = ignored; each cancel reason ends without a
  cue; stale offer id or unoffered value refused.
- **Unit (sf_rpg_ui):** rows, keys, bar fraction, confirmation then close.
- **Headless real install (mw_rpg_bevy, skips without data):** `replies.ron` loads into the rule DB without error; a
  Seyda Neen guard's greeting (`bark.greet`) yields the `guard` set with 3 labelled options; a pick applies the mapped
  disposition change; `talk.open` opens his session. This is the reachability proof for the owner check.

## Verification (owner)

**DJ-15 quick replies** in the `talk-lab` test level (a guard, a merchant and a commoner from real records, noon, clear;
keys: one line on screen). (1) When an NPC greets you, do the replies appear under the line without stopping you? (2) Is
there enough time to read and pick? (3) Does each pick get a fitting answer, and "I'd like a word" open the window? (4)
Does ignoring or walking away feel natural?

## Slices

| ID | Deliverable + test | Crates / files | Depends |
|---|---|---|---|
| DQ-39a | `BarkLine.replies`; `sf_rpg::replies` (`ReplyOffers` offer/pick/expire/cancel, attach query, `ReplyResolved`, outcome cues, `talk.open`, attach rule fired with the pick); `event.reply` pre-interned; tunables. Exact tests above | `sf_rpg` (`barks/mod.rs`, new `replies.rs`) | DQ-25a, DQ-31b |
| DQ-39b | Reply panel view-model. Unit tests above | `sf_rpg_ui` (new `replies.rs`) | DQ-39a |
| DQ-39c | Morrowind host: `MwRules::compile` takes the pack `RuleDef`s, load `replies.ron` (rules, labels, effects), `quick_replies` input context, run offers on the bark tick, keymap actions, pick commands, effects, `talk.open`, leave range, cancels. Headless real-install tests above | `mw_rpg` (`rules.rs`), `mw_controls_bevy` (context + actions), `mw_rpg_bevy` (new `dialogue/replies.rs`), `bevyrrowind/base/dialogue/replies.ron` | DQ-39a, DQ-25b |
| DQ-39d | HUD widget (rows, bar, confirmation) + `talk-lab` level (if not built yet) + DJ-15 registered | `sf_ui_screens` (new file), `mw_rpg_bevy`, level files | DQ-39b, DQ-39c |
| later | weapon warning, beggar, hawker sets; temperament outcomes | pack data | AI28, AI49, AI50 (AI lane) |

## Review (DQ-39-REV, 2026-12-01)

Checked against `sf_rpg` and `mw_*` code and the sources. Fixed: (1) gamepad face buttons are all bound on foot
(`mw_controls_bevy/src/lib.rs:186-193`), so replies use the D-pad in a live-only `quick_replies` context; (2) the attach
rule was selected but never fired, so its cooldown would never count: fired on open (since BG-129 with the pick); (3) `event.reply` was no
pre-interned key, so the framework emitter could not fill it: added; (4) walking away used the conversation's 6 m
`leave_range_m`, which would ignore at once a greeting made from 8 m: own `dialogue.replies.leave_m`, and no offer
beyond it; (5) no Morrowind fact says an NPC offers services: merchant set dropped; (6) `MwRules::compile` builds the DB
once, so pack rules enter there (DQ-39c claims `mw_rpg/src/rules.rs`); (7) the RDR2 pay-or-refuse claim cited the wrong
page (now the hands-on preview), Cyberpunk now links its walkthrough. Confirmed as written: `rule.rs:184`/`:299`,
`mod.rs:409`, `barks/mod.rs:63`/`:445`, `Deadline` (DQ-31b), `open_dialogue` (`mw_rpg_bevy/src/dialogue.rs:1337`) for
`talk.open`, `speaker.class` ids lowercased by `RecordId::new` (`guard` matches), DJ-15 is the roadmap's ID.

## As built

- **DQ-39a (2026-12-01):** `sf_rpg::replies` (`replies.rs`, tests `tests_replies.rs`, 13 exact). `offer(line, host, db,
  facts, mem, now)` resolves the set itself (line's set, else the attach query) behind a `ReplyHost` (speaker base,
  distance, session open). The gap holds only offers of equal or lower urgency than the last one, so a warning right
  after a greeting still opens. `ReplyOffer.opened` gives the bar its full length; the outcome cue is due on its tick
  (`BarkQueue::push_later`); `tick` cancels on gone, `speaker.can_speak = 0` or a session the player opened.
- **A speaker who attacks (BG-377, 2026-12-23):** `ReplyHost::hostile(speaker, player)`: `offer` refuses (`Hostile`), `tick`
  cancels. The host runs `tick` before the tick's picks, so an offer that ends on a tick (the deadline too) takes no answer
  on it (decided by the agents, owner to confirm).
- **DQ-39b (2026-12-01):** `sf_rpg_ui::ReplyPanel` (`replies.rs`, 4 unit tests). Rows carry value, slot, action
  (`REPLY_ACTIONS`), the input layer's key name and the text hook's label (the slot id when it has none). `press` returns
  the `ReplyCommand` and highlights the row; `resolved` highlights a host-reported pick, fades an ignore and closes a
  cancel at once; `update(dt)` closes after `ui.replies.confirm_s` (the fade reuses it). `bar(now)` hides once picked.
- **DQ-39c (2026-12-01):** `mw_rpg::replies::PackReplies` reads `bevyrrowind/base/dialogue/replies.ron` (rules, `labels` =
  text of every pack line by response id, so outcome lines too, `effects` = disposition only until a gold set exists);
  `MwRules::compile_with` / `MwDialogue::from_records_with` add pack rules in the one INFO build; `Rpg::new_at(records,
  tick_hz)`. Host `mw_rpg_bevy::dialogue::replies` (fixed tick after the bark queue; keys `quick_replies/reply_1..4` in a
  context at `UI_CONTEXT_PRIORITY - 1`; `OpenTalk` -> the window). Bark subtitles fall back to pack text. Fix found
  here: a `then`/reply answer was dropped by its speaker's own gap or a busy speaker; `BarkCue.follow_up` now skips
  both gaps and waits within its TTL (sf_rpg barks). Not yet: Classic preset (no preset exists), interrupt cancels
  (DQ-31c). Tests: `mw_rpg` pack 2, `mw_rpg_bevy` synthetic + real install (Seyda Neen `chargen boat guard 1`).
- **DQ-39d (2026-12-01):** `sf_ui_screens::replies`: one panel node under each HUD root (bottom 4 %, under the toast
  column), rows `<glyph> <label>` (the keymap's glyph for `ReplyPanelView.context` + the row's action, live per device;
  the row's `key` as fallback), the bar's fill from `ReplyPanel::bar(view.now)`; touched only when what it shows changes;
  closed panels leave the view. Feed `mw_rpg_bevy::dialogue::reply_panel` (new panel per host offer, labels from the pack,
  ends forwarded, `ui.replies.confirm_s` live). Test level `talk-lab` (scene `level-talk-lab`), check DJ-15.
