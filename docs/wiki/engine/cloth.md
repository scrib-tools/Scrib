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

- **Near the camera** (`superfargoth/crates/sf_cloth_bevy/src/near.rs`): the nearest cloths whose kind has `touch` (loose ones only) get a slot. There
  `ClothSim` (`superfargoth/crates/sf_cloth/src/sim.rs`, up to 256 points) swings them, starting from the bend, and the shader mixes the two by a weight.
- **What pushes:** a `ClothPusher` (ball or capsule) on any entity; its way since the last frame counts. What is no
  entity, or is removed in that frame, goes into `ClothPushes`: whole ways in absolute places, emptied every frame.
- **Who tells it** (`superfargoth/crates/sf_cloth_push_bevy/src/lib.rs`, `ClothPushPlugin`): people and creatures, flights, blows and loose physics bodies, from the engine's
  own components. What moves in the fixed step is told as it is drawn (`track.rs`). Nothing of it runs while no cloth swings near the camera.
- **Slot in the shader:** `MeshTag` bits 16-23; points and weights of this and last frame are one storage buffer, written in place.
- **Which parts of a model are cloth** (half built, nothing in the game reads it): record `sf.cloth.parts` (`superfargoth/crates/sf_cloth/src/parts.rs`), and `sheets`
  (`superfargoth/crates/sf_cloth/src/piece.rs`), which makes meshes that bend from such a part, or refuses it.

### In a level

Any level file may have `cloths`, `wind` and `shelters` (`superfargoth/crates/sf_level/src/cloth.rs`), and `movers`, things the panel sends through
the cloth (`superfargoth/crates/sf_level/src/movers.rs`, the game's `level/movers.rs`). People, blows and arrows push there as in the game. `level/cloth.rs` and `level/wind.rs` in
`bevyrrowind/crates/mw_exterior_bevy/src/` put them there. The wind is pinned in `WeatherOverrides::wind` (`WindPin`,
`superfargoth/crates/sf_weather_bevy/src/lib.rs`), term by term, against the weather; the clouds keep theirs. Any scene's kit may have the
rows `wind.speed`, `wind.gustiness`, `wind.toward` (sliders) and `wind.own` (a button: back to the level's wind).

## Bevy features used

`ExtendedMaterial` over `StandardMaterial` with its own vertex, prepass and shadow stages; `MeshTag` for seed and slot.

## Switches and counters

`cloth.enabled` (false), `cloth.strength`, `cloth.roughness`, `cloth.thickness_m`, `cloth.bend.*`, `cloth.mesh.*`,
`cloth.touch` (true, under `cloth.enabled`), `cloth.touch_distance_m`, `cloth.blend_m`, `cloth.blend_s`, `cloth.max_near`, `cloth.push.*`, `cloth.sim.*`
(`superfargoth/crates/sf_cloth/src/settings.rs`). `scene level-cloth-lab` (CLO-1), its panel row "Hanging" counts what hangs.

## Known limits

- At 1.5 m/s a flag sways less near than far. A texture's holes are drawn filled. Look not seen by the owner, cost not measured.
- With the sun's mover rule on (`shadow.sun.hold.movers`), cloth in reach of a held cascade has it redrawn each frame, as a walking person does.

## Specs

[cloth](../../../superfargoth/docs/specs/cloth.md)
