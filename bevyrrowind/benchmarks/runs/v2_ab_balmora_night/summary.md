# Perf suite `v2_balmora_night`

- exe: `target/profiling/bench-v2.exe` (release)
- date: 2026-11-30 04:35:01 UTC
- commit: `eea08875138c5c8a6667b9eebd68bfd339945925` (clean)
- exe sha256: `d76ada7abd222f908f32302cada0db31ad0b6110c1f3cac7b7db3692dcecf163` · modified 2026-11-30 04:33:29 UTC
- bake: profile `mw-d802348b85b1`, manifest 2026-11-30 02:47:42 UTC
- power: plan Balanced (381b4222-f694-41f0-9685-ff5bb260df2e) · mode best performance · AC
- GPU: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42)
- settings for every run: --env BEVYRROWIND_DLSS=quality · hitch threshold: 2.5 × median, ≥ 25 ms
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
| balmora_night 2560x1440 ab ×1 | 11.52 | 87 | 14.10 | 15.87 | 63 | 48.5 | 2/153 | 97 | 2625 | 89.6 | 74 | 9.33 | 10.04 | 8.49 | 4.94 | 10.64 | 39.9 k | 15.6 k | 222 | 37.04 | 45.24 | 4 | 7819 | 64 | 154.0 k | 9 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |

## Runs

| run | median ms | fps | p95 | p99 | 1% low fps | worst ms | hitches (meas./warm-up) | GPU % | GPU MHz | W | °C | timed GPU ms | main busy ms (mean) | render busy ms (mean) | render graph ms (mean) | GPU timed ms (mean) | entities | meshes | point lights | process CPU % | system CPU % | views | phase items | batch sets | work items | preprocess bind groups | scene cells | scene batches | scene live slots | scene slot bytes | groundcover tiles | groundcover live slots |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| balmora_night 2560x1440 ab #1 | 11.52 | 87 | 14.10 | 15.87 | 63 | 48.5 | 2/153 | 97 | 2625 | 89.6 | 74 | 9.33 | 10.04 | 8.49 | 4.94 | 10.64 | 39.9 k | 15.6 k | 222 | 37.04 | 45.24 | 4 | 7819 | 64 | 154.0 k | 9 | 101 | 4 | 19.2 k | 3.15 M | 63 | 0 |
