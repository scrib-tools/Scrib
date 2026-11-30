# `exterior_balmora`

- ab: shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept · bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.v2=off (command line: perf ab: phase 9 B); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4294 frames over 50.0 s · **median 11.52 ms (87 fps)** · mean 11.65 · p95 14.10 · p99 15.87 (1% low 63 fps) · worst 48.53 ms · 26 spikes over 1.5× median · 31.2 stutters/min (work 14.4/min)
- warm-up: 325 frames over 20.9 s, worst 3250.6 ms
- hitches (> 28.8 ms): **2** measured, 153 in warm-up
- timed GPU passes: 9.33 ms of a 11.65 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 11.52 ms, limit 11 ms
- **FAIL** worst frame 48.53 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.899 | 3.114 | 3.576 | 0.93 | 0.070 |
| dlss_super_resolution | 1.975 | 2.122 | 2.542 | 0.93 | 0.195 |
| early prepass | 0.626 | 0.673 | 0.997 | 0.93 | 0.106 |
| water_caustics | 0.542 | 0.583 | 0.906 | 0.93 | 0.016 |
| atmosphere_luts | 0.363 | 0.390 | 0.543 | 0.93 | 0.004 |
| bloom | 0.315 | 0.339 | 0.485 | 0.93 | 0.071 |
| atmos_froxel_inject | 0.274 | 0.294 | 0.424 | 0.93 | 0.002 |
| main_transmissive_pass_3d | 0.259 | 0.278 | 0.277 | 0.93 | 0.009 |
| water_sspr | 0.209 | 0.224 | 0.216 | 0.93 | 0.002 |
| ssao | 0.187 | 0.201 | 0.211 | 0.93 | 0.008 |
| water_velocity | 0.182 | 0.195 | 0.187 | 0.93 | 0.002 |
| sun_visibility | 0.175 | 0.187 | 0.184 | 0.93 | 0.008 |
| upscaling | 0.125 | 0.135 | 0.153 | 0.93 | 0.005 |
| water_fft | 0.122 | 0.131 | 0.136 | 0.93 | 0.003 |
| uniform_allocation | 0.108 | 0.116 | 0.132 | 0.93 | 0.022 |
| clouds_composite | 0.099 | 0.107 | 0.108 | 0.93 | 0.002 |
| gpu_instance_materialization | 0.087 | 0.094 | 0.093 | 0.93 | 0.004 |
| tonemapping | 0.086 | 0.092 | 0.095 | 0.93 | 0.004 |
| bin_unpacking | 0.084 | 0.091 | 0.104 | 0.93 | 0.016 |
| clouds_trace | 0.074 | 0.079 | 0.083 | 0.93 | 0.001 |
| clustering | 0.063 | 0.068 | 0.075 | 0.93 | 0.023 |
| surface_trail | 0.062 | 0.066 | 0.065 | 0.93 | 0.002 |
| render_sky | 0.060 | 0.064 | 0.065 | 0.93 | 0.002 |
| early_mesh_preprocessing | 0.056 | 0.061 | 0.072 | 0.93 | 0.005 |
| lightprobe_irradiance_map | 0.048 | 0.432 | 0.556 | 0.11 | 0.001 |
| clouds_resolve | 0.046 | 0.049 | 0.051 | 0.93 | 0.001 |
| atmos_froxel_integrate | 0.029 | 0.031 | 0.032 | 0.93 | 0.001 |
| lightprobe_radiance_map | 0.025 | 0.230 | 0.234 | 0.11 | 0.005 |
| water_snapshot | 0.024 | 0.026 | 0.043 | 0.93 | 0.002 |
| water_mips | 0.021 | 0.023 | 0.023 | 0.93 | 0.002 |
| per_view_shadow_pass | 0.021 | 0.023 | 0.031 | 0.93 | 0.007 |
| range_unpacking | 0.019 | 0.021 | 0.026 | 0.93 | 0.004 |
| main_transparent_pass_3d | 0.018 | 0.019 | 0.028 | 0.93 | 0.211 |
| clouds_fog_light | 0.012 | 0.013 | 0.014 | 0.93 | 0.002 |
| atmosphere_environment | 0.011 | 0.011 | 0.014 | 0.93 | 0.003 |
| night_sky | 0.007 | 0.008 | 0.008 | 0.93 | 0.002 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 0.93 | 0.003 |
| clouds_shadow | 0.004 | 0.004 | 0.004 | 0.93 | 0.004 |
| lightprobe_downsampling_first_pass | 0.002 | 0.015 | 0.014 | 0.11 | 0.001 |
| lightprobe_copy | 0.002 | 0.014 | 0.014 | 0.11 | 0.004 |
| auxiliary_views | 0.001 | 0.002 | 0.002 | 0.93 | 0.004 |
| lightprobe_downsampling_second_pass | 0.001 | 0.012 | 0.011 | 0.11 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.006 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| pipelines/compile_ms | 10.660 | 0.000 | 2368.33 | 45772.5 |
| main/busy/ms | 10.045 | 11.556 | 46.10 | 43132.4 |
| render/thread/ms | 9.975 | 11.823 | 25.94 | 42834.7 |
| pipelines/driver_ms | 8.563 | 0.000 | 2244.84 | 36770.7 |
| render/busy/ms | 8.492 | 10.185 | 18.89 | 36464.3 |
| stage/render/render | 5.689 | 7.548 | 21.14 | 24428.7 |
| stage/main/post_update | 5.644 | 6.591 | 41.85 | 24235.7 |
| render/graph/ms | 4.937 | 6.380 | 13.94 | 21201.1 |
| encode//sum | 4.597 | 6.851 | 23.66 | 19738.5 |
| stage/render/graph_submit | 3.611 | 4.916 | 12.65 | 15505.1 |
| encode/submit | 2.419 | 3.656 | 5.88 | 10387.6 |
| pipelines/front_ms | 2.096 | 0.000 | 142.81 | 9001.8 |
| stage/main/update | 1.750 | 2.170 | 16.20 | 7514.0 |
| encode/finish_wall | 1.281 | 1.821 | 9.92 | 5501.9 |
| stage/render/camera_driver | 1.250 | 1.472 | 3.08 | 5366.6 |
| stage/main/fixed_main_loop | 1.090 | 1.848 | 3.47 | 4678.5 |
| stage/render/prepare_views | 0.924 | 2.815 | 4.71 | 3966.5 |
| render/acquire/ms | 0.873 | 2.761 | 4.66 | 3749.5 |
| encode/pass:shadow_directional_light/sum | 0.811 | 1.321 | 2.82 | 3480.8 |
| stage/main/pre_update | 0.782 | 0.948 | 1.57 | 3356.6 |
| encode/pass:early prepass/sum | 0.771 | 1.145 | 9.14 | 3309.2 |
| encode/pass:main_opaque_pass_3d/sum | 0.744 | 1.143 | 2.22 | 3194.2 |
| stage/render/prepare_resources | 0.626 | 0.805 | 1.69 | 2686.3 |
| render/present/ms | 0.610 | 1.554 | 13.65 | 2620.9 |
| stage/render/prepare_write_phase_buffers | 0.510 | 0.715 | 1.27 | 2191.9 |
| bigspace/total/ms | 0.498 | 1.233 | 2.24 | 2140.2 |
| stage/render/prepare_assets | 0.435 | 0.558 | 1.46 | 1866.6 |
| stage/render/prepare_bind_groups | 0.416 | 0.572 | 0.92 | 1785.8 |
| stage/main/first | 0.342 | 0.427 | 6.29 | 1467.4 |
| encode/pass:main_transparent_pass_3d/sum | 0.304 | 0.454 | 1.19 | 1306.9 |
| stage/render/prepare_flush | 0.295 | 0.444 | 2.53 | 1265.1 |
| stage/main/last | 0.241 | 0.292 | 0.78 | 1036.4 |
| stage/render/create_views | 0.230 | 0.292 | 0.58 | 986.7 |
| controller/feed/ms | 0.219 | 0.304 | 0.71 | 941.2 |
| stage/render/prepare_meshes | 0.212 | 0.286 | 0.67 | 908.2 |
| stage/render/extract_commands | 0.208 | 0.255 | 0.55 | 893.4 |
| stage/render/specialize | 0.188 | 0.296 | 0.51 | 808.2 |
| stream/drive/ms | 0.161 | 0.231 | 0.60 | 689.3 |
| stage/render/queue | 0.134 | 0.177 | 0.46 | 576.4 |
| stream/tick/ms | 0.130 | 0.194 | 0.57 | 558.4 |
| bigspace/high_precision/ms | 0.129 | 0.295 | 1.65 | 554.0 |
| stage/render/prepare_batch_phases | 0.126 | 0.296 | 0.57 | 542.0 |
| anim/evaluate/ms | 0.115 | 0.373 | 1.71 | 494.3 |
| encode/pass:main_transmissive_pass_3d/sum | 0.113 | 0.187 | 0.68 | 486.3 |
| bigspace/low_precision/ms | 0.100 | 0.222 | 1.61 | 429.1 |
| anim/evaluate_cpu/ms | 0.067 | 0.093 | 0.37 | 286.3 |
| controller/write/ms | 0.064 | 0.088 | 0.26 | 274.9 |
| stage/render/prepare_collect_phase_buffers | 0.055 | 0.090 | 0.49 | 235.0 |
| controller/move/ms | 0.053 | 0.119 | 0.35 | 228.6 |
| encode/resolve_diagnostics/sum | 0.051 | 0.084 | 0.38 | 218.9 |
| terrain/update/ms | 0.041 | 0.054 | 0.38 | 177.7 |
| physics/step/ms | 0.037 | 0.073 | 0.28 | 156.9 |
| stage/render/phase_sort | 0.028 | 0.049 | 0.28 | 120.4 |
| stage/render/cleanup | 0.027 | 0.040 | 13.48 | 115.9 |
| encode/camera_driver_span_begin/sum | 0.018 | 0.035 | 0.22 | 78.3 |
| weather/map/ms | 0.017 | 0.022 | 0.35 | 73.4 |
| encode/camera_driver_span_end/sum | 0.017 | 0.032 | 0.32 | 72.2 |
| weather/eval/ms | 0.011 | 0.014 | 0.07 | 45.4 |
| script/update/ms | 0.010 | 0.014 | 0.20 | 43.3 |
| script/ui/ms | 0.006 | 0.010 | 0.08 | 27.8 |
| script/input/ms | 0.006 | 0.007 | 0.17 | 23.9 |
| anim/apply/ms | 0.005 | 0.007 | 0.04 | 20.8 |
| controller/avoid/ms | 0.005 | 0.008 | 0.35 | 19.5 |
| far/select/ms | 0.004 | 0.005 | 0.16 | 17.9 |
| stream/poll_models/ms | 0.002 | 0.003 | 0.10 | 10.0 |
| stream/assets_ready/ms | 0.002 | 0.002 | 0.03 | 6.8 |
| character/finish/ms | 0.002 | 0.002 | 0.15 | 6.6 |
| stream/promote/ms | 0.001 | 0.002 | 0.03 | 5.8 |
| weather/fx/ms | 0.001 | 0.002 | 0.05 | 4.8 |
| terrain/select/ms | 0.001 | 0.001 | 0.01 | 3.7 |
| stage/render/prepare | 0.001 | 0.003 | 0.25 | 3.4 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.01 | 3.1 |
| shapes/activate/ms | 0.001 | 0.001 | 0.01 | 2.8 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.04 | 2.0 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 1.6 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| physics/insert/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| scene/load/chains/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| scene/load/plan/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| scene/load/wanted/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| stream/activate/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| stream/spawn/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| stream/upload/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 0 | 0 |
| anim/a1/count | count | 0 | 0 | 0 |
| anim/a2/count | count | 0 | 0 | 0 |
| anim/a3/count | count | 414 | 414 | 414 |
| anim/characters/count | count | 414 | 414 | 414 |
| anim/evaluated/count | count | 7 | 7 | 7 |
| controller/movers/count | count | 7 | 7 | 7 |
| crowd/c0/count | count | 8 | 8 | 8 |
| crowd/c0/joints/count | count | 272 | 272 | 272 |
| crowd/c0/meshes/count | count | 48 | 48 | 48 |
| crowd/c1/count | count | 122 | 123 | 123 |
| crowd/c1/joints/count | count | 4848 | 4880 | 4880 |
| crowd/c1/meshes/count | count | 1080 | 1088 | 1088 |
| crowd/c2/count | count | 284 | 284 | 283 |
| crowd/c2/joints/count | count | 4948 | 4948 | 4916 |
| crowd/c2/meshes/count | count | 1381 | 1381 | 1373 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 124 | 124 | 124 |
| crowd/joints_extracted/count | count | 113 | 181 | 68 |
| crowd/joints_uploaded/count | count | 3225 | 3225 | 3225 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 39.9 k | 39.9 k | 39.9 k |
| encode//max | ms | 0.50 | 9.79 | 0.47 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.22 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.32 | 0.02 |
| encode/finish_critical | ms | 0.93 | 9.79 | 0.77 |
| encode/pass:early prepass/max | ms | 0.76 | 9.14 | 0.66 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.73 | 1.76 | 0.77 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.11 | 0.68 | 0.10 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.29 | 1.19 | 0.30 |
| encode/pass:shadow_directional_light/max | ms | 0.78 | 2.16 | 0.73 |
| encode/resolve_diagnostics/max | ms | 0.05 | 0.38 | 0.03 |
| far/entities | count | 2800 | 2800 | 2800 |
| far/forced | count | 0 | 0 | 0 |
| far/impostors | count | 57.9 k | 57.9 k | 57.9 k |
| far/impostors/no_prepass | count | 0 | 0 | 0 |
| far/lights | count | 6750 | 6750 | 6750 |
| far/nodes/l1 | count | 946 | 946 | 946 |
| far/nodes/l2 | count | 25 | 25 | 25 |
| far/nodes/l3 | count | 4 | 4 | 4 |
| far/resident/bytes | bytes | 188.03 M | 188.03 M | 188.03 M |
| far/triangles | count | 4.63 M | 4.63 M | 4.63 M |
| frame/work/ms | ms | 10.74 | 46.10 | 10.82 |
| gpu/timed/ms | ms | 10.62 | 12.71 | 10.82 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1353 | 1353 | 1353 |
| groundcover/slots/capacity | count | 0 | 0 | 0 |
| groundcover/slots/capacity_bytes | bytes | 0 | 0 | 0 |
| groundcover/slots/live | count | 0 | 0 | 0 |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 6 | 6 | 6 |
| groundcover/tiles/resident | count | 63 | 63 | 63 |
| groundcover/tiles/scattered | count | 63 | 63 | 63 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 0 | 0 |
| local_shadows/candidates | count | 0 | 0 | 0 |
| local_shadows/casters | count | 0 | 0 | 0 |
| local_shadows/cost | count | 0 | 0 | 0 |
| local_shadows/downsized | count | 0 | 0 | 0 |
| local_shadows/dynamic_draws | count | 0 | 0 | 0 |
| local_shadows/edge_faded | count | 0 | 0 | 0 |
| local_shadows/lights | count | 0 | 0 | 0 |
| local_shadows/live_fill_pct | % | 0 | 0 | 0 |
| local_shadows/no_tile | count | 0 | 0 | 0 |
| local_shadows/oldest_wait | count | 0 | 0 | 0 |
| local_shadows/queued | count | 0 | 0 | 0 |
| local_shadows/ready | count | 0 | 0 | 0 |
| local_shadows/scans | count | 0 | 0 | 0 |
| local_shadows/static_draws | count | 0 | 0 | 0 |
| local_shadows/static_fill_pct | % | 0 | 0 | 0 |
| local_shadows/unconfirmed | count | 0 | 0 | 0 |
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 1929 | 1929 | 1929 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 219.8 k | 219.8 k | 219.8 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 11.3 k | 11.3 k | 11.3 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 321.65 M | 321.65 M | 321.65 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d/bins | count | 248 | 248 | 248 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 563 | 563 | 563 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 319 | 319 | 319 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d_prepass/bins | count | 248 | 248 | 248 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 563 | 563 | 563 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 319 | 319 | 319 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 22 | 22 | 22 |
| phases/opaque3d/bins | count | 874 | 874 | 874 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5298 | 5298 | 5298 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2793 | 2793 | 2793 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 19 | 19 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 18 | 18 |
| phases/opaque3d_prepass/bins | count | 874 | 874 | 874 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5298 | 5298 | 5298 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2793 | 2793 | 2793 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 15 | 15 | 15 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 6 | 25 | 6 |
| phases/shadow/bins | count | 618 | 618 | 618 |
| phases/shadow/instance_batches | count | 4 | 8 | 4 |
| phases/shadow/instance_draws | count | 5861 | 11.7 k | 5861 |
| phases/shadow/instance_slots | count | 49.2 k | 98.3 k | 49.2 k |
| phases/shadow/items | count | 1595 | 1595 | 1595 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 21 | 21 | 21 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2134 | 2134 | 2134 |
| physics/items | count | 19 | 19 | 19 |
| physics/pending | count | 0 | 0 | 0 |
| physics/terrain/chunks | count | 52 | 52 | 52 |
| pipelines/total | count | 278 | 351 | 351 |
| pipelines/waiting | count | 1 | 1 | 0 |
| precache/draw_waiting | count | 0 | 0 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 1 | 1 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 32 | 68 | 0 |
| preprocess/bind_groups | count | 9 | 41 | 9 |
| preprocess/bind_groups_created | count | 4 | 35 | 4 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 6 | 5 |
| preprocess/bind_groups_reused | count | 122 | 122 | 122 |
| process/cpu_usage | % | 37.04 | 50.24 | 22.12 |
| process/mem_usage | GiB | 3.60 | 3.70 | 3.69 |
| scene/batch/chain/capacity | count | 0 | 0 | 0 |
| scene/batch/chain/count | count | 0 | 0 | 0 |
| scene/batch/chain/high_water | count | 0 | 0 | 0 |
| scene/batch/chain/live | count | 0 | 0 | 0 |
| scene/batch/chain/overflow | count | 0 | 0 | 0 |
| scene/batch/masked/capacity | count | 8192 | 8192 | 8192 |
| scene/batch/masked/count | count | 2 | 2 | 2 |
| scene/batch/masked/high_water | count | 2386 | 2386 | 2386 |
| scene/batch/masked/live | count | 2386 | 2386 | 2386 |
| scene/batch/masked/overflow | count | 0 | 0 | 0 |
| scene/batch/masked_two_sided/capacity | count | 0 | 0 | 0 |
| scene/batch/masked_two_sided/count | count | 0 | 0 | 0 |
| scene/batch/masked_two_sided/high_water | count | 0 | 0 | 0 |
| scene/batch/masked_two_sided/live | count | 0 | 0 | 0 |
| scene/batch/masked_two_sided/overflow | count | 0 | 0 | 0 |
| scene/batch/masked_wind/capacity | count | 0 | 0 | 0 |
| scene/batch/masked_wind/count | count | 0 | 0 | 0 |
| scene/batch/masked_wind/high_water | count | 0 | 0 | 0 |
| scene/batch/masked_wind/live | count | 0 | 0 | 0 |
| scene/batch/masked_wind/overflow | count | 0 | 0 | 0 |
| scene/batch/masked_wind_two_sided/capacity | count | 0 | 0 | 0 |
| scene/batch/masked_wind_two_sided/count | count | 0 | 0 | 0 |
| scene/batch/masked_wind_two_sided/high_water | count | 0 | 0 | 0 |
| scene/batch/masked_wind_two_sided/live | count | 0 | 0 | 0 |
| scene/batch/masked_wind_two_sided/overflow | count | 0 | 0 | 0 |
| scene/batch/opaque/capacity | count | 41.0 k | 41.0 k | 41.0 k |
| scene/batch/opaque/count | count | 2 | 2 | 2 |
| scene/batch/opaque/high_water | count | 16.8 k | 16.8 k | 16.8 k |
| scene/batch/opaque/live | count | 16.8 k | 16.8 k | 16.8 k |
| scene/batch/opaque/overflow | count | 0 | 0 | 0 |
| scene/batch/opaque_two_sided/capacity | count | 0 | 0 | 0 |
| scene/batch/opaque_two_sided/count | count | 0 | 0 | 0 |
| scene/batch/opaque_two_sided/high_water | count | 0 | 0 | 0 |
| scene/batch/opaque_two_sided/live | count | 0 | 0 | 0 |
| scene/batch/opaque_two_sided/overflow | count | 0 | 0 | 0 |
| scene/batch/opaque_wind/capacity | count | 0 | 0 | 0 |
| scene/batch/opaque_wind/count | count | 0 | 0 | 0 |
| scene/batch/opaque_wind/high_water | count | 0 | 0 | 0 |
| scene/batch/opaque_wind/live | count | 0 | 0 | 0 |
| scene/batch/opaque_wind/overflow | count | 0 | 0 | 0 |
| scene/batch/opaque_wind_two_sided/capacity | count | 0 | 0 | 0 |
| scene/batch/opaque_wind_two_sided/count | count | 0 | 0 | 0 |
| scene/batch/opaque_wind_two_sided/high_water | count | 0 | 0 | 0 |
| scene/batch/opaque_wind_two_sided/live | count | 0 | 0 | 0 |
| scene/batch/opaque_wind_two_sided/overflow | count | 0 | 0 | 0 |
| scene/batches/count | count | 4 | 4 | 4 |
| scene/cells/resident | count | 101 | 101 | 101 |
| scene/chains/high_water | count | 1639 | 1639 | 1639 |
| scene/chains/live | count | 1639 | 1639 | 1639 |
| scene/chains/pending | count | 0 | 0 | 0 |
| scene/overflow/instances | count | 0 | 0 | 0 |
| scene/promoted | count | 0 | 0 | 0 |
| scene/slots/batch_bump | count | 19.2 k | 19.2 k | 19.2 k |
| scene/slots/batch_capacity | count | 49.2 k | 49.2 k | 49.2 k |
| scene/slots/batch_capacity_bytes | bytes | 3.15 M | 3.15 M | 3.15 M |
| scene/slots/batch_live | count | 19.2 k | 19.2 k | 19.2 k |
| scene/slots/scene_bump | count | 19.2 k | 19.2 k | 19.2 k |
| scene/slots/scene_live | count | 19.2 k | 19.2 k | 19.2 k |
| scene/slots/waste | count | 0 | 0 | 0 |
| script/ctx/mw.legacy/mib | count | 0.42 | 0.42 | 0.42 |
| shadow_atlas/alloc_failures | count | 0 | 0 | 0 |
| shadow_atlas/captures | count | 0 | 0 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 0 | 0 | 0 |
| shadow_atlas/lamps_1024 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_512 | count | 0 | 0 | 0 |
| shadow_atlas/live_occ_pct | % | 0 | 0 | 0 |
| shadow_atlas/live_tiles | count | 0 | 0 | 0 |
| shadow_atlas/mover_draws | count | 0 | 0 | 0 |
| shadow_atlas/movers | count | 0 | 0 | 0 |
| shadow_atlas/moving_lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/blits | count | 0 | 0 | 0 |
| shadow_atlas/render/clears | count | 0 | 0 | 0 |
| shadow_atlas/render/lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/live_direct | count | 0 | 0 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 0 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 0 | 0 |
| shadow_atlas/render/views | count | 0 | 0 | 0 |
| shadow_atlas/resizes | count | 0 | 0 | 0 |
| shadow_atlas/static_occ_pct | % | 0 | 0 | 0 |
| shadow_atlas/static_tiles | count | 0 | 0 | 0 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 0 | 0 | 0 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 5 | 7 | 4 |
| skin/blocks_skipped/count | count | 119 | 123 | 120 |
| skin/blocks_walked/count | count | 5 | 7 | 4 |
| skin/joint_bytes_written/bytes | bytes | 9984 | 12.5 k | 9472 |
| skin/joints_written/count | count | 156 | 196 | 148 |
| skin/upload_writes/count | count | 3 | 4 | 3 |
| started_load_count |  | 5331 | 5340 | 5340 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 174 | 174 | 174 |
| statics/materials_bound | count | 174 | 174 | 174 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 0 | 0 |
| stream/assets/queue | count | 0 | 0 | 0 |
| stream/deactivate/queue | count | 0 | 0 | 0 |
| stream/despawn/queue | count | 0 | 0 | 0 |
| stream/fetch/queue | count | 0 | 0 | 0 |
| stream/latency/s | s | 0.05 | 0.05 | 0.05 |
| stream/model_queue | count | 0 | 0 | 0 |
| stream/models | count | 187 | 187 | 187 |
| stream/oldest_request/s | s | 0 | 0 | 0 |
| stream/page_cache/bytes | bytes | 19.53 M | 19.53 M | 19.53 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 0 | 0 |
| stream/resident_cells | count | 961 | 961 | 961 |
| stream/spawn/queue | count | 0 | 0 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 45.24 | 56.07 | 33.04 |
| system/mem_usage | % | 59.15 | 59.44 | 59.43 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2547 | 2547 | 2547 |
| textures/images | count | 2001 | 2001 | 2001 |
| views/all/batch_sets | count | 64 | 83 | 64 |
| views/all/bins | count | 2862 | 2862 | 2862 |
| views/all/count | count | 4 | 4 | 4 |
| views/all/instance_batches | count | 12 | 16 | 12 |
| views/all/instance_draws | count | 17.6 k | 23.4 k | 17.6 k |
| views/all/instance_slots | count | 147.5 k | 196.6 k | 147.5 k |
| views/all/items | count | 7819 | 7819 | 7819 |
| views/all/pipelines | count | 67 | 67 | 67 |
| views/all/pipelines_distinct | count | 61 | 61 | 61 |
| views/all/work_items | count | 154.0 k | 204.7 k | 154.0 k |
| views/cascade/batch_sets | count | 6 | 25 | 6 |
| views/cascade/bins | count | 618 | 618 | 618 |
| views/cascade/count | count | 3 | 3 | 3 |
| views/cascade/instance_batches | count | 4 | 8 | 4 |
| views/cascade/instance_draws | count | 5861 | 11.7 k | 5861 |
| views/cascade/instance_slots | count | 49.2 k | 98.3 k | 49.2 k |
| views/cascade/items | count | 1595 | 1595 | 1595 |
| views/cascade/pipelines | count | 21 | 21 | 21 |
| views/cascade/work_items | count | 49.2 k | 99.9 k | 49.2 k |
| views/lamp_face/batch_sets | count | 0 | 0 | 0 |
| views/lamp_face/bins | count | 0 | 0 | 0 |
| views/lamp_face/count | count | 0 | 0 | 0 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 0 | 0 |
| views/lamp_face/instance_draws | count | 0 | 0 | 0 |
| views/lamp_face/instance_slots | count | 0 | 0 | 0 |
| views/lamp_face/items | count | 0 | 0 | 0 |
| views/lamp_face/pipelines | count | 0 | 0 | 0 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 0 | 0 | 0 |
| views/main/batch_sets | count | 58 | 58 | 58 |
| views/main/bins | count | 2244 | 2244 | 2244 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 11.7 k | 11.7 k | 11.7 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 6224 | 6224 | 6224 |
| views/main/pipelines | count | 46 | 46 | 46 |
| views/main/work_items | count | 104.8 k | 104.8 k | 104.8 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 15.6 k | 15.6 k | 15.6 k |
| world/point_lights | count | 222 | 222 | 222 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 0 | 0 | 0 |
| anim/events/count | count | 0.13 | 3 | 554 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 7 |
| assets/Image/removed | count | 0 | 0 | 0 |
| assets/Mesh/added | count | 0 | 0 | 0 |
| assets/Mesh/removed | count | 0 | 0 | 0 |
| assets/StandardMaterial/added | count | 0 | 0 | 0 |
| assets/StandardMaterial/modified | count | 0 | 0 | 0 |
| assets/WorldAsset/added | count | 0 | 0 | 0 |
| assets/WorldAsset/removed | count | 0 | 0 | 0 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0 | 0 | 0 |
| character/finish/uploads | count | 0 | 0 | 0 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | -0.00 | 1 | -1 |
| encode//count | count | 30.25 | 62 | 129.9 k |
| encode/bind_walk/init_textures | count | 6727 | 14.5 k | 28.89 M |
| encode/bind_walk/init_textures_skipped | count | 43.6 k | 92.0 k | 187.20 M |
| encode/bind_walk/inits | count | 512 | 1058 | 2.20 M |
| encode/bind_walk/inits_skipped | count | 128 | 261 | 548.6 k |
| encode/bind_walk/merge_textures | count | 6662 | 14.3 k | 28.61 M |
| encode/bind_walk/merge_textures_skipped | count | 8445 | 20.7 k | 36.26 M |
| encode/bind_walk/merges | count | 101 | 207 | 434.8 k |
| encode/bind_walk/merges_skipped | count | 113 | 232 | 483.1 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 4294 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 4294 |
| encode/pass:early prepass/count | count | 1 | 2 | 4294 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 4294 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 4294 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 4294 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 4294 |
| encode/queue/command_buffers | count | 40.25 | 82 | 172.8 k |
| encode/queue/submits | count | 2 | 4 | 8588 |
| encode/queue/write_buffer/bytes | bytes | 1.85 M | 3.85 M | 7.96 G |
| encode/queue/write_buffer/calls | count | 230 | 484 | 986.8 k |
| encode/queue/write_buffer_with/bytes | bytes | 20.4 k | 40.7 k | 87.39 M |
| encode/queue/write_buffer_with/calls | count | 9 | 18 | 38.6 k |
| encode/queue/write_texture/bytes | bytes | 2826 | 8.39 M | 12.13 M |
| encode/queue/write_texture/calls | count | 1.00 | 3 | 4301 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 4294 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 0.70 | 3 | 3001 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0.00 | 1 | 2 |
| pipelines/created | count | 0.03 | 1 | 119 |
| precache/hit | count | 0 | 0 | 0 |
| precache/missed | count | 0 | 0 | 0 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0 | 0 | 0 |
| stream/deactivate/items | count | 0 | 0 | 0 |
| stream/despawn/items | count | 0 | 0 | 0 |
| stream/fetch/items | count | 0 | 0 | 0 |
| stream/spawn/items | count | 0 | 0 | 0 |
| stream/upload/bytes | bytes | 0 | 0 | 0 |
| stream/upload/items | count | 0 | 0 | 0 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 1 | 1 | 4294 |
| surface/deform_casters | count | 15 | 15 | 64.4 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 28.8 ms; slowest 64, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 3.25 | 3250.6 | main/busy/ms 3194, stage/main/post_update 3092, stage/main/update 58.15, stage/main/pre_update 38.76, stage/main/last 1.47, stage/main/first 0.77, surface/advance_cpu_ms 0.74, stream/drive/ms 0.58, stage/main/fixed_main_loop 0.55, surface/cell_upload_ms 0.46, stream/tick/ms 0.15, bigspace/total/ms 0.14 |
| warm-up | 4.09 | 838.2 | main/busy/ms 3340, stage/main/post_update 3125, render/thread/ms 791, render/busy/ms 667, stage/render/prepare_assets 530, stage/main/update 152, stage/render/prepare_views 117, render/acquire/ms 117, stage/render/specialize 57.69, stage/render/create_views 53.80, stage/main/pre_update 41.17, stage/render/render 17.47 |
| warm-up | 4.30 | 151.0 | pipelines/compile_ms 1305, pipelines/driver_ms 1053, pipelines/wait_ms 747, pipelines/front_ms 251, main/busy/ms 184, render/thread/ms 155, render/busy/ms 152, stage/main/update 93.18, stage/render/prepare_assets 69.91, stage/main/post_update 44.49, terrain/update/ms 30.18, stage/render/prepare_resources 27.64 |
| warm-up | 4.45 | 153.1 | pipelines/compile_ms 2188, pipelines/wait_ms 2044, pipelines/driver_ms 1829, pipelines/front_ms 359, main/busy/ms 219, render/thread/ms 215, render/busy/ms 209, stage/main/update 93.00, stage/main/post_update 68.43, stage/render/prepare_assets 48.98, stage/render/prepare_resources 37.55, stage/main/pre_update 36.69 |
| warm-up | 4.61 | 163.8 | pipelines/wait_ms 3245, pipelines/compile_ms 2391, pipelines/driver_ms 1994, pipelines/front_ms 397, main/busy/ms 320, render/thread/ms 263, render/busy/ms 258, stage/main/update 173, stage/render/prepare_resources 95.99, stage/main/post_update 61.74, stage/render/render 50.97, render/graph/ms 45.64 |
| warm-up | 4.76 | 143.2 | pipelines/wait_ms 6226, pipelines/compile_ms 3142, pipelines/driver_ms 2618, pipelines/front_ms 524, main/busy/ms 293, render/thread/ms 244, render/busy/ms 242, stage/main/update 178, stage/render/prepare_resources 92.61, stage/render/prepare_assets 89.07, stage/main/fixed_main_loop 57.69, stage/main/post_update 45.98 |
| warm-up | 4.98 | 150.9 | pipelines/wait_ms 4960, pipelines/compile_ms 994, pipelines/driver_ms 801, main/busy/ms 219, pipelines/front_ms 192, render/thread/ms 156, render/busy/ms 153, stage/main/update 101, stage/main/fixed_main_loop 62.38, stage/main/post_update 50.76, stage/render/prepare_flush 35.65, stage/render/prepare_write_phase_buffers 30.15 |
| warm-up | 5.15 | 141.7 | pipelines/wait_ms 2748, pipelines/compile_ms 242, pipelines/driver_ms 185, main/busy/ms 172, stage/main/update 94.23, render/thread/ms 87.30, render/busy/ms 85.12, pipelines/front_ms 57.08, stage/render/prepare_resources 38.35, stage/main/post_update 37.03, stage/main/fixed_main_loop 22.43, stage/render/prepare_flush 13.69 |
| warm-up | 5.25 | 101.1 | pipelines/wait_ms 2797, pipelines/compile_ms 857, pipelines/driver_ms 716, main/busy/ms 160, render/thread/ms 147, render/busy/ms 145, pipelines/front_ms 142, stage/main/update 84.38, stage/render/prepare_resources 46.44, stage/render/prepare_flush 31.01, stage/render/prepare_assets 28.78, stage/main/post_update 25.32 |
| warm-up | 5.43 | 144.5 | pipelines/wait_ms 1162, main/busy/ms 224, render/thread/ms 127, render/busy/ms 125, stage/main/post_update 84.31, stage/main/update 78.94, stage/render/prepare_resources 29.79, stage/main/pre_update 27.39, pipelines/compile_ms 27.28, stage/render/prepare_batch_phases 25.16, pipelines/driver_ms 23.93, stage/main/fixed_main_loop 17.02 |
| warm-up | 5.58 | 151.3 | main/busy/ms 267, render/thread/ms 194, render/busy/ms 188, stage/main/post_update 131, stage/main/update 77.29, stage/render/prepare_resources 37.43, stage/render/prepare_bind_groups 36.94, stage/render/prepare_flush 32.11, stage/render/render 26.51, stage/render/prepare_batch_phases 25.25, stage/main/pre_update 24.51, render/graph/ms 19.85 |
| warm-up | 5.77 | 185.4 | pipelines/compile_ms 1511, pipelines/driver_ms 1398, main/busy/ms 292, render/thread/ms 241, render/busy/ms 234, pipelines/front_ms 113, stage/main/fixed_main_loop 91.92, stage/main/post_update 79.92, stage/render/prepare_flush 71.60, stage/main/update 71.59, stage/render/prepare_resources 67.80, stage/main/pre_update 43.22 |
| warm-up | 6.06 | 194.1 | main/busy/ms 220, render/thread/ms 205, render/busy/ms 203, stage/main/update 87.36, stage/main/post_update 60.81, stage/render/prepare_write_phase_buffers 49.56, stage/render/prepare_resources 40.87, stage/main/pre_update 32.97, stage/render/prepare_flush 32.26, stage/main/fixed_main_loop 30.66, stage/render/prepare_bind_groups 29.97, stage/render/render 21.42 |
| warm-up | 6.17 | 118.8 | render/thread/ms 248, render/busy/ms 246, main/busy/ms 182, stage/main/update 85.67, stage/render/prepare_write_phase_buffers 83.11, stage/render/prepare_flush 49.11, stage/render/prepare_resources 43.41, stage/main/post_update 41.91, stage/main/fixed_main_loop 37.76, stage/render/render 29.45, render/graph/ms 27.65, stage/render/graph_submit 25.18 |
| warm-up | 6.51 | 262.8 | pipelines/wait_ms 9265, pipelines/compile_ms 3954, pipelines/driver_ms 3734, render/thread/ms 285, render/busy/ms 283, pipelines/front_ms 219, main/busy/ms 187, stage/render/prepare_assets 153, stage/main/update 101, stage/render/prepare_write_phase_buffers 44.57, stage/main/fixed_main_loop 40.17, stage/render/prepare_resources 36.05 |
| warm-up | 6.62 | 112.0 | pipelines/wait_ms 11.7 k, pipelines/compile_ms 1949, pipelines/driver_ms 1752, render/thread/ms 335, render/busy/ms 333, main/busy/ms 254, pipelines/front_ms 197, stage/render/prepare_assets 175, stage/main/update 109, stage/main/fixed_main_loop 93.62, stage/render/prepare_write_phase_buffers 45.33, stage/render/prepare_flush 41.97 |
| warm-up | 6.79 | 163.3 | pipelines/wait_ms 8771, main/busy/ms 244, render/thread/ms 229, render/busy/ms 226, pipelines/compile_ms 185, pipelines/driver_ms 161, stage/main/update 106, stage/render/prepare_assets 98.59, stage/main/fixed_main_loop 91.16, stage/render/prepare_resources 45.52, stage/render/prepare_flush 28.62, stage/render/prepare_write_phase_buffers 27.13 |
| warm-up | 6.98 | 92.7 | pipelines/wait_ms 6449, pipelines/compile_ms 1878, pipelines/driver_ms 1639, pipelines/front_ms 240, main/busy/ms 143, stage/main/update 109, render/thread/ms 38.27, render/busy/ms 36.55, stage/main/post_update 18.64, stage/render/prepare_resources 12.50, stage/render/prepare_assets 9.89, stage/render/render 9.50 |
| warm-up | 7.19 | 130.7 | pipelines/wait_ms 4754, pipelines/compile_ms 2812, pipelines/driver_ms 2596, pipelines/front_ms 217, main/busy/ms 152, render/thread/ms 102, render/busy/ms 100, stage/main/update 94.89, stage/main/pre_update 31.39, stage/render/prepare_resources 25.86, stage/render/prepare_assets 17.94, stage/render/render 17.74 |
| warm-up | 7.31 | 128.3 | pipelines/compile_ms 3105, pipelines/driver_ms 2830, pipelines/wait_ms 2465, pipelines/front_ms 274, render/thread/ms 194, render/busy/ms 192, main/busy/ms 190, stage/main/update 92.62, stage/main/post_update 47.95, stage/render/prepare_flush 45.98, stage/render/prepare_assets 43.47, stage/render/prepare_resources 37.23 |
| warm-up | 7.41 | 96.6 | pipelines/wait_ms 886, pipelines/compile_ms 411, pipelines/driver_ms 288, main/busy/ms 239, render/thread/ms 204, render/busy/ms 202, pipelines/front_ms 122, stage/main/update 93.60, stage/main/post_update 64.98, stage/render/prepare_assets 62.60, stage/render/prepare_flush 55.74, stage/main/fixed_main_loop 43.46 |
| warm-up | 7.64 | 226.9 | pipelines/compile_ms 3245, pipelines/driver_ms 2959, pipelines/wait_ms 1323, pipelines/front_ms 286, main/busy/ms 281, render/thread/ms 259, render/busy/ms 257, stage/main/update 147, stage/render/prepare_resources 63.45, stage/render/prepare_write_phase_buffers 59.02, stage/render/prepare_assets 55.84, stage/main/fixed_main_loop 51.56 |
| warm-up | 7.90 | 259.5 | pipelines/compile_ms 3269, pipelines/driver_ms 3005, pipelines/wait_ms 989, render/thread/ms 438, render/busy/ms 436, main/busy/ms 280, pipelines/front_ms 264, stage/render/prepare_assets 177, stage/main/update 159, stage/render/prepare_resources 98.52, stage/render/prepare_write_phase_buffers 69.18, stage/render/prepare_flush 60.21 |
| warm-up | 8.10 | 129.1 | pipelines/compile_ms 2792, pipelines/driver_ms 2703, pipelines/wait_ms 899, main/busy/ms 271, render/thread/ms 133, render/busy/ms 132, stage/main/update 127, pipelines/front_ms 88.78, stage/main/fixed_main_loop 55.46, stage/main/post_update 52.88, stage/render/prepare_assets 46.37, stage/render/prepare_resources 41.91 |
| warm-up | 8.27 | 167.2 | pipelines/wait_ms 13.5 k, pipelines/compile_ms 12.4 k, pipelines/driver_ms 11.7 k, pipelines/front_ms 749, main/busy/ms 308, render/thread/ms 152, render/busy/ms 150, stage/main/update 130, stage/main/post_update 104, stage/render/prepare_assets 45.59, stage/render/prepare_resources 41.35, stage/main/pre_update 35.75 |
| warm-up | 8.47 | 201.8 | pipelines/wait_ms 18.3 k, pipelines/compile_ms 13.0 k, pipelines/driver_ms 12.0 k, pipelines/front_ms 1016, main/busy/ms 279, render/thread/ms 207, render/busy/ms 205, stage/main/update 115, stage/main/post_update 82.67, stage/render/prepare_assets 58.04, stage/main/pre_update 43.06, stage/main/fixed_main_loop 34.65 |
| warm-up | 8.66 | 194.8 | pipelines/wait_ms 17.5 k, pipelines/compile_ms 3757, pipelines/driver_ms 3285, pipelines/front_ms 472, render/thread/ms 283, render/busy/ms 280, main/busy/ms 274, stage/main/update 112, stage/render/prepare_resources 75.55, stage/render/prepare_assets 71.22, stage/main/fixed_main_loop 67.46, stage/main/post_update 61.21 |
| warm-up | 9.05 | 328.8 | main/busy/ms 379, render/thread/ms 211, render/busy/ms 209, stage/main/post_update 192, stage/main/update 132, stage/render/prepare_write_phase_buffers 79.41, stage/render/prepare_resources 65.81, stage/render/prepare_assets 33.84, stage/main/pre_update 31.66, stage/main/fixed_main_loop 18.47, scene/load/chains/ms 10.32, stage/render/render 9.77 |
| warm-up | 9.23 | 175.6 | pipelines/wait_ms 7568, pipelines/compile_ms 2210, pipelines/driver_ms 2179, main/busy/ms 318, render/thread/ms 315, render/busy/ms 313, stage/main/update 117, stage/main/post_update 86.89, stage/render/prepare_resources 76.03, stage/render/prepare_flush 72.02, stage/render/prepare_write_phase_buffers 68.11, stage/render/prepare_assets 50.94 |
| warm-up | 9.64 | 330.2 | main/busy/ms 335, render/thread/ms 266, render/busy/ms 258, stage/main/update 160, stage/main/fixed_main_loop 103, stage/render/prepare_resources 94.12, stage/render/prepare_assets 56.44, stage/main/post_update 46.35, stage/render/prepare_write_phase_buffers 43.19, stage/render/render 30.05, render/graph/ms 21.94, stage/main/pre_update 21.87 |
| warm-up | 9.81 | 113.7 | main/busy/ms 197, stage/main/update 107, render/thread/ms 95.75, render/busy/ms 93.81, stage/main/post_update 34.83, stage/main/fixed_main_loop 27.80, stage/main/pre_update 24.64, stage/render/prepare_assets 23.71, stage/render/render 19.52, stage/render/prepare_resources 17.90, render/graph/ms 17.50, stage/render/graph_submit 14.68 |
| warm-up | 9.93 | 126.4 | main/busy/ms 154, render/thread/ms 131, render/busy/ms 129, stage/main/update 99.40, stage/render/render 28.76, stage/main/post_update 27.97, stage/render/prepare_resources 27.16, render/graph/ms 26.92, stage/render/prepare_assets 26.49, stage/render/prepare_flush 22.35, stage/main/fixed_main_loop 15.56, stage/render/camera_driver 13.95 |
| warm-up | 10.07 | 136.3 | pipelines/compile_ms 9069, pipelines/driver_ms 8660, pipelines/wait_ms 2539, pipelines/front_ms 409, render/thread/ms 214, render/busy/ms 213, main/busy/ms 184, stage/main/update 96.81, stage/render/prepare_write_phase_buffers 61.53, stage/main/post_update 56.39, stage/render/prepare_flush 53.67, stage/render/prepare_assets 35.67 |
| warm-up | 10.28 | 176.0 | pipelines/wait_ms 24.2 k, pipelines/compile_ms 2623, pipelines/driver_ms 2379, pipelines/front_ms 244, main/busy/ms 208, render/thread/ms 131, render/busy/ms 129, stage/main/update 114, stage/main/post_update 35.47, stage/main/pre_update 32.36, stage/main/fixed_main_loop 24.29, stage/render/render 24.28 |
| warm-up | 10.48 | 140.8 | pipelines/wait_ms 51.3 k, pipelines/compile_ms 701, pipelines/driver_ms 496, pipelines/front_ms 204, main/busy/ms 164, render/thread/ms 141, render/busy/ms 139, stage/main/update 93.80, stage/main/fixed_main_loop 40.64, stage/render/prepare_resources 36.54, stage/render/prepare_flush 28.99, stage/render/prepare_bind_groups 20.66 |
| warm-up | 10.63 | 110.2 | pipelines/wait_ms 18.6 k, main/busy/ms 181, pipelines/compile_ms 142, pipelines/driver_ms 119, render/thread/ms 101, render/busy/ms 99.56, stage/main/update 97.83, stage/main/post_update 56.16, stage/render/prepare_flush 38.04, pipelines/front_ms 22.72, stage/render/prepare_resources 20.63, stage/render/prepare_assets 15.69 |
| warm-up | 10.82 | 118.6 | pipelines/wait_ms 12.7 k, main/busy/ms 239, stage/main/update 151, pipelines/compile_ms 151, pipelines/driver_ms 119, render/thread/ms 82.81, render/busy/ms 81.26, pipelines/front_ms 31.99, stage/main/post_update 30.60, stage/main/fixed_main_loop 30.01, stage/render/prepare_resources 29.27, stage/main/pre_update 25.50 |
| warm-up | 11.01 | 191.8 | pipelines/wait_ms 30.0 k, pipelines/compile_ms 6207, pipelines/driver_ms 5376, pipelines/front_ms 831, main/busy/ms 231, render/thread/ms 144, render/busy/ms 142, stage/main/update 139, stage/main/pre_update 43.74, stage/render/prepare_bind_groups 33.92, stage/render/prepare_resources 31.76, stage/render/prepare_write_phase_buffers 24.86 |
| warm-up | 11.40 | 153.8 | pipelines/wait_ms 24.0 k, pipelines/compile_ms 10.4 k, pipelines/driver_ms 9451, pipelines/front_ms 944, main/busy/ms 193, render/thread/ms 165, render/busy/ms 163, stage/main/update 120, stage/render/prepare_resources 47.19, stage/main/fixed_main_loop 41.92, stage/render/prepare_assets 41.53, stage/render/prepare_flush 29.65 |
| warm-up | 11.63 | 152.3 | pipelines/wait_ms 20.8 k, pipelines/compile_ms 4084, pipelines/driver_ms 3689, pipelines/front_ms 396, main/busy/ms 268, render/thread/ms 146, render/busy/ms 144, stage/main/update 104, stage/main/fixed_main_loop 66.36, stage/main/post_update 48.68, stage/render/prepare_write_phase_buffers 37.58, stage/main/pre_update 37.44 |
| warm-up | 11.84 | 128.4 | pipelines/compile_ms 11.7 k, pipelines/driver_ms 10.9 k, pipelines/wait_ms 3176, pipelines/front_ms 801, main/busy/ms 230, stage/main/update 102, render/thread/ms 94.23, render/busy/ms 92.46, stage/main/fixed_main_loop 62.69, stage/main/post_update 39.99, stage/render/prepare_bind_groups 24.60, stage/main/pre_update 23.02 |
| warm-up | 11.96 | 115.5 | pipelines/compile_ms 8332, pipelines/driver_ms 7751, pipelines/wait_ms 5501, pipelines/front_ms 581, main/busy/ms 224, render/thread/ms 105, render/busy/ms 103, stage/main/update 99.78, stage/main/fixed_main_loop 70.51, stage/main/post_update 41.44, stage/render/prepare_resources 28.26, stage/render/prepare_assets 27.46 |
| warm-up | 12.10 | 138.2 | pipelines/compile_ms 4606, pipelines/driver_ms 4370, pipelines/wait_ms 3467, main/busy/ms 238, pipelines/front_ms 235, render/thread/ms 128, render/busy/ms 127, stage/main/update 94.89, stage/main/fixed_main_loop 78.55, stage/main/post_update 46.72, stage/render/prepare_flush 25.08, stage/render/prepare_assets 24.50 |
| warm-up | 12.21 | 108.7 | pipelines/compile_ms 4536, pipelines/driver_ms 4332, pipelines/wait_ms 393, main/busy/ms 235, pipelines/front_ms 204, render/thread/ms 130, render/busy/ms 129, stage/main/update 99.93, stage/main/fixed_main_loop 74.06, stage/main/post_update 40.50, stage/render/prepare_assets 30.54, stage/render/prepare_flush 27.33 |
| warm-up | 12.33 | 124.5 | main/busy/ms 207, render/thread/ms 124, render/busy/ms 122, stage/main/update 96.65, stage/main/fixed_main_loop 52.93, stage/main/post_update 38.45, stage/render/prepare_bind_groups 34.02, stage/render/prepare_assets 32.66, stage/render/prepare_resources 17.11, stage/render/render 16.90, bigspace/total/ms 16.52, stage/main/pre_update 16.15 |
| warm-up | 12.47 | 142.4 | pipelines/wait_ms 7213, pipelines/compile_ms 899, pipelines/driver_ms 802, render/thread/ms 180, render/busy/ms 178, main/busy/ms 176, stage/main/update 98.21, pipelines/front_ms 97.00, stage/render/prepare_resources 48.30, stage/render/prepare_bind_groups 39.45, stage/main/fixed_main_loop 36.69, stage/render/prepare_flush 29.61 |
| warm-up | 12.62 | 143.1 | pipelines/wait_ms 7213, pipelines/compile_ms 899, pipelines/driver_ms 802, render/thread/ms 257, render/busy/ms 255, main/busy/ms 204, stage/main/update 108, pipelines/front_ms 97.00, stage/render/prepare_resources 81.08, stage/render/prepare_assets 46.15, stage/render/prepare_flush 45.94, stage/main/pre_update 37.00 |
| warm-up | 12.71 | 98.6 | pipelines/wait_ms 16.5 k, pipelines/compile_ms 283, render/thread/ms 238, render/busy/ms 235, main/busy/ms 221, pipelines/driver_ms 219, stage/main/update 110, stage/render/prepare_resources 95.72, pipelines/front_ms 63.93, stage/render/prepare_assets 46.94, stage/main/fixed_main_loop 43.01, stage/main/pre_update 39.59 |
| warm-up | 12.96 | 196.1 | pipelines/wait_ms 16.8 k, main/busy/ms 189, render/thread/ms 158, render/busy/ms 156, stage/main/update 107, pipelines/compile_ms 59.87, stage/main/post_update 50.62, pipelines/driver_ms 49.37, stage/render/prepare_assets 43.69, stage/render/prepare_flush 32.35, stage/render/render 27.86, bigspace/total/ms 26.66 |
| warm-up | 13.17 | 130.9 | pipelines/wait_ms 49.8 k, pipelines/compile_ms 2613, pipelines/driver_ms 2184, pipelines/front_ms 429, main/busy/ms 225, render/thread/ms 150, render/busy/ms 148, stage/main/update 111, stage/main/post_update 55.23, stage/main/fixed_main_loop 48.53, stage/render/prepare_assets 46.62, stage/render/prepare_resources 27.83 |
| warm-up | 13.33 | 101.6 | pipelines/wait_ms 34.6 k, pipelines/compile_ms 301, pipelines/driver_ms 234, main/busy/ms 181, stage/main/update 105, render/thread/ms 83.81, render/busy/ms 81.83, pipelines/front_ms 66.52, stage/main/post_update 35.64, stage/main/fixed_main_loop 28.79, stage/render/prepare_flush 27.31, stage/render/render 13.76 |
| warm-up | 13.45 | 115.8 | pipelines/compile_ms 9285, pipelines/wait_ms 9088, pipelines/driver_ms 8868, pipelines/front_ms 418, main/busy/ms 193, render/thread/ms 116, render/busy/ms 114, stage/main/update 101, stage/main/post_update 39.15, stage/main/fixed_main_loop 32.80, stage/render/prepare_flush 28.73, stage/render/render 25.56 |
| warm-up | 13.63 | 113.2 | pipelines/wait_ms 16.9 k, pipelines/compile_ms 211, main/busy/ms 190, pipelines/driver_ms 145, stage/main/update 99.60, render/thread/ms 93.29, render/busy/ms 91.12, pipelines/front_ms 66.74, stage/main/fixed_main_loop 49.05, stage/render/prepare_resources 29.53, stage/main/post_update 24.40, stage/render/prepare_write_phase_buffers 14.94 |
| warm-up | 13.80 | 173.2 | pipelines/wait_ms 12.2 k, main/busy/ms 206, render/thread/ms 186, render/busy/ms 184, pipelines/compile_ms 135, pipelines/driver_ms 95.37, stage/main/update 92.83, stage/main/fixed_main_loop 69.97, stage/render/prepare_resources 55.69, pipelines/front_ms 40.03, stage/render/prepare_assets 34.57, stage/render/prepare_flush 34.25 |
| warm-up | 14.01 | 159.3 | pipelines/wait_ms 33.9 k, pipelines/compile_ms 9301, pipelines/driver_ms 8584, pipelines/front_ms 716, main/busy/ms 204, render/thread/ms 137, render/busy/ms 135, stage/main/update 111, stage/render/prepare_flush 35.96, stage/main/fixed_main_loop 35.29, stage/main/post_update 31.51, stage/render/prepare_resources 25.06 |
| warm-up | 14.27 | 184.6 | pipelines/wait_ms 8202, pipelines/compile_ms 3409, pipelines/driver_ms 3170, pipelines/front_ms 239, main/busy/ms 230, render/thread/ms 166, render/busy/ms 164, stage/main/update 101, stage/main/fixed_main_loop 58.19, stage/main/post_update 44.10, stage/render/prepare_resources 41.02, stage/render/prepare_assets 39.27 |
| warm-up | 14.48 | 147.4 | pipelines/wait_ms 26.9 k, main/busy/ms 220, pipelines/compile_ms 191, render/thread/ms 135, render/busy/ms 134, pipelines/driver_ms 121, stage/main/update 107, pipelines/front_ms 69.84, stage/main/post_update 56.20, stage/render/prepare_resources 52.27, stage/main/fixed_main_loop 33.45, stage/render/prepare_assets 23.46 |
| warm-up | 14.71 | 166.2 | pipelines/wait_ms 15.5 k, pipelines/compile_ms 3117, pipelines/driver_ms 2881, pipelines/front_ms 236, main/busy/ms 206, render/thread/ms 149, render/busy/ms 147, stage/main/update 104, stage/render/prepare_resources 86.83, stage/main/post_update 48.56, stage/main/fixed_main_loop 45.64, stage/render/prepare_assets 17.32 |
| warm-up | 14.88 | 166.5 | pipelines/wait_ms 22.7 k, pipelines/compile_ms 316, pipelines/front_ms 268, render/thread/ms 262, render/busy/ms 260, main/busy/ms 171, stage/main/update 87.53, stage/render/prepare_resources 79.70, stage/render/render 65.15, render/graph/ms 63.36, stage/main/post_update 48.64, pipelines/driver_ms 47.51 |
| warm-up | 15.09 | 127.1 | pipelines/wait_ms 11.0 k, pipelines/compile_ms 6634, pipelines/driver_ms 6227, pipelines/front_ms 407, main/busy/ms 243, render/thread/ms 165, render/busy/ms 163, stage/main/update 108, stage/main/fixed_main_loop 68.75, stage/render/prepare_resources 65.41, stage/main/post_update 40.75, stage/render/prepare_bind_groups 29.34 |
| warm-up | 15.19 | 101.4 | pipelines/wait_ms 17.5 k, pipelines/compile_ms 6732, pipelines/driver_ms 6293, pipelines/front_ms 438, main/busy/ms 235, render/thread/ms 146, render/busy/ms 144, stage/main/update 109, stage/render/prepare_resources 55.22, stage/main/post_update 41.70, stage/main/fixed_main_loop 38.32, stage/main/pre_update 35.15 |
| warm-up | 15.29 | 96.0 | pipelines/wait_ms 6569, main/busy/ms 248, stage/main/update 116, render/thread/ms 105, render/busy/ms 104, pipelines/compile_ms 97.31, pipelines/driver_ms 65.98, stage/main/post_update 53.32, stage/main/pre_update 36.27, stage/main/fixed_main_loop 35.84, pipelines/front_ms 31.33, stage/render/prepare_resources 29.57 |
| warm-up | 15.41 | 121.6 | main/busy/ms 213, stage/main/update 109, render/thread/ms 71.48, render/busy/ms 69.42, stage/main/fixed_main_loop 45.76, stage/main/post_update 40.89, stage/render/prepare_assets 17.59, stage/render/render 14.38, render/graph/ms 12.15, stage/main/pre_update 11.60, stage/render/prepare_bind_groups 10.63, encode//sum 8.36 |
| warm-up | 16.24 | 130.3 | pipelines/wait_ms 9846, pipelines/compile_ms 4501, pipelines/driver_ms 4026, pipelines/front_ms 475, main/busy/ms 154, stage/main/update 100, render/thread/ms 87.83, render/busy/ms 85.96, stage/render/prepare_flush 37.30, stage/main/fixed_main_loop 25.87, stage/render/prepare_assets 15.93, stage/main/post_update 14.94 |

