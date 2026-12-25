# human-creator: shaping a person in character creation (branch `claude/after-human-creator`)

For the owner: nothing to look at yet. You chose way C (pick a person, mix in a second one, "Shape further"). With `character.human.enabled` on (off as shipped) the creation asks "Whose build is yours?"
after the sex, and what you make is kept and saved; but the figure in the middle still shows Morrowind's body, so you would shape blind. With it off New Game asks what it asked before.

**Works (tests only):** the step through the creation screen: a ready person, "a little like" a second one (40 % at first), sliders, the parts of "Shape further", back, confirm; the shape is in `PlayerIdentity::shape`.
The game's own look is no shape; a living character starts on "As you are"; the step is left out with the switch off and in the windows.
**Nobody has seen:** anything.

**Built:** 1. the screen's rows (`sf_ui_screens`); 2. the host (`mw_rpg_bevy/src/chargen_shape.rs`, called by `chargen_screen.rs`); 4. the step in `chargen.ron`, the words, the wiki row (not the framing row, see below).

**Next** (design: `superfargoth/docs/specs/human-creator.md`, "Design (way C)", "Built so far"):
3. **Figure** (`chargen_figure.rs`): `Human` in place of `Character`. **The stage draws only copies** (`sf_stage_bevy/src/stage.rs`, `Bodies::parts`: `StageCopy` meshes under the subject, made by
   `sf_character_bevy` for a character while `OnStage` is on its root). A `Human`'s meshes have none, so with `Human` alone the picture stays empty: the stage has to count
   them, or `sf_human_bevy` marks its meshes while `OnStage` is there. Settle this first; it is more than render layers.
   `stage` and `turn` ask for `CharacterBody`; a human has `HumanBody::root()`, new meshes at each build.
   With it: a row `inv.framing` for slot `chargen_person` (without one the whole body is framed). The shape to show: `ChargenHost::draft()`'s `shape`, empty for the game's own look (then `Character`, as now).
4. **`change_look`**: the same screen over a flow of its own, and a way to it in a test level.

**Found, not touched:** `cargo test -p mw_mods` fails in 17 tests on this branch: `framework/records/human_faces.ron` has the kind `sf.human.face_fit`, which `mw_mods` does not register.

CHANGELOG line: none yet; the switch is off and nothing the player meets has changed.
