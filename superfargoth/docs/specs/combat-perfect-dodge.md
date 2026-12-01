# Combat: perfect dodge (C26)

Status: spec (C26-S, reviewed C26-R, 2026-12-01). Lane roadmap `docs/roadmaps/combat.md` row C26 (build gated on owner check CB-1r,
decision 6, and on C3c's typed i-frames); review row "Perfect-dodge reward" in
`docs/research/gameplay-2026-11-30/combat-review.md`. The assist that widens it is built (C28a
`difficulty::perfect_dodge_ticks`, `combat-difficulty.md`).

## Goal

A dodge started at the last moment before a hit is rewarded: the framework **reports** that the evaded hit fell in the
first ticks of the dodge's i-frames, the **rules** grant the reward (stamina back, focus, a counter window). The player
sees a clear confirmation and can attack straight out of the dodge. Both views: the dodge move and its windows are the
same (combat.md "Views"; the first-person side dash is C18's presentation).

Reading of the row: "the last `perfect_dodge_s` of the window" is the last moment before the hit, i.e. the hit lands
within `perfect_dodge_s` of the dodge's i-frames opening (Bayonetta: "dodging an attack as close to getting hit by it
as possible", Prima Games Bayonetta 2 eGuide, search text: U). A hit late in the i-frames means the dodge came early.

Non-goals: slowing time (Bayonetta's Witch Time: a presentation and pacing feature, not in the row), a dedicated
counter move for Morrowind (no clip; content may add one, below), NPC perfect dodges (C6 decides NPC dodges; the rule is
the same for every fighter, the reward only matters where rules grant one).

## Canonical technique

A timing window on the evasion: the evade is judged at the impact against when the evasive action began; a hit inside
the early part of the invulnerable window is "perfect" and triggers a reward and a cue. Stellar Blade: after a
successful Perfect Dodge, a Heavy press counters, and the dodge grants Burst energy; skills and gear widen the window
(game8.co Stellar Blade perfect dodge, samurai-gamers "Perfect Dodge Tips and Guide", search text: U). Black Myth:
Wukong: a perfect dodge fills focus, a talent raises the gain, an item widens the window, and a frozen afterimage marks
it (videogamer "How to perfect dodge", sportskeeda, search text: U). No source read gives a window size in frames (U);
ours is a Guess.

## Reuse check

- **Bevy 0.20**: no combat layer. Ours, reused: the dodge's `IFrames` windows (`MoveSpec.iframes`, `iframes_at`), the
  `Evaded` branch of `resolve` (`sf_combat` step.rs), the rules seam, `Outcome.attacker` / `Vitals::apply`, the C28
  assist (`perfect_dodge_ticks`), the action layer's `Accept` / `Cancel` windows.
- **Crates**: `leafwing_abilities` (C24's survey: pools, charges, cooldowns; no evasion timing in its docs). Nothing to
  adopt for a window judged at impact.

## Industry comparison

| Game | Window | Reward | Source |
|---|---|---|---|
| Stellar Blade | last-moment dodge; widened by a skill (Reflex Boost) and gear | counter on Heavy; Burst energy | game8, samurai-gamers (U) |
| Black Myth: Wukong | "just before the attack hits", described as generous; an item widens it | focus; afterimage cue | videogamer, sportskeeda, Steam threads (U) |
| Bayonetta | as close to the hit as possible | Witch Time (slow-mo) | Prima eGuide, Bayonetta wiki (U) |
| Elden Ring, Morrowind / OpenMW | none (i-frames only; Morrowind none) | none | Classic rules: no i-frames, so never |

**Choices from it** (rules and defaults, no owner question):
1. **Judged at impact, from the i-frame window's start** (all three).
2. **Rewards**: a counter window for Light and Heavy (Stellar Blade's counter is a Heavy press; ours opens both, so the
   player keeps the attack they choose), focus (Wukong; C24's `combat.focus.gain_perfect_dodge`), and a stamina refund of part of the dodge's
   cost (the roadmap row; no reference read names one: our choice, Guess). No slow-mo.
3. **One reward per dodge**: an evaded sweep stays unspent and is tested again every tick it overlaps (step.rs
   `Evaded`: "the pair stays unspent"), so a dodge pays once, on the first evaded contact.
4. **Only `Dodge` moves**: i-frames of other moves (a skill, a getup) never count.

## Design

### Detection (`sf_combat` step, the `Evaded` branch of `resolve`)

When `iframes_at(t)` covers the hit, before returning: the defender's move is category `Dodge`, its covering window is
`[a, b)` (the first `iframes` entry with `a <= t < b` that covers the row's flags), and `FightState.perfect_spent` is
false. `t` is the defender's move clock this tick (`d.output.clock.1`, as `iframes_at` reads it) and `a` a window
start on that clock: `ClockTime`, 1000 units per tick at rate 1 (`sf_action` ids.rs), not ticks. Perfect when
`t - a < ClockTime::from_ticks(ticks)`, `ticks = perfect_dodge_ticks(base, assists, tuning)` (C28a; `base` from
`combat.dodge.perfect_s`, rounded to ticks: 0.13 s = 8; `assists` the defender's: `Unit` carries no assists today (`player` only),
so C26b adds `Unit.assists: Assists`, filled by the host from C28c's `CombatAssists`, default none for NPCs). The sword
sheet's rolls open their i-frames at 0.02 s and hold them 0.23-0.38 s (`sword_1h.ron`), so 0.13 s fits inside. Then:
`perfect_spent = true`, `rules.perfect_dodge(defender, attacker, dodge_cost)` → `Reward`, applied, and the event
`CombatEvent::Evaded { attacker, defender, hit, perfect: true }`. Every other evaded contact keeps `perfect: false`.
`perfect_spent` resets when a move starts (the step's `started` branch, with the swing).

### Rules (`CombatRules::perfect_dodge`)

The row names `Outcome.evaded_in_window`, but an evaded contact never reaches `resolve_contact` (the `Evaded` branch
returns first, so no `Outcome` exists): the report is `Evaded.perfect` and the grant is its own rules call.
`fn perfect_dodge(&self, defender: &Fighter, attacker: &Fighter, dodge_cost: f32) -> Reward`, with a default body
returning `Reward::NONE` (Classic: no i-frames, never called anyway). `Reward { defender: PoolDelta, counter: ClassSet,
counter_ticks: u32 }`. `StandardRules`: `PoolDelta { stamina: refund × dodge_cost, focus: gain_perfect_dodge (if the
defender has a focus pool; until C24b lands, no focus field: the stamina part only) }`, `counter: {Light, Heavy}`,
`counter_ticks` from `combat.dodge.counter_s`.

### Counter window (`sf_action` + host)

- `FightState.counter: Option<(ClassSet, Tick)>` (classes, last tick): set by the reward, cleared when it runs out or a
  move starts (the counter attack itself, or anything else).
- `Sense.counter: ClassSet` (per tick, not saved, as `Sense.refused`): the host fills it from `FightState.counter`.
  `sf_action`'s step ORs it into the running move's gates right after `gates_of(cur, state)` (step.rs item 3, before
  presses latch), as an extra `Accept(set)` + `Cancel(set)` for that tick; the `held` override (a `Physics` owner,
  seated) still empties `accept` after it. The combat step runs after the action step, so the window opens on the
  tick after the perfect contact. A Light or Heavy press then starts its move out of the dodge's recovery at once. The chooser then picks as usual (the Light
  opener with `from: [Any]`, or C3c's rolling attack ranked above it).
- `Entry.counter: bool` (default false): a rule that starts only while its class is in `Sense.counter`. Content may
  author a dedicated counter move this way (ranked above the openers); Morrowind ships none (no clip), so the normal
  attacks start.

### Presentation (`sf_combat_bevy`, game)

Today `sf_combat_bevy` drops `Evaded` (lib.rs, `CombatEvent::Evaded { .. } | CombatEvent::Missed { .. } => {}`):
C26c forwards `Evaded { perfect: true }` as a `PerfectDodge { who, attacker }` message (plain evades stay dropped).
The host shows the confirmation (a short cue the hit feel table can name,
C29, and in `level-sparring` the line's "perfect dodge" flash). Presentation never feeds gameplay.

Tunables (`def!` consts in `sf_combat::dodge`, tunables.md, all `Guess`):

| Key | Unit | Range | Default | Source |
|---|---|---|---|---|
| `combat.dodge.perfect_s` | s | 0.03-0.3 | 0.13 | Guess (no frame data read, U); the same as `combat.parry.window_s`, the other timing test |
| `combat.dodge.counter_s` | s | 0.1-1.5 | 0.5 | Guess |
| `combat.dodge.perfect_refund` | share of the dodge's stamina cost | 0-1 | 0.5 | Guess (the row's stamina refund) |
| `combat.focus.gain_perfect_dodge` | focus | 0-100 | 10 | Guess (Wukong: a perfect dodge gives "a little bit of focus", U); declared with C24b's focus tunables |

## Interfaces

`sf_action`: `Sense.counter`, `Entry.counter`. `sf_combat`: `CombatRules::perfect_dodge`, `Reward`,
`FightState.perfect_spent`, `FightState.counter`, `CombatEvent::Evaded.perfect`, tunables `combat.dodge.*`.
`sf_combat_bevy`: `Sense.counter` from `FightState.counter` (beside `Sense.refused`), `Unit.assists` from
`CombatAssists`, the `PerfectDodge` message. The new `Evaded` field breaks no match (the three test matches use `{ .. }`).

## Tests

- `sf_action` (C26a): with `Sense.counter = {Light}`, a Light press during a dodge's recovery (no authored cancel)
  starts the Light on that tick; with an empty set it waits for the sheet's cancel; a rule with `counter: true` starts
  only with its class in the set and outranks the opener.
- `sf_combat` (C26b), exact on a harness duel (rate-1 dodge, so one tick = `ClockTime::TICK`): a sweep reaching the
  dodger on the window's tick `ticks - 1` is perfect, on tick `ticks` is not; a sweep overlapping 5 ticks pays once (one `perfect: true`, then `false`); stamina after =
  before + 0.5 × the dodge cost; with `wide_dodge`, the edge moves to `a + 1.5 × ticks - 1` (C28a scaled); i-frames of a
  non-`Dodge` move never perfect; Classic never; the counter lasts exactly `counter_s` and a move start clears it.
- Game (C26c): reachability in the real content: the sword sheet's rolls carry `IFrames` windows that open within the
  first ticks, the `level-sparring` partner swings at the player, and the lab line shows the perfect flash.

## Owner check (CB-6b)

`level-sparring` (10:00, clear, camera `behind`, F to draw), standing in the partner's reach: it presses Light on
`mw_combat::SPARRING`'s schedule (`mw_player_bevy::dummy` `spar`). **Shift** tapped rolls (backsteps with no
direction; both are `Dodge` moves with i-frames); the line flashes "perfect dodge" on each one; Tab switches views. In
first person the roll is today's roll seen from the eyes (C18's side dash is not built); the timing is the same. Questions, in third AND first person:
1. Rolling through the partner's swing at the last moment: is there a clear sign it was a perfect dodge?
2. Right after it, does a light or heavy attack come out at once, with no wait for the roll to finish?
3. Rolling early (well before the swing lands): does it avoid the hit with no perfect sign?

## Review (C26-R, 2026-12-01)

Checked against `sf_combat` step.rs (`resolve`'s `Evaded` branch reads `iframes_at(d.output.clock.1)` and returns
before the rules; the evaded pair stays unspent, and `tests/combat.rs` logs one `Evaded` per overlapping tick; `Unit`
has `player`, no assists; the `started` branch resets the swing), sheet.rs (`iframes` as `(ClockTime, ClockTime,
HitMask)`), `sf_action` ids.rs (`ClockTime` 1000 per tick) and step.rs (`gates_of`, the `held` override, presses latch
on `g.accept`), difficulty.rs (`perfect_dodge_ticks(base: u32, ..)`), `sf_combat_bevy` lib.rs (drops `Evaded`) and
settings.rs (`CombatAssists`), `sword_1h.ron` (rolls and backstep, `iframes` from 0.02 s), `mw_player_bevy::dummy`
(the partner's Light schedule) and the CB-6 entry (Shift tap roll / backstep, Tab view). Fixed: windows are compared on
the move clock (`ClockTime`), not in ticks; `Evaded` is dropped by the shell today, so C26c adds a `PerfectDodge`
message; the counter's place in the action step (after `gates_of`, under the `held` override) and its one-tick delay;
the Heavy wording; the check's keys and its first-person caveat. No name clash for `Reward`. Sources unchanged (U).

## Build plan (all gated on CB-1r and C3c)

- **C26a** `sf_action`: `Sense.counter`, `Entry.counter`. Tests above.
- **C26b** `sf_combat`: detection, `perfect_dodge`, `Reward`, counter state, event field, tunables. Tests above.
- **C26c** `sf_combat_bevy` bridge, the lab's flash, CB-6b with its reachability test.
