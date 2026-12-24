# Cloth: flags, banners, tents and sails in the wind

## What it does

A file in a `records/cloth/` folder is a kind of cloth; an entity with a `Cloth` hangs one. The vertex shader bends it with the one wind,
shelter included. Presentation only. Built and wired, **off** (`cloth.enabled`). Nothing in the real game hangs any yet, only the test level.

## How it works

- **File.** Record kind `sf.cloth.kind`, checked by `ClothKind::check` (`superfargoth/crates/sf_cloth/src/kind.rs`): size, what holds it,
  weight, air grip, light through it. Commented example: `bevyrrowind/base/records/cloth/flag.ron`. How it is held decides the shape: a side edge
  is a flag, the top a banner, several edges or corners a tent wall or a sail.
- **Library.** `GameClothPlugin` (`bevyrrowind/crates/mw_fx_bevy/src/lib.rs`) fills `ClothLibrary` from the loaded records and again on
  `RecordsChanged` (dev builds). A refused kind keeps its last good version; what hangs takes the new numbers.
- **Hanging.** `Cloth { kind, look, piece }` (`superfargoth/crates/sf_cloth_bevy/src/hang.rs`): the transform is the upper left corner seen from
  the front, +X width, -Y drop, +Z front, a uniform scale only. `Hung::drawn()` says whether it hangs; the log says why not.
- **Shape.** One function on the CPU (`superfargoth/crates/sf_cloth/src/bend.rs`) and in the shader. Motion vectors use last frame's wind, time
  and transform (measured against the CPU twin on a software driver: within 0.07 pixels).
- **Shadows.** Its transform rests while its shape moves, so the game plugin gives every `Cloth` `LampShadowMobility::Movable` (else the lamps'
  shadow cache freezes it) and `MovesInPlace` (`superfargoth/crates/sf_sky_bevy/src/cascade_hold.rs`: a mover to the sun's held cascades).

- **Simulation, built, not run by anything yet:** `ClothSim` (`superfargoth/crates/sf_cloth/src/sim.rs`), one cloth as up to 256 points that starts
  from the bend, swings and is pushed by `Pusher`s. Its tunables `cloth.sim.*` (`superfargoth/crates/sf_cloth/src/sim/settings.rs`) are not registered yet.

### In a level

Any level file may have `cloths`, `wind` and `shelters` (`superfargoth/crates/sf_level/src/cloth.rs`); `level/cloth.rs` and `level/wind.rs` in
`bevyrrowind/crates/mw_exterior_bevy/src/` put them there. The wind is pinned in `WeatherOverrides::wind` (`WindPin`,
`superfargoth/crates/sf_weather_bevy/src/lib.rs`), term by term, against the weather; the clouds keep theirs. Any scene's kit may have the
rows `wind.speed`, `wind.gustiness`, `wind.toward` (sliders) and `wind.own` (a button: back to the level's wind).

## Bevy features used

`ExtendedMaterial` over `StandardMaterial` with its own vertex, prepass and shadow stages; `MeshTag` for seed and slot.

## Switches and counters

`cloth.enabled` (false), `cloth.strength`, `cloth.roughness`, `cloth.thickness_m`, `cloth.bend.*`, `cloth.mesh.*`
(`superfargoth/crates/sf_cloth/src/settings.rs`). `scene level-cloth-lab` (CLO-1), its panel row "Hanging" counts what hangs.

## Known limits

- Nobody can touch it yet (`touch` in a kind is not read). A texture's holes are drawn filled. Look not seen by the owner, cost not measured.
- With the sun's mover rule on (`shadow.sun.hold.movers`), cloth in reach of a held cascade has it redrawn each frame, as a walking person does.

## Specs

[cloth](../../../superfargoth/docs/specs/cloth.md)
