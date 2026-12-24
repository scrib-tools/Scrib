# `talk` (lane `screens`): handoff

**Built** (`sf_ui_screens/src/dialogue.rs`, `quiet/talk.css`, `sf_rpg_ui/src/dialogue.rs`): the talk fills the screen. Words at the left, the person in the
clear middle, what one can say at the right. Barter, travel, persuade ... are one line over the topics (left and right along it, up and down leave it).
Persuade opens a page where the topics stood; it stays open for the next try, its own word or Back closes it, another word leaves it. The odds stand
beside an attempt. While an answer is due only the answers are there. Topics heard before are quiet, new ones light.

**What was wrong:** a floating window; persuasion a black box over it; barter, persuasion and topics one list; the page closed after every try;
dead topics stayed under a question; goodbye a framed button in the list.

**Other games:** their pages could not be opened from the cloud (only GitHub answers), so nothing here claims to follow one. Read: OpenMW's
`openmw_dialogue_window.layout` (bar, one list, Goodbye). The layout is decided by the agents, owner to confirm.

**Asked of `menu`:** `kit::row`: its words stand letter under letter in the pictures (a text that may break anywhere, at its own width, is measured one letter wide).
Repair: the label's node with `flex_grow: 1.0, flex_basis: Val::Px(0.0)`. Done over it in `dialogue.rs` `row`; that helper goes when `kit::row` has it.
No headless size test sees this fault; the pictures do.

## Open
1. The bar of how much they like you is still off in the game (`ui.dialogue.standing`): persuading without it shows its effect only in words. The owner's choice.
2. Quick replies (`replies.rs` panel) are not looked at.
3. States of step 1 not drawn: no topics, fifty topics. The old look (theme `morrowind`) not drawn.
4. Whether the person really stands in the clear middle: needs the game, first and third person.

## State
In `claude/ui` since 25 December, about 04:30 Bangkok. Green here: all of `sf_ui_screens` (361) and the `dialogue` tests of `mw_rpg_bevy` (284), both after
the merge; the theme tests of `mw_boot_bevy` (36) and the `dialogue` tests of `sf_rpg_ui` (10), clippy of the three crates touched, before the last merge.
CI never ran. The pictures (three states of the talk, ten conditions each, theme quiet) were drawn before the last merge and name no fault. Nobody has played it.
**To try:** talk to anyone; in the level `talk-lab` the panel has the switch for the bar. Persuade: try twice in a row, then press Barter. By pad: up from the first topic, then left and right.
Named by the owner, closed: persuasion is apart from the topics. Barter and training have their own line here; their screens are lane `answers`.
**Next for this lane:** 2 and 3 under "Open", then the `kit::row` helper once `menu` has it.
