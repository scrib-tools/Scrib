# `exterior_balmora_walk`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: DIRTY: window unfocused 66 of 3926 measured frames (1.7%), hidden 0 (0.0%) · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.stream.enabled=on (command line: --set); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 3926 frames over 65.7 s · **median 16.18 ms (62 fps)** · mean 16.72 · p95 23.00 · p99 41.97 (1% low 24 fps) · worst 79.55 ms · 146 spikes over 1.5× median · 108.7 stutters/min (work 88.6/min)
- warm-up: 391 frames over 24.7 s, worst 4395.7 ms
- hitches (> 40.4 ms): **54** measured, 153 in warm-up
- timed GPU passes: 9.94 ms of a 16.72 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 16.18 ms, limit 11 ms
- **FAIL** frame_ms: 119 stutters (> 1.5x moving median of 60) in 1.09 min = 108.74/min, limit 1/min
- **FAIL** worst frame 79.55 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 2.473 | 2.860 | 3.903 | 0.86 | 0.081 |
| dlss_super_resolution | 1.803 | 2.086 | 2.125 | 0.86 | 0.194 |
| sun_visibility | 1.051 | 1.215 | 1.290 | 0.86 | 0.008 |
| water_caustics | 0.566 | 0.655 | 0.725 | 0.86 | 0.017 |
| early prepass | 0.506 | 0.586 | 0.815 | 0.86 | 0.095 |
| water_velocity | 0.351 | 0.406 | 0.453 | 0.86 | 0.002 |
| atmosphere_luts | 0.291 | 0.337 | 0.355 | 0.86 | 0.004 |
| ssao | 0.276 | 0.319 | 0.323 | 0.86 | 0.009 |
| bloom | 0.275 | 0.318 | 0.324 | 0.86 | 0.072 |
| atmos_froxel_inject | 0.265 | 0.306 | 0.308 | 0.86 | 0.002 |
| clouds_trace | 0.206 | 0.238 | 0.393 | 0.86 | 0.001 |
| water_sspr | 0.176 | 0.203 | 0.205 | 0.86 | 0.003 |
| clouds_composite | 0.168 | 0.194 | 0.199 | 0.86 | 0.002 |
| point_shadow_atlas | 0.162 | 0.313 | 0.868 | 0.52 | 0.228 |
| water_fft | 0.119 | 0.138 | 0.141 | 0.86 | 0.003 |
| uniform_allocation | 0.113 | 0.131 | 0.188 | 0.86 | 0.028 |
| main_transmissive_pass_3d | 0.111 | 0.128 | 0.351 | 0.86 | 0.010 |
| upscaling | 0.105 | 0.122 | 0.129 | 0.86 | 0.005 |
| render_sky | 0.091 | 0.105 | 0.109 | 0.86 | 0.002 |
| bin_unpacking | 0.088 | 0.102 | 0.146 | 0.86 | 0.022 |
| gpu_instance_materialization | 0.079 | 0.091 | 0.096 | 0.86 | 0.005 |
| tonemapping | 0.074 | 0.085 | 0.089 | 0.86 | 0.004 |
| clouds_resolve | 0.071 | 0.082 | 0.083 | 0.86 | 0.002 |
| surface_trail | 0.067 | 0.078 | 0.083 | 0.86 | 0.003 |
| early_mesh_preprocessing | 0.058 | 0.067 | 0.102 | 0.86 | 0.006 |
| clustering | 0.056 | 0.065 | 0.068 | 0.86 | 0.022 |
| water_snapshot | 0.040 | 0.046 | 0.051 | 0.86 | 0.002 |
| lightprobe_irradiance_map | 0.037 | 0.414 | 0.415 | 0.09 | 0.001 |
| surface_exposure | 0.033 | 0.038 | 0.040 | 0.86 | 0.001 |
| surface_exposure_far | 0.029 | 0.036 | 0.042 | 0.79 | 0.002 |
| clouds_shadow | 0.028 | 0.032 | 0.035 | 0.86 | 0.004 |
| atmos_froxel_integrate | 0.026 | 0.030 | 0.031 | 0.86 | 0.001 |
| range_unpacking | 0.023 | 0.026 | 0.037 | 0.86 | 0.004 |
| per_view_shadow_pass | 0.022 | 0.025 | 0.044 | 0.86 | 0.008 |
| point_shadow_atlas/early_mesh_preprocessing | 0.021 | 0.040 | 0.085 | 0.52 | 0.012 |
| night_sky | 0.020 | 0.024 | 0.057 | 0.86 | 0.002 |
| lightprobe_radiance_map | 0.019 | 0.218 | 0.228 | 0.09 | 0.005 |
| water_mips | 0.019 | 0.022 | 0.023 | 0.86 | 0.003 |
| main_transparent_pass_3d | 0.013 | 0.015 | 0.032 | 0.86 | 0.184 |
| clouds_fog_light | 0.010 | 0.012 | 0.012 | 0.86 | 0.002 |
| atmosphere_environment | 0.009 | 0.010 | 0.011 | 0.86 | 0.003 |
| sparse buffer updates | 0.006 | 0.007 | 0.008 | 0.86 | 0.004 |
| point_shadow_atlas/uniform_allocation | 0.005 | 0.010 | 0.036 | 0.52 | 0.004 |
| point_shadow_atlas/range_unpacking | 0.005 | 0.009 | 0.025 | 0.52 | 0.003 |
| point_shadow_atlas/bin_unpacking | 0.005 | 0.009 | 0.025 | 0.52 | 0.003 |
| lightprobe_copy | 0.001 | 0.013 | 0.013 | 0.09 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.09 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.010 | 0.011 | 0.09 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.001 | 0.86 | 0.003 |
| blas_build | 0.000 | 0.001 | 0.002 | 0.03 | 0.006 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 15.245 | 19.457 | 50.33 | 59851.0 |
| pipelines/compile_ms | 12.385 | 0.000 | 2348.34 | 48622.1 |
| render/thread/ms | 11.270 | 14.914 | 71.42 | 44244.5 |
| render/busy/ms | 10.686 | 14.341 | 35.01 | 41952.3 |
| pipelines/driver_ms | 10.155 | 0.000 | 2236.72 | 39870.2 |
| stage/main/post_update | 8.601 | 10.459 | 16.01 | 33769.0 |
| stage/render/render | 6.172 | 8.407 | 66.74 | 24232.9 |
| render/graph/ms | 5.535 | 7.690 | 17.15 | 21729.9 |
| encode//sum | 4.259 | 5.306 | 12.43 | 16719.6 |
| stage/render/graph_submit | 4.032 | 5.953 | 15.13 | 15829.8 |
| stage/main/update | 2.637 | 3.612 | 32.34 | 10354.4 |
| encode/submit | 2.405 | 3.719 | 6.95 | 9442.7 |
| pipelines/front_ms | 2.229 | 0.000 | 171.03 | 8752.0 |
| stage/main/fixed_main_loop | 2.193 | 3.904 | 11.66 | 8608.3 |
| encode/finish_wall | 1.701 | 2.848 | 12.57 | 6678.0 |
| stage/render/camera_driver | 1.421 | 1.872 | 4.05 | 5577.6 |
| encode/pass:shadow_directional_light/sum | 1.168 | 1.944 | 3.37 | 4587.2 |
| encode/pass:early prepass/sum | 0.949 | 1.303 | 2.29 | 3726.8 |
| encode/pass:main_opaque_pass_3d/sum | 0.933 | 1.304 | 2.19 | 3664.3 |
| stage/main/pre_update | 0.892 | 1.172 | 2.35 | 3502.0 |
| stage/render/prepare_write_phase_buffers | 0.863 | 1.271 | 2.34 | 3386.6 |
| stage/render/prepare_assets | 0.668 | 1.091 | 5.71 | 2622.1 |
| bigspace/total/ms | 0.661 | 1.471 | 2.91 | 2595.7 |
| stage/render/prepare_bind_groups | 0.603 | 1.019 | 2.41 | 2369.1 |
| stage/render/prepare_resources | 0.546 | 0.718 | 1.30 | 2145.4 |
| stage/render/prepare_meshes | 0.495 | 0.672 | 4.22 | 1942.7 |
| render/present/ms | 0.473 | 0.816 | 61.81 | 1855.2 |
| stage/main/first | 0.440 | 0.607 | 7.97 | 1726.7 |
| stage/render/prepare_flush | 0.384 | 0.623 | 26.22 | 1507.9 |
| controller/feed/ms | 0.383 | 0.535 | 1.03 | 1502.2 |
| stage/render/specialize | 0.374 | 0.585 | 6.05 | 1469.4 |
| stage/render/prepare_batch_phases | 0.325 | 0.564 | 1.36 | 1275.9 |
| encode/pass:main_transparent_pass_3d/sum | 0.312 | 0.474 | 1.23 | 1223.9 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.283 | 1.166 | 1.68 | 1110.3 |
| stage/main/last | 0.275 | 0.338 | 4.09 | 1078.7 |
| anim/evaluate/ms | 0.263 | 0.977 | 3.32 | 1032.9 |
| stage/render/create_views | 0.252 | 0.382 | 1.01 | 988.6 |
| stage/render/queue | 0.243 | 0.380 | 3.69 | 952.2 |
| stage/render/extract_commands | 0.231 | 0.297 | 0.60 | 906.4 |
| stream/drive/ms | 0.227 | 0.452 | 2.15 | 891.9 |
| bigspace/low_precision/ms | 0.198 | 0.306 | 2.44 | 779.2 |
| anim/evaluate_cpu/ms | 0.179 | 0.261 | 0.95 | 700.9 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.178 | 1.831 | 7.16 | 700.7 |
| stage/render/prepare_views | 0.156 | 0.196 | 12.24 | 614.2 |
| stream/tick/ms | 0.155 | 0.257 | 0.67 | 608.6 |
| bigspace/high_precision/ms | 0.137 | 0.235 | 2.45 | 536.6 |
| controller/move/ms | 0.118 | 0.220 | 0.57 | 463.4 |
| render/acquire/ms | 0.111 | 0.134 | 12.12 | 436.9 |
| encode/pass:main_transmissive_pass_3d/sum | 0.109 | 0.177 | 0.90 | 429.5 |
| controller/write/ms | 0.082 | 0.114 | 0.36 | 322.7 |
| terrain/update/ms | 0.080 | 0.323 | 1.78 | 314.5 |
| physics/step/ms | 0.080 | 0.156 | 0.72 | 314.3 |
| stage/render/prepare_collect_phase_buffers | 0.060 | 0.110 | 0.44 | 237.4 |
| physics/insert/ms | 0.050 | 0.416 | 1.11 | 196.6 |
| encode/resolve_diagnostics/sum | 0.038 | 0.054 | 0.44 | 150.8 |
| terrain/select/ms | 0.037 | 0.277 | 0.66 | 144.2 |
| stage/render/phase_sort | 0.035 | 0.058 | 0.20 | 138.0 |
| weather/map/ms | 0.030 | 0.040 | 0.51 | 118.1 |
| stage/render/cleanup | 0.026 | 0.044 | 0.38 | 103.7 |
| far/select/ms | 0.024 | 0.190 | 0.50 | 92.5 |
| scene/load/wanted/ms | 0.015 | 0.000 | 2.78 | 59.9 |
| anim/apply/ms | 0.014 | 0.026 | 0.36 | 54.5 |
| encode/camera_driver_span_begin/sum | 0.013 | 0.023 | 0.50 | 51.5 |
| encode/camera_driver_span_end/sum | 0.011 | 0.022 | 0.23 | 45.0 |
| weather/eval/ms | 0.011 | 0.015 | 0.17 | 43.7 |
| script/update/ms | 0.011 | 0.015 | 0.11 | 42.2 |
| controller/avoid/ms | 0.011 | 0.021 | 0.10 | 41.9 |
| stream/despawn/ms | 0.010 | 0.000 | 1.30 | 39.6 |
| character/finish/ms | 0.009 | 0.002 | 2.57 | 36.3 |
| stream/spawn/ms | 0.008 | 0.000 | 1.18 | 31.8 |
| script/ui/ms | 0.007 | 0.010 | 0.21 | 25.5 |
| stream/poll_models/ms | 0.006 | 0.006 | 0.71 | 24.5 |
| script/input/ms | 0.006 | 0.008 | 0.09 | 23.9 |
| stream/upload/ms | 0.005 | 0.000 | 1.26 | 21.0 |
| stream/deactivate/ms | 0.005 | 0.000 | 0.88 | 19.4 |
| stream/activate/ms | 0.003 | 0.000 | 1.08 | 12.3 |
| stream/assets_ready/ms | 0.003 | 0.003 | 0.19 | 9.9 |
| stream/promote/ms | 0.001 | 0.002 | 0.03 | 5.7 |
| stream/poll_fetches/ms | 0.001 | 0.002 | 0.07 | 5.1 |
| scene/load/chains/ms | 0.001 | 0.000 | 0.77 | 4.5 |
| scene/load/plan/ms | 0.001 | 0.000 | 0.60 | 4.4 |
| weather/fx/ms | 0.001 | 0.002 | 0.02 | 4.1 |
| shapes/activate/ms | 0.001 | 0.001 | 0.03 | 3.1 |
| pipelines/wait_ms | 0.001 | 0.000 | 1.13 | 3.0 |
| stage/render/prepare | 0.001 | 0.003 | 0.03 | 2.5 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 1.5 |
| surface/cell_upload_ms | 0.000 | 0.000 | 0.05 | 0.2 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.08 | 0.1 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| surface/advance_cpu_ms | 0.000 | 0.000 | 0.00 | 0.0 |

