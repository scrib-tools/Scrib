# Cloth in the wind (flags, banners, tents, sails)

Owner's choice 2026-12-24 (option B of `docs/reviews/sheet-cloth-2026-12-24.html`): all cloth follows the wind; flags and hanging
banners near the player also swing like real cloth when touched. Tents and sails only follow the wind. People, creatures, blows,
thrown things and arrows push. As in life, one strength slider in the test level. No tearing, no burning now. **Not clothes:** robes stay as
they are ([physics](physics.md) "Cloth").

## Goal

- One more kind of cloth is one more file; one more place it hangs is one more record or component.
- Everything reads the one wind ([weather/wind](weather/wind.md)), shelter included.
- Far away it is a vertex shader and no system touches it; out of sight it costs nothing. The near part is capped.
- The change from far to near does not show. The owner judges it, with a switch and a distance on the panel.
- Presentation only: nothing in the game reads the cloth, a co-op partner may see another fold.

## Reuse check and comparison

- **Dagor Engine** (War Thunder, Enlisted; BSD-3-Clause) bends flags in the vertex shader from the game's wind at the flag, more the further
  from the pole; length, stiffness and stretch are per flag. **0 A.D.** sways by height from one map wind, out of step per
  object. Both react to nobody: our far half. Sources in the sheet. Nothing is ported.
- **Skyrim's cloth mods** simulate up to a distance: our near half. Sources in the sheet.
- **Our robe solver** (`sf_anim/src/cloth.rs`): the method is right (XPBD in small steps, tethers), the rest is made for a walking body: only
  row 0 can be pinned, and wind is one push for all particles, so a flag leans and never flutters. A solver of its own; robes untouched.
- **Crates:** see [physics](physics.md) "Cloth" (none fits; `bevy_silk` is tied to its own meshes and has no far half).
- **In the repository:** `sf_groundcover_bevy/src/material.rs` for a wind-reading `ExtendedMaterial` with prepass, shadow and motion vectors.

## Model

**Cloth space.** A piece of cloth is a rectangle `width × drop` metres with coordinates `u, v` in 0..1. Every drawn vertex carries its `u, v`
and its distance from the sheet in a vertex attribute. So a made grid and a piece of any model go the same way, and the simulation's grid need
not match the mesh.

**The record** (`sf.cloth.kind`, a text file): size (for a made mesh), how it is held, weight per area (kg/m²), stiffness, flutter, billow (for tight
cloth), light through it, how the air grips it, whether touch may move it, height above the ground for the wind's profile. `Guess` values say so.

**How it is held** decides the far shape:

| Held | Example | Far shape |
|---|---|---|
| one side edge | flag on a pole | turns with the wind round the pole, hangs down in a lull, a wave runs outwards |
| the top edge | hanging banner | swings out as a whole, wave running down |
| several edges or corners | tent wall, sail | stays, bulges away from the wind, shivers |

**The bend** (far): position = `f(kind, u, v, wind at the holder, time, seed)`. The angle from hanging comes from the balance of air
force and weight, so a heavy cloth needs more wind. It keeps its length: the wave takes its length from the reach. The held line never moves.
Pure functions, no state, in WESL with a CPU twin, as the wind itself. Frequencies are whole cycles per hour (`quantise_hz`), or the hourly
wrap of the shader clock shows. Last frame's shape uses last frame's wind and time. Normals come from the same function by differences.

**The simulation** (near): XPBD in fixed small steps on a grid of up to a fixed number of particles, in the cloth's own frame, so an
origin shift is nothing. Pins wherever the record holds it. Wind presses on each triangle by its angle and by the wind relative to its own
motion: that gives flutter and damping. Long tethers stop stretching. A long frame drops time, never explodes.

**What pushes** (`ClothPusher`: a sphere or a capsule on any entity, how firmly it pushes). Its path since the last step counts, not
where it is now. Thick things (a body) shove the particles out of the way. Things thinner than the grid's spacing pass between particles: where
their path crosses a triangle, its corners take a share of the motion, each crossing once. The pusher never feels the cloth. The engine
knows no arrow, person or weapon: the game puts the component on them.

