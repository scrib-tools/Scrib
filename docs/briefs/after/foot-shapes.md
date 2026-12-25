**For the owner:** nothing to look at yet. The ground can now hold sharp prints with toes and treads, but no foot in the game leaves one until the next slice; then the scene is `level-foot-shapes` and the switch `surface.prints.enabled`.

Spec: `superfargoth/docs/specs/foot-shapes.md`. Branch `claude/after-foot-shapes`. Slices 1 and 2 are built, slice 3 is not started.

## What works (tests run on Linux, 2026-12-25)
- `sf_surface/src/print.rs`: record `sf.surface.print` (`PrintShape`), its picture, the CPU twin, the memory of prints. 10 tests green.
- `sf_surface_bevy/src/prints.rs`, `prints.wgsl`: ring of 16 m at 1/64 m, tunables `surface.prints.enabled` (off), `.memory`, `.relief`, `.scale`, all live. The pass equals the CPU twin on lavapipe (ignored test
  `the_gpu_ring_is_the_cpu_ring`; it runs the shader with full floats in place of the half floats the game uses).
- Shading in `layer.wesl` (`surface_print_of`, `surface_print_cut`), mesh-view binding 58, uniform slots 25 and 26. The shaders link and validate per preset. The shading itself has only run as its CPU twin.

## Different from the spec, on purpose
- A is not a plain 1: it is how much of the print the snow has not filled yet, so the oval underneath cannot show again before it is gone.
- The game's snow is 0.45 m deep, so a 1 cm tread would have been invisible: what is left at the bottom counts as opaque from 2 cm (`PRINT_OPAQUE_M`), and the slope of a wall is capped at 2 (`PRINT_MAX_SLOPE`). Both are guesses about the look.
- `PrintMark` carries the body's `scale` and the oval's `half_m`; the shape is a `RecordId`.

## Nobody has seen
Any of it on a screen. No frame cost measured.

## Next: slice 3, in this order
1. Register the kind: `sf_surface::print::register_kinds(db)` in `mw_mods/src/lib.rs` near line 742. Fill `PrintShapes::set` at start and when `LiveRecords` changes: copy `mw_exterior_bevy/src/item_surfaces.rs`.
2. `bevyrrowind/base/records/foot_prints.ron`: boot, bare foot, paw, claw, hoof, and rules (worn boots, race, creature) to a shape. A small adapter puts `FootShape(RecordId)` on the animator's entity.
   Worn boots are already followed by `boots_footwear` in `mw_audio_bevy/src/lib.rs` (about line 330 to 370): use the same source.
3. `foot_stamps` in `mw_exterior_bevy/src/trails.rs`: write a `PrintMark` beside the `TrailStamp`. A body faces +Z, so its right is -X: `left = model.x > 0`. Check it against a rig.
4. The level, its kit, the `scenes.ron` entry with the switch on and a panel (switch, relief, size), the visual-check entry.

## Lines for the ROADMAP and bugs
- ROADMAP: foot shapes: slices 1 and 2 built behind `surface.prints.enabled` (off), slice 3 (who leaves which print, scene) open.
- Bugs: none found.

## For the laptop
Nothing to run yet. After slice 3: `bash bevyrrowind/tools/owner_launch.sh scene level-foot-shapes`, then `ab surface.prints.enabled false,true` in the console for the cost.
