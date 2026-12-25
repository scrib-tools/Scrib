# Heat haze: hot air bends what is behind it

## What it does

Plumes over fires and vents, layers over lava and hot ground: the picture behind them shimmers. Presentation only. Built in the framework,
**off** (`heat.enabled`). With it on, the scene `level-heat-haze` and the fires of the world that a record names have it. Nobody has looked at it.

## How it works

- **Record** `sf.heat.source` (`HeatDef`, `superfargoth/crates/sf_heat/src/def.rs:19`): a `Plume` or a `Layer`. A wrong number is refused at its line.
- **In the world:** `HeatSource` (record id, size, area) on any entity, `HotGround` for the land under the sun (`superfargoth/crates/sf_heat_bevy/src/lib.rs:37`).
  The host fills `HeatLibrary`: the game from `bevyrrowind/base/records/heat.ron` and any mod's records, again on a live edit
  (`GameHeatPlugin`, `bevyrrowind/crates/mw_fx_bevy/src/heat.rs:49`). A hidden source (`InheritedVisibility`) or one whose `RenderLayers` the camera does not see has no haze.
- **In a level:** its word `heat` (`superfargoth/crates/sf_level/src/heat.rs:10`), spawned by `bevyrrowind/crates/mw_exterior_bevy/src/level/heat.rs:26`.
- **Fires of the world** (HH-2b): record `mw.light.heat` (`LightHeat`, `bevyrrowind/crates/mw_world/src/light_heat.rs:14`), its id the light's record id, its value a
  source and a size; rows in `heat.ron`. `NifSpawner::spawn_light` (`bevyrrowind/crates/mw_exterior_bevy/src/exterior.rs:1049`) marks the light of a placed
  light with the FIRE flag with `FireLight`; an observer on the mark adds the `HeatSource`, a records reload goes over the marks again
  (`bevyrrowind/crates/mw_fx_bevy/src/heat.rs:26`). No row, no haze. A light that is put out is hidden (`mw_interaction_bevy/src/light.rs`), so its haze is gone
  until it is lit. Held torches have none.
- **Choice:** `Held::choose` (`superfargoth/crates/sf_heat/src/choose.rs:155`) takes what the picture shows, the most visible first, and fades what nears
  the smallest size or the picture's edge. It remembers, per camera (`Lists`, `superfargoth/crates/sf_heat_bevy/src/gather.rs:34`), how much of each source is
  there. One that is there counts `heat.keep` more; one that loses its place goes over `heat.fade_s`, and only then the next one comes, so there
  are never more than `heat.max_sources`. One seen for the first time is there at once as far as it stands out from those left out. What is not
  seen for a frame (put out, behind the eye), a camera that is gone and `heat.enabled` off are forgotten. The fade runs in real time.
- **Relative to the eye:** `HeatPicture` (`superfargoth/crates/sf_heat_bevy/src/pass.rs:52`) holds everything the shader reads, camera included; no world position reaches it.
- **Pass** `heat_haze` (`superfargoth/crates/sf_heat_bevy/src/pass.rs:238`): after the upscaler, before bloom. It reads the main pass's depth at the render
  resolution. Pixels outside every source's box are copied exactly. A pixel whose bent place shows something nearer is worked out again with
  that depth, so what stands in front is not smeared.
- **Layer:** the heat along a look in closed form (`superfargoth/crates/sf_heat/src/layer.rs:13`), checked against a numeric integral.

## Traps

- With `heat.enabled` off `gather` does not run; `clear` runs once and takes the pictures away.
- No haze with MSAA, through an orthographic camera or in a sub-viewport.
- Things that write no depth (glass, particles) are bent as if they stood where the scene behind them does.
- The drawn tests are ignored in CI: `cargo test -p sf_heat_bevy --lib -- --ignored app_tests` (lavapipe will do).

Spec: `superfargoth/docs/specs/heat-haze.md`. Measured: [ledger](../../ledger/particles.md).
