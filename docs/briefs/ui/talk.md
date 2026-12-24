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

## Open
1. The bar of how much they like you is still off in the game (`ui.dialogue.standing`): persuading without it shows its effect only in words. The owner's choice.
2. The old look (theme `morrowind`) not drawn.
3. The new camera in the real game, first and third person (DJ-8a): small creatures, people who sit, narrow rooms, bystanders in between (it looks for walls only).
4. A very long single word in a quick reply is not broken, it runs out of the plate.
5. The wheel can scroll a list of `kit::row` past its last row into nothing: Bevy counts a text that may break inside a word (`breaks_words`) far taller than it is
   (`ComputedNode::content_size`, 410 px for rows of 160). Found while drawing the mark, which measures the rows themselves. Of all lists, so for `menu`.

## State
In `claude/ui`: the talk, the quick replies, and since 06:35 Bangkok the camera. Green here on the merge before the character sheet (after it only compiled):
clippy of `sf_camera(_bevy)`, `mw_player_bevy`, `mw_rpg_bevy`; `tests_talk`, the dialogue, clip and idle tests of `sf_ui_screens`, `talk_camera` and
`dialogue::tests`. One merge earlier: `talk_lab`, `tests_zoom`. The catalog's test: two merges earlier. CI never ran on it. Nobody has seen the camera.
Seen on the way, not mine: `node tools/content-census.mjs --check` (a CI check) is red in `claude/ui`: four sound names in `sf_ui_screens/src/feel.rs:20-23`, for `menu`.
**To try:** quick replies: let a guard greet you, look at the plate under the words, press 1 to 3, or wait: it fades. The talk: talk to anyone; in the level `talk-lab` the panel has the switch for the bar. Persuade: try twice in a row, then press Barter. By pad: up from the first topic, then left and right.
Named by the owner, closed: persuasion is apart from the topics. Barter and training have their own line here; their screens are lane `answers`.
The camera: scene `level-talk-lab`, or anyone, in third person, on the persuasion page too.
**Next for this lane:** what DJ-8a finds; then the points under "Open".
