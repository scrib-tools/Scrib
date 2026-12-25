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

**What the test scene still needs from the game** (`direction.md` 25th 17:50, finding 2; row `level-hosts-home`): `bevyrrowind/crates/mw_exterior_bevy/src/level/human.rs` takes its files through `mw_assets::SharedVfs`
and waits for the game's `exterior::WorldSetup`; `human_moves.rs` beside it cooks its clips with `mw_bake::anim` and `mw_bake::sources` and reloads on `mw_boot_bevy::hot_reload::DataChanged`. No code moved.

**Next** (design: `superfargoth/docs/specs/human-creator.md`):
1. `change_look`: the same screen over a flow of its own, and a way to it in a test level.
2. The body in the world: whoever was shaped still walks around in Morrowind's body.

CHANGELOG line, once the owner has seen it: "Character creation shows the person you shape (switch `character.human.enabled`, off)."

MERGED: claude/after-human-creator into claude/after (25 December). On the merged state: `mw_rpg_bevy` 852, `sf_human_bevy` 13 green, clippy of the touched crates clean; CI never ran, `cargo hakari` is not installed in the cloud (new edges: `mw_rpg_bevy` on `sf_human_bevy`, two dev-dependencies).

Checked again on `claude/after` (25 December, 18:35): at d261098e4 all of `mw_rpg_bevy` 856, `sf_human` 64, `sf_human_bevy` 13; at a69cd3764 in `mw_exterior_bevy` the tests named human, cloth and chargen (18), and the
cloth tests of `sf_cloth_world_bevy` and `sf_cloth_push_bevy` (3): green. `all_walk_on_the_ground_and_the_panel_makes_them_stand` needs the real clips: in the cloud first `git lfs pull -I 'bevyrrowind/assets/animation/quaternius/**'`.

Looked again at 18:55 (25 December), no code changed: nothing of this lane is outside `claude/after`. The red tests of `ci/after15` and `ci/b20c` and the clippy error of `ci/after17` (`first_start_tests.rs`:290) have their
repairs in `claude/after`; `ci/after19` holds them and was still running. At dbd74e72a the design, tunables, content and wiki checks are green; nothing was compiled in this run. `change_look` is not begun: no new slice tonight (`direction.md` 17:50).

**Repaired at 20:05 (25 December): the names in "Whose build is yours?" on a small screen.** At 1280x720 the name between the two arrows had 58 px at normal text size ("Nobody" stood as "Nobo" over "dy") and
20 px at the largest (one letter a line). It was not the arrows' words, as `pad-all.md` had it: the name only ever got half of its row. With too little room the arrows and the name now go on a line below the words, as in
Options (`chargen_rows.rs` `CHOICE_HALF`); at 1920x1080 and normal size nothing should move. Test: `mw_boot_bevy` `a_choice_of_the_creation_keeps_its_words_whole`; its two lines in the list of known faults are gone. Nobody has seen it on a screen.
Green with it (on `claude/after` of 19:43): all of `mw_boot_bevy` (99) and `sf_ui_screens` (493 and 8), clippy of both with all targets, the design, tunables, content and wiki checks. CI never ran.
**NOT in `claude/after` and not in tonight's `main`:** it was green at 20:16, the last cut was at 20:12. It merges with `claude/after` 0755685d7 without a conflict. Next step: merge `claude/after-human-creator` into `claude/after` (commit 27e3643d7 is the repair).