## Run

- `target/profiling/bench-v2.exe` view Balmora --hour 22 --weather clear --bench benchmarks/exterior_balmora.json --ab shadow.lamp.v2=true,false --resolution 2560x1440 --bench-out target/perf\v2_balmora_night\balmora_night@2560x1440_ab-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 13%
- during the run: other processes 8% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1152 pmon samples)
- focus: clean
- nvidia-smi over the window (192 samples): GPU load **97%** (min 91%) · 2625 MHz (min 2625) · memory 8101 MHz · 89.6 W · 74 °C (max 79) · VRAM 6457 MiB · throttled 100% of samples

## Tunables

- `far.handoff_scale=1 (preset: sg.view_distance high`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `lod.bias=1 (preset: sg.view_distance high`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `lod.size_cull.min_distance_m=24 (preset: sg.view_distance high`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `lod.size_cull.min_px=2 (preset: sg.view_distance high`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `render.bloom=on (preset: sg.post high`
- `industry: screen-space-effects research 4.11 (bloom)`
- `ROADMAP 1.3 (temporal resolve))`
- `render.bloom.intensity=0.1 (preset: sg.post high`
- `industry: screen-space-effects research 4.11 (bloom)`
- `ROADMAP 1.3 (temporal resolve))`
- `render.gi.probes=on (preset: sg.lighting high`
- `measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level)`
- `gi.md slice 1)`
- `render.ssao.quality=medium (preset: sg.lighting high`
- `measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level)`
- `gi.md slice 1)`
- `render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value))`
- `sf.graphics_preset=high (preset: level requested)`
- `sg.effects=high (preset: level requested)`
- `sg.lighting=high (preset: level requested)`
- `sg.post=high (preset: level requested)`
- `sg.shadows=high (preset: level requested)`
- `sg.sky=high (preset: level requested)`
- `sg.textures=high (preset: level requested)`
- `sg.view_distance=high (preset: level requested)`
- `sg.water=high (preset: level requested)`
- `shadow.contact=on (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.length_m=0.3 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.steps=16 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.thickness_m=0.1 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.filter=auto (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high`
- `guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M)`
- `8192^2 Depth32Float is 256 MB (shadow fix F4))`
- `shadow.lamp.contact=on (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.lamp.count=48 (preset: sg.shadows high`
- `owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds`
- `16 vs 48 lamps no ms difference (ledger shadows 2026-11-22)`
- `Godot's default atlas holds 88 slots, 44 omni lights)`
- `shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01`
- `framework default 15-25 m))`
- `shadow.lamp.map_size_px=512 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.lamp.v2=off (command line: perf ab: phase 9 B)`
- `shadow.sun.cascades=3 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.distance_m=205 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.overlap=0.16 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.soft=on (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.soft_size_texels=10 (preset: sg.shadows high`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.split_lambda=0.8 (preset: sg.shadows high`
- `owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept`
- `a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure))`
- `sky.clouds.map_per_sample=on (preset: sg.sky high`
- `industry: weather.md (distant weather))`
- `surface.puddles=on (preset: sg.effects high`
- `industry: surface-weather.md "Budget")`
- `surface.shelter=on (preset: sg.effects high`
- `industry: surface-weather.md "Budget")`
- `swim.breath.damage_per_s=3 (mod: fSuffocationDamage)`
- `swim.breath.hold_s=20 (mod: fHoldBreathTime)`
- `swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale)`
- `swim.enter_fraction=0.9 (mod: fSwimHeightScale)`
- `texture.max_size_px=2048 (preset: sg.textures high`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `texture.parallax.layers=32 (preset: sg.textures high`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `texture.parallax.relief_steps=5 (preset: sg.textures high`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `water.quality=high (preset: sg.water high`
- `industry: water.md "Performance budgets")`
