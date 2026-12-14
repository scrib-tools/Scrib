# Perf suite `storm_clouds_20261214`

- exe: `target/profiling/bench-ab.exe` (release)
- date: 2026-12-14 09:14:20 UTC
- commit: `f5057a790cfc8237e84ee95e95e31f6a45dbc361` (**dirty**: 1 tracked files changed)
- exe sha256: `7533cc6a4df8206bebe4152462762f487706714a599e6ca2a74e0076f08d7555` · modified 2026-12-14 08:52:15 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-12-14 05:59:21 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --env BEVYRROWIND_DLSS=quality --set sf.graphics_preset=high · hitch threshold: 2.5 × median, ≥ 25 ms
- A/B: 2 arms interleaved (counterbalanced ABBA/BAAB per repeat, one warm-up per arm discarded), seed 1797239236700332 (`--seed 1797239236700332` replays the order)
  - arm `cloudy` (base): --arg=--weather --arg=cloudy
  - arm `storm`: --arg=--weather --arg=thunderstorm
- scenarios: `balmora` Balmora standing: default view, 150 m south-east, 60 m up
- valid runs: 8 of 8 (2 warm-up runs discarded)
- bench lock: held for the whole chain (`D:\Gamedev\Bevyrrowind\.sessions\bench.lock`), after waiting 0 min for another bench
- power plan: Balanced (no High performance / Ultimate plan on this machine; the power mode below is what applies)
- power throttling: exemption skipped (needs an elevated prompt)
- machine: quiet, every kept run checked (before each run: no cargo/rustc/bevyrrowind/ovid process nor any exe under `target`, `c:\cargo-target\scrib`, `..\target`, `c:\users\leoglo~1\appdata\local\temp`, `c:\users\leogloglo\appdata\local\temp`, `d:\gamedev\bevyrrowind\target`, no other process ≥ 15% GPU SM, GPU ≤ 15% at ≥ 600 MHz, CPU ≤ 20%; during: other processes ≤ 25% CPU and < 15% GPU SM, none of those processes at the end, window in focus)
- focus: clean, all 8 runs (window in front for every measured frame)

## A/B verdicts vs `cloudy`

Rule (set before the runs): an arm differs when |Δ| > the larger arm's min-max range of run medians, or Mann-Whitney p < 0.05; else **inconclusive** (keep the code opt-in, never delete on it). Δ = median of the arm's run medians minus the base's; paired Δ = median over repeats of (arm - base) in the same repeat; thread Δ = per-frame means (main busy / render busy / render graph / GPU timed), median over runs.

| scenario | arm | runs | median ms | min-max | Δ ms | paired Δ | U | p | main Δ | render Δ | graph Δ | GPU Δ | verdict |
|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| balmora @ 2560x1440 | `cloudy` (base) | 4 | 16.77 | 16.68-16.82 | | | | | | | | | |
| balmora @ 2560x1440 | `storm` | 4 | 17.99 | 17.50-18.72 | +1.22 | +1.26 | 16.0 | 0.029 | -0.12 | +0.08 | -0.04 | +1.20 | **slower** |

## Across repeats (median of runs; worst = max)

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=high arm=storm ×4 | 17.99 | 56 | 19.89 | 20.76 | 48 | 30.0 | 0/0, 0/0, 0/0, 0/0 | 99 | 2625 | 89.9 | 79 | 16.15 | 7.49 | 8.44 | 4.94 | 16.81 | 40.3 k | 15.5 k | 210 | 21.75 | 27.51 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=cloudy ×4 | 16.77 | 60 | 18.71 | 19.40 | 52 | 27.1 | 0/0, 0/0, 0/0, 0/0 | 98 | 2625 | 90.3 | 79 | 14.94 | 7.62 | 8.36 | 4.98 | 15.60 | 40.3 k | 15.5 k | 210 | 25.51 | 29.51 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=high arm=storm #1 | 18.04 | 55 | 19.94 | 20.77 | 48 | 21.3 | 0/0 | 99 | 2625 | 90.1 | 78 | 16.19 | 7.52 | 8.43 | 4.92 | 16.85 | 40.3 k | 15.5 k | 210 | 24.25 | 27.93 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=cloudy #1 | 16.78 | 60 | 18.72 | 19.14 | 52 | 21.7 | 0/0 | 98 | 2625 | 90.4 | 79 | 14.95 | 7.64 | 8.33 | 4.93 | 15.61 | 40.3 k | 15.5 k | 210 | 24.31 | 29.22 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=cloudy #2 | 16.82 | 59 | 18.70 | 19.42 | 51 | 26.9 | 0/0 | 98 | 2625 | 89.8 | 79 | 15.02 | 7.60 | 8.39 | 5.02 | 15.68 | 40.3 k | 15.5 k | 210 | 23.07 | 28.18 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=storm #2 | 18.72 | 53 | 20.64 | 21.27 | 47 | 23.6 | 0/0 | 99 | 2625 | 89.4 | 79 | 16.80 | 7.44 | 8.34 | 4.87 | 17.49 | 40.3 k | 15.5 k | 210 | 19.91 | 26.57 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=storm #3 | 17.50 | 57 | 19.77 | 20.66 | 48 | 30.0 | 0/0 | 98 | 2624 | 91.5 | 79 | 15.78 | 7.68 | 8.84 | 5.30 | 16.47 | 40.3 k | 15.5 k | 210 | 21.62 | 29.26 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=cloudy #3 | 16.77 | 60 | 18.73 | 19.42 | 51 | 27.1 | 0/0 | 98 | 2625 | 90.2 | 79 | 14.94 | 7.52 | 8.14 | 4.79 | 15.60 | 40.3 k | 15.5 k | 210 | 26.71 | 29.80 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=cloudy #4 | 16.68 | 60 | 18.70 | 19.38 | 52 | 21.4 | 0/0 | 98 | 2625 | 90.5 | 79 | 14.91 | 7.70 | 8.67 | 5.26 | 15.58 | 40.3 k | 15.5 k | 210 | 26.79 | 34.08 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=storm #4 | 17.95 | 56 | 19.83 | 20.76 | 48 | 24.8 | 0/0 | 98 | 2625 | 89.7 | 79 | 16.11 | 7.46 | 8.44 | 4.96 | 16.76 | 40.3 k | 15.5 k | 210 | 21.88 | 27.09 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
