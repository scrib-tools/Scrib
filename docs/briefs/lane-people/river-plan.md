# The river solve, 359 s: build plan, checked against the code (2026-12-23)

Paths: `N/` = `superfargoth/crates/sf_water/src/network/`. Number tags: **[L]** measured, in the ledger or the order; **[C]** computed
by me (from code, or with a C++ copy of the grid rule and of `lu.rs` on a made-up river, cloud Xeon 2.3 GHz, 1 thread);
**[G]** guessed. No Rust was compiled or run for this plan.

## 0. Verdict on the order's guesses

| Guess | Verdict |
|---|---|
| About 1000 steps, about 4 LUs each | Right. 1022 steps [L water.md:184], 1058 in commit e41f508f's message. One LU per Newton correction, at most 8 (`N/flow.rs:17,247,280`), "four corrections a step" [L spec water-river-flow.md:331]. |
| 0.5 m cells from the first step | Right (`waters.ron` `cell_m: Some(0.5)`; `N/mod.rs:460-465`). The grid is a quadtree: cells double far from the shore, but about 85 % stay at 0.5 m [C]. |
| Coarse start is untried | Right (spec :332). "Keep face speeds across grids first" is also untried (:333, ledger :24). |
| "2 m took 0.6 s, 1 m 5.8 s" | Real, but for another case: the OLD bare bed from a file (`measure_real_river`), 4 m3/s, 8 threads, no brook, no fall, no solids [L :24]. Expect the 1 m stage of today's Odai to cost more. |
| Buffer zeroed at each split of `for_each_init` | True in code (`N/lu.rs:138,162,163`), about 270-330 buffers of n doubles per LU at 16 threads, 170-210 MB [C]. **But about 3 ms of one thread per LU with glibc [C], against 85 ms per LU today.** On Windows page faults may cost more [G]. Fix it (free, no risk); do not expect it to explain the slowdown. |
| Too many threads for small work | Plausible, the best suspect, unproven. See 4. |
| Symbolic analysis repeated | **Refuted.** `Pattern::new` runs once per grid (`N/flow.rs:121`, `N/mod.rs:472`), not per step; 0.08 s for 79k cells [C]. |
| Tolerance, grid or solver changed since 17 December | **Refuted.** `flow.rs`, `lu.rs`, `grid.rs`, `falls.rs`, `world.rs` and `waters.ron` are byte-identical between e41f508f (17 Dec 22:18) and main; `mod.rs` gained one line (`pub mod rest;`). Same rayon 1.12.0 / rayon-core 1.13.0, same Rust 1.98.1, no change to profiles. (The local checkout is shallow; read from a full history clone.) |

## 1. What the solver does

**Equations.** Steady shallow water on a staggered grid: level in the cells, speed on the faces (`N/mod.rs:5-11`). Upstream depth over the sill
`max(bed a, bed b)` (`N/grid.rs:522`), Manning friction at the new speed in closed form (`N/flow.rs:72-91`), the current carried explicitly
(`carried`, :158-201), free overfall at faces that fall (:94-105).

**Time is only a means.** Two clocks:
- each face its own step = `courant / rate`, at most 1e5 s (`flow.rs:235`; courant 0.7);
- the levels one global step: 5 s first, x1.5 after a solved step, /1.5 after a failed one, up to 1e8 s (`N/mod.rs:56-58,489-493`). 5 s to 1e7 s (where watching may begin, :494) takes 36 steps [C].

**Phases:** no inertia for at most 60 steps (:65,479); inertia with a growing level step; then watching. A new grid whenever water reaches the grid's rim or a
fall drowns, looked at every 4 steps (:512-513), and after rest up to 4 rounds (:520-549).

**Stopping test** (:494-510, :848-873): two windows in a row agree: mean level moved < 1 cm a minute of the cell's own time on 99 % of the wet area, and
outflow = inflow within 1 %. Windows are 20, 30, 45, 67, 100, 150, 225... steps, so rest can only be called after 50, 95, 162, 262, 412... watched steps [C].
**River-lab's last grid took exactly 412 steps [L spec :333]: the sixth window.** So the smallest possible fine stage is about 50 steps, and one late swing costs a whole long window.

