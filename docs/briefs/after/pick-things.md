# `claude/after-pick-things`: change a level from the console (lane solid, 2026-12-25)

**For the owner.** `cargo run -p sf_sample -- start`, open the console (backquote), click a wall or a crate, then `level.move 0 1 0`, `level.turn 45`,
`level.scale 2`, `level.copy`, `level.delete`, `level.undo`. `level.save mine` writes a level file and says where; `cargo run -p sf_sample -- <that file>` opens it.
Look for: the object goes, and one walks against it at its new place, no longer at the old one. In the Morrowind build these commands are not there yet.

**Built.** Crate `superfargoth/crates/sf_level_edit_bevy`: `LevelEdit` holds the level as it was changed, the object touched is taken down and built again,
alone, with its body (`LevelHost::place_one`). A game hands in `LevelEditHost` (the level that stands, the folder for saved ones, what it adds to an
object) and adds `LevelEditPlugin`; the sample does in `src/dev.rs`. Saved is a whole level file (`Level::to_text`): `repeat` is written out, comments are lost, a file
this run did not write is never written over. `sf_level_bevy::place::LevelPart` says which object an entity is.

**Limits, on purpose.** Refused: an object with an interaction def (doors, levers, things to use) and a held one. A navmesh is not built again. A loose object goes
from where the file put it, not from where it was pushed. What is selected has the console's box, not an outline of its shape (HOUSE-4).
The console's own `setpos` and `delete` still change the drawn thing only: its body stays.

**Tested,** Linux, headless: `sf_level` (46), `sf_level_bevy` (8) and `sf_level_edit_bevy` (6) whole; on the merge with `claude/after` again `sf_level_edit_bevy` and the
sample's `dev::` (11: a shipped level changed, saved, and the file opened). Clippy on these and `mw_exterior_bevy` clean. Not run: CI, hakari, deny (one new crate, no
new outside dependency), the other tests of the sample and the game. Nobody has seen it in a window.

**Next:**
1. The game: add `LevelEditPlugin` after the console in `mw_exterior_bevy/src/level.rs` `add`, with `built` = what `spawn` there does to each object (`mark`, `BodyVisual`; not
   the aims: such objects are refused), and a folder for the files. `mw_player_bevy/src/console_pick.rs` selects a level's object already: both pickers name the same entity.
2. BG-107: a click in the game does select since `console_pick.rs`; `docs/bugs.md` still has it open, nobody noted a try in the game.
3. Streamed things of Morrowind: their moves belong in a mod's records, not in a level file. Not looked into.
4. An outline of the shape instead of the box.

**Line for the CHANGELOG:** A level can be changed while one stands in it, from the console, and saved as a file (`level.` commands, in the sample).
