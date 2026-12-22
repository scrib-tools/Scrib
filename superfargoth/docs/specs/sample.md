# The sample (`sf_sample`)

A plain game on the framework crates alone: grey boxes, ground, sky, sun, one character that walks, runs, sprints and
jumps, a third-person camera. No art, no setting, no game's data. It shows that the engine stands by itself, and it is
what someone starting a new game copies. ROADMAP: SAMPLE-1.

`cargo run -p sf_sample [level]` plays `levels/<level>.ron` (`start` by default). Awaiting the owner's look.

## What starter templates ship (read 2026-12-22)

| Template | Contents, by its own page |
|---|---|
| [Kenney Starter Kit 3D Platformer](https://github.com/KenneyNL/Starter-Kit-3D-Platformer) (Godot, MIT) | character controller with double jump, collectable coins, falling platforms, camera rotate and zoom, gamepad, CC0 models and sounds |
| [Godot 3D platformer demo](https://github.com/godotengine/godot-demo-projects/tree/master/3d/platformer) | a `CharacterBody3D` character, touch controls |
| [bevy_new_2d](https://github.com/TheBevyFlock/bevy_new_2d) | splash, title and loading screens; main, pause, settings and credits menus; sound markers; widgets and theme; dev tools; demo content to replace |
| [Bevy 0.20 examples](https://github.com/bevyengine/bevy/blob/v0.20.0/examples/README.md) | one feature each (fixed-timestep movement, free camera, game menu); none lists a third-person character |

Common ground: a controller, a camera, a pad, one thing to collect or use, menus. Unreal's and Unity's template pages
could not be opened in that run, so nothing is claimed about them.

## Reuse check

Everything is the engine's own; the crate is wiring. Level: `sf_level` (its parser, meshes and palette). Character:
`sf_action_bevy` (chooser, 60 Hz tick, mover) on `sf_physics_bevy::Physics` as the ground. Camera: `sf_camera_bevy`.
Sky and sun: `sf_sky_bevy`. Files: `sf_mods` over `sf_vfs` and `sf_records`. Speeds: `sf_tunables_bevy`. Keys: the
`sf_ui` keymap. No new system, no new dependency.

## Where it lives (decided by the agents, owner to confirm)

- `superfargoth/crates/sf_sample`: a library and a thin `main`, so that tests build the same app. In `crates/`, not a new
  `apps/` folder: the workspace glob, the two censuses and the wiki check already cover it there.
- Its content is `base/` in the crate (`base/sample` beside a shipped exe), loaded as a mod with a `mod.toml`.
- The character is a grey capsule with a box for a face: the repo has no licensed humanoid.
- No floating origin and no streaming: one small level around the origin. The benchmark scene decides again.
- Keys are the ones the other game in this repo uses (WASD, Space, Left Shift sprint, Caps Lock walk, mouse, wheel; pad
  sticks, South, East). The window holds the cursor while it has the focus.

## What a modder edits (`superfargoth/crates/sf_sample/base/`)

| File | What |
|---|---|
| `assets/levels/start.ron` | ground, boxes (size, place, turn, colour), ramps, stairs, the hour of the sun, the spawn ([format](test-levels.md)) |
| `assets/records/tunables.ron` | height, radius, walk, run and sprint speed, jump height, gravity, camera distance |
| `assets/controls.toml` | keys and pad buttons |
| `assets/animation/slots.ron` | how long each move's clip lasts while there are no clips |

One more box, or one more level: a file. Files are read at the start, not while it runs.

## Slices

1. **Start** (built): the above. Tests: `cargo test -p sf_sample`.
2. **An object to use:** `interact` on a level object, a prompt, `dynamic` props.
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
3. **Level host:** `sf_level` to meshes, colliders and dynamic props
   (`bevyrrowind/crates/mw_exterior_bevy/src/level.rs:385`, the metre grid `:587`; here `collide`, `draw_level`).
4. **Movement feel as tunables:** the framework's gait speeds, gravity and springs are plain defaults; the game part has
   its own as constants (`bevyrrowind/crates/mw_player_bevy/src/feel.rs:19`; here `src/tunables.rs`).
5. **Capsule feed:** an action-driven character pushes and is hit by bodies only if the host writes its
   `CharacterCapsule` (`bevyrrowind/crates/mw_walkers_bevy/src/physics.rs:589`). Not in the sample yet.
6. **Slot times without clips:** the base move rules name clips; with none, the host must invent their lengths.
