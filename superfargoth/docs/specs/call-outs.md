# What people and foes shout in a fight and on a search

Status 2026-12-25: slices 1 to 4 built, headless, seen and heard by nobody yet. Switch `ai.callouts.enabled` (off, in Morrowind too; on in the sample). Who said it, which words and how many at once is there already:
[dialogue-rules.md](dialogue-rules.md) "Barks". This spec adds **when**.

## Goal
One who hunts you says so: suspects something, loses you, finds you again, gives up, is hurt, sees a friend fall, brings a foe down. When, how
urgent, how likely and how often is a record; one more call-out needs a file. Never two at once in the same breath, never through a wall.

## Industry comparison
Code opened on 2026-12-25 at these commits. Blocked in this run: Orkin's chapter on the combat dialogue of F.E.A.R. (gameaipro.com, oreilly.com) and
kotaku.com, so nothing is claimed from them.

- **[Half-Life 2](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115380dea9bdab5da70243262d25ae1dd/src/game/server/hl2/npc_combine.cpp#L2570)** (Valve's own SDK), `hl2/npc_combine.cpp`: pain says something else above 0.9 and, once, below 0.25 of health,
  at most once a second (:2570-2593). Losing the enemy has a short and a long line (over 10 s unseen) and then keeps quiet 5 to 15 s; finding it again is high priority;
  "man down" for the squad, another line for the last one alive (:2660). [`ai_basenpc.cpp`](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115380dea9bdab5da70243262d25ae1dd/src/game/server/ai_basenpc.cpp#L10454):10454: one voice per squad: after a line the squad is silent for its
  length plus 1.5 to 2 s, unless a higher priority speaks.
- **[The Dark Mod](https://github.com/stgatilov/darkmod_src/blob/0684701ddaa826f81af7704367ab6bdb91b2461d/game/ai/States/SearchingState.cpp#L207)** (stealth, GPL): searching repeats a line between a shortest and a longest time (`SearchingState.cpp`:257), with other words in
  company; coming down from an alert has its own lines by how high it was and whether anything was found (`IdleState.cpp`:376-397). `Tasks/RepeatedBarkTask.cpp`:88: a repeated line waits for a fresh alert's; none under water.
- **[OpenMW](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwmechanics/aicombat.cpp#L689)**: Morrowind's own: `attack` by odds (`iVoiceAttackOdds`, `aicombat.cpp`:689), `flee` (:274, :353), `hit` when a follower is struck by a friend (`combat.cpp`:802) and as dying words
  (`actors.cpp`:1855). Nothing for losing, searching or a friend down.

| | Half-Life 2 | The Dark Mod | OpenMW | Ours |
|---|---|---|---|---|
| Lost, found again, gave up | yes | yes | no | yes |
| Hurt, by how badly | yes | not looked at | struck by a friend only | yes, `below` |
| Friend down | yes, anybody of the squad | not looked at | no | one who fights the same foe, within reach |
| One voice at a time | squad timer and priority | per person | per person | the bark queue: gap by speaker and by concept, cap, urgency |
| Which events, when | code | code | code | **a record** |

## Reuse check
- **Kept:** `BarkCue`, `BarkQueue`, `BarkUrgency` (`sf_rpg/src/barks`), the rules that pick the words, `bark.attack` and `bark.flee` (sent by `sf_ai_bevy` combat and flight).
- **Read, not doubled:** `AiAwareness` (bands), `AiHostilities`, `AiFightsOnSight`, `AiDamaged`, `CombatantDied`.
- **Missing:** the events above; a wall between speaker and listener in the queue; an engine host of the queue (today only Morrowind's, `mw_rpg_bevy/src/dialogue/barks.rs`); words over a head.
- No crate and no Bevy part does this.

## Owner
2026-12-25, the row's text in `NEXT.md`, whose direction the owner approved the same morning ("cram as many features (even the after v1) as possible"). The page
`docs/reviews/sheet-call-outs-2026-12-25.html`, answered 2026-12-25 from 18:00: **C (talkative)**; lines without a voice as subtitles: **yes**. The numbers are data, so every option is the same code.

## Design
**The record** `sf.ai.callout` (`sf_ai::callout::CalloutDef`): `on`, `say` (a concept; the rules pick the words), `urgency`, `after_s` (the state must last this long), `again_s` (the
same person, the same call-out), `chance`, `below` (Hurt: said when health falls through this share), `within_m` (FriendDown).

| `on` | When |
|---|---|
| `Suspects` | the target one is hostile to raised suspicion, not yet seen for certain |
| `Loses` | it was seen for certain and is now searched for |
| `Finds` | seen for certain again after a loss |
| `GivesUp` | suspicion or search ended without finding it (a foe that died or was called off: no) |
| `Hurt` | a blow took health and left one alive |
| `FriendDown` | someone died who fought the same foe; the nearest who still fights it says it |
| `FoeDown` | the one who brought the foe down |

First sight has none: `bark.attack` is that. Only who is hostile, or would fight on sight, speaks: a passer-by who glances at the player is silent.

**The rule** (`sf_ai/src/callout.rs`, no Bevy): `Watch` follows one person's band and says which call-out is due. **The system** (`sf_ai_bevy/src/callouts.rs`) feeds it on the fixed tick and
sends `BarkCue`s, chance from actor, record and tick, never a global die. Presentation of the game's state: nothing reads it back, nothing is saved. Off: the systems do not run.

**The wall:** the queue asks its host `BarkHost::muffled`; a muffled speaker is heard to `barks.range_m` × `barks.occluded_mul`. Default of the method: not muffled, so Morrowind's lines stay as they are until its host answers.

## Slices
1. The record, the rule, the system, the switch; headless.
2. **Built.** The wall in the queue: `BarkHost::muffled`, `barks.occluded_mul` (0.5; Morrowind's base mod says 1 until it was heard). `BarkSettings` and `bind_barks` are every game's (`sf_ui_screens::talk_host`).
3. **Built.** Words over a head: `sf_ui_bevy::over_heads` (`WordsOverHead`, styled as `#sf-words-over-head`, no clock of its own; the nodes are made in `Update`, else the sheet meets a node
   it has not read). The sample's host `sf_sample/src/shouts.rs` stamps each cue with its own tick, hears from head to head, shows a line as long as one reads it (`LinePacing`) and forgets all on a load.
   `records/callouts.ron`: option C, as in Morrowind below, plus an own word for a bad wound (`below`), more urgent than the cry at any blow; `FoeDown`, not in the option, at `chance: 0.0`. A record that no rule answers stops the start. `barks.speaker_gap_s` is 2 there: a search lasts a few seconds, and at 4 the one who
   lost you could not say it found you. Another body of the same one (a load) starts a new watch. Level `callouts`.
4. **Built.** Morrowind. The kind is registered and read with the other rows of what a fighter does by its record (`register_concern_kinds`, `load_concern_feeds`), so every host that
   loads those has it, live reload included. `base/records/callouts.ron`: `Hurt` says `bark.hit` and `Finds` `bark.attack`, Morrowind's own voices. `Suspects`, `Loses`, `GivesUp` and `FriendDown` have
   none: two lines each in `base/dialogue/callouts.ron`, NPCs only, shown as subtitles. "Again after 8 s" holds per person; `barks.speaker_gap_s` (4) and `barks.concept_gap_s` (6) stay above it.

## Open
A cry at any blow (`Hurt` without `below`) silences the more urgent word for a bad wound, a friend's fall or a find for `barks.speaker_gap_s`: the queue's gap and a line being
said do not look at the urgency (`BarkQueue::gates`, `sf_rpg/src/barks/mod.rs`). Seen in the sample on 2026-12-25, where "Ow!" left "That hurt badly!" out. Wanted: a more urgent cue cuts its own
speaker's lesser line. It changes every bark of every game, so it needs its own slice and tests.

## Not in it
Answers between fighters, calls that change what others do (a cry for help the AI hears), music.
