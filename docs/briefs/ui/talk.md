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
