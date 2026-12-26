# Cloth: flags, banners, tents and sails in the wind

## What it does

A file in a `records/cloth/` folder is a kind of cloth; an entity with a `Cloth` hangs one. The vertex shader bends it with the one wind,
shelter included. Presentation only. Built and wired, **off** (`cloth.enabled`). With it on, the test level's cloths hang, and
in the streamed world the parts of models that rules name (guessed names, not checked with real models).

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
- **Which parts of a model are cloth:** record `sf.cloth.parts` (`superfargoth/crates/sf_cloth/src/parts.rs`) by words of the model's and the material's name; the game's in
  `bevyrrowind/base/records/cloth/parts.ron`. `sheets` (`superfargoth/crates/sf_cloth/src/piece.rs`) makes meshes that bend from such a part, or refuses it.
- **In the streamed world** (`superfargoth/crates/sf_cloth_world_bevy/src/world.rs`): a named model's cloths are made once, in a task, and hang on each placement; the own part is hidden in
  the frame they all hang. What the static scene draws is promoted to an entity only when its cloth is made. The log says "cloth in ..." for each part that stays the model's own.

### In a level

Any level file may have `cloths`, `wind` and `shelters` (`superfargoth/crates/sf_level/src/cloth.rs`), and `movers`, things the panel sends through
the cloth (`superfargoth/crates/sf_level/src/movers.rs`, the game's `level/movers.rs`). People, blows and arrows push there as in the game. `level/cloth.rs` and `level/wind.rs` in
`bevyrrowind/crates/mw_exterior_bevy/src/` put them there. The wind is pinned in `WeatherOverrides::wind` (`WindPin`,
`superfargoth/crates/sf_weather_bevy/src/lib.rs`), term by term, against the weather; the clouds keep theirs. Any scene's kit may have the
rows `wind.speed`, `wind.gustiness`, `wind.toward` (sliders) and `wind.own` (a button: back to the level's wind).

### Soft edge

The fuzz of woven stuff shines when it is seen from the side: `sheen`, `sheen_roughness`, `sheen_tint` in the kind's file -> `StandardMaterial::sheen_color` and `sheen_roughness` (our Bevy patch;
`sf_cloth_bevy/src/material.rs` `base`), any material may have them. One lobe from formulas, no texture (`vendor/bevy_pbr/src/render/pbr_sheen.wesl`). It takes from the cloth what it gives. Black is no shader for it.
Off: `cloth.sheen.enabled` (false), `cloth.sheen.strength`. Not under rectangular lights, not in the deferred pass.

### Lights behind it

A light behind cloth shows in it: `gaps` (the sun's disc, no other light's), `glow` and `glow_deg` in the kind's file -> `StandardMaterial::through_gaps`, `through_glow`, `through_glow_angle` (our Bevy patch,
`vendor/bevy_pbr/src/render/pbr_through.wesl`). They are parts of `light_through`: what they take the even light loses. The cloth stays solid. "The sun" is a directional light whose `SunDisk` has an `intensity`: give any other
directional light one with 0, or it shows a disc. Off: `cloth.through.enabled` (false); `cloth.through.sun`, `.glow`, `.width` are factors.

## Bevy features used

`ExtendedMaterial` over `StandardMaterial` with its own vertex, prepass and shadow stages; `MeshTag` for seed and slot.

## Switches and counters

`cloth.enabled` (false), `cloth.strength`, `cloth.roughness`, `cloth.thickness_m`, `cloth.bend.*`, `cloth.mesh.*`,
`cloth.touch` (true, under `cloth.enabled`), `cloth.touch_distance_m`, `cloth.blend_m`, `cloth.blend_s`, `cloth.max_near`, `cloth.push.*`, `cloth.parts.smallest_m`, `cloth.sim.*`
(`superfargoth/crates/sf_cloth/src/settings.rs`). `scene level-cloth-lab` (CLO-1), its panel row "Hanging" counts what hangs.

## Known limits

- At 1.5 m/s a flag sways less near than far. A texture's holes are drawn filled. Look not seen by the owner, cost not measured.
- With the sun's mover rule on (`shadow.sun.hold.movers`), cloth in reach of a held cascade has it redrawn each frame, as a walking person does.
- No cloth from precombined cell meshes, animated (uncooked) models, stretched or mirrored placements.

## Specs

[cloth](../../../superfargoth/docs/specs/cloth.md)
