# `exterior_balmora_walk`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4757 frames over 65.7 s · **median 13.77 ms (73 fps)** · mean 13.80 · p95 17.80 · p99 22.19 (1% low 45 fps) · worst 59.48 ms · 79 spikes over 1.5× median · 67.6 stutters/min (work 24.7/min)
- warm-up: 354 frames over 10.3 s, worst 2858.8 ms
- hitches (> 34.4 ms): **3** measured, 30 in warm-up
- timed GPU passes: 10.24 ms of a 13.80 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 13.77 ms, limit 11 ms
- **FAIL** frame_ms: 74 stutters (> 1.5x moving median of 60) in 1.09 min = 67.63/min, limit 1/min
- **FAIL** worst frame 59.48 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.585 | 2.939 | 3.946 | 0.88 | 0.064 |
| dlss_super_resolution | 1.840 | 2.092 | 2.164 | 0.88 | 0.189 |
| sun_visibility | 1.076 | 1.224 | 1.291 | 0.88 | 0.007 |
| water_caustics | 0.599 | 0.682 | 0.775 | 0.88 | 0.016 |
| early prepass | 0.533 | 0.606 | 0.839 | 0.88 | 0.092 |
| water_velocity | 0.360 | 0.409 | 0.454 | 0.88 | 0.002 |
| atmosphere_luts | 0.295 | 0.336 | 0.352 | 0.88 | 0.004 |
| ssao | 0.282 | 0.321 | 0.328 | 0.88 | 0.008 |
| bloom | 0.282 | 0.321 | 0.338 | 0.88 | 0.067 |
| atmos_froxel_inject | 0.270 | 0.307 | 0.310 | 0.88 | 0.001 |
| clouds_trace | 0.209 | 0.237 | 0.382 | 0.88 | 0.001 |
| water_sspr | 0.179 | 0.203 | 0.205 | 0.88 | 0.002 |
| clouds_composite | 0.172 | 0.195 | 0.200 | 0.88 | 0.002 |
| point_shadow_atlas | 0.151 | 0.306 | 0.828 | 0.49 | 0.177 |
| water_fft | 0.121 | 0.138 | 0.140 | 0.88 | 0.003 |
| main_transmissive_pass_3d | 0.116 | 0.132 | 0.355 | 0.88 | 0.008 |
| uniform_allocation | 0.116 | 0.132 | 0.186 | 0.88 | 0.024 |
| upscaling | 0.108 | 0.123 | 0.130 | 0.88 | 0.004 |
| render_sky | 0.093 | 0.106 | 0.110 | 0.88 | 0.002 |
| bin_unpacking | 0.091 | 0.104 | 0.146 | 0.88 | 0.018 |
| gpu_instance_materialization | 0.084 | 0.096 | 0.099 | 0.88 | 0.004 |
| tonemapping | 0.075 | 0.085 | 0.090 | 0.88 | 0.003 |
| clouds_resolve | 0.072 | 0.082 | 0.083 | 0.88 | 0.001 |
| surface_trail | 0.069 | 0.078 | 0.084 | 0.88 | 0.002 |
| early_mesh_preprocessing | 0.059 | 0.067 | 0.102 | 0.88 | 0.005 |
| clustering | 0.059 | 0.067 | 0.076 | 0.88 | 0.020 |
| lightprobe_irradiance_map | 0.041 | 0.414 | 0.417 | 0.10 | 0.001 |
| water_snapshot | 0.040 | 0.046 | 0.050 | 0.88 | 0.002 |
| surface_exposure | 0.033 | 0.038 | 0.040 | 0.87 | 0.001 |
| surface_exposure_far | 0.028 | 0.036 | 0.043 | 0.78 | 0.002 |
| clouds_shadow | 0.028 | 0.032 | 0.035 | 0.88 | 0.003 |
| atmos_froxel_integrate | 0.025 | 0.029 | 0.030 | 0.88 | 0.001 |
| range_unpacking | 0.024 | 0.027 | 0.037 | 0.88 | 0.003 |
| per_view_shadow_pass | 0.023 | 0.026 | 0.044 | 0.88 | 0.007 |
| lightprobe_radiance_map | 0.022 | 0.220 | 0.230 | 0.10 | 0.005 |
| night_sky | 0.020 | 0.023 | 0.053 | 0.88 | 0.002 |
| water_mips | 0.019 | 0.022 | 0.023 | 0.88 | 0.002 |
| point_shadow_atlas/early_mesh_preprocessing | 0.019 | 0.039 | 0.077 | 0.49 | 0.009 |
| main_transparent_pass_3d | 0.015 | 0.017 | 0.033 | 0.88 | 0.181 |
| clouds_fog_light | 0.011 | 0.012 | 0.012 | 0.88 | 0.002 |
| atmosphere_environment | 0.009 | 0.010 | 0.013 | 0.88 | 0.003 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 0.88 | 0.003 |
| point_shadow_atlas/uniform_allocation | 0.005 | 0.009 | 0.033 | 0.49 | 0.003 |
| point_shadow_atlas/range_unpacking | 0.004 | 0.009 | 0.025 | 0.49 | 0.002 |
| point_shadow_atlas/bin_unpacking | 0.004 | 0.008 | 0.024 | 0.49 | 0.002 |
| lightprobe_copy | 0.001 | 0.013 | 0.014 | 0.10 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.10 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.10 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.88 | 0.003 |
| blas_build | 0.000 | 0.002 | 0.003 | 0.01 | 0.006 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 11.945 | 13.947 | 24.32 | 56823.6 |
| render/thread/ms | 11.286 | 14.556 | 28.71 | 53688.7 |
| render/busy/ms | 9.905 | 12.804 | 28.11 | 47115.7 |
| stage/main/post_update | 6.516 | 7.727 | 14.66 | 30994.5 |
| stage/render/render | 6.080 | 8.282 | 17.29 | 28924.3 |
| render/graph/ms | 5.453 | 7.455 | 16.15 | 25939.6 |
| encode//sum | 4.711 | 7.520 | 39.11 | 22410.8 |
| stage/render/graph_submit | 4.081 | 5.937 | 13.65 | 19413.8 |
| encode/submit | 2.556 | 3.933 | 9.06 | 12160.8 |
| stage/main/update | 2.089 | 2.938 | 9.96 | 9936.8 |
| stage/main/fixed_main_loop | 1.665 | 2.440 | 8.06 | 7919.9 |
| encode/finish_wall | 1.621 | 2.597 | 8.83 | 7709.4 |
| stage/render/camera_driver | 1.294 | 1.591 | 3.28 | 6155.7 |
| encode/pass:shadow_directional_light/sum | 1.099 | 1.916 | 8.52 | 5230.2 |
| stage/render/prepare_views | 0.976 | 3.537 | 6.53 | 4643.8 |
| render/acquire/ms | 0.927 | 3.485 | 6.49 | 4410.1 |
| encode/pass:early prepass/sum | 0.899 | 1.365 | 7.51 | 4277.0 |
| encode/pass:main_opaque_pass_3d/sum | 0.892 | 1.350 | 7.56 | 4242.9 |
| stage/main/pre_update | 0.813 | 1.015 | 2.28 | 3866.9 |
| stage/render/prepare_write_phase_buffers | 0.709 | 1.004 | 1.79 | 3372.0 |
| stage/render/prepare_resources | 0.673 | 0.876 | 1.73 | 3200.5 |
| bigspace/total/ms | 0.610 | 1.399 | 4.31 | 2902.7 |
| stage/render/prepare_assets | 0.551 | 0.750 | 11.10 | 2621.6 |
| stage/render/prepare_bind_groups | 0.503 | 0.807 | 2.08 | 2393.6 |
| render/present/ms | 0.455 | 1.345 | 2.92 | 2162.9 |
| stage/render/prepare_meshes | 0.446 | 0.583 | 4.23 | 2120.5 |
| stage/main/first | 0.410 | 0.530 | 5.27 | 1950.3 |
| controller/feed/ms | 0.362 | 0.488 | 1.03 | 1721.9 |
| stage/render/prepare_flush | 0.351 | 0.551 | 2.24 | 1667.5 |
| encode/pass:main_transparent_pass_3d/sum | 0.335 | 0.606 | 1.77 | 1595.4 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.313 | 1.071 | 3.22 | 1489.7 |
| stage/render/create_views | 0.255 | 0.354 | 0.72 | 1213.8 |
| stage/main/last | 0.254 | 0.312 | 4.51 | 1208.1 |
| stage/render/specialize | 0.223 | 0.350 | 4.94 | 1060.5 |
| stage/render/queue | 0.213 | 0.306 | 3.71 | 1013.9 |
| anim/evaluate/ms | 0.213 | 0.688 | 2.45 | 1012.7 |
| stage/render/extract_commands | 0.211 | 0.258 | 0.94 | 1005.2 |
| stream/drive/ms | 0.208 | 0.366 | 1.98 | 991.8 |
| bigspace/low_precision/ms | 0.200 | 0.334 | 2.39 | 949.5 |
| anim/evaluate_cpu/ms | 0.167 | 0.229 | 0.53 | 795.9 |
| stream/tick/ms | 0.148 | 0.225 | 0.59 | 703.5 |
| bigspace/high_precision/ms | 0.133 | 0.316 | 2.17 | 633.0 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.129 | 1.511 | 3.83 | 612.6 |
| stage/render/prepare_batch_phases | 0.128 | 0.329 | 0.80 | 610.1 |
| encode/pass:main_transmissive_pass_3d/sum | 0.113 | 0.190 | 0.49 | 536.9 |
| controller/move/ms | 0.092 | 0.151 | 0.62 | 435.3 |
| controller/write/ms | 0.082 | 0.109 | 0.42 | 389.9 |
| pipelines/compile_ms | 0.079 | 0.000 | 122.59 | 377.0 |
| pipelines/front_ms | 0.076 | 0.000 | 118.70 | 362.6 |
| terrain/update/ms | 0.073 | 0.305 | 1.77 | 345.7 |
| physics/step/ms | 0.063 | 0.103 | 0.61 | 300.1 |
| stage/render/prepare_collect_phase_buffers | 0.053 | 0.092 | 0.30 | 253.6 |
| encode/resolve_diagnostics/sum | 0.045 | 0.080 | 0.46 | 214.4 |
| stage/render/phase_sort | 0.043 | 0.072 | 0.25 | 202.2 |
| physics/insert/ms | 0.035 | 0.369 | 0.97 | 165.6 |
| terrain/select/ms | 0.030 | 0.263 | 0.54 | 143.8 |
| weather/map/ms | 0.028 | 0.039 | 0.37 | 134.9 |
| stage/render/cleanup | 0.026 | 0.040 | 0.45 | 121.5 |
| far/select/ms | 0.020 | 0.175 | 0.74 | 93.5 |
| encode/camera_driver_span_begin/sum | 0.016 | 0.032 | 0.33 | 75.6 |
| encode/camera_driver_span_end/sum | 0.014 | 0.029 | 0.29 | 68.6 |
| anim/apply/ms | 0.013 | 0.024 | 0.17 | 61.7 |
| weather/eval/ms | 0.011 | 0.015 | 0.35 | 51.1 |
| scene/load/wanted/ms | 0.010 | 0.000 | 2.72 | 49.0 |
| script/update/ms | 0.010 | 0.014 | 0.09 | 47.1 |
| controller/avoid/ms | 0.009 | 0.014 | 0.09 | 40.8 |
| stream/despawn/ms | 0.008 | 0.000 | 1.36 | 37.3 |
| character/finish/ms | 0.007 | 0.002 | 4.44 | 33.7 |
| script/ui/ms | 0.007 | 0.010 | 0.15 | 31.1 |
| stream/spawn/ms | 0.006 | 0.000 | 1.23 | 28.3 |
| stream/poll_models/ms | 0.006 | 0.005 | 0.57 | 27.3 |
| script/input/ms | 0.006 | 0.007 | 0.03 | 26.2 |
| stream/upload/ms | 0.004 | 0.000 | 1.14 | 19.6 |
| stream/deactivate/ms | 0.004 | 0.000 | 0.68 | 17.0 |
| pipelines/driver_ms | 0.003 | 0.000 | 4.07 | 14.3 |
| stream/assets_ready/ms | 0.002 | 0.003 | 0.12 | 10.2 |
| stream/activate/ms | 0.002 | 0.000 | 0.57 | 9.6 |
| stream/promote/ms | 0.001 | 0.002 | 0.35 | 6.6 |
| weather/fx/ms | 0.001 | 0.002 | 0.40 | 5.3 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.15 | 5.2 |
| scene/load/plan/ms | 0.001 | 0.000 | 0.49 | 3.9 |
| shapes/activate/ms | 0.001 | 0.001 | 0.03 | 3.9 |
| stage/render/prepare | 0.001 | 0.003 | 0.11 | 3.1 |
| scene/load/chains/ms | 0.001 | 0.000 | 0.61 | 2.9 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 1.8 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.04 | 0.2 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.10 | 0.2 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.09 | 0.1 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| encode/pass:point_shadow_atlas_live_indirect/sum | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 2 | 0 |
| anim/a1/count | count | 0 | 5 | 0 |
| anim/a2/count | count | 1 | 9 | 0 |
| anim/a3/count | count | 560 | 579 | 578 |
| anim/characters/count | count | 561 | 579 | 578 |
| anim/evaluated/count | count | 19 | 29 | 17 |
| controller/movers/count | count | 20 | 22 | 17 |
| crowd/c0/count | count | 27 | 42 | 15 |
| crowd/c0/joints/count | count | 1315 | 2218 | 707 |
| crowd/c0/meshes/count | count | 357 | 633 | 189 |
| crowd/c1/count | count | 145 | 154 | 146 |
| crowd/c1/joints/count | count | 5460 | 5847 | 5489 |
| crowd/c1/meshes/count | count | 1163 | 1240 | 1152 |
| crowd/c2/count | count | 386 | 417 | 417 |
| crowd/c2/joints/count | count | 6362 | 6904 | 6904 |
| crowd/c2/meshes/count | count | 1814 | 1980 | 1980 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 200 | 250 | 238 |
| crowd/joints_extracted/count | count | 726 | 6839 | 472 |
| crowd/joints_uploaded/count | count | 4539 | 6835 | 6528 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 51.6 k | 59.8 k | 49.9 k |
| encode//max | ms | 0.48 | 7.69 | 0.58 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.33 | 0.03 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.29 | 0.02 |
| encode/finish_critical | ms | 1.17 | 8.52 | 1.18 |
| encode/pass:early prepass/max | ms | 0.87 | 7.51 | 1.18 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.88 | 7.56 | 1.10 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.10 | 0.49 | 0.10 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.31 | 1.77 | 0.31 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.39 | 3.22 | 0.17 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 1.87 | 3.83 | 1.80 |
| encode/pass:shadow_directional_light/max | ms | 1.02 | 8.52 | 0.46 |
| encode/resolve_diagnostics/max | ms | 0.04 | 0.46 | 0.07 |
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
| frame/work/ms | ms | 12.93 | 28.11 | 13.53 |
| gpu/timed/ms | ms | 12.58 | 14.75 | 13.53 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 2 | 0 |
| groundcover/scatter/us | us | 1068 | 1592 | 1009 |
| groundcover/slots/capacity | count | 0 | 0 | 0 |
| groundcover/slots/capacity_bytes | bytes | 0 | 0 | 0 |
| groundcover/slots/live | count | 0 | 0 | 0 |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 7 | 8 | 7 |
| groundcover/tiles/resident | count | 67 | 69 | 65 |
| groundcover/tiles/scattered | count | 66 | 69 | 65 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 0 | 0 |
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 2600 | 2659 | 2659 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 302.8 k | 302.8 k | 302.8 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 12.6 k | 13.7 k | 12.3 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 332.38 M | 332.38 M | 332.38 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d/bins | count | 147 | 387 | 379 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 315 | 587 | 515 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d_prepass/bins | count | 147 | 387 | 379 |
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
| phases/opaque3d/items | count | 2495 | 3565 | 2455 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 19 | 20 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 20 | 18 |
| phases/opaque3d_prepass/bins | count | 762 | 970 | 761 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2495 | 3565 | 2455 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 16 | 17 | 15 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 52 | 582 | 10 |
| phases/shadow/bins | count | 1608 | 2974 | 1102 |
| phases/shadow/instance_batches | count | 4 | 36 | 4 |
| phases/shadow/instance_draws | count | 6657 | 59.2 k | 6768 |
| phases/shadow/instance_slots | count | 49.2 k | 442.4 k | 49.2 k |
| phases/shadow/items | count | 5432 | 11.9 k | 4408 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 63 | 193 | 33 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2781 | 3334 | 2397 |
| physics/items | count | 224 | 476 | 19 |
| physics/pending | count | 0 | 197 | 0 |
| physics/terrain/chunks | count | 72 | 76 | 64 |
| pipelines/total | count | 362 | 363 | 363 |
| pipelines/waiting | count | 0 | 2 | 0 |
| precache/draw_waiting | count | 0 | 2 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 20 | 269 | 15 |
| preprocess/bind_groups_created | count | 15 | 256 | 10 |
| preprocess/bind_groups_materialize | count | 0 | 4 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 13 | 5 |
| preprocess/bind_groups_reused | count | 132 | 177 | 120 |
| process/cpu_usage | % | 29.81 | 47.14 | 28.37 |
| process/mem_usage | GiB | 3.49 | 3.71 | 3.69 |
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
| shadow_atlas/alloc_failures | count | 16 | 16 | 16 |
| shadow_atlas/captures | count | 0 | 6 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 7 | 17 | 0 |
| shadow_atlas/lamps_1024 | count | 4 | 7 | 0 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 2 | 0 |
| shadow_atlas/lamps_512 | count | 4 | 13 | 0 |
| shadow_atlas/live_occ_pct | % | 28.12 | 100 | 0 |
| shadow_atlas/live_tiles | count | 12 | 44 | 0 |
| shadow_atlas/mover_draws | count | 10 | 35 | 0 |
| shadow_atlas/movers | count | 123 | 482 | 0 |
| shadow_atlas/moving_lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/blits | count | 10 | 35 | 0 |
| shadow_atlas/render/clears | count | 0 | 6 | 0 |
| shadow_atlas/render/lamps | count | 7 | 17 | 0 |
| shadow_atlas/render/live_direct | count | 10 | 35 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 0 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 6 | 0 |
| shadow_atlas/render/views | count | 14 | 55 | 0 |
| shadow_atlas/resizes | count | 22 | 29 | 29 |
| shadow_atlas/static_occ_pct | % | 44.53 | 82.03 | 0 |
| shadow_atlas/static_tiles | count | 42 | 108 | 0 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 14 | 55 | 0 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 15 | 121 | 10 |
| skin/blocks_skipped/count | count | 183 | 239 | 228 |
| skin/blocks_walked/count | count | 15 | 25 | 10 |
| skin/joint_bytes_written/bytes | bytes | 51.7 k | 809.7 k | 33.0 k |
| skin/joints_written/count | count | 808 | 12.7 k | 516 |
| skin/upload_writes/count | count | 6 | 28 | 7 |
| started_load_count |  | 6487 | 6614 | 6614 |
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
| stream/oldest_request/s | s | 0 | 0.35 | 0 |
| stream/page_cache/bytes | bytes | 23.68 M | 23.68 M | 23.68 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 4 | 0 |
| stream/resident_cells | count | 1128 | 1135 | 1124 |
| stream/spawn/queue | count | 0 | 2 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 38.03 | 74.80 | 36.18 |
| system/mem_usage | % | 77.42 | 78.14 | 78.01 |
| terrain/patches | count | 511 | 520 | 514 |
| textures/gpu_mib | MiB | 2891 | 3007 | 3007 |
| textures/images | count | 2672 | 2732 | 2732 |
| views/all/batch_sets | count | 109 | 637 | 66 |
| views/all/bins | count | 3593 | 4873 | 3382 |
| views/all/count | count | 19 | 60 | 5 |
| views/all/instance_batches | count | 12 | 44 | 12 |
| views/all/instance_draws | count | 20.0 k | 72.4 k | 20.3 k |
| views/all/instance_slots | count | 147.5 k | 540.7 k | 147.5 k |
| views/all/items | count | 11.2 k | 18.7 k | 10.3 k |
| views/all/pipelines | count | 108 | 235 | 77 |
| views/all/pipelines_distinct | count | 65 | 76 | 59 |
| views/all/work_items | count | 154.2 k | 554.4 k | 154.0 k |
| views/cascade/batch_sets | count | 15 | 61 | 10 |
| views/cascade/bins | count | 1536 | 2539 | 1102 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 4 | 12 | 4 |
| views/cascade/instance_draws | count | 6557 | 20.3 k | 6768 |
| views/cascade/instance_slots | count | 49.2 k | 147.5 k | 49.2 k |
| views/cascade/items | count | 5281 | 11.4 k | 4408 |
| views/cascade/pipelines | count | 40 | 57 | 33 |
| views/cascade/work_items | count | 49.5 k | 158.6 k | 49.3 k |
| views/lamp_face/batch_sets | count | 29 | 549 | 0 |
| views/lamp_face/bins | count | 58 | 703 | 0 |
| views/lamp_face/count | count | 14 | 55 | 0 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 24 | 0 |
| views/lamp_face/instance_draws | count | 0 | 39.5 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 294.9 k | 0 |
| views/lamp_face/items | count | 100 | 824 | 0 |
| views/lamp_face/pipelines | count | 21 | 148 | 0 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 62 | 295.5 k | 0 |
| views/main/batch_sets | count | 57 | 61 | 56 |
| views/main/bins | count | 2008 | 2316 | 2280 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 12.8 k | 13.5 k | 13.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5910 | 7550 | 5940 |
| views/main/pipelines | count | 46 | 49 | 44 |
| views/main/work_items | count | 104.6 k | 106.1 k | 104.7 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 21.8 k | 27.0 k | 19.1 k |
| world/point_lights | count | 286 | 353 | 289 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 56.25 | 294 | 267.6 k |
| anim/events/count | count | 0.13 | 3 | 627 |
| assets/Image/added | count | 0.12 | 39 | 587 |
| assets/Image/modified | count | 0.00 | 1 | 20 |
| assets/Image/removed | count | 0.01 | 6 | 44 |
| assets/Mesh/added | count | 0.60 | 247 | 2876 |
| assets/Mesh/removed | count | 1.02 | 1212 | 4860 |
| assets/StandardMaterial/added | count | 0.10 | 35 | 472 |
| assets/StandardMaterial/modified | count | 1.58 | 11 | 7519 |
| assets/StandardMaterial/removed | count | 0.09 | 52 | 408 |
| assets/WorldAsset/added | count | 0.01 | 4 | 28 |
| assets/WorldAsset/removed | count | 0.02 | 8 | 86 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.03 | 10 | 164 |
| character/finish/uploads | count | 0.01 | 7 | 35 |
| draws/skipped_late | count | 0.00 | 1 | 7 |
| ecs/entities_delta | count | 0.38 | 1029 | 1793 |
| encode//count | count | 31.24 | 62 | 148.6 k |
| encode/bind_walk/init_textures | count | 10.9 k | 34.4 k | 51.78 M |
| encode/bind_walk/init_textures_skipped | count | 57.3 k | 116.1 k | 272.74 M |
| encode/bind_walk/inits | count | 574 | 1416 | 2.73 M |
| encode/bind_walk/inits_skipped | count | 172 | 429 | 817.6 k |
| encode/bind_walk/merge_textures | count | 10.8 k | 34.3 k | 51.43 M |
| encode/bind_walk/merge_textures_skipped | count | 14.2 k | 42.1 k | 67.40 M |
| encode/bind_walk/merges | count | 114 | 237 | 541.6 k |
| encode/bind_walk/merges_skipped | count | 151 | 399 | 717.0 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 4757 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 4757 |
| encode/pass:early prepass/count | count | 1 | 2 | 4757 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 4757 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 4757 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 4757 |
| encode/pass:point_shadow_atlas_live_indirect/count | count | 0 | 0 | 0 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.53 | 2 | 2509 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.07 | 1 | 333 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 4757 |
| encode/queue/command_buffers | count | 41.86 | 84 | 199.1 k |
| encode/queue/submits | count | 2.02 | 4 | 9592 |
| encode/queue/write_buffer/bytes | bytes | 2.48 M | 5.37 M | 11.79 G |
| encode/queue/write_buffer/calls | count | 276 | 617 | 1.31 M |
| encode/queue/write_buffer_with/bytes | bytes | 159.0 k | 1.29 M | 756.47 M |
| encode/queue/write_buffer_with/calls | count | 10.79 | 750 | 51.4 k |
| encode/queue/write_texture/bytes | bytes | 22.1 k | 8.39 M | 105.24 M |
| encode/queue/write_texture/calls | count | 1.12 | 43 | 5325 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 4757 |
| physics/inserts | count | 0.48 | 117 | 2292 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.50 | 145 | 2371 |
| physics/steps | count | 0.83 | 3 | 3938 |
| physics/steps_dropped | count | 0.00 | 1 | 1 |
| pipelines/after_reveal | count | 0.00 | 1 | 2 |
| pipelines/created | count | 0.00 | 2 | 6 |
| precache/hit | count | 0.00 | 1 | 3 |
| precache/missed | count | 0.00 | 2 | 6 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.05 | 18 | 219 |
| stream/deactivate/items | count | 0.05 | 21 | 223 |
| stream/despawn/items | count | 0.05 | 6 | 222 |
| stream/fetch/items | count | 0.02 | 3 | 83 |
| stream/spawn/items | count | 0.07 | 27 | 351 |
| stream/upload/bytes | bytes | 7116 | 2.83 M | 33.85 M |
| stream/upload/items | count | 0.01 | 2 | 57 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 1 | 1 | 4757 |
| surface/deform_casters | count | 18.02 | 36 | 85.7 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 27 |
| surface/shelter_redraws | count | 0.01 | 1 | 52 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 1560 | 573.4 k | 7.42 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 34.4 ms; slowest 33, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.86 | 2858.8 | main/busy/ms 2810, stage/main/post_update 2649, stage/main/update 102, surface/advance_cpu_ms 67.46, stage/main/pre_update 53.44, stage/main/first 1.60, stage/main/last 1.06, surface/cell_upload_ms 0.79, stage/main/fixed_main_loop 0.45, stream/drive/ms 0.38, weather/map/ms 0.14, stream/tick/ms 0.14 |
| warm-up | 3.68 | 817.4 | main/busy/ms 2864, stage/main/post_update 2680, render/thread/ms 752, render/busy/ms 640, stage/render/prepare_assets 555, stage/main/update 110, stage/render/prepare_views 109, render/acquire/ms 109, surface/advance_cpu_ms 67.46, stage/main/pre_update 55.75, stage/render/create_views 55.00, stage/render/render 13.50 |
| warm-up | 3.77 | 98.2 | render/thread/ms 848, render/busy/ms 655, stage/render/prepare_assets 558, main/busy/ms 151, pipelines/compile_ms 110, stage/render/prepare_views 109, render/acquire/ms 109, stage/render/render 99.59, render/present/ms 83.95, stage/main/last 62.39, pipelines/driver_ms 61.25, stage/render/create_views 55.37 |
| warm-up | 3.83 | 56.0 | pipelines/compile_ms 510, pipelines/front_ms 329, pipelines/driver_ms 181, render/thread/ms 148, main/busy/ms 124, stage/render/render 101, render/present/ms 90.91, stage/main/last 62.42, pipelines/wait_ms 56.35, render/busy/ms 56.32, stage/main/post_update 29.92, stage/render/prepare_assets 29.00 |
| warm-up | 3.96 | 134.2 | pipelines/wait_ms 3502, pipelines/compile_ms 1449, pipelines/front_ms 1250, pipelines/driver_ms 200, render/thread/ms 184, render/busy/ms 172, main/busy/ms 140, stage/main/update 73.87, stage/render/prepare_resources 61.30, stage/render/prepare_assets 50.62, stage/main/post_update 37.49, stage/render/prepare_flush 27.49 |
| warm-up | 4.04 | 79.8 | pipelines/wait_ms 8772, pipelines/compile_ms 2683, pipelines/front_ms 2516, render/thread/ms 209, render/busy/ms 206, pipelines/driver_ms 167, main/busy/ms 158, stage/render/prepare_assets 83.07, stage/main/update 75.33, stage/render/prepare_resources 61.26, stage/main/post_update 40.64, stage/render/prepare_flush 30.55 |
| warm-up | 4.09 | 48.2 | pipelines/wait_ms 5778, pipelines/compile_ms 1900, pipelines/front_ms 1796, render/thread/ms 122, render/busy/ms 119, pipelines/driver_ms 104, main/busy/ms 88.98, stage/render/prepare_assets 83.74, encode//sum 48.99, stage/main/post_update 35.23, stage/main/update 25.31, terrain/update/ms 20.05 |
| warm-up | 4.14 | 45.2 | pipelines/compile_ms 718, pipelines/front_ms 678, pipelines/wait_ms 477, render/thread/ms 88.26, render/busy/ms 86.82, main/busy/ms 71.75, encode//sum 48.64, stage/render/prepare_assets 46.81, pipelines/driver_ms 39.78, stage/main/post_update 31.52, stage/main/update 23.60, stage/render/render 14.58 |
| warm-up | 4.27 | 66.9 | pipelines/compile_ms 1022, pipelines/front_ms 986, main/busy/ms 89.93, render/thread/ms 59.75, render/busy/ms 57.23, stage/main/post_update 39.74, pipelines/driver_ms 36.10, stage/render/prepare_assets 25.23, stage/render/render 20.98, stage/main/update 19.84, render/graph/ms 18.44, stage/main/pre_update 17.63 |
| warm-up | 4.33 | 64.3 | pipelines/compile_ms 1539, pipelines/front_ms 1463, pipelines/wait_ms 205, render/thread/ms 93.23, render/busy/ms 90.25, pipelines/driver_ms 76.57, main/busy/ms 70.31, stage/render/prepare_assets 57.68, stage/main/post_update 23.96, stage/render/render 23.19, render/graph/ms 20.36, stage/main/update 16.19 |
| warm-up | 4.37 | 38.5 | pipelines/compile_ms 1247, pipelines/front_ms 1175, pipelines/wait_ms 299, render/thread/ms 88.34, render/busy/ms 85.92, pipelines/driver_ms 71.95, stage/render/prepare_assets 63.69, main/busy/ms 34.57, stage/render/render 14.89, render/graph/ms 12.52, stage/main/update 10.80, stage/main/fixed_main_loop 10.22 |
| warm-up | 4.51 | 41.9 | pipelines/compile_ms 432, pipelines/front_ms 414, render/thread/ms 64.60, render/busy/ms 62.45, main/busy/ms 45.61, stage/render/prepare_assets 21.68, stage/main/post_update 19.92, stage/render/render 17.91, pipelines/driver_ms 17.59, render/graph/ms 15.94, stage/main/update 13.48, stage/render/graph_submit 11.87 |
| warm-up | 4.57 | 62.2 | pipelines/compile_ms 945, pipelines/front_ms 906, render/thread/ms 97.75, render/busy/ms 95.23, main/busy/ms 91.53, stage/render/prepare_assets 52.12, stage/main/update 40.42, pipelines/driver_ms 38.45, stage/main/post_update 21.73, stage/render/render 21.35, render/graph/ms 19.05, stage/main/pre_update 17.74 |
| warm-up | 4.68 | 107.3 | pipelines/compile_ms 1268, pipelines/front_ms 1227, render/thread/ms 158, render/busy/ms 156, stage/render/prepare_assets 95.67, main/busy/ms 89.74, stage/main/update 45.33, pipelines/driver_ms 41.08, stage/render/prepare_resources 32.76, stage/main/pre_update 18.41, stage/render/render 17.42, render/graph/ms 15.56 |
| warm-up | 4.72 | 44.6 | pipelines/compile_ms 1561, pipelines/front_ms 1500, render/thread/ms 143, render/busy/ms 142, stage/render/prepare_assets 85.47, pipelines/driver_ms 60.03, pipelines/wait_ms 54.59, main/busy/ms 51.96, stage/render/prepare_resources 28.87, stage/main/update 23.69, stage/render/render 13.72, render/graph/ms 12.14 |
| warm-up | 4.79 | 64.2 | pipelines/compile_ms 1227, pipelines/front_ms 1174, pipelines/wait_ms 152, render/thread/ms 98.12, render/busy/ms 96.79, main/busy/ms 58.28, stage/render/prepare_assets 56.60, pipelines/driver_ms 53.04, stage/main/post_update 27.03, stage/main/update 17.51, stage/render/render 13.01, render/graph/ms 11.60 |
| warm-up | 4.86 | 69.5 | pipelines/compile_ms 504, pipelines/front_ms 483, pipelines/wait_ms 128, render/thread/ms 123, render/busy/ms 114, main/busy/ms 84.72, stage/main/post_update 49.04, stage/render/prepare_assets 43.55, stage/render/prepare_write_phase_buffers 23.23, stage/main/update 22.66, pipelines/driver_ms 21.31, stage/render/render 21.00 |
| warm-up | 4.91 | 46.6 | pipelines/compile_ms 1135, pipelines/front_ms 1090, render/thread/ms 112, render/busy/ms 103, pipelines/wait_ms 89.73, main/busy/ms 77.85, pipelines/driver_ms 45.00, stage/main/post_update 34.07, stage/render/render 28.06, stage/main/update 25.30, stage/render/prepare_assets 21.74, stage/render/prepare_write_phase_buffers 20.50 |
| warm-up | 5.00 | 95.2 | pipelines/compile_ms 2662, pipelines/front_ms 2572, pipelines/wait_ms 164, render/thread/ms 124, render/busy/ms 123, main/busy/ms 106, pipelines/driver_ms 89.44, stage/main/update 50.74, stage/render/render 29.01, stage/main/post_update 28.32, stage/render/prepare_assets 27.76, render/graph/ms 27.16 |
| warm-up | 5.10 | 96.8 | pipelines/compile_ms 2517, pipelines/front_ms 2434, pipelines/wait_ms 393, render/thread/ms 173, render/busy/ms 171, main/busy/ms 108, stage/render/prepare_assets 90.17, pipelines/driver_ms 82.98, stage/main/update 48.17, stage/render/render 30.79, render/graph/ms 28.78, stage/main/post_update 27.64 |
| warm-up | 5.18 | 50.4 | pipelines/compile_ms 1287, pipelines/front_ms 1256, pipelines/wait_ms 379, main/busy/ms 83.38, render/thread/ms 78.04, render/busy/ms 72.64, stage/main/post_update 31.24, pipelines/driver_ms 30.45, stage/main/update 24.17, stage/render/prepare_assets 23.06, stage/render/render 22.51, render/graph/ms 17.14 |
| warm-up | 5.24 | 62.4 | pipelines/compile_ms 740, pipelines/front_ms 721, pipelines/wait_ms 138, main/busy/ms 107, render/thread/ms 102, render/busy/ms 97.16, stage/main/update 45.79, stage/main/post_update 38.47, stage/render/render 30.16, render/graph/ms 24.89, stage/render/prepare_resources 21.16, pipelines/driver_ms 18.38 |
| warm-up | 5.31 | 70.8 | pipelines/compile_ms 472, pipelines/front_ms 457, render/thread/ms 125, render/busy/ms 124, main/busy/ms 101, stage/main/update 49.01, stage/render/prepare_assets 40.52, stage/render/render 31.19, render/graph/ms 29.61, stage/render/prepare_resources 26.21, stage/main/post_update 24.99, stage/render/graph_submit 19.74 |
| warm-up | 5.66 | 59.8 | pipelines/compile_ms 265, pipelines/front_ms 255, main/busy/ms 85.48, render/thread/ms 59.68, render/busy/ms 57.66, stage/main/post_update 35.46, stage/main/pre_update 19.69, stage/main/update 18.80, stage/render/render 16.24, stage/render/prepare_resources 16.22, stage/render/prepare_assets 14.16, render/graph/ms 14.11 |
| warm-up | 5.71 | 43.2 | pipelines/compile_ms 617, pipelines/front_ms 601, render/thread/ms 71.20, main/busy/ms 69.63, render/busy/ms 69.14, stage/main/post_update 29.53, stage/render/prepare_bind_groups 19.03, stage/render/render 16.83, pipelines/driver_ms 15.80, stage/main/fixed_main_loop 15.21, stage/render/prepare_resources 14.92, render/graph/ms 14.62 |
| warm-up | 6.35 | 48.2 | pipelines/compile_ms 356, pipelines/front_ms 345, render/thread/ms 57.68, render/busy/ms 56.40, main/busy/ms 41.76, stage/render/prepare_flush 23.22, stage/main/update 16.22, stage/main/post_update 13.63, stage/render/render 12.85, pipelines/driver_ms 11.56, render/graph/ms 11.46, stage/render/prepare_assets 11.32 |
| warm-up | 6.63 | 38.1 | main/busy/ms 47.58, render/thread/ms 39.65, render/busy/ms 38.17, stage/main/update 24.46, stage/render/render 17.82, pipelines/compile_ms 16.80, render/graph/ms 16.22, pipelines/front_ms 16.00, stage/main/post_update 14.61, stage/render/graph_submit 11.46, encode//sum 9.60, encode/submit 7.40 |
| warm-up | 6.69 | 36.8 | render/thread/ms 57.95, render/busy/ms 56.76, main/busy/ms 45.46, pipelines/compile_ms 22.72, pipelines/front_ms 22.08, stage/render/render 18.67, stage/main/update 18.10, render/graph/ms 17.36, stage/render/prepare_assets 15.91, stage/main/post_update 14.93, stage/render/graph_submit 13.52, encode//sum 8.36 |
| warm-up | 6.73 | 41.9 | render/thread/ms 75.49, render/busy/ms 73.91, main/busy/ms 56.44, stage/render/render 36.76, render/graph/ms 34.98, stage/render/graph_submit 29.40, stage/main/update 22.78, stage/main/post_update 19.54, encode/finish_wall 18.60, encode/pass:point_shadow_atlas_live_indirect/sum 17.95, stage/render/prepare_assets 12.98, encode//sum 10.97 |
| warm-up | 6.96 | 40.6 | render/thread/ms 58.28, main/busy/ms 58.26, render/busy/ms 56.55, stage/main/update 30.17, stage/render/render 19.20, stage/main/post_update 18.85, stage/render/prepare_assets 17.74, render/graph/ms 17.34, stage/render/graph_submit 13.50, encode//sum 9.79, encode/finish_wall 7.30, encode/submit 6.30 |
| measure | 50.25 | 39.2 | main/busy/ms 25.72, render/thread/ms 20.14, render/busy/ms 18.96, stage/main/post_update 12.82, stage/render/render 10.93, render/graph/ms 9.59, encode//sum 8.82, stage/render/graph_submit 6.85, stage/main/update 4.78, stage/main/fixed_main_loop 4.38, encode/submit 4.10, encode/finish_wall 2.80 |
| measure | 50.33 | 59.5 | main/busy/ms 34.64, render/thread/ms 22.64, render/busy/ms 21.57, stage/main/post_update 14.51, stage/render/render 12.72, render/graph/ms 11.49, stage/main/fixed_main_loop 10.85, encode//sum 10.00, stage/render/graph_submit 8.44, encode/submit 5.42, stage/main/update 5.20, encode/finish_wall 3.10 |
| measure | 50.39 | 41.4 | main/busy/ms 34.33, render/thread/ms 15.65, render/busy/ms 15.02, stage/main/post_update 14.12, stage/main/fixed_main_loop 10.52, stage/render/render 8.74, render/graph/ms 8.01, stage/render/graph_submit 6.30, encode//sum 5.12, stage/main/update 4.96, encode/submit 3.21, encode/finish_wall 3.16 |

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora_walk.json --resolution 2560x1440 --bench-out target/perf\texstream_ab\balmora_walk@2560x1440_arm=base-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 6%
- during the run: other processes 8% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1449 pmon samples)
- focus: clean
- nvidia-smi over the window (251 samples): GPU load **94%** (min 54%) · 2625 MHz (min 2625) · memory 8101 MHz · 85.0 W · 73 °C (max 77) · VRAM 7355 MiB · throttled 100% of samples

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
