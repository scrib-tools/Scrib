# `exterior_run`

- bench_ground: true · build: release · camera: [-85.6, 64.5, 1173.4] -> [-175.6, 2.4, 1053.4] · cell: Bevyrrowind - Seyda Neen (2 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.stream.enabled=on (command line: --set); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 2527 frames over 39.8 s · **median 15.58 ms (64 fps)** · mean 15.74 · p95 19.62 · p99 24.02 (1% low 42 fps) · worst 53.12 ms · 29 spikes over 1.5× median · 42.2 stutters/min (work 12.1/min)
- warm-up: 269 frames over 10.4 s, worst 2806.9 ms
- hitches (> 39.0 ms): **3** measured, 34 in warm-up
- timed GPU passes: 12.50 ms of a 15.74 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 15.58 ms, limit 11 ms
- **FAIL** frame_ms: 28 stutters (> 1.5x moving median of 60) in 0.66 min = 42.24/min, limit 1/min
- **FAIL** worst frame 53.12 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.900 | 3.135 | 4.199 | 0.93 | 0.081 |
| dlss_super_resolution | 1.945 | 2.102 | 2.143 | 0.93 | 0.193 |
| sun_visibility | 1.152 | 1.246 | 1.372 | 0.93 | 0.007 |
| early prepass | 1.145 | 1.238 | 1.598 | 0.93 | 0.117 |
| water_shafts | 0.847 | 0.915 | 0.918 | 0.93 | 0.003 |
| water_caustics | 0.658 | 0.711 | 0.788 | 0.93 | 0.016 |
| water_velocity | 0.355 | 0.384 | 0.488 | 0.93 | 0.002 |
| atmosphere_luts | 0.334 | 0.361 | 0.375 | 0.93 | 0.003 |
| bloom | 0.299 | 0.323 | 0.338 | 0.93 | 0.069 |
| ssao | 0.297 | 0.320 | 0.328 | 0.93 | 0.008 |
| atmos_froxel_inject | 0.283 | 0.306 | 0.309 | 0.93 | 0.001 |
| clouds_trace | 0.270 | 0.292 | 0.369 | 0.93 | 0.001 |
| gpu_instance_materialization | 0.196 | 0.212 | 0.276 | 0.93 | 0.006 |
| water_sspr | 0.188 | 0.204 | 0.208 | 0.93 | 0.002 |
| clouds_composite | 0.182 | 0.197 | 0.200 | 0.93 | 0.002 |
| uniform_allocation | 0.132 | 0.142 | 0.188 | 0.93 | 0.024 |
| water_fft | 0.128 | 0.138 | 0.141 | 0.93 | 0.003 |
| upscaling | 0.119 | 0.129 | 0.136 | 0.93 | 0.004 |
| main_transmissive_pass_3d | 0.106 | 0.115 | 0.189 | 0.93 | 0.009 |
| render_sky | 0.098 | 0.106 | 0.113 | 0.93 | 0.002 |
| bin_unpacking | 0.095 | 0.102 | 0.135 | 0.93 | 0.017 |
| early_mesh_preprocessing | 0.088 | 0.095 | 0.140 | 0.93 | 0.005 |
| tonemapping | 0.083 | 0.090 | 0.095 | 0.93 | 0.004 |
| clouds_resolve | 0.076 | 0.083 | 0.084 | 0.93 | 0.001 |
| clustering | 0.063 | 0.069 | 0.077 | 0.93 | 0.022 |
| surface_trail | 0.062 | 0.068 | 0.079 | 0.93 | 0.002 |
| lightprobe_irradiance_map | 0.047 | 0.413 | 0.415 | 0.11 | 0.001 |
| water_snapshot | 0.046 | 0.050 | 0.060 | 0.93 | 0.002 |
| surface_exposure | 0.036 | 0.039 | 0.038 | 0.93 | 0.001 |
| range_unpacking | 0.034 | 0.036 | 0.045 | 0.93 | 0.003 |
| clouds_shadow | 0.029 | 0.032 | 0.034 | 0.93 | 0.004 |
| night_sky | 0.028 | 0.030 | 0.052 | 0.93 | 0.002 |
| surface_exposure_far | 0.028 | 0.030 | 0.031 | 0.93 | 0.002 |
| atmos_froxel_integrate | 0.027 | 0.029 | 0.031 | 0.93 | 0.001 |
| per_view_shadow_pass | 0.025 | 0.027 | 0.049 | 0.93 | 0.007 |
| lightprobe_radiance_map | 0.025 | 0.219 | 0.228 | 0.11 | 0.004 |
| main_transparent_pass_3d | 0.024 | 0.026 | 0.037 | 0.93 | 0.268 |
| water_mips | 0.020 | 0.022 | 0.023 | 0.93 | 0.002 |
| clouds_fog_light | 0.011 | 0.012 | 0.012 | 0.93 | 0.002 |
| atmosphere_environment | 0.010 | 0.010 | 0.013 | 0.93 | 0.003 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 0.92 | 0.003 |
| water_underwater | 0.002 | 0.135 | 0.144 | 0.01 | 0.002 |
| lightprobe_copy | 0.001 | 0.013 | 0.014 | 0.11 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.11 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.11 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.93 | 0.003 |
| water_waterline | 0.001 | 0.037 | 0.038 | 0.01 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.003 | 0.03 | 0.006 |
| weather_map | 0.000 | 0.014 | 0.014 | 0.00 | 0.001 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 13.603 | 16.282 | 32.36 | 34375.3 |
| render/thread/ms | 12.634 | 16.357 | 29.78 | 31927.0 |
| render/busy/ms | 9.834 | 12.767 | 29.24 | 24849.3 |
| stage/main/post_update | 8.253 | 9.728 | 26.83 | 20856.5 |
| stage/render/render | 6.067 | 8.006 | 25.38 | 15331.3 |
| render/graph/ms | 5.496 | 7.267 | 24.78 | 13887.5 |
| encode//sum | 5.403 | 7.736 | 43.82 | 13652.5 |
| stage/render/graph_submit | 4.060 | 5.684 | 23.24 | 10259.3 |
| encode/submit | 2.508 | 3.747 | 8.43 | 6336.6 |
| stage/render/prepare_views | 2.423 | 6.383 | 8.11 | 6121.7 |
| render/acquire/ms | 2.371 | 6.317 | 8.04 | 5992.0 |
| stage/main/update | 2.007 | 3.676 | 10.31 | 5071.0 |
| stage/main/fixed_main_loop | 1.644 | 2.341 | 6.86 | 4155.5 |
| encode/finish_wall | 1.615 | 2.343 | 19.62 | 4081.4 |
| stage/render/camera_driver | 1.348 | 1.633 | 3.46 | 3407.4 |
| encode/pass:shadow_directional_light/sum | 1.075 | 1.806 | 8.40 | 2717.0 |
| encode/pass:early prepass/sum | 0.954 | 1.377 | 19.22 | 2410.2 |
| encode/pass:main_opaque_pass_3d/sum | 0.912 | 1.372 | 3.13 | 2304.8 |
| stage/main/pre_update | 0.849 | 1.044 | 1.63 | 2146.4 |
| stage/render/prepare_write_phase_buffers | 0.691 | 1.026 | 1.80 | 1747.1 |
| stage/render/prepare_assets | 0.664 | 1.712 | 8.63 | 1678.6 |
| bigspace/total/ms | 0.543 | 1.384 | 2.76 | 1371.1 |
| stage/render/prepare_resources | 0.497 | 0.611 | 1.54 | 1254.9 |
| stage/render/prepare_bind_groups | 0.495 | 0.798 | 2.23 | 1251.9 |
| encode/pass:main_transparent_pass_3d/sum | 0.467 | 0.698 | 1.14 | 1179.5 |
| render/present/ms | 0.430 | 0.560 | 2.74 | 1085.8 |
| stage/main/first | 0.384 | 0.493 | 5.43 | 969.5 |
| stage/render/prepare_meshes | 0.377 | 0.517 | 3.20 | 953.1 |
| pipelines/compile_ms | 0.333 | 0.000 | 687.11 | 842.2 |
| stage/render/prepare_flush | 0.330 | 0.544 | 2.74 | 834.9 |
| stage/render/prepare_batch_phases | 0.307 | 0.432 | 1.05 | 776.9 |
| controller/feed/ms | 0.271 | 0.397 | 0.61 | 684.6 |
| stage/main/last | 0.264 | 0.332 | 1.41 | 667.2 |
| pipelines/driver_ms | 0.243 | 0.000 | 606.52 | 612.9 |
| stage/render/extract_commands | 0.221 | 0.271 | 0.65 | 557.8 |
| stream/drive/ms | 0.205 | 0.402 | 2.61 | 518.6 |
| stage/render/create_views | 0.202 | 0.260 | 0.57 | 511.3 |
| stage/render/specialize | 0.196 | 0.290 | 6.07 | 494.5 |
| stage/render/queue | 0.186 | 0.260 | 3.00 | 469.1 |
| bigspace/low_precision/ms | 0.170 | 0.359 | 2.05 | 428.7 |
| anim/evaluate/ms | 0.149 | 0.364 | 19.60 | 377.8 |
| stream/tick/ms | 0.136 | 0.210 | 0.47 | 343.3 |
| anim/evaluate_cpu/ms | 0.134 | 0.190 | 0.83 | 339.8 |
| bigspace/high_precision/ms | 0.127 | 0.291 | 2.24 | 321.9 |
| encode/pass:main_transmissive_pass_3d/sum | 0.117 | 0.195 | 0.80 | 295.0 |
| terrain/update/ms | 0.101 | 0.359 | 2.33 | 254.1 |
| pipelines/front_ms | 0.091 | 0.000 | 84.29 | 229.3 |
| controller/move/ms | 0.075 | 0.122 | 1.14 | 188.8 |
| controller/write/ms | 0.067 | 0.091 | 0.27 | 169.6 |
| physics/step/ms | 0.065 | 0.110 | 0.68 | 163.6 |
| terrain/select/ms | 0.055 | 0.298 | 0.48 | 138.4 |
| stage/render/prepare_collect_phase_buffers | 0.054 | 0.098 | 0.21 | 136.6 |
| encode/resolve_diagnostics/sum | 0.053 | 0.086 | 0.28 | 133.2 |
| stage/render/phase_sort | 0.038 | 0.059 | 0.17 | 96.1 |
| physics/insert/ms | 0.032 | 0.366 | 0.63 | 81.3 |
| weather/map/ms | 0.027 | 0.036 | 0.08 | 68.0 |
| scene/load/wanted/ms | 0.026 | 0.000 | 2.14 | 64.7 |
| stage/render/cleanup | 0.025 | 0.041 | 0.33 | 64.4 |
| far/select/ms | 0.020 | 0.132 | 0.47 | 51.1 |
| encode/camera_driver_span_begin/sum | 0.019 | 0.035 | 0.38 | 47.8 |
| encode/camera_driver_span_end/sum | 0.017 | 0.031 | 0.14 | 42.9 |
| character/finish/ms | 0.012 | 0.002 | 3.71 | 30.4 |
| weather/eval/ms | 0.011 | 0.015 | 0.06 | 28.1 |
| script/update/ms | 0.010 | 0.014 | 0.05 | 24.6 |
| stream/upload/ms | 0.009 | 0.000 | 0.96 | 23.3 |
| stream/poll_models/ms | 0.009 | 0.006 | 0.81 | 21.9 |
| anim/apply/ms | 0.008 | 0.017 | 0.49 | 21.3 |
| stream/spawn/ms | 0.008 | 0.000 | 1.14 | 20.5 |
| controller/avoid/ms | 0.008 | 0.012 | 0.14 | 20.1 |
| script/ui/ms | 0.006 | 0.010 | 0.08 | 14.6 |
| script/input/ms | 0.006 | 0.007 | 0.14 | 14.3 |
| stream/despawn/ms | 0.005 | 0.000 | 2.13 | 13.7 |
| scene/load/chains/ms | 0.004 | 0.000 | 5.78 | 10.5 |
| stream/deactivate/ms | 0.003 | 0.000 | 0.66 | 8.5 |
| stream/activate/ms | 0.003 | 0.000 | 0.63 | 8.5 |
| stream/assets_ready/ms | 0.003 | 0.006 | 0.44 | 6.7 |
| scene/load/plan/ms | 0.002 | 0.000 | 0.33 | 5.8 |
| stream/poll_fetches/ms | 0.001 | 0.004 | 0.07 | 3.7 |
| stream/promote/ms | 0.001 | 0.002 | 0.02 | 3.4 |
| weather/fx/ms | 0.001 | 0.002 | 0.02 | 2.6 |
| shapes/activate/ms | 0.001 | 0.001 | 0.03 | 1.9 |
| stage/render/prepare | 0.001 | 0.003 | 0.08 | 1.8 |
| weather/apply/ms | 0.000 | 0.001 | 0.00 | 0.9 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.04 | 0.3 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.02 | 0.0 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 0 | 0 |
| anim/a1/count | count | 0 | 6 | 2 |
| anim/a2/count | count | 1 | 6 | 0 |
| anim/a3/count | count | 441 | 490 | 489 |
| anim/characters/count | count | 441 | 492 | 491 |
| anim/evaluated/count | count | 15 | 25 | 15 |
| controller/movers/count | count | 16 | 19 | 15 |
| crowd/c0/count | count | 13 | 23 | 22 |
| crowd/c0/joints/count | count | 557 | 1086 | 1008 |
| crowd/c0/meshes/count | count | 156 | 315 | 300 |
| crowd/c1/count | count | 80 | 102 | 102 |
| crowd/c1/joints/count | count | 3673 | 4461 | 4461 |
| crowd/c1/meshes/count | count | 1067 | 1228 | 1228 |
| crowd/c2/count | count | 353 | 372 | 367 |
| crowd/c2/joints/count | count | 5477 | 5782 | 5578 |
| crowd/c2/meshes/count | count | 1623 | 1707 | 1649 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 217 | 233 | 212 |
| crowd/joints_extracted/count | count | 355 | 5022 | 492 |
| crowd/joints_uploaded/count | count | 5104 | 5351 | 5055 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 40.6 k | 52.3 k | 51.3 k |
| encode//max | ms | 0.62 | 19.41 | 0.41 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.38 | 0.01 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.14 | 0.01 |
| encode/finish_critical | ms | 1.17 | 19.41 | 1.24 |
| encode/pass:early prepass/max | ms | 0.93 | 19.22 | 1.06 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.91 | 3.13 | 1.24 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.11 | 0.80 | 0.06 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.44 | 1.14 | 0.46 |
| encode/pass:shadow_directional_light/max | ms | 1.01 | 8.40 | 1.08 |
| encode/resolve_diagnostics/max | ms | 0.05 | 0.28 | 0.04 |
| far/entities | count | 2374 | 2374 | 2374 |
| far/forced | count | 0 | 0 | 0 |
| far/impostors | count | 54.7 k | 54.7 k | 54.7 k |
| far/impostors/no_prepass | count | 0 | 0 | 0 |
| far/lights | count | 6515 | 6515 | 6515 |
| far/nodes/l1 | count | 778 | 778 | 778 |
| far/nodes/l2 | count | 25 | 25 | 25 |
| far/nodes/l3 | count | 4 | 4 | 4 |
| far/resident/bytes | bytes | 167.89 M | 167.89 M | 167.89 M |
| far/triangles | count | 4.09 M | 4.09 M | 4.09 M |
| frame/work/ms | ms | 14.57 | 32.36 | 14.41 |
| gpu/timed/ms | ms | 14.16 | 16.59 | 13.98 |
| groundcover/batches/count | count | 6 | 10 | 4 |
| groundcover/jobs/pending | count | 0 | 3 | 0 |
| groundcover/scatter/us | us | 1113 | 1596 | 1113 |
| groundcover/slots/capacity | count | 86.0 k | 149.5 k | 135.7 k |
| groundcover/slots/capacity_bytes | bytes | 5.51 M | 9.57 M | 8.69 M |
| groundcover/slots/live | count | 13.9 k | 40.3 k | 40.3 k |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 6 | 8 | 6 |
| groundcover/tiles/resident | count | 66 | 69 | 69 |
| groundcover/tiles/scattered | count | 66 | 69 | 69 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 1.50 M | 0 |
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 2394 | 2738 | 2738 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 285.5 k | 334.7 k | 334.7 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 10.7 k | 13.1 k | 13.0 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 332.05 M | 341.00 M | 341.00 M |
| phases/alpha_mask3d/batch_sets | count | 11 | 13 | 9 |
| phases/alpha_mask3d/bins | count | 361 | 382 | 318 |
| phases/alpha_mask3d/instance_batches | count | 4 | 6 | 2 |
| phases/alpha_mask3d/instance_draws | count | 611 | 674 | 674 |
| phases/alpha_mask3d/instance_slots | count | 13.6 k | 14.2 k | 8192 |
| phases/alpha_mask3d/items | count | 691 | 725 | 634 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 7 | 7 | 6 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 11 | 13 | 9 |
| phases/alpha_mask3d_prepass/bins | count | 361 | 382 | 318 |
| phases/alpha_mask3d_prepass/instance_batches | count | 4 | 6 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 611 | 674 | 674 |
| phases/alpha_mask3d_prepass/instance_slots | count | 13.6 k | 14.2 k | 8192 |
| phases/alpha_mask3d_prepass/items | count | 691 | 725 | 634 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 7 | 7 | 6 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 29 | 30 | 29 |
| phases/opaque3d/bins | count | 1362 | 1463 | 1203 |
| phases/opaque3d/instance_batches | count | 6 | 8 | 6 |
| phases/opaque3d/instance_draws | count | 5737 | 6353 | 6353 |
| phases/opaque3d/instance_slots | count | 127.0 k | 185.1 k | 176.7 k |
| phases/opaque3d/items | count | 3027 | 3226 | 2816 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 22 | 23 | 23 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 25 | 26 | 25 |
| phases/opaque3d_prepass/bins | count | 1362 | 1463 | 1203 |
| phases/opaque3d_prepass/instance_batches | count | 6 | 8 | 6 |
| phases/opaque3d_prepass/instance_draws | count | 5737 | 6353 | 6353 |
| phases/opaque3d_prepass/instance_slots | count | 127.0 k | 185.1 k | 176.7 k |
| phases/opaque3d_prepass/items | count | 3027 | 3226 | 2816 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 18 | 19 | 19 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 11 | 60 | 15 |
| phases/shadow/bins | count | 1492 | 2270 | 1437 |
| phases/shadow/instance_batches | count | 6 | 18 | 4 |
| phases/shadow/instance_draws | count | 6599 | 21.1 k | 7023 |
| phases/shadow/instance_slots | count | 49.8 k | 149.5 k | 49.2 k |
| phases/shadow/items | count | 4914 | 10.9 k | 4829 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 34 | 48 | 40 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2471 | 3386 | 3333 |
| physics/items | count | 20 | 368 | 305 |
| physics/pending | count | 0 | 209 | 0 |
| physics/terrain/chunks | count | 68 | 80 | 80 |
| pipelines/total | count | 368 | 371 | 371 |
| pipelines/waiting | count | 0 | 1 | 0 |
| precache/draw_waiting | count | 0 | 1 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 16 | 220 | 16 |
| preprocess/bind_groups_created | count | 11 | 211 | 11 |
| preprocess/bind_groups_materialize | count | 0 | 14 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 7 | 5 |
| preprocess/bind_groups_reused | count | 132 | 148 | 145 |
| process/cpu_usage | % | 29.33 | 50.48 | 18.47 |
| process/mem_usage | GiB | 3.61 | 3.73 | 3.73 |
| scene/batch/chain/capacity | count | 0 | 0 | 0 |
| scene/batch/chain/count | count | 0 | 0 | 0 |
| scene/batch/chain/high_water | count | 0 | 0 | 0 |
| scene/batch/chain/live | count | 0 | 0 | 0 |
| scene/batch/chain/overflow | count | 0 | 0 | 0 |
| scene/batch/masked/capacity | count | 8192 | 8192 | 8192 |
| scene/batch/masked/count | count | 2 | 2 | 2 |
| scene/batch/masked/high_water | count | 1921 | 2077 | 2077 |
| scene/batch/masked/live | count | 1921 | 2077 | 2077 |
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
| scene/batch/opaque/high_water | count | 19.1 k | 20.6 k | 20.6 k |
| scene/batch/opaque/live | count | 19.1 k | 20.6 k | 20.6 k |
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
| scene/cells/resident | count | 123 | 133 | 133 |
| scene/chains/high_water | count | 1339 | 1473 | 1473 |
| scene/chains/live | count | 1339 | 1473 | 1473 |
| scene/chains/pending | count | 0 | 0 | 0 |
| scene/overflow/instances | count | 0 | 0 | 0 |
| scene/promoted | count | 0 | 0 | 0 |
| scene/slots/batch_bump | count | 21.1 k | 22.7 k | 22.7 k |
| scene/slots/batch_capacity | count | 49.2 k | 49.2 k | 49.2 k |
| scene/slots/batch_capacity_bytes | bytes | 3.15 M | 3.15 M | 3.15 M |
| scene/slots/batch_live | count | 21.1 k | 22.7 k | 22.7 k |
| scene/slots/scene_bump | count | 21.1 k | 22.7 k | 22.7 k |
| scene/slots/scene_live | count | 21.1 k | 22.7 k | 22.7 k |
| scene/slots/waste | count | 0 | 303 | 11 |
| script/ctx/mw.legacy/mib | count | 0.47 | 0.47 | 0.47 |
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
| skin/blocks_changed/count | count | 10 | 226 | 12 |
| skin/blocks_skipped/count | count | 208 | 223 | 200 |
| skin/blocks_walked/count | count | 10 | 226 | 12 |
| skin/joint_bytes_written/bytes | bytes | 26.9 k | 346.9 k | 32.5 k |
| skin/joints_written/count | count | 420 | 5421 | 508 |
| skin/upload_writes/count | count | 7 | 26 | 3 |
| started_load_count |  | 5670 | 6433 | 6433 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 192 | 368 | 355 |
| statics/materials_bound | count | 192 | 368 | 355 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 2 | 0 |
| stream/assets/queue | count | 0 | 2 | 1 |
| stream/deactivate/queue | count | 0 | 1 | 0 |
| stream/despawn/queue | count | 0 | 1 | 0 |
| stream/fetch/queue | count | 0 | 3 | 0 |
| stream/latency/s | s | 0.07 | 0.12 | 0.05 |
| stream/model_queue | count | 0 | 71 | 1 |
| stream/models | count | 183 | 393 | 384 |
| stream/oldest_request/s | s | 0 | 0.27 | 0.07 |
| stream/page_cache/bytes | bytes | 16.28 M | 16.52 M | 16.52 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 3 | 1 |
| stream/resident_cells | count | 792 | 797 | 797 |
| stream/spawn/queue | count | 0 | 1 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 36.95 | 65.31 | 30.98 |
| system/mem_usage | % | 77.59 | 78.98 | 78.94 |
| terrain/patches | count | 499 | 520 | 490 |
| textures/gpu_mib | MiB | 2067 | 2299 | 2299 |
| textures/images | count | 2336 | 2810 | 2810 |
| views/all/batch_sets | count | 86 | 133 | 87 |
| views/all/bins | count | 4996 | 5791 | 4479 |
| views/all/count | count | 5 | 9 | 5 |
| views/all/instance_batches | count | 26 | 46 | 20 |
| views/all/instance_draws | count | 19.8 k | 35.1 k | 21.1 k |
| views/all/instance_slots | count | 319.5 k | 544.8 k | 418.9 k |
| views/all/items | count | 12.3 k | 18.4 k | 11.7 k |
| views/all/pipelines | count | 87 | 102 | 94 |
| views/all/pipelines_distinct | count | 69 | 70 | 69 |
| views/all/work_items | count | 327.6 k | 557.9 k | 426.5 k |
| views/cascade/batch_sets | count | 11 | 60 | 15 |
| views/cascade/bins | count | 1492 | 2270 | 1437 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 6 | 18 | 4 |
| views/cascade/instance_draws | count | 6599 | 21.1 k | 7023 |
| views/cascade/instance_slots | count | 49.8 k | 149.5 k | 49.2 k |
| views/cascade/items | count | 4914 | 10.9 k | 4829 |
| views/cascade/pipelines | count | 34 | 48 | 40 |
| views/cascade/work_items | count | 49.9 k | 159.8 k | 49.4 k |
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
| views/main/batch_sets | count | 73 | 82 | 72 |
| views/main/bins | count | 3464 | 3648 | 3042 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 20 | 28 | 16 |
| views/main/instance_draws | count | 12.7 k | 14.1 k | 14.1 k |
| views/main/instance_slots | count | 270.3 k | 397.3 k | 369.8 k |
| views/main/items | count | 7424 | 7830 | 6900 |
| views/main/pipelines | count | 54 | 54 | 54 |
| views/main/work_items | count | 278.0 k | 405.5 k | 377.1 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 17.1 k | 24.1 k | 23.4 k |
| world/point_lights | count | 394 | 460 | 455 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 21.37 | 304 | 54.0 k |
| anim/events/count | count | 0.07 | 2 | 169 |
| assets/Image/added | count | 0.27 | 94 | 694 |
| assets/Image/modified | count | 0.25 | 15 | 631 |
| assets/Image/removed | count | 0.00 | 4 | 8 |
| assets/Mesh/added | count | 1.62 | 217 | 4096 |
| assets/Mesh/removed | count | 0.91 | 714 | 2296 |
| assets/StandardMaterial/added | count | 0.19 | 36 | 484 |
| assets/StandardMaterial/modified | count | 0.95 | 12 | 2392 |
| assets/StandardMaterial/removed | count | 0.05 | 26 | 128 |
| assets/WorldAsset/added | count | 0.01 | 7 | 36 |
| assets/WorldAsset/removed | count | 0.01 | 6 | 30 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.05 | 10 | 138 |
| character/finish/uploads | count | 0.02 | 6 | 39 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | 5.88 | 1005 | 14.9 k |
| encode//count | count | 32.25 | 64 | 81.5 k |
| encode/bind_walk/init_textures | count | 8931 | 20.5 k | 22.57 M |
| encode/bind_walk/init_textures_skipped | count | 64.8 k | 127.2 k | 163.72 M |
| encode/bind_walk/inits | count | 750 | 1528 | 1.89 M |
| encode/bind_walk/inits_skipped | count | 211 | 432 | 532.8 k |
| encode/bind_walk/merge_textures | count | 8845 | 20.3 k | 22.35 M |
| encode/bind_walk/merge_textures_skipped | count | 16.6 k | 31.3 k | 42.01 M |
| encode/bind_walk/merges | count | 131 | 262 | 332.3 k |
| encode/bind_walk/merges_skipped | count | 195 | 402 | 493.0 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 2527 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 2527 |
| encode/pass:early prepass/count | count | 1 | 2 | 2527 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 2527 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 2527 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 2527 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 2527 |
| encode/queue/command_buffers | count | 42.39 | 84 | 107.1 k |
| encode/queue/submits | count | 2.14 | 6 | 5400 |
| encode/queue/write_buffer/bytes | bytes | 2.50 M | 7.66 M | 6.31 G |
| encode/queue/write_buffer/calls | count | 276 | 586 | 696.9 k |
| encode/queue/write_buffer_with/bytes | bytes | 42.6 k | 1.11 M | 107.63 M |
| encode/queue/write_buffer_with/calls | count | 13.83 | 660 | 34.9 k |
| encode/queue/write_texture/bytes | bytes | 95.0 k | 8.91 M | 240.18 M |
| encode/queue/write_texture/calls | count | 1.45 | 74 | 3671 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 2527 |
| physics/inserts | count | 0.94 | 125 | 2385 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.53 | 166 | 1332 |
| physics/steps | count | 0.94 | 3 | 2387 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0 | 0 | 0 |
| pipelines/created | count | 0.00 | 1 | 3 |
| precache/hit | count | 0.00 | 2 | 5 |
| precache/missed | count | 0.00 | 1 | 3 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| scene/shift/rewrite_bytes | count | 999 | 1.36 M | 2.53 M |
| scene/shift/rewrites | count | 0.09 | 124 | 232 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.08 | 16 | 214 |
| stream/deactivate/items | count | 0.06 | 16 | 147 |
| stream/despawn/items | count | 0.04 | 10 | 91 |
| stream/fetch/items | count | 0.03 | 2 | 77 |
| stream/shift_guard/frames | count | 0.00 | 1 | 4 |
| stream/spawn/items | count | 0.14 | 17 | 357 |
| stream/upload/bytes | bytes | 15.5 k | 2.07 M | 39.18 M |
| stream/upload/items | count | 0.02 | 1 | 50 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 0.99 | 1 | 2491 |
| surface/deform_casters | count | 16.62 | 53 | 42.0 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 23 |
| surface/shelter_redraws | count | 0.02 | 1 | 55 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 3615 | 1.02 M | 9.14 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0.00 | 1 | 2 |

## Hitches (> 39.0 ms; slowest 37, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.81 | 2806.9 | main/busy/ms 2758, stage/main/post_update 2598, stage/main/update 103, surface/advance_cpu_ms 66.55, stage/main/pre_update 50.29, stage/main/first 2.05, stage/main/last 1.07, stage/main/fixed_main_loop 0.84, surface/cell_upload_ms 0.69, stream/drive/ms 0.29, anim/evaluate/ms 0.27, weather/map/ms 0.08 |
| warm-up | 3.72 | 912.4 | main/busy/ms 2810, stage/main/post_update 2627, render/thread/ms 848, render/busy/ms 693, stage/render/prepare_assets 601, stage/render/prepare_views 152, render/acquire/ms 152, stage/main/update 110, surface/advance_cpu_ms 66.55, stage/render/create_views 54.46, stage/main/pre_update 52.29, stage/render/render 21.65 |
| warm-up | 3.84 | 116.9 | render/thread/ms 962, render/busy/ms 712, stage/render/prepare_assets 604, main/busy/ms 166, stage/render/prepare_views 153, render/acquire/ms 152, stage/render/render 122, pipelines/compile_ms 102, render/present/ms 97.75, pipelines/driver_ms 76.93, stage/main/last 76.10, stage/render/create_views 54.72 |
| warm-up | 3.89 | 55.2 | pipelines/compile_ms 378, pipelines/front_ms 240, render/thread/ms 164, main/busy/ms 155, pipelines/driver_ms 138, stage/render/render 110, render/present/ms 97.73, stage/main/last 76.79, render/busy/ms 65.85, stage/main/post_update 31.14, terrain/update/ms 27.37, stage/render/prepare_assets 26.31 |
| warm-up | 3.98 | 86.5 | pipelines/wait_ms 2393, pipelines/compile_ms 946, pipelines/front_ms 828, render/thread/ms 130, render/busy/ms 126, main/busy/ms 122, pipelines/driver_ms 118, stage/main/post_update 64.77, stage/render/prepare_assets 42.86, stage/render/render 19.79, stage/main/fixed_main_loop 19.42, stage/main/pre_update 18.23 |
| warm-up | 4.09 | 114.7 | pipelines/wait_ms 7356, pipelines/compile_ms 2296, pipelines/front_ms 2127, main/busy/ms 204, render/thread/ms 192, render/busy/ms 191, pipelines/driver_ms 169, stage/main/update 77.84, stage/main/post_update 63.12, stage/main/fixed_main_loop 40.23, stage/render/prepare_flush 38.02, stage/render/prepare_assets 35.89 |
| warm-up | 4.18 | 88.6 | pipelines/wait_ms 6778, pipelines/compile_ms 2640, pipelines/front_ms 2480, render/thread/ms 184, render/busy/ms 182, pipelines/driver_ms 159, main/busy/ms 152, stage/main/update 82.26, stage/render/prepare_assets 73.83, stage/main/fixed_main_loop 37.83, encode//sum 28.86, stage/render/render 26.48 |
| warm-up | 4.27 | 58.1 | pipelines/compile_ms 421, pipelines/front_ms 402, pipelines/wait_ms 205, main/busy/ms 68.98, render/thread/ms 67.27, render/busy/ms 65.30, stage/render/render 26.65, encode//sum 25.06, render/graph/ms 24.92, stage/render/graph_submit 21.01, stage/main/fixed_main_loop 20.59, stage/main/post_update 18.81 |
| warm-up | 4.35 | 44.6 | pipelines/compile_ms 981, pipelines/front_ms 914, pipelines/wait_ms 189, render/thread/ms 77.10, render/busy/ms 74.83, main/busy/ms 73.30, pipelines/driver_ms 66.97, stage/main/post_update 22.41, stage/render/render 21.55, render/graph/ms 19.59, stage/main/pre_update 17.96, stage/main/update 16.90 |
| warm-up | 4.45 | 69.8 | pipelines/compile_ms 1507, pipelines/front_ms 1446, pipelines/wait_ms 532, render/thread/ms 78.67, render/busy/ms 76.87, main/busy/ms 74.40, pipelines/driver_ms 61.29, stage/main/post_update 38.85, stage/render/prepare_assets 38.20, stage/main/update 16.90, stage/render/render 13.65, render/graph/ms 11.79 |
| warm-up | 4.49 | 39.0 | pipelines/compile_ms 1507, pipelines/front_ms 1446, pipelines/wait_ms 532, render/thread/ms 95.69, render/busy/ms 89.84, main/busy/ms 77.91, pipelines/driver_ms 61.29, stage/render/prepare_assets 51.38, stage/main/post_update 38.16, stage/render/render 17.35, stage/main/update 17.00, stage/main/pre_update 13.53 |
| warm-up | 4.56 | 40.4 | pipelines/compile_ms 1008, pipelines/front_ms 979, render/thread/ms 74.37, render/busy/ms 72.88, pipelines/wait_ms 64.24, main/busy/ms 44.48, stage/render/prepare_assets 44.00, pipelines/driver_ms 29.06, stage/render/render 14.66, stage/main/update 13.39, render/graph/ms 13.20, stage/main/pre_update 12.74 |
| warm-up | 4.65 | 72.6 | pipelines/compile_ms 809, pipelines/front_ms 655, pipelines/wait_ms 181, pipelines/driver_ms 155, render/thread/ms 59.07, render/busy/ms 57.63, main/busy/ms 49.56, stage/render/prepare_flush 27.89, stage/main/update 17.79, stage/main/post_update 16.46, stage/render/render 10.35, stage/render/prepare_bind_groups 8.97 |
| warm-up | 4.75 | 64.3 | pipelines/compile_ms 1430, pipelines/front_ms 764, pipelines/driver_ms 667, render/thread/ms 96.54, render/busy/ms 92.82, main/busy/ms 66.57, pipelines/wait_ms 51.93, stage/render/render 32.64, render/graph/ms 30.93, stage/render/prepare_assets 26.57, stage/main/update 25.45, stage/main/post_update 23.35 |
| warm-up | 4.94 | 77.4 | pipelines/compile_ms 761, pipelines/front_ms 732, render/thread/ms 109, render/busy/ms 106, main/busy/ms 93.49, stage/main/post_update 39.89, stage/render/render 35.34, render/graph/ms 33.41, stage/main/update 30.50, pipelines/driver_ms 28.94, stage/render/graph_submit 28.25, stage/render/prepare_assets 26.41 |
| warm-up | 5.00 | 57.6 | pipelines/compile_ms 753, pipelines/front_ms 725, render/thread/ms 130, main/busy/ms 128, render/busy/ms 126, stage/main/update 58.52, stage/main/post_update 44.54, stage/render/prepare_assets 37.04, stage/render/render 36.80, render/graph/ms 34.25, stage/render/graph_submit 30.48, pipelines/driver_ms 28.23 |
| warm-up | 5.14 | 135.6 | pipelines/compile_ms 1654, pipelines/front_ms 1603, render/thread/ms 159, render/busy/ms 155, main/busy/ms 108, stage/render/prepare_assets 71.22, pipelines/wait_ms 67.06, pipelines/driver_ms 51.52, stage/main/update 50.10, stage/render/prepare_write_phase_buffers 35.58, stage/main/post_update 24.71, stage/main/pre_update 22.12 |
| warm-up | 5.18 | 43.9 | pipelines/compile_ms 1443, pipelines/front_ms 1389, render/thread/ms 146, render/busy/ms 144, main/busy/ms 93.29, pipelines/wait_ms 67.33, stage/render/prepare_assets 58.34, pipelines/driver_ms 53.51, stage/render/prepare_write_phase_buffers 35.20, stage/main/pre_update 28.67, stage/render/render 26.79, stage/main/update 26.39 |
| warm-up | 5.25 | 72.2 | pipelines/compile_ms 1555, pipelines/front_ms 1498, pipelines/wait_ms 157, main/busy/ms 122, render/thread/ms 104, render/busy/ms 102, stage/main/post_update 61.04, pipelines/driver_ms 57.45, stage/render/render 29.15, render/graph/ms 27.32, stage/render/prepare_assets 21.62, stage/main/update 21.35 |
| warm-up | 5.34 | 86.7 | pipelines/compile_ms 2161, pipelines/front_ms 2054, pipelines/wait_ms 222, render/thread/ms 135, render/busy/ms 133, main/busy/ms 115, pipelines/driver_ms 107, stage/main/post_update 70.26, stage/render/prepare_assets 43.83, stage/main/update 20.19, bigspace/total/ms 18.71, stage/render/render 18.58 |
| warm-up | 5.65 | 44.7 | pipelines/compile_ms 710, pipelines/front_ms 690, main/busy/ms 66.90, render/thread/ms 34.60, render/busy/ms 33.27, stage/main/update 28.03, pipelines/driver_ms 20.05, stage/main/post_update 19.18, stage/render/render 10.47, stage/main/fixed_main_loop 9.99, render/graph/ms 9.01, encode//sum 8.64 |
| warm-up | 5.71 | 52.8 | pipelines/compile_ms 680, pipelines/front_ms 661, main/busy/ms 60.53, render/thread/ms 48.89, render/busy/ms 47.23, stage/main/update 27.19, pipelines/driver_ms 19.33, stage/render/prepare_assets 13.84, stage/main/post_update 13.68, stage/main/fixed_main_loop 12.98, stage/render/render 12.48, render/graph/ms 10.63 |
| warm-up | 5.76 | 57.2 | pipelines/compile_ms 681, pipelines/front_ms 654, render/thread/ms 87.19, render/busy/ms 85.55, main/busy/ms 73.73, stage/main/fixed_main_loop 36.21, pipelines/driver_ms 26.90, stage/render/prepare_assets 25.53, stage/main/update 17.43, stage/render/render 14.87, stage/main/post_update 13.19, render/graph/ms 13.09 |
| warm-up | 5.81 | 47.3 | pipelines/compile_ms 2467, pipelines/driver_ms 1378, pipelines/front_ms 1089, render/thread/ms 100, render/busy/ms 98.71, main/busy/ms 70.35, pipelines/wait_ms 50.23, stage/main/fixed_main_loop 34.62, stage/render/prepare_assets 29.19, stage/render/prepare_resources 19.88, stage/main/update 17.15, stage/render/render 13.31 |
| warm-up | 6.04 | 54.0 | pipelines/compile_ms 265, pipelines/front_ms 256, main/busy/ms 80.71, render/thread/ms 52.52, stage/main/update 50.55, render/busy/ms 48.99, stage/render/render 19.41, render/graph/ms 15.67, stage/main/post_update 15.13, encode//sum 11.31, stage/render/graph_submit 10.75, stage/render/prepare_assets 10.72 |
| warm-up | 6.08 | 46.0 | pipelines/compile_ms 265, pipelines/front_ms 256, main/busy/ms 73.29, render/thread/ms 68.09, render/busy/ms 64.12, stage/main/update 40.28, stage/render/prepare_assets 23.45, stage/render/render 20.79, stage/main/post_update 17.26, render/graph/ms 16.68, encode//sum 14.31, stage/render/graph_submit 11.66 |
| warm-up | 6.79 | 48.3 | main/busy/ms 70.02, render/thread/ms 52.26, render/busy/ms 50.52, pipelines/compile_ms 49.15, pipelines/front_ms 46.31, stage/main/update 36.84, stage/main/post_update 17.91, stage/render/render 17.65, render/graph/ms 15.87, encode//sum 15.23, stage/render/prepare_assets 12.13, stage/render/graph_submit 11.33 |
| warm-up | 6.83 | 41.7 | pipelines/compile_ms 477, pipelines/front_ms 458, main/busy/ms 93.42, render/thread/ms 68.30, render/busy/ms 66.68, stage/main/post_update 43.43, stage/main/update 29.61, stage/render/render 19.47, pipelines/driver_ms 19.38, render/graph/ms 17.88, stage/render/prepare_assets 16.08, bigspace/total/ms 15.81 |
| warm-up | 6.91 | 82.6 | pipelines/compile_ms 677, pipelines/front_ms 653, main/busy/ms 115, render/thread/ms 95.14, render/busy/ms 93.54, stage/main/post_update 49.33, stage/main/update 43.33, pipelines/driver_ms 24.17, stage/render/render 20.14, render/graph/ms 18.52, bigspace/total/ms 18.11, stage/render/prepare_assets 15.84 |
| warm-up | 6.97 | 54.7 | pipelines/compile_ms 491, pipelines/front_ms 470, render/thread/ms 109, render/busy/ms 107, main/busy/ms 96.84, stage/main/update 46.90, stage/render/prepare_assets 32.57, stage/main/post_update 25.71, pipelines/driver_ms 21.04, stage/main/fixed_main_loop 16.63, stage/render/render 16.27, stage/render/prepare_resources 16.02 |
| warm-up | 7.33 | 47.7 | pipelines/compile_ms 670, pipelines/front_ms 651, main/busy/ms 67.93, render/thread/ms 50.64, render/busy/ms 48.73, stage/main/update 33.68, stage/render/render 19.63, pipelines/driver_ms 19.08, stage/main/post_update 18.34, render/graph/ms 17.62, stage/render/graph_submit 12.93, encode//sum 12.56 |
| warm-up | 7.50 | 55.0 | main/busy/ms 79.96, render/thread/ms 51.67, render/busy/ms 49.80, stage/main/update 40.91, stage/main/post_update 25.84, stage/render/render 17.92, render/graph/ms 16.12, encode//sum 15.97, stage/render/prepare_assets 14.24, stage/render/graph_submit 11.64, encode/submit 8.02, stage/main/fixed_main_loop 7.58 |
| warm-up | 7.55 | 42.5 | pipelines/compile_ms 200, pipelines/front_ms 192, main/busy/ms 81.86, render/thread/ms 64.81, render/busy/ms 63.33, stage/main/update 38.90, stage/render/prepare_assets 24.97, stage/main/post_update 21.52, stage/render/render 18.41, render/graph/ms 16.72, stage/main/fixed_main_loop 15.47, encode//sum 14.25 |
| warm-up | 7.78 | 40.1 | pipelines/compile_ms 2518, pipelines/driver_ms 2319, pipelines/front_ms 199, main/busy/ms 49.91, render/thread/ms 31.69, render/busy/ms 30.61, stage/main/update 22.03, stage/main/post_update 17.32, stage/render/render 10.17, stage/render/prepare_assets 9.27, encode//sum 9.15, render/graph/ms 9.01 |
| measure | 4.22 | 40.5 | render/thread/ms 39.85, render/busy/ms 38.83, main/busy/ms 33.71, stage/main/post_update 23.50, encode//sum 17.38, stage/render/render 17.27, render/graph/ms 16.19, stage/render/graph_submit 11.01, stage/render/specialize 6.25, encode/submit 6.15, encode/finish_wall 4.93, encode/pass:shadow_directional_light/sum 3.85 |
| measure | 21.02 | 53.1 | main/busy/ms 32.10, stage/main/post_update 18.73, render/thread/ms 11.80, render/busy/ms 11.29, stage/render/render 7.39, render/graph/ms 6.86, encode//sum 6.55, stage/main/update 5.47, stage/render/graph_submit 4.94, stage/main/fixed_main_loop 3.83, encode/submit 3.08, stage/main/pre_update 2.17 |
| measure | 21.43 | 47.0 | main/busy/ms 30.37, stage/main/post_update 18.01, render/thread/ms 15.08, render/busy/ms 14.53, stage/render/render 9.84, render/graph/ms 9.19, encode//sum 8.06, stage/render/graph_submit 7.41, encode/submit 4.81, stage/main/fixed_main_loop 4.47, stage/main/update 4.03, encode/finish_wall 2.65 |

## Run

- `target/profiling/bench-ab.exe` view "Seyda Neen" --bench benchmarks/exterior_run.json --bench-ground --set texture.stream.enabled=true --resolution 2560x1440 --bench-out target/perf\texstream_ab\run@2560x1440_arm=stream-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 3%
- during the run: other processes 8% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (874 pmon samples)
- focus: clean
- nvidia-smi over the window (152 samples): GPU load **96%** (min 73%) · 2625 MHz (min 2625) · memory 8101 MHz · 86.9 W · 73 °C (max 76) · VRAM 7110 MiB · throttled 100% of samples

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
- `texture.stream.enabled=on (command line: --set)`
- `water.quality=high (preset: sg.water high`
- `industry: water.md "Performance budgets")`
