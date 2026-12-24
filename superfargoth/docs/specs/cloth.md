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

## Tunables (`cloth.`)

`enabled` (off in the game until the owner passed look and cost), `strength` (1 = as in life), `touch` (the near half), `touch_distance_m`, `blend_m`,
`blend_s`, `max_near`, all wired live.

## Slices

1. Shelter in the wind field. 2. `sf_cloth`: record, bend, its WESL twin, a made mesh. 3. `sf_cloth_bevy`: material and plugin, wind only. 4. Test level
`cloth-lab`: flag, banner, tent wall, sail, lamp behind cloth, sheltered corner. 5. The solver in `sf_cloth`, with pushers. 6. The near half in
`sf_cloth_bevy`, thrown things and an arrow in the level. 7. Game side: pushers on people, creatures, weapons, thrown things; a data file that names
which model parts are cloth.

## Tests

Held points do not move; length kept within a few percent; calm hangs, wind lifts, heavier lifts less; seeds out of step; no jump at the clock's wrap; WESL
parses and matches the CPU twin where a graphics card exists. Solver: no NaN after long frames, comes to rest in calm, a body is
never inside it, a thin fast thing pushes at any frame rate, one crossing pushes once, nothing runs without a near cloth. The look is the owner's.

## Risks

- The seam from far to near: see the measurement above; the owner's eye decides.
- Morrowind's models may hold cloth and pole in one mesh; then the part cannot be told by name and needs a rule in data. Checked on the laptop.
- Shadow caches that treat scenery as still would freeze or smear a moving caster. To check in the lab level.
