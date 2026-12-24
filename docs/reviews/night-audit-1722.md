# Night audit 17:22, 2026-12-24

Read-only, c4971993e to cabfbce97 (`night/batch14`), 15 commits, six working sessions in 110 minutes.

**Verdict.** The sessions did what the last audit asked. Nothing reached `main`, which waits on one slow CI job. And the plan's
speed section points at the processor while the graphics card is the limit.

## 1. Progress or drift

- **Real:** the start without flags (BG-546, cb14e6654) found what no test had: the new setup screen stopped every
  start after an update. Frame numbers for the build that goes to V1. The owner saw the forest ("very cool").
- **Real, small:** seven bug repairs, three not yet compiled here.
- **Drift:** sessions 75 to 77: 26 minutes, three starts, about 10 dollars, the owner at the laptop, nothing to
  build or run. Yield: two report edits and nine lines in the play script's walk.
- **Unseen:** batch 13 merged 15,600 lines from four lanes in 35 minutes. None of it has started.

## 2. Claims checked

1. **The frame table: true.** `target/perf/w31_high`, `w31_ms1b`, `w31_ms2c`, `w31_mw1b`: the numbers stand, mains
   throughout (`power.tsv`), focus clean.
2. **"Shown over nine minutes only": too modest.** `target/play/m6-1224-164759.tsv`, batch 12: Balmora at 18.2 to
   18.9 ms in round 1, 17.4 to 19.5 in round 3, memory flat at 5.2 GB from minute 5. Twelve minutes, no climb. The
   same run lost the cave fight 3 of 3. Corrected.
3. **"The main menu stands after 12 seconds": true, bought with a shortcut.** `main.rs` `opens_the_game` starts the
   game on any changed content that can run, with one `println`. A player who adds a mod is told nothing (BG-557).
   That was noted inside a line marked "fixed".

## 3. Design rules

Diff grepped: no game name added under `superfargoth/`, no `include_str!`. The console's `tgm`, `tfow`, `tai` are
records (`base/records/console_aliases.ron:16-20`) over a generic `god`. One breach: BG-557, a patch on a shortcut; the fingerprint of the prepared data still counts the game's own files.

## The earlier audit, audited

15:24 named the next levers: the copy to the render thread, the submit, `PostUpdate`. All processor work. Standing,
the card is 97 to 98 % busy on both presets; its timed passes take 11.05 of 12.69 ms on Medium and 14.96 of 16.64
on High; the main thread 9.2, the render thread 9.1. Those levers can only help the walk.

## 4. Next

Frame time, Medium standing against `frame-budget.md:78-96` (BG-558):

| Row | Now | Budget |
|---|---:|---:|
| Main pass | 3.22 | 2.4 |
| Untimed, no timer | 1.64 | 0.8 |
| Atmosphere and fog | 1.15 | 0.5 |
| Transmissive (BG-358) | 0.81 | 0.3 |
| Sky light | 0.54 | 0.3 |
| DLSS | 2.02 | 2.8 |

1. The owner's looks: ground tiling off and sky light at a quarter on Medium (0.75 ms together), High's two (0.95).
2. Medium's preset has no row for the fog grid or the sky tables: `atmos_froxel_inject` 0.31 and `atmosphere_luts`
   0.36 ms cost the same on both presets. A flip each, then the owner's look. The fixed tables are already cached
   (`vendor/bevy_pbr/src/atmosphere/node.rs:119`): nothing free there.
3. After V1: a timer on the untimed 1.64 ms before any guess, then the transmissive pass.

Player: batch 12 to `main` now (run 51548405167 green at 17:20); 13 and 14 as one pull request, one bake, one
start; the owner's choice on the lean; the hour; `m4.py`.

Stop: a pull request per batch (test job 1 takes 75 to 95 minutes); working sessions while the owner holds the
machine, unless CI hands them a merge; processor work sold as frame rate; #27.
