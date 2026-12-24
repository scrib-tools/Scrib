# D: a script's question gets its answer (first half of F-shrines-buttons)
Read, not compiled, 2026-12-23. **(I)** = inferred. OpenMW = 4e718b50. No game data here: script counts are not rechecked.
**Off limits:** `Cast`, `GetEffect`, diseases, spells: they wait for the magic lane's spec.

Short paths: `mw_script/`, `mw_rpg/`, `mw_rpg_bevy/` are `bevyrrowind/crates/<name>/src/`.

## Decisions
1. **Who asked.** `Asker { Global(String), Local(LocalKey) }` in `mw_rpg`. `ScriptHost::begin_run` / `begin_local_run`
   (`script_host.rs:225,231`) set it; `LocalKey` already covers placed objects and carried stacks (`mw_script/locals.rs`).
   `GameOp::MessageBox` gets `asker: Option<Asker>`. Dialogue results and the console (`runner.rs:309`, `Rpg::run_console`):
   `None`; `GetButtonPressed` there reads -1.
2. **Where the answer lives.** `ScriptQuestions` (new `mw_rpg/questions.rs`), a map by asker owned by `GlobalScripts` beside
   `uses` and lent to the host the same way (`with_uses`, `global_scripts.rs:481`). Per asker: `Asked` -> `Shown(box id)` ->
   `Answered(index)`. An answer counts only for the box id now `Shown`, so a click on an old box never answers a newer one.
   - Read: the index once, then the state is gone; every other state reads -1. A new question drops the old answer at once
     (OpenMW `messagebox.cpp:141`), also inside the run that asks.
   - Asker stopped, failed or gone: forget its state (as `uses.retain`, `global_scripts.rs:488`), but **leave the box up**: a
     script that shows "OK" and stops itself is normal. A parked object (left the region) keeps its state (`LocalScripts::has`).
   - Load, restart, leaving the world: everything is dropped, boxes too (4).
3. **Clock and scripts.** A box does not pause: only pausing screens stop the clock (`pause_menu.rs:430`), and
   `sf.message_box` is not one (`dialogue.rs:1497`, test `inventory_ui.rs:1099`). Controls do pause (`dialogue.rs:2291`). Scripts
   tick on with `MenuMode` 1; OpenMW runs them too (`engine.cpp:278`). So -1 = "not chosen yet, or nothing asked".
   - **Every-tick askers:** one box per asker. Same text and buttons still up: keep that box. Different: `withdraw` the old
     (`sf_ui/notify.rs:130`), show the new (OpenMW replaces too, `messagebox.cpp:135`). Never more boxes than askers.
4. **Saving.** Nothing prevents it: the gate knows fades, trips, death and "no game" (`mw_saves_bevy/lib.rs:798`,
   `teardown.rs`); no `can_save` is set. The script's "I asked" local is saved, so a load would read -1 for ever.
   - Refusing (OpenMW does, `WindowManager::isSavingAllowed`) also loses the save on quitting (`leave.rs` `barred` -> `refusal`):
     already rejected for forced greetings (`scripting-adapter.md:380`). Unsaved, a load cannot know what was asked.
   - **Do:** an own optional section `mw/questions` v1, copy of `mw_saves_bevy/greetings.rs`: open boxes with an asker (text,
     buttons) and unread answers. `mw/scripts` keeps its format; older saves lack the section and load as today. Registered
     after `scripts_section()`. A load asks again.
   - **Bug found (I):** a load clears the Modal layer (`close_menus`, `mw_saves_bevy/lib.rs:576`) but not the queue, and
     `sync_message_box` acts only on a queue change (`sf_ui_bevy/notify.rs:127`): the box stays drawn without keyboard or pad.
     `tear_down` (`teardown.rs:79`) clears neither. Slice 1 fixes both.
5. **Who stops being blocked.** Only scripts on things that are *not* activators: `blocked` skips `UseClass::Activator`
   (`global_scripts.rs:477`). An item whose only missing call was `GetButtonPressed` now takes its use over: question first,
   pick-up on its `Activate`. One that also needs `Cast` stays blocked; its log line names `Cast` instead.
   - **Shrines on activators are not blocked today.** `GetButtonPressed` reads 0 (`functions.rs:73`), the *first button*, on
     every tick, before the player chooses (I). This slice ends that.
   - After it, "yes" at such a shrine takes the offering and `Cast` does nothing (I; it likely already does). One line in
     `docs/bugs.md`; **do not send the owner to a shrine** until `Cast` runs.
