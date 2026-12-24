# Closed windows cost nothing (optimization pass, `mw_rpg_bevy`'s `Update`)

Plan from reading the code at 09caaf534; what is built is in the next section. Order: `PERF.md` on `claude/orders`, point 2. Wiki: `docs/wiki/engine/rpg-and-scripting.md`.
Goal: one condition per group instead of an early return in each system. Count the systems that run in an idle frame before and after.
Order of work: recharge, alchemy, self-repair, trade with service list, the shared answers, the dialogue chain last.

## Built (2026-12-24)
Recharge, alchemy, self-repair, trade, service list, spellmaking: sets in `window_work.rs` (`WindowWork`), conditions `at_work` (and `asked` in
`spellmaking.rs`) beside each window. Systems of the crate that run in an idle frame of `Update`, whole crate headless: 140 before, 135 recharge, 129 alchemy,
124 self-repair, 119 trade and list, 113 spellmaking. `dialogue/closed_windows_tests.rs` counts them and pins the frame of opening, answer and closing;
a new window adds its set and its number of systems to `members`.

**Left, in this order.** The tests for the first three are there and pass on the ungated code.
- Level up: `(host_level_up, apply_choice)`: a `LevelUpScreen`, `LevelUpScreenEvent`, `LevelUpChosen`.
- Rest: `(hours_line, host_rest)`: a `RestScreen`, `RestScreenEvent`. `(ask_rest, open_rest)`: `RestRequested`, `UseScreenAsked`, `RestOpen`, `rpg.script_uses.rest`,
  in the place of `resource_exists::<UiRegistryRes>`; the pause menu writes `RestOpen` after Input, so it is read a frame later as today.
  `apply_pending_rest` (exclusive; runs only without a `FadeTransition`, so not in the game): `RestPending`.
- Reading: `(request_reads, open_text)`: `UseApproved`, `ReadOpen`; `host_reading` by itself: `ReaderEvent`. Teaching (`teach`, `FixedUpdate`) not looked at.
- Then the shared answers and the dialogue chain, as below. `spellmaking::offer` stays: it carries a switch into `Rpg`.

## Bevy 0.20
- `and_then` / `or_else` short-circuit, `and_eager` / `or_eager` do not. `run_if` on a tuple is evaluated once, just before its first system.
- `on_message` has its own cursor: after a short-circuited `or_else` it can cause one run too many, never a lost message.
- Cheapest: one function per window that takes the session, the stack and all its `MessageReader`s and always reads them all. It can also replace the
  `ready` chains of `resource_exists`.

## Per window
| Window | Open while | Messages that open it too | Notes |
|---|---|---|---|
| Alchemy | `AlchemySession.open` or `ALCHEMY` on the stack | `UseScreenAsked`, `AlchemyOpen`, `AlchemyRequest` | a named set for `use_station`, `open_session`, `apply_requests`, `follow`, `refresh`: they sit in two `add`s |
| Self-repair | `RepairSession.open` or `SELF_REPAIR` | `RepairOpen`, `RepairRequest` | the same shape |
| Recharge | `session.gem` or `RECHARGE` | `RechargeOpen`, `SheetRowChosen`, `RechargeRequest`, `Recharged` | one chain of 5 behind `ready`: replace `ready` |
| Trade | an `OpenTrade` | `ServiceEventMessage` | `tell_vetoes`, `trade_events`, `close_trade`; a closing veto speaks after the session is gone |
| Service list | its list or screen | `ServiceEventMessage` | `(list_events, close_list)`, may share trade's condition; bodies not read |
| Spellmaking | `Rpg::making` or its screen | `SpellmakingRequest`, `ServiceEventMessage` | several order points; a test holds the order of `open` |
| Level up | a `LevelUpScreen` | `LevelUpScreenEvent`, `LevelUpChosen` | `(host_level_up, apply_choice)`; `track_ready` and `cue` drive the HUD mark: leave them |
| Rest | a `RestScreen` | `RestScreenEvent` | `(hours_line, host_rest)`; `ask_rest` also looks at `rpg.script_uses.rest`; `apply_pending_rest` is exclusive: `RestPending` |
| Reading | an `OpenText` | `UseApproved`, `ReadOpen` | |
| Dialogue chain (`dialogue.rs`) | `ActiveTalk`, or it was there at the last look | `DialogueRequestEvent` | below |

Shared answers: `forward` of alchemy, self-repair and spellmaking, `magic_window::pick`, `host_rest`, `host_reading`, `host_list`, `host_trade` only read what a
screen's Input wrote. One set, configured once: a screen on a layer other than the HUD, or `stack.0.version()` moved since the last look.
`follow` and `refresh` do not belong in it: a window pushed later in the frame would be filled one frame late. `host_trade` also requotes.

## Traps
- The condition reads **every** message type any system of the group reads, on every look, without a short circuit (`came(..) | came(..)`): a skipped system
  keeps its old place, and a message up to two frames old would reach the window that opens next.
- A condition that replaces a `ready` chain returns false **before** it reads while a resource is missing, or the messages handled today are lost.
- A condition is asked just before the group's first system: what is written later in the frame, between two members, is seen a frame later. So `forward` of
  alchemy and self-repair now runs after the group's first system (`use_station`, `open_session`), not only after Input.
- A `Local` that remembers "it was open" (`spellmaking_screen::follow`) needs one more run after the end, also when the session began in the last frame:
  the condition keeps its own last answer, not the state it saw.
- `ScheduleGraph::systems_in_set` (`schedule.graph()`) lists a set's systems; without Bevy's `debug` feature systems have no names.
- `SoulSettings` and `AlchemySettings` follow their tunables: a test switches the tunable, not the resource.
- `apply_requests` without a session must still consume its requests, or a stale `Close` hits the next session.
- `follow` closes a screen without a session and drops a session without its screen: always "session or screen".
- Dialogue chain, keep running: `sync_clock`, `sync_ai_runs`, `sync_overlay`, `script_lines::sync`, `count_deaths`, `show_events`, `send_stat_commands`, `send_ai_pushes`,
  `send_service_events`, `advance_sky`. `teach_spells` follows its queue, not the talk. `free_camera_lock`, `pause_player` and `end_closed_talk` run once more after the
  end (`every_dialogue_close_settles_the_talk_once_and_drops_both_roots`).
- Leave alone: open keys (character, journal, bag, map, magic), `map_ui.rs`, `chargen_screen.rs`, `quest_track`, `feel`. `note_new` reads `ItemsTaken` in play.
- Not read: the bodies in `inventory_ui.rs`, `service_list_screen.rs`, `travel.rs`, `wear_camera`, `stage_idle`, `chargen_figure`.
