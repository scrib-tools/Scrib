# `exterior_balmora_walk`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.stream.enabled=on (command line: --set); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4455 frames over 65.7 s · **median 14.73 ms (68 fps)** · mean 14.74 · p95 19.04 · p99 22.12 (1% low 45 fps) · worst 32.47 ms · 45 spikes over 1.5× median · 39.3 stutters/min (work 7.3/min)
- warm-up: 357 frames over 10.5 s, worst 2894.1 ms
- hitches (> 36.8 ms): **0** measured, 22 in warm-up
- timed GPU passes: 9.39 ms of a 14.74 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 14.73 ms, limit 11 ms
- **FAIL** frame_ms: 43 stutters (> 1.5x moving median of 60) in 1.09 min = 39.30/min, limit 1/min
- pass worst frame 32.47 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.330 | 2.868 | 3.939 | 0.81 | 0.065 |
| dlss_super_resolution | 1.694 | 2.084 | 2.129 | 0.81 | 0.182 |
| sun_visibility | 0.989 | 1.217 | 1.290 | 0.81 | 0.007 |
| water_caustics | 0.553 | 0.681 | 0.774 | 0.81 | 0.016 |
| early prepass | 0.485 | 0.596 | 0.839 | 0.81 | 0.089 |
| water_velocity | 0.332 | 0.408 | 0.454 | 0.81 | 0.002 |
| atmosphere_luts | 0.273 | 0.336 | 0.352 | 0.81 | 0.003 |
| ssao | 0.261 | 0.321 | 0.324 | 0.81 | 0.008 |
| bloom | 0.258 | 0.318 | 0.324 | 0.81 | 0.067 |
| atmos_froxel_inject | 0.249 | 0.306 | 0.308 | 0.81 | 0.001 |
| clouds_trace | 0.197 | 0.242 | 0.414 | 0.81 | 0.001 |
| water_sspr | 0.167 | 0.206 | 0.213 | 0.81 | 0.002 |
| clouds_composite | 0.158 | 0.195 | 0.200 | 0.81 | 0.002 |
| point_shadow_atlas | 0.142 | 0.299 | 0.798 | 0.48 | 0.185 |
| water_fft | 0.126 | 0.155 | 0.159 | 0.81 | 0.003 |
| main_transmissive_pass_3d | 0.106 | 0.131 | 0.353 | 0.81 | 0.009 |
| uniform_allocation | 0.106 | 0.131 | 0.186 | 0.81 | 0.024 |
| upscaling | 0.099 | 0.122 | 0.129 | 0.81 | 0.004 |
| render_sky | 0.086 | 0.105 | 0.110 | 0.81 | 0.002 |
| bin_unpacking | 0.085 | 0.105 | 0.147 | 0.81 | 0.018 |
| gpu_instance_materialization | 0.078 | 0.096 | 0.100 | 0.81 | 0.004 |
| tonemapping | 0.069 | 0.085 | 0.089 | 0.81 | 0.003 |
| clouds_resolve | 0.068 | 0.083 | 0.085 | 0.81 | 0.001 |
| surface_trail | 0.063 | 0.078 | 0.083 | 0.81 | 0.002 |
| early_mesh_preprocessing | 0.054 | 0.066 | 0.101 | 0.81 | 0.004 |
| clustering | 0.053 | 0.065 | 0.069 | 0.81 | 0.020 |
| water_snapshot | 0.037 | 0.046 | 0.050 | 0.81 | 0.002 |
| lightprobe_irradiance_map | 0.031 | 0.414 | 0.415 | 0.08 | 0.001 |
| surface_exposure | 0.031 | 0.038 | 0.040 | 0.81 | 0.001 |
| surface_exposure_far | 0.027 | 0.036 | 0.042 | 0.74 | 0.002 |
| clouds_shadow | 0.025 | 0.031 | 0.034 | 0.81 | 0.004 |
| atmos_froxel_integrate | 0.025 | 0.030 | 0.032 | 0.81 | 0.001 |
| range_unpacking | 0.021 | 0.026 | 0.037 | 0.81 | 0.003 |
| per_view_shadow_pass | 0.020 | 0.025 | 0.043 | 0.81 | 0.007 |
| night_sky | 0.019 | 0.023 | 0.058 | 0.81 | 0.002 |
| point_shadow_atlas/early_mesh_preprocessing | 0.018 | 0.039 | 0.075 | 0.48 | 0.010 |
| water_mips | 0.018 | 0.023 | 0.024 | 0.81 | 0.002 |
| lightprobe_radiance_map | 0.017 | 0.218 | 0.229 | 0.08 | 0.004 |
| main_transparent_pass_3d | 0.014 | 0.017 | 0.033 | 0.81 | 0.177 |
| clouds_fog_light | 0.010 | 0.012 | 0.012 | 0.81 | 0.002 |
| atmosphere_environment | 0.008 | 0.010 | 0.011 | 0.81 | 0.003 |
| sparse buffer updates | 0.005 | 0.006 | 0.007 | 0.81 | 0.003 |
| point_shadow_atlas/uniform_allocation | 0.004 | 0.009 | 0.032 | 0.48 | 0.003 |
| point_shadow_atlas/range_unpacking | 0.004 | 0.008 | 0.024 | 0.48 | 0.002 |
| point_shadow_atlas/bin_unpacking | 0.004 | 0.008 | 0.022 | 0.48 | 0.002 |
| lightprobe_copy | 0.001 | 0.013 | 0.013 | 0.08 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.08 | 0.002 |
| lightprobe_downsampling_second_pass | 0.001 | 0.010 | 0.011 | 0.08 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.81 | 0.003 |
| blas_build | 0.000 | 0.001 | 0.002 | 0.01 | 0.005 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 13.474 | 15.387 | 24.06 | 60026.4 |
| render/thread/ms | 9.954 | 12.869 | 22.91 | 44343.0 |
| render/busy/ms | 9.362 | 12.126 | 22.36 | 41706.0 |
| stage/main/post_update | 7.976 | 9.209 | 13.76 | 35534.7 |
| stage/render/render | 5.606 | 7.655 | 17.40 | 24976.0 |
| render/graph/ms | 4.999 | 6.874 | 16.84 | 22270.9 |
| encode//sum | 4.008 | 5.694 | 17.47 | 17853.6 |
| stage/render/graph_submit | 3.644 | 5.462 | 15.35 | 16235.9 |
| encode/submit | 2.232 | 3.638 | 6.41 | 9942.0 |
| stage/main/update | 2.032 | 2.870 | 9.71 | 9051.7 |
| stage/main/fixed_main_loop | 1.807 | 2.426 | 5.28 | 8050.1 |
| encode/finish_wall | 1.515 | 2.349 | 11.42 | 6750.8 |
| stage/render/camera_driver | 1.277 | 1.550 | 2.65 | 5689.9 |
| encode/pass:shadow_directional_light/sum | 1.035 | 1.709 | 4.05 | 4611.6 |
| encode/pass:early prepass/sum | 0.862 | 1.183 | 11.00 | 3842.2 |
| encode/pass:main_opaque_pass_3d/sum | 0.860 | 1.222 | 2.04 | 3833.1 |
| stage/main/pre_update | 0.800 | 0.965 | 2.26 | 3563.0 |
| stage/render/prepare_write_phase_buffers | 0.669 | 0.955 | 1.96 | 2979.4 |
| bigspace/total/ms | 0.604 | 1.343 | 4.06 | 2692.1 |
| stage/render/prepare_assets | 0.559 | 0.801 | 7.68 | 2491.1 |
| stage/render/prepare_bind_groups | 0.526 | 0.850 | 2.10 | 2343.5 |
| stage/render/prepare_resources | 0.468 | 0.576 | 1.05 | 2083.8 |
| render/present/ms | 0.455 | 1.394 | 2.26 | 2025.3 |
| stage/render/prepare_meshes | 0.446 | 0.578 | 4.07 | 1986.0 |
| stage/main/first | 0.409 | 0.531 | 6.23 | 1823.9 |
| controller/feed/ms | 0.349 | 0.474 | 0.93 | 1553.6 |
| stage/render/prepare_flush | 0.347 | 0.581 | 2.14 | 1548.0 |
| encode/pass:main_transparent_pass_3d/sum | 0.293 | 0.509 | 4.26 | 1306.8 |
| stage/render/prepare_batch_phases | 0.287 | 0.465 | 0.94 | 1279.8 |
| stage/render/specialize | 0.260 | 0.387 | 5.89 | 1159.6 |
| stage/main/last | 0.256 | 0.309 | 2.69 | 1141.6 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.239 | 1.047 | 1.99 | 1065.3 |
| stage/render/create_views | 0.227 | 0.319 | 0.61 | 1009.8 |
| stage/render/extract_commands | 0.213 | 0.254 | 0.51 | 946.7 |
| anim/evaluate/ms | 0.208 | 0.690 | 2.09 | 928.3 |
| stage/render/queue | 0.207 | 0.312 | 3.40 | 923.3 |
| stream/drive/ms | 0.207 | 0.344 | 1.85 | 923.0 |
| bigspace/low_precision/ms | 0.181 | 0.260 | 2.33 | 805.1 |
| stage/render/prepare_views | 0.180 | 0.185 | 4.77 | 799.9 |
| anim/evaluate_cpu/ms | 0.165 | 0.220 | 0.63 | 735.7 |
| stream/tick/ms | 0.145 | 0.215 | 0.52 | 647.7 |
| render/acquire/ms | 0.137 | 0.127 | 4.71 | 611.6 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.131 | 1.501 | 3.83 | 581.7 |
| bigspace/high_precision/ms | 0.115 | 0.151 | 2.27 | 514.0 |
| encode/pass:main_transmissive_pass_3d/sum | 0.100 | 0.162 | 0.73 | 445.0 |
| controller/move/ms | 0.097 | 0.158 | 0.57 | 430.7 |
| pipelines/compile_ms | 0.081 | 0.000 | 113.44 | 358.9 |
| controller/write/ms | 0.080 | 0.105 | 0.25 | 357.0 |
| pipelines/front_ms | 0.077 | 0.000 | 109.63 | 344.2 |
| terrain/update/ms | 0.073 | 0.302 | 1.36 | 323.2 |
| physics/step/ms | 0.065 | 0.103 | 2.33 | 290.6 |
| stage/render/prepare_collect_phase_buffers | 0.051 | 0.097 | 0.32 | 227.8 |
| stage/render/phase_sort | 0.037 | 0.059 | 0.29 | 165.2 |
| encode/resolve_diagnostics/sum | 0.037 | 0.062 | 0.71 | 164.6 |
| physics/insert/ms | 0.037 | 0.377 | 0.90 | 163.2 |
| terrain/select/ms | 0.031 | 0.260 | 0.63 | 139.7 |
| weather/map/ms | 0.028 | 0.037 | 0.19 | 123.9 |
| stage/render/cleanup | 0.025 | 0.040 | 0.43 | 111.9 |
| far/select/ms | 0.019 | 0.171 | 0.41 | 86.0 |
| encode/camera_driver_span_begin/sum | 0.012 | 0.023 | 0.15 | 54.9 |
| anim/apply/ms | 0.012 | 0.022 | 0.40 | 53.7 |
| scene/load/wanted/ms | 0.011 | 0.000 | 2.52 | 49.3 |
| encode/camera_driver_span_end/sum | 0.011 | 0.021 | 0.42 | 49.3 |
| weather/eval/ms | 0.011 | 0.015 | 0.16 | 46.9 |
| script/update/ms | 0.010 | 0.014 | 0.16 | 44.6 |
| controller/avoid/ms | 0.009 | 0.014 | 0.06 | 40.7 |
| stream/despawn/ms | 0.008 | 0.000 | 1.09 | 36.6 |
| character/finish/ms | 0.008 | 0.002 | 5.40 | 33.8 |
| script/ui/ms | 0.007 | 0.009 | 0.43 | 29.3 |
| stream/spawn/ms | 0.006 | 0.000 | 1.29 | 27.7 |
| stream/poll_models/ms | 0.006 | 0.005 | 0.52 | 25.1 |
| script/input/ms | 0.005 | 0.007 | 0.05 | 24.2 |
| stream/upload/ms | 0.004 | 0.000 | 1.17 | 19.1 |
| stream/deactivate/ms | 0.004 | 0.000 | 0.70 | 17.8 |
| pipelines/driver_ms | 0.003 | 0.000 | 3.85 | 14.7 |
| stream/assets_ready/ms | 0.002 | 0.003 | 0.08 | 10.2 |
| stream/activate/ms | 0.002 | 0.000 | 0.68 | 10.0 |
| stream/promote/ms | 0.001 | 0.002 | 0.02 | 5.9 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.07 | 4.9 |
| weather/fx/ms | 0.001 | 0.002 | 0.02 | 4.4 |
| scene/load/plan/ms | 0.001 | 0.000 | 0.56 | 3.9 |
| shapes/activate/ms | 0.001 | 0.001 | 0.01 | 3.4 |
| scene/load/chains/ms | 0.001 | 0.000 | 0.63 | 2.8 |
| stage/render/prepare | 0.001 | 0.003 | 0.04 | 2.4 |
| weather/apply/ms | 0.000 | 0.001 | 0.02 | 1.6 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.04 | 0.2 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.12 | 0.2 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.11 | 0.1 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| encode/pass:point_shadow_atlas_live_indirect/sum | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 2 | 0 |
| anim/a1/count | count | 0 | 4 | 0 |
| anim/a2/count | count | 1 | 8 | 0 |
| anim/a3/count | count | 561 | 579 | 578 |
| anim/characters/count | count | 561 | 579 | 578 |
| anim/evaluated/count | count | 20 | 33 | 20 |
| controller/movers/count | count | 20 | 23 | 20 |
| crowd/c0/count | count | 27 | 43 | 13 |
| crowd/c0/joints/count | count | 1313 | 2262 | 613 |
| crowd/c0/meshes/count | count | 362 | 646 | 155 |
| crowd/c1/count | count | 144 | 156 | 148 |
| crowd/c1/joints/count | count | 5491 | 5982 | 5583 |
| crowd/c1/meshes/count | count | 1166 | 1284 | 1186 |
| crowd/c2/count | count | 386 | 417 | 417 |
| crowd/c2/joints/count | count | 6390 | 6904 | 6904 |
| crowd/c2/meshes/count | count | 1820 | 1980 | 1980 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 200 | 250 | 238 |
| crowd/joints_extracted/count | count | 709 | 7112 | 651 |
| crowd/joints_uploaded/count | count | 4554 | 6835 | 6528 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 51.6 k | 59.8 k | 49.9 k |
| encode//max | ms | 0.43 | 11.28 | 0.49 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.15 | 0.01 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.42 | 0.01 |
| encode/finish_critical | ms | 1.11 | 11.28 | 1.03 |
| encode/pass:early prepass/max | ms | 0.85 | 11.00 | 0.80 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.86 | 2.04 | 1.03 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.09 | 0.73 | 0.09 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.27 | 4.26 | 0.24 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.29 | 1.99 | 0.17 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 1.70 | 3.83 | 1.69 |
| encode/pass:shadow_directional_light/max | ms | 0.98 | 4.05 | 0.90 |
| encode/resolve_diagnostics/max | ms | 0.03 | 0.71 | 0.03 |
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
| frame/work/ms | ms | 13.64 | 24.06 | 13.73 |
| gpu/timed/ms | ms | 12.57 | 14.84 | 13.45 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 2 | 0 |
| groundcover/scatter/us | us | 1046 | 1512 | 1002 |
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
| mesh_allocator_allocations |  meshes | 12.5 k | 13.7 k | 12.3 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 332.38 M | 332.38 M | 332.38 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d/bins | count | 152 | 387 | 379 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 317 | 587 | 515 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d_prepass/bins | count | 152 | 387 | 379 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 317 | 587 | 515 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 22 | 23 | 22 |
| phases/opaque3d/bins | count | 765 | 972 | 761 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2487 | 3541 | 2456 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 19 | 20 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 20 | 18 |
| phases/opaque3d_prepass/bins | count | 765 | 972 | 761 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2487 | 3541 | 2456 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 15 | 17 | 15 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 62 | 426 | 10 |
| phases/shadow/bins | count | 1645 | 2852 | 1110 |
| phases/shadow/instance_batches | count | 4 | 36 | 4 |
| phases/shadow/instance_draws | count | 6657 | 59.2 k | 6768 |
| phases/shadow/instance_slots | count | 49.2 k | 442.4 k | 49.2 k |
| phases/shadow/items | count | 5468 | 11.7 k | 4416 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 63 | 203 | 33 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 1 | 0 |
| physics/bodies | count | 2734 | 3334 | 2399 |
| physics/items | count | 224 | 476 | 18 |
| physics/pending | count | 0 | 193 | 0 |
| physics/terrain/chunks | count | 72 | 76 | 64 |
| pipelines/total | count | 362 | 363 | 363 |
| pipelines/waiting | count | 0 | 2 | 0 |
| precache/draw_waiting | count | 0 | 2 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 20 | 281 | 13 |
| preprocess/bind_groups_created | count | 15 | 268 | 8 |
| preprocess/bind_groups_materialize | count | 0 | 4 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 13 | 5 |
| preprocess/bind_groups_reused | count | 129 | 213 | 122 |
| process/cpu_usage | % | 25.45 | 45.09 | 33.48 |
| process/mem_usage | GiB | 3.28 | 3.59 | 3.59 |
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
| shadow_atlas/live_occ_pct | % | 23.44 | 100 | 0 |
| shadow_atlas/live_tiles | count | 12 | 49 | 0 |
| shadow_atlas/mover_draws | count | 10 | 34 | 0 |
| shadow_atlas/movers | count | 122 | 430 | 0 |
| shadow_atlas/moving_lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/blits | count | 10 | 34 | 0 |
| shadow_atlas/render/clears | count | 0 | 6 | 0 |
| shadow_atlas/render/lamps | count | 7 | 17 | 0 |
| shadow_atlas/render/live_direct | count | 10 | 34 | 0 |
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
| skin/blocks_changed/count | count | 15 | 131 | 15 |
| skin/blocks_skipped/count | count | 183 | 237 | 223 |
| skin/blocks_walked/count | count | 14 | 28 | 15 |
| skin/joint_bytes_written/bytes | bytes | 50.7 k | 810.5 k | 43.0 k |
| skin/joints_written/count | count | 792 | 12.7 k | 672 |
| skin/upload_writes/count | count | 7 | 27 | 9 |
| started_load_count |  | 6605 | 6738 | 6738 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 237 | 333 | 179 |
| statics/materials_bound | count | 237 | 333 | 179 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 1 | 0 |
| stream/assets/queue | count | 0 | 3 | 0 |
| stream/deactivate/queue | count | 0 | 2 | 0 |
| stream/despawn/queue | count | 0 | 2 | 0 |
| stream/fetch/queue | count | 0 | 4 | 0 |
| stream/latency/s | s | 0.05 | 0.09 | 0.07 |
| stream/model_queue | count | 0 | 47 | 0 |
| stream/models | count | 286 | 380 | 202 |
| stream/oldest_request/s | s | 0 | 0.31 | 0 |
| stream/page_cache/bytes | bytes | 23.68 M | 23.68 M | 23.68 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 4 | 0 |
| stream/resident_cells | count | 1128 | 1135 | 1124 |
| stream/spawn/queue | count | 0 | 1 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 32.93 | 58.19 | 37.23 |
| system/mem_usage | % | 76.89 | 77.81 | 77.81 |
| terrain/patches | count | 511 | 523 | 514 |
| textures/gpu_mib | MiB | 2120 | 2192 | 2188 |
| textures/images | count | 2672 | 2732 | 2732 |
| views/all/batch_sets | count | 120 | 479 | 66 |
| views/all/bins | count | 3614 | 4724 | 3390 |
| views/all/count | count | 19 | 61 | 5 |
| views/all/instance_batches | count | 12 | 44 | 12 |
| views/all/instance_draws | count | 20.0 k | 72.4 k | 20.3 k |
| views/all/instance_slots | count | 147.5 k | 540.7 k | 147.5 k |
| views/all/items | count | 11.1 k | 19.0 k | 10.4 k |
| views/all/pipelines | count | 109 | 243 | 77 |
| views/all/pipelines_distinct | count | 65 | 76 | 59 |
| views/all/work_items | count | 154.2 k | 554.3 k | 154.0 k |
| views/cascade/batch_sets | count | 15 | 61 | 10 |
| views/cascade/bins | count | 1551 | 2444 | 1110 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 4 | 12 | 4 |
| views/cascade/instance_draws | count | 6580 | 20.3 k | 6768 |
| views/cascade/instance_slots | count | 49.2 k | 147.5 k | 49.2 k |
| views/cascade/items | count | 5260 | 11.2 k | 4416 |
| views/cascade/pipelines | count | 40 | 57 | 33 |
| views/cascade/work_items | count | 49.5 k | 158.3 k | 49.3 k |
| views/lamp_face/batch_sets | count | 40 | 408 | 0 |
| views/lamp_face/bins | count | 89 | 563 | 0 |
| views/lamp_face/count | count | 14 | 55 | 0 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 24 | 0 |
| views/lamp_face/instance_draws | count | 0 | 39.5 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 294.9 k | 0 |
| views/lamp_face/items | count | 123 | 684 | 0 |
| views/lamp_face/pipelines | count | 21 | 158 | 0 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 77 | 295.3 k | 0 |
| views/main/batch_sets | count | 57 | 61 | 56 |
| views/main/bins | count | 2008 | 2316 | 2280 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 12.8 k | 13.5 k | 13.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5908 | 7510 | 5942 |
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
| anim/bones_written/count | count | 50.17 | 232 | 223.5 k |
| anim/events/count | count | 0.13 | 3 | 561 |
| assets/Image/added | count | 0.13 | 43 | 587 |
| assets/Image/modified | count | 0.13 | 47 | 589 |
| assets/Image/removed | count | 0.01 | 6 | 44 |
| assets/Mesh/added | count | 0.65 | 261 | 2876 |
| assets/Mesh/removed | count | 1.09 | 1226 | 4860 |
| assets/StandardMaterial/added | count | 0.11 | 35 | 473 |
| assets/StandardMaterial/modified | count | 1.78 | 23 | 7926 |
| assets/StandardMaterial/removed | count | 0.09 | 32 | 408 |
| assets/WorldAsset/added | count | 0.01 | 4 | 28 |
| assets/WorldAsset/removed | count | 0.02 | 8 | 86 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.04 | 13 | 164 |
| character/finish/uploads | count | 0.01 | 7 | 35 |
| draws/skipped_late | count | 0.00 | 1 | 6 |
| ecs/entities_delta | count | 0.40 | 1029 | 1791 |
| encode//count | count | 31.24 | 33 | 139.2 k |
| encode/bind_walk/init_textures | count | 10.7 k | 34.4 k | 47.81 M |
| encode/bind_walk/init_textures_skipped | count | 50.4 k | 94.4 k | 224.62 M |
| encode/bind_walk/inits | count | 579 | 868 | 2.58 M |
| encode/bind_walk/inits_skipped | count | 167 | 261 | 742.5 k |
| encode/bind_walk/merge_textures | count | 10.7 k | 34.3 k | 47.48 M |
| encode/bind_walk/merge_textures_skipped | count | 15.6 k | 55.2 k | 69.46 M |
| encode/bind_walk/merges | count | 114 | 159 | 507.7 k |
| encode/bind_walk/merges_skipped | count | 151 | 254 | 674.4 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 4455 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 4455 |
| encode/pass:early prepass/count | count | 1 | 1 | 4455 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 4455 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 4455 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 4455 |
| encode/pass:point_shadow_atlas_live_indirect/count | count | 0 | 0 | 0 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.50 | 1 | 2245 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.08 | 1 | 335 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 4455 |
| encode/queue/command_buffers | count | 41.88 | 45 | 186.6 k |
| encode/queue/submits | count | 2.06 | 4 | 9168 |
| encode/queue/write_buffer/bytes | bytes | 2.51 M | 5.10 M | 11.17 G |
| encode/queue/write_buffer/calls | count | 276 | 452 | 1.23 M |
| encode/queue/write_buffer_with/bytes | bytes | 159.9 k | 1.29 M | 712.56 M |
| encode/queue/write_buffer_with/calls | count | 10.92 | 792 | 48.6 k |
| encode/queue/write_texture/bytes | bytes | 48.9 k | 8.39 M | 217.65 M |
| encode/queue/write_texture/calls | count | 1.21 | 43 | 5382 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 4455 |
| physics/inserts | count | 0.51 | 117 | 2292 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.53 | 145 | 2372 |
| physics/steps | count | 0.88 | 2 | 3939 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0.00 | 1 | 2 |
| pipelines/created | count | 0.00 | 2 | 6 |
| precache/hit | count | 0.00 | 1 | 3 |
| precache/missed | count | 0.00 | 2 | 6 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.05 | 21 | 219 |
| stream/deactivate/items | count | 0.05 | 20 | 223 |
| stream/despawn/items | count | 0.05 | 5 | 222 |
| stream/fetch/items | count | 0.02 | 3 | 83 |
| stream/spawn/items | count | 0.08 | 27 | 351 |
| stream/upload/bytes | bytes | 7599 | 2.83 M | 33.85 M |
| stream/upload/items | count | 0.01 | 2 | 57 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 1 | 1 | 4455 |
| surface/deform_casters | count | 19.82 | 48 | 88.3 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 27 |
| surface/shelter_redraws | count | 0.01 | 1 | 51 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 1666 | 573.4 k | 7.42 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 36.8 ms; slowest 22, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.89 | 2894.1 | main/busy/ms 2839, stage/main/post_update 2672, stage/main/update 114, surface/advance_cpu_ms 77.11, stage/main/pre_update 48.63, stage/main/first 1.68, stage/main/last 1.15, surface/cell_upload_ms 0.71, stage/main/fixed_main_loop 0.52, stream/drive/ms 0.31, weather/map/ms 0.14, bigspace/total/ms 0.09 |
| warm-up | 3.64 | 744.1 | main/busy/ms 2895, stage/main/post_update 2703, render/thread/ms 676, render/busy/ms 566, stage/render/prepare_assets 486, stage/main/update 120, stage/render/prepare_views 108, render/acquire/ms 107, surface/advance_cpu_ms 77.11, stage/render/create_views 53.80, stage/main/pre_update 51.02, stage/main/fixed_main_loop 15.42 |
| warm-up | 3.72 | 78.8 | render/thread/ms 752, render/busy/ms 580, stage/render/prepare_assets 488, main/busy/ms 131, stage/render/prepare_views 108, render/acquire/ms 108, pipelines/compile_ms 91.10, stage/render/render 78.46, render/present/ms 64.41, stage/render/create_views 54.10, stage/main/post_update 47.92, pipelines/driver_ms 46.04 |
| warm-up | 3.76 | 45.0 | pipelines/compile_ms 246, pipelines/front_ms 146, render/thread/ms 119, main/busy/ms 114, pipelines/driver_ms 100, stage/render/render 81.45, render/present/ms 62.70, render/busy/ms 54.84, stage/main/last 48.73, stage/main/post_update 30.86, terrain/update/ms 30.23, stage/render/prepare_assets 20.36 |
| warm-up | 3.86 | 94.9 | pipelines/wait_ms 2420, pipelines/compile_ms 934, pipelines/front_ms 791, pipelines/driver_ms 143, render/thread/ms 136, render/busy/ms 133, main/busy/ms 121, stage/main/post_update 64.26, stage/render/prepare_assets 40.53, stage/render/prepare_resources 38.18, stage/render/prepare_flush 23.26, stage/main/fixed_main_loop 20.06 |
| warm-up | 4.01 | 149.5 | pipelines/wait_ms 11.4 k, pipelines/compile_ms 2895, pipelines/front_ms 2679, render/thread/ms 220, render/busy/ms 219, pipelines/driver_ms 217, main/busy/ms 210, stage/render/prepare_resources 76.94, stage/main/update 71.16, stage/main/post_update 61.11, stage/render/prepare_assets 54.49, stage/render/prepare_write_phase_buffers 43.04 |
| warm-up | 4.10 | 93.8 | pipelines/wait_ms 9775, pipelines/compile_ms 3330, pipelines/front_ms 3136, render/thread/ms 217, render/busy/ms 215, pipelines/driver_ms 193, main/busy/ms 155, stage/render/prepare_assets 96.88, stage/main/update 73.55, stage/render/prepare_write_phase_buffers 43.42, stage/render/prepare_resources 42.32, stage/main/pre_update 34.25 |
| warm-up | 4.15 | 49.0 | pipelines/compile_ms 1294, pipelines/front_ms 1221, pipelines/wait_ms 778, render/thread/ms 136, render/busy/ms 134, stage/render/prepare_assets 90.85, pipelines/driver_ms 73.01, main/busy/ms 57.19, stage/render/render 34.69, render/graph/ms 32.82, stage/render/camera_driver 23.61, encode//sum 22.38 |
| warm-up | 4.21 | 56.2 | pipelines/compile_ms 424, pipelines/front_ms 359, render/thread/ms 102, render/busy/ms 98.37, pipelines/driver_ms 64.49, stage/render/render 52.60, main/busy/ms 52.40, pipelines/wait_ms 52.27, render/graph/ms 49.64, stage/render/graph_submit 39.61, encode/submit 35.52, stage/render/prepare_assets 29.21 |
| warm-up | 4.24 | 37.9 | pipelines/compile_ms 568, pipelines/front_ms 504, render/thread/ms 88.61, render/busy/ms 85.83, pipelines/wait_ms 83.41, pipelines/driver_ms 64.50, main/busy/ms 57.10, stage/render/render 44.79, render/graph/ms 42.18, stage/render/graph_submit 39.03, encode/submit 33.81, stage/main/post_update 23.53 |
| warm-up | 4.59 | 37.4 | pipelines/compile_ms 1085, pipelines/front_ms 1042, render/thread/ms 69.69, render/busy/ms 67.84, main/busy/ms 59.59, pipelines/driver_ms 42.83, stage/render/prepare_assets 41.22, stage/main/update 25.94, stage/main/post_update 17.49, stage/render/render 13.66, render/graph/ms 11.82, encode//sum 9.61 |
| warm-up | 4.66 | 71.4 | pipelines/compile_ms 500, pipelines/front_ms 483, main/busy/ms 110, render/thread/ms 101, render/busy/ms 97.36, stage/main/update 50.24, stage/main/post_update 41.46, stage/render/prepare_assets 34.41, stage/render/render 31.54, render/graph/ms 27.89, pipelines/driver_ms 17.37, stage/render/prepare_flush 15.05 |
| warm-up | 4.74 | 77.9 | pipelines/compile_ms 1119, pipelines/front_ms 1080, render/thread/ms 136, render/busy/ms 133, main/busy/ms 97.06, pipelines/wait_ms 47.63, stage/render/render 46.12, stage/render/prepare_assets 43.50, stage/main/update 42.88, render/graph/ms 42.70, pipelines/driver_ms 38.45, stage/main/post_update 35.36 |
| warm-up | 4.80 | 53.4 | pipelines/compile_ms 1670, pipelines/front_ms 1612, pipelines/wait_ms 156, render/thread/ms 121, render/busy/ms 119, main/busy/ms 71.43, pipelines/driver_ms 58.68, stage/render/render 42.34, render/graph/ms 40.35, stage/render/prepare_assets 39.54, stage/render/graph_submit 26.23, stage/main/update 25.07 |
| warm-up | 4.86 | 62.1 | pipelines/compile_ms 1073, pipelines/front_ms 1034, pipelines/wait_ms 113, render/thread/ms 109, render/busy/ms 107, main/busy/ms 96.41, pipelines/driver_ms 38.21, stage/main/post_update 35.57, stage/render/prepare_assets 34.26, stage/main/update 34.15, stage/render/render 27.36, render/graph/ms 25.54 |
| warm-up | 4.91 | 53.2 | pipelines/compile_ms 1001, pipelines/front_ms 972, main/busy/ms 119, render/thread/ms 105, render/busy/ms 104, stage/main/update 46.66, stage/render/prepare_assets 44.66, pipelines/wait_ms 41.42, stage/main/post_update 33.75, pipelines/driver_ms 28.19, stage/main/fixed_main_loop 20.24, stage/render/render 12.89 |
| warm-up | 5.00 | 85.3 | pipelines/compile_ms 1792, pipelines/front_ms 1744, render/thread/ms 110, render/busy/ms 109, main/busy/ms 107, pipelines/wait_ms 96.20, pipelines/driver_ms 47.67, stage/render/prepare_assets 43.68, stage/main/update 38.80, stage/main/post_update 29.19, stage/main/fixed_main_loop 20.84, stage/render/prepare_resources 20.24 |
| warm-up | 5.04 | 48.3 | pipelines/compile_ms 1538, pipelines/front_ms 1498, render/thread/ms 110, render/busy/ms 108, main/busy/ms 84.82, pipelines/wait_ms 61.47, pipelines/driver_ms 39.60, stage/render/prepare_assets 33.26, stage/main/update 27.87, stage/main/post_update 27.04, stage/render/render 22.26, render/graph/ms 20.66 |
| warm-up | 5.10 | 53.2 | pipelines/compile_ms 1434, pipelines/front_ms 1399, render/thread/ms 97.63, render/busy/ms 96.07, main/busy/ms 95.73, pipelines/wait_ms 55.01, stage/main/update 45.58, pipelines/driver_ms 35.02, stage/render/prepare_assets 29.19, stage/render/render 26.20, stage/main/post_update 25.50, render/graph/ms 24.67 |
| warm-up | 5.13 | 37.4 | pipelines/compile_ms 1190, pipelines/front_ms 1156, render/thread/ms 86.84, main/busy/ms 86.44, render/busy/ms 85.33, pipelines/wait_ms 52.25, stage/main/update 50.15, stage/render/prepare_assets 35.14, pipelines/driver_ms 33.72, stage/main/post_update 19.74, stage/render/render 17.22, render/graph/ms 15.66 |
| warm-up | 5.54 | 52.0 | pipelines/compile_ms 392, pipelines/front_ms 382, render/thread/ms 63.72, render/busy/ms 62.34, main/busy/ms 44.47, stage/main/post_update 17.86, stage/render/prepare_resources 13.85, stage/render/render 12.14, render/graph/ms 10.69, stage/render/prepare_assets 10.43, pipelines/driver_ms 10.07, stage/render/prepare_flush 10.01 |
| warm-up | 5.58 | 41.1 | pipelines/compile_ms 595, pipelines/front_ms 583, render/thread/ms 87.36, render/busy/ms 85.95, main/busy/ms 58.76, stage/render/prepare_resources 29.13, stage/main/post_update 20.70, stage/main/fixed_main_loop 18.25, pipelines/driver_ms 12.28, stage/render/render 12.22, stage/render/prepare_assets 12.02, render/graph/ms 10.72 |

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora_walk.json --set texture.stream.enabled=true --resolution 2560x1440 --bench-out target/perf\texstream_ab\balmora_walk@2560x1440_arm=stream-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 2%
- during the run: other processes 7% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1449 pmon samples)
- focus: clean
- nvidia-smi over the window (251 samples): GPU load **89%** (min 65%) · 2625 MHz (min 2625) · memory 8101 MHz · 81.0 W · 70 °C (max 76) · VRAM 6835 MiB · throttled 100% of samples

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