6. **Two boxes.** The queue is first in, first out (`sf_ui/notify.rs:78`), each answer goes to its own asker by box id. OpenMW drops the first.
7. **Closing by key or pad.** Arrows/D-pad, Enter/South answer (`sf_ui_bevy/actions.rs:112-117`), focus on the first button. Back does nothing
   (`cancel: None`). Keep it for two or more buttons; for one button `show_events` calls `set_cancel(id, Some(0))`, as OpenMW's
   B button (`messagebox.cpp:463`). No new key.
8. **Generic part:** only `MessageBoxQueue::clear` / `MessageBoxes::clear` (drop all, bump the version). Askers stay in `mw_*`.

## Slices
**1. A load leaves no dead box** (framework + two calls). `sf_ui/notify.rs` `clear`; `sf_ui_bevy/notify.rs` wrapper; call in
`close_menus` and `tear_down`.
- `clearing_drops_every_box_and_changes_the_version` (copy `message_box_withdraw`, `sf_ui/tests_notify.rs:35`)
- `clearing_takes_the_box_off_the_screen` (copy `message_box_choice_flow`, `sf_ui_bevy/tests_text.rs`)

**2. The answer reaches its script** (one commit: half of it would unblock scripts that hang).
- `mw_script`: `Builtin::GetButtonPressed` (`ALL` 39 -> 40, `name`, `call`), `Host::button_pressed() -> Option<i32>` default
  `None`, **forwarded in `Scoped`** (`instances.rs:552`), else every script silently reads 0.
- `mw_rpg`: `questions.rs`; `asker` on the op; `ScriptHost::{with_questions, message_box, button_pressed}`; `RunHost` answers -1.
- `mw_rpg_bevy`: `GlobalScripts` owns it (`tick`, `load`, `restart`); `show_events` (`dialogue.rs:2243`) shows, merges or
  withdraws; new `take_answers` on `MessageBoxAnswer`, chained just before it. Put both in a new `dialogue/questions.rs`.

Tests (made-up records):
- `interp_tests.rs`: `get_button_pressed_asks_the_host` (copy the `Disable` test above `first_unbound_names...`).
- `tests_activation.rs` (copy `a_use_reads_one_once_and_the_default_waits_for_activate`): `an_answer_reads_once_then_minus_one`,
  `a_new_question_forgets_the_old_answer`, `a_result_script_reads_minus_one` (in `runner_tests.rs`, copy `message_box_formats_as_openmw`).
- New `dialogue/questions_tests.rs` (app as in `script_uses_tests.rs`): `each_asker_gets_its_own_answer` (a global, an object,
  a carried stack), `a_script_asking_every_tick_has_one_box`, `an_answer_to_a_replaced_box_is_nobodys`,
  `an_info_box_outlives_its_script`, `an_item_asks_before_it_is_taken`, `nothing_is_asked_after_a_load`.
- **Existing tests that use `GetButtonPressed` as "the missing call" must switch to another unbound one** (`Lock`):
  `tests_activation.rs:145-156`, `interp_tests.rs:741`, `script_uses_tests.rs` `dq_odd_gem`.

**3. A question survives a save.** `mw_saves_bevy/questions.rs`. Tests, copied from `greetings.rs`:
`an_open_question_is_asked_again_after_a_load`, `an_unread_answer_comes_back`, `the_first_version_still_reads`.

**Look:** a synthetic level with one asking lever and one asking item, not a shrine. Until slice 3 lands, saving under a
box can hang a script: do 2 and 3 back to back.

## What the old brief got wrong
- "A save cannot be made while the box is up": it can, by F5 (I) and autosave.
- "Reads the neutral value": that is 0, the first button, not "no answer".
- It implies shrines wait for their use: on activators they already have it.
- Its link `scripting-adapter.md:382` is now greetings text; the rule is at 324, the status row at 446.

## Open
- **Per instance is stricter than OpenMW's one global value:** a script reading an answer *another* script or a dialogue
  result asked for gets -1 for ever. Before slice 2, list on a real install every script that calls `GetButtonPressed`
  but shows no box with buttons itself. If there are any, the design needs a rule for them.
- The player can be hit while a box is up (3). OpenMW stops the world (`ui-adapter.md:248`): the owner's call.


## Added after the check (these settle the first open point and the shrines)
- **Answers without an asker** (results, console) and a script that reads `GetButtonPressed` but shows no box with buttons itself (known
  from its parsed calls): that script reads the last answer to an asker-less box, once. Everybody else reads only their own.
