# Water bodies: rivers, lakes, falls, reactive water

## What it does

Rivers and lakes as networks, their tiles, many simulated waters, falling water, spray, water that reacts, rest bodies in the map (J4), networks off their meshes (J5) and the query across joins (J6). Overview: [Terrain and water](terrain-and-water.md).

## How it works

**River tiles and their mirror** (RF-6): `NetworkMesh::tiles` (`water.network.tile_m`) cuts a network's surface into `WaterMeshSurface::sloping` tiles that share one `WaterLevels` and one material (their falling sheets another, without a mirror). `sf_water/src/mirror.rs` `mirror_plane`: the mean level of the water near the camera, weighted by distance and view; `mirror_share` (also in `water_common.wesl`) fades each pixel to the environment map by how far its image slips (`water.reflection.slip`). `drive` rests the view passes while no tile is in view, the rest of the chain while none is near either. Level water in the mirrored plane mirrors whole, off it by the same share (`mirror.y`). **Between waters** (BG-623): `drive` gives every water its distance, the sea only from where it shows (`sf_water/src/mirror_sea.rs` `sea_distance`: wet in the shore field, no higher river on it, 32 texels round the eye, past that the wet rectangles); `sspr.rs` `blended_level` takes the nearest's level and slides to another's while that one is at most `water.reflection.blend` (0.5) of the distance farther.

**Many simulated waters** (RF-6): `WaterNetworks` in `mw_environment_bevy/src/water_network.rs` keeps every network by id for the app's life; one worker solves them in turn, `place` spawns them at each world entry. The query (`sf_water/src/query.rs` `network_over`) finds them by box; where two overlap, priority then id decides. The worker builds the meshes, `arrive` only stores them; false-colour views are made when `water.network.show` asks. The water map thread rests while carried foam and rings are both off.

**The solve** (`sf_water/src/network/`): `mod.rs` `Network::stage` runs grid after grid to rest; `carried.rs` hands levels and what passes each fine edge from one grid to the next; `coarse.rs` can start it on bigger cells (`water.network.coarse_starts`, 0 = off; the fine cells are then watched for rest only after `CALM` steps); `lu.rs` takes most of the time. `Rest` tells steps, coarse steps and grids. Time by stage: `measure_river_start`; two starts compared: `measure_starts_apart`; how the water drifts to rest: `measure_drift_to_rest`. Other work on the machine slows it 3-4 times.

**Rest bodies in the map** (J4, `water-seams.md`, `sf_water::network::rest` + `sf_water_bevy/src/rest.rs` +
`shaders/rest_level_map.wesl`): the map's `"rest"` input (priority 10, below the shore window's 100) rasters solved
networks and guide bodies from `RestBodies` (main world, extracted to the render world, packed once per revision into
storage buffers: `RestBody` 96 B, network cells, FNV-1a `(level, node)` table, fall cuts, shape points, polygon rings).
A network's texels reproduce `Network::sample` (bilinear over every quadtree level, level-0 quadrants joined across no
fall) and write ground = solved bed; guide polygons (even-odd with holes) and ribbons (nearest segment) write the query's
level and flow with the map default's shore-field ground; A = (level, ground, weight 1, body index), B = (world-XZ
flow, 0 foam, sea share 0 = held water). A texel no body covers takes the body's values from the first covered
8-neighbour one map texel away (dilation: a brook narrower than a texel stays visible under its banks). A change of
`RestBodies` refreshes the map whole. `mw_environment_bevy::water_network` flattens each solved network on the worker
and puts it in `RestBodies`; no `worldgen_water` guide body is in `RestBodies` yet.

