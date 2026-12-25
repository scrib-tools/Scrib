# Prints with the shape of the foot

Status 2026-12-25: researched and designed; code follows on `claude/after-foot-shapes`. Switch `surface.prints.enabled` (off in the game), scene `level-foot-shapes`.
Part of [surface-weather.md](surface-weather.md) "Trails (W6)".

## Goal
Prints in snow and ash show who walked: boot tread, bare foot, paw, claw, hoof, left and right. A shape is a file; a creature or a shoe names its shape in its data; one more
shape needs a file. Without a shape the ellipse of today stays. A print far away costs nothing more than now.

## Industry comparison
Code opened on 2026-12-25, at these commits. The talks on Batman: Arkham Origins (slideshare) and 80.lv were blocked in this session; nothing is claimed from them.

- **[Dynamic Terrain Deformation](https://github.com/1001Bits/dynamic-terrain-deformation/tree/94cbd27)** for Fallout 4 (GPL-3.0-only: ideas only, no code). `src/FootprintProfiles.h`: six shapes (boot, paw, claw,
  hoof, machine, heavy), chosen by the kind of creature, each with its own length, width and depth. `src/Clipmap.h`:15-24: two square maps of 2048 texels around the player, a fine one and one 5 times wider for the
  distance. `src/ClipmapUpdateCS.h`:20-45, 584: the sole is a height picture, mirrored for the left foot; one mask gives the sunk core and the rim. `src/FootGeometry.h`:36, 86: left or right from the bone's name, else from its side.
- **[Snow Deformation](https://github.com/kirbycope/snow-deformation/tree/1fd29fb)** for Godot (MIT), `addons/snow_deformation/shaders/snow_update.glsl`: ellipses and capsules in one map (default 1024 texels), deeper at the heel than at the toe,
  edges roughened by noise fixed to the world, a fresh print flattens the rim that stood in it.
- **[Skyrim Community Shaders](https://github.com/community-shaders/skyrim-community-shaders/tree/b0451bf)** (GPL-3.0): its `features/` folder at this commit has no snow deformation; not a source here.

| | Terrain Deformation | Snow Deformation | Ours today | Ours after this |
|---|---|---|---|---|
| Shapes | six, in code | ellipse, capsule | ellipse | any number, files |
| Left and right | mirrored picture | turned only | no | mirrored |
| Fine map near the eye | yes | one map | no (6.25 cm) | yes (1.56 cm, 16 m) |
| Coarse map far off | yes | whole-map mode | 64 m | 64 m, unchanged |

## Reuse check
- Bevy 0.20 has decals, but a decal paints over a surface; it cannot cut the cover, which is what our prints do. No crate found that does it.
- Ours: the trail ring (`sf_surface/src/trail.rs`, `sf_surface_bevy/src/trail.wgsl`) gives the torus addressing, the refill and the profile. They are used again, at a finer texel. Its texel (6.25 cm) cannot hold a toe (2 to 3 cm).

## Owner
2026-12-25, on a list of ideas: "let's do 1-2-3 and moss on stones + archers and mages that take cover" (2 = footprints with the shape of paws, claws and boots).
How clear the prints are, and whether mud takes them: `docs/reviews/sheet-foot-shapes-2026-12-25.html`, no answer yet. Every option needs slices 1 to 3.

## Design
**The file.** Record `sf.surface.print`: `half_m` (half length, half width at body scale 1), `relief_m` (how much cover stays between the toes or treads) and `parts`, a list of ellipses, boxes and capsules in the
right foot's own frame (along -1..1, across -1..1). At load the parts become a 64 x 64 picture of two channels: distance to the outline (parts melted together, a little wider), and the pressed pattern.

**The fine ring** (`sf_surface/src/print.rs` with its CPU twin, `sf_surface_bevy/src/prints.rs`, `prints.wgsl`): 1024 texels of 1/64 m around the camera (16 m), a torus like the trail ring. R depression, G lip, B cover left
at the bottom by the pattern (m), A 1 where a shaped print or its rim lies. A newer print replaces the pattern of an older one under it. Refills like the trail ring. The pass runs only when there is a print, a refill or the window moved.

**Coming back.** The CPU remembers the last `surface.prints.memory` prints. One that enters the ring again is pressed again, only into the texels that entered, less what has snowed since.

**Shading.** Where A is set, the fine ring's R and G take the place of the coarse ones in `surface_apply_cover`; the pattern stays on top of the ground, also over the capture of the foot itself (the
trail ring's B), which would wipe toes out in thin snow. Over the outer 2 m of the fine ring it blends to the coarse print. The geometry keeps the coarse ring: no new motion vectors.

**Who asks.** A message `PrintMark` beside `TrailStamp` (place, facing, scale, shape, left). The game's adapter finds the shape: worn boots, else the race's or creature's own, from a file; none: only the ellipse.

## Slices
1. Record, picture, CPU twin, tests (`sf_surface`).
2. Pass, binding, shading, switch, tunables (`sf_surface_bevy`, `bevy_pbr` patch "SW").
3. Adapter data and the scene `level-foot-shapes`: one lane of snow per shape.
4. After the page's answer: strength of the relief; mud by wetness.
