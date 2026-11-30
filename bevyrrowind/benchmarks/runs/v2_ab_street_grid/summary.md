# Perf suite `v2_ab_street_grid`

- exe: `D:\Gamedev\Bevyrrowind\bevyrrowind\target\profiling\bevyrrowind.exe` (release)
- date: 2026-11-30 09:34:28 UTC
- commit: `563b7260d1e3df417213b1f982c7f156253f667d` (clean)
- exe sha256: `4f1b6c4055318763a4a877dfa2fb337405afabbc9dcf8b9734cfd1126f13a808` · modified 2026-11-30 09:27:53 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-11-30 02:47:42 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --arg=--camera --arg=-267.3,4.3,212.6,-292.8,4.0,222.8 · hitch threshold: 2.5 × median, ≥ 25 ms
- scenarios: `balmora_night` Balmora standing at 22:00, clear: torch-bearing walkers, far light sprites, moon shadows
- valid runs: 1 of 1
- bench lock: held for the whole chain (`D:\Gamedev\Bevyrrowind\.sessions\bench.lock`), after waiting 0 min for another bench
- power plan: Balanced (no High performance / Ultimate plan on this machine; the power mode below is what applies)
- power throttling: exemption skipped (needs an elevated prompt)
- machine: quiet, every kept run checked (before each run: no cargo/rustc/bevyrrowind/ovid process nor any exe under `target`, `c:\cargo-target\scrib`, `..\target`, `c:\users\leoglo~1\appdata\local\temp`, `c:\users\leogloglo\appdata\local\temp`, `d:\gamedev\bevyrrowind\target`, no other process ≥ 15% GPU SM, GPU ≤ 15% at ≥ 600 MHz, CPU ≤ 20%; during: other processes ≤ 25% CPU and < 15% GPU SM, none of those processes at the end, window in focus)
- focus: clean, all 1 runs (window in front for every measured frame)

## Across repeats (median of runs; worst = max)

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora_night 2560x1440 --camera -267.3,4.3,212.6,-292.8,4.0,222.8 ab ×1 | 11.57 | 86 | 14.43 | 15.99 | 63 | 34.2 | 3/50 | 87 | 2625 | 85.7 | 76 | 7.16 | 10.50 | 8.22 | 4.62 | 9.55 | 46.8 k | 19.6 k | 279 | 24.28 | 30.40 | 26 | 9157 | 174 | 205.8 k | 9 | 105 | 4 | 19.8 k | 3.15 M | 62 | 0 |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora_night 2560x1440 --camera -267.3,4.3,212.6,-292.8,4.0,222.8 ab #1 | 11.57 | 86 | 14.43 | 15.99 | 63 | 34.2 | 3/50 | 87 | 2625 | 85.7 | 76 | 7.16 | 10.50 | 8.22 | 4.62 | 9.55 | 46.8 k | 19.6 k | 279 | 24.28 | 30.40 | 26 | 9157 | 174 | 205.8 k | 9 | 105 | 4 | 19.8 k | 3.15 M | 62 | 0 |
