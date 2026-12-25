# human-creator: shaping a person in character creation (branch `claude/after-human-creator`)

For the owner: nothing to see in the game yet. You chose way C (pick a person, mix in a second one, "Shape further"). Its rules and its data are
built and tested; the screen with its rows, the figure and the words are not, so New Game asks what it asked before.

**Works (tests only):** starting from a ready person, "a little like" a second one (40 % at first), moved sliders that a mix never takes away, a new
first person that starts afresh, every slider within its range; a creation step of kind `shape` in the flow's file; stand-in sliders on the made-up figure.
**Nobody has seen:** anything.

**Next, in this order, a commit each** (design: `superfargoth/docs/specs/human-creator.md`, "Design (way C)", "Built so far"):
1. **Screen** (`sf_ui_screens`): built. The host fills `ChargenBody::Rows { page, rows }` (another part's sliders: another `page`) and answers `ChargenIntent::Step`, `Slide`, `Press`
   (ignored in `mw_rpg_bevy` so far) with a new model: a choice's and a slider's `value` are its words, the slider itself has moved already.
2. **Host** (`mw_rpg_bevy/src/chargen_screen.rs`): `open` takes the step out always; it should only while `HumanSettings::enabled` is not on, and for the windows. `ChargenHost::shape` becomes a `Shaping`;
   `identity` and `follow_picks` read it. The book: `Book::from_records(&stats.db)`. The test records of `chargen_looks_tests.rs` (`db`) need `sf_human::measures::register_kinds`
   and `apply_default_records`; `chargen_screen_tests.rs` counts the steps of the shipped flow (7 and the list of counts).
3. **Figure** (`chargen_figure.rs`): `Human` in place of `Character`. **The stage draws only copies** (`sf_stage_bevy/src/stage.rs`, `Bodies::parts`: `StageCopy` meshes under the subject, made by
   `sf_character_bevy` for a character while `OnStage` is on its root). A `Human`'s meshes have none, so with `Human` alone the picture stays empty: the stage has to count
   them, or `sf_human_bevy` marks its meshes while `OnStage` is there. Settle this first; it is more than render layers.
   `stage` and `turn` ask for `CharacterBody`; a human has `HumanBody::root()`, new meshes at each build.
4. **Data:** the step after `sex`, words in `bevyrrowind.ftl` near `chargen-question-hair`, a row `inv.framing` for slot `chargen_<step>`, both wiki pages.

CHANGELOG line: none yet; nothing the player meets has changed.
