# Moss: handoff (lane `ground`, 2026-12-25)

**For the owner: nothing to look at yet.** The shader, the switch `surface.moss.enabled` (off) and the sliders are in, but no scene exists and the game loads no moss picture, so the switch shows nothing. `scene level-moss` comes next.

## Works (slices 1 and 2 of `superfargoth/docs/specs/moss.md`)
- `sf_surface_bevy/src/moss.rs`: six tunables, `MossSettings`, the five uniform slots 27 to 31 (all zero while off or without a look). Shady side from `SkyConfig`'s orbit.
- Cells texture (binding 44) has two layers; layer 1, R = the climates' `moss`, written only while moss is on; on or off rewrites the window. `FLAG_MOSS` = 32.
- `layer.wesl`: `surface_moss_*`, `surface_apply_moss`: under snow and ash, read along three axes, far forms take the mean colour.
- What may grow it is marked: `SurfaceGrowthReceiver` / `MeshFlags::SURFACE_GROWTH` (bit 25). Set on statics and buckets (`lod_live.rs`), GPU scene batches (`residency.rs`), a level's still objects (`place.rs`; not doors, movers, props). Terrain and `proxy.wesl` always may, impostors never, cut-out leaves never.

## Tests run (Linux, headless)
- `sf_surface_bevy` lib 68 passed (links and validates pbr, skinned pbr, terrain, proxy; mask constants equal the twin's; the switch and two sliders reach the uniform).
- By name: `sf_level_bevy` `place::` 7, `sf_world_bevy` `lod_live` 5, `sf_scene_bevy` `residency` 43, all passed. Clippy clean on these and `mw_exterior_bevy`.
- Not run: tests of `mw_exterior_bevy` (only `terrain_blend_reach_tests.rs` changed there; it needs the game's files).

## Unproven
- Nobody has seen it, no GPU has run it, no cost measured.
- The formulas in the shader are compared with their twin by constants only, not by value.
- No test covers the marker on `lod_live` parts or batches, only on level objects.
- Generated rocks (`rock.wesl`) call no surface weather at all, so neither snow nor moss lies on them. Not marked.
- Defaults (amount 1, threshold 0.2, side 0.7) aim at the page's option B by guess.

## Next: slice 3, the scene
1. Host reads a look: `mw_exterior_bevy/src/exterior.rs` `surface_cover` must take `layer.drawn` (`DrawnLook::picture`) when set, else the file. `mw_weather/src/cover.rs` `active_layers` picks no moss; it needs a record id, the record in a file, not in Rust.
2. `levels/moss.{ron,kit.ron,climates.ron}`, damp and dry side; cells are 32 m and blended, so keep dry stones clear of the border. Copy `level-foot-shapes`. Panel: switch, amount, side share.
3. Level objects are `StandardMaterial` with the marker already; a prop with `dynamic` has none.
4. Headless test on the real level file through the path a real start uses: mask (`sf_surface::moss::amount`) non-zero on damp stones, zero on dry ones; the marker absent on the moving body.
5. `scenes.ron`, visual-check entry "awaiting owner".

## Lines for the lists
- ROADMAP: moss, slices 1 and 2 of 4 done; the scene is next.
- Open with the owner: `docs/reviews/sheet-moss-2026-12-25.html` (how much; on houses too?).

## For the laptop
Nothing to run.
