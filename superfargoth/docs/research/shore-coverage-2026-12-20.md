# Shore sim over a whole visible coast: how others do it, what fits us (2026-12-20)

Research only. Sources read this run; anything not read is marked "unconfirmed". Swash = `D:/Gamedev/swash` rev 339d120
(origin Zicore/swash; `git fetch` showed no newer commit than 339d120; GitHub issue list showed no matching issues, the Closed
tab did not load: unconfirmed).

## Answer

No shipped game found that runs a fine shore sim along a whole visible coast. The pattern found everywhere is: a
**viewer-centred pyramid of same-resolution squares, each level 2-4x wider, coarse levels feeding the fine one, the far
analytic ocean behind the last**. Swash's own plan is a single following window plus a one-way coarse field. I found no source
for several squares along a coast or one elongated/rotated domain; do not build that. Recommended: **A. a 2-level (later 3)
nested pyramid of the same solver, one-way coarse to fine**, with **B. a cheap fallback** if A's coarse level fails the look.

## Evidence

**Cascades (renderers)**
- Crest stores data as cascaded textures centred on the viewer, every LOD the same resolution (256x256 in the example), larger
  LODs cover more area, scale tied to viewer height, doubling per level; vertices blend two LODs by `lodAlpha`
  (0 inside, 1 at outer edge) ([system notes](https://crest.readthedocs.io/en/4.20.1/user/system-notes.html)).
- Crest dynamic waves: "each LOD sim runs independently"; results are copied into the dynamic-wave LODs and "accumulated up
  the LOD chain to reconstruct a single simulation"; default 60 updates/s, Courant 0.7, damping 0.05; unsuitable beyond ~10 km
  from origin (ShiftingOrigin) ([simulation](https://crest.readthedocs.io/en/4.11/user/ocean-simulation.html),
  [waves](https://crest.readthedocs.io/en/4.20.1/user/waves.html)). Edge handling and ms cost: not in the docs (unconfirmed).
  Note: independent per-LOD sims, no nesting coupling; each wave is solved at the level that fits its scale.
- Uncharted (Naughty Dog GDC 2012): wave-particle displacement grids at several scales, toroidal domain, translated over
  time, "fade out by distance"; Gerstner on top; no ms or area given
  ([slides](https://www.slideshare.net/slideshow/water-technologyofunchartedgdc2012/12977478)). Wave particles themselves:
  unconditionally stable, hundreds of interacting objects in real time on 2007 hardware
  ([Yuksel](https://cemyuksel.com/research/waveparticles/)).
- Sea of Thieves: FFT base plus "real-time surface fluid simulations ... incidental water" on GPU; no nesting detail found
  ([SIGGRAPH 2018 talk page](https://history.siggraph.org/?p=84316)). Assassin's Creed, Horizon: nothing found (unconfirmed).
- Unreal: shallow-water Niagara grids are local; Still Wakes the Deep ran a 2D Niagara shallow-water sim and used GPU readback
  for object queries ([Epic blog](https://www.unrealengine.com/blog/making-waves-developing-realistic-water-mechanics-for-still-wakes-the-deep-in-ue5)).
  A grid following the player is only a forum idea, the poster had not solved shifting the contents
  ([forum](https://forums.unrealengine.com/t/simulating-an-infinite-water-surface-with-niagarafluids/2638272), via search
  summary; page not opened). Our copy-shift window is ahead of that.

**Nested shallow-water / Boussinesq (science)**
- FUNWAVE-TVD nesting (Choi et al. 2022): child driven at its boundary by parent values interpolated in space and time (4 ghost
  rows), child dt = parent dt / s, tested at s = 1, 2, 4; two-way feedback by conservative averaging child to parent; motivation:
  one-way nesting "may cause inconsistencies ... because of wave reflection at model boundaries"; sponge at the child
  interface not described; the coarse side damps, giving spurious diffraction near the nesting edge
  ([GMD](https://gmd.copernicus.org/articles/15/5441/2022/gmd-15-5441-2022.html)).
- GPU adaptive-grid SWE (Haar wavelet, up to 30x faster than uniform GPU) and tsunami TRITON-G exist but are offline-flood
  or forecast tools, not real-time rendering ([search summary of GMD/NHESS papers](https://gmd.copernicus.org/articles/18/9827/2025/)).
  Not usable as a design source here.

**Swash itself**
- Its far level is a stationary per-swell-component field solved once, read by the beach rim through one `sea_at()` function so
  the seam is exact "by construction" (`docs/notes/ocean-scales.md:134`). One-way on purpose; a splash ring near the edge dies
  in the zone (`ocean-scales.md:148`). If the zone reflects over ~10 %: relax only the incoming characteristic and open the
  edge with Flather (`ocean-scales.md:292`). Rim today: 6 m relaxation zone, 71 ms at the edge, ~0.3 s at 3 m in, render blend
  over the outer 3 m (`ocean-scales.md:26-28`).
- Following the visitor is "later, only if needed" (3.8, `ocean-scales.md:184-195`): toroidal window in whole 64-cell tiles,
  entering cells start from `sea_at`; and a **variant**: "a smaller, finer window nested inside the fixed beach level (shallow
  water in shallow water, the simplest rim)" (`ocean-scales.md:195`). More levels: an outer 512^2 field at 4 m over 2 km that
  drives the inner field's sponge (`ocean-scales.md:224`). A dispersive coarse solver is rejected as 5-20x the budget
  (`ocean-scales.md:229`). Cost note: beach water ~0.3 ms + surf 0.2-0.4 ms at 2048^2 on a 4090, bandwidth bound
  (`ocean-scales.md:217`). Swash never nests the same solver at coarser cells; that is our extension.
- A plain shallow-water height grid on the shelf needs 2 m cells and "is wrong there" (`ocean-scales.md:56`): the coarse
  level can only carry the swash zone and its run-up, not deep shoaling.

**Ours (built)**: window 72 m, copy-shift by quantum, rim kinds 0/1/2, fade and stop (`shore-sim.md` "The window", lines
134-160); map inputs by priority and rims (`water-seams.md` section 3). Hand-over today is the analytic shore waves
(`shore-sim.md:157`).

## Recommendation

**A. Nested same-solver levels (L1 4x coarser, L2 16x coarser), one-way.**
- L0 = today's window. L1 = same kernels at 4x cells, e.g. 768^2 over ~144 m (19 cm). L2 = 16x, 768^2 over ~576 m (75 cm).
  Each level is a copy-shift window of its own (reuse `window::shift_quantum`, strips, fade/stop). Time step per level
  scales with cell size (Choi: dt_child = dt_parent/s), so L1 costs ~1/16 and L2 ~1/64 of L0 (arithmetic from cell and step
  counts; depth-dependent CFL ignored).
- Coupling: add rim kind 3 "parent sim": L0's rim relaxes toward L1's state (interpolated in space and time, Choi), L1 toward
  L2, L2 toward `sea_at`. This is the existing rim-by-kind mechanism with a new target source. Start with relaxation; if
  reflection exceeds ~10 % use Swash's Flather option. The map gets L2/L1/L0 as three priority inputs; blend over each level's
  outer band, as today for L0 (`water-seams.md` section 3); LOD blend like Crest's `lodAlpha`.
- Cost at 1440p on a 4060 laptop: L0 estimate from Swash's number, scaled by cell count (1536^2 / 2048^2 = 0.56) and an
  assumed ~4x lower memory bandwidth than a 4090 (bandwidth ratio unconfirmed): ~1.1-1.6 ms. Pyramid adds ~8 % of that,
  ~0.1-0.2 ms, plus extra map compose reads. Well inside 11.1 ms; to be measured in D2, not a promise.
- Reuse: copy-shift window and strips, rim relaxation by kind, the map's priority inputs, fade/stop and engage logic.
- Main risk: coarse cells cannot resolve bores and run-up; the far swash will look soft and foam-poor beside L0, and a
  4x resolution step inside the visible zone may show as a new seam. Also dt/CFL coupling and Swash tuned constants may not
  hold at 19-75 cm cells (unconfirmed, needs a lab test). Mitigation: L1 and L2 carry level and flow only, foam from a
  simple source term, sand look from analytic wetness.

**B. Cheaper fallback: one wide window at coarser cells plus wider hand-over.** Same 1536^2 cells at 2x cell size (~9 cm,
144 m): same cost as today, no new coupling, but loses the near-eye detail Swash was tuned for; or keep L0 and only widen the
analytic-to-sim blend band. Fastest to try, but does not give run-up at the far end of a beach.

**Not recommended:** several L0 squares along a coast, or one elongated domain: no shipped precedent found, cost is linear
in area at 4.7 cm cells (a 288 m coast needs ~4x the L0 cost, ~4-6 ms by the same estimate), and shift/rim logic multiplies.

## Open questions
- Measured ms of L0 at 1536^2 on the 4060 (D2) is the anchor for every number above.
- Does the owner's seam complaint come from missing foam/run-up at distance (needs A) or the edge blend (B)?
- Swash GitHub issues and any upstream move on nesting: tab did not load; check manually.
