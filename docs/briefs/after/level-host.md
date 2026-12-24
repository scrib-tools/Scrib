# Level host: a level's objects are placed by the engine

Row `level-host`, branch `claude/after-level-host` (on `claude/after-sample`). **Slice a of four is done; b, c, d are not started.** The first agent stopped on its context
limit. CI never ran. Nobody has seen the game or the sample run with it.

## Built
`sf_level_bevy/src/place.rs` (moved out of `mw_exterior_bevy/src/level.rs` `spawn`): `LevelHost` (system parameter), `place(level, worldspace)` puts every object under the
worldspace's root: mesh and metre grid, collider, door leaf, mover, dynamic prop. It returns one `PlacedObject` per object (index, entity, name, kind, triangles, point, body).
`take_down` removes the fixed bodies. Without the mesh, material and image assets nothing is drawn and everything else works; without physics nothing has a body.

The game's `spawn` calls it and adds its own from the list: aim list, `LampShadowMobility`, `NoSurfaceShelter`, `LevelHeld`, dummies, log line. The two marks stay with the game:
`sf_surface_bevy` and `sf_sky_bevy` are heavy, and `sf_level_bevy` needs neither. Nothing should differ in the game.

**To try it:** any level of the game, e.g. `touch-lab` (doors, movers, props, aiming); leave to the main menu, start again, aim at an object.

**Tests passed (Linux):** `sf_level_bevy` 5 (4 new, made-up yard), `sf_level` 40, `sf_sample` 106 (2 ignored), `mw_exterior_bevy` `level::` 269 (15 ignored, assertions unchanged);
clippy on `sf_level_bevy` and `mw_exterior_bevy`; both censuses, wiki refs. Not run: the rest of `mw_exterior_bevy`, `cargo deny`, hakari (`sf_level_bevy` gained
workspace dependencies only, no new crate).

## Limits
- A level's `land` is still the game's (`level/land.rs` `spawn`). Its colliders are in no list, so a level with land that is left and entered again stands on them twice; it did before.
- The sample does not use the host: its props stand still, it draws its level itself, and it cannot open the game's levels. No water is drawn there.

## Next
- **b, land:** move `pieces` and the `LandDraw::Mesh` half of `spawn` into `place.rs` as a second method; return the entities (the game marks them `Static` and `NoSurfaceShelter`); give the
  colliders to `LevelHost::keep`. `terrain_tests.rs:200` runs `land::run_spawn_once` and counts meshes and bodies.
- **c, the sample on the host:** it needs a worldspace root. Found while reading, not tried:
  - `write_back` (`sf_physics_bevy/src/lib.rs:404`) and `Mover` need `CellCoord`; `WorldspaceRegistry::ensure` makes the root and its `OriginProxy`.
  - `assign_origins` (`sf_world_bevy/src/worldspace.rs`) gives the proxy the `FloatingOrigin`, but is private and only `WorldStreamingPlugin` adds it (`PostStartup`, `PostUpdate`,
    before `RecenterLargeTransforms`). A small public plugin (`big_space`'s plugins and `assign_origins`) that both use is the way in.
  - `big_space` replaces `TransformPlugin`: out of `main.rs` (`DefaultPlugins`) and `tests/it/main.rs`.
  - The root's content is on its own layer: the camera needs `registry.camera_layers(ws)`, sun and moon `layers().sky_light()`, lamps `layers().light()`.
  - `draw_lights` writes into the lamp's material; the host shares one per colour, so a lamp needs its own copy.
  - `Usables` take each body from `PlacedObject::body`; one with kind `Prop` must be aimed at where its body is now.
- **d, the game's levels in the sample:** a level by path in `Content` and in a benchmark file; `items::check` refuses a level's unknown `placed`.
- **Drawn water:** not looked into; what hosting `sf_water_bevy` without `mw_environment_bevy/src/water.rs` takes is still to be found out.

## Merging
Into `origin/main` (01880ee3e): clean. Into `origin/claude/after-hosts` (5056ebc1e): conflicts in `sf_sample/src/{lib,list,view}.rs` and `sample.md`; the same four conflict
without this commit, they come from `claude/after-sample`.

## Lines for others
- CHANGELOG: "2026-12-24: a level's objects are placed by the engine (`sf_level_bevy::place`); the game adds only its own marks (level-host, a)."
- ROADMAP: `level-host` `[~]`: a done; land, the sample and the game's levels in the sample open.