**Each step:** current, push, pace (parallel maps), then 2-8 corrections of: residual (parallel), LU (parallel), triangular solve (**serial**, `lu.rs:225`),
`correct` + `settle` (**serial**, `flow.rs:307-350`), `passing` (parallel, one `cbrt` + one `sqrt` a face).
A correction is accepted when it moved < 1e-6 m AND the summed |residual| is < 1e-6 of the inflow (:258). The LU of the last correction is therefore often there only to prove it.

**Size.** The Odai: 56,920 cells [L :182]. My made-up river of about that kind (1.1 km of 20 m river, 0.5 km of 3 m brook, a pool), dry bands wider than the solver's:

| cell | cells | faces | nnz(L)=nnz(U) | multiply-adds per LU | LU, 1 thread | solve, 1 thread |
|---|---|---|---|---|---|---|
| 0.5 m | 79,312 | 156,379 | 1.89 M (24 a row) | 77 M | 53 ms | 3.9 ms |
| 1 m | 32,884 | 64,252 | 0.71 M | 24 M | 18 ms | 1.1 ms |
| 2 m | 11,306 | 21,455 | 0.21 M | 5 M | 6 ms | 0.4 ms |

All [C]. Scaled to 57k cells: about 37 ms on one slow cloud core.

**Parallelism in the LU:** `rayon::join` over a tree of depth 5: 31 cuts, 32 end parts (`lu.rs:13,153`), then the rows of each cut line, 4 at a time (:162), then `finish`
of the line, serial (:163). Lines are short: 36 cells median, 43-76 at most [C]. Longest chain 3.0 M of 77 M multiply-adds: 16 threads could in theory help fully [C].