- **No "yes" for a script that cannot finish:** a script with another call that does not run (`GlobalScripts::missing`: a shrine's
  `Cast`) reads -1 always, logged once. The box shows, choosing does nothing, no offering is lost. The question is
  kept and saved: the first build that runs the call asks it again after a load. (Without that a script that asks only once would wait
  for ever.)


## Built (2026-12-24): slices 1, 2 and 3
- **State:** `mw_rpg/questions.rs` `ScriptQuestions`, in `GlobalScripts::questions` (`pub(super)`). `open()`: every question without an answer
  in the order asked (asker, text with names filled in, buttons, `heard`: its asker still runs); `answers()`: every unread one. `asker: None`
  is a dialogue result's or the console's. A script's question goes there in the tick itself, not through `Rpg`'s events.
- **For slice 3:** save `open()` where `heard`, and `answers()`; both also with `None`, or a script that waits for a result's answer hangs.
  Restore after `scripts_section()` (`GlobalScripts::load` and `restart` clear): `pose` per open question, the box comes in the same frame's
  `questions::show`; for answers a setter is missing. `close_menus` empties the box queue before the sections apply. `Asker` is serde
  already. A dialogue result's box waits among `Rpg`'s events until `show_events` of the same frame; `load` drops it there.
  Of one asker there can be two open for a moment, the box that is up and its replacement: save the last.
- **Rest:** a -1 lets the script sleep; `GlobalScripts::answer` moves the version (decided by the agents, owner to confirm).
- **Asked again in the frame of the click:** the same question keeps the answer, else a script asking in every tick would never hear one
  (decided by the agents, owner to confirm).
- **A script that does not run whole** reads -1 and its answer is thrown away, not kept for a later build; its question is, see the end
  (decided by the agents, owner to confirm).
- **A box with one button** also closes with Back, a result's too (decided by the agents, owner to confirm).
- **No test level:** no level carries an MWScript today (they come from content records and cells); it would need a new mechanism.

**Slice 3 (saving), as built:** `mw/questions` v1 = `QuestionsSave { open: [(asker or none, text, buttons)], answers: [(asker or none,
text, buttons, index)], kept: [(asker, text, buttons)] }` (`mw_saves_bevy/src/questions.rs`), left out when all are empty; damaged, it refuses the save as every section but the picture does.
- `GlobalScripts::{unanswered_questions, unread_answers, kept_questions, restore_questions}`. Restored: questions first, answers after (asking drops the
  asker's answer, and of nobody's two boxes one may be answered already).
- **Content changed:** an asker that no longer runs is dropped at the load, no box. A thing with another script than the saved one: its box
  may come up once, the new script does not hear it.
- Tests with real saves: `mw_saves_bevy/src/job_tests/questions.rs`.

## After the review of slices 1 to 3 (2026-12-24)
- Repaired: a script that asks once and does not run whole was left waiting for ever, even by a build that runs it. The question whose answer was
  thrown away is kept (`ScriptQuestions::kept`), one per asker, in `mw/questions` v1 (changed before it was merged anywhere). The first tick after a
  load asks it again if the script runs whole now (`ask_kept`); if not, it stays kept, without a box. A new question, a stop or another script drops it.
- Repaired: a script that does not run whole and asks in every tick before it reads is not shown again either (`asks_unheard`).
- Repaired: a box waits for the end of a fade (its first button answered to Enter behind the black of a load); a script that cannot finish and asks
  again while it reads -1 is not shown again as long as it asks in every tick (`ScriptQuestions::discard`, `end_tick`), or the player could never leave its box.
- Open, for `docs/bugs.md`: a placed item whose script asks and lets itself be taken in the same run hands its variables to the carried stack but not its
  question, so the stack waits for ever (`item_memory.rs`; whether a real script does so is not known). An older build keeps `mw/questions` unread and hands it
  on, so an old question can return after going back to it. A tick after the world was left could still pose a question over the main menu (suspected).

## Before `Cast` or another missing call is bound (review of d8f42fb39, confirmed in code, not run)
Kept questions are all asked at once in the first tick of the build that runs their scripts, wherever the player stands, also those of
scripts that ask on each use and need no second asking (several shrines). Do in `GlobalScripts::tick` at `ask_kept`, no change to the save:
ask only while the asker is live in the script region, and not for a script that asks on use (`OnActivate`).
