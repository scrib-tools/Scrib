# Test levels (`sf_level`)

Synthetic greybox levels for tests and visual checks: small authored spaces
(ground, boxes, ramps, stairs, poles) that load in a second, with named cameras
and spawn points. Uses: locomotion and traversal courses (context probes,
`docs/research/animation/01-faith-runner-movement.md` "greybox courses as
scripted-input fixtures"), physics checks (stacks, ragdolls on stairs), cloth
on slopes. The game's integration (scenes, viewer, Morrowind actors) is
`../bevyrrowind/docs/specs/test-levels.md`.

## Research and reuse (rules 7-8; 2026-10-18)

| option | status (Bevy 0.20, released 2026-10-08) | verdict |
|---|---|---|
| Bevy `DynamicScene` (`.scn.ron`) | works, but it is a reflected ECS dump: `Transform`s, asset handles by path, component type paths. No primitives ("stairs, 10 steps of 0.18 m"), verbose by hand, breaks on component renames, and it knows nothing of our floating-origin grid or physics bodies | no: wrong level of abstraction for authoring |
| BSN (`bsn!`) | 0.19 introduced the macro, 0.20 polished its syntax; `.bsn` **files** are "what's next" in the 0.20 notes, no loader yet | no (macro = Rust per level); revisit when `.bsn` assets land: a level could become a BSN asset of our primitives |
| Skein (glTF extras → reflected components; Blender add-on) | `bevy_skein` 0.6 supports Bevy 0.19; no 0.20 release yet (maintained, last push 2026-04) | later: the Blender path for art-heavy levels once it supports 0.20 |
| Blenvy | alpha, Blender add-on and crate must match, stalled on older Bevy | no |
| Engine practice | UE/Unity/Godot greybox with CSG/ProBuilder-style primitives and a "prototype grid" material; data-driven test maps (UE functional-test maps, GASP's traversal test level) | adopted: primitives + meter grid + named cameras |

**Decision:** a small serde/RON format of greybox primitives, Bevy-free
(`sf_level`: parse, validate, mesh), hand-authored and diffable, no Rust per
level. glTF/Skein later as a `Gltf { path }` primitive (render mesh and
trimesh collider from the file), not a second format.

## Format

```ron
(
    name: "flat-slopes",                 // kebab-case, the file stem
    description: "one line",
    cameras: [(name: "overview", eye: (x, y, z), target: (x, y, z))],   // first = default
    spawns: [(name: "start", at: (x, y, z), yaw: 0.0)],                  // feet + facing (deg, 0 = -z)
    objects: [
        (name: "slope-20", shape: Ramp(width: 4.0, rise: 2.0, angle: 20.0),
         at: (x, y, z), yaw: 0.0, material: Yellow, collide: true),
    ],
)
```

Meters, y up, x east, z south (Bevy's frame). `at` is the center of the
footprint at its bottom; `yaw` turns about +y in degrees. Shapes:

| shape | parameters | geometry |
|---|---|---|
| `Ground(size: (x, z))` | | 1 m thick slab, top at `at.y` |
| `Box(size: (x, y, z))` | | |
| `Ramp(width, rise, angle)` | angle in (0.5°, 89.5°) | wedge climbing toward local -z, run = rise / tan(angle), vertical back face |
| `Stairs(width, steps, rise, run)` | 1..=500 steps | solid stairs climbing toward local -z, only visible faces |
| `Cylinder(radius, height)` | | 24 sides |
| `Rod(radius, height)` | | an upright cylinder of 48 sides, shaded round (its neighbours share their normals) |
| `Ball(radius)` | | shaded round, rests on `at` |

Materials: `Floor` (default), `Grey`, `Dark`, `White`, `Orange`, `Yellow`,
`Green`, `Blue`, `Red`, `Purple`: flat colours the host multiplies over a
1 m prototype grid. Unknown fields are errors; validation lists every
problem at once (sizes > 0 and finite, ramp angle, step count, unique
camera/spawn/object names, cameras with eye ≠ target, at least one camera
and one object).

`surface: "stone"` on an object: what its static collider (each triangle) or a prop's body is made of, an open word the host has
records for; left out: the host's default. An error where nothing can be touched (`collide: false`, not `dynamic`).

`tags: ["material.wood", "fuel"]` on an object: what it is to the host's rules, open words with dots from wide to narrow; left
out: nothing. A game with `sf_reactions_bevy` lets it react as `sf.effects.reaction` says (magic.md "The world reacts").

### Repeats (2026-12-24)

A piece of the level many times over, so that a big level is a short file (`sf_level/src/repeat.rs`):

```ron
repeat: [
    (name: "house", count: (8, 8), spacing: (40.0, 40.0), at: (0.0, 0.0, 0.0), stray: 4.0, turned: true, seed: 1,
        objects: [(name: "wall", shape: Box(size: (8.0, 2.8, 0.2)), at: (0.0, 0.0, -3.0))],
        placed: [(id: "sample/chest", at: (-2.8, 0.0, -2.3))]),
]
```

`count`: columns along x, rows along z. `spacing`: metres between them. `at`: the middle of them all (default 0). `stray`: each copy
stands off its place by up to so many metres along x and z (0). `turned`: each copy is turned by 0, 90, 180 or 270 degrees (no). `seed`:
another number, other places and turns (0). `objects` and `placed` are as in a level, their `at` measured from the middle of the copy.

`Level::parse` writes the copies out behind the level's own `objects` and `placed` and leaves `repeat` empty, so a host needs nothing
for it. Copies are called `<name>-<copy>-<part>`; a part without a name has none. A part's mistake is reported once. At most a
million parts in a repeat. The same file gives the same level on every machine: a test pins the numbers. Quarter turns only, because a sine
is not rounded alike everywhere. Not there: a repeat in a repeat, places left out, trees on land (`land.scatter`).

### Actors and props (TS1 part 2, 2026-10-18)

```ron
    objects: [
        (name: "crate", shape: Box(size: (0.6, 0.6, 0.6)), at: (3.0, 0.0, 0.0), dynamic: Some(15.0), interact: Some("open")),
    ],
    actors: [
        (id: "<host record id>", spawn: "a", outfit: Some(["<item id>", ...]),
         path: Some((points: [(x, y, z), ...], mode: PingPong, speed: 1.4, run: false, wait: 1.5)),
         action: Some((trigger: "<graph trigger>", every: 6.0, params: [("<graph float>", 3.0)]))),
    ],
```

- **Props:** `dynamic: Some(mass_kg)` makes a box a dynamic body (boxes only;
  compound props such as a legged table wait for a `Gltf` or compound
  primitive). `interact: Some(name)` is the interaction-point hook (P11),
  parsed and kept, unused.
- **Actors:** ids, outfit items and action names are the host's (opaque
  strings here); `spawn` must name a spawn. `path` modes: `Loop` (default),
  `PingPong` (ends are stops), `Once`; `wait` is the time at stops (a loop's
  first point, both ends, a one-way walk's end); `speed` m/s (default 1.4),
  `run` picks the run gait. The host maps this onto
  `sf_controller::PathFollower` (same modes). `action` fires `trigger` after
  setting `params`, every `every` seconds while the actor stands.
- `ai: true` leaves the actor to the host's own AI (no `path` or `action` with it); `watchful: true` puts it on watch; `hostile: true`
  makes it attack the player on sight, whatever its record says.
- `Level::bounds()` gives the objects' horizontal extent (hosts cover it with
  streaming content, so movers anywhere on the level are in range).

### Step lists (MQ19 capability scene, 2026-12-02)

```ron
    actors: [
        (id: "<host record id>", spawn: "a", steps: [
            Walk(to: "<spawn>", speed: 1.4, run: false, wait: 1.5),   // walk there, stand `wait` s facing its way
            Play(clip: "<host clip>", at: "<spawn>"),                 // once, its root starting on the spawn
            Play(clip: "<host clip>", hold: 4.0),                     // looped 4 s, from where the last piece ended
            Wait(seconds: 2.0),
        ]),
    ],
```

- An actor's whole script when given (no `path`, `action` or `ai` with it); the list repeats (`next_step`).
  Checked: spawns exist, speeds and times > 0, clip names not empty.
- `Play`: the host plays its clip on the whole body and moves the actor along the clip's root track from `at`
  (else from where it stands: the previous piece's end), so pieces authored on shared poses chain. A clip the
  host lacks is never replaced: the host shows a marker naming it and logs it, stands `hold` s, goes on.
  `Step::play_done` is the end rule (a once clip at its end, a held one after `hold`, both a `lead` early so
  the next piece starts before anything else plays).
- `feet: true` on the actor (MQ25, 2026-12-03): foot placement stays on while a `Play` holds the body: the host
  keeps its ground samples (`sf_controller_bevy::HeldGrounded`) and feeds each frame's root move as the
  animator's `moved`, so planted feet lock in the world. Off by default (a clip lying on furniture).
- Host: `mw_exterior_bevy/src/level/steps.rs` (Bevyrrowind spec "Life lab").

### Whose things are whose (2026-12-25)

A placed record can say `kept: (owner: "<an actor's spawn>", lock: <level>, key: "<item>", trap: "<id>")`, each part optional, and the level
`law: (authority: "<name>", jail: "<spawn>", evidence: "<placed name>")`. Ids are the host's; names of spawns and placed records are checked at
load (`sf_level/src/law.rs`). The game hands both to its crime host (`mw_crime_bevy/src/given.rs`); the sample has no crime host yet and lists
them as unread. First user: `break-in`.

## Headless runner (course tests)

`crates/sf_level/tests/course.rs`, Bevy-free, the faith-runner model
(`docs/research/animation/01-faith-runner-movement.md` §9): a level's collide
objects become a `StaticWorld` (the same triangles as the render mesh), a
`KinematicMover` steps at 60 Hz, and **input is a function of controller
state** (`Sim::run(secs, |sim| Option<LocomotionIntent>)`; `None` ends the
script), not a timeline, so scripts survive tuning. Assertions are outcomes.
Built: `ledges` obstacles (row A heights, row B thin vs deep, the 3.5 m wall)
classified by `ContextProbes` against the table in locomotion.md "Context
probes as built", heights within 3 cm; ramp onto the first platform, feet on
top within 2 cm, `DropAhead` sees the 1 m gap at the platform edge.
`tests/levels/ledges.ron` is a copy of the game's level (the game's tests
fail if they drift). Promote `Course`/`Sim` to a module (feature-gated) when
a second crate needs them.

## Meshes

`Shape::mesh()` → `MeshData { positions, normals, uvs, indices }`:
flat-shaded, counter-clockwise outward, UVs in meters along each face (a 1 m
texture tile is a 1 m square, so the grid reads scale). The **same
triangles** are the static collider: what you see is what you collide with.
Tests: normals agree with the winding, sizes and slope angles match the
parameters, UVs are meters, the validation and unknown-field errors.

## Host contract

The host (an app or a headless test) owns spawning: one render mesh per
object, one `Fixed` mesh collider on the static layer per `collide` object
(the same layer world statics use, so the controller's ground and context
probes see it unchanged), the sky and lighting, and what spawns do.
For the objects it can call `sf_level_bevy::place::LevelHost`: it builds them
under the worldspace's root, with a door's leaf and a prop's dynamic body,
undrawn where the mesh, material and image assets are missing, and returns
what each object became; marks only the host knows it adds from that list.
`place::take_down` removes the fixed bodies when the world is left.
The sample opens such a level by its file and names in its log what it
leaves out ([sample](sample.md), "Another game's level").

## Land (RF-6b, 2026-12-16; on terrain C1, 2026-12-19)

`land: (at, size, height, rough: (up and down, width), cell, material, shapes: [..], rock_material, rocks: [..], water: (cell, springs, drains), ground_layer, rock_layer)`, `sf_level::Land`; `objects` may then be empty.
- `shapes`, applied in file order: `Hollow(at, radius, floor, bank, layer?)`, `Course(points: [(at, bed, half)], bank, layer?)`, `Mound(at, radius, top, bank, layer?)`. `bank` = slope of the sides. `rocks: [(at, up, half: (x, z), yaw)]` stand on the land.
- `Land::ground(x, z)` is the one function: the drawn ground, the colliders (`mesh`, `rock_mesh`) and the host's water solve read it. `springs` m³/s in, `drains` out (held at `level`, or dropping away).
- Host: `sf_level_bevy::place::LevelHost::place_land` builds a `Mesh` land's ground, rocks and colliders and removes the colliders with the level; the water and a `Terrain` land are the game's (`mw_exterior_bevy::level::land`), for any level with a `land`. Example: `levels/river-lab.ron`.
- Changed while one stands in it: `sf_level_edit_bevy` (console `level.` commands, one object built again by `LevelHost::place_one`); saved
  with `Level::to_text`, a whole level file.
- `land_draw: Mesh | Terrain` (default `Mesh`, every level unchanged): a `Terrain` level draws its land through `sf_terrain` (`mw_exterior_bevy::level::terrain::LevelTiles`: heights = `Land::ground` at the canonical 0.5 m samples / 256 m tiles, `TerrainCamera` on a camera whose `TerrainWorld` serves the level, streamed physics chunks instead of the greybox meshes and trimesh). Its ground layers are named by record (`ground_layer`, `rock_layer`, a shape's `layer`; `Land::layer_name`): the tile layer map's palette and the macro albedo (`TerrainLayer` mean albedo) follow them, textures from the bake's global `terrain.layers`. `Terrain` needs a `land` and `ground_layer`.
- `waves: [(up, length, toward, phase)]` (2026-12-22): rolling hills under the shapes, for lands of tens of km. `up` = crest over the plain, `length` = crest to crest, `toward` = the way across the ridges, degrees from +x towards +z, `phase` degrees (90 = a crest at 0, 0). `Land::sag(spacing)` bounds what coarse samples miss of them: a host's tile bounds add it.
- `scatter: (seed, per_ha, scale: (least, most), species: [(name, height, crown, albedo, side_to_top, share, models: [(model, weight, lift)], fit_height)], clearings: [(at, radius)], highest)` (2026-12-22): trees over the land (`sf_level::Scatter`: `grows`, `pick`). The host makes them (`mw_exterior_bevy::level::scatter::LevelTrees`, an `sf_bigworld::InstanceSource` for every tier). `models` (2026-12-24): what the host finds a model by (a file or a record's id), each at its own size unless `fit_height` names metres; the numbers then only stand in for a missing one. Example: `levels/forest-lab.ron`.

## Open

- `Gltf { path }` primitive (Skein once on Bevy 0.20).
- Interaction points (doors, ladders, seats; P11): `interact` is the hook.
- Compound props (a table with legs) and cylinders as dynamic bodies.
- More course tests (vault/mantle execution once traversal actions exist,
  M4/M7; rotated copies of a course, research 01 `mesh_tests`).

## Lights and interiors (2026-10-21, light-cost lab)

```ron
    lights: Some((count: 8, layout: Grid(spacing: 4.0), at: (0.0, 3.5, 0.0), radius: 3.0, color: (1.0, 0.85, 0.6), orbit: 0.0)),
    interior: Some((ambient: (0.12, 0.11, 0.10))),
```

- `lights` (`LightRig`): `count` point lights generated from parameters, not hand-placed, so a perf sweep can
  step one variable from the command line. Layouts: `Grid(spacing)` (rows of `ceil(sqrt(count))`, centered on `at`)
  or `Ring(radius)` (a horizontal circle about `at`); `at.y` is the height. `radius` is the host's light size
  (meters; the host maps it to range and power as for its own lights); `orbit` (deg/s) turns every light about `at`
  (`LightRig::positions(t)`). Validation: count <= 1024, sizes > 0, all finite.
- `interior`: an enclosed level, no sky, sun or moon; the host shows it with this ambient (sRGB 0..=1).
- `hour`, `weather` (2026-10-26): the level's start time and a weather the host pins (its own name, e.g.
  `"clear"`), unless the command line gives one. anim-lab: clear, 12:00.
- `player_held` (2026-11-05, CB-3): items the player holds equipped in the level (host item ids; empty: its own
  equipment); the host shows them on the player while drawn. Validation: no empty ids.
- `player_items` (2026-12-14, INV1): `[(item id, count)]` the player's pack holds when the level starts, once (the inventory
  scene). Validation: no empty ids, counts > 0.
- `player_worn` (2026-12-22, worn-out gear scene): `[(item: "..", condition: Some(n))]` the player starts with and wears, put on in this
  order, once; the condition is in the host's points, left out: whole. Validation: no empty ids, no condition of 0.
- `player_equipped` (2026-12-22, archery scene): `[(item id, count)]` the player starts with in the pack and equipped, once; the
  host's own equip rules choose the slots. Validation: no empty ids, counts > 0.
- `player_known` (2026-12-22, flying-spell scene): abilities the player knows on top of their own when the level starts, once
  (host ids, e.g. spells); the first is the one readied. Left out: the player's own. Validation: no empty ids.
- `player_view` (2026-12-25, first-person scene): `Some(FirstPerson)` or `Some(ThirdPerson)`, the view the player's camera starts in
  (`sf_level_bevy::view`); they can still switch it. Left out: the host's own.
- `effects` (`EffectStands`, 2026-12-22, particle level): `effects: (per_row: 5, spacing: (3.0, 3.0), every_s: 2.5)`, a stand for
  every particle effect the host has loaded. No list: one more effect is one more stand. More fields, all with defaults: `at` (middle of
  the front row, on the ground; rows go toward -z), `size` (front stand), `rise` (each row higher), `lift` (effect over its stand), `speed`
  and `circle` (the upright circle an effect born by the metre is carried on). All play every `every_s`, one that never ends the first half
  of it. Validation: `per_row` 1..=64, sizes and times > 0, `spacing` wider than a stand.
- `heat` (`[HeatPlace]`, 2026-12-25, heat haze level): `heat: [(source: "campfire", at: (0.0, 0.3, 0.0), size: 2.0)]`, hot air of the host's
  record `source` (a plume's foot, or the middle of a layer's surface with `area`, its half sides, turned by `yaw`). Left out: size 1, no
  area, no turn. Validation: a source, a finite place, size > 0, area 0 or more.
- `cover` (`LevelCover`, 2026-12-25, foot shapes level): `cover: Some((snow: 0.8))`, snow or `ash` that lies on the whole level from the
  first moment, 0 to 1 (as deep as the host's snow gets). Held: it neither melts nor grows. Needs `climates` (the host's cells it lies on).
- `prints` (`[LevelPrints]`, 2026-12-25, foot shapes level): `prints: [(shape: "boot", from: (0, 3), to: (0, -3))]`, a line of steps already in
  the snow or ash, left and right in turn, toes towards `to`; `shape` is the host's record. Left out: `step` 0.7 m, `apart` 0.2 m, `size` 1.
- `humans` (`[HumanPlace]`, 2026-12-25, human level): `humans: [(model: "made-up", at: (0.0, 0.0, 0.0), yaw: 30.0, shape: [("legs", 1.0)],
  face: [("mouth_open", 0.5)], worn: ["shirt"])]`, adjustable people of the host's models (parametric-human.md), feet at `at`, facing +z; `does: "walk"`, what the person does by
  the host's name (human-rig.md); `head: "<name>"`, the face found for an old head (human-faces.md), with `shape` on top; `race: "lab.hill", person: 3`,
  someone of a people of the host's records, `shape` on top (human-races.md). Left out: no turn, no weights, it stands, of no people. Validation: a model, a finite place, weights with a name and a finite number.
- `body_parts` (`[BodyPartPlace]`, 2026-12-25, looks level): `body_parts: [(form: Ball(radius: 0.1), look: "skin", at: (0.0, 1.5, 0.0), color: (0.8, 0.6, 0.5))]`,
  a smooth made-up piece of a body with a look of the host's (skin-eyes-hair.md), its middle at `at`. Forms: `Ball`, `Eye(radius)`,
  `Lock(radius, length)`, `Disc(radius, thick)`. Left out: no turn, white. Validation: a look, a finite place, sizes > 0.

## Water (WL-S, 2026-11-29, water lab; built WL-1)

```ron
    water: Some((level: 0.0)),
```

- `water` (`LevelWater { level: f32 }`, `#[serde(default)]`, `None` = dry): one still water plane at world Y `level`
  (metres) over the whole level, as a flooded interior's (`water.md` "Water bodies at any height"): no waves, no
  current, no bed of its own; the level's `collide` objects are the basin (a floor below `level` is under water).
  The host gives it to its water query and draws it; the framework only carries the number. Validation: finite.
  Why a plane and not a bounded pool: every lab so far needs one body of still water, and the host's interior path
  already is exactly that (reuse, CONTRIBUTING rule 2); a bounded or wavy body waits for a lab that needs it.

## Cloth and wind

For any level (`sf_level/src/cloth.rs`), all of it plain data, one more is one more line:

- `cloths: [(kind, at, yaw, color, scale, name)]`: `kind` is the host's (opaque), `at` the upper left corner seen from the front, `yaw` 0 = its front
  toward +z, `color` sRGB (white), `scale` times the kind's size (1), `name` written under it.
- `wind: Some((speed, toward, gustiness))`: held fast against the host's weather; `toward` in degrees as a spawn's `yaw` (0 = -z, 90 = -x).
- `shelters: [(at, size, yaw, factor, edge)]`: a box, `at` the middle of its foot, with `factor` of the wind left inside, back to all of it over `edge` metres.

## Movers

`movers: [(name, from, to, speed, shape, firmness, material)]` for any level (`sf_level/src/movers.rs`): things sent on a straight way when asked, one
more is one more line. `from` and `to` are the middle, metres; `speed` m/s; `shape` is `Ball(radius)` or `Capsule(radius, length, points)`, `length` from
tip to tip, `points` `Along` its way (default) or `Upright`; `firmness` above 0 to 1 (1). They stop for nothing. The host offers them and decides
what they push: here a choice row with `options_from: "movers"`, `action: "mover-send"` has a button for each.
