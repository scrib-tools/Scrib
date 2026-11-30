# `exterior_balmora`

- ab: shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept · bench_ground: false · build: release · camera: [-267.3, 4.3, 212.6] -> [-292.8, 4.0, 222.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (preset: sg.post high; owner: 2026-11-17: DLSS Quality on High (DLSS auto picks Performance at 2560x1440, 3.69 MP); the frame target is 1440p + DLSS Quality); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.v2=off (command line: perf ab: phase 9 B); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4333 frames over 50.0 s · **median 11.57 ms (86 fps)** · mean 11.54 · p95 14.43 · p99 15.99 (1% low 63 fps) · worst 34.24 ms · 16 spikes over 1.5× median · 15.6 stutters/min (work 14.4/min)
- warm-up: 337 frames over 10.0 s, worst 2781.1 ms
- hitches (> 28.9 ms): **3** measured, 50 in warm-up
- timed GPU passes: 7.16 ms of a 11.54 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 11.57 ms, limit 11 ms
- **FAIL** worst frame 34.24 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| dlss_super_resolution | 1.676 | 2.067 | 2.088 | 0.81 | 0.175 |
| main_opaque_pass_3d | 1.392 | 1.717 | 1.746 | 0.81 | 0.063 |
| water_caustics | 0.440 | 0.543 | 0.552 | 0.81 | 0.015 |
| early prepass | 0.347 | 0.428 | 0.435 | 0.81 | 0.084 |
| atmosphere_luts | 0.270 | 0.333 | 0.337 | 0.81 | 0.003 |
| ssao | 0.259 | 0.319 | 0.323 | 0.81 | 0.007 |
| bloom | 0.258 | 0.318 | 0.323 | 0.81 | 0.064 |
| sun_visibility | 0.249 | 0.307 | 0.307 | 0.81 | 0.007 |
| point_shadow_atlas | 0.230 | 0.306 | 0.525 | 0.75 | 0.165 |
| atmos_froxel_inject | 0.223 | 0.275 | 0.275 | 0.81 | 0.001 |
| water_velocity | 0.196 | 0.241 | 0.243 | 0.81 | 0.002 |
| main_transmissive_pass_3d | 0.179 | 0.220 | 0.227 | 0.81 | 0.009 |
| water_sspr | 0.163 | 0.201 | 0.201 | 0.81 | 0.003 |
| clouds_composite | 0.153 | 0.189 | 0.190 | 0.81 | 0.002 |
| upscaling | 0.107 | 0.132 | 0.136 | 0.81 | 0.004 |
| water_fft | 0.101 | 0.124 | 0.128 | 0.81 | 0.003 |
| uniform_allocation | 0.095 | 0.117 | 0.140 | 0.81 | 0.022 |
| clouds_trace | 0.090 | 0.111 | 0.120 | 0.81 | 0.001 |
| render_sky | 0.083 | 0.102 | 0.102 | 0.81 | 0.002 |
| gpu_instance_materialization | 0.077 | 0.095 | 0.098 | 0.81 | 0.004 |
| tonemapping | 0.073 | 0.091 | 0.094 | 0.81 | 0.004 |
| bin_unpacking | 0.073 | 0.090 | 0.108 | 0.81 | 0.017 |
| clouds_resolve | 0.067 | 0.083 | 0.084 | 0.81 | 0.001 |
| clustering | 0.053 | 0.066 | 0.068 | 0.81 | 0.020 |
| early_mesh_preprocessing | 0.049 | 0.060 | 0.073 | 0.81 | 0.004 |
| surface_trail | 0.046 | 0.077 | 0.083 | 0.60 | 0.002 |
| water_snapshot | 0.035 | 0.043 | 0.044 | 0.81 | 0.002 |
| night_sky | 0.031 | 0.038 | 0.039 | 0.81 | 0.002 |
| point_shadow_atlas/early_mesh_preprocessing | 0.026 | 0.035 | 0.055 | 0.75 | 0.004 |
| atmos_froxel_integrate | 0.024 | 0.030 | 0.031 | 0.81 | 0.001 |
| lightprobe_irradiance_map | 0.021 | 0.413 | 0.418 | 0.05 | 0.001 |
| range_unpacking | 0.019 | 0.024 | 0.027 | 0.81 | 0.003 |
| water_mips | 0.018 | 0.022 | 0.023 | 0.81 | 0.002 |
| per_view_shadow_pass | 0.016 | 0.019 | 0.031 | 0.81 | 0.006 |
| point_shadow_atlas/uniform_allocation | 0.013 | 0.018 | 0.029 | 0.75 | 0.005 |
| lightprobe_radiance_map | 0.011 | 0.219 | 0.228 | 0.05 | 0.004 |
| point_shadow_atlas/range_unpacking | 0.011 | 0.014 | 0.024 | 0.75 | 0.002 |
| point_shadow_atlas/bin_unpacking | 0.010 | 0.013 | 0.020 | 0.75 | 0.003 |
| clouds_fog_light | 0.010 | 0.012 | 0.012 | 0.81 | 0.002 |
| atmosphere_environment | 0.008 | 0.010 | 0.011 | 0.81 | 0.003 |
| main_transparent_pass_3d | 0.007 | 0.008 | 0.011 | 0.81 | 0.127 |
| sparse buffer updates | 0.005 | 0.006 | 0.007 | 0.81 | 0.003 |
| clouds_shadow | 0.003 | 0.004 | 0.004 | 0.81 | 0.003 |
| auxiliary_views | 0.001 | 0.001 | 0.001 | 0.81 | 0.003 |
| lightprobe_copy | 0.001 | 0.013 | 0.013 | 0.05 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.05 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.010 | 0.011 | 0.05 | 0.001 |
| blas_build | 0.000 | 0.001 | 0.001 | 0.00 | 0.005 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 10.499 | 12.100 | 22.24 | 45491.0 |
| render/thread/ms | 8.737 | 10.715 | 19.85 | 37857.5 |
| render/busy/ms | 8.219 | 10.198 | 19.31 | 35612.1 |
| stage/main/post_update | 5.752 | 6.693 | 16.86 | 24921.9 |
| stage/render/render | 5.214 | 6.847 | 12.02 | 22591.7 |
| render/graph/ms | 4.618 | 6.229 | 11.44 | 20008.6 |
| encode//sum | 3.376 | 4.163 | 11.63 | 14626.6 |
| stage/render/graph_submit | 3.318 | 4.790 | 9.78 | 14378.0 |
| encode/submit | 2.002 | 3.058 | 4.40 | 8675.6 |
| stage/main/update | 1.859 | 2.312 | 3.53 | 8053.5 |
| encode/finish_wall | 1.406 | 2.102 | 7.10 | 6091.4 |
| stage/main/fixed_main_loop | 1.299 | 2.058 | 3.57 | 5630.7 |
| stage/render/camera_driver | 1.227 | 1.504 | 2.34 | 5314.5 |
| stage/main/pre_update | 0.770 | 0.925 | 1.83 | 3336.8 |
| encode/pass:shadow_directional_light/sum | 0.703 | 1.076 | 1.66 | 3046.0 |
| encode/pass:early prepass/sum | 0.702 | 0.951 | 1.60 | 3041.1 |
| encode/pass:main_opaque_pass_3d/sum | 0.691 | 0.975 | 1.41 | 2993.6 |
| encode/pass:point_shadow_atlas_live_indirect/sum | 0.647 | 1.717 | 3.66 | 2803.5 |
| stage/render/prepare_resources | 0.587 | 0.751 | 1.60 | 2541.8 |
| bigspace/total/ms | 0.565 | 1.184 | 2.45 | 2450.3 |
| stage/render/prepare_write_phase_buffers | 0.539 | 0.720 | 1.29 | 2335.2 |
| render/present/ms | 0.433 | 1.265 | 2.09 | 1874.6 |
| stage/render/prepare_assets | 0.412 | 0.522 | 1.06 | 1785.0 |
| stage/render/prepare_bind_groups | 0.409 | 0.563 | 1.24 | 1772.1 |
| stage/main/first | 0.388 | 0.484 | 7.11 | 1681.4 |
| stage/render/prepare_meshes | 0.356 | 0.474 | 0.79 | 1543.9 |
| stage/render/prepare_flush | 0.323 | 0.473 | 2.74 | 1400.8 |
| controller/feed/ms | 0.318 | 0.420 | 1.03 | 1378.7 |
| encode/pass:main_transparent_pass_3d/sum | 0.254 | 0.355 | 1.17 | 1100.5 |
| stage/main/last | 0.235 | 0.277 | 0.54 | 1018.0 |
| stage/render/create_views | 0.235 | 0.305 | 0.57 | 1017.5 |
| bigspace/low_precision/ms | 0.224 | 0.627 | 1.91 | 971.5 |
| stage/render/extract_commands | 0.199 | 0.239 | 0.44 | 862.6 |
| stream/drive/ms | 0.175 | 0.243 | 0.78 | 758.6 |
| anim/evaluate/ms | 0.165 | 0.243 | 4.64 | 714.3 |
| stream/tick/ms | 0.143 | 0.203 | 0.74 | 621.0 |
| anim/evaluate_cpu/ms | 0.140 | 0.176 | 0.66 | 606.6 |
| stage/render/prepare_batch_phases | 0.132 | 0.325 | 2.08 | 573.4 |
| stage/render/queue | 0.129 | 0.192 | 0.43 | 559.2 |
| stage/render/prepare_views | 0.129 | 0.173 | 0.33 | 558.0 |
| bigspace/high_precision/ms | 0.124 | 0.352 | 1.61 | 538.2 |
| stage/render/specialize | 0.124 | 0.183 | 0.51 | 536.7 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.098 | 0.283 | 0.86 | 426.1 |
| encode/pass:main_transmissive_pass_3d/sum | 0.093 | 0.149 | 0.96 | 404.6 |
| render/acquire/ms | 0.086 | 0.110 | 0.29 | 370.8 |
| controller/write/ms | 0.075 | 0.099 | 0.33 | 326.8 |
| controller/move/ms | 0.054 | 0.101 | 0.35 | 235.8 |
| stage/render/prepare_collect_phase_buffers | 0.048 | 0.076 | 0.36 | 208.4 |
| physics/step/ms | 0.047 | 0.093 | 0.30 | 205.3 |
| terrain/update/ms | 0.038 | 0.048 | 0.31 | 162.6 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.036 | 0.000 | 6.86 | 158.1 |
| encode/resolve_diagnostics/sum | 0.032 | 0.044 | 0.63 | 139.6 |
| stage/render/phase_sort | 0.024 | 0.046 | 0.22 | 105.5 |
| stage/render/cleanup | 0.024 | 0.038 | 0.36 | 104.8 |
| anim/apply/ms | 0.018 | 0.022 | 0.50 | 78.6 |
| weather/map/ms | 0.016 | 0.021 | 0.07 | 68.2 |
| encode/camera_driver_span_begin/sum | 0.011 | 0.020 | 0.20 | 48.1 |
| encode/camera_driver_span_end/sum | 0.010 | 0.019 | 0.49 | 43.6 |
| weather/eval/ms | 0.010 | 0.013 | 0.23 | 43.0 |
| script/update/ms | 0.009 | 0.012 | 0.23 | 38.5 |
| controller/avoid/ms | 0.006 | 0.012 | 0.23 | 28.0 |
| script/ui/ms | 0.005 | 0.007 | 0.36 | 21.3 |
| script/input/ms | 0.005 | 0.006 | 0.03 | 21.0 |
| far/select/ms | 0.004 | 0.005 | 0.02 | 17.6 |
| stream/poll_models/ms | 0.003 | 0.004 | 0.06 | 13.7 |
| character/finish/ms | 0.002 | 0.002 | 0.03 | 7.0 |
| stream/assets_ready/ms | 0.002 | 0.002 | 0.02 | 6.8 |
| stream/promote/ms | 0.001 | 0.002 | 0.09 | 5.9 |
| weather/fx/ms | 0.001 | 0.002 | 0.02 | 4.5 |
| shapes/activate/ms | 0.001 | 0.001 | 0.02 | 3.0 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.02 | 2.8 |
| stage/render/prepare | 0.001 | 0.003 | 0.05 | 2.8 |
| terrain/select/ms | 0.001 | 0.001 | 0.02 | 2.7 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 1.6 |
| assets/cutout_decode/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| physics/insert/ms | 0.000 | 0.000 | 0.00 | 0.0 |
| pipelines/compile_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| pipelines/driver_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| pipelines/front_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| pipelines/lock_ms | 0.000 | 0.000 | 0.00 | 0.0 |
| pipelines/wait_ms | 0.000 | 0.000 | 0.00 | 0.0 |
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
| anim/a1/count | count | 1 | 1 | 1 |
| anim/a2/count | count | 7 | 7 | 6 |
| anim/a3/count | count | 467 | 468 | 467 |
| anim/characters/count | count | 474 | 476 | 474 |
| anim/evaluated/count | count | 13 | 15 | 13 |
| controller/movers/count | count | 16 | 18 | 16 |
| crowd/c0/count | count | 23 | 25 | 22 |
| crowd/c0/joints/count | count | 1119 | 1234 | 1075 |
| crowd/c0/meshes/count | count | 316 | 359 | 304 |
| crowd/c1/count | count | 124 | 124 | 124 |
| crowd/c1/joints/count | count | 4696 | 4696 | 4696 |
| crowd/c1/meshes/count | count | 1013 | 1013 | 1013 |
| crowd/c2/count | count | 328 | 328 | 328 |
| crowd/c2/joints/count | count | 5373 | 5373 | 5373 |
| crowd/c2/meshes/count | count | 1541 | 1541 | 1541 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 154 | 156 | 154 |
| crowd/joints_extracted/count | count | 687 | 960 | 654 |
| crowd/joints_uploaded/count | count | 3246 | 3350 | 3246 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 46.8 k | 47.0 k | 46.8 k |
| encode//max | ms | 0.35 | 1.33 | 0.39 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.20 | 0.01 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.49 | 0.02 |
| encode/finish_critical | ms | 1.05 | 6.86 | 0.84 |
| encode/pass:early prepass/max | ms | 0.71 | 1.60 | 0.76 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.71 | 1.41 | 0.61 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.09 | 0.96 | 0.12 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.24 | 1.17 | 0.35 |
| encode/pass:point_shadow_atlas_live_indirect/max | ms | 1.45 | 3.66 | 3.35 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.20 | 0.86 | 0.18 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 1.97 | 6.86 | 1.61 |
| encode/pass:shadow_directional_light/max | ms | 0.70 | 1.66 | 0.84 |
| encode/resolve_diagnostics/max | ms | 0.03 | 0.63 | 0.03 |
| far/entities | count | 2996 | 2996 | 2996 |
| far/forced | count | 0 | 0 | 0 |
| far/impostors | count | 59.5 k | 59.5 k | 59.5 k |
| far/impostors/no_prepass | count | 0 | 0 | 0 |
| far/lights | count | 6936 | 6936 | 6936 |
| far/nodes/l1 | count | 1010 | 1010 | 1010 |
| far/nodes/l2 | count | 25 | 25 | 25 |
| far/nodes/l3 | count | 4 | 4 | 4 |
| far/resident/bytes | bytes | 194.57 M | 194.57 M | 194.57 M |
| far/triangles | count | 4.81 M | 4.81 M | 4.81 M |
| frame/work/ms | ms | 10.57 | 22.24 | 10.96 |
| gpu/timed/ms | ms | 9.41 | 12.83 | 9.22 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1776 | 1776 | 1776 |
| groundcover/slots/capacity | count | 0 | 0 | 0 |
| groundcover/slots/capacity_bytes | bytes | 0 | 0 | 0 |
| groundcover/slots/live | count | 0 | 0 | 0 |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 6 | 6 | 6 |
| groundcover/tiles/resident | count | 62 | 62 | 62 |
| groundcover/tiles/scattered | count | 62 | 62 | 62 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 0 | 0 |
| local_shadows/candidates | count | 13 | 13 | 0 |
| local_shadows/casters | count | 782 | 842 | 0 |
| local_shadows/cost | count | 229 | 256 | 0 |
| local_shadows/downsized | count | 9 | 10 | 0 |
| local_shadows/dynamic_draws | count | 7 | 15 | 0 |
| local_shadows/edge_faded | count | 0 | 0 | 0 |
| local_shadows/lights | count | 13 | 13 | 0 |
| local_shadows/live_fill_pct | % | 32.42 | 32.42 | 0 |
| local_shadows/no_tile | count | 0 | 0 | 0 |
| local_shadows/oldest_wait | count | 0 | 5 | 0 |
| local_shadows/queued | count | 0 | 67 | 0 |
| local_shadows/ready | count | 13 | 13 | 0 |
| local_shadows/scans | count | 41 | 381 | 0 |
| local_shadows/static_draws | count | 0 | 27 | 0 |
| local_shadows/static_fill_pct | % | 46.88 | 46.88 | 0 |
| local_shadows/unconfirmed | count | 19 | 21 | 0 |
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 2035 | 2035 | 2035 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 237.3 k | 237.3 k | 237.3 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 11.9 k | 11.9 k | 11.9 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 321.65 M | 321.65 M | 321.65 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d/bins | count | 98 | 98 | 98 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 585 | 585 | 585 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 203 | 203 | 203 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d_prepass/bins | count | 98 | 98 | 98 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 585 | 585 | 585 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 203 | 203 | 203 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 21 | 21 | 21 |
| phases/opaque3d/bins | count | 913 | 913 | 899 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5188 | 5188 | 5188 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 3158 | 3158 | 3144 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 19 | 19 | 19 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 18 | 18 | 18 |
| phases/opaque3d_prepass/bins | count | 913 | 913 | 899 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5188 | 5188 | 5188 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 3158 | 3158 | 3144 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 16 | 16 | 16 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 117 | 239 | 31 |
| phases/shadow/bins | count | 915 | 1192 | 754 |
| phases/shadow/instance_batches | count | 8 | 112 | 8 |
| phases/shadow/instance_draws | count | 11.5 k | 161.6 k | 11.5 k |
| phases/shadow/instance_slots | count | 98.3 k | 1.38 M | 98.3 k |
| phases/shadow/items | count | 2470 | 2853 | 2242 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 70 | 205 | 35 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2347 | 2349 | 2347 |
| physics/items | count | 152 | 152 | 152 |
| physics/pending | count | 0 | 0 | 0 |
| physics/terrain/chunks | count | 60 | 60 | 60 |
| pipelines/total | count | 364 | 364 | 364 |
| pipelines/waiting | count | 0 | 0 | 0 |
| precache/draw_waiting | count | 0 | 0 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 9 | 161 | 41 |
| preprocess/bind_groups_created | count | 4 | 129 | 35 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 6 | 32 | 6 |
| preprocess/bind_groups_reused | count | 139 | 165 | 132 |
| process/cpu_usage | % | 24.28 | 33.82 | 25.45 |
| process/mem_usage | GiB | 3.21 | 3.26 | 3.21 |
| scene/batch/chain/capacity | count | 0 | 0 | 0 |
| scene/batch/chain/count | count | 0 | 0 | 0 |
| scene/batch/chain/high_water | count | 0 | 0 | 0 |
| scene/batch/chain/live | count | 0 | 0 | 0 |
| scene/batch/chain/overflow | count | 0 | 0 | 0 |
| scene/batch/masked/capacity | count | 8192 | 8192 | 8192 |
| scene/batch/masked/count | count | 2 | 2 | 2 |
| scene/batch/masked/high_water | count | 2725 | 2725 | 2725 |
| scene/batch/masked/live | count | 2725 | 2725 | 2725 |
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
| scene/batch/opaque/high_water | count | 17.1 k | 17.1 k | 17.1 k |
| scene/batch/opaque/live | count | 17.1 k | 17.1 k | 17.1 k |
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
| scene/cells/resident | count | 105 | 105 | 105 |
| scene/chains/high_water | count | 1549 | 1549 | 1549 |
| scene/chains/live | count | 1549 | 1549 | 1549 |
| scene/chains/pending | count | 0 | 0 | 0 |
| scene/overflow/instances | count | 0 | 0 | 0 |
| scene/promoted | count | 0 | 0 | 0 |
| scene/slots/batch_bump | count | 19.8 k | 19.8 k | 19.8 k |
| scene/slots/batch_capacity | count | 49.2 k | 49.2 k | 49.2 k |
| scene/slots/batch_capacity_bytes | bytes | 3.15 M | 3.15 M | 3.15 M |
| scene/slots/batch_live | count | 19.8 k | 19.8 k | 19.8 k |
| scene/slots/scene_bump | count | 19.8 k | 19.8 k | 19.8 k |
| scene/slots/scene_live | count | 19.8 k | 19.8 k | 19.8 k |
| scene/slots/waste | count | 0 | 0 | 0 |
| script/ctx/mw.legacy/mib | count | 0.47 | 0.47 | 0.47 |
| shadow_atlas/alloc_failures | count | 0 | 0 | 0 |
| shadow_atlas/captures | count | 0 | 6 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 13 | 13 | 12 |
| shadow_atlas/lamps_1024 | count | 3 | 3 | 3 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_512 | count | 10 | 10 | 9 |
| shadow_atlas/live_occ_pct | % | 28.12 | 67.19 | 17.19 |
| shadow_atlas/live_tiles | count | 18 | 37 | 11 |
| shadow_atlas/mover_draws | count | 1 | 6 | 2 |
| shadow_atlas/movers | count | 152 | 245 | 125 |
| shadow_atlas/moving_lamps | count | 2 | 2 | 1 |
| shadow_atlas/render/blits | count | 3 | 15 | 0 |
| shadow_atlas/render/clears | count | 0 | 27 | 0 |
| shadow_atlas/render/lamps | count | 13 | 13 | 12 |
| shadow_atlas/render/live_direct | count | 3 | 15 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 6 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 25 | 0 |
| shadow_atlas/render/views | count | 22 | 35 | 5 |
| shadow_atlas/resizes | count | 0 | 0 | 0 |
| shadow_atlas/static_occ_pct | % | 46.88 | 46.88 | 46.88 |
| shadow_atlas/static_tiles | count | 66 | 66 | 66 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 7 | 35 | 5 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 13 | 18 | 12 |
| skin/blocks_skipped/count | count | 142 | 147 | 142 |
| skin/blocks_walked/count | count | 13 | 18 | 12 |
| skin/joint_bytes_written/bytes | bytes | 52.2 k | 63.0 k | 54.0 k |
| skin/joints_written/count | count | 816 | 984 | 844 |
| skin/upload_writes/count | count | 4 | 7 | 4 |
| started_load_count |  | 5501 | 5509 | 5509 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 3 | 3 | 3 |
| statics/material_pipelines | count | 3 | 3 | 3 |
| statics/materials | count | 222 | 222 | 222 |
| statics/materials_bound | count | 222 | 222 | 222 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 0 | 0 |
| stream/assets/queue | count | 0 | 0 | 0 |
| stream/deactivate/queue | count | 0 | 0 | 0 |
| stream/despawn/queue | count | 0 | 0 | 0 |
| stream/fetch/queue | count | 0 | 0 | 0 |
| stream/latency/s | s | 0.05 | 0.05 | 0.05 |
| stream/model_queue | count | 0 | 0 | 0 |
| stream/models | count | 257 | 257 | 257 |
| stream/oldest_request/s | s | 0 | 0 | 0 |
| stream/page_cache/bytes | bytes | 21.17 M | 21.17 M | 21.17 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 0 | 0 |
| stream/resident_cells | count | 1034 | 1034 | 1034 |
| stream/spawn/queue | count | 0 | 0 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 30.40 | 64.48 | 30.65 |
| system/mem_usage | % | 59.93 | 60.26 | 60.12 |
| terrain/patches | count | 514 | 514 | 514 |
| textures/gpu_mib | MiB | 2569 | 2569 | 2569 |
| textures/images | count | 2107 | 2107 | 2107 |
| views/all/batch_sets | count | 174 | 296 | 88 |
| views/all/bins | count | 2919 | 3214 | 2748 |
| views/all/count | count | 26 | 38 | 9 |
| views/all/instance_batches | count | 16 | 120 | 16 |
| views/all/instance_draws | count | 23.1 k | 173.2 k | 23.1 k |
| views/all/instance_slots | count | 196.6 k | 1.47 M | 196.6 k |
| views/all/items | count | 9157 | 9575 | 8936 |
| views/all/pipelines | count | 117 | 252 | 82 |
| views/all/pipelines_distinct | count | 69 | 73 | 66 |
| views/all/work_items | count | 205.8 k | 1.48 M | 205.6 k |
| views/cascade/batch_sets | count | 12 | 33 | 31 |
| views/cascade/bins | count | 654 | 696 | 654 |
| views/cascade/count | count | 3 | 3 | 3 |
| views/cascade/instance_batches | count | 4 | 8 | 8 |
| views/cascade/instance_draws | count | 5773 | 11.5 k | 11.5 k |
| views/cascade/instance_slots | count | 49.2 k | 98.3 k | 98.3 k |
| views/cascade/items | count | 2142 | 2184 | 2142 |
| views/cascade/pipelines | count | 25 | 27 | 25 |
| views/cascade/work_items | count | 49.4 k | 100.5 k | 100.4 k |
| views/lamp_face/batch_sets | count | 103 | 208 | 0 |
| views/lamp_face/bins | count | 267 | 544 | 100 |
| views/lamp_face/count | count | 22 | 35 | 5 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 108 | 0 |
| views/lamp_face/instance_draws | count | 0 | 155.9 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 1.33 M | 0 |
| views/lamp_face/items | count | 328 | 717 | 100 |
| views/lamp_face/pipelines | count | 45 | 182 | 10 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 202 | 1.33 M | 0 |
| views/main/batch_sets | count | 57 | 57 | 57 |
| views/main/bins | count | 2022 | 2022 | 1994 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 11.5 k | 11.5 k | 11.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 6722 | 6722 | 6694 |
| views/main/pipelines | count | 47 | 47 | 47 |
| views/main/work_items | count | 105.2 k | 105.2 k | 105.2 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 19.6 k | 19.6 k | 19.6 k |
| world/point_lights | count | 279 | 279 | 279 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 91.52 | 171 | 396.6 k |
| anim/events/count | count | 0.04 | 2 | 181 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 7 |
| assets/Image/removed | count | 0 | 0 | 0 |
| assets/Mesh/added | count | 0 | 0 | 0 |
| assets/Mesh/removed | count | 0 | 0 | 0 |
| assets/StandardMaterial/added | count | 0 | 0 | 0 |
| assets/StandardMaterial/modified | count | 0.35 | 1 | 1501 |
| assets/WorldAsset/added | count | 0 | 0 | 0 |
| assets/WorldAsset/removed | count | 0 | 0 | 0 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0 | 0 | 0 |
| character/finish/uploads | count | 0 | 0 | 0 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | -0.03 | 1 | -150 |
| encode//count | count | 30.01 | 32 | 130.1 k |
| encode/bind_walk/init_textures | count | 11.0 k | 61.5 k | 47.55 M |
| encode/bind_walk/init_textures_skipped | count | 48.4 k | 99.9 k | 209.72 M |
| encode/bind_walk/inits | count | 509 | 832 | 2.21 M |
| encode/bind_walk/inits_skipped | count | 116 | 161 | 501.7 k |
| encode/bind_walk/merge_textures | count | 10.9 k | 61.4 k | 47.27 M |
| encode/bind_walk/merge_textures_skipped | count | 7252 | 59.3 k | 31.42 M |
| encode/bind_walk/merges | count | 122 | 215 | 528.0 k |
| encode/bind_walk/merges_skipped | count | 106 | 189 | 459.3 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 4333 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 4333 |
| encode/pass:early prepass/count | count | 1 | 1 | 4333 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 4333 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 4333 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 4333 |
| encode/pass:point_shadow_atlas_live_indirect/count | count | 0.43 | 1 | 1881 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.48 | 1 | 2062 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.01 | 1 | 62 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 4333 |
| encode/queue/command_buffers | count | 40.94 | 43 | 177.4 k |
| encode/queue/submits | count | 2 | 2 | 8666 |
| encode/queue/write_buffer/bytes | bytes | 2.56 M | 8.47 M | 11.09 G |
| encode/queue/write_buffer/calls | count | 269 | 403 | 1.16 M |
| encode/queue/write_buffer_with/bytes | bytes | 139.1 k | 140.5 k | 602.52 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 39.0 k |
| encode/queue/write_texture/bytes | bytes | 1001 | 589.9 k | 4.34 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 4340 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 4333 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 0.69 | 2 | 3001 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0 | 0 | 0 |
| pipelines/created | count | 0 | 0 | 0 |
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
| surface/deform_captures | count | 0.61 | 1 | 2646 |
| surface/deform_casters | count | 11.08 | 33 | 48.0 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 28.9 ms; slowest 53, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.78 | 2781.1 | main/busy/ms 2733, stage/main/post_update 2627, stage/main/update 54.81, stage/main/pre_update 46.65, stage/main/first 1.15, stage/main/last 1.05, surface/advance_cpu_ms 0.73, stage/main/fixed_main_loop 0.56, surface/cell_upload_ms 0.47, stream/drive/ms 0.30, weather/map/ms 0.10, bigspace/total/ms 0.08 |
| warm-up | 3.59 | 809.3 | main/busy/ms 2791, stage/main/post_update 2663, render/thread/ms 742, render/busy/ms 637, stage/render/prepare_assets 560, stage/render/prepare_views 102, render/acquire/ms 102, stage/main/update 62.02, stage/render/create_views 56.21, stage/main/pre_update 48.84, stage/main/fixed_main_loop 12.53, stage/render/render 10.02 |
| warm-up | 3.67 | 74.9 | render/thread/ms 815, render/busy/ms 653, stage/render/prepare_assets 565, pipelines/compile_ms 144, pipelines/front_ms 108, stage/render/prepare_views 103, render/acquire/ms 102, main/busy/ms 94.02, stage/render/render 71.68, render/present/ms 59.51, stage/render/create_views 56.42, stage/main/post_update 53.04 |
| warm-up | 3.72 | 50.7 | pipelines/compile_ms 297, pipelines/front_ms 211, render/thread/ms 122, pipelines/driver_ms 85.85, stage/render/render 75.18, render/busy/ms 62.89, main/busy/ms 62.14, render/present/ms 58.17, terrain/update/ms 36.01, stage/main/post_update 31.74, stage/render/prepare_assets 27.92, render/graph/ms 16.70 |
| warm-up | 3.77 | 58.6 | pipelines/wait_ms 1076, pipelines/compile_ms 717, pipelines/front_ms 605, main/busy/ms 122, pipelines/driver_ms 112, render/thread/ms 105, render/busy/ms 102, stage/main/post_update 50.19, stage/main/fixed_main_loop 43.35, stage/render/render 37.21, render/graph/ms 34.56, stage/render/prepare_assets 32.89 |
| warm-up | 3.90 | 126.7 | pipelines/wait_ms 5610, pipelines/compile_ms 1520, pipelines/front_ms 1407, main/busy/ms 207, render/thread/ms 137, render/busy/ms 135, pipelines/driver_ms 113, stage/main/update 65.68, stage/main/post_update 56.93, stage/main/fixed_main_loop 52.74, stage/render/render 47.72, render/graph/ms 46.02 |
| warm-up | 4.00 | 96.1 | pipelines/wait_ms 8410, pipelines/compile_ms 2500, pipelines/front_ms 2381, render/thread/ms 143, main/busy/ms 142, render/busy/ms 141, pipelines/driver_ms 118, stage/render/prepare_assets 73.95, stage/main/update 66.75, stage/render/render 30.29, stage/main/post_update 28.45, render/graph/ms 28.25 |
| warm-up | 4.05 | 48.5 | pipelines/wait_ms 4063, pipelines/compile_ms 2351, pipelines/front_ms 2249, render/thread/ms 108, render/busy/ms 106, pipelines/driver_ms 101, stage/render/prepare_assets 62.76, main/busy/ms 57.84, encode//sum 35.14, stage/main/post_update 21.75, stage/render/render 17.84, render/graph/ms 15.99 |
| warm-up | 4.10 | 31.0 | pipelines/compile_ms 630, pipelines/front_ms 595, render/thread/ms 55.11, render/busy/ms 53.14, main/busy/ms 46.57, pipelines/wait_ms 43.21, pipelines/driver_ms 35.79, stage/main/post_update 28.01, encode//sum 21.20, stage/render/render 15.45, stage/render/prepare_resources 14.01, render/graph/ms 13.36 |
| warm-up | 4.14 | 33.3 | pipelines/compile_ms 775, pipelines/front_ms 737, render/thread/ms 61.15, render/busy/ms 59.28, main/busy/ms 48.68, pipelines/wait_ms 43.62, pipelines/driver_ms 38.43, stage/main/post_update 28.31, encode//sum 18.76, stage/render/prepare_resources 16.52, stage/render/render 13.25, render/graph/ms 11.35 |
| warm-up | 4.20 | 67.0 | pipelines/compile_ms 804, pipelines/front_ms 772, render/thread/ms 96.67, render/busy/ms 94.47, main/busy/ms 45.30, pipelines/driver_ms 31.31, stage/render/prepare_assets 30.27, stage/render/render 24.92, render/graph/ms 22.71, stage/main/post_update 19.43, encode//sum 18.99, stage/render/graph_submit 15.59 |
| warm-up | 4.26 | 39.0 | pipelines/compile_ms 471, pipelines/front_ms 455, render/thread/ms 51.91, render/busy/ms 50.38, stage/render/prepare_assets 34.05, main/busy/ms 25.82, pipelines/wait_ms 16.41, pipelines/driver_ms 15.48, stage/render/render 10.24, render/graph/ms 8.73, stage/main/post_update 8.24, stage/main/update 7.63 |
| warm-up | 4.33 | 62.4 | pipelines/compile_ms 837, pipelines/front_ms 814, pipelines/wait_ms 205, render/thread/ms 63.04, stage/render/prepare_views 39.76, render/acquire/ms 39.64, main/busy/ms 25.99, pipelines/driver_ms 23.53, render/busy/ms 21.68, encode//sum 19.10, stage/render/render 16.83, render/graph/ms 14.84 |
| warm-up | 4.40 | 30.6 | pipelines/compile_ms 793, pipelines/front_ms 763, render/thread/ms 44.26, render/busy/ms 42.27, pipelines/wait_ms 38.99, main/busy/ms 34.24, pipelines/driver_ms 29.49, stage/render/render 16.00, stage/render/prepare_assets 13.95, render/graph/ms 13.83, stage/main/update 13.76, stage/main/post_update 12.09 |
| warm-up | 4.43 | 32.5 | pipelines/compile_ms 631, pipelines/front_ms 606, render/thread/ms 57.94, render/busy/ms 55.82, main/busy/ms 33.35, stage/render/prepare_assets 27.58, pipelines/driver_ms 24.74, pipelines/wait_ms 23.85, stage/render/render 15.12, stage/main/update 13.57, render/graph/ms 12.96, encode//sum 9.71 |
| warm-up | 4.47 | 45.0 | pipelines/compile_ms 667, pipelines/front_ms 642, render/thread/ms 73.75, render/busy/ms 71.76, stage/render/prepare_assets 45.91, main/busy/ms 39.83, pipelines/driver_ms 24.39, stage/main/update 17.87, stage/render/render 13.66, render/graph/ms 11.85, stage/main/post_update 10.08, encode//sum 8.21 |
| warm-up | 4.52 | 43.5 | pipelines/compile_ms 473, pipelines/front_ms 456, render/thread/ms 84.56, render/busy/ms 82.55, stage/render/prepare_assets 52.88, main/busy/ms 46.13, stage/main/update 20.23, stage/render/render 18.06, pipelines/driver_ms 16.44, render/graph/ms 16.30, stage/render/graph_submit 12.81, stage/main/post_update 11.60 |
| warm-up | 4.59 | 70.3 | pipelines/compile_ms 519, pipelines/front_ms 501, render/thread/ms 111, render/busy/ms 109, stage/render/prepare_assets 53.71, main/busy/ms 40.01, stage/render/prepare_resources 31.41, stage/render/render 17.97, pipelines/driver_ms 17.53, stage/main/update 16.78, render/graph/ms 16.37, stage/render/graph_submit 13.04 |
| warm-up | 4.63 | 45.7 | pipelines/compile_ms 993, pipelines/front_ms 957, render/thread/ms 113, render/busy/ms 112, stage/render/prepare_assets 57.39, main/busy/ms 41.53, pipelines/driver_ms 35.98, stage/render/prepare_resources 31.44, stage/main/update 23.31, stage/render/render 18.62, render/graph/ms 17.15, stage/render/graph_submit 14.09 |
| warm-up | 4.71 | 73.5 | pipelines/compile_ms 1399, pipelines/front_ms 1357, render/thread/ms 116, render/busy/ms 115, stage/render/prepare_assets 62.36, main/busy/ms 48.92, stage/render/render 45.97, render/graph/ms 44.48, pipelines/driver_ms 42.10, stage/render/graph_submit 41.48, encode/finish_wall 36.84, encode/pass:main_transmissive_pass_3d/sum 36.35 |
| warm-up | 4.76 | 48.8 | pipelines/compile_ms 906, pipelines/front_ms 883, render/thread/ms 120, render/busy/ms 118, main/busy/ms 62.62, stage/render/render 49.73, render/graph/ms 47.94, stage/render/graph_submit 44.04, stage/render/prepare_assets 39.56, encode//sum 35.08, encode/finish_wall 31.23, encode/pass:main_transmissive_pass_3d/sum 28.36 |
| warm-up | 4.81 | 52.3 | pipelines/compile_ms 198, pipelines/front_ms 192, main/busy/ms 102, render/thread/ms 98.04, render/busy/ms 95.96, stage/main/update 42.98, pipelines/wait_ms 29.09, stage/render/prepare_bind_groups 26.96, stage/main/post_update 26.24, stage/render/render 26.07, stage/main/pre_update 19.75, render/graph/ms 19.67 |
| warm-up | 4.90 | 92.0 | pipelines/compile_ms 2488, pipelines/front_ms 2425, pipelines/wait_ms 571, render/thread/ms 128, render/busy/ms 127, main/busy/ms 119, pipelines/driver_ms 63.09, stage/main/update 47.98, stage/main/post_update 40.29, stage/render/prepare_assets 39.91, stage/render/render 25.96, render/graph/ms 19.89 |
| warm-up | 5.00 | 95.2 | pipelines/compile_ms 3337, pipelines/front_ms 3248, pipelines/wait_ms 735, render/thread/ms 172, render/busy/ms 171, main/busy/ms 112, pipelines/driver_ms 88.98, stage/render/prepare_resources 45.79, stage/main/post_update 43.17, stage/render/prepare_assets 42.61, stage/main/update 42.38, stage/render/prepare_bind_groups 23.04 |
| warm-up | 5.07 | 69.7 | pipelines/compile_ms 1733, pipelines/front_ms 1677, pipelines/wait_ms 491, render/thread/ms 162, render/busy/ms 160, main/busy/ms 136, stage/main/update 59.80, pipelines/driver_ms 56.67, stage/render/prepare_resources 44.91, stage/main/post_update 37.06, stage/render/prepare_assets 35.69, stage/render/prepare_flush 31.74 |
| warm-up | 5.13 | 62.3 | pipelines/compile_ms 2054, pipelines/front_ms 1992, pipelines/wait_ms 843, render/thread/ms 116, render/busy/ms 114, main/busy/ms 111, pipelines/driver_ms 61.85, stage/render/prepare_assets 46.77, stage/main/update 39.37, stage/main/post_update 28.64, stage/main/pre_update 23.76, stage/render/prepare_flush 20.64 |
| warm-up | 5.19 | 61.5 | pipelines/compile_ms 2104, pipelines/front_ms 2049, pipelines/wait_ms 674, render/thread/ms 108, render/busy/ms 107, main/busy/ms 72.42, pipelines/driver_ms 55.08, stage/render/prepare_assets 33.66, stage/main/update 27.20, stage/render/prepare_meshes 23.25, stage/render/render 20.93, render/graph/ms 19.26 |
| warm-up | 5.23 | 45.8 | pipelines/compile_ms 887, pipelines/front_ms 861, pipelines/wait_ms 132, render/thread/ms 104, render/busy/ms 103, main/busy/ms 91.31, stage/main/update 34.77, stage/main/post_update 28.88, pipelines/driver_ms 25.89, stage/render/render 24.53, stage/render/prepare_meshes 24.49, stage/render/prepare_assets 24.35 |
| warm-up | 5.29 | 51.1 | pipelines/compile_ms 1315, pipelines/front_ms 1261, pipelines/wait_ms 117, main/busy/ms 91.20, render/thread/ms 87.24, render/busy/ms 85.77, pipelines/driver_ms 54.26, stage/main/update 39.19, stage/main/post_update 29.23, stage/render/render 20.07, stage/render/prepare_assets 18.40, render/graph/ms 18.36 |
| warm-up | 5.32 | 36.7 | pipelines/compile_ms 1601, pipelines/front_ms 1543, pipelines/wait_ms 177, render/thread/ms 78.24, render/busy/ms 76.67, main/busy/ms 66.61, pipelines/driver_ms 58.01, stage/main/update 33.39, stage/render/render 19.65, render/graph/ms 17.81, stage/main/post_update 16.45, stage/render/graph_submit 13.76 |
| warm-up | 5.36 | 35.7 | pipelines/compile_ms 466, pipelines/front_ms 453, render/thread/ms 69.00, render/busy/ms 67.36, pipelines/wait_ms 63.08, main/busy/ms 53.51, stage/render/render 34.30, render/graph/ms 32.23, stage/render/graph_submit 26.76, stage/main/update 24.10, encode/finish_wall 16.20, stage/main/post_update 14.42 |
| warm-up | 5.49 | 38.2 | pipelines/compile_ms 461, pipelines/front_ms 448, main/busy/ms 54.14, render/thread/ms 40.64, render/busy/ms 39.12, stage/main/update 21.59, stage/main/post_update 20.46, stage/render/render 16.11, render/graph/ms 14.36, pipelines/driver_ms 12.76, stage/render/graph_submit 9.81, encode//sum 9.52 |
| warm-up | 5.52 | 32.0 | pipelines/compile_ms 371, pipelines/front_ms 357, main/busy/ms 62.96, render/thread/ms 53.19, render/busy/ms 51.45, stage/main/update 20.95, stage/main/post_update 20.39, stage/render/render 18.84, render/graph/ms 16.71, pipelines/driver_ms 14.03, stage/render/prepare_assets 13.41, encode//sum 12.69 |
| warm-up | 5.56 | 37.3 | pipelines/compile_ms 501, pipelines/front_ms 476, render/thread/ms 57.67, render/busy/ms 56.19, main/busy/ms 53.26, stage/render/prepare_assets 25.95, pipelines/driver_ms 24.96, stage/main/update 18.41, stage/render/render 18.03, render/graph/ms 16.17, stage/render/graph_submit 11.96, encode//sum 11.53 |
| warm-up | 5.68 | 33.9 | pipelines/compile_ms 245, pipelines/front_ms 238, main/busy/ms 47.88, render/thread/ms 44.97, render/busy/ms 43.31, stage/render/render 16.18, stage/main/post_update 15.11, render/graph/ms 14.50, stage/main/update 13.24, stage/render/prepare_assets 10.98, stage/render/graph_submit 10.96, stage/main/pre_update 8.41 |
| warm-up | 5.73 | 30.2 | pipelines/compile_ms 813, pipelines/front_ms 793, render/thread/ms 49.14, render/busy/ms 47.73, main/busy/ms 36.99, pipelines/driver_ms 19.99, stage/render/render 18.57, render/graph/ms 16.84, stage/main/post_update 16.14, stage/render/graph_submit 12.18, encode//sum 10.49, stage/main/update 10.36 |
| warm-up | 5.99 | 33.4 | pipelines/compile_ms 122, pipelines/front_ms 115, main/busy/ms 55.53, render/thread/ms 49.08, render/busy/ms 47.52, stage/main/update 21.81, stage/render/render 21.19, stage/main/post_update 19.77, render/graph/ms 19.52, stage/render/graph_submit 13.07, stage/render/prepare_assets 9.61, encode//sum 8.13 |
| warm-up | 6.08 | 37.1 | pipelines/compile_ms 573, pipelines/front_ms 553, main/busy/ms 60.04, render/thread/ms 53.35, render/busy/ms 52.09, stage/main/post_update 29.16, pipelines/driver_ms 20.22, stage/render/render 19.65, render/graph/ms 18.17, stage/main/update 16.66, stage/render/graph_submit 14.15, encode//sum 11.71 |
| warm-up | 6.11 | 30.3 | pipelines/compile_ms 939, pipelines/front_ms 909, main/busy/ms 57.95, render/thread/ms 57.10, render/busy/ms 55.57, pipelines/driver_ms 30.09, stage/main/update 22.30, stage/render/render 22.01, stage/main/post_update 20.45, render/graph/ms 20.28, stage/render/graph_submit 11.38, stage/render/camera_driver 8.70 |
| warm-up | 6.30 | 38.6 | pipelines/compile_ms 635, pipelines/front_ms 617, main/busy/ms 54.48, render/thread/ms 53.30, render/busy/ms 51.91, stage/main/update 28.84, pipelines/driver_ms 17.96, stage/render/render 16.03, render/graph/ms 14.45, stage/main/post_update 14.21, stage/render/graph_submit 10.43, encode//sum 9.12 |
| warm-up | 6.34 | 43.5 | pipelines/compile_ms 974, pipelines/front_ms 947, render/thread/ms 76.11, render/busy/ms 74.66, main/busy/ms 67.18, stage/main/update 35.04, pipelines/driver_ms 27.08, stage/main/post_update 18.97, stage/render/prepare_assets 16.88, stage/render/render 15.38, render/graph/ms 13.78, stage/render/prepare_resources 12.16 |
| warm-up | 6.38 | 37.2 | pipelines/compile_ms 578, pipelines/front_ms 561, render/thread/ms 77.18, render/busy/ms 75.80, main/busy/ms 72.16, stage/main/update 39.62, stage/render/prepare_assets 24.45, stage/render/render 17.16, stage/main/post_update 16.38, pipelines/driver_ms 16.09, render/graph/ms 15.61, encode//sum 11.42 |
| warm-up | 6.41 | 36.3 | pipelines/compile_ms 590, pipelines/front_ms 573, render/thread/ms 67.69, main/busy/ms 67.52, render/busy/ms 66.35, stage/main/update 33.06, stage/render/prepare_assets 19.55, stage/main/post_update 18.27, stage/render/render 18.22, pipelines/driver_ms 17.52, render/graph/ms 16.65, stage/render/graph_submit 11.59 |
| warm-up | 6.46 | 32.6 | pipelines/compile_ms 395, pipelines/front_ms 390, main/busy/ms 49.78, render/thread/ms 44.26, render/busy/ms 41.96, stage/main/update 22.17, stage/render/render 20.85, render/graph/ms 18.15, stage/main/post_update 17.64, stage/render/graph_submit 12.39, encode//sum 11.95, encode/submit 8.48 |
| warm-up | 6.53 | 38.8 | pipelines/compile_ms 176, pipelines/front_ms 168, render/thread/ms 58.50, render/busy/ms 57.09, main/busy/ms 48.21, stage/render/prepare_assets 21.62, stage/main/post_update 18.36, stage/main/update 16.56, stage/render/render 16.15, render/graph/ms 14.35, encode//sum 9.98, stage/render/graph_submit 9.62 |
| warm-up | 6.58 | 30.3 | pipelines/compile_ms 163, pipelines/front_ms 157, render/thread/ms 47.67, render/busy/ms 46.53, main/busy/ms 41.69, stage/render/prepare_assets 22.30, stage/main/update 17.29, stage/main/post_update 12.58, stage/render/render 10.62, render/graph/ms 9.45, encode//sum 7.41, stage/render/graph_submit 6.62 |
| warm-up | 6.65 | 29.0 | main/busy/ms 48.81, render/thread/ms 42.54, render/busy/ms 41.53, stage/main/update 30.86, stage/render/render 15.37, render/graph/ms 14.15, stage/main/post_update 10.64, encode//sum 9.65, stage/render/graph_submit 9.58, stage/render/prepare_assets 8.09, character/finish/ms 6.62, encode/submit 5.20 |
| warm-up | 6.69 | 42.6 | main/busy/ms 63.64, render/thread/ms 61.65, render/busy/ms 60.37, stage/main/update 26.86, stage/render/render 24.85, render/graph/ms 23.07, stage/render/graph_submit 18.32, stage/main/fixed_main_loop 17.43, stage/main/post_update 14.68, stage/render/prepare_assets 14.11, encode/finish_wall 12.53, encode/pass:point_shadow_atlas_static_capture/sum 10.46 |
| warm-up | 6.75 | 29.3 | render/thread/ms 54.74, render/busy/ms 53.57, main/busy/ms 38.98, stage/render/render 24.27, render/graph/ms 22.91, stage/render/graph_submit 19.58, stage/main/update 16.73, encode/finish_wall 12.80, stage/render/prepare_assets 11.87, stage/main/post_update 11.47, encode//sum 8.19, encode/pass:point_shadow_atlas_live_indirect/sum 7.02 |
| warm-up | 7.00 | 30.0 | render/thread/ms 40.57, render/busy/ms 39.49, main/busy/ms 38.97, stage/render/render 20.61, render/graph/ms 19.33, stage/main/update 16.82, stage/main/post_update 15.99, stage/render/graph_submit 14.72, encode//sum 10.55, encode/submit 8.80, stage/render/prepare_assets 6.38, encode/finish_wall 5.93 |
| measure | 10.05 | 34.2 | main/busy/ms 35.98, render/thread/ms 29.00, render/busy/ms 28.08, stage/main/post_update 24.34, stage/render/render 16.10, render/graph/ms 15.06, stage/render/graph_submit 12.46, encode/finish_wall 7.87, encode//sum 6.73, encode/pass:point_shadow_atlas_static_capture/sum 5.94, encode/submit 4.63, stage/main/update 4.54 |
| measure | 30.05 | 32.4 | main/busy/ms 33.08, render/thread/ms 27.46, render/busy/ms 26.60, stage/main/post_update 22.24, stage/render/render 16.24, render/graph/ms 15.13, stage/render/graph_submit 12.42, encode/finish_wall 7.68, encode//sum 7.62, encode/pass:point_shadow_atlas_static_capture/sum 6.19, encode/submit 4.79, stage/main/update 4.40 |
| measure | 40.06 | 31.8 | main/busy/ms 32.82, render/thread/ms 28.03, render/busy/ms 26.92, stage/main/post_update 22.45, stage/render/render 17.62, render/graph/ms 16.36, stage/render/graph_submit 13.33, encode/finish_wall 8.62, encode//sum 6.96, encode/pass:point_shadow_atlas_static_capture/sum 6.86, stage/main/update 5.27, encode/submit 4.75 |

## Run

- `D:\Gamedev\Bevyrrowind\bevyrrowind\target\profiling\bevyrrowind.exe` view Balmora --hour 22 --weather clear --bench benchmarks/exterior_balmora.json --ab shadow.lamp.v2=true,false --camera -267.3,4.3,212.6,-292.8,4.0,222.8 --resolution 2560x1440 --bench-out target/perf\v2_ab_street_grid\balmora_night@2560x1440_--camera_-267.3_4.3_212.6_-292.8_4.0_222.8_ab-1 --bench-baseline none
- before the run: GPU 0%, CPU 9%
- during the run: other processes 6% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1104 pmon samples)
- focus: clean
- nvidia-smi over the window (192 samples): GPU load **87%** (min 64%) · 2625 MHz (min 2625) · memory 8101 MHz · 85.7 W · 76 °C (max 82) · VRAM 7523 MiB · throttled 100% of samples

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
- `render.upscaling=quality (preset: sg.post high`
- `owner: 2026-11-17: DLSS Quality on High (DLSS auto picks Performance at 2560x1440, 3.69 MP)`
- `the frame target is 1440p + DLSS Quality)`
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
