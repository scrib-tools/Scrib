# The sample (`sf_sample`)

A plain game on the framework crates alone: grey boxes, ground, sky, sun, one character that walks, runs, sprints and
jumps, a third-person camera, a lamp to turn on and off. No art, no setting, no game's data. It is what someone starting
a new game copies. ROADMAP: SAMPLE-1.

`cargo run -p sf_sample [level]` plays `levels/<level>.ron` (`start` by default).

## What starter templates ship (read 2026-12-22)

| Template | Contents, by its own page |
|---|---|
| [Kenney Starter Kit 3D Platformer](https://github.com/KenneyNL/Starter-Kit-3D-Platformer) (Godot, MIT) | character controller with double jump, collectable coins, falling platforms, camera rotate and zoom, gamepad, CC0 models and sounds |
| [Godot 3D platformer demo](https://github.com/godotengine/godot-demo-projects/tree/master/3d/platformer) | a `CharacterBody3D` character, touch controls |
| [bevy_new_2d](https://github.com/TheBevyFlock/bevy_new_2d) | splash, title, loading, menus, settings, sound markers, widgets, theme, dev tools |
| [Bevy 0.20 examples](https://github.com/bevyengine/bevy/blob/v0.20.0/examples/README.md) | one feature each (fixed-timestep movement, free camera, game menu); none lists a third-person character |

Common ground: a controller, a camera, a pad, one thing to collect or use, menus.

## Reuse check

Everything is the engine's own; the crate is wiring. Level: `sf_level` (its parser, meshes and palette). Character:
`sf_action_bevy` (chooser, 60 Hz tick, mover) on `sf_physics_bevy::Physics` as the ground. Camera: `sf_camera_bevy`.
Sky and sun: `sf_sky_bevy`. Files: `sf_mods` over `sf_vfs` and `sf_records`. Speeds: `sf_tunables_bevy`. Keys: the
`sf_ui` keymap. Objects to use: `sf_interaction_bevy` (focus, verbs, activation, `Light`), indexed from the
level by `sf_level_bevy::points`; prompt: `sf_ui_screens`' HUD, styled by `sf_ui_css`. No new system.

## Where it lives (decided by the agents, owner to confirm)

- `superfargoth/crates/sf_sample`: a library and a thin `main`, so that tests build the same app. In `crates/`,
  which the workspace glob, the censuses and the wiki check already cover.
- Its content is `base/` in the crate (`base/sample` beside a shipped exe).
- The character is a grey capsule with a box for a face: the repo has no licensed humanoid.
- No floating origin, no streaming: one small level at the origin.
- Keys are the ones the other game in this repo uses (WASD, Space, Left Shift sprint, Caps Lock walk, mouse, wheel; pad
  sticks, South, East; E and pad West use). The window holds the cursor while it has the focus.

- The usable object is the engine's own light: verbs `relight` and `snuff`, shown as "Turn on" and "Turn off".
- In focus: the object's nearest point is within reach of the body's surface, within an angle of the way the character
  (not the camera) faces, with nothing solid between. The best by nearness and facing wins; the engine's focus steadies it.
- The prompt is the engine's HUD (`sf_ui_screens::hud`, `src/hud.rs`), with a small theme sheet of its own.

## What a modder edits (`superfargoth/crates/sf_sample/base/`)

| File | What |
|---|---|
| `assets/levels/start.ron` | ground, boxes (size, place, turn, colour), ramps, stairs, the hour of the sun, the spawn, usable objects (`interact`) ([format](test-levels.md)) |
| `assets/records/tunables.ron` | height, radius, walk, run and sprint speed, jump height, gravity, camera distance, use reach and angle, lamp brightness |
| `assets/records/objects.ron` | kinds of usable object (their light, verbs) and the verbs |
| `assets/l10n/en/sample.ftl` | the prompt's words |
| `assets/records/ui.ron`, `assets/ui/theme.css` | the HUD's screen and theme; its colours |
| `assets/controls.toml` | keys and pad buttons |
| `assets/animation/slots.ron` | how long each move's clip lasts while there are no clips |

One more box, lamp, kind or level: a file. Files are read at the start, not while it runs.

## Slices

1. **Start** (built, awaiting the owner's look). Tests: `cargo test -p sf_sample`.
2. **An object to use** (built, awaiting the owner's look): the lamp. `dynamic` props are still to do.
3. **A door.**
4. **An item:** pick up, carry, a list of what one has.
5. **One enemy** that walks, attacks and can be beaten.
6. **Save and load.**
7. **Menu:** title, pause, options, keys (`AppPhase`, `sf_ui_screens`).
8. **Benchmark scene:** a big generated level, with `sf_diag` numbers.

## What the engine lacks

Found only in the game part, so every new game writes it again. Most useful first.

1. **Player host:** spawning a playable character and tying body, input and camera together
   (`bevyrrowind/crates/mw_player_bevy/src/lib.rs:535`; here `src/lib.rs` `spawn_player`).
2. **Bindings:** the gameplay actions, their default keys and the keymap-to-action glue
   (`bevyrrowind/crates/mw_controls_bevy/src/lib.rs:80`, `:309`; here `src/controls.rs`).
3. **Level host:** `sf_level` to meshes, colliders and dynamic props (only its interaction points are shared, `sf_level_bevy`)
   (`bevyrrowind/crates/mw_exterior_bevy/src/level.rs:385`, the metre grid `:587`; here `collide`, `draw_level`).
4. **Movement feel as tunables:** the framework's gait speeds, gravity and springs are plain defaults; the game part has
   constants (`bevyrrowind/crates/mw_player_bevy/src/feel.rs:19`; here `src/tunables.rs`).
5. **Capsule feed:** an action-driven character pushes and is hit by bodies only if the host writes its
   `CharacterCapsule` (`bevyrrowind/crates/mw_walkers_bevy/src/physics.rs:589`). Not in the sample yet.
6. **Slot times without clips:** the base move rules name clips; with none, the host must invent their lengths.
7. **Focus query:** what a player faces is each host's (`bevyrrowind/crates/mw_player_bevy/src/lib.rs:1209`, a camera ray;
   here `src/usable.rs` `aim`), as are the key-to-gesture and command systems (`mw_interaction_bevy/src/input.rs:339`).
8. **Base vocabulary:** the engine's own state tags (`lit`) and light verbs are named by each host before its records
   compile (`bevyrrowind/crates/mw_interaction/src/data.rs:65`; here `usable::add`).
