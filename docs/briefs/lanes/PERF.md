# The hard optimization pass (owner, 2026-12-23, 15:45: "a proper hard optimization pass that lasts for a while, to shave ms and make systems smarter in their expenses")

It comes before new features until version 1. It wins over the rows of your lane's own order; the dates of `COMMON.md` stay. Not in it: `touch`, `menu`, `climb`, `people` (they go on with
their own rows), `review`, `together`.

**When it ends** (2026-12-24, 18:25, the general reviewer's finding 2): your pass is done when every system of your crates with 0.04 ms or more in `fixed.txt` or `update.txt` is done or has one line why it can not get cheaper. Nothing below that is worth a commit now. Then your own rows, then `NEXT.md`; a sentence like "this is not done" in your lane's file no longer holds.

## Where the time goes (measured on the laptop, Balmora walk, 1440p, Medium, 2026-12-23)
Frame 14.4 ms, target 11.1. Main thread: fixed step 3.3 ms (budget 1.0), `Update` 3.15 (1.5), `PostUpdate` 5.4 (3.5). A fixed step starts 572 systems, a frame's `Update` 731 (about 420 on
2026-12-06). 460 of the 634 in the fixed step do under 5 microseconds of work, and each one costs about half a microsecond of hand-off on top (`docs/ledger/perf.md`, 2026-12-06).
The traced systems with their times: `fixed.txt` and `update.txt` in this folder (traced, so use the shares, not the milliseconds). Your crates' lines: `grep <crate> fixed.txt`.

## What to do, in this order, for the crates your lane's file names
1. **Work without a cause.** Everything that computes when nothing changed: a mutable borrow that marks a resource as changed every frame (that was the largest loss of today: `finish_rig_builds`
   borrowed `ActionRules` mutably and every walker's limits were worked out again), a scan over all entities to find a few, a value written although it is equal, a log line or string built and thrown away.
   Use change detection, events, observers, and an index instead of a scan.
2. **Systems that need not run.** One run condition on a whole SystemSet (a closed screen, a feature that is off, nobody in a fight, no script waiting) instead of an early return in each of twenty systems.
   Small systems that always run one after another on the same data become one. Commands that force a sync point go together.
3. **Smarter expense.** Far or unseen people and things are worked out less often, spread over the frames in equal parts, never all in one. A budget per tick is a declared tunable.
   Net-ready stays: the simulation is the same on every machine, so a rate follows distance to ANY player and the tick number, never the camera or the frame rate.
4. Then the next largest line of your crates.

## Rules
- **The player sees no difference.** Existing tests stay as they are and pass. What may change behaviour or the look goes behind a live switch, off, with one line on what to look at.
- **Proof without a GPU:** a headless test that counts, not one that times. "Hundred ticks with nothing changed: the system ran 0 times / wrote 0 components"; "with 500 people far away, one tick touches 17".
  And the number of systems of your crates per schedule before and after, in the commit message. No wall-clock limits in tests; a timing goes into an `#[ignore = "measurement: ..."]` test.
- **No gain in milliseconds is claimed by a lane.** Only the laptop measures the frame. Write in the pull request: `BENCH: <hash>, switch or none, what should get cheaper`. The laptop measures it and answers there.
- Smallest piece first: one crate, one commit, pushed. Several small READYs are better than one large one, since they are measured one at a time.
- First bring what you have in hand to a green, committed state (a switch that is off is enough), then start here. The other rows of your lane wait; write their state down in the pull request.
- Not yours, the laptop's: `sf_world_bevy`, `sf_world`, `sf_physics_bevy` streaming, visibility, shadows, everything on the GPU, `sf_app_bevy` executors.
- A crate outside your list: leave one line in the pull request of the lane that has it.
- Vendored Bevy is not changed in this pass.
