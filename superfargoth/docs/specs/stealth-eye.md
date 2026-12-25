# The sneak eye

One sign above the crosshair that tells a sneaking player how much others know. Part of [crime.md](crime.md) "Prompt and HUD"; the senses
are [ai.md](ai.md) "Perception and stimuli". Status 2026-12-25: four states, off in a game (`ui.stealth.enabled`), scenes
`level-sneak-eye` and `level-break-in`; nobody has seen it.

## Owner
- 2026-11-25 (`DECISIONS.md`): "stealth awareness UI = a Skyrim-style sneak eye (overall detection), no per-NPC markers over heads or
  off-screen wedges".
- That fixes the design, so there is no page. How "searched for" looks below is decided by the agents, owner to confirm (check SNK-1).

## Design
| State | When (the most aware of all who count) | The eye |
|---|---|---|
| Hidden | nobody is aware | shut, a quiet line |
| Caution | somebody looks or steps nearer (`Curious`, `Suspicious`) | half open, more with the level |
| Searched | somebody comes to look where they last placed the player (`Searching`) | further open, and the pupil looks from side to side |
| Detected | somebody knows where the player is (`Alerted`) | wide open, still |

- **Movement carries the new state**, colour only repeats it: beside the crosshair one sees movement without looking at it, and nobody has to
  tell two colours apart. With the player's reduced motion, or `ui.stealth.glance_s` at 0, the pupil rests at one side.
- `Searched` means somebody's awareness is in that band, on the way up (they come to look) or down (they lost the player). It is not a chase:
  a guard who sees the player is `Detected`.
- The eye opens a step at once and closes a step after `ui.stealth.hold_s`.
- The game writes `StealthEyeView`; `AwarenessBand::exposure` is the only table from band to state.

## Industry comparison
Read as code on 2026-12-25; the wikis and guides of Skyrim, Kingdom Come 2 and The Dark Mod were refused by this session's network, so nothing
here rests on them.
- **The Dark Mod**: searching is a state of its own between suspicious and fighting
  ([`AI.h:935`](https://github.com/stgatilov/darkmod_src/blob/0684701ddaa826f81af7704367ab6bdb91b2461d/game/ai/AI.h#L935),
  [`SearchingState.cpp`](https://github.com/stgatilov/darkmod_src/blob/0684701ddaa826f81af7704367ab6bdb91b2461d/game/ai/States/SearchingState.cpp): the watcher gets a place to search and calms down at
  a rate of its own). Its HUD shows only how well lit the player is, eased over time
  ([`Player.cpp:3391`](https://github.com/stgatilov/darkmod_src/blob/0684701ddaa826f81af7704367ab6bdb91b2461d/game/Player.cpp#L3391)). **Taken:** the state. **Differs:** we show it, since one eye
  stands in for reading every watcher.
- **Arx Fatalis** (released source): one icon, there only while the player is well hidden, brighter the better
  ([`Hud.cpp:1243`](https://github.com/arx/ArxLibertatis/blob/5b95e4c5ca9d583f1b11c085326979772645e0f3/src/gui/Hud.cpp#L1243)). **Differs:** no icon there means both "seen" and "searched for".
- **OpenMW**: the sneak icon shows while no one in range noticed the player
  ([`actors.cpp:2041`](https://github.com/OpenMW/openmw/blob/6b464b5f36209d6026e945d9b568a23cc26ffc90/apps/openmw/mwmechanics/actors.cpp#L2041)). Two states; the classic arm.

## Reuse check
- Bevy: nodes, `UiTransform` for the pupil (no new layout per frame). No crate has such a sign.
- Ours: the bands, hysteresis and the held search are `sf_ai` `perception.rs`; reduced motion is `sf_ui` `motion.rs`. Nothing new beside them.

## Tests
`sf_ai` `each_band_has_its_exposure`; `sf_ui_screens` `stealth_eye::tests` and `the_sneak_eye_is_there_only_while_sneaking_and_names_its_state`;
`mw_player_bevy` `sneak_use::tests`.
