# Perf suite `texstream_ab`

- exe: `target/profiling/bench-ab.exe` (release)
- date: 2026-11-30 15:29:02 UTC
- commit: `80bd545a9e1f832f30f1403e12384a59b57e9fe2` (**dirty**: 10 tracked files changed)
- exe sha256: `b36c2f0c3461fd3ba222b5bcdd8af16fc43a24eccaa1c891f6a511c64257dea8` · modified 2026-11-30 15:13:56 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-11-30 13:54:28 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --env BEVYRROWIND_DLSS=quality · hitch threshold: 2.5 × median, ≥ 25 ms
- A/B: 2 arms interleaved (counterbalanced ABBA/BAAB per repeat, one warm-up per arm discarded), seed 1796051981042834 (`--seed 1796051981042834` replays the order)
  - arm `base` (base): shipped defaults
  - arm `stream`: --set texture.stream.enabled=true
- scenarios: `run` run at 7 m/s, 1.7 m above the ground, through Seyda Neen; `balmora_walk` walk at 4 m/s, eye height (path grid + 1.7 m), 254 m of Balmora streets and terraces (the gameplay view)
- valid runs: 4 of 4 (2 warm-up runs discarded)
- bench lock: held for the whole chain (`D:\Gamedev\Bevyrrowind\.sessions\bench.lock`), after waiting 0 min for another bench
- power plan: Balanced (no High performance / Ultimate plan on this machine; the power mode below is what applies)
- power throttling: exemption skipped (needs an elevated prompt)
- machine: quiet, every kept run checked (before each run: no cargo/rustc/bevyrrowind/ovid process nor any exe under `target`, `c:\cargo-target\scrib`, `..\target`, `c:\users\leoglo~1\appdata\local\temp`, `c:\users\leogloglo\appdata\local\temp`, `d:\gamedev\bevyrrowind\target`, no other process ≥ 15% GPU SM, GPU ≤ 15% at ≥ 600 MHz, CPU ≤ 20%; during: other processes ≤ 25% CPU and < 15% GPU SM, none of those processes at the end, window in focus)
- focus: clean, all 4 runs (window in front for every measured frame)

## A/B verdicts vs `base`

Rule (set before the runs): an arm differs when |Δ| > the larger arm's min-max range of run medians, or Mann-Whitney p < 0.05; else **inconclusive** (keep the code opt-in, never delete on it). Δ = median of the arm's run medians minus the base's; paired Δ = median over repeats of (arm - base) in the same repeat; thread Δ = per-frame means (main busy / render busy / render graph / GPU timed), median over runs.

| scenario | arm | runs | median ms | min-max | Δ ms | paired Δ | U | p | main Δ | render Δ | graph Δ | GPU Δ | verdict |
|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| balmora_walk @ 2560x1440 | `base` (base) | 1 | 13.77 | 13.77-13.77 | | | | | | | | | |
| balmora_walk @ 2560x1440 | `stream` | 1 | 14.73 | 14.73-14.73 | +0.96 | +0.96 | 1.0 | 1.000 | +1.53 | -0.54 | -0.45 | +0.01 | **slower** |
| run @ 2560x1440 | `base` (base) | 1 | 15.30 | 15.30-15.30 | | | | | | | | | |
| run @ 2560x1440 | `stream` | 1 | 15.58 | 15.58-15.58 | +0.28 | +0.28 | 1.0 | 1.000 | +1.54 | -0.63 | -0.58 | +0.08 | **slower** |

## Across repeats (median of runs; worst = max)

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora_walk 2560x1440 arm=stream ×1 | 14.73 | 68 | 19.04 | 22.12 | 45 | 32.5 | 0/22 | 89 | 2625 | 81.0 | 70 | 9.39 | 13.47 | 9.36 | 5.00 | 12.49 | 51.6 k | 21.3 k | 286 | 25.45 | 32.93 | 19 | 11.1 k | 120 | 154.2 k | 20 | 117 | 4 | 21.7 k | 3.15 M | 67 | 0 |
| balmora_walk 2560x1440 arm=base ×1 | 13.77 | 73 | 17.80 | 22.19 | 45 | 59.5 | 3/30 | 94 | 2625 | 85.0 | 73 | 10.24 | 11.95 | 9.90 | 5.45 | 12.48 | 51.6 k | 21.8 k | 286 | 29.81 | 38.03 | 19 | 11.2 k | 109 | 154.2 k | 20 | 117 | 4 | 21.7 k | 3.15 M | 67 | 0 |
| run 2560x1440 arm=stream ×1 | 15.58 | 64 | 19.62 | 24.02 | 42 | 53.1 | 3/34 | 96 | 2625 | 86.9 | 73 | 12.50 | 13.60 | 9.83 | 5.50 | 14.24 | 40.6 k | 17.1 k | 394 | 29.33 | 36.95 | 5 | 12.3 k | 86 | 327.6 k | 16 | 123 | 4 | 21.1 k | 3.15 M | 66 | 13.9 k |
| run 2560x1440 arm=base ×1 | 15.30 | 65 | 18.16 | 22.50 | 44 | 44.1 | 1/23 | 98 | 2625 | 89.2 | 74 | 13.12 | 12.06 | 10.46 | 6.08 | 14.17 | 40.6 k | 17.1 k | 394 | 32.08 | 41.04 | 5 | 12.3 k | 85 | 327.6 k | 16 | 123 | 4 | 21.1 k | 3.15 M | 66 | 13.9 k |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora_walk 2560x1440 arm=stream #1 | 14.73 | 68 | 19.04 | 22.12 | 45 | 32.5 | 0/22 | 89 | 2625 | 81.0 | 70 | 9.39 | 13.47 | 9.36 | 5.00 | 12.49 | 51.6 k | 21.3 k | 286 | 25.45 | 32.93 | 19 | 11.1 k | 120 | 154.2 k | 20 | 117 | 4 | 21.7 k | 3.15 M | 67 | 0 |
| balmora_walk 2560x1440 arm=base #1 | 13.77 | 73 | 17.80 | 22.19 | 45 | 59.5 | 3/30 | 94 | 2625 | 85.0 | 73 | 10.24 | 11.95 | 9.90 | 5.45 | 12.48 | 51.6 k | 21.8 k | 286 | 29.81 | 38.03 | 19 | 11.2 k | 109 | 154.2 k | 20 | 117 | 4 | 21.7 k | 3.15 M | 67 | 0 |
| run 2560x1440 arm=stream #1 | 15.58 | 64 | 19.62 | 24.02 | 42 | 53.1 | 3/34 | 96 | 2625 | 86.9 | 73 | 12.50 | 13.60 | 9.83 | 5.50 | 14.24 | 40.6 k | 17.1 k | 394 | 29.33 | 36.95 | 5 | 12.3 k | 86 | 327.6 k | 16 | 123 | 4 | 21.1 k | 3.15 M | 66 | 13.9 k |
| run 2560x1440 arm=base #1 | 15.30 | 65 | 18.16 | 22.50 | 44 | 44.1 | 1/23 | 98 | 2625 | 89.2 | 74 | 13.12 | 12.06 | 10.46 | 6.08 | 14.17 | 40.6 k | 17.1 k | 394 | 32.08 | 41.04 | 5 | 12.3 k | 85 | 327.6 k | 16 | 123 | 4 | 21.1 k | 3.15 M | 66 | 13.9 k |
