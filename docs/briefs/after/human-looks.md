# Skin, eyes and hair (rows human-looks, human-lod)

**MERGED: claude/after-human-looks** (25th, with its scene).

**To test (owner):** scene `level-looks`. Panel (Insert): "Skin, eyes and hair react to light" on / off, "Fine detail", "Skin" natural / painted, cameras, "Lamp goes round".
Scene `level-human`: the three people wear it (skin, hair); the same two rows on its panel. In the game's options: Graphics, Extras, "Skin", only while the switch is on.
Look for: red where light turns to shadow, an ear that glows with the lamp behind it, an iris under a wet surface, two bands of light on hair.
Page: `docs/reviews/sheet-human-looks-2026-12-25.html` (answered: eyes a little brighter; Natural by default, Painted as the player's choice; built). Researched: yes. Spec: `superfargoth/docs/specs/skin-eyes-hair.md`.

**State (25th):** crate `sf_skin_bevy` is in the game, `character.looks.enabled` and `.full` off, on in the scene. A mesh with
`BodyPart("skin" | "eye-brown" | "eye-blue" | "hair")` takes a look of `base/framework/human/looks.ron` (a mod's file wins, live when saved).
The iris now has the measured numbers of the real model, as shares, so an eye of any size keeps its look. Pores no longer swim.
Checked: all pipelines build on a software card and red light, not blue, comes round the edge of a ball (`render_tests`, ignored, 5 s).
Checked 25th, 18:20, merged state: compiles with all test targets; named tests green (`sf_skin_bevy`, `sf_human_bevy`, `mw_fx_bevy` looks and human, `mw_rpg_bevy`
player_options, `mw_exterior_bevy` looks_option, body_parts, kit, graphics_page). Not run: the sample's.
**Checked 25th, 20:43, on `claude/after` ed01d52e2:** all tests of `mw_rpg_bevy` (864), `mw_fx_bevy` (21) and `sf_skin_bevy` (6, and the ignored shader test) green.
CI on `ci/after24` (d938c2221, the last cut), ended 21:42: clippy, policy and shard 1 green; red:
- `level::human` `every_slider_reaches...`: the test compared people in the order of a query, which is not promised. Repaired on this branch only
  (`mw_exterior_bevy/src/level/human_tests.rs`), NOT COMPILED with the crate and not run; not in `claude/after`.
- `level::foot_steps_tests` `the_panel_has...`: a stale list of rows; repaired by 272f2a85d on `claude/after-moves-start-stop`, not in `claude/after`.
- `come_back_tests` (two) and `mw_script` `binding_matches...`: 18f999aac in `claude/after` changes both.
`level::human` `all_walk_on_the_ground...` fails in the cloud only: the walking clips are Git LFS pointers here.
**Repaired 25th, 19:30:** a person on the stage (inventory, creation) was not drawn there while the switch was on, and first-person arms would have been missing;
copies now take the part's own material and its look (`sf_character_bevy/src/roles.rs`, `stage.rs`).
Tests of `sf_character_bevy`, `sf_human_bevy` all green, clippy of them and `sf_stage_bevy` clean.
**Eyes (owner, 19:12: "a little brighter, so they read from across a room"):** the iris is a quarter brighter (`looks.ron`, a guess to judge in `level-looks`).
**Nobody has looked at it, no milliseconds.** `cargo hakari` is not installed here: not run.

## Next
1. **The real model wears it** (needs lane `life`'s converted file, laptop): its outer eyes take `eye-brown`, the inner ones are hidden, by the surfaces' names in
   `human.ron`. Never run on the real file. Both eyes share one colour: eye colour per person comes with `human-creator`.
2. **`human-lod`**: not begun, no branch (new rows had closed). Research and spec first. `sf_lod` has the simplifier; the levels must follow every shape.
3. Skin thickness is one number per look: an ear and a cheek need it per point (a vertex colour or group). Lids darkening the eye.
4. **The test scene's host** (`direction.md` 17:50, finding 2; row `level-hosts-home`): `mw_exterior_bevy/src/level/body_parts.rs` names no `mw_*` type. It needs of the
   game crate `crate::exterior::WorldSetup` (when to spawn) and `super::LampTurn` (the lamp that goes round). The file reader, `mw_fx_bevy/src/looks.rs`, needs
   `mw_boot_bevy::hot_reload::DataChanged`.

## For the laptop
`bevyrrowind scene level-looks`: any shader error? Then `ab character.looks.enabled false,true` and `ab character.looks.full false,true`, camera `all`.
In the game with `character.looks.enabled true` and the ready-made human on: open the inventory; is the person there, with the same skin as in the world?
Then `bevyrrowind scene level-human` with the real body in place of `made-up`: are both irises in the middle of the eye?

For `docs/ledger`: skin by a table of angle and roundness chosen over a blur on the screen: no second target, no pass; pores stay hard.
CHANGELOG: "Skin, eyes and hair react to light (`sf_skin_bevy`, off); test scene `level-looks`."