**Networks off their own meshes** (J5, `water-seams.md`): `water.network.draw` (default `map`) hides a network's
`WaterMeshSurface` tiles (`NetworkView(0)`); the falls' sheets stay on both arms, false-colour views as before. The
clipmap fragment is specialised with `WATER_MAP_FLOW` (`material.rs::specialize_water`) and reads the map's flow
(`ms.flow * ms.weight`) for the heading ripples, normal gain and flow-speed foam (`WATER_CURRENT`'s look on the one
surface), the join fade being the rest data (flow speed falls to 0 over the mixing zone so wind waves take over).
`RestBody` carries its network's `WaterLevels` (`sf_water_bevy::RestLevels`, `RestBodies::set_levels`, same `Arc` as
the mesh tiles); `drive`'s `Sloping` list adds them (`add_rest_sloping`, shifted into render space under the floating
origin) so `mirror_plane` picks the river/lake plane, and the fragment scales the SSPR hit by `mirror_share` there
(`(1 - sea_share) * weight`; the sea and the shore window keep all of it). By the same share it takes the river's own
colour, clearness and roughness (`held_look` in `lib.rs`, `look_with_held`; `water.join.look`, BG-350): those of the body's
tiles, one river at a time, the nearest to the shore square. The map flow's ripple pattern is anchored
at the clipmap's Lagrangian point (render space), so a floating-origin move shifts its phase on map water. J6 turns
the shore input's flow (the solver's local axes) to world XZ by the window's `axes` before writing map channel B, as
the rest input and the CPU `ShoreSurface` do (a turned window's flow was rotated by its frame angle before).

**Query and under water across joins** (J6, `water-seams.md` "5. Query"): `WorldspaceWater::sample` asks in order
dry spaces (`sf_water::DrySpaces`, a 3D test on the world point; the closed-mesh storage comes with `water-volumes.md`
V1), then the window's readback (`SimSurface`), then the rest bodies (the networks), then the bodies by priority, then
the sea. `SimSurface::weight` is Swash's `domain_mask` (`smoothstep(0.1, 3.0, e)`) times `ShoreSurface::fade` (set from
`ShoreFrameOut::weight` when the readback arrives): over the window's last 3 m the query mixes the readback with the
water outside it (rest body, body or sea) on height, depth and velocity, as the clipmap mixes the map with the sea; the
solver's rim relaxation leaves the rim cell a little off the held target, so the hard cut at the square's edge jumped
(2.2 cm on the join test's river) and the blend removes it. GPU test `sf_shore_bevy` `join_tests`: a synthetic lake,
river network, pinned 72 m window with held rim targets and sea; a 1 m/s swimmer from lake to open sea (height steps
< 1 cm, current steps < 5 cm/s, kind River -> Ocean once), a floater (velocity steps < 0.2 m/s), a camera on the
surface staying split (`Drive::Waterline`) and a diver under (`Under`/`Deep`) with no cues across the joins, and the
shore input's map readback = the CPU query within 5 mm (level, ground; flow 5 mm/s) inside the window (100+ texels)
with the sea default = the sea body outside. The map's draw still blends the shore input's 3 m fade with the analytic
ocean, not the rest body under it (`docs/bugs.md` BG-328).

**Falling water** (RF-6 Falls, `water.falls`, on; look `water.fall.*`): `Fall::sheets` (`sf_water/src/network/sheet.rs`) makes the sheets on the solve's thread, `water_network.rs` `arrive` spawns each as `WaterMeshSurface::falling` beside the network's mesh and `view` hides them with the switch. Same material as the river, def `WATER_FALL` (`water_fall.wesl`, `sf_water_bevy/src/fall.rs`): the river's look at the lip, the fall's where the sheet turns down; never a mirror plane. Foot (`fall_foot.rs`, `network/foot.rs`): the nearest `water.fall.near` falls feed foam bands and pulsing plunge bodies (`water.fall.foam/plunge/pulse_s`) into the foam field and the reacting water. Spray (`water.fall.spray*`, `water.fall.mist_*`; crate `sf_water_fx_bevy`, `bevy_hanabi`): `FallSpray` at each foot gets a droplet and a mist effect near the camera (`lib.rs` `spray`, `plan`, `light_of`; shader text in `src/shaders/`, stages in `effects.rs`); no fog or shade yet.

**Spray** (`water.fall.spray*`, `water.fall.mist_*`, on): `sf_water_fx_bevy` gives the 16 nearest `FallSpray`s two bevy_hanabi effects, droplets and mist (`effects.rs`, text in `shaders/*.wgsl`). Light per fall on the CPU (`light_of`, `sf_render_order_bevy/src/light.rs`), less what the ground shades (`FallShade`, filled by `water_network::shade`), into each particle in the update stage; fog from `TranslucentFog` in the render stage (`particle_fog_text`, shared with `sf_fx_bevy`). A new fog volume respawns the effects: never change `EffectMaterial` on a live one.

**Water that reacts** (RF-5, `water.reactive*`, on; spec `water-river-flow.md` RF-5 "As built"): the host fills `WaterBodies` every frame (`mw_environment_bevy/src/reactive_bodies.rs` `feed_bodies`, PostUpdate before `WaterSystems::Drive`): focus = the player's feet; people = every `ActionBody` and awake `Mover` with water over its feet (round, half = capsule radius, draft = water over the feet, `velocity.y` taken against the surface); things = every `Floater` body (items, loose props, corpse bones) from its pontoons (axis and halves from their spread, draft = surface minus the lowest). Left out: dry feet, a top deeper than `water.reactive.wave_m` under the surface, anything beyond the window's reach. `sf_water_bevy::reactive::follow` then drops what rests (`rest_mps`, `settle_s`); the rest is the framework's. Ripples raise the sea's clipmap; a river or lake shows them by light only, on its own mesh and where the clipmap draws it (the shore square; `water.reactive.held_lift` 1 raises it like the sea; `water_common.wesl` `reacts_level`, `reacts_lift`, BG-349). Measured slope (central difference, cap 1.5) round a 0.3 m wader: 1.5 at the outline, 1.1 one texel out, 0.36 at 0.5 m at walking speed.

**Foam round a body** (`WaterReactiveSettings::foam_rate`, `sf_water_bevy/src/reactive_tunables.rs`): by its speed against the water (`water.reactive.foam`), or, where that is the current's doing, by `water.reactive.foam_current` (0 = off; 4 on `scene level-wade-river`, WA-51) if that is more. What drifts along makes none.

## Volumes and dry rooms

Water in a closed shape at any height and tilt, and rooms without water under water (`superfargoth/docs/specs/water-volumes.md`).
- `sf_water/src/volume.rs`: `VolumeShape` (a closed mesh, a sheet closed by a depth, a box), `Volume` (a shape at a place; `column`, `holds`, `top`), `DryVolumes`.
- `sf_water/src/query.rs` `sample`: a dry room first, then the higher of the volume and the water on the map, unless the lower has the higher priority. The point's height counts.
- A level file names them (`volumes`, `dry`: `sf_level/src/volumes.rs`); `sf_water_host_bevy/src/volumes.rs` hands them to the water and draws each top with the water material on a mesh of its own.
- Swimming, breath, floating and the camera ask the same query, so none knows of volumes. Foam and the level map do not see them.
- Not drawn: water outside an open door, seen from a dry room. A sea's surface is still drawn through a hold that is only half under it.

## Falls and rapids as words

A point of a level's `Course` says how the bed goes down to the next one (`superfargoth/docs/specs/water-falls-rapids.md`):
`down: Fall(at, drop, face, pool)` or `Rapids(steps, pool, stones)` (`sf_level/src/descent.rs` `Descent`, `Stones`). Only ground:
the solve makes the quick ramps, the falls and the foam. Reading the file writes the stones out as `rocks`. Scene `level-source-sea`.