**Far to near.** Within the touch distance a cloth whose record allows touch gets one of a few slots, nearest first, with hysteresis. The simulation
starts from the bend's shape **and speed**. A weight per slot goes 0 to 1 with distance, and with a shortest time, and the vertex shader mixes bend
and simulation by it. A slot is freed only at weight 0. For the mix to be invisible the two must hang alike on average: a measurement test
prints how far apart they are at several wind speeds, and the bend's constants are set from it.

**Drawing.** `ExtendedMaterial<StandardMaterial, _>`: two-sided, light through it (`diffuse_transmission` with a matching `thickness`, and
`TransmittedShadowReceiver`, or a backlit cloth is lit through its own holder). Per object only a `MeshTag`: seed and slot. The slots' positions, now and
last frame, are one storage buffer. The bounding box covers every reach of the cloth.

## Soft edge (PA-13, 2026-12-26; built, off, awaiting the look)

Woven stuff is covered with short fibres. Seen from the side they catch the light: a soft bright edge. Without it a wool banner looks like paper.

**Method.** One lobe over the cloth: a cosine bent by a small matrix (a linearly transformed cosine), with the share of the light it takes. What it takes is
gone from the cloth below, so nothing glows by itself. The fits are formulas: no texture. `vendor/bevy_pbr/src/render/pbr_sheen.wesl`, two fields of
`StandardMaterial`: `sheen_color` (black: none, and no shader for it) and `sheen_roughness`. Any material may have it; garments are the next slice, after the look.

**Whose.** The kind's file: `sheen` (0 silk, 1 velvet; none by default), `sheen_roughness` (small: a thin edge, 1: a glow all over), `sheen_tint` (0 white, 1 the cloth's
colour). All values are guesses. Tunables `cloth.sheen.enabled` (false) and `cloth.sheen.strength`.

**Numbers** (computed): the lobe gives back 1.00 of what it takes, for roughness 0.1 to 1. At roughness 0.5 it takes 0.03 of the light seen head on, 0.43 at a slant of
78 degrees and 0.66 at the rim.

**Known limits.** No sheen under rectangular lights and in the deferred pass (cloth is drawn forward). The sky's mirror image on the cloth is not dimmed below the fuzz: at 4 % of the light of a rough cloth
too little to see. The tint takes the cloth's colour, not its picture: a banner with a texture and a white colour gets a white edge.

### Industry comparison

