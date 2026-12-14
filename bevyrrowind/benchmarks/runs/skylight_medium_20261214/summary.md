# Perf suite `skylight_medium_20261214`

- exe: `target/profiling/bench-ab.exe` (release)
- date: 2026-12-14 09:07:15 UTC
- commit: `f5057a790cfc8237e84ee95e95e31f6a45dbc361` (**dirty**: 1 tracked files changed)
- exe sha256: `7533cc6a4df8206bebe4152462762f487706714a599e6ca2a74e0076f08d7555` · modified 2026-12-14 08:52:15 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-12-14 05:59:21 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --env BEVYRROWIND_DLSS=quality --set sf.graphics_preset=medium · hitch threshold: 2.5 × median, ≥ 25 ms
- A/B: 2 arms interleaved (counterbalanced ABBA/BAAB per repeat, one warm-up per arm discarded), seed 1797238819909598 (`--seed 1797238819909598` replays the order)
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
| balmora @ 2560x1440 | `on` (base) | 4 | 16.34 | 16.23-16.68 | | | | | | | | | |
| balmora @ 2560x1440 | `off` | 4 | 15.13 | 14.83-15.39 | -1.21 | -1.37 | 0.0 | 0.029 | +0.26 | +0.09 | +0.10 | -1.25 | **faster** |

## Across repeats (median of runs; worst = max)

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=medium arm=on ×4 | 16.34 | 61 | 18.28 | 19.04 | 53 | 34.5 | 0/0, 0/0, 0/0, 0/0 | 98 | 2622 | 91.0 | 79 | 14.63 | 7.25 | 8.07 | 4.76 | 15.31 | 35.6 k | 14.0 k | 178 | 22.48 | 28.37 | 5 | 7780 | 63 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=off ×4 | 15.13 | 66 | 16.89 | 17.49 | 57 | 39.7 | 0/0, 0/0, 0/0, 1/0 | 98 | 2625 | 90.2 | 79 | 13.39 | 7.51 | 8.16 | 4.86 | 14.06 | 35.6 k | 14.0 k | 178 | 24.52 | 29.89 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora 2560x1440 --set sf.graphics_preset=medium arm=on #1 | 16.34 | 61 | 18.31 | 19.05 | 53 | 21.7 | 0/0 | 98 | 2616 | 90.6 | 79 | 14.65 | 7.43 | 8.13 | 4.76 | 15.32 | 35.6 k | 14.0 k | 178 | 24.66 | 30.39 | 5 | 7780 | 63 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=off #1 | 15.10 | 66 | 16.94 | 17.59 | 57 | 33.3 | 0/0 | 98 | 2625 | 90.4 | 79 | 13.29 | 7.61 | 8.25 | 4.92 | 13.97 | 35.6 k | 14.0 k | 178 | 26.92 | 32.07 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=off #2 | 14.83 | 67 | 16.63 | 17.31 | 58 | 22.0 | 0/0 | 98 | 2625 | 91.1 | 79 | 13.13 | 7.72 | 8.37 | 5.06 | 13.80 | 35.6 k | 14.0 k | 178 | 26.44 | 30.80 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=on #2 | 16.33 | 61 | 18.23 | 18.96 | 53 | 34.3 | 0/0 | 98 | 2620 | 91.3 | 78 | 14.62 | 7.09 | 8.00 | 4.75 | 15.30 | 35.6 k | 14.0 k | 178 | 20.10 | 26.36 | 5 | 7780 | 63 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=on #3 | 16.68 | 60 | 18.75 | 19.39 | 52 | 32.7 | 0/0 | 98 | 2623 | 90.8 | 79 | 14.86 | 7.41 | 8.32 | 4.93 | 15.53 | 35.6 k | 14.0 k | 178 | 24.28 | 29.09 | 5 | 7780 | 63 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=off #3 | 15.15 | 66 | 16.84 | 17.38 | 58 | 22.8 | 0/0 | 98 | 2625 | 89.9 | 79 | 13.50 | 7.41 | 8.07 | 4.80 | 14.15 | 35.6 k | 14.0 k | 178 | 22.60 | 28.98 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=off #4 | 15.39 | 65 | 17.53 | 18.49 | 54 | 39.7 | 1/0 | 98 | 2625 | 89.8 | 79 | 13.66 | 7.14 | 7.74 | 4.56 | 14.36 | 35.6 k | 14.0 k | 178 | 22.04 | 28.40 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
| balmora 2560x1440 --set sf.graphics_preset=medium arm=on #4 | 16.23 | 62 | 18.25 | 19.03 | 53 | 34.5 | 0/0 | 98 | 2625 | 91.4 | 79 | 14.59 | 7.03 | 7.70 | 4.49 | 15.28 | 35.6 k | 14.0 k | 178 | 20.67 | 27.65 | 5 | 7780 | 61 | 152.8 k | 7 | 88 | 4 | 16.8 k | 3.15 M | 63 | 0 |
