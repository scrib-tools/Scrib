# Event sounds: locks, traps, chests, raised skills

Status 2026-12-25 (lane `sound`): slice 1 built, on in Morrowind (its own override); the owner heard the sounds on a page, not in the game. Part of [audio.md](audio.md). Switch `audio.event.enabled`; scene
`level-break-in`, panel row "Locks and chests are heard".

## Goal
What happens to a thing is heard at that thing: it is locked, a lock gives or holds, a trap goes off, a chest opens. A raised skill is
heard too. Which sound: a record.

## Industry comparison
Code opened on 2026-12-25.
| Who | What it does |
|---|---|
| [OpenMW](https://github.com/OpenMW/openmw/blob/99858b1769b656925caea11dd1bf436f8a8d650d/apps/openmw/mwclass/container.cpp) (also `mwclass/door.cpp`, `mwmechanics/security.cpp` there) | One sound for every locked door, one for every locked container; a try at a lock and at a trap each have a sound for success and one for failure; a sprung trap has the failure's. Names in the code |
| [Source SDK](https://github.com/ValveSoftware/source-sdk-2013/blob/20709ee115380dea9bdab5da70243262d25ae1dd/src/game/server/props.cpp) `CBasePropDoor` | "Locked" and "unlocked" per kind of door hardware from a data file, defaults for the rest, and one door may override both |
| [Daggerfall Unity](https://github.com/Interkarma/daggerfall-unity/blob/509126a07fef1810df23238afc29442627b01064/Assets/Scripts/Internal/DaggerfallActionDoor.cs) | Open, close, bash and picked lock, each a field of the door; dungeon doors open and close with others than house doors |

Ours: OpenMW's events; Source's order of lookup (this one, its kind, the default), as data.

## Reuse check
Bevy and the crates of audio.md "Backend" play sounds, none maps game events. In the engine already: the messages (`UseRefused`,
`LockAttempted`, `ContainerOpened`, `StatMessage`), cues (`sf.audio.cue`), `PlaySound`. Ideas only from the sources above.

## Owner
Page: `docs/reviews/sheet-event-sounds-2026-12-25.html`, not answered as such. 25 December 2026, 19:20, after listening to the page of sounds: "all the sounds seem very good. I think we can generally use both for diversity no?". So:
both sounds for what repeats, the first alone for a signal (a lock that opens), on in the game.

## Design
Record `sf.audio.event`, the id is the event: `cue` (on anything) and `on` (a word of the thing to a cue; `none` is silent). The host gives a
thing's words, the closest first: the id of its record, for a door the sound it opens with, then its kind (`door`, `container`). Events: `locked`, `opened`, `lock.opened`,
`lock.failed`, `lock.tool_broken`, `lock.impossible`, `lock.jammed`, `lock.forced`, `lock.struck`, `trap.disarmed`, `trap.sprung`,
`skill.raised` (not positional; several in one frame once).

## Slices
1. Records, lookup, the messages of the game, the original's sounds.
2. After the owner's answer: a door by its material (a surface word of its model), the laptop's second choices.
3. Not heard yet: a chest that closes (no message says so), a lock opened with its key (`LockChanged` alone).
