# `talk` (lane `screens`): handoff

**Built** (`sf_ui_screens/src/dialogue.rs`, `quiet/talk.css`, `sf_rpg_ui/src/dialogue.rs`): the talk fills the screen. Words at the left, the person in the
clear middle, what one can say at the right. Barter, travel, persuade ... are one line over the topics (left and right along it, up and down leave it).
Persuade opens a page where the topics stood; it stays open for the next try, its own word or Back closes it, another word leaves it. The odds stand
beside an attempt. While an answer is due only the answers are there. Topics heard before are quiet, new ones light.

**What was wrong:** a floating window; persuasion a black box over it; barter, persuasion and topics one list; the page closed after every try;
dead topics stayed under a question; goodbye a framed button in the list.

**Other games:** their pages could not be opened from the cloud (only GitHub answers), so nothing here claims to follow one. Read: OpenMW's
`openmw_dialogue_window.layout` (bar, one list, Goodbye). The layout is decided by the agents, owner to confirm.

**Asked of `menu`:** the words of `kit::row` stood letter under letter; mended there, the helper in `dialogue.rs` is gone.

**Second slice (quick replies, amounts).** The answers to a passer-by stand on one dark plate; they begin under each other; the time left is as wide as the plate and
no longer red as the health bar; after a pick the others step back, one out of reach is dead. A list that holds more than it shows has a thin mark at
its edge (`scroll_mark.rs`: `scroll_mark::spawn(commands, list, colors)`, for any scrolling list; for `menu`: a candidate for `kit::list`).
Drawn and without a fault: no topics, fifty topics, quick replies open and picked. "The last topic is cut by Goodbye" (seen in the game): not so in the pictures of fifty.

**Third slice, the camera ("the strip shows the player's back", seen in the game).** While one talks the camera shows the person talked to: in third person
beside the player's back, before their face, never through a wall; in first person the look settles on them (`camera.talk.*`, spec
dialogue-presentation.md "As built: the first shot"). On, because the coordination named the fault; one switch turns it off: `camera.talk.on`, on the
panel of `talk-lab`. All its numbers are guesses, nobody has seen it: check DJ-8a.

**Fourth slice (fifth round of the trial build: the back of a seated person's head).** Somebody who cannot turn to the player (a seat, work in hand)
is shown from where their face is, at most 50 degrees beside it (`camera.talk.face_deg`, a guess), on the player's side if there is room. Third person
only: in first person the player sees what stands before them. Tests on b772a87c4 + this: `sf_camera`, `sf_camera_bevy`, `mw_rpg_bevy`, `mw_player_bevy`, the talk camera's by name. Nobody has seen it.
**To try:** in third person talk to Arrille from behind his seat: his face, not his hair.

## Open
1. The bar of how much they like you is still off in the game (`ui.dialogue.standing`): persuading without it shows its effect only in words. The owner's choice.
2. In the old look (theme `morrowind`) an open Persuade has no mark of its own; the rest is drawn there and readable.
3. The new camera in the real game, first and third person (DJ-8a): small creatures, people who sit, narrow rooms, bystanders in between (it looks for walls only).
4. A very long single word in a quick reply is not broken, it runs out of the plate.

## State
In `claude/ui`, 2026-12-25 07:05 (Bangkok), nothing half done. New in this run: Barter, Travel, Persuade begin where the topics do (they stood 8 px left);
a test that the talk ends at its last line at both sides (red before: 99 px of nothing under fifty topics; the repair is `menu`'s, for all lists).
Green here on 9c630c435 + this: `sf_ui_screens` whole (421), `mw_boot_bevy` `ui_theme` (36), clippy of `sf_ui_screens`, the five talk screens drawn in ten states
without a fault. After the last merge (comments and docs only) the talk and list tests again. The talk camera's tests were not run again (nothing of it changed).
None of the ten red tests of the second full check is of this lane. Nobody has seen the camera.
2026-12-25 07:57: an attempt out of reach dims its odds with its name (`talk.css`). Run on 90750edcb: `sf_ui_screens` whole (427), `mw_boot_bevy` `ui_theme` (36),
content census; the seven talk and quick reply screens drawn without a fault. The merge after it (Escape menu's questions) was not tested again here.
The lane goes on with the row `haze`, slice HH-2, on `claude/after-haze`.
**To try:** quick replies: let a guard greet you, look at the plate under the words, press 1 to 3, or wait: it fades. The talk: talk to anyone; in the level `talk-lab` the panel has the switch for the bar. Persuade: try twice in a row, then press Barter. By pad: up from the first topic, then left and right.
Named by the owner, closed: persuasion is apart from the topics. Barter and training have their own line here; their screens are lane `answers`.
The camera: scene `level-talk-lab`, or anyone, in third person, on the persuasion page too.
**Next for this lane:** what DJ-8a finds; then the points under "Open".
