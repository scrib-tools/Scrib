# human-creator: shaping a person in character creation (branch `claude/after-human-creator`)

**For the owner, how to see it.** Open the console and type `set character.human.enabled true`. Then New Game (or, in a running game, `chargen screen` in the console).
After race and sex comes "Whose build is yours?". The first entry is the game's own look: the figure in the middle is Morrowind's body, as always. Choose one of the people: the figure becomes that person.
Mix in a second one, move sliders, open "Shape further": the figure changes with each move. Go back to the game's own look: Morrowind's body is back.

**What you will see is a stand-in:** a figure of square tubes in a shirt and trousers, standing still, until the real human model is converted. Do not judge its looks.

What to look for:
1. Does the figure follow a slider while you drag it, without going blank or blinking?
2. Does it change over to the person and back without an empty moment or two figures at once?
3. Does the bar that turns the figure turn the person too?
4. With "Shape further" on the face, does the picture come close to the head, and go back to the whole body for the body part?

**Works (tests only):** all of the above but the drawing itself: the figure is the person with the shape of the picks, a slider reaches it in the same frame, the switch off or the own look brings the
character back, nothing is left when the screen closes, the stage keeps the last picture until the next figure can be drawn. A living character who has a shape is shown with it.
**Nobody has seen:** anything of it, on any graphics card.

**Where:** `bevyrrowind/crates/mw_rpg_bevy/src/chargen_figure.rs`; who stands there and in what: `model` and `worn` in the step `person` of `bevyrrowind/base/records/chargen.ron`; the shots: `chargen_body`,
`chargen_person_face` in `records/inventory.ron`. When the real model is there, change `model` and `worn` (its garments are in `framework/human/wardrobe.ron`).

**Left out:** the steps "head" and "hair" still offer Morrowind's faces while a shaped person stands there, who does not show them (whole body, no error). The person has no idle animation.

**Found, not touched:** the test `the_shipped_chargen_step_people_and_words_fit_together` (`mw_rpg_bevy`) is red since `claude/after` was merged: the races for the human (`e9eb72d84`) brought sliders of a new
part, `proportions`, which "Shape further" does not offer. It needs `("proportions", "chargen-part-proportions")` in the step's `pages`, and words for the part and for its sliders.

**Next** (design: `superfargoth/docs/specs/human-creator.md`):
1. The part `proportions`, as above.
2. `change_look`: the same screen over a flow of its own, and a way to it in a test level.
3. The body in the world: whoever was shaped still walks around in Morrowind's body.

CHANGELOG line, once the owner has seen it: "Character creation shows the person you shape (switch `character.human.enabled`, off)."
