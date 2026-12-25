# `claude/after-pick-things`: change a level from the console (lane solid, 2026-12-25)

**State: a draft, never compiled.** `superfargoth/crates/sf_level_bevy/src/edit.rs` is not named in `lib.rs`, so the branch builds as its base does
(`claude/after-dev-panel` 6d9dee76d, which holds `claude/after-hosts`). No command, no test, nothing to try yet. The branch is free for any lane.

**Found by reading:**
- A click in the game does select since `mw_player_bevy/src/console_pick.rs` (actors, streamed things, a level's own objects). BG-107 still stands as open in `docs/bugs.md`; nobody noted a try in the game.
- In the sample a click can meet nothing: `render_mesh` (`sf_level_bevy/src/place.rs`) keeps its meshes for rendering only, and the sample registers no picker.
- The selection is shown as a box (`sf_console_bevy/src/overlay/select.rs` `draw_selection_box`); the outline of the shape (HOUSE-4) is not begun.
- `setpos` and `delete` of the console change the drawn thing only: its collision body stays.

**The design in the draft:** `LevelEdit` holds the level as it was changed; an object is taken down and built again, alone. Move, turn, scale, copy, delete, undo. What is
saved is a whole level file (`Level` can be written), so a mod carries it like any level and `sf_sample <path>.ron` opens it: no new format. Objects with an
interaction def, and held ones, are refused.

**Next, in this order:**
1. `sf_level`: `Shape::scaled(f32)`, `Level::to_text()` (RON), with a test that `Level::parse` of the text gives the level back.
2. `place.rs`: `LevelHost::place_one(level, ws, index)` out of the loop of `place` (the hooks of `points` keep their numbers), `LevelPart` on each object without a
   def, and `place` drops an old `LevelEdit`. `edit.rs` into `lib.rs`; `bevy_shape` into the manifest.
3. Commands beside the panels (`sf_devpanel_bevy`): `level.move`, `level.turn`, `level.scale`, `level.copy`, `level.delete`, `level.undo`, `level.save <name>`, and a picker over
   `edit::met`. The game hands in its level and the folder for saved ones; the sample does so in `src/dev.rs`.
4. Tests in `place_tests.rs`' yard: a moved box is met at its new place and no longer at the old one; undo of each change; save, load, the same level.
5. The game: `mark` in `mw_exterior_bevy/src/level.rs` adds its own parts to a placed object, so an object built again needs them too.
6. Streamed things of Morrowind (not a level's): their moves belong in a mod's records, not in a level file. Not looked into.
