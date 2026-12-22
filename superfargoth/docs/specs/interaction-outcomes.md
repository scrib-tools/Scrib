# Interaction: what a use does, as data (`sf.interact.outcome`, IN49)

Part of [interaction.md](interaction.md); extends [interaction-data.md](interaction-data.md) (IN48). IN48 lets a file add a
verb to any object, but such a verb does nothing unless a script answers it. This spec gives a data verb its effect, so
that one more use on one more kind of object is a record and nothing else. (Design decided by the agents, owner to
confirm.)

## Today (code read 2026-12-22)

| Kind of object | What the player can do with it | Missing |
|---|---|---|
| Door, container | open, close, bash, pick, disarm | the reason of a refusal reaches the log only (`mw_interaction_bevy/src/report.rs`) |
| Lamp, candle, fire | snuff, relight, take, saved (IN19) | |
| Seat, bed, counter, lean spot | sit, lie, lean, sleep | |
| Loose item | take, read, carry, throw | |
| Crate, barrel, urn, sack | break, spill (IN1, IN38) | |
| Furniture | only an NPC moves it (IN6b) | the player |
| Activator | its script | everything without a script is inert |
| Lever, ladder, workstation | nothing: slot kinds are data only (`def.rs`) | the behaviour |
| Well, bell, instrument, basin | nothing | the behaviour |
| Any object's states (`ObjectStates`) | blobs written by the shell, read by no game | the game's save |

## Model

A record kind `sf.interact.outcome`, read by the shell's default step (after scripts and gates, on `UseApproved`):

| Field | Meaning |
|---|---|
| `verb` | the verb it answers |
| `match` | optional, as `sf.interact.bind` (`record`, `model`, `prefix`, `class`), or a def id; the most specific wins, none = every object with the verb |
| `needs` | list of `(tags, say)`: checked in the gate step over the object's state and user tags; the first that fails refuses the use with its reason `say`. `requires` on the verb still hides it instead |
| `adds`, `removes` | object states: a name with a time to live or until removed. States already feed `requires`, so toggles, cooldowns and "is empty now" need no other word |
| `sends` | verbs to run on linked objects (`sf.interact.link`) |
| `say`, `sound`, `clip`, `effect` | text key, sound, a short gesture, particles: names the host resolves |
| `noise` | loudness others hear, through the existing noise path |
| `gives`, `takes`, `stats` | item and amount, stat and amount: names the host resolves |
| `opens` | a screen of the host's (a station's menu) |

States and links are the framework's; everything else goes out as one message `UseOutcome` that the host carries out.
A name the host does not know is a logged data issue, never a crash. Every outcome must have something to notice: an
outcome with none of `say`, `sound`, `clip`, `effect`, `adds`, `removes`, `sends`, `opens` is a data issue.

`sf.interact.link`: `from` and `to` objects by name (a level object's name, or a placement), and which verb runs on `to`
when `from` runs which verb. The target's verb passes the same gates as a script's `Activate` and never runs scripts again.
A chain of links ends after a tunable number of steps.

## Slices

| Row | Deliverable |
|---|---|
| IN49a | records, compile and validation, gate, states, `UseOutcome`; made-up content in tests |
| IN49b | the game's host: states saved, refusals and `say` shown, sound, gesture, items and stats; a test level `touch-lab` |
| IN34 | links: levers, buttons, switches acting on doors, lights and any verb |
| IN42 (player part) | stations through `opens`, water, bells and instruments as records |
