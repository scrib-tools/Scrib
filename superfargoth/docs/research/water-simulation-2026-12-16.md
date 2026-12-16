# Rivers by simulation: Crimson Desert and Horizon Forbidden West (2026-12-16)

## Crimson Desert (BlackSpace)
- Source: video "Why Crimson Desert's Water Tech Is Next-Level", Game World Art, https://www.youtube.com/watch?v=RtpajrHsckQ (transcript read). An
  environment artist who worked on RDR2's rivers; he says himself that it is inference from looking at the game. No talk or paper by Pearl Abyss found.
- Shallow-water simulation, live, in a radius round the player ([15:20]-[16:10]; "250,000 particles" is his figure from Pearl Abyss, not confirmed
  elsewhere). Press agrees on shallow water for rivers and FFT for the ocean: https://gamingbolt.com/crimson-desert-looks-like-a-masterclass-in-graphics/amp ,
  https://tech.yahoo.com/gaming/articles/saw-dirty-little-secrets-crimson-140000043.html
- Seen: the surface follows the bed in small steps, bunches up before boulders, splits, lies calm behind them, standing waves, slow banks ([05:40], [23:40],
  [24:20], [25:21]); needs no hand-painted flow and survives moved boulders ([25:50]). Foam and agitation come from the same simulation ([23:20]).
- Limits seen: a resting object stops acting on the water ([08:01]); it starts from a default state and settles after a pause ([16:42]); detail drops when the
  camera stands still ([17:20]); falls are effects, the simulation ends at the lip and starts again below ([08:50]); bad terrain shows: water leaves its bed ([20:41]).
- Not found: how lakes, river mouths and the ocean are joined; resolution; cost.

## Horizon Forbidden West
- Source: Malan, SIGGRAPH 2022 (slides read), https://advances.realtimerendering.com/s2022/SIGGRAPH2022-Advances-Water-Malan.pdf
- Houdini simulations of small areas (standing waves round rocks, eddies, ripples, fall impacts) baked to volumes of offset vectors (128 layers in one example),
  a library placed procedurally over the rivers and retouched by artists (p. 25-32). Played back, not live.
- Regret (p. 35): not enough triangles, so river deformations are flat; foam per vertex undersamples. Nothing on joins between waters.

## For us (inference)
- Shallow water gives level, current and agitation for lakes, rivers, confluences, islands, deltas and outlets from bed + inflow: no case is special.
- Run to rest once at build time it gives the far view, swimming and physics a fixed state; a live window round the player can start from that state
  and take it at its edge, so nothing visibly settles. Solver papers: Chentanez and Mueller 2010 (https://matthias-research.github.io/pages/publications/hfFluid.pdf,
  found by search, not read yet). Sierra Water's `src/finite-volume.js` (MIT) is readable code for it.
- A calm deep bed (the Odai: 3 m deep, 0.5 m/s) would look almost the same as now; it pays in shallow, steep, rocky rivers. Cost on our target: unknown.

## Existing Rust and Bevy work (owner 2026-12-16: "check if there's any bevy or rust work already done")
- **`bevy_fluid`, lead candidate** (https://github.com/pleahmacaka/bevy-fluid, MIT, commit 2bfa8d7, Bevy 0.20.1, wgpu 30; source read, not run).
  - `bevy_fluid_wave`: CPU shallow water, Kurganov-Petrova 2007, well-balanced, positive depths, Manning friction, sources, fixed sides, a relaxation rim
    (`src/swe.rs`, `src/kp07.rs`, `src/sponge.rs`); no Bevy, depends on rustfft only. Tests: still lake round a dry island, dam breaks, mass, friction.
  - `bevy_fluid_ocean`: the same scheme in compute shaders (`shaders/swe.wgsl`), tested against the CPU one (`tests/swe.rs`).
  - `bevy_fluid`: 3D liquid that takes over where the shallow water breaks or falls (`bevy_fluid_wave/src/promotion.rs`, `bevy_fluid/src/coupling.rs`).
  - Missing for us: one uniform grid, no threads on the CPU, dry cells computed, no shortcut to rest, the grid does not follow a camera; asks for Bevy's
    default features (our shared build needs a fork or port of the GPU crate).
- Not read yet, descriptions only: hydroflux (https://github.com/franciscoparrao/hydroflux, MIT or Apache-2.0: verified flood solver), `hydr` + `arus-hydraulics`
  (Apache-2.0), `surtgis-flow` (MIT or Apache-2.0). `pravash` is GPL-3.0-only.
