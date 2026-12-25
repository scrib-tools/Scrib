# Moss: handoff (lane `ground`, 2026-12-25)

**For the owner:** `scene level-moss`. Left stands on damp ground, right the same things on dry ground. Look for moss on the tops and the side towards you on the left, none on the right, none on the orange crates and the stone the panel rolls past. Panel (Insert): "Moss grows" on / off, how much, how much on the shady side, bare gaps, size of the patches, cameras.

## Works (slices 1 to 3 of `superfargoth/docs/specs/moss.md`)
- Rules, shader, switch: `sf_surface/src/moss.rs`, `sf_surface_bevy/src/{moss.rs,cells.rs,layer.wesl}`. Off in the game (`surface.moss.enabled`).
- The look: record `mw_surface/moss` in `bevyrrowind/base/weather/surface-looks.ron`, a picture drawn from noise. `mw_exterior_bevy/src/surface_looks.rs` reads or draws the looks and does it again when a dev build's records are saved. A saved climate refills the cells.
- The scene: `levels/moss.{ron,kit.ron,climates.ron}`. Damp is climate `level/marsh` (`moss: 1.0`). `border_m` in a climate drawing sets how wide a border is (default 256 m as before, 32 m here). The rocks are the land's plain meshes, not `rock.wesl`.
- Visual check SW-10, awaiting owner.

## Tests run (Linux, headless)
- `mw_exterior_bevy` `level::`, `surface_looks`, `foot_shapes`: 354 passed, 4 failed. The four are not from this slice: `foot_steps_tests` and `kit::tests::quick_keys...` (`steps.kit.ron`, ANIM-24 asks 5 questions, 4 allowed), `spellmaking_lab_tests` (the scene sets one more switch than the test expects), `human` (animation files are LFS pointers here).
- New: `level/moss_tests.rs` (look loaded, off by default, moss over 0.1 on tops and shady faces of all 8 damp things, 0 on the 8 dry ones, no mark on crates and rolling stone, panel binds), `surface_looks_tests.rs`.
- `sf_weather` lib 40, `mw_weather` lib 66 passed.
- Clippy: no warning in the touched files. `-D warnings` stops at two older findings in `sf_controller_bevy` (`way.rs:40`, `lib.rs:1172`).
- Not run: `mw_mods` (one more file in its list of weather records): the script allows three crates an hour.
- `sf_surface_bevy` lib 68 passed. After the merge with `claude/after`: the moss, cover, prints and look tests again, 8 passed.

## Unproven
- Nobody has seen it, no GPU has run it, no cost measured. Number to take: `ab surface.moss.enabled false,true`, dry weather, camera still.
- The test asks the CPU twin of the shader; the two are compared by constants only.
- The game now keeps the moss picture loaded while moss is off: two more 512 x 512 slices (about 2.8 MB) and drawing it once at the start. Not timed.
- Real start only through its parts (level, climates, look, spawn), never the whole program.

## Next
1. The owner's look; put amount, side share and threshold they pick in `surface.moss.*`.
2. Slice 4: `moss` for the game's regions as data. Nothing built. Climates come from `REGN` (`mw_weather` `climate()`), ids `mw_region/<name>`; a patch of a region a player's install lacks is a record error, so check that first. Waits for the answer on `docs/reviews/sheet-moss-2026-12-25.html` (how much; on houses too?).
3. Generated rocks (`rock.wesl`) take no surface weather at all, neither snow nor moss.
