# `exterior_balmora_walk`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4714 frames over 65.7 s · **median 13.86 ms (72 fps)** · mean 13.93 · p95 17.73 · p99 22.10 (1% low 45 fps) · worst 69.67 ms · 67 spikes over 1.5× median · 53.0 stutters/min (work 30.2/min)
- warm-up: 357 frames over 11.0 s, worst 3066.6 ms
- hitches (> 34.7 ms): **2** measured, 35 in warm-up
- timed GPU passes: 10.52 ms of a 13.93 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 13.86 ms, limit 11 ms
- **FAIL** frame_ms: 58 stutters (> 1.5x moving median of 60) in 1.09 min = 53.00/min, limit 1/min
- **FAIL** worst frame 69.67 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.654 | 2.948 | 3.980 | 0.90 | 0.066 |
| dlss_super_resolution | 1.894 | 2.104 | 2.255 | 0.90 | 0.191 |
| sun_visibility | 1.118 | 1.241 | 1.300 | 0.90 | 0.007 |
| water_caustics | 0.613 | 0.681 | 0.776 | 0.90 | 0.016 |
| early prepass | 0.548 | 0.608 | 0.842 | 0.90 | 0.091 |
| water_velocity | 0.367 | 0.408 | 0.453 | 0.90 | 0.002 |
| atmosphere_luts | 0.303 | 0.337 | 0.352 | 0.90 | 0.004 |
| ssao | 0.288 | 0.320 | 0.324 | 0.90 | 0.008 |
| bloom | 0.288 | 0.319 | 0.327 | 0.90 | 0.069 |
| atmos_froxel_inject | 0.277 | 0.307 | 0.310 | 0.90 | 0.001 |
| clouds_trace | 0.212 | 0.236 | 0.384 | 0.90 | 0.001 |
| water_sspr | 0.184 | 0.204 | 0.206 | 0.90 | 0.002 |
| clouds_composite | 0.176 | 0.196 | 0.200 | 0.90 | 0.002 |
| point_shadow_atlas | 0.151 | 0.304 | 0.813 | 0.50 | 0.194 |
| water_fft | 0.125 | 0.138 | 0.141 | 0.90 | 0.003 |
| main_transmissive_pass_3d | 0.121 | 0.134 | 0.355 | 0.90 | 0.009 |
| uniform_allocation | 0.119 | 0.132 | 0.187 | 0.90 | 0.025 |
| upscaling | 0.109 | 0.121 | 0.127 | 0.90 | 0.004 |
| render_sky | 0.095 | 0.106 | 0.110 | 0.90 | 0.002 |
| bin_unpacking | 0.095 | 0.105 | 0.147 | 0.90 | 0.018 |
| gpu_instance_materialization | 0.085 | 0.095 | 0.098 | 0.90 | 0.004 |
| tonemapping | 0.077 | 0.086 | 0.089 | 0.90 | 0.004 |
| clouds_resolve | 0.074 | 0.082 | 0.083 | 0.90 | 0.001 |
| surface_trail | 0.071 | 0.078 | 0.083 | 0.90 | 0.002 |
| early_mesh_preprocessing | 0.060 | 0.067 | 0.101 | 0.90 | 0.005 |
| clustering | 0.059 | 0.066 | 0.072 | 0.90 | 0.021 |
| lightprobe_irradiance_map | 0.044 | 0.410 | 0.413 | 0.11 | 0.001 |
| water_snapshot | 0.041 | 0.045 | 0.050 | 0.90 | 0.002 |
| surface_exposure | 0.034 | 0.038 | 0.040 | 0.90 | 0.001 |
| surface_exposure_far | 0.029 | 0.036 | 0.042 | 0.80 | 0.002 |
| clouds_shadow | 0.029 | 0.032 | 0.035 | 0.90 | 0.004 |
| atmos_froxel_integrate | 0.026 | 0.028 | 0.030 | 0.90 | 0.001 |
| range_unpacking | 0.024 | 0.027 | 0.037 | 0.90 | 0.003 |
| per_view_shadow_pass | 0.023 | 0.026 | 0.044 | 0.90 | 0.007 |
| lightprobe_radiance_map | 0.023 | 0.220 | 0.229 | 0.11 | 0.004 |
| night_sky | 0.021 | 0.023 | 0.054 | 0.90 | 0.002 |
| water_mips | 0.020 | 0.022 | 0.023 | 0.90 | 0.002 |
| point_shadow_atlas/early_mesh_preprocessing | 0.019 | 0.039 | 0.074 | 0.50 | 0.010 |
| main_transparent_pass_3d | 0.015 | 0.017 | 0.033 | 0.90 | 0.183 |
| clouds_fog_light | 0.011 | 0.012 | 0.012 | 0.90 | 0.002 |
| atmosphere_environment | 0.009 | 0.010 | 0.011 | 0.90 | 0.003 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 0.90 | 0.003 |
| point_shadow_atlas/uniform_allocation | 0.005 | 0.009 | 0.032 | 0.50 | 0.003 |
| point_shadow_atlas/range_unpacking | 0.004 | 0.009 | 0.024 | 0.50 | 0.002 |
| point_shadow_atlas/bin_unpacking | 0.004 | 0.008 | 0.023 | 0.50 | 0.002 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.11 | 0.001 |
| lightprobe_copy | 0.001 | 0.013 | 0.014 | 0.11 | 0.004 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.11 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.90 | 0.003 |
| blas_build | 0.000 | 0.001 | 0.002 | 0.01 | 0.006 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 12.031 | 14.313 | 23.30 | 56716.3 |
| render/thread/ms | 11.544 | 14.492 | 64.49 | 54419.3 |
| render/busy/ms | 9.921 | 12.798 | 26.95 | 46769.8 |
| stage/main/post_update | 6.579 | 7.860 | 11.92 | 31014.0 |
| stage/render/render | 6.066 | 8.074 | 15.48 | 28594.6 |
| render/graph/ms | 5.448 | 7.304 | 14.94 | 25680.9 |
| encode//sum | 4.539 | 6.436 | 42.79 | 21395.8 |
| stage/render/graph_submit | 4.049 | 5.720 | 13.81 | 19086.7 |
| encode/submit | 2.526 | 3.730 | 6.10 | 11906.0 |
| stage/main/update | 2.106 | 3.026 | 9.61 | 9926.3 |
| stage/main/fixed_main_loop | 1.640 | 2.439 | 9.95 | 7732.4 |
| encode/finish_wall | 1.608 | 2.543 | 10.52 | 7582.0 |
| stage/render/camera_driver | 1.319 | 1.644 | 3.25 | 6219.2 |
| stage/render/prepare_views | 1.231 | 3.834 | 53.57 | 5802.0 |
| render/acquire/ms | 1.180 | 3.774 | 53.48 | 5562.5 |
| encode/pass:shadow_directional_light/sum | 1.090 | 1.904 | 9.55 | 5136.9 |
| encode/pass:early prepass/sum | 0.913 | 1.293 | 10.18 | 4305.7 |
| encode/pass:main_opaque_pass_3d/sum | 0.900 | 1.319 | 2.32 | 4244.5 |
| stage/main/pre_update | 0.824 | 1.041 | 2.25 | 3882.7 |
| stage/render/prepare_write_phase_buffers | 0.684 | 1.006 | 2.20 | 3222.6 |
| stage/render/prepare_resources | 0.670 | 0.875 | 1.38 | 3159.1 |
| bigspace/total/ms | 0.605 | 1.368 | 2.95 | 2853.2 |
| stage/render/prepare_assets | 0.547 | 0.738 | 10.47 | 2577.8 |
| stage/render/prepare_bind_groups | 0.510 | 0.825 | 1.64 | 2403.0 |
| stage/render/prepare_meshes | 0.453 | 0.613 | 5.25 | 2134.0 |
| render/present/ms | 0.443 | 0.720 | 2.95 | 2086.9 |
| stage/main/first | 0.420 | 0.552 | 5.70 | 1979.1 |
| controller/feed/ms | 0.359 | 0.502 | 1.06 | 1690.9 |
| stage/render/prepare_flush | 0.356 | 0.560 | 2.70 | 1676.2 |
| encode/pass:main_transparent_pass_3d/sum | 0.328 | 0.563 | 1.14 | 1546.2 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.266 | 1.072 | 2.00 | 1252.9 |
| stage/main/last | 0.264 | 0.335 | 2.53 | 1243.6 |
| stage/render/create_views | 0.260 | 0.367 | 0.85 | 1223.4 |
| stage/render/specialize | 0.231 | 0.355 | 5.91 | 1088.7 |
| stage/render/queue | 0.222 | 0.316 | 3.67 | 1048.6 |
| stage/render/extract_commands | 0.216 | 0.273 | 0.63 | 1017.9 |
| stream/drive/ms | 0.212 | 0.367 | 2.01 | 1001.5 |
| anim/evaluate/ms | 0.212 | 0.579 | 3.50 | 997.5 |
| bigspace/low_precision/ms | 0.204 | 0.401 | 2.02 | 961.7 |
| anim/evaluate_cpu/ms | 0.168 | 0.235 | 0.80 | 792.9 |
| stream/tick/ms | 0.150 | 0.229 | 0.90 | 705.5 |
| bigspace/high_precision/ms | 0.142 | 0.375 | 2.56 | 669.1 |
| pipelines/compile_ms | 0.142 | 0.000 | 126.62 | 668.0 |
| pipelines/front_ms | 0.137 | 0.000 | 123.11 | 645.6 |
| stage/render/prepare_batch_phases | 0.136 | 0.354 | 1.06 | 639.0 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.133 | 1.513 | 3.89 | 629.0 |
| encode/pass:main_transmissive_pass_3d/sum | 0.111 | 0.185 | 0.54 | 524.3 |
| controller/move/ms | 0.086 | 0.144 | 0.61 | 404.6 |
| controller/write/ms | 0.081 | 0.109 | 0.70 | 380.2 |
| terrain/update/ms | 0.074 | 0.307 | 1.75 | 347.5 |
| physics/step/ms | 0.063 | 0.102 | 0.62 | 296.1 |
| stage/render/prepare_collect_phase_buffers | 0.055 | 0.097 | 0.52 | 260.0 |
| encode/resolve_diagnostics/sum | 0.044 | 0.072 | 0.45 | 206.6 |
| stage/render/phase_sort | 0.041 | 0.069 | 0.16 | 191.3 |
| physics/insert/ms | 0.035 | 0.362 | 0.79 | 165.4 |
| terrain/select/ms | 0.030 | 0.264 | 0.67 | 142.7 |
| weather/map/ms | 0.028 | 0.037 | 0.20 | 130.4 |
| stage/render/cleanup | 0.026 | 0.041 | 0.51 | 120.5 |
| far/select/ms | 0.019 | 0.176 | 0.45 | 91.4 |
| encode/camera_driver_span_begin/sum | 0.016 | 0.032 | 0.44 | 75.6 |
| encode/camera_driver_span_end/sum | 0.014 | 0.026 | 0.41 | 67.2 |
| anim/apply/ms | 0.013 | 0.024 | 0.06 | 60.0 |
| weather/eval/ms | 0.011 | 0.015 | 0.13 | 51.1 |
| scene/load/wanted/ms | 0.011 | 0.000 | 2.35 | 49.8 |
| script/update/ms | 0.010 | 0.015 | 0.24 | 48.5 |
| controller/avoid/ms | 0.009 | 0.014 | 0.12 | 40.4 |
| stream/despawn/ms | 0.008 | 0.000 | 1.36 | 39.4 |
| character/finish/ms | 0.008 | 0.002 | 5.14 | 35.5 |
| script/ui/ms | 0.007 | 0.010 | 0.15 | 31.2 |
| stream/spawn/ms | 0.007 | 0.000 | 1.30 | 30.8 |
| script/input/ms | 0.006 | 0.007 | 0.14 | 27.2 |
| stream/poll_models/ms | 0.005 | 0.005 | 0.65 | 25.7 |
| pipelines/driver_ms | 0.005 | 0.000 | 4.29 | 22.4 |
| stream/upload/ms | 0.004 | 0.000 | 1.47 | 19.5 |
| stream/deactivate/ms | 0.004 | 0.000 | 0.91 | 18.2 |
| stream/activate/ms | 0.002 | 0.000 | 0.61 | 10.4 |
| stream/assets_ready/ms | 0.002 | 0.003 | 0.12 | 10.1 |
| stream/promote/ms | 0.001 | 0.002 | 0.28 | 6.9 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.07 | 5.2 |
| weather/fx/ms | 0.001 | 0.002 | 0.03 | 5.0 |
| scene/load/plan/ms | 0.001 | 0.000 | 0.52 | 3.9 |
| shapes/activate/ms | 0.001 | 0.001 | 0.04 | 3.5 |
| stage/render/prepare | 0.001 | 0.003 | 0.07 | 3.3 |
| scene/load/chains/ms | 0.001 | 0.000 | 0.55 | 2.8 |
| weather/apply/ms | 0.000 | 0.001 | 0.00 | 1.7 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.11 | 0.3 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.04 | 0.2 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.10 | 0.1 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| encode/pass:point_shadow_atlas_live_indirect/sum | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 2 | 0 |
| anim/a1/count | count | 1 | 4 | 0 |
| anim/a2/count | count | 1 | 9 | 0 |
| anim/a3/count | count | 560 | 579 | 578 |
| anim/characters/count | count | 561 | 579 | 578 |
| anim/evaluated/count | count | 19 | 31 | 18 |
| controller/movers/count | count | 20 | 22 | 18 |
| crowd/c0/count | count | 26 | 42 | 11 |
| crowd/c0/joints/count | count | 1285 | 2204 | 480 |
| crowd/c0/meshes/count | count | 353 | 634 | 117 |
| crowd/c1/count | count | 146 | 157 | 150 |
| crowd/c1/joints/count | count | 5531 | 6046 | 5716 |
| crowd/c1/meshes/count | count | 1166 | 1322 | 1224 |
| crowd/c2/count | count | 386 | 417 | 417 |
| crowd/c2/joints/count | count | 6362 | 6904 | 6904 |
| crowd/c2/meshes/count | count | 1814 | 1980 | 1980 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 200 | 250 | 238 |
| crowd/joints_extracted/count | count | 674 | 7100 | 512 |
| crowd/joints_uploaded/count | count | 4549 | 6835 | 6528 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 51.6 k | 59.8 k | 49.9 k |
| encode//max | ms | 0.49 | 10.35 | 0.66 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.44 | 0.04 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.41 | 0.02 |
| encode/finish_critical | ms | 1.16 | 10.35 | 1.49 |
| encode/pass:early prepass/max | ms | 0.90 | 10.18 | 1.49 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.89 | 2.32 | 0.77 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.10 | 0.54 | 0.11 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.31 | 1.14 | 0.77 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.33 | 2.00 | 0.16 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 1.90 | 3.89 | 1.55 |
| encode/pass:shadow_directional_light/max | ms | 1.01 | 9.55 | 1.11 |
| encode/resolve_diagnostics/max | ms | 0.04 | 0.45 | 0.07 |
| far/entities | count | 3224 | 3224 | 3224 |
| far/forced | count | 0 | 0 | 0 |
| far/impostors | count | 60.4 k | 60.4 k | 60.4 k |
| far/impostors/no_prepass | count | 0 | 0 | 0 |
| far/lights | count | 7115 | 7115 | 7115 |
| far/nodes/l1 | count | 1100 | 1100 | 1100 |
| far/nodes/l2 | count | 25 | 25 | 25 |
| far/nodes/l3 | count | 4 | 4 | 4 |
| far/resident/bytes | bytes | 204.15 M | 204.15 M | 204.15 M |
| far/triangles | count | 5.05 M | 5.05 M | 5.05 M |
| frame/work/ms | ms | 13.06 | 71.19 | 13.75 |
| gpu/timed/ms | ms | 12.61 | 71.19 | 13.75 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 2 | 0 |
| groundcover/scatter/us | us | 1087 | 1500 | 1059 |
| groundcover/slots/capacity | count | 0 | 0 | 0 |
| groundcover/slots/capacity_bytes | bytes | 0 | 0 | 0 |
| groundcover/slots/live | count | 0 | 0 | 0 |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 7 | 8 | 7 |
| groundcover/tiles/resident | count | 67 | 69 | 65 |
| groundcover/tiles/scattered | count | 67 | 69 | 65 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 0 | 0 |
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 2602 | 2659 | 2659 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 302.8 k | 302.8 k | 302.8 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 12.6 k | 13.7 k | 12.3 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 332.38 M | 332.38 M | 332.38 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d/bins | count | 150 | 387 | 379 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 315 | 587 | 515 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d_prepass/bins | count | 150 | 387 | 379 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 315 | 587 | 515 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 22 | 23 | 22 |
| phases/opaque3d/bins | count | 762 | 970 | 761 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2488 | 3536 | 2454 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 19 | 20 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 20 | 18 |
| phases/opaque3d_prepass/bins | count | 762 | 970 | 761 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2488 | 3536 | 2454 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 16 | 17 | 15 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 60 | 412 | 10 |
| phases/shadow/bins | count | 1636 | 2850 | 1081 |
| phases/shadow/instance_batches | count | 4 | 36 | 4 |
| phases/shadow/instance_draws | count | 6657 | 59.2 k | 6768 |
| phases/shadow/instance_slots | count | 49.2 k | 442.4 k | 49.2 k |
| phases/shadow/items | count | 5459 | 11.9 k | 4387 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 65 | 200 | 32 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2744 | 3244 | 2398 |
| physics/items | count | 224 | 476 | 19 |
| physics/pending | count | 0 | 214 | 0 |
| physics/terrain/chunks | count | 72 | 76 | 64 |
| pipelines/total | count | 362 | 363 | 363 |
| pipelines/waiting | count | 0 | 2 | 0 |
| precache/draw_waiting | count | 0 | 2 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 1 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 1 | 0 |
| preprocess/bind_groups | count | 20 | 285 | 15 |
| preprocess/bind_groups_created | count | 15 | 272 | 10 |
| preprocess/bind_groups_materialize | count | 0 | 4 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 13 | 5 |
| preprocess/bind_groups_reused | count | 132 | 213 | 120 |
| process/cpu_usage | % | 28.37 | 46.15 | 28.65 |
| process/mem_usage | GiB | 3.40 | 3.65 | 3.65 |
| scene/batch/chain/capacity | count | 0 | 0 | 0 |
| scene/batch/chain/count | count | 0 | 0 | 0 |
| scene/batch/chain/high_water | count | 0 | 0 | 0 |
| scene/batch/chain/live | count | 0 | 0 | 0 |
| scene/batch/chain/overflow | count | 0 | 0 | 0 |
| scene/batch/masked/capacity | count | 8192 | 8192 | 8192 |
| scene/batch/masked/count | count | 2 | 2 | 2 |
| scene/batch/masked/high_water | count | 2976 | 3166 | 3166 |
| scene/batch/masked/live | count | 2976 | 3166 | 3166 |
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
| scene/batch/opaque/high_water | count | 18.8 k | 19.9 k | 19.9 k |
| scene/batch/opaque/live | count | 18.8 k | 19.9 k | 19.9 k |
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
| scene/cells/resident | count | 117 | 125 | 125 |
| scene/chains/high_water | count | 1591 | 1621 | 1621 |
| scene/chains/live | count | 1591 | 1621 | 1621 |
| scene/chains/pending | count | 0 | 0 | 0 |
| scene/overflow/instances | count | 0 | 0 | 0 |
| scene/promoted | count | 0 | 0 | 0 |
| scene/slots/batch_bump | count | 21.7 k | 23.0 k | 23.0 k |
| scene/slots/batch_capacity | count | 49.2 k | 49.2 k | 49.2 k |
| scene/slots/batch_capacity_bytes | bytes | 3.15 M | 3.15 M | 3.15 M |
| scene/slots/batch_live | count | 21.7 k | 23.0 k | 23.0 k |
| scene/slots/scene_bump | count | 21.7 k | 23.0 k | 23.0 k |
| scene/slots/scene_live | count | 21.7 k | 23.0 k | 23.0 k |
| scene/slots/waste | count | 0 | 0 | 0 |
| script/ctx/mw.legacy/mib | count | 0.47 | 0.47 | 0.47 |
| shadow_atlas/alloc_failures | count | 0 | 0 | 0 |
| shadow_atlas/captures | count | 0 | 6 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 7 | 17 | 0 |
| shadow_atlas/lamps_1024 | count | 4 | 7 | 0 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 2 | 0 |
| shadow_atlas/lamps_512 | count | 4 | 13 | 0 |
| shadow_atlas/live_occ_pct | % | 26.56 | 98.44 | 0 |
| shadow_atlas/live_tiles | count | 12 | 42 | 0 |
| shadow_atlas/mover_draws | count | 10 | 34 | 0 |
| shadow_atlas/movers | count | 124 | 442 | 0 |
| shadow_atlas/moving_lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/blits | count | 10 | 34 | 0 |
| shadow_atlas/render/clears | count | 0 | 6 | 0 |
| shadow_atlas/render/lamps | count | 7 | 17 | 0 |
| shadow_atlas/render/live_direct | count | 10 | 34 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 0 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 6 | 0 |
| shadow_atlas/render/views | count | 14 | 53 | 0 |
| shadow_atlas/resizes | count | 22 | 29 | 29 |
| shadow_atlas/static_occ_pct | % | 44.53 | 82.03 | 0 |
| shadow_atlas/static_tiles | count | 42 | 108 | 0 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 14 | 53 | 0 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 14 | 133 | 10 |
| skin/blocks_skipped/count | count | 185 | 242 | 228 |
| skin/blocks_walked/count | count | 14 | 27 | 10 |
| skin/joint_bytes_written/bytes | bytes | 47.6 k | 809.2 k | 44.3 k |
| skin/joints_written/count | count | 744 | 12.6 k | 692 |
| skin/upload_writes/count | count | 6 | 25 | 8 |
| started_load_count |  | 6487 | 6612 | 6612 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 237 | 333 | 180 |
| statics/materials_bound | count | 237 | 333 | 180 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 1 | 0 |
| stream/assets/queue | count | 0 | 3 | 0 |
| stream/deactivate/queue | count | 0 | 1 | 0 |
| stream/despawn/queue | count | 0 | 2 | 0 |
| stream/fetch/queue | count | 0 | 4 | 0 |
| stream/latency/s | s | 0.05 | 0.09 | 0.07 |
| stream/model_queue | count | 0 | 46 | 0 |
| stream/models | count | 286 | 380 | 202 |
| stream/oldest_request/s | s | 0 | 0.31 | 0 |
| stream/page_cache/bytes | bytes | 23.68 M | 23.68 M | 23.68 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 4 | 0 |
| stream/resident_cells | count | 1128 | 1135 | 1124 |
| stream/spawn/queue | count | 0 | 1 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 38.91 | 88.27 | 34.94 |
| system/mem_usage | % | 77.45 | 78.78 | 78.11 |
| terrain/patches | count | 511 | 520 | 514 |
| textures/gpu_mib | MiB | 2891 | 3007 | 3007 |
| textures/images | count | 2672 | 2732 | 2732 |
| views/all/batch_sets | count | 118 | 471 | 66 |
| views/all/bins | count | 3582 | 4888 | 3361 |
| views/all/count | count | 19 | 58 | 5 |
| views/all/instance_batches | count | 12 | 44 | 12 |
| views/all/instance_draws | count | 20.0 k | 72.4 k | 20.3 k |
| views/all/instance_slots | count | 147.5 k | 540.7 k | 147.5 k |
| views/all/items | count | 11.1 k | 18.7 k | 10.3 k |
| views/all/pipelines | count | 112 | 245 | 76 |
| views/all/pipelines_distinct | count | 66 | 76 | 59 |
| views/all/work_items | count | 154.2 k | 554.4 k | 154.0 k |
| views/cascade/batch_sets | count | 15 | 66 | 10 |
| views/cascade/bins | count | 1553 | 2566 | 1081 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 4 | 12 | 4 |
| views/cascade/instance_draws | count | 6557 | 20.3 k | 6768 |
| views/cascade/instance_slots | count | 49.2 k | 147.5 k | 49.2 k |
| views/cascade/items | count | 5276 | 11.4 k | 4387 |
| views/cascade/pipelines | count | 41 | 57 | 32 |
| views/cascade/work_items | count | 49.5 k | 158.8 k | 49.3 k |
| views/lamp_face/batch_sets | count | 40 | 397 | 0 |
| views/lamp_face/bins | count | 81 | 551 | 0 |
| views/lamp_face/count | count | 14 | 53 | 0 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 24 | 0 |
| views/lamp_face/instance_draws | count | 0 | 39.5 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 294.9 k | 0 |
| views/lamp_face/items | count | 116 | 697 | 0 |
| views/lamp_face/pipelines | count | 24 | 155 | 0 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 72 | 295.4 k | 0 |
| views/main/batch_sets | count | 57 | 61 | 56 |
| views/main/bins | count | 1990 | 2316 | 2280 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 12.8 k | 13.5 k | 13.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5908 | 7506 | 5938 |
| views/main/pipelines | count | 46 | 49 | 44 |
| views/main/work_items | count | 104.6 k | 106.0 k | 104.7 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 21.3 k | 27.0 k | 19.1 k |
| world/point_lights | count | 286 | 353 | 289 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 48.92 | 257 | 230.6 k |
| anim/events/count | count | 0.12 | 4 | 587 |
| assets/Image/added | count | 0.12 | 43 | 587 |
| assets/Image/modified | count | 0.00 | 1 | 19 |
| assets/Image/removed | count | 0.01 | 6 | 44 |
| assets/Mesh/added | count | 0.61 | 238 | 2876 |
| assets/Mesh/removed | count | 1.03 | 1226 | 4860 |
| assets/StandardMaterial/added | count | 0.10 | 35 | 472 |
| assets/StandardMaterial/modified | count | 1.60 | 11 | 7530 |
| assets/StandardMaterial/removed | count | 0.09 | 38 | 408 |
| assets/WorldAsset/added | count | 0.01 | 4 | 28 |
| assets/WorldAsset/removed | count | 0.02 | 8 | 86 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.03 | 11 | 164 |
| character/finish/uploads | count | 0.01 | 7 | 35 |
| draws/skipped_late | count | 0.00 | 1 | 7 |
| ecs/entities_delta | count | 0.38 | 960 | 1793 |
| encode//count | count | 31.24 | 62 | 147.3 k |
| encode/bind_walk/init_textures | count | 10.5 k | 37.0 k | 49.56 M |
| encode/bind_walk/init_textures_skipped | count | 65.4 k | 115.6 k | 308.47 M |
| encode/bind_walk/inits | count | 577 | 1444 | 2.72 M |
| encode/bind_walk/inits_skipped | count | 179 | 434 | 846.0 k |
| encode/bind_walk/merge_textures | count | 10.4 k | 36.9 k | 49.21 M |
| encode/bind_walk/merge_textures_skipped | count | 15.8 k | 57.7 k | 74.28 M |
| encode/bind_walk/merges | count | 114 | 216 | 537.6 k |
| encode/bind_walk/merges_skipped | count | 159 | 410 | 751.6 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 4714 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 4714 |
| encode/pass:early prepass/count | count | 1 | 2 | 4714 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 4714 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 4714 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 4714 |
| encode/pass:point_shadow_atlas_live_indirect/count | count | 0 | 0 | 0 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.52 | 1 | 2432 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.07 | 1 | 335 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 4714 |
| encode/queue/command_buffers | count | 41.85 | 82 | 197.3 k |
| encode/queue/submits | count | 2.02 | 4 | 9506 |
| encode/queue/write_buffer/bytes | bytes | 2.48 M | 4.91 M | 11.68 G |
| encode/queue/write_buffer/calls | count | 277 | 460 | 1.30 M |
| encode/queue/write_buffer_with/bytes | bytes | 155.1 k | 1.28 M | 731.20 M |
| encode/queue/write_buffer_with/calls | count | 10.81 | 723 | 51.0 k |
| encode/queue/write_texture/bytes | bytes | 20.5 k | 8.39 M | 96.85 M |
| encode/queue/write_texture/calls | count | 1.12 | 43 | 5281 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 4714 |
| physics/inserts | count | 0.49 | 92 | 2292 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.50 | 145 | 2371 |
| physics/steps | count | 0.84 | 3 | 3937 |
| physics/steps_dropped | count | 0.00 | 2 | 2 |
| pipelines/after_reveal | count | 0.00 | 1 | 7 |
| pipelines/created | count | 0.00 | 2 | 10 |
| precache/hit | count | 0.00 | 1 | 3 |
| precache/missed | count | 0.00 | 2 | 6 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.05 | 15 | 219 |
| stream/deactivate/items | count | 0.05 | 21 | 223 |
| stream/despawn/items | count | 0.05 | 5 | 222 |
| stream/fetch/items | count | 0.02 | 3 | 83 |
| stream/spawn/items | count | 0.07 | 25 | 351 |
| stream/upload/bytes | bytes | 7181 | 2.83 M | 33.85 M |
| stream/upload/items | count | 0.01 | 2 | 57 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 1 | 1 | 4714 |
| surface/deform_casters | count | 21.16 | 46 | 99.7 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 27 |
| surface/shelter_redraws | count | 0.01 | 1 | 53 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 1574 | 573.4 k | 7.42 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 34.7 ms; slowest 37, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 3.07 | 3066.6 | main/busy/ms 3013, stage/main/post_update 2853, stage/main/update 107, surface/advance_cpu_ms 70.56, stage/main/pre_update 48.66, stage/main/first 1.56, stage/main/last 1.28, surface/cell_upload_ms 0.83, stream/drive/ms 0.67, stage/main/fixed_main_loop 0.42, weather/map/ms 0.20, stream/tick/ms 0.18 |
| warm-up | 3.85 | 778.7 | main/busy/ms 3070, stage/main/post_update 2883, render/thread/ms 702, render/busy/ms 598, stage/render/prepare_assets 545, stage/main/update 115, stage/render/prepare_views 101, render/acquire/ms 101, surface/advance_cpu_ms 70.56, stage/main/pre_update 51.38, stage/render/create_views 19.76, stage/render/render 16.92 |
| warm-up | 3.94 | 76.7 | pipelines/compile_ms 187, pipelines/front_ms 162, render/thread/ms 68.82, pipelines/wait_ms 61.85, render/busy/ms 60.55, main/busy/ms 59.45, stage/render/prepare_assets 31.60, terrain/update/ms 27.91, pipelines/driver_ms 24.78, stage/main/post_update 22.81, stage/render/render 19.55, stage/main/update 17.67 |
| warm-up | 4.09 | 146.8 | pipelines/wait_ms 3478, pipelines/compile_ms 1455, pipelines/front_ms 1363, render/thread/ms 200, render/busy/ms 193, main/busy/ms 146, pipelines/driver_ms 91.40, stage/render/prepare_flush 81.18, stage/main/fixed_main_loop 69.72, stage/render/prepare_resources 42.12, stage/render/prepare_assets 38.13, stage/main/post_update 33.28 |
| warm-up | 4.15 | 69.7 | pipelines/wait_ms 9318, pipelines/compile_ms 1944, pipelines/front_ms 1833, render/thread/ms 208, render/busy/ms 205, main/busy/ms 165, pipelines/driver_ms 111, stage/render/prepare_flush 82.67, stage/main/fixed_main_loop 72.91, stage/render/prepare_resources 64.48, stage/main/post_update 37.28, stage/main/pre_update 34.83 |
| warm-up | 4.19 | 39.5 | pipelines/wait_ms 6104, pipelines/compile_ms 1481, pipelines/front_ms 1388, main/busy/ms 129, render/thread/ms 97.79, render/busy/ms 95.37, pipelines/driver_ms 93.75, stage/main/update 61.43, stage/render/prepare_assets 37.52, stage/render/prepare_resources 27.80, stage/main/pre_update 22.87, stage/main/post_update 22.68 |
| warm-up | 4.31 | 113.9 | pipelines/compile_ms 1543, pipelines/front_ms 1470, pipelines/wait_ms 243, main/busy/ms 109, render/thread/ms 95.75, render/busy/ms 91.27, pipelines/driver_ms 73.39, stage/main/update 68.56, stage/render/prepare_assets 57.83, stage/render/render 23.73, render/graph/ms 19.41, stage/main/post_update 18.37 |
| warm-up | 4.40 | 38.9 | pipelines/compile_ms 1091, pipelines/front_ms 907, pipelines/driver_ms 184, pipelines/wait_ms 174, render/thread/ms 58.47, render/busy/ms 56.09, main/busy/ms 49.77, stage/main/post_update 23.87, encode//sum 21.02, stage/render/render 16.09, stage/main/update 14.38, render/graph/ms 13.63 |
| warm-up | 4.47 | 43.7 | pipelines/compile_ms 372, pipelines/front_ms 234, pipelines/driver_ms 137, render/thread/ms 62.35, render/busy/ms 60.19, pipelines/wait_ms 53.33, main/busy/ms 41.36, stage/render/prepare_assets 28.20, stage/render/render 16.84, render/graph/ms 14.63, stage/main/pre_update 11.59, stage/main/update 11.40 |
| warm-up | 4.55 | 38.1 | pipelines/compile_ms 895, pipelines/front_ms 859, pipelines/wait_ms 175, render/thread/ms 65.88, render/busy/ms 61.94, main/busy/ms 52.41, pipelines/driver_ms 35.37, stage/render/prepare_assets 27.32, stage/main/post_update 20.21, stage/render/render 18.37, stage/main/update 15.84, render/graph/ms 14.44 |
| warm-up | 4.58 | 36.4 | pipelines/compile_ms 955, pipelines/front_ms 912, pipelines/wait_ms 186, render/thread/ms 68.71, render/busy/ms 64.88, main/busy/ms 48.31, stage/render/prepare_assets 43.12, pipelines/driver_ms 42.71, stage/render/render 16.49, stage/main/update 13.12, stage/main/fixed_main_loop 13.12, render/graph/ms 12.81 |
| warm-up | 4.78 | 91.0 | pipelines/compile_ms 488, pipelines/front_ms 474, render/thread/ms 94.44, render/busy/ms 92.08, main/busy/ms 72.82, stage/render/prepare_assets 34.64, stage/main/post_update 31.10, stage/main/update 24.75, stage/render/render 19.78, render/graph/ms 17.37, pipelines/driver_ms 13.21, stage/render/graph_submit 10.67 |
| warm-up | 4.83 | 54.2 | pipelines/compile_ms 1373, pipelines/front_ms 1329, render/thread/ms 126, render/busy/ms 124, main/busy/ms 70.34, stage/render/prepare_assets 68.67, pipelines/wait_ms 49.48, pipelines/driver_ms 44.28, stage/main/update 26.63, stage/main/fixed_main_loop 22.40, stage/render/render 18.38, render/graph/ms 16.50 |
| warm-up | 4.91 | 80.6 | pipelines/compile_ms 1671, pipelines/front_ms 1605, render/thread/ms 132, render/busy/ms 130, stage/render/prepare_assets 75.16, main/busy/ms 70.17, pipelines/driver_ms 66.01, pipelines/wait_ms 50.10, stage/main/update 30.80, stage/main/fixed_main_loop 17.14, stage/render/render 17.10, render/graph/ms 14.90 |
| warm-up | 4.97 | 57.0 | pipelines/compile_ms 994, pipelines/front_ms 950, render/thread/ms 134, render/busy/ms 131, main/busy/ms 102, stage/render/prepare_assets 70.47, stage/main/update 61.04, pipelines/driver_ms 44.00, stage/render/render 16.62, stage/render/prepare_resources 16.46, stage/main/post_update 14.60, render/graph/ms 14.36 |
| warm-up | 5.04 | 67.2 | pipelines/compile_ms 289, pipelines/front_ms 276, render/thread/ms 110, render/busy/ms 107, main/busy/ms 107, stage/render/prepare_assets 58.25, stage/main/update 56.38, stage/main/post_update 23.71, stage/render/render 18.33, render/graph/ms 16.03, stage/main/fixed_main_loop 15.90, pipelines/driver_ms 12.71 |
| warm-up | 5.15 | 115.8 | pipelines/compile_ms 1032, pipelines/front_ms 992, pipelines/wait_ms 343, render/thread/ms 169, render/busy/ms 166, main/busy/ms 151, stage/main/fixed_main_loop 58.81, stage/render/prepare_resources 41.40, stage/main/post_update 40.99, pipelines/driver_ms 40.62, stage/render/prepare_bind_groups 36.49, stage/render/prepare_assets 30.90 |
| warm-up | 5.25 | 100.6 | pipelines/compile_ms 1921, pipelines/front_ms 1860, pipelines/wait_ms 348, render/thread/ms 213, render/busy/ms 210, main/busy/ms 157, stage/main/fixed_main_loop 80.41, stage/render/prepare_assets 73.39, pipelines/driver_ms 60.29, stage/render/prepare_resources 41.21, stage/render/prepare_bind_groups 40.50, stage/main/post_update 30.52 |
| warm-up | 5.34 | 87.1 | pipelines/compile_ms 2414, pipelines/front_ms 2335, pipelines/wait_ms 284, render/thread/ms 178, render/busy/ms 175, main/busy/ms 131, stage/render/prepare_assets 99.46, pipelines/driver_ms 79.27, stage/main/update 61.02, stage/main/fixed_main_loop 39.63, stage/render/prepare_resources 35.35, stage/main/post_update 20.04 |
| warm-up | 5.41 | 73.8 | pipelines/compile_ms 1940, pipelines/front_ms 1869, pipelines/wait_ms 324, render/thread/ms 146, render/busy/ms 144, main/busy/ms 130, stage/render/prepare_assets 81.06, pipelines/driver_ms 71.16, stage/main/update 64.03, stage/main/post_update 35.52, stage/render/prepare_resources 32.77, stage/main/fixed_main_loop 19.37 |
| warm-up | 5.45 | 40.4 | pipelines/compile_ms 762, pipelines/front_ms 740, render/thread/ms 106, render/busy/ms 105, main/busy/ms 79.01, stage/render/prepare_assets 65.23, pipelines/wait_ms 47.67, stage/main/post_update 29.48, pipelines/driver_ms 22.44, stage/main/update 21.55, stage/render/render 18.02, stage/main/fixed_main_loop 17.79 |
| warm-up | 5.49 | 37.0 | pipelines/compile_ms 545, pipelines/front_ms 529, render/thread/ms 74.33, render/busy/ms 72.44, main/busy/ms 63.74, stage/render/prepare_assets 35.22, stage/main/update 23.43, stage/render/render 16.60, pipelines/driver_ms 16.38, stage/main/fixed_main_loop 15.31, render/graph/ms 14.54, stage/main/post_update 14.54 |
| warm-up | 5.54 | 45.4 | pipelines/compile_ms 650, pipelines/front_ms 631, render/thread/ms 79.15, render/busy/ms 77.12, main/busy/ms 61.64, stage/main/update 29.55, stage/render/prepare_assets 25.85, stage/render/render 21.63, render/graph/ms 19.51, pipelines/driver_ms 18.75, stage/main/post_update 16.43, stage/render/graph_submit 15.81 |
| warm-up | 5.62 | 53.8 | pipelines/compile_ms 983, pipelines/front_ms 957, main/busy/ms 77.96, render/thread/ms 64.78, render/busy/ms 62.35, stage/main/update 47.17, pipelines/driver_ms 25.93, stage/render/render 21.30, render/graph/ms 18.68, stage/main/post_update 16.05, stream/drive/ms 13.76, stage/render/graph_submit 13.19 |
| warm-up | 5.66 | 36.3 | pipelines/compile_ms 266, pipelines/front_ms 259, render/thread/ms 70.27, render/busy/ms 68.26, main/busy/ms 68.02, stage/main/update 34.75, stage/render/prepare_assets 19.81, stage/main/post_update 16.88, stage/render/render 15.03, render/graph/ms 12.84, encode//sum 10.36, stage/main/fixed_main_loop 10.09 |
| warm-up | 5.74 | 54.9 | pipelines/compile_ms 846, pipelines/front_ms 815, main/busy/ms 77.02, render/thread/ms 74.27, render/busy/ms 72.15, pipelines/driver_ms 31.04, stage/main/update 29.25, stage/render/render 18.54, stage/render/prepare_assets 17.73, stage/main/pre_update 16.69, render/graph/ms 16.25, stage/main/post_update 15.38 |
| warm-up | 5.86 | 39.5 | pipelines/compile_ms 375, pipelines/front_ms 365, main/busy/ms 49.32, render/thread/ms 46.51, render/busy/ms 44.43, stage/main/update 20.02, stage/render/render 19.45, render/graph/ms 17.21, stage/main/post_update 17.09, encode//sum 12.27, pipelines/driver_ms 10.02, stage/render/graph_submit 9.92 |
| warm-up | 6.42 | 89.5 | render/thread/ms 105, stage/render/render 80.51, render/present/ms 64.95, pipelines/compile_ms 57.12, pipelines/front_ms 54.39, main/busy/ms 43.18, render/busy/ms 39.65, stage/main/update 15.98, render/graph/ms 15.04, stage/main/post_update 14.56, encode//sum 10.91, stage/render/graph_submit 10.66 |
| warm-up | 6.50 | 34.9 | pipelines/compile_ms 748, pipelines/front_ms 724, render/thread/ms 49.07, render/busy/ms 47.17, main/busy/ms 41.46, pipelines/driver_ms 23.65, stage/main/post_update 17.91, stage/render/render 14.55, stage/main/update 12.73, render/graph/ms 12.56, stage/render/prepare_assets 10.31, stage/render/prepare_resources 10.30 |
| warm-up | 6.54 | 35.3 | pipelines/compile_ms 659, pipelines/front_ms 640, render/thread/ms 64.90, render/busy/ms 63.52, main/busy/ms 47.93, stage/main/post_update 20.73, stage/render/prepare_resources 19.84, pipelines/driver_ms 18.83, stage/main/update 14.68, stage/render/render 13.79, stage/render/prepare_write_phase_buffers 12.56, render/graph/ms 12.37 |
| warm-up | 7.06 | 41.8 | main/busy/ms 56.70, render/thread/ms 50.71, render/busy/ms 48.79, stage/main/update 27.76, pipelines/compile_ms 25.39, pipelines/front_ms 23.77, stage/main/post_update 19.85, stage/render/render 19.47, render/graph/ms 17.36, stage/render/graph_submit 12.71, encode//sum 11.16, stage/render/prepare_assets 9.15 |
| warm-up | 7.10 | 40.4 | render/thread/ms 70.57, render/busy/ms 68.94, main/busy/ms 57.70, stage/render/render 29.45, render/graph/ms 27.54, stage/main/update 23.72, stage/main/post_update 20.89, stage/render/graph_submit 20.78, stage/render/prepare_assets 16.06, encode//sum 13.45, encode/finish_wall 12.86, encode/pass:point_shadow_atlas_live_indirect/sum 10.62 |
| warm-up | 7.14 | 36.4 | render/thread/ms 72.52, render/busy/ms 71.18, main/busy/ms 56.89, stage/render/render 28.53, render/graph/ms 26.88, stage/main/update 23.52, stage/render/graph_submit 21.56, stage/render/prepare_assets 21.13, stage/main/post_update 15.94, encode/finish_wall 13.76, encode/pass:point_shadow_atlas_live_indirect/sum 13.11, encode//sum 10.96 |
| warm-up | 7.19 | 46.2 | pipelines/compile_ms 102, pipelines/front_ms 97.10, render/thread/ms 78.44, render/busy/ms 77.15, main/busy/ms 60.51, stage/render/render 31.46, render/graph/ms 29.91, stage/render/graph_submit 24.56, stage/main/update 24.10, stage/render/prepare_assets 20.89, stage/main/post_update 20.07, encode/finish_wall 17.34 |
| warm-up | 7.41 | 40.3 | render/thread/ms 67.11, render/busy/ms 65.63, main/busy/ms 58.13, stage/render/render 28.97, stage/main/update 27.27, render/graph/ms 27.17, stage/render/graph_submit 22.04, stage/main/post_update 19.92, stage/render/prepare_assets 14.86, encode/finish_wall 14.50, encode/pass:point_shadow_atlas_live_indirect/sum 13.26, encode//sum 12.06 |
| measure | 8.85 | 69.7 | render/thread/ms 73.68, stage/render/prepare_views 53.71, render/acquire/ms 53.56, main/busy/ms 22.94, render/busy/ms 19.35, stage/main/post_update 12.91, stage/render/render 10.14, render/graph/ms 9.02, encode//sum 8.60, stage/render/graph_submit 6.45, stage/main/update 4.03, encode/submit 3.57 |
| measure | 59.32 | 36.1 | render/thread/ms 38.74, render/busy/ms 37.63, main/busy/ms 33.17, stage/main/post_update 16.60, stage/render/render 15.21, render/graph/ms 13.84, encode//sum 11.09, stage/render/graph_submit 10.15, stage/main/update 7.40, stage/render/specialize 5.67, stage/render/prepare_meshes 5.66, encode/submit 5.66 |

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora_walk.json --resolution 2560x1440 --bench-out target/perf\texstream_ab\balmora_walk@2560x1440_arm=base-0 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 12%
- during the run: other processes 11% CPU (system minus this process)
- other GPU work during the run: WindowsTerminal (8376) 18% SM
- **busy**: balmora_walk@2560x1440_arm=base-0: during the run: other GPU work: WindowsTerminal (8376) 18% SM
- focus: clean
- nvidia-smi over the window (250 samples): GPU load **93%** (min 66%) · 2625 MHz (min 2625) · memory 8101 MHz · 83.8 W · 72 °C (max 76) · VRAM 7789 MiB · throttled 100% of samples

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
