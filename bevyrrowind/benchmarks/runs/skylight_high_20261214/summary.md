# Perf suite `skylight_high_20261214`

- exe: `target/profiling/bench-ab.exe` (release)
- date: 2026-12-14 09:00:19 UTC
- commit: `f5057a790cfc8237e84ee95e95e31f6a45dbc361` (**dirty**: 1 tracked files changed)
- exe sha256: `7533cc6a4df8206bebe4152462762f487706714a599e6ca2a74e0076f08d7555` · modified 2026-12-14 08:52:15 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-12-14 05:59:21 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --env BEVYRROWIND_DLSS=quality --set sf.graphics_preset=high · hitch threshold: 2.5 × median, ≥ 25 ms
- A/B: 2 arms interleaved (counterbalanced ABBA/BAAB per repeat, one warm-up per arm discarded), seed 1797238349219482 (`--seed 1797238349219482` replays the order)
  - arm `on` (base): shipped defaults
  - arm `off`: --set gi.sky.enabled=false
- scenarios: `balmora` Balmora standing: default view, 150 m south-east, 60 m up
- valid runs: 8 of 8 (2 warm-up runs discarded)
- bench lock: held for the whole chain (`D:\Gamedev\Bevyrrowind\.sessions\bench.lock`), after waiting 0 min for another bench
- power plan: Balanced (no High performance / Ultimate plan on this machine; the power mode below is what applies)
- power throttling: exemption skipped (needs an elevated prompt)
- machine: quiet, every kept run checked (before each run: no cargo/rustc/bevyrrowind/ovid process nor any exe under `target`, `c:\cargo-target\scrib`, `..\target`, `c:\users\leoglo~1\appdata\local\temp`, `c:\users\leogloglo\appdata\local\temp`, `d:\gamedev\bevyrrowind\target`, no other process ≥ 15% GPU SM, GPU ≤ 15% at ≥ 600 MHz, CPU ≤ 20%; during: other processes ≤ 25% CPU and < 15% GPU SM, none of those processes at the end, window in focus)
- focus: clean, all 8 runs (window in front for every measured frame)

## A/B verdicts vs `on`

Rule (set before the runs): an arm differs when |Δ| > the larger arm's min-max range of run medians, or Mann-Whitney p < 0.05; else **inconclusive** (keep the code opt-in, never delete on it). Δ = median of the arm's run medians minus the base's; paired Δ = median over repeats of (arm - base) in the same repeat; thread Δ = per-frame means (main busy / render busy / render graph / GPU timed), median over runs.

| scenario | arm | runs | median ms | min-max | Δ ms | paired Δ | U | p | main Δ | render Δ | graph Δ | GPU Δ | verdict |
|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| balmora @ 2560x1440 | `on` (base) | 4 | 17.59 | 17.57-18.09 | | | | | | | | | |
| balmora @ 2560x1440 | `off` | 4 | 16.42 | 16.23-16.47 | -1.17 | -1.26 | 0.0 | 0.029 | -0.00 | -0.01 | +0.03 | -1.19 | **faster** |

## Across repeats (median of runs; worst = max)

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=high arm=on ×4 | 17.59 | 57 | 19.64 | 20.38 | 49 | 34.6 | 0/0, 0/0, 0/0, 0/0 | 98 | 2623 | 89.7 | 79 | 15.83 | 7.62 | 8.39 | 4.96 | 16.50 | 40.3 k | 15.5 k | 210 | 22.48 | 28.15 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=off ×4 | 16.42 | 61 | 18.32 | 18.87 | 53 | 31.6 | 0/0, 0/1, 0/0, 0/0 | 98 | 2625 | 88.2 | 78 | 14.64 | 7.61 | 8.38 | 4.99 | 15.31 | 40.3 k | 15.5 k | 210 | 24.76 | 31.16 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=high arm=on #1 | 17.57 | 57 | 19.55 | 20.14 | 50 | 24.9 | 0/0 | 98 | 2625 | 89.7 | 78 | 15.79 | 7.80 | 8.39 | 4.92 | 16.44 | 40.3 k | 15.5 k | 210 | 24.24 | 30.36 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=off #1 | 16.23 | 62 | 18.10 | 18.83 | 53 | 31.6 | 0/0 | 98 | 2625 | 88.9 | 79 | 14.42 | 7.51 | 7.90 | 4.56 | 15.08 | 40.3 k | 15.5 k | 210 | 23.08 | 29.04 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=off #2 | 16.47 | 61 | 18.40 | 19.27 | 52 | 30.7 | 0/1 | 98 | 2625 | 88.1 | 78 | 14.72 | 7.71 | 8.53 | 5.10 | 15.38 | 40.3 k | 15.5 k | 210 | 26.44 | 33.28 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=on #2 | 17.61 | 57 | 19.72 | 20.55 | 49 | 27.3 | 0/0 | 98 | 2625 | 89.8 | 79 | 15.85 | 7.63 | 8.39 | 5.00 | 16.53 | 40.3 k | 15.5 k | 210 | 22.60 | 28.24 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=off #3 | 16.45 | 61 | 18.35 | 18.91 | 53 | 28.1 | 0/0 | 98 | 2625 | 88.3 | 79 | 14.66 | 7.97 | 8.87 | 5.35 | 15.34 | 40.3 k | 15.5 k | 210 | 28.12 | 34.11 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=on #3 | 18.09 | 55 | 20.32 | 21.23 | 47 | 34.6 | 0/0 | 98 | 2615 | 89.2 | 79 | 16.26 | 7.60 | 8.50 | 5.06 | 16.93 | 40.3 k | 15.5 k | 210 | 22.37 | 28.07 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=on #4 | 17.57 | 57 | 19.38 | 20.22 | 49 | 26.0 | 0/0 | 98 | 2621 | 89.7 | 79 | 15.81 | 7.34 | 7.84 | 4.55 | 16.47 | 40.3 k | 15.5 k | 210 | 20.45 | 26.69 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=high arm=off #4 | 16.38 | 61 | 18.29 | 18.78 | 53 | 30.2 | 0/0 | 98 | 2625 | 87.8 | 76 | 14.62 | 7.49 | 8.22 | 4.89 | 15.29 | 40.3 k | 15.5 k | 210 | 21.88 | 28.19 | 5 | 9411 | 65 | 153.9 k | 7 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
