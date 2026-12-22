# F: people come and talk to you (`ForceGreeting`; milestone 2, after F-use-scripts)

**Goal:** a script or a dialogue result opens the conversation with its person.
**Why (`next_fn.py`, `combatq.py`):** 49 scripts, 28 results. It frees the most quest scripts once the open briefs are in: 90 of 192 become 108
(text search, upper bound); then `Cast` 121, `GetButtonPressed` 129, `SayDone` 136.
**Already there:** `TalkRequest { speaker, player, cause: TalkCause::Activate }` opens the window as E does and answers "busy" with `TalkClosed`
(`mw_rpg_bevy/src/dialogue/talk_requests.rs:34`; a test at :192 uses that cause). Crime sends it for arrests.
**Change:** `Builtin::ForceGreeting` (`mw_script/src/interp.rs:46`, forward in `instances.rs:573`), `GameOp::ForceGreeting { target }` along the path of
`ShowMap`, sent as a `TalkRequest` once the current talk has closed (a result runs while its own window is open: keep it one request, not lost).
**Traps:** a script may call it every tick: one open request per person. Dead, hostile (B-377) or far unloaded people: nothing.
**Tests:** `mw_rpg_bevy` `talk_requests.rs`: a script's call opens the window once; called while talking, it opens after; a dead one never.
**Not verified:** nothing compiled; OpenMW's `OpForceGreeting` not opened (distance, range rules).
**Docs:** row DQ-9; wiki `engine/rpg-and-scripting.md`; ledger `dialogue-quests.md`.