| Who | What | Ours |
|---|---|---|
| [Zeltner, Burley, Chiang 2022](https://tizianzeltner.com/projects/Zeltner2022Practical/sheen.pdf), used in Disney's films | the lobe above, from a volume of fibres, light bounced between them included | match, by formulas in place of the 32 x 32 table |
| [MaterialX](https://github.com/AcademySoftwareFoundation/MaterialX/blob/main/libraries/pbrlib/genglsl/lib/mx_microfacet_sheen.glsl) @ 9c46eb27d3ec | the same lobe with fitted formulas | the formulas are these |
| [glTF `KHR_materials_sheen`](https://github.com/KhronosGroup/glTF/blob/main/extensions/2.0/Khronos/KHR_materials_sheen/README.md) @ 748284ce8a88 | a colour and a roughness; the "Charlie" lobe of 2017; what is below is scaled by `1 - max3(colour) * E(NdotV)`, direct and indirect | the same two fields and the same scaling, another lobe; the mirror image of the sky is not scaled (above) |

### Reuse check for the soft edge

Bevy 0.20 has no sheen (no hit in its material or its lights) and no crate adds one. The formulas are MaterialX's, which takes them from `github.com/tizian/ltc-sheen` (both Apache-2.0,
`THIRD_PARTY_NOTICES.md`). It goes where our skin already changes the answer to one light (`pbr_lighting.wesl`). Proof: `sf_cloth_bevy/src/sheen_tests.rs`, a CPU twin and a
drawn sheet against it. Scene `level-cloth-lab`, check CLO-2.

## Lights seen through cloth (BG-634, 2026-12-26; built, off, awaiting the look)

The light that comes through was spread evenly, so nothing showed where the sun or a lamp stands. The research and its numbers:
[cloth-light](../research/cloth-light-2026-12-26.md).

**Method.** What comes through (`light_through`, unchanged in all) is split in three, for each light:

1. **Straight on, through the gaps** (`gaps`): the sun's own disc, as large as the sky draws it and `gaps` times as bright, without the cloth's colour. The shader knows where the sun is, so the
   cloth stays solid. **The sun only:** a directional light whose `SunDisk` shines. The moons have none, the lightning now neither, a lamp has no size.
2. **Bent a little** (`glow`, of the rest): a lobe round the straight way, half as bright at `glow_deg`, for sun, moon and lamps. It is measured: it gives back what it takes.
3. **Evenly:** what is left, as before. Light from all round (sky, probes) comes out as before.

From a slant less comes through, `cos^B` with `B = max(-0.5 ln(max(share, 0.01)), 0.35)`. The shadow is the one the light through it always had, looked up behind the cloth.
`vendor/bevy_pbr/src/render/pbr_through.wesl`, three fields of `StandardMaterial` (`through_gaps`, `through_glow`, `through_glow_angle`); both shares 0: no shader for it. Leaves and paper may have it too.

**Whose.** The kind's file. Guesses, no source gives a width for a textile:

| | gaps | glow | glow_deg | so |
|---|---|---|---|---|
| flag | 0.08 | 0.5 | 25 | a clear disc, a strong glow |
| banner | 0.02 | 0.3 | 35 | a disc through the loose weave, little glow |
| sail | 0.005 | 0.4 | 30 | a fainter disc, a soft glow |
| tent wall | 0 | 0.1 | 45 | no disc, hardly a glow |

Tunables: `cloth.through.enabled` (false), and three factors on the kinds' values: `.sun` (gaps), `.glow`, `.width`.

**Known limits.** No glow under rectangular lights and in the deferred pass. The sun glare reads the depth, so cloth puts it out. A fold of two layers stands in its own shadow. A disc on moving
cloth has the cloth's motion vector, not the sun's: whether that smears is a question of the look.

### Industry comparison of the light through

| Who | What | Ours |
|---|---|---|
| [Zhu and others 2023](https://sites.cs.ucsb.edu/~lingqi/publications/paper_sig23cloth.pdf) (offline) | gaps, a lobe and an even part, per thread | the same three, per cloth |
| [Filament](https://github.com/google/filament/blob/main/shaders/src/surface_shading_model_subsurface.fs) | one lobe toward the light, not measured | the lobe, measured |
| [Skyrim Community Shaders](https://github.com/doodlum/skyrim-community-shaders) (True PBR, `PBR.hlsli`) | the same lobe, half at about 23 degrees for all | a width per kind |
| [EnergyPlus](https://github.com/NREL/EnergyPlus/blob/develop/src/EnergyPlus/WindowEquivalentLayer.cc) `FM_BEAM` | how fabrics let less through from a slant | its exponent |

No shipped game was found that documents the disc.

### Reuse check for the light through

Bevy 0.20 has the even part (`diffuse_transmission`) and see-through glass (`specular_transmission`: another pass, blur for all of it), no lobe. Of the crates found (crates.io,
2026-12-26), `bevy_feronia` 0.10.1 has a glow for leaves (`src/extension/fragment.wesl` `calc_sss_lighting`, after a GDC talk of 2011): a second loop over the lights and their shadows beside Bevy's, not
measured, no disc. Ours adds to the loop that is there. The formulas are the sources' above; no code is taken. It goes where the soft edge went (`pbr_lighting.wesl`). Proof: `sf_cloth_bevy/src/through_tests.rs`, a CPU twin and a drawn sheet against it. Scene `level-cloth-lab`, check CLO-3.

## Owner

- Cloth: the choice at the top of this page (option B of [the sheet](../../../docs/reviews/sheet-cloth-2026-12-24.html)). Movement and pushing passed on 2026-12-26: "movement is good".
- Soft edge: Owner, 2026-12-26, choosing from the page `docs/reviews/papers-2026-12-26.html`: "to add to the todolist right now". Off in the game until its look (CLO-2) and its cost passed.

- Lights through cloth: Owner, 2026-12-26: "the sun disk doesn't show through the clothes at all, it should"; from the page `docs/reviews/cloth-light-2026-12-26.html`: "for the light through fabric :B. disk but
  only the sun I think, not the other light sources". Off in the game until its look (CLO-3) and its cost passed.

## Tunables (`cloth.`)

`enabled` (off in the game until the owner passed look and cost), `strength` (1 = as in life), `touch` (the near half), `touch_distance_m`, `touch_keep_m`,
`blend_m`, `blend_s`, `max_near`, `push_fastest_mps`, `push.*`, `sim.*`, all wired live.

## Slices

1. Shelter in the wind field. 2. `sf_cloth`: record, bend, its WESL twin, a made mesh. 3. `sf_cloth_bevy`: material and plugin, wind only. 4. Test level
`cloth-lab`: flag, banner, tent wall, sail, lamp behind cloth, sheltered corner (1-4 built; the level awaits the owner, CLO-1). 5. The solver in `sf_cloth`, with pushers (built). 6. The near half in
`sf_cloth_bevy` (built). 6b. Thrown things, an arrow and a walking body in the level (built, awaits the owner, CLO-1). 7a. What pushes in a running game (built, off with the rest). 7b. A data file
that names which model parts are cloth: 7b-1 the record and the geometry (built, `sf_cloth`); 7b-2 hanging them in the streamed world (built, off with the rest).

## As built (slice 2: `sf_cloth`)

**API.** `ClothKind` with `check()`, `Held::hold() -> Hold` (`Left`, `Right`, `Top`, `Tight`), `register_kinds`, `Library::refill`.
`ClothParams::new(kind, size_m, &BendSettings)` packs one kind in one size (twelve `vec4`, `to_array()` to upload); `BendSettings::read(&Tunables)` is
`cloth.bend.*` and `cloth.mesh.*` (`TUNABLES`); `DRAWING_TUNABLES` are `cloth.enabled`, `strength`, `roughness`, `thickness_m`. `bend(params, uv, frame, air)` and
`surface(params, (u, v, offset), ..) -> (position, normal)`, in the shader (`WESL`) `cloth_bend` and `cloth_surface`: metres from the corner
(0, 0), world axes, +Y up. `ClothFrame` = the flat sheet's axes; `ClothAir` = wind, strength, time, seed 0-1. `ClothMesh::new(kind, ..)`, `reach(..)`.

**Example** (four kinds in `sf_cloth/src/tests.rs`; none is shipped before slice 4):

```ron
[define(kind: "sf.cloth.kind", id: "pennon", value: (
  size_m: (1.5, 1.0),        // width, drop. Left out: the cloth is a piece of a model, its size comes from there
  held: (edges: [Left]),     // Left | Right | Top | Bottom; points: [(u, v)] for corners and lashings
  weight_kg_m2: 0.12,        // Guess
  stiffness: 0.1,            // 0 silk, 1 a board. Guess
  air_grip: 0.2,             // drag coefficient. Guess
  flutter_deg: 35,           // Guess
  light_through: 0.3,        // Guess
  touch: true,
  wind_height_m: 5,
))]
```

A sail is `held: (points: [(0, 0), (1, 0), (0, 1)]), billow: 0.1`. Points along one side hold like that side. Refused with a reason: held by
nothing, at one point or along the bottom only; `billow` on loose cloth.

**The maths.** `load` = ½ · air density · `air_grip` · speed² / (`weight_kg_m2` · g), the air's force in weights.

- *Loose cloth* is two families of threads. One lies along the held line, the other is a sum of unit steps out from it (8 Gauss-Legendre steps), so
  both keep their length by construction (measured with waves, 0-40 m/s: within 1.1 %) and the held line cannot move.
- *From a side:* a thread pulled by its weight and an equal push along the wind is straight: tan(angle) = load. In calm it hangs in folds
  (`fold_deg` off straight down, turning back and forth by `fold_turn_deg`) that fade as it lifts.
- *From the top:* the wind across the sheet lifts it, across the thread too: sin(angle) / cos²(angle) = load, solved in closed form
  (`cloth_balance`). The air's grip along the sheet (`cloth.bend.along_grip`, a share of `air_grip`) slants the threads along the bar, so a
  banner edge-on to a storm streams along it (since slice 5; before, it hung straight down in any wind along its wall). The law of the force is MoorDyn's transverse drag (`source/Line.cpp:1535` at bfc8a99); the balance is ours.
- *Tight:* depth = `billow` · shorter side · `cloth_balance(load through it)` · a share that is 0 at every held edge and point and 1 where it is
  freest. A level one sags by its weight. It does get longer, 3.2 % at the deepest allowed (`billow` 0.1).
- *Waves:* three, light, middling and strong wind's, each at a fixed frequency (whole cycles an hour); only their shares change with the wind,
  so no phase jumps. A wave turns the thread, so it takes its length from the reach. All that has a direction fades with speed² towards calm.

**Next to Dagor's flag** (`prog/daNetGame/shaders/rendinst_flag.dshl` at 9639942): it pushes points along the flag's normal and rescales their
distance from the pole, with `sin(sway_speed · wind speed)`; ours turns with the wind, knows weight, keeps the length along the cloth.

**Known.** Strong wind makes a banner that hangs edge-on swing from one side to the other within about ten degrees of turn (the balance says so; no
jump). The free end's sway is widest near 3 m/s and gets quicker, not wider, above it. A surface costs three bends (48 samples along the thread).

## As built (slice 3: `sf_cloth_bevy`)

**Use.** `ClothPlugin`; the host fills `ClothLibrary` and puts a `Cloth { kind, look: (color, texture), piece }` on an entity whose transform is the
upper left corner (+X width, -Y drop, +Z front). `Hung::drawn()` says whether it hangs; a refused one says why in the log. Records and tunables
reach what hangs in place. Off: no system runs, no mesh or material is left.

- **Shared:** one mesh a kind, one material a kind, scale and look. Per cloth a transform and a `MeshTag` (`tag(seed, slot)`: bits 0-15 seed from the absolute
  place, 16-23 simulation slot, 0 = none, not read yet, 24-31 free).
- **Vertex:** the mesh's positions are not read. A vertex is `ATTRIBUTE_CLOTH` (`u, v, off`), at location 10 in every stage. The uniform (`ClothUniform`)
  holds the sheet's corner and axes in the mesh's space, so a made mesh and a model's piece go the same way.
- **Wind:** once per cloth, at the middle of what holds it (tight cloth: its own middle), at `wind_height_m`. Motion vectors: last frame's wind, time and transform.
- **Scale:** a uniform one is a cloth of that size (new `ClothParams`); one that stretches, shears or mirrors is refused.
- **A piece of a model:** `fit_mesh(mesh, top, front)` (`sf_cloth::fit`: the thinnest direction, then the smallest rectangle, turned so that its top is
  nearest to `top`). For what is modelled flat and roughly rectangular. The host hides the model's own piece, and shows it when cloth is off (slice 7).
- **Lamp shadow cache** (`sf_sky_bevy`): it would freeze cloth as still scenery. The game adapter must put `LampShadowMobility::Movable` on every `Cloth`.
- **Known:** a texture's holes are drawn filled (no alpha mask). Colour and texture belong to the cloth, not to the kind.

## As built (slice 4: the game side and `cloth-lab`)

`GameClothPlugin` (`mw_fx_bevy`) fills the library and marks every `Cloth` as moving for the lamps' and the sun's kept shadows. A level's `cloths`,
`wind` and `shelters`: `test-levels.md` "Cloth and wind". How to use both: the wiki page `docs/wiki/engine/cloth.md`. Motion vectors against the CPU
twin on a software driver, still and carried: at most 0.06 pixels off at 1.0-1.3 pixels a frame.

## As built (slice 5: the solver)

**API** (`sf_cloth/src/sim.rs`). `ClothSim::new(kind, size_m, &BendSettings, &SimSettings)`; `seed(&frame, &air)` starts from the bend's place and speed;
`update(dt, &frame, &air, &[Pusher])`; `positions()` (metres from the corner (0, 0), world axes, row by row from the top), `points()` across and down,
`at(uv)` between them. `Pusher { was, now, radius_m, firmness }`: the two ends of a middle line (alike for a ball) at the last update and now, from the
same corner. At most `MAX_PARTICLES` (256) points. A changed kind or tunable: a new `ClothSim`, seeded again. `cloth.sim.*` = `SIM_TUNABLES`, read by
`SimSettings::read`, bound by `sf_cloth_bevy`. `remake(..)`: other settings or another kind, going on from where it is.

**Method.**

- XPBD, 240 steps a second, at most 16 a frame, one pass over bending, shear and length in each. Compliance and the pull to the hold ("long range
  attachment") are done as Jolt does them (MIT, `SoftBodyMotionProperties.cpp` at f1b2b0a); nothing ported. What stretch is left goes outwards from
  the hold, three times, and takes speed away but never gives any.
- Air per face, across it and along it, by the wind relative to its own motion; never more than takes the face along. NvCloth's drag goes to nothing
  edge-on (`SwSolverKernel.cpp:457` at 6e86b18), so the share along the sheet is ours: for a flag the kind's `air_grip`, for a banner
  `along_grip` of it. Both then rest where the bend hangs. Eddies press from side to side in step with the bend's waves (`cloth.sim.flutter`), by
  their own speed times a fixed one (`cloth.sim.eddy_mps`, slice 6), not squared: squared, a light wind's pressed with next to nothing.
- Stiffness 0-1 runs from soft to stiff evenly in the exponent, for shear and for bending. Shear is soft, as the bend has it free.
- Thick bodies: their way in a step is cut into pieces of half a radius; no point ends a step inside. Thin ones (radius + gap under 0.71 of the
  spacing): a face they come to stick in, or pass, takes a share of the difference in speed, once.

**Near against far**, `near_and_far_hang_alike` (24 s at 60 frames a second, the last 16 s averaged). Mean distance (m), then the angle from hanging near / far:

| m/s | flag 1.5 × 1 m | banner 0.8 × 2 m, wind across | banner, wind along it |
|---|---|---|---|
| 0 | 0.183, 1° / 11° | 0.009, 0° / 0° | 0.009, 0° / 0° |
| 1.5 | 0.076, 17° / 19° | 0.011, 21° / 21° | 0.011, 4° / 4° |
| 3 | 0.020, 45° / 44° | 0.014, 48° / 48° | 0.011, 16° / 16° |
| 5 | 0.013, 69° / 69° | 0.013, 64° / 64° | 0.010, 38° / 39° |
| 8 | 0.026, 81° / 82° | 0.033, 76° / 74° | 0.016, 63° / 64° |
| 12 | 0.017, 86° / 86° | 0.095, 84° / 79° | 0.012, 77° / 78° |
| 18 | 0.030, 88° / 88° | 0.020, 83° / 83° | 0.011, 84° / 85° |
| 25 | 0.029, 89° / 89° | 0.021, 85° / 85° | 0.010, 87° / 87° |

How far the free end sways, near / far (m); in brackets near before `eddy_mps`:

| m/s | flag | banner, wind across | banner, wind along it |
|---|---|---|---|
| 1.5 | 0.008 (0.003) / 0.051 | 0.019 (0.018) / 0.064 | 0.060 (0.001) / 0.064 |
| 3 | 0.084 (0.010) / 0.150 | 0.090 (0.119) / 0.131 | 0.203 (0.015) / 0.126 |
| 5 | 0.139 (0.028) / 0.123 | 0.060 (0.086) / 0.093 | 0.196 (0.022) / 0.073 |
| 8 | 0.048 (0.021) / 0.099 | 0.114 (0.343) / 0.071 | 0.025 (0.006) / 0.031 |
| 12 | 0.027 (0.026) / 0.068 | 0.525 (0.588) / 0.050 | 0.011 (0.003) / 0.011 |
| 25 | 0.013 (0.248) / 0.061 | 0.014 (0.646) / 0.055 | 0.001 (0.001) / 0.003 |

The banner edge-on was 1.3 m off at 25 m/s before the bend got its grip along the sheet.

**Known.**

- *Calm flag:* the bend hangs in folds, the simulation in a narrow bundle at the pole: 0.18 m off on average, 0.34 at most.
- *How far the end sways* agrees only roughly (table): a flag at 1.5 m/s hardly sways near, and a banner across 12 m/s still flaps by itself.
- *Tight cloth* stretches too much between its holds (single links +12 % at 8 m/s, +27 % at 25) and hangs 0.05-0.11 m from the bend. Not for touch as is.
- *Length:* whole threads within 1.5 % up to 8 m/s, 4.3 % at 25 (a banner); single links up to 7 %.
- A holder that moves takes the cloth along without a swing (as the bend does); one that turns swings it, over `snap_deg` in a frame it goes along.
- A held point sits at the nearest grid point. No cloth against cloth, no friction on a body, a face between points can dip into a small body.
- A body standing in the cloth when it starts pushes it out in one step, neighbours then move at up to 7 m/s.
- Positions move in whole steps: above 240 frames a second some frames repeat.

**Cost** (`what_it_costs`, one cloth of 176 or 189 points, 1/60 s, test profile (opt-level 1, debug assertions), a cloud machine): 93 µs, with four
pushers at it 97-118. Not measured in a release build.

## As built (slice 6: the near half, `sf_cloth_bevy/src/near.rs`)

**Use.** A host puts `ClothPusher { ends, radius, firmness }` (`ball`, `capsule`) on an entity. `NearCloths::count()` and `of(entity) -> (&ClothSim, weight)`.

- **Slots:** cloths whose kind has `touch` and is not tight, on a layer the game's camera (`GameView`) sees, by the distance of the flat sheet's middle.
  One with a slot counts as `touch_keep_m` nearer than it is. The weight goes to `(touch_distance_m - away) / blend_m`, at most `1 / blend_s` a second; it
  begins at 0 and a slot is given back when this and last frame's weight are 0. A cloth that is gone or hung anew loses it at once.
- **Out of view** nothing changes: its shadow may be in view, and it must not have stood still when the camera turns back. `max_near` bounds the cost.
- **Pushers:** place now and at the last update, each less the cloth's corner of the same frame, so an origin shift cancels out. No way in the first frame, nor
  above `push_fastest_mps`. What is despawned pushes no more: its last piece of way, into what stopped it, is told by hand (`ClothPushes`, 6b). One with its own `RenderLayers` pushes only cloth on one of them.
- **Buffer:** binding 102, room for 16 slots (131 kB) of a header and 2 × 256 points, this and last frame's; only slots up to the last used are
  written, and its size never changes, so Bevy writes in place (`bevy_render/src/storage.rs` `prepare_asset`) and no bind group is rebuilt.
- **Shader:** Catmull-Rom through the points, straight on beyond the edges; its slopes and the bend's differences are mixed by the weight, then the normal is
  taken. At weight 1 the bend is not asked. Motion vectors: last frame's points, weight, wind and transform.
- **Bounds:** the ball of `reach`, larger when a push takes a point out of it.
- **None near:** one distance a frame per cloth that can be touched, no simulation, no upload.

**Measured on a software driver** (llvmpipe): motion vectors of a carried near flag at weight 0.2, 0.8 and 1 are at most 0.06 pixels off the CPU's, at 0.7-1.2 pixels a
frame. The seam's look and the cost in the game: not measured, not seen.

## As built (slice 6b: what pushes in `cloth-lab`)

- **`ClothPushes`** (a public list, `near.rs`): whole ways of this frame for what is no entity or is gone by its end. `ClothPush { was, now, radius, firmness,
  layers }`, the two ends of the middle line before and after. Add before `ClothSystems::Near`; read once, emptied every frame, cloth near or not, on or off.
- **Its places are absolute** (`WorldPos`), so no frame's origin has to be named; `was` is turned to last frame's, `now` to this one's (`WindOrigin`), which the
  host must keep current. No speed limit: a told way is a way. One thing never comes both ways in a frame.
- **In the level:** `movers` (test-levels.md "Movers"), a frame at each end, so their whole way pushes. The player's body pushes with its
  `CharacterCapsule` (since slice 7a by the engine's plugin, as in the whole game).
- **The banner hangs 0.8 m lower** (2.6 m): at 3.4 m the level's gusts held it over a walker's head. 28 starts, 5 s apart: ball and arrow met it 28 times, the
  walker 26, the ball at the flag 25. One start each, farthest a point got from where it is without them: ball 0.97 m, arrow 0.20 m, walker 1.39 m, flag 0.56 m.

## As built (slice 7a: what pushes in a running game, `sf_cloth_push_bevy`)

`ClothPushPlugin` reads what the engine itself moves, so any game on it has this without a line of its own. No system of it runs while `NearCloths::count()` is 0.

- **People and creatures:** a `ClothPusher` on every root with a `CharacterCapsule` or a `Mover` (not `Dormant`), as large as that capsule. One the host put there
  stays. Limbs push nothing by themselves: only the optional Delirium layer writes `BodyProxies`, ordinary characters have none.
- **Flights** (`Projectiles`), a spell's bolt too, **blows** (`BladeSwept`: from the body's axis to the blade's end, so with the arm) and **loose things** (every awake dynamic body
  within reach, `NearCloths::reached`: thrown by hand, knocked over, a falling body's limbs; a capsule along its longest side).
- **In time:** these three move in the fixed step and are drawn between its last two ticks. `track.rs` keeps their places by the time of the tick and tells each frame the way it shows, so
  the speed is right at any frame rate, and the last piece up to where an arrow struck is told. A frame of several ticks gets the straight line between their ends.
- **Switches:** `cloth.push.bodies`, `.flying`, `.blades`, `.loose` (0-1, how firmly; 0 = passes through).
- **Measured headless** (a 1.5 × 1 m flag in 12 m/s, farthest a point got from where it is without them): an arrow at 60 m/s 0.10 / 0.09 / 0.08 m at frames of 4 / 16 / 40 ms, a blow
  0.11 m, a thrown ball 0.40 m, a body 1.75 m.
- **Known:** a carried thing pushes only through its holder; a flight that was in the air before a cloth swung begins to push from there on. Cost in the game: not measured.

## As built (slice 7b-1: which parts of a model are cloth, `sf_cloth`)

Bevy-free; 7b-2 below reads it.

- **Record `sf.cloth.parts`** (`parts.rs`, registered by `register_kinds`): `models: (words, starts)` by the model's file name, any case; `parts`, a list of `materials` (the
  material's name or its texture's file name; left out = every part), `cloth` (a kind), `top` (default up), `front`; `order`. The lowest `order` counts, then the first id; empty `parts` = no
  cloth. `PartsLibrary::refill` keeps the last good version of a refused rule.
- **`sheets(part, rule, kind, rest, smallest, settings)`** (`piece.rs`): splits a part into its connected pieces (corners within 0.1 mm are one), lays each on its sheet, keeps of
  back-to-back copies the one that looks to the front, and halves edges down to the made mesh's cell. All pieces or none: a solid one, a small one or one lying level without a `top` refuses the part.
- **Front left out:** cloth held at one side gets that side next to the rest of the model (`rest`, from `Geometry::middle`), because the model's winding says nothing about the pole. Other
  cloth looks where its largest triangle does.
- **Known:** two sheets a little apart, not joined, are two cloths.

## As built (slice 7b-2: cloth in the streamed world, `sf_cloth_world_bevy`)

`ClothWorldPlugin`; the host fills `ClothRules` as it fills `ClothLibrary`. In the game `GameClothPlugin` does both; rules: `bevyrrowind/base/records/cloth/parts.ron`, all guesses.

- **Geometry** (`model.rs`): the drawn mesh keeps no vertices in main memory, so an own loader reads the cooked model again (Bevy picks a loader by the type asked for). `sheets` runs in a task.
- **Which placements** (`world.rs`): `LodChain::of` names placement, worldspace and model. An observer notes new parts, only while cloth is on. A stretched or mirrored placement keeps its part.
- **Drawn by the static scene:** `Streaming::covered`; `PromoteToEntity` is sent only once the model's cloth is made. Promotion is one way: after a switch off the entity stays until its cell unloads.
- **Hanging:** `Cloth` entities beside the model's parts, at the same transform, layers and reach. Once all cloths of a material hang, the parts of every level drawn with it are hidden in that frame
  (also where the graphics card culls). One refused cloth takes the others of its material down.
- **Taking down:** a marker on the own parts; when the last goes (unload, removal, change of the world), so do the cloths, and the model's meshes with its last placement. Another rule, kind,
  `cloth.bend.*` or `cloth.parts.smallest_m` starts anew: the own parts are drawn until the new cloths hang.
- **Sleeping worldspaces:** nothing is hung there until they wake. No test covers this.
- **Not covered:** members of a precombined cell mesh (static scene off), models drawn uncooked (animated).
- **Known:** the first cloth on screen may be missing until its pipeline is compiled, the own part is hidden by then. Emissive and normal maps of the own part are dropped.

## Tests

Held points do not move; length kept within a few percent; calm hangs, wind lifts, heavier lifts less; seeds out of step; no jump at the clock's wrap; WESL
parses and matches the CPU twin where a graphics card exists. Solver: no NaN after long frames, comes to rest in calm, a body is
never inside it, a thin fast thing pushes at any frame rate, one crossing pushes once, nothing runs without a near cloth. The look is the owner's.

## Risks

- The seam from far to near: see the measurement above; the owner's eye decides.
- Morrowind's models may hold cloth and pole in one mesh; then the part cannot be told by name and needs a rule in data. Checked on the laptop.
- Shadow caches that treat scenery as still would freeze or smear a moving caster. To check in the lab level.
