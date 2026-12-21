# Night audit 03:50, 2026-12-22

Session 2 of the relay, read-only. Evidence: the bench folders, the code, CI.
It covers one work session (17 minutes, three commits). The plan is reordered, BG-357 to BG-359 are logged, the night report is corrected.

**Verdict.** No drift yet. One real 12.4 ms GPU waste was removed the proper way. The report oversold it and gave two
verdicts with no basis. The risk is ahead: the plan put six frame rate rows before any feature.

## 1. Progress or drift

- **Real:** 457b71ca. `water_level_map` 12.43 ms -> 0 standing, 0.36 walking
  (`target/perf/fb2_1080_20261222/balmora@1920x1080_arm=high-0/exterior_balmora.md`, `fb2b_1080_20261222/`). It is the fix
  the merge review asked for, generic (`LevelMapRefresh::Strips`, `sf_water_bevy/src/level_map.rs`), same picture by construction.
- **Real, small:** 76a3aeee, `water_velocity` 1.39 -> 0.42 ms.
- **Not a gain over what the owner knew.** BG-355 came in with the shore merge c46cacd1 on 12-21; its reviewer wrote "not
  measured" and it merged as "no blocker". Main ran at 37 fps for 18 hours. Against the last baseline (15.38 ms at 1440p,
  12-14) nothing is shown faster.
- **Player features tonight:** none.

## 2. Claims checked

1. **"26.7 -> 13.3 ms": true at 1080p.** The before number is the warm-up run of an aborted suite (no `summary.md`, one
   15 s run); the gap is 13 ms, so it stands.
2. **"High: target met": not shown.** The target is at 1440p (frame-budget.md §1). DLSS Quality draws 0.92 MP at 1080p and
   1.64 MP at 1440p, and the standing view is GPU-bound (11.76 of 13.25 ms timed).
3. **"Medium: target missed": no basis.** The Medium arm ran `dlss=quality` (run header): `auto` picks Performance only from
   3.68 MP (`mw_environment_bevy/src/render.rs:35`). It measured Medium's settings on High's upscaler, 0.94 ms apart. The
   12-21 audit said so in advance.
4. **The walk is CPU-bound:** main thread 11.35 ms busy, GPU 8.43 ms timed, as on 11-30 (11.95). A Medium preset cannot fix it.
5. **CI has not confirmed anything.** Last green run on main: 12-21 09:36. Run 50886011683 sits on test shard 1 after 53
   minutes (usual: 15); tonight's push waits behind it (job timeout 150 min). BG-359.

## 3. Design rules

No breach in the three commits: no game names in `superfargoth/`, constants declared, no look change, the tunables baseline
update is legitimate (T 1198 -> 1195). Older, found in the bench files:

- `atmos_translucent_media`, on by default since 12-15 with "estimate 0.05-0.1 ms, not measured"
  (`docs/ledger/sky-weather.md:20`), costs 0.68 ms on High. BG-357.
- `main_transmissive_pass_3d`: 0.61 ms at 1440p on 12-14, 1.34 ms at 1080p now. BG-358.

## The 12-21 audit, audited

Its table of low-hanging fruit summed -1 ms, from guesses, while a 12.4 ms pass sat unmeasured in `docs/bugs.md`. One
bench run found more than the table. Its warning about Medium at 1080p was right and was not read.

## 4. Next

Frame time, cheapest first, each a measurement before any code:

1. `ab water.network.draw mesh,map`, standing in Balmora: one command for BG-358.
2. `ab sky.translucent_fog.far_media`: BG-357.
3. One traced walk, then the top one or two main thread systems only (fixed step, groundcover reconcile; 45 views against
   5 standing).
4. `atmosphere_luts`, 0.37 ms every frame: slice it.
5. Runs at 2560x1440, Medium with DLSS Performance: the only numbers the targets can be read against.

Features, most valuable first: locks part 3 (handoff ready), walk input, options, saves (none needs a design), then
casting a spell.

Stop: the index order guess on the transmissive pass before knowing what it draws; Medium tuning (FB-4) before Medium is
measured as shipped; the nightly check tonight; two frame rate rows in a row.
