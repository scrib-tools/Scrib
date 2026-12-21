# Drift audit, 2026-12-21

One fresh read-only agent, on the owner's order. Condensed; numbers are the agent's, taken from the ledger and the code, nothing was run.

**Verdict.** The plan is right, the practice is not there yet. Of 93 commits since 12-19 about 41 are water and shore, 33 the player chain,
13 the budget; none makes a frame faster. No frame number exists after 12-14.

**Drift:** whitecaps (12168b56, 2b6b4523) before the fundamentals; perf specs, a census design and a nightly design before one baseline.

**Ready to optimise: half.** `perf suite` / `perf ab` on the profiling DLSS exe work. Missing, smallest first:
1. The console `ab` ledger line has no resolution, upscaler or build profile (`mw_devtools_bevy/src/perf/console_ab_model.rs:402-409`).
2. `cargo dev` numbers are not target numbers (our crates at opt-level 1, TAA native): only GPU pass deltas count there.
3. No baseline: High is from 12-14, Medium as shipped never measured, the walk from 11-30. Run FB-2 at the screen's 1080p as its own series.
4. Per-preset gate files from those numbers.
At 1080p Medium's `auto` does not pick Performance (`mw_environment_bevy/src/render.rs:35`), so the Medium table needs a 1440p run.

**Low-hanging fps** (High, 1440p)

| # | What | ms | Basis | Look risk |
|---|---|---|---|---|
| 0 | Banked: caustics `mip` default, unvalidated features off | -0.49 GPU + unknown | measured 12-14 | none |
| 1 | `gi.sky.resolution_divisor` 2 to 4, `gi.sky.steps` 10 to 6 | -0.60, -0.23 GPU | measured 12-14 | softer alley shading |
| 2 | Medium: sky light, sun_vis samples 8, cloud steps 64, hex tiling off, into `sg.*` | -0.60, -0.14, -0.14, ~-0.5 | measured at High; hex estimated | Medium only, tiling returns |
| 3 | DLSS Performance on High | -3.5 | estimate, spec §2 | softer image |
| 4 | Atmosphere LUTs every frame (0.37 ms) | ~-0.3 | guess | none at normal time speed |
| 5 | Fixed step 1.55 ms (0.21 on 11-17) | up to -1.4 main | guess, needs one trace | none |
| 6 | Groundcover reconcile every frame (`sf_groundcover_bevy/src/residency.rs:16`) | -0.5 to -1.4 main, walk | guess | none |
| 7 | Transmissive 0.61 ms, contents unknown | up to -0.6 | guess | unknown |

The measured fruit on High's GPU sums to about -1 ms. 8.3 ms needs resolution (3) or the engine basics of frame-budget.md §8 row 9.

**Order advised.** Storm slices 2-6 postponed until slice 1 is seen. Nightly check after FB-2 and the gate files, as script, scheduler entry
and CSV only. Stop: `feature-cost-census`, FS-C2, FS-L4..L8, new CW rows. Useful without the owner: the `ab` line, FB-2, item 2 as data,
one traced walk then items 5-6, item 4 behind a switch, `sweep` tables for item 1, chain rows 2.1e, 2.2b, 2.5.
Three toggles for the owner's return: DLSS mode on High, sky light divisor, Medium terrain.
