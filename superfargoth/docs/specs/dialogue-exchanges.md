# Exchanges and walking talks: living conversations (DQ-44)

Status: spec (DQ-44, 2026-12-01), reviewed DQ-44-REV 2026-12-01 (fixes under "Review"). Crates: `sf_rpg` (exchange runner,
hearing, walking session; Bevy-free), `sf_save_bevy` (`sf/walktalk`), `sf_rpg_ui` + `sf_ui_screens` (walking presenter),
`mw_rpg_bevy` (Morrowind host, exchange subtitles). Part of
`dialogue-rules.md` ("Exchanges" points here) and `dialogue-presentation.md` ("Walking" points here); split out for size,
as `dialogue-checks.md` was. Research: `docs/research/gameplay-2026-11-30/dialogue-beyond.md` §3 (sources [9]-[17] there,
not repeated); the walking pause is decided from the standard (lane roadmap section 7, 2026-11-30).

> **In one paragraph.** Two NPCs can hold a short **exchange**: one says a line, the other answers, chained by the same
> rule `then` that already chains barks, each line picked from the facts (weather, the hour, a deed, a rumour the AI really
> swapped). The player **overhears** it when near enough: each line is heard or missed by distance and line of sight, and a
> heard line can teach a topic or count as known. A **walking talk** is a normal conversation that keeps the gameplay camera
> while you walk beside the speaker: it **pauses** when you fall behind and resumes at the next line when you catch up; a
> fight or a crime still ends it with a remark. All of it is cosmetic for the world: nothing an NPC says changes the
> simulation; only what a player hears is remembered, per player.

## Goal (what the player sees)

- Two guards at a gate: "Ash storm again." / "Third this week. Stay inside tonight." Walking past at 8 m you read both
  lines as subtitles; from across the square, nothing. Arriving mid-way you catch only the end.
- Two dockworkers trade a rumour the town really knows ("They say the outlander robbed the Census office"): it names a
  deed that happened, because the line comes from an AI gossip swap, never from invented text (owner answer 7).
- A guide says "Follow me, I'll tell you about the mine on the way" and keeps talking as you walk; the camera stays yours,
  lines show as HUD subtitles, a choice shows as a small reply panel. Stop to loot a barrel and the guide pauses mid-story;
  catch up and the next line plays. Draw a weapon on a bandit and the talk ends with "Watch out!" (DQ-31a).

## Today (verified in code 2026-12-01)

- `BarkCue { speaker, concept, urgency, context, tick, follow_up }` has **one speaker**; `BarkQueue::run` resolves each cue
  against the nearest player within `barks.range_m` and queries with `listener: Holder::Player` (`sf_rpg/src/barks/mod.rs:37-49,
  383-391, 472`). A rule's `then` with `FollowWho::Listener` is **dropped** ("a bark's listener is a player, who never
  barks", `:482-490`); `FollowWho::Speaker` becomes a delayed follow-up cue that waits for a busy speaker (`gates`, `:439-454`).
  A busy speaker drops any non-follow-up cue, whatever its urgency; pre-emption only happens at the `max_concurrent` cap
  (`:414-423`). There is no `speaking(actor)` query (`playing` is private).
- `LineRef { topic, response }` is two record ids (`rules/rule.rs:175`): the text lives in the adapter's dialogue db
  (Morrowind INFO, or a pack's `labels` by response id: `bevyrrowind/base/dialogue/checks.ron`).
- Bark lines reach the screen as the game's toast subtitle (`mw_rpg_bevy/src/dialogue/barks.rs`, macros expanded, result
  script run); `sf_rpg_ui` has no Barks presenter yet (DQ-29a).
- Pre-interned `event.*` keys stop at `MARGIN = FactKey(10)` (`rules/facts.rs:248-265`); memory facts read as
  `memory.<scope>.<name>`, split at the first dot, so `memory.player.heard.x` is the name `heard.x` in the player scope
  (`facts.rs:399-403`).
- The game holds one open conversation, `Talk { session, speaker, .. }` (`mw_rpg_bevy/src/dialogue.rs:246-253`).
- `QueryCtx { player, speaker, speaker_base, listener: Option<Holder> }` and `Holder::{Player, Actor}` (`rules/facts.rs:132`,
  `ids.rs:11`): an NPC listener is already expressible; `listener.*` facts resolve through the adapter (`facts.rs:390`).
- `DialogueSession` holds `state`, `history`, `deadline`, `option_set` (`dialogue.rs:241-253`); every open session claims its
  speaker and `Conversations::blocks_save` refuses saves while any claim exists (`:573-608`). Sessions are not saved.
