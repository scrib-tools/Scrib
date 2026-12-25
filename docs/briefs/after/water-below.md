# water-below: what floats and rises under water (lane water, branch `claude/after-water-below`)

**For the owner:** the page `docs/reviews/sheet-under-water-2026-12-25.html` (three amounts, three questions). Nothing new to see in the game yet.

## State, 25 December, 16:10 Bangkok
- **No code.** Researched, page made, spec written: `superfargoth/docs/specs/water-below-life.md`. Only documents changed; nothing compiled or tested.
- U1 to U4 (colour and light by depth, surface from below, waterline) are built. Missing of the row: bubbles and specks.
- The session stopped because its context was full, not because something blocks.

## Next, for the run that goes on here
1. Slice 1 of the spec, then 2 and 3. They need no answer of the owner. Files: `sf_fx/src/def.rs`; `sf_fx_bevy/src/{effects,pool,standing}.rs` and `shaders/update.wgsl`; `sf_render_order_bevy/src/medium.rs`;
   `sf_water_bevy/src/medium.rs`; then `sf_water_fx_bevy/src/below.rs` (new) and, as the pattern for the host, `mw_environment_bevy/src/wading.rs`.
2. Merge into `claude/after` after each slice, by 18:30. Then `water-seam` (J7, J8) if there is time; `water-rivers` is not begun.
- Read the spec, not the sources again: reading them filled this session.
- First: `apt-get install mesa-vulkan-drivers libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev pkg-config`.

## For the laptop
Nothing yet.
