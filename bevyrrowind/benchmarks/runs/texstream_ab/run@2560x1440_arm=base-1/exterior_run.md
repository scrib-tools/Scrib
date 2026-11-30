# `exterior_run`

- bench_ground: true · build: release · camera: [-85.6, 64.5, 1173.4] -> [-175.6, 2.4, 1053.4] · cell: Bevyrrowind - Seyda Neen (2 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 2575 frames over 39.8 s · **median 15.30 ms (65 fps)** · mean 15.44 · p95 18.16 · p99 22.50 (1% low 44 fps) · worst 44.13 ms · 24 spikes over 1.5× median · 37.7 stutters/min (work 21.1/min)
- warm-up: 271 frames over 9.4 s, worst 2930.6 ms
- hitches (> 38.2 ms): **1** measured, 23 in warm-up
- timed GPU passes: 13.12 ms of a 15.44 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 15.30 ms, limit 11 ms
- **FAIL** frame_ms: 25 stutters (> 1.5x moving median of 60) in 0.66 min = 37.72/min, limit 1/min
- **FAIL** worst frame 44.13 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 3.063 | 3.131 | 4.236 | 0.98 | 0.094 |
| dlss_super_resolution | 2.056 | 2.102 | 2.142 | 0.98 | 0.197 |
| early prepass | 1.208 | 1.235 | 1.602 | 0.98 | 0.116 |
| sun_visibility | 1.189 | 1.216 | 1.346 | 0.98 | 0.007 |
| water_shafts | 0.875 | 0.895 | 0.898 | 0.98 | 0.003 |
| water_caustics | 0.699 | 0.714 | 0.793 | 0.98 | 0.016 |
| water_velocity | 0.375 | 0.383 | 0.487 | 0.98 | 0.002 |
| atmosphere_luts | 0.358 | 0.366 | 0.446 | 0.98 | 0.004 |
| ssao | 0.318 | 0.326 | 0.331 | 0.98 | 0.008 |
| bloom | 0.317 | 0.324 | 0.343 | 0.98 | 0.068 |
| atmos_froxel_inject | 0.303 | 0.309 | 0.310 | 0.98 | 0.001 |
| clouds_trace | 0.289 | 0.295 | 0.357 | 0.98 | 0.001 |
| water_sspr | 0.203 | 0.208 | 0.208 | 0.98 | 0.003 |
| clouds_composite | 0.192 | 0.196 | 0.200 | 0.98 | 0.002 |
| gpu_instance_materialization | 0.151 | 0.154 | 0.182 | 0.98 | 0.007 |
| uniform_allocation | 0.137 | 0.140 | 0.188 | 0.98 | 0.027 |
| water_fft | 0.135 | 0.138 | 0.141 | 0.98 | 0.003 |
| upscaling | 0.124 | 0.127 | 0.137 | 0.98 | 0.004 |
| main_transmissive_pass_3d | 0.111 | 0.113 | 0.189 | 0.98 | 0.009 |
| render_sky | 0.104 | 0.106 | 0.113 | 0.98 | 0.002 |
| bin_unpacking | 0.097 | 0.099 | 0.133 | 0.98 | 0.019 |
| tonemapping | 0.087 | 0.089 | 0.096 | 0.98 | 0.004 |
| early_mesh_preprocessing | 0.081 | 0.083 | 0.116 | 0.98 | 0.005 |
| clouds_resolve | 0.081 | 0.083 | 0.084 | 0.98 | 0.001 |
| clustering | 0.068 | 0.070 | 0.080 | 0.98 | 0.022 |
| surface_trail | 0.067 | 0.068 | 0.079 | 0.98 | 0.002 |
| lightprobe_irradiance_map | 0.051 | 0.411 | 0.413 | 0.12 | 0.001 |
| water_snapshot | 0.049 | 0.050 | 0.060 | 0.98 | 0.002 |
| surface_exposure | 0.038 | 0.039 | 0.038 | 0.98 | 0.001 |
| range_unpacking | 0.035 | 0.036 | 0.045 | 0.98 | 0.004 |
| clouds_shadow | 0.031 | 0.032 | 0.034 | 0.98 | 0.004 |
| night_sky | 0.030 | 0.031 | 0.052 | 0.98 | 0.002 |
| surface_exposure_far | 0.029 | 0.030 | 0.032 | 0.98 | 0.002 |
| atmos_froxel_integrate | 0.029 | 0.029 | 0.031 | 0.98 | 0.001 |
| per_view_shadow_pass | 0.028 | 0.029 | 0.054 | 0.98 | 0.008 |
| lightprobe_radiance_map | 0.027 | 0.220 | 0.228 | 0.12 | 0.005 |
| main_transparent_pass_3d | 0.025 | 0.025 | 0.035 | 0.98 | 0.276 |
| water_mips | 0.021 | 0.022 | 0.023 | 0.98 | 0.002 |
| clouds_fog_light | 0.011 | 0.012 | 0.012 | 0.98 | 0.002 |
| atmosphere_environment | 0.010 | 0.011 | 0.014 | 0.98 | 0.003 |
| sparse buffer updates | 0.006 | 0.007 | 0.007 | 0.97 | 0.003 |
| water_underwater | 0.002 | 0.135 | 0.139 | 0.02 | 0.002 |
| lightprobe_downsampling_first_pass | 0.002 | 0.014 | 0.013 | 0.12 | 0.001 |
| lightprobe_copy | 0.002 | 0.013 | 0.014 | 0.12 | 0.004 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.12 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.98 | 0.004 |
| water_waterline | 0.001 | 0.037 | 0.038 | 0.02 | 0.002 |
| blas_build | 0.000 | 0.002 | 0.003 | 0.04 | 0.006 |
| weather_map | 0.000 | 0.013 | 0.013 | 0.00 | 0.003 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 13.810 | 16.489 | 38.57 | 35560.5 |
| main/busy/ms | 12.063 | 14.649 | 27.69 | 31062.0 |
| render/busy/ms | 10.463 | 12.953 | 37.86 | 26941.9 |
| encode//sum | 6.785 | 8.724 | 45.37 | 17471.6 |
| stage/main/post_update | 6.687 | 8.216 | 15.80 | 17218.7 |
| stage/render/render | 6.653 | 8.093 | 21.51 | 17131.2 |
| render/graph/ms | 6.080 | 7.486 | 20.90 | 15655.9 |
| stage/render/graph_submit | 4.593 | 5.862 | 19.47 | 11827.2 |
| stage/render/prepare_views | 2.991 | 5.836 | 7.30 | 7701.7 |
| render/acquire/ms | 2.935 | 5.772 | 7.23 | 7558.5 |
| encode/submit | 2.781 | 3.653 | 11.18 | 7160.8 |
| stage/main/update | 2.019 | 3.248 | 12.19 | 5199.8 |
| encode/finish_wall | 1.857 | 2.675 | 15.26 | 4782.7 |
| stage/main/fixed_main_loop | 1.607 | 2.319 | 6.25 | 4138.5 |
| stage/render/camera_driver | 1.397 | 1.714 | 3.29 | 3597.6 |
| encode/pass:shadow_directional_light/sum | 1.251 | 2.104 | 14.15 | 3220.2 |
| encode/pass:early prepass/sum | 1.055 | 1.499 | 12.82 | 2715.6 |
| encode/pass:main_opaque_pass_3d/sum | 1.015 | 1.491 | 2.27 | 2612.9 |
| stage/main/pre_update | 0.881 | 1.091 | 2.94 | 2269.3 |
| pipelines/compile_ms | 0.740 | 0.000 | 151.23 | 1904.6 |
| pipelines/front_ms | 0.717 | 0.000 | 146.90 | 1846.2 |
| stage/render/prepare_resources | 0.700 | 0.917 | 1.74 | 1801.7 |
| stage/render/prepare_write_phase_buffers | 0.680 | 1.000 | 1.81 | 1751.9 |
| stage/render/prepare_assets | 0.625 | 0.864 | 21.20 | 1608.2 |
| encode/pass:main_transparent_pass_3d/sum | 0.557 | 0.799 | 1.19 | 1434.0 |
| bigspace/total/ms | 0.521 | 1.287 | 3.15 | 1341.5 |
| stage/render/prepare_bind_groups | 0.495 | 0.761 | 2.12 | 1274.6 |
| render/present/ms | 0.412 | 0.511 | 2.78 | 1060.0 |
| stage/render/prepare_meshes | 0.396 | 0.531 | 5.68 | 1018.5 |
| stage/main/first | 0.388 | 0.484 | 2.36 | 998.2 |
| stage/render/prepare_flush | 0.321 | 0.466 | 2.63 | 825.9 |
| controller/feed/ms | 0.289 | 0.402 | 0.79 | 744.4 |
| stage/main/last | 0.272 | 0.359 | 1.89 | 699.8 |
| stage/render/create_views | 0.232 | 0.306 | 0.96 | 597.9 |
| stage/render/extract_commands | 0.223 | 0.272 | 0.67 | 573.7 |
| stream/drive/ms | 0.212 | 0.403 | 2.11 | 546.1 |
| stage/render/queue | 0.194 | 0.244 | 7.31 | 499.4 |
| bigspace/low_precision/ms | 0.179 | 0.380 | 2.26 | 461.7 |
| stage/render/specialize | 0.174 | 0.228 | 9.68 | 447.5 |
| encode/pass:main_transmissive_pass_3d/sum | 0.148 | 0.236 | 0.43 | 381.4 |
| anim/evaluate/ms | 0.147 | 0.363 | 2.50 | 379.0 |
| stage/render/prepare_batch_phases | 0.144 | 0.317 | 0.86 | 370.6 |
| bigspace/high_precision/ms | 0.143 | 0.357 | 2.75 | 367.2 |
| anim/evaluate_cpu/ms | 0.141 | 0.204 | 0.59 | 364.3 |
| stream/tick/ms | 0.141 | 0.213 | 0.57 | 362.2 |
| terrain/update/ms | 0.105 | 0.386 | 2.27 | 270.8 |
| controller/move/ms | 0.078 | 0.120 | 0.38 | 201.4 |
| controller/write/ms | 0.069 | 0.091 | 0.41 | 176.7 |
| encode/resolve_diagnostics/sum | 0.068 | 0.098 | 0.35 | 174.0 |
| physics/step/ms | 0.065 | 0.107 | 0.52 | 167.4 |
| terrain/select/ms | 0.057 | 0.334 | 0.48 | 147.6 |
| stage/render/prepare_collect_phase_buffers | 0.056 | 0.094 | 0.31 | 143.6 |
| stage/render/phase_sort | 0.042 | 0.065 | 0.17 | 109.2 |
| physics/insert/ms | 0.036 | 0.376 | 0.86 | 93.4 |
| weather/map/ms | 0.027 | 0.036 | 0.38 | 70.5 |
| scene/load/wanted/ms | 0.027 | 0.000 | 2.50 | 68.4 |
| stage/render/cleanup | 0.026 | 0.038 | 0.40 | 67.5 |
| encode/camera_driver_span_begin/sum | 0.025 | 0.040 | 0.28 | 65.3 |
| encode/camera_driver_span_end/sum | 0.024 | 0.040 | 0.23 | 61.4 |
| pipelines/driver_ms | 0.023 | 0.000 | 5.38 | 58.4 |
| far/select/ms | 0.021 | 0.135 | 0.56 | 53.0 |
| character/finish/ms | 0.013 | 0.002 | 3.57 | 33.3 |
| weather/eval/ms | 0.011 | 0.015 | 0.11 | 28.5 |
| stream/upload/ms | 0.010 | 0.000 | 1.19 | 25.4 |
| script/update/ms | 0.009 | 0.013 | 0.16 | 23.7 |
| anim/apply/ms | 0.009 | 0.019 | 0.33 | 23.3 |
| stream/poll_models/ms | 0.009 | 0.007 | 1.22 | 22.4 |
| stream/spawn/ms | 0.008 | 0.000 | 1.32 | 21.9 |
| controller/avoid/ms | 0.008 | 0.012 | 0.08 | 20.0 |
| script/input/ms | 0.006 | 0.007 | 0.06 | 14.8 |
| script/ui/ms | 0.005 | 0.009 | 0.03 | 13.9 |
| stream/despawn/ms | 0.005 | 0.000 | 1.27 | 12.6 |
| stream/deactivate/ms | 0.004 | 0.000 | 0.68 | 9.4 |
| stream/activate/ms | 0.004 | 0.000 | 0.63 | 9.1 |
| stream/assets_ready/ms | 0.003 | 0.006 | 0.34 | 7.1 |
| scene/load/plan/ms | 0.002 | 0.000 | 0.37 | 6.2 |
| scene/load/chains/ms | 0.002 | 0.000 | 1.42 | 5.6 |
| stream/poll_fetches/ms | 0.002 | 0.005 | 0.08 | 4.0 |
| stream/promote/ms | 0.001 | 0.002 | 0.02 | 3.4 |
| weather/fx/ms | 0.001 | 0.002 | 0.02 | 2.5 |
| stage/render/prepare | 0.001 | 0.004 | 0.13 | 2.2 |
| shapes/activate/ms | 0.001 | 0.001 | 0.02 | 1.9 |
| weather/apply/ms | 0.000 | 0.001 | 0.00 | 1.0 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.02 | 0.4 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.04 | 0.3 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 1 | 1 |
| anim/a1/count | count | 0 | 7 | 0 |
| anim/a2/count | count | 1 | 5 | 1 |
| anim/a3/count | count | 441 | 490 | 489 |
| anim/characters/count | count | 441 | 492 | 491 |
| anim/evaluated/count | count | 15 | 25 | 14 |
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
| crowd/joints_extracted/count | count | 405 | 4961 | 372 |
| crowd/joints_uploaded/count | count | 5107 | 5409 | 5055 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 40.6 k | 52.3 k | 51.3 k |
| encode//max | ms | 0.75 | 13.40 | 0.57 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.28 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.23 | 0.02 |
| encode/finish_critical | ms | 1.33 | 14.15 | 1.30 |
| encode/pass:early prepass/max | ms | 1.03 | 12.82 | 1.02 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.99 | 2.27 | 0.98 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.14 | 0.43 | 0.15 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.55 | 1.12 | 0.43 |
| encode/pass:shadow_directional_light/max | ms | 1.16 | 14.15 | 1.30 |
| encode/resolve_diagnostics/max | ms | 0.07 | 0.35 | 0.04 |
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
| frame/work/ms | ms | 14.18 | 37.86 | 13.89 |
| gpu/timed/ms | ms | 14.08 | 18.21 | 13.89 |
| groundcover/batches/count | count | 6 | 10 | 4 |
| groundcover/jobs/pending | count | 0 | 3 | 0 |
| groundcover/scatter/us | us | 1183 | 1638 | 1190 |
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
| phases/alpha_mask3d/bins | count | 360 | 382 | 318 |
| phases/alpha_mask3d/instance_batches | count | 4 | 6 | 2 |
| phases/alpha_mask3d/instance_draws | count | 611 | 674 | 674 |
| phases/alpha_mask3d/instance_slots | count | 13.6 k | 14.2 k | 8192 |
| phases/alpha_mask3d/items | count | 689 | 725 | 634 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 7 | 7 | 6 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 11 | 13 | 9 |
| phases/alpha_mask3d_prepass/bins | count | 360 | 382 | 318 |
| phases/alpha_mask3d_prepass/instance_batches | count | 4 | 6 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 611 | 674 | 674 |
| phases/alpha_mask3d_prepass/instance_slots | count | 13.6 k | 14.2 k | 8192 |
| phases/alpha_mask3d_prepass/items | count | 689 | 725 | 634 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 7 | 7 | 6 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 28 | 29 | 28 |
| phases/opaque3d/bins | count | 1378 | 1463 | 1203 |
| phases/opaque3d/instance_batches | count | 6 | 8 | 6 |
| phases/opaque3d/instance_draws | count | 5737 | 6353 | 6353 |
| phases/opaque3d/instance_slots | count | 127.0 k | 185.1 k | 176.7 k |
| phases/opaque3d/items | count | 3027 | 3235 | 2816 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 21 | 22 | 22 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 24 | 25 | 24 |
| phases/opaque3d_prepass/bins | count | 1378 | 1463 | 1203 |
| phases/opaque3d_prepass/instance_batches | count | 6 | 8 | 6 |
| phases/opaque3d_prepass/instance_draws | count | 5737 | 6353 | 6353 |
| phases/opaque3d_prepass/instance_slots | count | 127.0 k | 185.1 k | 176.7 k |
| phases/opaque3d_prepass/items | count | 3027 | 3235 | 2816 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 17 | 18 | 18 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 11 | 60 | 15 |
| phases/shadow/bins | count | 1496 | 2259 | 1439 |
| phases/shadow/instance_batches | count | 6 | 18 | 4 |
| phases/shadow/instance_draws | count | 6599 | 21.1 k | 7023 |
| phases/shadow/instance_slots | count | 49.8 k | 149.5 k | 49.2 k |
| phases/shadow/items | count | 4918 | 10.9 k | 4835 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 35 | 49 | 40 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2470 | 3386 | 3333 |
| physics/items | count | 20 | 368 | 305 |
| physics/pending | count | 0 | 209 | 0 |
| physics/terrain/chunks | count | 68 | 80 | 80 |
| pipelines/total | count | 368 | 371 | 371 |
| pipelines/waiting | count | 0 | 1 | 0 |
| precache/draw_waiting | count | 0 | 1 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 1 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 14 | 0 |
| preprocess/bind_groups | count | 16 | 223 | 16 |
| preprocess/bind_groups_created | count | 11 | 214 | 11 |
| preprocess/bind_groups_materialize | count | 0 | 14 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 7 | 5 |
| preprocess/bind_groups_reused | count | 128 | 144 | 141 |
| process/cpu_usage | % | 32.08 | 51.44 | 27.23 |
| process/mem_usage | GiB | 3.53 | 3.64 | 3.62 |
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
| skin/blocks_changed/count | count | 10 | 221 | 11 |
| skin/blocks_skipped/count | count | 208 | 222 | 201 |
| skin/blocks_walked/count | count | 10 | 221 | 11 |
| skin/joint_bytes_written/bytes | bytes | 29.2 k | 342.1 k | 24.8 k |
| skin/joints_written/count | count | 456 | 5345 | 388 |
| skin/upload_writes/count | count | 6 | 24 | 5 |
| started_load_count |  | 5547 | 6296 | 6296 |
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
| stream/fetch/queue | count | 0 | 2 | 0 |
| stream/latency/s | s | 0.07 | 0.11 | 0.05 |
| stream/model_queue | count | 0 | 71 | 1 |
| stream/models | count | 183 | 393 | 384 |
| stream/oldest_request/s | s | 0 | 0.25 | 0.07 |
| stream/page_cache/bytes | bytes | 16.28 M | 16.52 M | 16.52 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 3 | 1 |
| stream/resident_cells | count | 792 | 797 | 797 |
| stream/spawn/queue | count | 0 | 1 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 41.04 | 72.18 | 53.06 |
| system/mem_usage | % | 77.36 | 78.01 | 77.92 |
| terrain/patches | count | 499 | 520 | 493 |
| textures/gpu_mib | MiB | 2702 | 3023 | 3023 |
| textures/images | count | 2321 | 2747 | 2747 |
| views/all/batch_sets | count | 85 | 131 | 85 |
| views/all/bins | count | 5007 | 5792 | 4481 |
| views/all/count | count | 5 | 9 | 5 |
| views/all/instance_batches | count | 26 | 46 | 20 |
| views/all/instance_draws | count | 19.8 k | 35.1 k | 21.1 k |
| views/all/instance_slots | count | 319.5 k | 544.8 k | 418.9 k |
| views/all/items | count | 12.3 k | 18.5 k | 11.7 k |
| views/all/pipelines | count | 85 | 101 | 92 |
| views/all/pipelines_distinct | count | 67 | 68 | 67 |
| views/all/work_items | count | 327.6 k | 558.0 k | 426.5 k |
| views/cascade/batch_sets | count | 11 | 60 | 15 |
| views/cascade/bins | count | 1496 | 2259 | 1439 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 6 | 18 | 4 |
| views/cascade/instance_draws | count | 6599 | 21.1 k | 7023 |
| views/cascade/instance_slots | count | 49.8 k | 149.5 k | 49.2 k |
| views/cascade/items | count | 4918 | 10.9 k | 4835 |
| views/cascade/pipelines | count | 35 | 49 | 40 |
| views/cascade/work_items | count | 49.9 k | 159.7 k | 49.4 k |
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
| views/main/batch_sets | count | 71 | 80 | 70 |
| views/main/bins | count | 3466 | 3648 | 3042 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 20 | 28 | 16 |
| views/main/instance_draws | count | 12.7 k | 14.1 k | 14.1 k |
| views/main/instance_slots | count | 270.3 k | 397.3 k | 369.8 k |
| views/main/items | count | 7424 | 7848 | 6900 |
| views/main/pipelines | count | 52 | 52 | 52 |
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
| anim/bones_written/count | count | 27.02 | 308 | 69.6 k |
| anim/events/count | count | 0.07 | 2 | 168 |
| assets/Image/added | count | 0.27 | 105 | 694 |
| assets/Image/modified | count | 0.00 | 1 | 12 |
| assets/Image/removed | count | 0.00 | 4 | 8 |
| assets/Mesh/added | count | 1.59 | 301 | 4096 |
| assets/Mesh/removed | count | 0.89 | 714 | 2296 |
| assets/StandardMaterial/added | count | 0.19 | 36 | 484 |
| assets/StandardMaterial/modified | count | 0.76 | 6 | 1968 |
| assets/StandardMaterial/removed | count | 0.05 | 26 | 128 |
| assets/WorldAsset/added | count | 0.01 | 7 | 36 |
| assets/WorldAsset/removed | count | 0.01 | 6 | 30 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.05 | 11 | 138 |
| character/finish/uploads | count | 0.02 | 6 | 39 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | 5.77 | 1073 | 14.9 k |
| encode//count | count | 32.25 | 66 | 83.1 k |
| encode/bind_walk/init_textures | count | 8924 | 18.1 k | 22.98 M |
| encode/bind_walk/init_textures_skipped | count | 61.8 k | 149.9 k | 159.22 M |
| encode/bind_walk/inits | count | 746 | 1473 | 1.92 M |
| encode/bind_walk/inits_skipped | count | 207 | 410 | 534.1 k |
| encode/bind_walk/merge_textures | count | 8838 | 17.9 k | 22.76 M |
| encode/bind_walk/merge_textures_skipped | count | 18.1 k | 40.5 k | 46.71 M |
| encode/bind_walk/merges | count | 132 | 261 | 339.4 k |
| encode/bind_walk/merges_skipped | count | 194 | 381 | 498.9 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 2575 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 2575 |
| encode/pass:early prepass/count | count | 1 | 2 | 2575 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 2575 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 2575 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 2575 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 2575 |
| encode/queue/command_buffers | count | 42.30 | 86 | 108.9 k |
| encode/queue/submits | count | 2.05 | 7 | 5270 |
| encode/queue/write_buffer/bytes | bytes | 2.47 M | 7.66 M | 6.36 G |
| encode/queue/write_buffer/calls | count | 269 | 560 | 693.3 k |
| encode/queue/write_buffer_with/bytes | bytes | 42.5 k | 1.11 M | 109.34 M |
| encode/queue/write_buffer_with/calls | count | 13.74 | 912 | 35.4 k |
| encode/queue/write_texture/bytes | bytes | 27.5 k | 8.59 M | 70.93 M |
| encode/queue/write_texture/calls | count | 1.27 | 73 | 3258 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 2575 |
| physics/inserts | count | 0.93 | 100 | 2385 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.52 | 166 | 1332 |
| physics/steps | count | 0.93 | 3 | 2387 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0.01 | 1 | 22 |
| pipelines/created | count | 0.01 | 1 | 24 |
| precache/hit | count | 0.00 | 2 | 5 |
| precache/missed | count | 0.00 | 1 | 3 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| scene/shift/rewrite_bytes | count | 972 | 1.36 M | 2.50 M |
| scene/shift/rewrites | count | 0.09 | 124 | 231 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.08 | 16 | 214 |
| stream/deactivate/items | count | 0.06 | 15 | 147 |
| stream/despawn/items | count | 0.04 | 10 | 91 |
| stream/fetch/items | count | 0.03 | 2 | 77 |
| stream/shift_guard/frames | count | 0.00 | 1 | 4 |
| stream/spawn/items | count | 0.14 | 17 | 357 |
| stream/upload/bytes | bytes | 15.2 k | 2.07 M | 39.18 M |
| stream/upload/items | count | 0.02 | 2 | 50 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 0.99 | 1 | 2548 |
| surface/deform_casters | count | 16.07 | 22 | 41.4 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 23 |
| surface/shelter_redraws | count | 0.02 | 1 | 53 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 3548 | 1.02 M | 9.14 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0.00 | 1 | 2 |

## Hitches (> 38.2 ms; slowest 24, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.93 | 2930.6 | main/busy/ms 2878, stage/main/post_update 2711, stage/main/update 110, surface/advance_cpu_ms 69.92, stage/main/pre_update 51.18, stage/main/first 1.54, stage/main/last 1.10, surface/cell_upload_ms 0.71, stage/main/fixed_main_loop 0.42, stream/drive/ms 0.35, weather/map/ms 0.15, bigspace/total/ms 0.12 |
| warm-up | 3.70 | 770.4 | main/busy/ms 2940, stage/main/post_update 2743, render/thread/ms 699, render/busy/ms 591, stage/render/prepare_assets 551, stage/main/update 117, stage/render/prepare_views 105, render/acquire/ms 105, surface/advance_cpu_ms 69.92, stage/main/pre_update 53.37, stage/render/create_views 17.29, stage/main/fixed_main_loop 14.77 |
| warm-up | 3.78 | 79.9 | render/thread/ms 776, render/busy/ms 603, stage/render/prepare_assets 552, pipelines/compile_ms 190, main/busy/ms 139, pipelines/front_ms 131, stage/render/prepare_views 105, render/acquire/ms 105, stage/render/render 79.95, render/present/ms 68.56, pipelines/driver_ms 59.21, stage/main/last 53.99 |
| warm-up | 3.83 | 45.0 | pipelines/compile_ms 261, pipelines/front_ms 186, render/thread/ms 121, main/busy/ms 100, stage/render/render 75.78, pipelines/driver_ms 75.42, render/present/ms 68.36, render/busy/ms 51.72, stage/main/last 47.60, terrain/update/ms 30.07, stage/render/prepare_assets 30.05, stage/main/post_update 24.95 |
| warm-up | 3.90 | 76.6 | pipelines/wait_ms 1202, pipelines/compile_ms 815, pipelines/front_ms 733, render/thread/ms 118, render/busy/ms 114, main/busy/ms 86.84, pipelines/driver_ms 81.19, stage/main/post_update 49.79, stage/render/prepare_assets 38.66, stage/render/prepare_bind_groups 29.52, stage/render/render 23.57, render/graph/ms 19.98 |
| warm-up | 3.99 | 86.1 | pipelines/wait_ms 5586, pipelines/compile_ms 1439, pipelines/front_ms 1331, main/busy/ms 170, render/thread/ms 155, render/busy/ms 152, pipelines/driver_ms 108, stage/main/post_update 69.76, stage/main/update 61.01, stage/render/prepare_resources 55.64, stage/render/prepare_bind_groups 42.58, stage/render/prepare_assets 24.65 |
| warm-up | 4.09 | 104.9 | pipelines/wait_ms 9266, pipelines/compile_ms 2231, pipelines/front_ms 2079, render/thread/ms 153, pipelines/driver_ms 151, render/busy/ms 150, main/busy/ms 147, stage/render/prepare_assets 75.60, stage/main/update 63.85, stage/render/prepare_resources 42.75, stage/main/post_update 39.10, stage/main/pre_update 24.81 |
| warm-up | 4.17 | 38.4 | pipelines/compile_ms 931, pipelines/front_ms 889, pipelines/wait_ms 328, render/thread/ms 63.99, render/busy/ms 62.33, main/busy/ms 60.02, pipelines/driver_ms 41.25, stage/render/prepare_assets 36.23, stage/main/pre_update 20.96, stage/main/post_update 16.75, stage/main/update 12.34, encode//sum 10.96 |
| warm-up | 4.22 | 52.1 | pipelines/compile_ms 546, pipelines/front_ms 527, pipelines/wait_ms 209, render/thread/ms 80.21, render/busy/ms 78.49, main/busy/ms 54.72, stage/main/pre_update 24.08, encode//sum 23.49, stage/render/prepare_resources 20.43, pipelines/driver_ms 19.62, stage/render/prepare_assets 17.39, stage/main/post_update 15.21 |
| warm-up | 4.31 | 48.5 | pipelines/compile_ms 762, pipelines/front_ms 733, pipelines/wait_ms 242, render/thread/ms 83.20, render/busy/ms 80.76, main/busy/ms 65.06, pipelines/driver_ms 29.08, stage/main/post_update 28.72, stage/main/update 26.89, stage/render/prepare_assets 15.35, stage/render/prepare_flush 15.34, stage/render/render 14.11 |
| warm-up | 4.35 | 46.1 | pipelines/compile_ms 1215, pipelines/front_ms 1146, pipelines/wait_ms 228, render/thread/ms 88.19, render/busy/ms 85.59, main/busy/ms 70.35, pipelines/driver_ms 69.24, stage/main/post_update 34.92, stage/render/prepare_assets 33.76, stage/main/update 21.70, stage/render/prepare_flush 14.01, stage/render/render 13.95 |
| warm-up | 4.41 | 59.1 | pipelines/compile_ms 1048, pipelines/front_ms 986, pipelines/wait_ms 229, render/thread/ms 91.30, render/busy/ms 89.08, pipelines/driver_ms 62.61, main/busy/ms 58.61, stage/render/prepare_assets 50.59, stage/main/post_update 22.55, stage/main/update 16.31, stage/render/render 14.18, render/graph/ms 11.86 |
| warm-up | 4.54 | 53.0 | pipelines/compile_ms 1494, pipelines/front_ms 1443, pipelines/wait_ms 204, pipelines/driver_ms 50.62, render/thread/ms 48.01, main/busy/ms 32.13, render/busy/ms 27.79, encode//sum 26.09, stage/render/render 19.67, stage/render/prepare_views 18.21, render/acquire/ms 18.07, render/graph/ms 17.11 |
| warm-up | 4.78 | 71.2 | pipelines/compile_ms 475, pipelines/front_ms 458, render/thread/ms 89.77, render/busy/ms 87.76, main/busy/ms 56.40, stage/render/prepare_assets 48.79, stage/main/update 29.05, stage/render/render 19.74, render/graph/ms 17.63, pipelines/driver_ms 16.68, stage/main/post_update 14.02, stage/render/graph_submit 13.69 |
| warm-up | 4.82 | 39.0 | pipelines/compile_ms 1286, pipelines/front_ms 1242, render/thread/ms 100, render/busy/ms 97.95, main/busy/ms 85.54, stage/render/prepare_assets 58.25, stage/main/update 51.47, pipelines/driver_ms 43.79, stage/render/render 20.68, render/graph/ms 18.44, stage/render/graph_submit 14.41, stage/main/post_update 12.77 |
| warm-up | 4.97 | 149.2 | pipelines/compile_ms 1331, pipelines/front_ms 1281, render/thread/ms 159, render/busy/ms 157, stage/render/prepare_assets 119, main/busy/ms 87.04, stage/main/update 52.54, pipelines/driver_ms 49.79, stage/render/render 25.78, render/graph/ms 23.76, stage/render/graph_submit 20.12, encode/submit 16.40 |
| warm-up | 5.01 | 38.3 | pipelines/compile_ms 787, pipelines/front_ms 752, render/thread/ms 159, render/busy/ms 157, stage/render/prepare_assets 106, main/busy/ms 70.43, stage/render/render 34.88, pipelines/driver_ms 34.55, render/graph/ms 33.39, stage/render/graph_submit 29.74, pipelines/wait_ms 27.31, stage/main/post_update 23.86 |
| warm-up | 5.10 | 93.8 | pipelines/compile_ms 862, pipelines/front_ms 831, render/thread/ms 121, render/busy/ms 120, main/busy/ms 79.67, stage/render/prepare_assets 38.91, stage/render/prepare_write_phase_buffers 35.77, pipelines/driver_ms 30.76, stage/render/render 25.56, render/graph/ms 24.06, stage/main/post_update 23.33, pipelines/wait_ms 22.60 |
| warm-up | 5.15 | 49.8 | pipelines/compile_ms 1512, pipelines/front_ms 1457, render/thread/ms 124, render/busy/ms 122, main/busy/ms 70.53, pipelines/driver_ms 55.15, stage/render/prepare_assets 48.88, stage/render/prepare_write_phase_buffers 36.17, pipelines/wait_ms 32.37, stage/main/update 21.16, stage/main/fixed_main_loop 17.57, stage/main/pre_update 16.56 |
| warm-up | 5.58 | 47.1 | pipelines/compile_ms 564, pipelines/front_ms 551, main/busy/ms 53.82, stage/main/update 33.58, render/thread/ms 31.57, render/busy/ms 30.55, pipelines/driver_ms 12.94, stage/render/prepare_assets 11.91, encode//sum 9.96, stage/render/render 9.81, stage/main/post_update 9.20, render/graph/ms 8.59 |
| warm-up | 6.08 | 81.6 | pipelines/compile_ms 546, pipelines/front_ms 423, pipelines/driver_ms 123, render/thread/ms 91.35, render/busy/ms 90.19, main/busy/ms 87.44, stage/main/update 71.50, stage/render/prepare_flush 63.90, stage/render/render 11.74, render/graph/ms 10.38, encode//sum 10.27, stage/main/post_update 10.08 |
| warm-up | 6.47 | 56.0 | pipelines/compile_ms 107, pipelines/front_ms 105, render/thread/ms 57.76, main/busy/ms 57.55, render/busy/ms 53.82, stage/main/update 26.73, stage/render/prepare_assets 24.29, stage/main/post_update 22.82, stage/render/render 13.57, render/graph/ms 9.53, encode//sum 9.50, character/finish/ms 8.64 |
| warm-up | 6.57 | 41.6 | main/busy/ms 39.08, render/thread/ms 30.93, render/busy/ms 30.08, stage/main/update 19.54, stage/render/prepare_assets 10.61, stage/main/post_update 10.21, encode//sum 9.12, stage/render/render 8.66, render/graph/ms 7.66, character/finish/ms 5.78, stage/render/graph_submit 4.69, stream/drive/ms 3.82 |
| measure | 28.09 | 44.1 | pipelines/compile_ms 101, pipelines/front_ms 95.13, render/thread/ms 53.21, render/busy/ms 52.04, main/busy/ms 45.88, stage/main/post_update 20.70, stage/render/render 16.74, stage/main/update 16.35, render/graph/ms 15.59, encode//sum 14.42, stage/render/graph_submit 12.42, stage/render/specialize 9.82 |

## Run

- `target/profiling/bench-ab.exe` view "Seyda Neen" --bench benchmarks/exterior_run.json --bench-ground --resolution 2560x1440 --bench-out target/perf\texstream_ab\run@2560x1440_arm=base-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 2%
- during the run: other processes 9% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (874 pmon samples)
- focus: clean
- nvidia-smi over the window (153 samples): GPU load **98%** (min 82%) · 2625 MHz (min 2625) · memory 8101 MHz · 89.2 W · 74 °C (max 77) · VRAM 7644 MiB · throttled 100% of samples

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
- `water.quality=high (preset: sg.water high`
- `industry: water.md "Performance budgets")`