- DQ-31a: `interrupt(...)` ends a session, writes a `ResumeRecord { speaker, player, topic, history, ended_tick }` (not saved,
  `resume.window_s`) and cues `talk.interrupted` (`interrupt.rs:99-185`). The game's walk-away detector closes the window past
  `dialogue.interrupt.leave_range_m` (`mw_rpg_bevy/src/dialogue/walk_away.rs`).
- `DialogueEffect::{Disposition, Stat, Fact, Gold}` on rules (`rules/rule.rs:265-274`, DQ-41c). No topic-teaching effect.
- AI: NPC memory and gossip swaps (AI13/AI43, `ai-memory.md` "Gossip") are **not built on this branch** (`sf_ai/src` has no
  memory module); paired-slot chatter (AI42, `followers.md` "Remarks") is not built. Escort pace: `followers.md` "Escort"
  (`escort_wait_m`, `escort_resume_m`), spec only.

## Reuse check (CONTRIBUTING rule 0)

1. **Bevy 0.20:** nothing for dialogue (dialogue-rules.md "Reuse check" 1). The runner is Bevy-free; the host system is a
   thin call on the fixed tick, as the bark queue's.
2. **Crates:** the survey in dialogue-rules.md "Reuse check" 2 (Yarn Spinner, `bevy_fact_rule_event`, rule engines) holds: none
   chains rule queries across two speakers over our facts. Yarn Spinner stays the authored-scene tool (Stage 6); a scripted
   multi-speaker scene is a DQ-35 scene, not an exchange.
3. **Own:** ~300 lines in `sf_rpg::exchange` (runner, hearing) and ~200 in the session's walking mode, reusing `RuleDb::select`,
   `DialogueMemory`, `BarkQueue`'s per-actor line lock and DQ-31a's resume record. OpenMW: Morrowind has no NPC-to-NPC talk
   (research §3 "Missing" 5); Mudcrab has no dialogue.

## Industry comparison

| Technique | Industry | Ours | Verdict |
|---|---|---|---|
| A line's response triggers another character's answer; conversations from shared state, chosen among who is present | Valve L4D response rules, `then` (Ruskin; commentary [16]) | `ChatCue { a, b }`, chain through `then` with `who: Listener` swapping roles | **match** |
| Overheard banter between companions outside cutscenes, while travelling | BG3 banter [14] | exchanges heard by range and line of sight; walking talks | **match** |
| Interrupted banter resumes where it left off (Veilguard) vs lost (Inquisition) | Dragon Age [15] | walking `Pause` keeps the cursor; an ended talk's `ResumeRecord` keeps `next` | **match** (Veilguard) |
| Eavesdropping at a set probability; topic by salience of what the two know | Talk of the Town [9] | hearing by distance and LOS, no roll (same result on replay and for each co-op player); topic from AI's swap ranking (AI43 salience) | **differ**: deterministic hearing, same intent |
| NPCs tell you what they heard of your actions | ESO ambient dialogue [17] (excerpt) | gossip exchanges from real swaps; NPCs addressing the player about it is Stage 7 (DQ-48) | **match** (split) |
| Remembered relations shape what NPCs say and do | Watch Dogs: Legion [12] | relation and reputation facts are ordinary criteria of exchange rules (Stage 7 writes them) | **match** via facts |
| Gossip kept as a journal entry | Caves of Qud [13] | `memory.player.heard.*` here; the journal page is DQ-52 | **gap** until DQ-52 |
| Walk-and-talk with gameplay camera | (no shipped-game source read in the research run: RDR2, Witcher 3, Cyberpunk dropped as unsourced, research §8) | `SessionMode::Walking`, HUD subtitles, reply panel | design from BG3 travel banter [14] + Veilguard resume [15] |

## Design

### Exchange contract in: `ChatCue` (DQ-45a)

```rust
pub struct ChatCue {                       // sf_rpg::exchange; Message behind the `bevy` feature
    pub a: ActorKey,                       // opens: queries `concept` first
    pub b: ActorKey,                       // answers
    pub concept: RecordId,                 // `chat.<kind>`: chat.idle, chat.weather, chat.gossip, a pack's own
    pub context: SmallVec<[(FactKey, FactValue); 4]>,   // becomes `event.*` on every line of the chain
    pub tick: DialogueTick,
}
```