**The striking number:** 359 s / (1058 x 4) = **85 ms per LU-and-the-rest on 16 threads**; the 93 s run: 23 ms. One slow core needs about 37 ms for the LU alone. So
the threads bring little on the good day and *cost* on the bad day. (Assumes today's run also took about 1058 steps: the bake does not print steps. Slice 0 makes it print them.)

## 2. Tried before: do not propose again

- **Old LU factors for the next corrections:** river-lab -10 %, but a lake 103 -> 822 steps, 2.2 cm/s left at its shore [L :24].
- `opt-level` 1 -> 3: 10-15 %, in (`Cargo.toml:499`) [L :24].
- Film cells solved alone (`settle`), LU by its tree, one pool: in, 29-45 s -> 16-20 s on river-lab [L :24].
- No-inertia first steps: in. One-cell upstream momentum: removed (swings). Falls cut: right, saves little time [L :33].
- Held cells charged for speed (4000 steps -> 1022): in [L :184].
- `faer` for the LU: not taken (12 dependencies) [spec :303]. My numbers agree: rows of equal structure come 1.3 at a time [C], so dense blocks would gain little without padding.
- Explicit solvers (`bevy_fluid_wave`, `hydroflux`...): far slower to rest [spec :297-302].

## 3. Coarse to fine

**Grid.** All lattices start at the origin with `floor` (`N/grid.rs:89-91`), so a 1 m cell covers exactly 2 x 2 cells of 0.5 m, a 2 m cell 4 x 4. No interpolation in space is needed for levels.

**Bed and walls.** Do NOT ask the ground closure at 1 m or 2 m middles, for three reasons:
1. `solid_ground` is built for ONE cell size (`N/world.rs:161`, `solids.rs` `SolidGround::at`: the median over a cell of 0.5 m). At a 2 m middle it would answer for the 0.5 m patch there: a rock is a wall or nothing by luck.
2. `save.rs:6-10,170-190`: the kept water's trace assumes one lattice. Another lattice is another set of questions.
3. Each square is then sampled twice.

Instead: `Ground` gets a `step: u8`. `bed(node)` at step k = the mean of the 4^k fine beds, each through the existing `seen` map; more than half NaN = the world's end. That is the solver's own rule for its
big cells (`grid.rs:414-415`). `tiles()` keeps telling fine squares only, so the trace stays complete and unchanged in format.

**Thin channels.** With the mean, a brook of 1-3 m on 2 m cells is dammed by its own banks (the sill is the higher bed) and spreads. With the LOWEST child every 4-connected fine way stays connected with no higher
sill (provable: neighbours fall in the same or in adjacent coarse cells), but thin quay walls and banks leak. Therefore:
- **build 1 m -> 0.5 m first with the mean**; 2 m is only one more turn of the same loop. It can save only part of the 1 m stage; keep it if it measures faster;
- the statistic is a one-line choice; if the brook dams at 1 m in the measurement, try "mean of the lower half". Do not build sub-grid sections (Casulli's method, named from memory, unread): the start need not be right, only near.

**Inflows.** `sources` (:699) already works on any lattice: `nodes_in` falls back to the middle cell for the 1 m spring. Discharge is shared, so the sum is exact.
**Outlets.** `held` is by the cell's middle. A band parts the water only if its half width is at least cell x 0.71. The Odai's is 2 m: good at 1 m and 2 m. Rule: skip a coarse stage if any outlet is narrower than that.
**Dropped springs.** Always run the fine `pour` first, as today: it alone decides `dropped` and the errors. If a coarse `pour` drops anything the fine one kept, there is no coarse stage.

**Carrying levels.** `refine` (:479) gives coarse node -> level; each goes to its 2 x 2 children. Carry the LEVEL, never the depth. A child whose bed is at or above the level is left out (dry; `laid` :674 clamps anyway).
Then one call of the existing `spread` (:226), reach = 2 coarse cells, from the wet edge: low fine ground the coarse mean had hidden (half of a bank cell, the brook's bottom) gets its neighbour's level; it stops at cliffs by itself.
Without it these cells begin dry and fill as films, the slowest thing this solver does. Unfed water is already left out at rest (`fed`, :751).

**Carrying speeds.** Today a new grid gets the mean of two cell currents (:693); the spec blames this for the slow creep. New: keep a map from fine edge (`falls::Edge` = node + axis, exists) to the discharge per metre.
- same cell size: the face's own speed, bit for bit;
- finer: edges on the coarse cell's border take its face's value; edges through its middle the mean of the two opposite faces (keeps the flow's balance);
- speed = discharge per metre / the new face's depth, limited to the old face's speed x 2; zero where dry; a face of a big cell takes the mean over its edges.

Use the same map for today's own re-grids: that helps with or without the coarse start.

**Mass.** Nothing to do. Volume at the start is free: at a level step of 1e7-1e8 s the storage term is nothing and every step balances the flow to 1e-6 of the inflow (`flow.rs:30,258`).
**Falls.** Start each stage with an empty `Kept`. `cuts` decides from the water levels at lip and foot, so a drowned fall stays uncut, and air cells carry no water. Fall faces need no speed (`arrives` reads the faces before the lip).
**Start of a stage.** `levels_first = false` (else the carried speeds are thrown away), level step kept at its last value as at today's re-grids. It shrinks by itself if a step fails.

**Coarse stages stop early:** share >= 0.9, balance within 5 %, no rounds after rest, at most 300 steps. They need not be right.

**Guards:** (a) error, spring dropped, non-finite value, balance worse than 10 %, or more than 2 x the wet area of the fine `pour`: throw the coarse water away and start cold, today's path to the bit;
(b) the fine stage runs the same loop, the same windows, the same rounds: the at-rest test is untouched; (c) `coarse_starts` in `NetworkSettings` (0 = today), a declared tunable, so A/B in one exe; it must be listed in `save.rs:194` (it does not compile otherwise);
(d) `Rest.steps` counts the fine stage only; coarse steps are printed apart.
**What guards cannot catch:** a second true resting state (a fall drowned or not, a hollow full or not). Only the comparison in 6 shows that.

**May the time step grow near rest? Yes, the face's step.** At rest `u (1 + step rate) = u + step push + step g slope - friction x step`: the step cancels, the resting state is the same (`flow.rs:232-238`). Today a face moves 41 % of
the way to its answer per step (0.7/1.7), so news of a speed passes under one cell a step: a 50 m pool of 0.5 m cells needs over 100 steps [C]. Courant 3 gives 75 %: at best 1.8 x fewer steps of that kind [C].
Two traps: the setting's own help says "may swing", and **a longer step makes the at-rest test easier** (`pace` is the clock in `against`, :860). So: raise it only while not watching, and watch at the set 0.7. Try it last.

## 4. 93 s against 359 s

No cause in this code or its history (section 0). Same path, same thread rule (`world.rs:155`, all 16). What differs:
1. **93 s came from the test** (`mw_bake/tests/it/odai_water_real_install.rs:269`), a process of its own; 359 s from the end of a bake that had loaded all cores for 13 minutes. Hot laptop, other clock, other load: possible, not visible in code.
   The ledger itself has per-step times from 91 to 180 ms for this solver in one evening (93 s/1022, 114 s/978, 721 s/4000).
2. **Work too finely cut.** Per correction about 65 fork-and-join points (31 `join`, 31 `for_each`, 3 maps) [C], some 260,000 per solve, for lines of 36 cells. Each waits for its slowest thread; on a mixed laptop CPU with 16 threads one sleeping or slow core stalls all. This fits
   "slower than one core", and an idle machine hides it. Best suspect, **unproven**.
3. **Both times include the tiles of solids**, made when the solve first asks (`world.rs:161`, `solids.rs` `baked`): a winding number over all triangles of a mesh for each 12.5 cm column. I cannot tell their share; the bake prints `water.solids ... run` (summed over threads). Read it in the owner's log first.
4. Terrain, solids or placements may give more steps or cells now: the log has the cells, not the steps.

To settle it on the laptop, two runs of the slice 0 measurement: `NETWORK_THREADS=1,4,8,16` on an idle machine, then again right after a bake.

## 5. Wins, ranked

| # | What | Gain | Risk |
|---|---|---|---|
| 1 | Coarse start + face speeds carried (3) | fine steps ~1050 -> 100-250 [G; floor 50, C]: 4-8 x | middle: a second resting state; guarded and compared |
| 2 | Right thread count and coarser cutting: fewer cuts (3-4), lines under ~64 rows on the asking thread, threads capped at the measured best (4-8 [G]) | 1.5-4 x on a loaded machine [G]; 1 x if the suspect is wrong | none for the result: any thread count gives the same bits (`the_threads_do_not_change_the_water`) |
| 3 | Work buffers kept: one per thread, all zero again after each row by construction (`take` in `begin`, `finish`) | ~3 ms of a thread per LU [C], more on Windows [G] | none, same bits |
| 4 | The solve before the last LU: accept a correction when the residual alone is within `LEAK` and the last move was < 1e-4 m | up to 1 of 4 LUs, 25 % at most [G]; in calm deep water the residual is very sensitive, so perhaps nothing. Count first how often | low; the water balance per step stays |
| 5 | Two halves of the triangular solve side by side; `correct`'s first loop parallel | 3-4 ms of ~23 per correction [C/G]; matters only after 2 | same bits if the order inside a row is kept |
| 6 | Courant raised while not watching | up to 1.8 x on what steps are left [C] | swings; last |
| 7 | Run the river beside other bake steps (it uses few cores well) | its whole time hidden | in `mw_boot_bevy/src/bake.rs`, the climb lane's file: tell them |

Not worth it: dense-block LU (1.3 rows a block), smaller end parts (LEAF 16: -7 % [C]), caching `Pattern`, GPU.

**Sum [G]:** 1 alone: 150 fine steps x 0.34 s + the 1 m stage = 60-80 s on the bad day, 20 s on the good. With 2 and 3: 15-40 s. Only the laptop can say.

## 6. Slices, one commit each

0. **See it.** `N/measure_tests.rs` `measure_river_start`: the made-up river below; prints per stage cells, grids, steps by phase, corrections, seconds in LU / solve / rest (`spent.rs` has all but the grids), for `NETWORK_THREADS` and later `coarse_starts` 0,1,2. Also:
   the bake's water line prints `rest.steps`, `rest.grids` (that one line of `bake.rs` is climb's: ask, or print through `Answer`). Record the "before" in `docs/ledger/water.md`.
1. **LU without waste, same bits:** kept buffers, no hand-out for short lines, cut depth and threads from slice 0's table (a declared tunable `water.network.threads_max` if a cap wins). `lu.rs`, `world.rs:155`.
2. **Face speeds across grids**: `Edge -> discharge per metre`, used in `laid` and in the re-grid (:523-543). Shows in the steps after each re-grid.
3. **`Ground.step`**, coarse beds from fine ones, with its test. No behaviour change yet.
4. **The coarse start**: `run` split into `stage(ground, start, limits)` and the loop over stages; guards; `coarse_starts` declared, default 1. Compare 0, 1 and 2; keep the fastest that passes. **A new source file must be added to `solver()`'s list, `save.rs:204`**, or an edit there would keep old water.
5. Only if still over ~30 s on the laptop: win 4, then 6.

`VERSION`: none to raise. The step's version is 0 on purpose; its key holds a digest of six source files (`save.rs:157,204`), so any edit solves again. Each slice therefore makes every player solve once more: ship them together.
Docs: spec "What the first solve costs", ledger line per slice (also for a failure), `water-bodies.md`.

**The made-up river** (a function, no game data; own relief, 0.5 m cells, two springs 0.5 + 3.5 m3/s): brook 2-3 m wide, 150 m, 2 % down into a pool of 15 m radius over a 4 m fall; river 20 m wide with bends of 60 m, pools and bars of +-0.6 m every 60 m, 12 rocks of 1-4 m (three out of the water), one narrow of 7 m, 350 m
long; mouth held at 0 by a band 2 m to each side whose ends stand on dry ground. Banks rise at least 3 m on all sides: a hill without a rim once let the water run over the plain, 66,000 cells instead of 16,600 [L :33].
About 27,000 cells [C, scaled]. Before: about 600-1000 steps x 4 x ~15 ms = 40-60 s on 4 cloud cores [G]. `NETWORK_LENGTH=1000` gives the Odai's size (minutes; once, before and after).

**Tests of equivalence.** First measure the noise: the cold solve against itself with courant 0.6 and with `STEP_FIRST` 20. No start can be held to more than that. Then cold against warm on the river (short, 1 m cells, so it runs in seconds in CI; 0.5 m in the measurement):

| Quantity | Limit | Why |
|---|---|---|
| both `settled` | exact | same test |
| discharge through 5 sections, outflow | 1e-5 of the inflow | what the existing tests ask (`tests.rs`); balance is per step 1e-6 |
| level, both wet | median 2 mm, 99 % of the area 1 cm | 1 cm a minute is the resting rule; cells at critical depth tremble by up to 3.4 cm [L spec], so no limit on the worst cell: print it |
| wet area (over the 2 cm film) | differs by < 1 % of the area | film cells come and go |
| current, depth > 0.1 m | median 1 cm/s, 99 % 5 cm/s | under what the ripples show [G] |
| falls | same number over 0.05 m3/s, discharge 1 %, drop 5 cm, lip within one cell | the sheets are made from it |

Widen a limit only to 1.5 x the measured noise, and say so. If a place fails beyond that, look which of the two is right before touching limits (a second resting state is a finding, not noise).

Also: slice 1 `==` before and after on river, lake and fall (postcard digest printed by the measurement, old and new build on one machine) + `the_threads_do_not_change_the_water`;
`coarse_starts` 0 == the old path; a brook of 1 m, a closed hollow beside the river, a fall and a thin quay solved warm: hollow dry, quay dry behind, same fall; a coarse stage forced to fail (outlet too narrow) == cold;
all existing `network` tests with the default on: they carry the analytic checks (normal depth 2 %, lake level, hump), the best proof that the answer is right and not only equal.

**What a player sees:** nothing meant to change; levels may differ by millimetres. The laptop must confirm the seconds, and that the Odai still rests with 4.00 of 4.00 out, a dry road and a lake at about 17.03 [L :182].
Before slice 1, ask the owner for the old log's lines `water odai:` and `water.solids`.
