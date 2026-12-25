# Speed: frames without hitches (lane `speed`)

**What it does, off as shipped, live switches (console, no scene of its own: it changes no look):**
- `stream.arrivals.paced`: finished texture (`.ktx2`) and model (`.sfmesh`) loads reach the renderer under
  `stream.arrivals.mib_per_frame` (8, a guess) instead of all in the frame they finish. The loader waits at
  `sf_arrivals_bevy::ArrivalGate`, so a held file is just "still loading"; Bevy's own limiter stays off (it loses objects).
- `stream.reveal.spread`: a near cell's hidden spawn batches are shown `stream.reveal.batches_per_frame` (4, a guess) at a time.
- Neither works behind a loading screen, a fade or a burst; a cell reloaded in place is shown at once.

Source for the technique: Bevy's `RenderAssetBytesPerFrame` (`bevy_render/src/render_asset.rs`, main, read 2026-12-25), moved one
step earlier. Unity's and Epic's manuals could not be opened from here.

Proof: counts in headless tests (`sf_arrivals_bevy`, `sf_world_bevy` `tests_arrivals.rs`). No frame time claimed. CI never ran on it.
Also green: clippy of the five crates, the loaders' named tests, `check` of `mw_exterior_bevy`, `sf_sample`, `sf_lod_bevy`, `sf_scene_bevy`.

MERGED: claude/after-speed-reveal, claude/after-speed-idle (first slice)

Not covered: `.dds` and `.tga` (Bevy's loader), the far field's and precombines' files, the static scene's upload of a cell (one item).

## For the laptop
- Balmora walk, Medium: `ab stream.arrivals.paced false,true`, then `ab stream.reveal.spread false,true` (p99, frames over 25 ms).
- Balmora walk, Medium, camera still: `ab app.idle.rest false,true` (expected: under the noise; it says whether more of it in `Update` is worth anything).
- Look once: walking fast across cells with the spread on, does anything pop that did not before?

## Next
`speed-idle` (BG-565), begun: the switch `app.idle.rest` (`sf_tunables_bevy::rest::when`) and its first users. **Go on in `PostUpdate` and
`PreUpdate`, not in `Update` and the fixed step**: those two run single-threaded since 12-23, where starting a small system costs 0.05 us; under
the multithreaded executor of `PostUpdate` and `PreUpdate` it is 0.52 us (`docs/wiki/engine/frame-and-views.md`, "Schedule executors"). A condition on a
system with one or two inputs saves nothing in `Update`. Ours that ran and changed nothing in `PostUpdate` on 12-23
(`bevyrrowind/docs/research/still-world-2026-12-23.md`, look first what was done since): `sf_water_bevy` 15, `sf_character_bevy` 15, `mw_player_bevy` 12,
`mw_exterior_bevy` 12, `sf_surface_bevy` 9, `sf_ui_bevy` 7, `mw_walkers_bevy` 7.
Then `speed-memory` (BG-574), `speed-warm` (W4b3, W5), `speed-buffers` (F4b, F5): not begun.

Cloud machine: `apt-get install libwayland-dev libxkbcommon-dev libasound2-dev libudev-dev` first; the tests of `sf_texture_bevy` link on
Linux only with `cargo_turn.sh rustc -p sf_texture_bevy --lib --profile test -- -C link-arg=-lstdc++`.
Seen, not ours: `tools/tunables-catalog.mjs --check` fails on `claude/after`, `character.human.enabled` (`sf_human`) is not in `CATALOG`.

## Lines for the ledger (streaming)
2026-12-25 | Arrival gate for loads and spread reveal of near cells, both opt-in | headless counts only | built, off; waits for `ab` on the laptop | `docs/wiki/engine/streaming.md`