**Who sends it** (not this lane): AI42 paired-slot chatter (two actors served at the same paired slot), AI42b gossip swaps
(context `event.fact`, `event.teller`, `event.hops` from the swap record), and a scene or test key (the talk-lab). The
cue never changes the simulation: the gossip swap happens in AI whether or not a cue is sent or heard (tier-invariance,
ai-memory.md "Gossip"). A `chat.gossip*` cue whose context lacks `event.fact` or `event.teller` is dropped (truth gate:
the line can only present a swap that is happening; AI42b's test checks the fact is held by the speaker).

### The runner: `ExchangeRunner` (DQ-45a)

```rust
pub struct ExchangeId(pub u32);            // host counter, not saved (exchanges are not saved)
pub struct ExchangeLine {                  // out: one line, data, replicated to the players in `heard`
    pub exchange: ExchangeId, pub index: u8,
    pub speaker: ActorKey, pub listener: ActorKey,
    pub concept: RecordId, pub rule: RecordId, pub line: LineRef,
    pub duration_s: f32,                   // host-paced (below), the subtitle's time
    pub heard: SmallVec<[PlayerId; 4]>,    // who hears it (DQ-45b); empty = nobody, nothing replicated
    pub tick: DialogueTick,
}
pub trait ExchangeHost: BarkHost {         // BarkHost gives base records, positions, nearest player
    fn players_near(&self, pos: [f32; 3], range_m: f32) -> SmallVec<[(PlayerId, f32); 4]>;
    fn player_position(&self, player: PlayerId) -> Option<[f32; 3]>; // the ray's far end (DQ-45b)
    fn line_of_sight(&self, from: [f32; 3], to: [f32; 3]) -> bool;   // ear-height ray, the AI hearing seam
    fn line_timing(&self, line: &LineRef) -> LineTiming;            // LineRef is ids: the adapter has the text
    fn busy(&self, actor: ActorKey) -> bool;                         // `Conversations::holder(actor).is_some()`
}
pub struct LineTiming { pub voice_s: Option<f32>, pub chars: u32 }  // voice length when voiced; text length
pub struct ExchangeTick {
    pub lines: Vec<ExchangeLine>,
    pub learned: Vec<(PlayerId, DialogueEffect)>,   // `Learn` effects, first hearing only (DQ-45b)
    pub fired: Vec<RuleFired>, pub ended: Vec<ExchangeId>, pub queries: u32,
}
impl ExchangeRunner {
    pub fn push(&mut self, cue: ChatCue);
    pub fn run(&mut self, now, host: &dyn ExchangeHost, barks: &mut BarkQueue, facts, db, mem, budget) -> ExchangeTick;
    pub fn cancel(&mut self, actor: ActorKey);            // DQ-31a interrupt or a bark cut (`BarkTick.cut_held`)
    pub fn finished(&mut self, exchange: ExchangeId);     // presenter end report (optional, see pacing)
}
```

New pre-interned event keys (interned after `frame`, so existing `FactKey`s keep their index): `event.line` (12),
`event.overheard` (13), `event.fact` (14), `event.teller` (15), `event.hops` (16); the last three are filled by AI42b.

Per host tick:
1. **Admit** cues: drop past `exchanges.cue_ttl_s`; drop when no player is within `exchanges.run_range_m` of either
   partner (nobody could hear: no query spent); drop when `a == b`, either partner is gone, `busy`, or already in a
   running exchange. At most `exchanges.max_concurrent` exchanges run; extra cues wait inside their TTL, oldest first.
2. **Step** each running exchange whose next line is due: the step's speaker queries `Best` on `Named(concept)` with
   `QueryCtx { player: nearest player, speaker, speaker_base, listener: Some(Holder::Actor(partner)) }`, the cue context as
   `event.*` plus `event.line` (index) and `event.overheard` (1 if any player hears this line, below). Gates per line, as
   barks: `speaker.can_speak`; the speaker free in the bark queue (one line per actor, new `BarkQueue::speaking(actor)`). A
   busy speaker **delays** the line (never overlaps) up to `exchanges.wait_s`, then the exchange ends. No pick or no `line`
   ends it.
3. **Chain:** the winning rule's `then` is the next step: `who: Listener` swaps the roles (the partner answers),
   `who: Speaker` keeps them; due at line end + `then.delay` (or `exchanges.line_gap_s` when the delay is 0). No `then`, or
   `exchanges.max_lines` reached, ends the exchange.
4. **Line lock shared with barks:** an emitted line holds its speaker in the `BarkQueue` (new `BarkQueue::hold(actor,
   until_tick)`, a list beside `playing`, not counted against `barks.max_concurrent`). A held speaker is busy for an
   `Ambient` cue (dropped, or waits if a follow-up, as today). A cue of higher urgency on a held speaker, with
   `barks.preempt` on, cuts the hold and plays: the cut is reported in the new `BarkTick.cut_held` and the host calls
   `cancel` (the guard who sees a theft stops chatting). With `preempt` off it is busy as for any line.
5. **Budget:** at most `exchanges.max_queries_per_tick` queries and `exchanges.tick_budget_ms`; the rest wait a tick. Fires
   go to `DialogueMemory` as for barks (`once`, `cooldown` work on chat rules).
6. **Cancel** when a partner despawns, `can_speak` turns 0, a session claims either (`busy`), DQ-31a interrupts either,
   or the partners drift apart past `exchanges.apart_m`.

**Pacing (host, deterministic).** `duration_s` = `line_timing().voice_s` when voiced, else clamp(`exchanges.read_base_s`
+ `chars` / `exchanges.read_cps`, `exchanges.min_line_s`, `exchanges.max_line_s`). The host paces from this
number, never from a client's reading speed, so every client and a replay see the same timing; the presenter's `finished`
only frees the speaker early when a voice ends first.

**Content rules.** Chat rules are ordinary rules under `chat.*` concepts (data, `then` chains). Load errors: a `chat.*` rule
with `replies`, `options` or `check` (exchanges take no player input), with an effect other than `Learn` (below), or with
`once: Player` or a `memory.player.*` write (the query's player is only the nearest one, so player-scoped state would land
on an arbitrary player; per-player state is `record_heard`'s). World and speaker `once`, `cooldown` and writes are allowed
(an NPC remembering it said something).

### Overhearing (DQ-45b)

- **Per line, per player:** a player hears a line when its distance to the **line's speaker** is at most `exchanges.hear_m`,
  times `exchanges.occluded_mul` when `line_of_sight` from the speaker to the player is false. No roll. So at the edge a
  player hears the nearer partner and misses the farther; arriving mid-exchange misses the first lines (partial hearing).
  Two co-op players hear independently; `ExchangeLine.heard` lists them and only they get the subtitle.
- **What a heard line does:** if the rule DB reads `memory.player.heard.<rule id>` in some criterion (the builder scans
  memory criteria in the player scope whose name starts `heard.` and keeps the set: `RuleDb::heard_read(rule) -> bool`) or
  the rule carries a `Learn` effect, the host writes the name `heard.<rule id>` = 1 in the player's scope (no expiry) through
  the new `DialogueMemory::record_heard(player, rule, now) -> bool` (true the first time).
  The first time only, the rule's `Learn` effects go out for that player. Lines nobody reads write nothing, so ambient chatter
  never fills the memory caps (`dialogue.memory.max_entries`). No save change: these are ordinary memory facts (`sf/dialogue` v1).
- **`DialogueEffect::Learn(RecordId)`** (new variant, DQ-45b): the host teaches the topic or lead (Morrowind: `AddTopic`; the
  journal "heard" entry is DQ-52). Valid on `chat.*` rules and ordinary session rules. The game's exhaustive effect map
  (`mw_rpg_bevy/src/dialogue/checks.rs:125`, the only match on `DialogueEffect`) gets its `Learn` arm in the same slice, or
  the workspace stops compiling.
- **`event.overheard`** is a query fact so a line may change when someone listens ("Not here. Someone's listening."); it
  never changes what the exchange does to the world.

### Walking talks (DQ-46a)

```rust
pub enum SessionMode { Standard, Walking { pause_m: f32, resume_m: f32 } }   // on DialogueSession, set at open
pub enum WalkState { Playing, Paused { since: DialogueTick } }
pub struct WalkCursor {                     // the session's own line chain (no player input needed)
    pub next: Option<FollowUp>,             // next unplayed step (`then` of the last finished line)
    pub playing: Option<(RecordId, DialogueTick)>,   // rule + end tick of the line on screen
    pub due: DialogueTick, pub state: WalkState, pub played: u16,
}
impl DialogueSession {
    pub fn open_walking(db, rules, ctx, mode: SessionMode, first: Concept) -> (Self, Vec<DialogueOutput>);
    pub fn walk_tick(&mut self, now, dist_m: f32, db: &RuleDb, facts, mem) -> Vec<DialogueOutput>;  // host, per tick
    pub fn pause(&mut self, now); pub fn resume(&mut self, now);
}
```

- **Mode on the session, not the scene.** Who opens a walking talk: a rule response or script (`OpenWalking` host command,
  e.g. a guide's "follow me"), a DQ-35 scene's `mode` later. So DQ-46a needs no scene runner (drops the roadmap's DQ-35b
  dependency); when DQ-35b lands, its cursor drives `next` instead of a `then` chain.
- **Lines:** the NPC's lines are a rule chain from `first` (a `walk.<id>` concept), stepped like an exchange: the speaker
  queries, plays the line for its `duration_s` (pacing above), then the `then` step is due after `dialogue.walk.line_gap_s`.
  Lines become `ShownLine`s in `history` once finished. A line's `options` or a timed choice (`offer_choices_timed`, DQ-31b)
  shows in the reply panel; the chain waits on `Choosing` like any session.
- **Pause, not end:** `dist_m` (player to speaker, horizontal) above `pause_m` pauses (the playing line is cut and stays
  **unplayed**); back within `resume_m` (< `pause_m`, hysteresis) resumes at that line after `dialogue.walk.resume_delay_s`.
  A pause keeps the claim, history, cursor and `Choosing` state; a `Deadline` freezes (its `at_tick` moves by the pause's
  length on resume, so a timed choice never expires while the player cannot see it). The game's walk-away detector
  (`walk_away.rs`) must skip walking sessions (DQ-46b's host part; until then nothing in the game opens one); past `dialogue.walk.end_m`, another space, or paused longer than `dialogue.walk.pause_timeout_s` the talk ends
  as `Left` (DQ-31a) and its `ResumeRecord` gains `next: Option<FollowUp>`, so talking to the speaker again offers the rest.
- **Interrupt still ends:** combat, damage or a crime ends a walking talk exactly as a standing one (DQ-31a): session
  `Ended`, `talk.interrupted` cue, resume record with `next`. A pause never cues `talk.interrupted`.
- **One per player, beside the window's talk.** A player has at most one walking talk (a capacity, `const`); the game
  holds it beside its one `Talk` (`mw_rpg_bevy` `dialogue.rs:246`). Opening a `Standard` conversation with someone else
  pauses it (host `pause`, no distance involved); it resumes after that conversation ends, distance permitting.
- **Saves:** a walking talk never blocks saving (new `Conversations::claim_walking` records the mode per claim; `claim`
  stays as is; `blocks_save` counts only `Standard` claims): pausing for minutes must not lock saves. Open walking talks go into a **new section `sf/walktalk` v1**
  (`WalkSave { speaker, player: PlayerKey, pause_m, resume_m, history (≤ resume.history_lines), next, played }`, ages, no
  ticks), loaded **paused** (resumes when the player is within `resume_m`). A save without the section loads none; `sf/dialogue`
  is unchanged. A line playing at save time replays after load.
- **Topics while walking:** the topic list is not offered in walking mode: it is a window, and a walking talk has none by
  design (camera and controls stay the player's). The player's "talk" verb on the speaker switches the session to
  `Standard` (full window; the speaker holding still is the AI lane's, as for any conversation) and back to `Walking` on
  leaving the window if the cursor has steps left.

### Escort pace contract (DQ-46b, AI side)

While a walking session is open, the host exposes `WalkingTalks` (speaker -> player, paused flag; read-only resource). The AI
lane's `Escort`/`Follow` (followers.md, AI38) holds the speaker within `dialogue.walk.pace_range_m` of the player at the
player's pace and must wait (`escort_wait_m`) before the talk pauses: the consistency test asserts `escort_wait_m <
dialogue.walk.pause_m`. A mounted leader uses the same mode when travel's mount exists (distance between riders).

### Presentation (DQ-45c, DQ-46b)

- **Exchange lines:** the game shows `ExchangeLine`s the way it shows bark lines today (`mw_rpg_bevy/src/dialogue/barks.rs`:
  speaker name + subtitle toast, macros expanded), for `duration_s`, only for players in `heard` (DQ-45c). When `sf_rpg_ui`
  gains its Barks presenter (DQ-29a, not this loop) it takes both.
- **Walking presenter** (`PresenterKind::Walking`, DQ-46b): HUD subtitles (pager of dialogue-presentation.md "Pacing"),
  the reply panel of DQ-39 widgets for choices and option rows, no camera takeover, no HUD hide; a paused talk shows nothing
  (the subtitle clears; the last line stays in the log).

### Co-op and net

Host-only runner and walking cursor on the fixed tick; seeds as barks (tick + speaker). `ExchangeLine` replicates to players
in `heard`; walking lines to every player within `exchanges.hear_m` (owner answer 4: others see the lines, only the
claiming player chooses; the pause follows the claiming player's distance only). Hearing and `record_heard` are per player.

## Tunables

Prefix `exchanges.` / `dialogue.walk.`; Net G (gameplay, host) unless marked. A game sets defaults by base-mod record.

| Name | Default | Range | Unit | Source |
|---|---|---|---|---|
| `exchanges.max_concurrent` (preset) | 2 | 0-8 | count | Guess; Classic 0 (Morrowind has no exchanges) |
| `exchanges.run_range_m` | 30 | 5-100 | m | Guess (≤ `barks.range_m` 40: nobody nearer, no query) |
| `exchanges.hear_m` | 15 | 2-60 | m | Guess (ToTT eavesdrop is a probability [9]; ours a range) |
| `exchanges.occluded_mul` | 0.5 | 0-1 | ratio | Guess |
| `exchanges.apart_m` | 6 | 1-30 | m | Guess (= `dialogue.interrupt.leave_range_m`) |
| `exchanges.cue_ttl_s` / `wait_s` | 5 / 3 | 0.5-60 / 0-30 | s | Guess |
| `exchanges.line_gap_s` | 0.4 | 0-5 | s | Guess |
| `exchanges.max_lines` | 8 | 2-32 | count | Guess |
| `exchanges.read_cps` / `read_base_s` | 15 / 0.5 | 8-40 / 0-2 | chars/s / s | Guess (below Netflix 17 cps, dialogue-presentation.md `read.cps`) |
| `exchanges.min_line_s` / `max_line_s` | 1.5 / 8 | 0.5-5 / 3-20 | s | Guess |
| `exchanges.max_queries_per_tick` | 4 | 1-32 | count | Guess |
| `exchanges.tick_budget_ms` | 0.1 | 0.02-2 | ms | Guess (frame 8.3 ms; barks hold 0.2) |
| `dialogue.walk.pause_m` / `resume_m` | 12 / 6 | 3-40 / 1-30 | m | Guess (hysteresis as `escort_wait_m`/`escort_resume_m`) |
| `dialogue.walk.end_m` | 60 | 20-300 | m | Guess |
| `dialogue.walk.pause_timeout_s` | 300 | 10-3600 | s | Guess |
| `dialogue.walk.line_gap_s` / `resume_delay_s` | 1.0 / 0.5 | 0-10 / 0-5 | s | Guess |
| `dialogue.walk.pace_range_m` | 4 | 1-15 | m | Guess (AI38 escort test) |

`then` delays and chat rule cooldowns are content data. `const`: the section version, `ExchangeLine.heard` inline size.

## Tests (exact unless marked)

- **DQ-45a** (`sf_rpg/src/tests_exchange.rs`, synthetic rules `chat.t` -> `then Listener` x 3): a 4-line chain plays A, B, A,
  B with each line due at the previous end + gap (ticks asserted); B speaking a 2 s bark (< `wait_s`) delays its line to the
  bark's end, never overlapping; a 5 s bark (> `wait_s`) ends the exchange; despawning B mid-chain cancels with no further
  query; 10 cues at once: at most `max_concurrent` run, `queries` per tick ≤ `max_queries_per_tick`, the rest start as slots
  free; no player within `run_range_m` = no query; a `chat.gossip` cue without `event.fact` is dropped; `max_lines` stops a
  `then` loop; an `Ambient` bark cue on a held A is dropped, a `Reaction` cue cuts the hold (`cut_held` = A) and the exchange
  ends on `cancel`; held lines don't count against `barks.max_concurrent`; a `chat.*` rule with `replies`, a `Stat` effect
  or `once: Player` fails the load.
- **DQ-45b** (`tests_exchange.rs`): player at 8 m hears all 4 lines, at 30 m (inside `run_range_m`, so the exchange runs)
  none; A at 12 m and B at 18 m: only A's lines;
  occluded at 10 m: none (`hear_m` x 0.5); arriving after line 2: lines 3-4 only; a line heard twice writes
  `memory.player.heard.<rule>` once (`record_heard` true then false) and its `Learn` goes out once; a line nobody reads
  writes nothing; two players at 8 m and 30 m: only the first's memory and `heard`.
- **DQ-46a** (`tests_walking.rs`): walking session at 3 m plays its chain; 13 m pauses (line cut, `played` unchanged,
  history kept, no `talk.interrupted`); back at 5 m resumes with the cut line; 8 m (between resume and pause) stays paused
  (hysteresis); `interrupt(Combat)` ends it, cues `talk.interrupted` and the record's `next` is the unplayed step;
  `pause_timeout_s` ends as `Left` with `next`; a timed choice paused for 10 s expires 10 s later than unpaused; a host
  `pause` (another conversation opened) holds at 3 m until `resume`; `blocks_save` false with only a walking claim, true
  with a `Standard` one; `sf/walktalk` round trip of a
  paused talk (postcard, golden shape) loads paused and resumes at the same line; a save without the section loads none.
- **DQ-45c** (`mw_rpg_bevy`, headless real install, = DJ-16's reachability proof): the talk-lab NPCs from real records, the
  showcase chat rules loaded, the cue key's `ChatCue` produces 4 `ExchangeLine`s with a player at 8 m and none at 30 m.

## Verification (owner)

- **DJ-16 overheard exchange** (DQ-45c, talk-lab): press the cue key with two NPCs side by side. (1) Do the two take turns,
  with natural gaps and no overlap? (2) Standing close you read every line, from across the lab none? (3) Walking up
  mid-way you catch only the end?
- **DJ-12 walking talk** (DQ-46b, after AI38): a guide leads you around the lab. (1) Does the talk continue while you walk,
  with your camera? (2) Does it pause when you stop behind and pick up at the next line when you catch up? (3) Does drawing
  a weapon end it with a remark?

## Slices

| ID | Deliverable + test | Crates | Depends | Verify |
|---|---|---|---|---|
| DQ-45a | `ChatCue`, `ExchangeRunner`, `ExchangeLine`, `ExchangeTick`, `LineTiming`, event keys 12-16, `BarkQueue::hold`/`speaking`/`cut_held`, chat load checks. Tests DQ-45a | `sf_rpg` | DQ-25a, DQ-31a | `cargo test -p sf_rpg`; clippy `sf_rpg` + dependents |
| DQ-45b | Hearing per line, `record_heard`, `RuleDb::heard_read`, `DialogueEffect::Learn` (+ its arm in the game's effect map, `AddTopic`), `event.overheard`. Tests DQ-45b | `sf_rpg`, `mw_rpg_bevy` (one arm) | DQ-45a | `cargo test -p sf_rpg -p mw_rpg_bevy` |
| DQ-45c | Morrowind host: `ExchangeHost` over actors (rapier ear ray, `line_timing` from INFO/pack labels), runner system, exchange subtitles on the bark toast path, `bevyrrowind/base/dialogue/chat.ron` (2 showcase chains, labels), talk-lab cue key; DJ-16 registered | `mw_rpg_bevy`, `bevyrrowind` data, talk-lab level | DQ-45b | headless real install; DJ-16 |
| DQ-46a | `SessionMode::Walking`, `WalkCursor`, pause/resume (distance + host), deadline freeze, `ResumeRecord.next`, `claim_walking` + mode-aware `blocks_save`, `sf/walktalk` v1. Tests DQ-46a | `sf_rpg`, `sf_save_bevy` | DQ-31a | `cargo test -p sf_rpg -p sf_save_bevy` |
| DQ-46b | Walking presenter + escort contract (`WalkingTalks`) + game host (`OpenWalking`, walk-away skip, the walking talk beside `Talk`) | `sf_rpg_ui`, `sf_ui_screens`, `sf_ai`, `mw_rpg_bevy` | DQ-46a, DQ-29b, AI38 | not this lane until AI38 |

## Review (DQ-44-REV, 2026-12-01)

Checked against `sf_rpg` barks, interrupt, dialogue, rules and the game's dialogue host. Fixes: (1) line references in
"Today" corrected (`:472`, `:482-490`, `:439-454`); (2) a busy speaker drops every non-follow-up cue and pre-emption only
happens at the cap, so "a higher bark pre-empts the exchange" needed its own rule: holds live beside `playing`, an
`Ambient` cue drops, a higher one cuts the hold (`cut_held`); (3) `LineRef` is ids, so the host returns `LineTiming`
(voice or text length); (4) `ExchangeTick` named, with `learned`; (5) event keys 11-15 appended, not reordered;
(6) chat rules may not hold player-scoped `once` or writes (the query's player is only the nearest); (7) the `heard`
memory name and the builder scan made concrete; (8) `Learn` breaks the game's exhaustive effect match: DQ-45b carries
the arm; (9) there is no `sf_rpg_ui` Barks presenter: exchange subtitles go on the game's toast path in DQ-45c, so
DQ-45b is `sf_rpg` only; (10) an unsourced BG3 claim about topics dropped; (11) deadline freeze, one walking talk per
player beside the game's single `Talk`, host pause on another conversation, `claim_walking`; (12) the walk-away skip and
`OpenWalking` moved to DQ-46b's host part (nothing opens a walking talk before it); (13) tests made exact (bark lengths
against `wait_s`, the 30 m case inside `run_range_m`, hold/cut, deadline freeze).

## As built

- **DQ-45a (2026-12-01).** `sf_rpg::exchange`: `ChatCue`, `ExchangeRunner` (`push`, `run`, `cancel`, `exchange_of`),
  `ExchangeLine`, `ExchangeTick { lines, fired, ended, queries }`, `LineTiming`, `ExchangeHost: BarkHost`, `ExchangeParams`
  and the `exchanges.*` tunables (hearing ones wait for DQ-45b; `ExchangeLine.heard` and `ExchangeTick.learned` too).
  `BarkQueue::hold`/`speaking`, `BarkTick.cut_held`; `RuleError::Chat` (no effects at all until `Learn` exists). Event keys
  are **12-16**, not 11-15: `frame::SPEAKER_CAN_SPEAK` already held 11, and appending keeps every index. `finished` was
  not built: lines are paced from `LineTiming` alone. Admission runs before stepping, so a cue's first line plays the tick
  it starts; a `max_concurrent` of 0 runs none. Tests `sf_rpg/src/tests_exchange.rs` (16, exact).
- **DQ-45b (2026-12-01).** Hearing per line (`ExchangeParams::hearers`, tunables `exchanges.hear_m`, `occluded_mul`; the
  ray is cast only past the occluded range), `ExchangeLine.heard`, `ExchangeTick.learned`, `event.overheard` (0 or 1 on
  every line), `RuleDb::heard_read` (criteria and requires, both sides of a fact comparison), `HEARD_PREFIX`,
  `DialogueMemory::record_heard`, `DialogueEffect::Learn` (the only effect a `chat.*` rule may carry; the game's arm is
  `ResultEffect::AddTopic`). `ExchangeHost` gained `player_position` (the ray's far end: `players_near` gives distances
  only). Tests: 9 more in `tests_exchange.rs` + `mw_rpg_bevy` `learn_effect_is_add_topic`.
- **DQ-45c (2026-12-01).** Game host `mw_rpg_bevy::dialogue::exchanges`: `ExchangeSettings` (the `exchanges.*` tunables
  live, plus the game's `mw.exchanges.ear_height_m`), `run_exchanges` on `FixedUpdate` after `run_barks` (same queue,
  memory, tick), `ExchangeWorld` (host player only; the ray on `sf_physics_bevy::Physics` from the player's `WorldPos`
  anchor; `line_timing` text-only, Morrowind gives no voice length), toasts "Name: line" for the host player in `heard`,
  `Learn` through the game's effect map; `run_barks` cancels on `cut_held`. Pack `bevyrrowind/base/dialogue/chat.ron` (2 chains,
  `DialoguePack::builtin_chat`); talk lab: Fargoth + Hrisskar, key `0`. Tests: 3 in `exchanges_tests.rs` (real install).
- **DQ-46a (2026-12-01).** `sf_rpg::walk`: `SessionMode` (on the session; `DialogueSession` is `PartialEq` only now, the
  mode carries metres), `WalkState::Paused { since, host }` (a host pause is never resumed by distance nor timed out),
  `WalkCursor { next, playing, due, played }`, `WalkParams`/`WalkEnv`, `WalkTick { out, fired, change: Option<WalkChange>,
  queries }` (`Paused { cut }`, `Resumed`, `End`, `Done`: one per tick); `open_walking(ctx, pause_m, resume_m, first, now)` plays its first line on the first `walk_tick` (needs the
  rule DB). A line is history, `RunResult`, effects and memory fire only once finished, so a cut line replays exactly;
  `then.who` is ignored (the speaker says every line). End past `end_m`/timeout is `WalkChange::End(Left)` (host calls
  `interrupt`); chain out = goodbye + `Done`. `LinePacing` shared with exchanges. `Conversations::claim_walking`/`is_walking`
  (one per player, `DialogueError::WalkingTalkOpen`; `claim` on it turns it standing), `ResumeRecord.next`,
  `sf/walktalk` v1 (`WalkTalksSave`, `paused_age` in ticks; a pending choice is not saved: the talk reloads at its next
  step). Tests: 8 in `sf_rpg/src/tests_walking.rs`, 2 in `sf_save_bevy` `tests_dialogue.rs` + shape `sf.walktalk.v1`.

**Gossip aloud (AI42b, 2026-12-25).** `sf_ai_bevy::memory` makes the cue from a real swap (`AiNewsTold::cue`); `ExchangeLine::context` carries what
the cue was about, so a presenter can name who told it; `ExchangeRunner::partner_of` says whom somebody faces. The `exchanges.*` settings are the
engine's (`sf_ui_screens::talk_host::bind_exchanges`), used by both hosts. The sample's host is `sf_sample/src/chat.rs`; Morrowind sends no gossip yet.