## Gauges (counts, sizes)

| gauge | unit | median | max | last |
|---|---|---:|---:|---:|
| anim/a0/count | count | 0 | 2 | 0 |
| anim/a1/count | count | 1 | 3 | 0 |
| anim/a2/count | count | 1 | 7 | 0 |
| anim/a3/count | count | 561 | 579 | 578 |
| anim/characters/count | count | 562 | 579 | 578 |
| anim/evaluated/count | count | 19 | 31 | 15 |
| controller/movers/count | count | 19 | 22 | 15 |
| crowd/c0/count | count | 26 | 43 | 13 |
| crowd/c0/joints/count | count | 1249 | 2262 | 594 |
| crowd/c0/meshes/count | count | 343 | 646 | 150 |
| crowd/c1/count | count | 146 | 157 | 148 |
| crowd/c1/joints/count | count | 5539 | 6038 | 5602 |
| crowd/c1/meshes/count | count | 1166 | 1324 | 1191 |
| crowd/c2/count | count | 386 | 417 | 417 |
| crowd/c2/joints/count | count | 6398 | 6904 | 6904 |
| crowd/c2/meshes/count | count | 1820 | 1980 | 1980 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 201 | 250 | 238 |
| crowd/joints_extracted/count | count | 724 | 5060 | 357 |
| crowd/joints_uploaded/count | count | 4583 | 6835 | 6528 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 51.3 k | 59.8 k | 49.9 k |
| encode//max | ms | 0.49 | 1.82 | 0.62 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.50 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.23 | 0.02 |
| encode/finish_critical | ms | 1.22 | 7.16 | 1.38 |
| encode/pass:early prepass/max | ms | 0.94 | 1.83 | 1.18 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.93 | 1.84 | 0.73 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.10 | 0.90 | 0.08 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.30 | 1.23 | 0.30 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.37 | 1.68 | 0.24 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 2.01 | 7.16 | 1.98 |
| encode/pass:shadow_directional_light/max | ms | 1.08 | 3.37 | 1.38 |
| encode/resolve_diagnostics/max | ms | 0.04 | 0.44 | 0.05 |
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
| frame/work/ms | ms | 14.46 | 50.33 | 13.60 |
| gpu/timed/ms | ms | 12.58 | 18.81 | 13.60 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 2 | 0 |
| groundcover/scatter/us | us | 1058 | 1532 | 986 |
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
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 303.0 k | 303.0 k | 303.0 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 12.5 k | 13.7 k | 12.3 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 332.38 M | 332.38 M | 332.38 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d/bins | count | 157 | 387 | 379 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 336 | 587 | 515 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 8 |
| phases/alpha_mask3d_prepass/bins | count | 157 | 387 | 379 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 663 | 713 | 713 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 336 | 587 | 515 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 5 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 21 | 22 | 22 |
| phases/opaque3d/bins | count | 762 | 971 | 761 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2485 | 3524 | 2454 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 18 | 19 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 19 | 18 |
| phases/opaque3d_prepass/bins | count | 762 | 971 | 761 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5760 | 6055 | 6055 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2485 | 3524 | 2454 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 15 | 16 | 15 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 60 | 414 | 10 |
| phases/shadow/bins | count | 1640 | 2799 | 1080 |
| phases/shadow/instance_batches | count | 4 | 36 | 4 |
| phases/shadow/instance_draws | count | 6657 | 59.2 k | 6768 |
| phases/shadow/instance_slots | count | 49.2 k | 442.4 k | 49.2 k |
| phases/shadow/items | count | 5437 | 11.8 k | 4386 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 63 | 208 | 32 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 1 | 0 |
| physics/bodies | count | 2692 | 3333 | 2394 |
| physics/items | count | 219 | 476 | 18 |
| physics/pending | count | 0 | 243 | 0 |
| physics/terrain/chunks | count | 72 | 76 | 64 |
| pipelines/total | count | 329 | 358 | 358 |
| pipelines/waiting | count | 1 | 3 | 0 |
| precache/draw_waiting | count | 0 | 2 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 1 | 1 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 21 | 68 | 0 |
| preprocess/bind_groups | count | 21 | 183 | 15 |
| preprocess/bind_groups_created | count | 16 | 170 | 10 |
| preprocess/bind_groups_materialize | count | 0 | 4 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 13 | 5 |
| preprocess/bind_groups_reused | count | 125 | 209 | 120 |
| process/cpu_usage | % | 27.46 | 47.77 | 27.52 |
| process/mem_usage | GiB | 3.41 | 3.58 | 3.58 |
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
| shadow_atlas/alloc_failures | count | 60 | 60 | 60 |
| shadow_atlas/captures | count | 0 | 6 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 7 | 17 | 0 |
| shadow_atlas/lamps_1024 | count | 4 | 7 | 0 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 2 | 0 |
| shadow_atlas/lamps_512 | count | 4 | 13 | 0 |
| shadow_atlas/live_occ_pct | % | 23.44 | 100 | 0 |
| shadow_atlas/live_tiles | count | 11 | 46 | 0 |
| shadow_atlas/mover_draws | count | 9 | 35 | 0 |
| shadow_atlas/movers | count | 130 | 446 | 0 |
| shadow_atlas/moving_lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/blits | count | 9 | 35 | 0 |
| shadow_atlas/render/clears | count | 0 | 6 | 0 |
| shadow_atlas/render/lamps | count | 7 | 17 | 0 |
| shadow_atlas/render/live_direct | count | 9 | 35 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 0 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 6 | 0 |
| shadow_atlas/render/views | count | 13 | 61 | 0 |
| shadow_atlas/resizes | count | 22 | 29 | 29 |
| shadow_atlas/static_occ_pct | % | 42.19 | 82.03 | 0 |
| shadow_atlas/static_tiles | count | 42 | 108 | 0 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 13 | 61 | 0 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 15 | 96 | 8 |
| skin/blocks_skipped/count | count | 184 | 242 | 230 |
| skin/blocks_walked/count | count | 15 | 30 | 8 |
| skin/joint_bytes_written/bytes | bytes | 50.9 k | 807.7 k | 31.7 k |
| skin/joints_written/count | count | 796 | 12.6 k | 496 |
| skin/upload_writes/count | count | 8 | 33 | 6 |
| started_load_count |  | 6609 | 6740 | 6740 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 236 | 333 | 179 |
| statics/materials_bound | count | 236 | 333 | 179 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 1 | 0 |
| stream/assets/queue | count | 0 | 3 | 0 |
| stream/deactivate/queue | count | 0 | 1 | 0 |
| stream/despawn/queue | count | 0 | 2 | 0 |
| stream/fetch/queue | count | 0 | 4 | 0 |
| stream/latency/s | s | 0.07 | 0.19 | 0.11 |
| stream/model_queue | count | 0 | 47 | 0 |
| stream/models | count | 286 | 380 | 202 |
| stream/oldest_request/s | s | 0 | 0.52 | 0 |
| stream/page_cache/bytes | bytes | 23.68 M | 23.68 M | 23.68 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 4 | 0 |
| stream/resident_cells | count | 1128 | 1135 | 1124 |
| stream/spawn/queue | count | 0 | 2 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 40.35 | 89.34 | 36.02 |
| system/mem_usage | % | 77.22 | 77.54 | 77.54 |
| terrain/patches | count | 511 | 523 | 514 |
| textures/gpu_mib | MiB | 2120 | 2187 | 2187 |
| textures/images | count | 2672 | 2727 | 2727 |
| views/all/batch_sets | count | 116 | 464 | 66 |
| views/all/bins | count | 3576 | 4791 | 3360 |
| views/all/count | count | 18 | 66 | 5 |
| views/all/instance_batches | count | 12 | 44 | 12 |
| views/all/instance_draws | count | 20.0 k | 72.4 k | 20.3 k |
| views/all/instance_slots | count | 147.5 k | 540.7 k | 147.5 k |
| views/all/items | count | 11.1 k | 18.9 k | 10.3 k |
| views/all/pipelines | count | 108 | 250 | 76 |
| views/all/pipelines_distinct | count | 64 | 74 | 59 |
| views/all/work_items | count | 154.2 k | 554.7 k | 154.0 k |
| views/cascade/batch_sets | count | 15 | 63 | 10 |
| views/cascade/bins | count | 1551 | 2553 | 1080 |
| views/cascade/count | count | 4 | 8 | 4 |
| views/cascade/instance_batches | count | 4 | 12 | 4 |
| views/cascade/instance_draws | count | 6580 | 20.3 k | 6768 |
| views/cascade/instance_slots | count | 49.2 k | 147.5 k | 49.2 k |
| views/cascade/items | count | 5254 | 11.4 k | 4386 |
| views/cascade/pipelines | count | 41 | 56 | 32 |
| views/cascade/work_items | count | 49.5 k | 158.5 k | 49.3 k |
| views/lamp_face/batch_sets | count | 37 | 361 | 0 |
| views/lamp_face/bins | count | 66 | 552 | 0 |
| views/lamp_face/count | count | 13 | 61 | 0 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 24 | 0 |
| views/lamp_face/instance_draws | count | 0 | 39.5 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 294.9 k | 0 |
| views/lamp_face/items | count | 102 | 674 | 0 |
| views/lamp_face/pipelines | count | 21 | 164 | 0 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 75 | 295.4 k | 0 |
| views/main/batch_sets | count | 56 | 59 | 56 |
| views/main/bins | count | 2012 | 2316 | 2280 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 12.8 k | 13.5 k | 13.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5912 | 7474 | 5938 |
| views/main/pipelines | count | 45 | 47 | 44 |
| views/main/work_items | count | 104.5 k | 106.0 k | 104.7 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 20.9 k | 27.0 k | 19.1 k |
| world/point_lights | count | 286 | 353 | 289 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 55.50 | 242 | 217.9 k |
| anim/events/count | count | 0.16 | 3 | 620 |
| assets/Image/added | count | 0.15 | 16 | 587 |
| assets/Image/modified | count | 0.15 | 44 | 575 |
| assets/Image/removed | count | 0.01 | 6 | 44 |
| assets/Mesh/added | count | 0.73 | 95 | 2876 |
| assets/Mesh/removed | count | 1.24 | 1226 | 4860 |
| assets/StandardMaterial/added | count | 0.12 | 26 | 473 |
| assets/StandardMaterial/modified | count | 2.01 | 23 | 7874 |
| assets/StandardMaterial/removed | count | 0.10 | 38 | 408 |
| assets/WorldAsset/added | count | 0.01 | 4 | 28 |
| assets/WorldAsset/removed | count | 0.02 | 8 | 86 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0.04 | 12 | 164 |
| character/finish/uploads | count | 0.01 | 3 | 35 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | 0.46 | 958 | 1791 |
| encode//count | count | 31.24 | 62 | 122.7 k |
| encode/bind_walk/init_textures | count | 11.0 k | 34.4 k | 43.11 M |
| encode/bind_walk/init_textures_skipped | count | 53.2 k | 113.0 k | 208.95 M |
| encode/bind_walk/inits | count | 584 | 991 | 2.29 M |
| encode/bind_walk/inits_skipped | count | 170 | 299 | 665.5 k |
| encode/bind_walk/merge_textures | count | 10.9 k | 34.3 k | 42.82 M |
| encode/bind_walk/merge_textures_skipped | count | 14.8 k | 49.2 k | 57.97 M |
| encode/bind_walk/merges | count | 114 | 231 | 449.3 k |
| encode/bind_walk/merges_skipped | count | 154 | 235 | 603.9 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 3926 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 3926 |
| encode/pass:early prepass/count | count | 1 | 2 | 3926 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 3926 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 3926 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 3926 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.48 | 2 | 1868 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.09 | 1 | 338 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 3926 |
| encode/queue/command_buffers | count | 41.88 | 84 | 164.4 k |
| encode/queue/submits | count | 2.07 | 4 | 8144 |
| encode/queue/write_buffer/bytes | bytes | 2.54 M | 5.08 M | 9.98 G |
| encode/queue/write_buffer/calls | count | 276 | 603 | 1.08 M |
| encode/queue/write_buffer_with/bytes | bytes | 168.0 k | 752.9 k | 659.45 M |
| encode/queue/write_buffer_with/calls | count | 11.17 | 294 | 43.9 k |
| encode/queue/write_texture/bytes | bytes | 57.1 k | 8.39 M | 224.24 M |
| encode/queue/write_texture/calls | count | 1.23 | 43 | 4847 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 3926 |
| physics/inserts | count | 0.58 | 85 | 2292 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0.60 | 129 | 2372 |
| physics/steps | count | 1.00 | 3 | 3935 |
| physics/steps_dropped | count | 0.00 | 2 | 4 |
| pipelines/after_reveal | count | 0 | 0 | 0 |
| pipelines/created | count | 0.03 | 2 | 111 |
| precache/hit | count | 0.00 | 1 | 2 |
| precache/missed | count | 0.00 | 2 | 7 |
| precache/requested | count | 0 | 0 | 0 |
| scene/load/deferred | count | 0 | 0 | 0 |
| shapes/activations | count | 0 | 0 | 0 |
| shapes/impacts | count | 0 | 0 | 0 |
| shapes/removals | count | 0 | 0 | 0 |
| stream/activate/items | count | 0.06 | 18 | 219 |
| stream/deactivate/items | count | 0.06 | 19 | 223 |
| stream/despawn/items | count | 0.06 | 6 | 222 |
| stream/fetch/items | count | 0.02 | 3 | 83 |
| stream/spawn/items | count | 0.09 | 27 | 351 |
| stream/upload/bytes | bytes | 8623 | 2.83 M | 33.85 M |
| stream/upload/items | count | 0.01 | 2 | 57 |
| surface/active_cells | count | 0 | 0 | 0 |
| surface/deform_captures | count | 1 | 1 | 3926 |
| surface/deform_casters | count | 21.17 | 48 | 83.1 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.01 | 1 | 23 |
| surface/shelter_redraws | count | 0.01 | 1 | 48 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 1890 | 573.4 k | 7.42 M |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0.02 | 1 | 66 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 40.4 ms; slowest 64, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 4.40 | 4395.7 | main/busy/ms 4336, stage/main/post_update 4151, stage/main/update 118, surface/advance_cpu_ms 71.85, stage/main/pre_update 61.79, stage/main/last 1.26, surface/cell_upload_ms 0.99, stage/main/first 0.65, stage/main/fixed_main_loop 0.60, stream/drive/ms 0.35, weather/map/ms 0.15, bigspace/total/ms 0.12 |
| warm-up | 5.34 | 946.8 | main/busy/ms 4462, stage/main/post_update 4225, render/thread/ms 902, render/busy/ms 780, stage/render/prepare_assets 705, stage/main/update 153, stage/render/prepare_views 114, render/acquire/ms 113, surface/advance_cpu_ms 71.85, stage/main/pre_update 63.99, stage/render/create_views 38.48, stage/render/render 24.08 |
| warm-up | 5.44 | 95.0 | render/thread/ms 993, render/busy/ms 797, stage/render/prepare_assets 708, main/busy/ms 219, pipelines/compile_ms 183, pipelines/driver_ms 158, stage/render/prepare_views 114, render/acquire/ms 114, stage/render/render 102, stage/main/post_update 91.07, render/present/ms 82.25, stage/main/update 79.81 |
| warm-up | 5.58 | 141.5 | pipelines/compile_ms 1809, pipelines/driver_ms 1475, pipelines/front_ms 334, pipelines/wait_ms 296, main/busy/ms 243, render/thread/ms 226, render/busy/ms 150, stage/main/update 98.38, stage/render/render 85.27, render/present/ms 75.72, terrain/update/ms 67.38, stage/main/fixed_main_loop 63.76 |
| warm-up | 5.69 | 106.5 | pipelines/compile_ms 2292, pipelines/driver_ms 1829, pipelines/wait_ms 1485, pipelines/front_ms 464, main/busy/ms 269, render/thread/ms 222, render/busy/ms 219, stage/main/update 99.02, stage/main/fixed_main_loop 87.09, stage/render/prepare_assets 67.30, stage/render/prepare_resources 62.07, stage/render/prepare_flush 46.32 |
| warm-up | 5.80 | 118.7 | pipelines/wait_ms 3331, pipelines/compile_ms 1180, pipelines/driver_ms 979, main/busy/ms 209, pipelines/front_ms 201, render/thread/ms 160, render/busy/ms 159, stage/main/update 94.80, stage/render/prepare_resources 69.88, stage/main/fixed_main_loop 63.82, stage/main/post_update 35.26, stage/render/prepare_flush 32.11 |
| warm-up | 6.00 | 115.5 | pipelines/wait_ms 4477, pipelines/compile_ms 2013, pipelines/driver_ms 1664, pipelines/front_ms 349, main/busy/ms 212, render/thread/ms 111, render/busy/ms 109, stage/main/update 84.91, stage/main/post_update 79.89, stage/render/prepare_resources 36.44, stage/render/prepare_assets 30.61, stage/main/fixed_main_loop 27.46 |
| warm-up | 6.16 | 155.2 | pipelines/wait_ms 5474, pipelines/compile_ms 1429, pipelines/driver_ms 1176, pipelines/front_ms 252, main/busy/ms 237, render/thread/ms 125, render/busy/ms 124, stage/main/update 84.45, stage/main/fixed_main_loop 71.15, stage/main/post_update 66.35, stage/render/prepare_resources 49.34, stage/render/prepare_assets 33.45 |
| warm-up | 6.26 | 101.6 | pipelines/wait_ms 5596, pipelines/compile_ms 1090, pipelines/driver_ms 939, main/busy/ms 293, pipelines/front_ms 151, stage/main/update 148, render/thread/ms 139, render/busy/ms 138, stage/main/fixed_main_loop 72.56, stage/render/prepare_resources 44.89, stage/render/prepare_assets 41.34, stage/render/prepare_bind_groups 40.11 |
| warm-up | 6.49 | 229.1 | pipelines/wait_ms 14.1 k, pipelines/compile_ms 2161, pipelines/driver_ms 1815, pipelines/front_ms 346, main/busy/ms 278, stage/main/update 188, render/thread/ms 171, render/busy/ms 169, stage/render/prepare_assets 69.78, stage/main/fixed_main_loop 29.12, stage/render/prepare_bind_groups 27.85, stage/main/post_update 26.97 |
| warm-up | 6.58 | 87.4 | pipelines/wait_ms 12.7 k, pipelines/compile_ms 1697, pipelines/driver_ms 1377, pipelines/front_ms 320, main/busy/ms 197, render/thread/ms 185, render/busy/ms 182, stage/main/update 129, stage/render/prepare_assets 50.48, stage/render/prepare_write_phase_buffers 32.14, stage/main/post_update 31.51, stage/main/fixed_main_loop 31.50 |
| warm-up | 6.71 | 135.2 | pipelines/wait_ms 4346, pipelines/compile_ms 359, pipelines/driver_ms 250, render/thread/ms 173, render/busy/ms 172, main/busy/ms 161, pipelines/front_ms 110, stage/main/update 98.97, stage/render/prepare_write_phase_buffers 77.29, stage/render/prepare_flush 29.22, stage/main/post_update 28.87, stage/main/fixed_main_loop 28.17 |
| warm-up | 6.89 | 125.3 | pipelines/wait_ms 3209, pipelines/compile_ms 1405, pipelines/driver_ms 1294, main/busy/ms 171, render/thread/ms 125, render/busy/ms 124, pipelines/front_ms 110, stage/main/update 88.24, stage/render/prepare_resources 38.26, stage/main/post_update 37.49, stage/render/prepare_flush 33.73, stage/main/fixed_main_loop 18.49 |
| warm-up | 7.09 | 122.2 | main/busy/ms 207, pipelines/wait_ms 152, render/thread/ms 150, render/busy/ms 149, pipelines/compile_ms 102, stage/main/update 93.67, pipelines/driver_ms 77.67, stage/main/fixed_main_loop 48.19, stage/render/prepare_assets 40.29, stage/main/pre_update 37.08, stage/render/prepare_resources 29.42, stage/render/prepare_bind_groups 28.41 |
| warm-up | 7.22 | 126.0 | render/thread/ms 177, render/busy/ms 175, main/busy/ms 175, stage/main/update 114, stage/render/prepare_write_phase_buffers 53.71, stage/render/prepare_resources 46.00, stage/render/prepare_assets 31.54, stage/render/prepare_bind_groups 26.95, stage/main/pre_update 25.34, stage/main/post_update 15.09, stage/main/fixed_main_loop 14.41, stage/render/render 7.84 |
| warm-up | 7.36 | 144.3 | main/busy/ms 230, render/thread/ms 229, render/busy/ms 227, stage/main/update 113, stage/render/prepare_write_phase_buffers 92.01, stage/main/fixed_main_loop 53.01, stage/main/post_update 42.43, encode//sum 41.73, stage/render/prepare_resources 33.43, stage/render/render 30.07, stage/render/prepare_assets 29.40, render/graph/ms 28.24 |
| warm-up | 7.84 | 97.9 | pipelines/wait_ms 11.9 k, pipelines/compile_ms 876, pipelines/driver_ms 735, render/thread/ms 230, render/busy/ms 221, main/busy/ms 183, pipelines/front_ms 141, stage/main/update 77.75, stage/render/prepare_flush 69.90, stage/render/prepare_assets 54.38, stage/render/prepare_bind_groups 34.25, stage/main/post_update 32.59 |
| warm-up | 7.92 | 87.7 | pipelines/wait_ms 7453, pipelines/compile_ms 548, pipelines/driver_ms 411, main/busy/ms 193, render/thread/ms 151, render/busy/ms 150, pipelines/front_ms 137, stage/main/update 80.81, stage/main/post_update 62.62, stage/render/prepare_flush 45.63, stage/render/prepare_assets 36.20, stage/main/fixed_main_loop 31.07 |
| warm-up | 8.17 | 242.4 | pipelines/compile_ms 5554, pipelines/driver_ms 5253, pipelines/wait_ms 2657, pipelines/front_ms 301, main/busy/ms 195, render/thread/ms 99.30, stage/main/post_update 96.63, render/busy/ms 87.04, stage/main/update 80.22, stage/render/prepare_assets 48.06, stage/render/render 26.17, render/graph/ms 13.88 |
| warm-up | 8.28 | 111.5 | pipelines/wait_ms 8384, pipelines/compile_ms 5808, pipelines/driver_ms 5451, pipelines/front_ms 357, main/busy/ms 229, render/thread/ms 194, render/busy/ms 181, stage/main/update 87.64, stage/main/post_update 66.95, stage/render/prepare_assets 65.61, stage/render/render 42.70, stage/main/pre_update 40.88 |
| warm-up | 8.41 | 137.0 | pipelines/wait_ms 5727, pipelines/compile_ms 254, main/busy/ms 253, pipelines/driver_ms 198, render/thread/ms 195, render/busy/ms 194, stage/main/update 99.17, stage/main/fixed_main_loop 79.11, stage/render/prepare_write_phase_buffers 65.83, pipelines/front_ms 55.45, stage/main/pre_update 50.57, stage/render/prepare_assets 25.91 |
| warm-up | 8.67 | 197.7 | main/busy/ms 217, render/thread/ms 145, render/busy/ms 143, stage/main/update 94.13, stage/main/fixed_main_loop 55.84, stage/main/post_update 48.53, stage/render/prepare_resources 48.51, stage/render/specialize 31.63, stage/render/prepare_bind_groups 19.76, stage/main/pre_update 14.72, stage/render/prepare_assets 14.54, stage/render/render 9.93 |
| warm-up | 8.76 | 88.6 | render/thread/ms 203, render/busy/ms 201, main/busy/ms 194, stage/main/update 86.58, stage/main/fixed_main_loop 61.54, stage/render/prepare_resources 49.16, stage/render/prepare_flush 46.99, stage/render/specialize 31.75, stage/main/post_update 28.10, stage/render/prepare_assets 19.52, stage/render/prepare_bind_groups 19.14, stage/render/render 17.47 |
| warm-up | 8.86 | 105.9 | pipelines/compile_ms 2098, pipelines/driver_ms 1766, pipelines/front_ms 332, pipelines/wait_ms 213, render/thread/ms 179, render/busy/ms 177, main/busy/ms 154, stage/main/update 88.86, stage/render/prepare_flush 45.65, stage/render/render 42.71, render/graph/ms 40.91, stage/render/camera_driver 34.76 |
| warm-up | 9.05 | 182.9 | pipelines/compile_ms 2098, pipelines/driver_ms 1766, pipelines/front_ms 332, render/thread/ms 279, render/busy/ms 277, pipelines/wait_ms 213, main/busy/ms 179, stage/render/prepare_write_phase_buffers 113, stage/main/update 103, stage/main/pre_update 51.41, stage/render/prepare_assets 42.75, stage/render/render 36.03 |
| warm-up | 9.15 | 99.0 | pipelines/compile_ms 3793, pipelines/driver_ms 3663, pipelines/wait_ms 3199, render/thread/ms 279, render/busy/ms 277, main/busy/ms 263, pipelines/front_ms 130, stage/main/update 125, stage/render/prepare_write_phase_buffers 108, stage/render/prepare_assets 67.02, stage/main/post_update 64.86, stage/main/pre_update 41.84 |
| warm-up | 9.43 | 288.9 | pipelines/wait_ms 29.6 k, pipelines/compile_ms 4306, pipelines/driver_ms 3948, pipelines/front_ms 358, render/thread/ms 306, render/busy/ms 304, main/busy/ms 244, stage/main/update 113, stage/render/prepare_assets 103, stage/main/post_update 87.16, stage/render/prepare_write_phase_buffers 82.71, stage/render/prepare_resources 55.72 |
| warm-up | 9.74 | 232.1 | pipelines/wait_ms 20.5 k, pipelines/compile_ms 3990, pipelines/driver_ms 3773, render/thread/ms 274, render/busy/ms 271, main/busy/ms 226, pipelines/front_ms 218, stage/main/update 101, stage/render/prepare_assets 92.00, stage/main/fixed_main_loop 64.79, stage/render/prepare_resources 64.45, stage/render/prepare_write_phase_buffers 49.53 |
| warm-up | 10.07 | 263.6 | pipelines/wait_ms 17.9 k, pipelines/compile_ms 550, pipelines/driver_ms 475, main/busy/ms 211, render/thread/ms 136, render/busy/ms 135, stage/main/update 97.52, pipelines/front_ms 74.94, stage/main/post_update 53.48, stage/render/prepare_assets 47.70, stage/main/fixed_main_loop 37.33, stage/render/render 35.96 |
| warm-up | 10.19 | 114.8 | pipelines/wait_ms 25.9 k, pipelines/compile_ms 9017, pipelines/driver_ms 8516, pipelines/front_ms 500, main/busy/ms 289, render/thread/ms 247, render/busy/ms 245, stage/main/update 116, stage/main/post_update 92.31, stage/render/prepare_assets 58.15, stage/main/fixed_main_loop 56.29, stage/render/prepare_flush 54.33 |
| warm-up | 10.47 | 277.0 | pipelines/wait_ms 20.1 k, pipelines/compile_ms 9281, pipelines/driver_ms 8628, pipelines/front_ms 653, main/busy/ms 354, render/thread/ms 338, render/busy/ms 336, stage/main/update 192, stage/render/prepare_write_phase_buffers 137, stage/main/fixed_main_loop 72.80, stage/main/post_update 68.60, stage/render/prepare_flush 64.94 |
| warm-up | 10.74 | 272.4 | pipelines/wait_ms 13.0 k, pipelines/compile_ms 4062, pipelines/driver_ms 3265, pipelines/front_ms 798, render/thread/ms 494, render/busy/ms 493, main/busy/ms 323, stage/render/prepare_write_phase_buffers 212, stage/main/update 184, stage/render/prepare_assets 135, stage/main/fixed_main_loop 90.41, stage/render/prepare_resources 85.65 |
| warm-up | 10.86 | 118.0 | pipelines/wait_ms 11.5 k, pipelines/compile_ms 3429, pipelines/driver_ms 2798, pipelines/front_ms 631, render/thread/ms 378, render/busy/ms 376, main/busy/ms 375, stage/main/update 146, stage/main/fixed_main_loop 144, stage/render/prepare_write_phase_buffers 132, stage/render/prepare_assets 103, stage/main/post_update 76.73 |
| warm-up | 11.12 | 260.4 | pipelines/wait_ms 26.4 k, pipelines/compile_ms 518, pipelines/driver_ms 393, main/busy/ms 343, render/thread/ms 225, render/busy/ms 223, stage/main/update 150, pipelines/front_ms 125, stage/main/fixed_main_loop 88.17, stage/main/post_update 83.89, stage/render/prepare_write_phase_buffers 67.25, stage/render/prepare_bind_groups 51.56 |
| warm-up | 11.31 | 190.9 | pipelines/wait_ms 21.8 k, pipelines/compile_ms 1440, pipelines/driver_ms 1237, render/thread/ms 302, render/busy/ms 300, pipelines/front_ms 203, main/busy/ms 187, stage/main/update 114, stage/render/prepare_write_phase_buffers 91.82, stage/render/prepare_bind_groups 53.09, stage/render/prepare_assets 50.85, stage/render/prepare_flush 46.07 |
| warm-up | 11.49 | 179.2 | pipelines/wait_ms 5842, pipelines/compile_ms 1103, pipelines/driver_ms 964, render/thread/ms 364, render/busy/ms 362, main/busy/ms 321, pipelines/front_ms 139, stage/main/update 125, stage/main/fixed_main_loop 84.30, stage/main/post_update 84.09, stage/render/prepare_assets 80.66, stage/render/prepare_write_phase_buffers 72.59 |
| warm-up | 11.69 | 207.0 | pipelines/wait_ms 9469, pipelines/compile_ms 7501, pipelines/driver_ms 6872, pipelines/front_ms 629, main/busy/ms 347, render/thread/ms 334, render/busy/ms 333, stage/main/update 152, stage/main/fixed_main_loop 81.39, stage/main/post_update 80.67, stage/render/prepare_assets 77.56, stage/render/render 66.81 |
| warm-up | 11.91 | 221.1 | pipelines/wait_ms 21.6 k, pipelines/compile_ms 7657, pipelines/driver_ms 6968, pipelines/front_ms 689, render/thread/ms 353, render/busy/ms 351, main/busy/ms 333, stage/main/update 224, stage/render/prepare_write_phase_buffers 133, stage/render/prepare_assets 84.82, stage/main/fixed_main_loop 64.68, stage/render/prepare_bind_groups 44.06 |
| warm-up | 12.10 | 189.7 | pipelines/wait_ms 12.2 k, render/thread/ms 339, render/busy/ms 337, main/busy/ms 335, stage/main/update 223, pipelines/compile_ms 156, stage/render/prepare_write_phase_buffers 122, pipelines/driver_ms 96.25, stage/render/prepare_assets 84.56, stage/main/fixed_main_loop 73.86, pipelines/front_ms 59.79, stage/render/prepare_resources 47.93 |
| warm-up | 12.51 | 409.6 | pipelines/compile_ms 7538, pipelines/wait_ms 7202, pipelines/driver_ms 6894, pipelines/front_ms 643, render/thread/ms 545, render/busy/ms 543, main/busy/ms 454, stage/main/update 275, stage/render/prepare_write_phase_buffers 130, stage/render/prepare_batch_phases 123, stage/main/post_update 101, stage/render/prepare_bind_groups 80.40 |
| warm-up | 12.77 | 254.6 | pipelines/compile_ms 14.8 k, pipelines/driver_ms 13.6 k, pipelines/wait_ms 7926, pipelines/front_ms 1184, render/thread/ms 652, render/busy/ms 650, main/busy/ms 632, stage/main/update 271, stage/main/post_update 219, stage/render/prepare_assets 147, stage/render/prepare_write_phase_buffers 142, stage/main/fixed_main_loop 118 |
| warm-up | 13.02 | 253.0 | pipelines/compile_ms 7269, pipelines/driver_ms 6728, pipelines/wait_ms 724, pipelines/front_ms 541, main/busy/ms 498, render/thread/ms 449, render/busy/ms 448, stage/render/prepare_assets 169, stage/main/post_update 167, stage/main/fixed_main_loop 161, stage/main/update 131, stage/render/prepare_write_phase_buffers 78.39 |
| warm-up | 13.15 | 127.5 | main/busy/ms 332, render/thread/ms 297, render/busy/ms 295, stage/main/fixed_main_loop 166, stage/render/prepare_assets 110, stage/main/update 90.46, stage/render/prepare_flush 77.65, stage/main/post_update 45.76, stage/render/prepare_bind_groups 37.57, stage/main/pre_update 26.78, stage/render/prepare_write_phase_buffers 24.24, stage/render/prepare_resources 23.89 |
| warm-up | 13.29 | 143.4 | main/busy/ms 243, render/thread/ms 201, render/busy/ms 198, stage/main/fixed_main_loop 95.95, stage/main/update 91.80, stage/render/prepare_assets 73.96, stage/render/prepare_flush 32.73, stage/main/pre_update 32.59, stage/render/prepare_resources 20.76, stage/main/post_update 20.02, stage/render/prepare_bind_groups 18.59, stage/render/render 14.02 |
| warm-up | 13.53 | 185.9 | pipelines/wait_ms 4658, pipelines/compile_ms 3287, pipelines/driver_ms 3041, pipelines/front_ms 246, render/thread/ms 205, render/busy/ms 202, main/busy/ms 194, stage/main/update 106, stage/render/prepare_resources 48.29, stage/main/post_update 44.41, stage/main/fixed_main_loop 34.26, stage/render/prepare_write_phase_buffers 32.67 |
| warm-up | 13.84 | 239.3 | pipelines/wait_ms 17.4 k, pipelines/compile_ms 6402, pipelines/driver_ms 5778, pipelines/front_ms 624, main/busy/ms 337, stage/main/post_update 119, stage/main/fixed_main_loop 102, stage/main/update 95.13, render/thread/ms 92.02, render/busy/ms 91.04, bigspace/total/ms 37.19, stage/render/prepare_write_phase_buffers 29.99 |
| warm-up | 14.02 | 183.7 | pipelines/compile_ms 22.5 k, pipelines/driver_ms 21.2 k, pipelines/wait_ms 18.2 k, pipelines/front_ms 1301, main/busy/ms 351, render/thread/ms 160, render/busy/ms 158, stage/main/post_update 122, stage/main/update 120, stage/main/fixed_main_loop 79.17, stage/render/prepare_write_phase_buffers 42.00, stage/render/prepare_assets 35.24 |
| warm-up | 14.17 | 151.1 | pipelines/compile_ms 19.7 k, pipelines/driver_ms 18.8 k, pipelines/wait_ms 9597, pipelines/front_ms 925, main/busy/ms 224, render/thread/ms 141, render/busy/ms 139, stage/main/update 110, stage/main/fixed_main_loop 60.64, stage/render/prepare_flush 51.22, stage/render/prepare_assets 37.34, stage/main/post_update 37.30 |
| warm-up | 14.36 | 185.9 | pipelines/wait_ms 9219, pipelines/compile_ms 8615, pipelines/driver_ms 8136, pipelines/front_ms 478, render/thread/ms 224, render/busy/ms 223, main/busy/ms 210, stage/render/prepare_flush 100, stage/main/update 93.53, stage/main/post_update 58.32, stage/main/fixed_main_loop 51.06, stage/render/prepare_resources 36.49 |
| warm-up | 14.47 | 108.3 | pipelines/compile_ms 7082, pipelines/driver_ms 6639, pipelines/wait_ms 761, pipelines/front_ms 443, main/busy/ms 259, render/thread/ms 252, render/busy/ms 247, stage/main/post_update 101, stage/main/update 95.58, stage/render/prepare_flush 76.80, stage/render/prepare_resources 58.94, stage/main/fixed_main_loop 49.96 |
| warm-up | 14.57 | 103.0 | pipelines/wait_ms 3179, pipelines/compile_ms 2371, pipelines/driver_ms 1917, pipelines/front_ms 454, main/busy/ms 231, render/thread/ms 173, render/busy/ms 168, stage/main/update 95.29, stage/main/post_update 64.71, stage/render/prepare_resources 45.11, stage/main/fixed_main_loop 44.30, stage/render/prepare_bind_groups 39.47 |
| warm-up | 14.66 | 89.8 | pipelines/wait_ms 3215, pipelines/compile_ms 413, pipelines/front_ms 266, main/busy/ms 177, pipelines/driver_ms 147, render/thread/ms 132, render/busy/ms 130, stage/main/update 86.29, stage/main/fixed_main_loop 46.27, stage/render/prepare_write_phase_buffers 30.47, stage/render/prepare_bind_groups 28.79, stage/render/prepare_resources 25.49 |
| warm-up | 14.85 | 115.1 | pipelines/wait_ms 10.7 k, pipelines/compile_ms 9780, pipelines/driver_ms 8482, pipelines/front_ms 1299, main/busy/ms 190, render/thread/ms 125, render/busy/ms 118, stage/main/update 82.90, stage/main/post_update 55.76, stage/render/render 43.46, stage/main/fixed_main_loop 38.21, render/graph/ms 36.55 |
| warm-up | 15.05 | 200.8 | pipelines/wait_ms 68.4 k, pipelines/compile_ms 9953, pipelines/driver_ms 8695, pipelines/front_ms 1258, main/busy/ms 260, render/thread/ms 241, render/busy/ms 234, stage/main/post_update 106, stage/main/update 98.29, stage/render/prepare_flush 66.03, stage/render/prepare_resources 55.88, bigspace/total/ms 48.68 |
| warm-up | 15.30 | 167.9 | pipelines/wait_ms 50.9 k, pipelines/compile_ms 984, pipelines/driver_ms 514, pipelines/front_ms 470, main/busy/ms 242, render/thread/ms 165, render/busy/ms 162, stage/main/update 121, stage/main/fixed_main_loop 78.87, stage/render/render 44.28, render/graph/ms 42.22, stage/render/graph_submit 38.55 |
| warm-up | 15.44 | 139.5 | pipelines/wait_ms 31.5 k, pipelines/compile_ms 739, pipelines/driver_ms 532, main/busy/ms 252, render/thread/ms 207, pipelines/front_ms 206, render/busy/ms 205, stage/main/fixed_main_loop 93.60, stage/main/update 92.28, stage/render/prepare_resources 52.48, stage/main/post_update 51.99, stage/render/prepare_flush 49.06 |
| warm-up | 15.60 | 156.7 | pipelines/wait_ms 22.3 k, pipelines/compile_ms 398, pipelines/driver_ms 340, main/busy/ms 276, render/thread/ms 229, render/busy/ms 228, stage/main/update 96.77, stage/main/post_update 89.29, stage/main/fixed_main_loop 78.16, stage/render/prepare_resources 61.57, pipelines/front_ms 57.11, stage/render/prepare_flush 41.52 |
| warm-up | 15.86 | 116.1 | pipelines/wait_ms 8506, pipelines/compile_ms 1760, pipelines/driver_ms 1695, main/busy/ms 197, stage/main/update 94.43, render/thread/ms 89.84, render/busy/ms 88.23, pipelines/front_ms 64.52, stage/main/post_update 55.55, stage/main/fixed_main_loop 33.98, stage/render/render 18.00, render/graph/ms 16.26 |
| warm-up | 16.04 | 101.5 | pipelines/compile_ms 9333, pipelines/driver_ms 9065, pipelines/wait_ms 954, pipelines/front_ms 268, main/busy/ms 177, stage/main/update 91.82, render/thread/ms 84.82, render/busy/ms 83.28, stage/main/post_update 51.97, stage/render/prepare_resources 35.83, stage/main/fixed_main_loop 22.95, stage/render/render 16.29 |
| warm-up | 16.15 | 118.4 | pipelines/compile_ms 4502, pipelines/driver_ms 4179, pipelines/wait_ms 1379, pipelines/front_ms 323, main/busy/ms 189, render/thread/ms 106, render/busy/ms 104, stage/main/update 96.18, stage/main/post_update 52.68, stage/render/prepare_resources 45.88, stage/main/fixed_main_loop 20.51, stage/render/render 15.90 |
| warm-up | 16.29 | 132.1 | pipelines/compile_ms 6795, pipelines/driver_ms 6251, pipelines/wait_ms 2143, pipelines/front_ms 544, main/busy/ms 193, render/thread/ms 161, render/busy/ms 136, stage/main/update 94.05, stage/main/post_update 53.77, stage/render/prepare_write_phase_buffers 40.27, stage/render/render 37.61, stage/render/prepare_assets 27.42 |
| warm-up | 16.43 | 88.8 | pipelines/wait_ms 3578, pipelines/compile_ms 2288, pipelines/driver_ms 2070, pipelines/front_ms 219, main/busy/ms 153, render/thread/ms 103, render/busy/ms 101, stage/main/update 86.60, stage/render/prepare_assets 30.31, stage/main/fixed_main_loop 27.67, stage/render/prepare_resources 24.42, stage/main/pre_update 19.16 |
| warm-up | 16.58 | 91.2 | pipelines/wait_ms 5859, pipelines/compile_ms 4223, pipelines/driver_ms 3872, pipelines/front_ms 352, main/busy/ms 143, render/thread/ms 113, render/busy/ms 112, stage/main/update 88.96, stage/render/prepare_flush 47.07, stage/main/fixed_main_loop 27.53, stage/render/prepare_assets 21.77, stage/main/post_update 16.39 |
| warm-up | 17.04 | 93.9 | pipelines/compile_ms 973, pipelines/driver_ms 659, pipelines/front_ms 314, main/busy/ms 123, stage/main/update 83.39, render/thread/ms 57.63, render/busy/ms 56.17, stage/main/post_update 17.61, stage/render/prepare_batch_phases 15.46, stage/main/fixed_main_loop 14.29, stage/render/render 13.00, render/graph/ms 11.39 |

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora_walk.json --set texture.stream.enabled=true --resolution 2560x1440 --bench-out target/perf\texstream_ab\balmora_walk@2560x1440_arm=stream-0 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 19%
- during the run: other processes 13% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1449 pmon samples)
- focus: **DIRTY: window unfocused 66 of 3926 measured frames (1.7%), hidden 0 (0.0%)**
- nvidia-smi over the window (251 samples): GPU load **77%** (min 16%) · 2630 MHz (min 2625) · memory 8101 MHz · 73.8 W · 67 °C (max 73) · VRAM 6584 MiB · throttled 100% of samples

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
