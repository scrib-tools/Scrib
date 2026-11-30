# `exterior_balmora`

- ab: shadow.lamp.v2 A=true B=false: 10 x 5.0 s phases (ABAB), first A+B cycle and 0.50 s per phase discarded, 4 pair(s) kept · bench_ground: false · build: release · camera: [-267.3, 4.3, 212.6] -> [-292.8, 4.0, 222.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.v2=off (command line: perf ab: phase 9 B); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); swim.breath.damage_per_s=3 (mod: fSuffocationDamage); swim.breath.hold_s=20 (mod: fHoldBreathTime); swim.breath.submerged_fraction=1.1111112 (mod: 1 / fSwimHeightScale); swim.enter_fraction=0.9 (mod: fSwimHeightScale); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 4343 frames over 50.0 s · **median 11.57 ms (86 fps)** · mean 11.51 · p95 13.94 · p99 15.82 (1% low 63 fps) · worst 29.30 ms · 20 spikes over 1.5× median · 24.0 stutters/min (work 8.4/min)
- warm-up: 335 frames over 11.6 s, worst 2723.7 ms
- hitches (> 28.9 ms): **1** measured, 101 in warm-up
- timed GPU passes: 7.33 ms of a 11.51 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 11.57 ms, limit 11 ms
- pass worst frame 29.30 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| dlss_super_resolution | 1.974 | 2.143 | 2.686 | 0.92 | 0.179 |
| main_opaque_pass_3d | 1.173 | 1.273 | 1.621 | 0.92 | 0.067 |
| water_caustics | 0.518 | 0.562 | 0.699 | 0.92 | 0.016 |
| early prepass | 0.362 | 0.393 | 0.389 | 0.92 | 0.094 |
| bloom | 0.324 | 0.351 | 0.680 | 0.92 | 0.067 |
| atmosphere_luts | 0.322 | 0.350 | 0.340 | 0.92 | 0.004 |
| atmos_froxel_inject | 0.278 | 0.302 | 0.605 | 0.92 | 0.001 |
| water_velocity | 0.226 | 0.245 | 0.241 | 0.92 | 0.002 |
| water_sspr | 0.194 | 0.211 | 0.201 | 0.92 | 0.003 |
| ssao | 0.177 | 0.192 | 0.203 | 0.92 | 0.007 |
| sun_visibility | 0.168 | 0.182 | 0.179 | 0.92 | 0.007 |
| point_shadow_atlas | 0.162 | 0.206 | 0.524 | 0.79 | 0.178 |
| main_transmissive_pass_3d | 0.150 | 0.163 | 0.165 | 0.92 | 0.009 |
| upscaling | 0.120 | 0.130 | 0.135 | 0.92 | 0.005 |
| water_fft | 0.115 | 0.125 | 0.128 | 0.92 | 0.003 |
| uniform_allocation | 0.111 | 0.120 | 0.143 | 0.92 | 0.025 |
| clouds_composite | 0.102 | 0.111 | 0.109 | 0.92 | 0.002 |
| gpu_instance_materialization | 0.086 | 0.094 | 0.097 | 0.92 | 0.004 |
| bin_unpacking | 0.086 | 0.094 | 0.112 | 0.92 | 0.018 |
| tonemapping | 0.080 | 0.087 | 0.090 | 0.92 | 0.004 |
| clouds_trace | 0.076 | 0.082 | 0.091 | 0.92 | 0.001 |
| early_mesh_preprocessing | 0.069 | 0.075 | 0.079 | 0.92 | 0.005 |
| surface_trail | 0.062 | 0.076 | 0.082 | 0.81 | 0.002 |
| clustering | 0.061 | 0.067 | 0.068 | 0.92 | 0.021 |
| render_sky | 0.055 | 0.060 | 0.059 | 0.92 | 0.002 |
| clouds_resolve | 0.046 | 0.050 | 0.051 | 0.92 | 0.001 |
| lightprobe_irradiance_map | 0.034 | 0.440 | 0.757 | 0.08 | 0.001 |
| atmos_froxel_integrate | 0.031 | 0.033 | 0.035 | 0.92 | 0.001 |
| water_snapshot | 0.022 | 0.024 | 0.032 | 0.92 | 0.002 |
| range_unpacking | 0.022 | 0.024 | 0.028 | 0.92 | 0.003 |
| night_sky | 0.021 | 0.023 | 0.024 | 0.92 | 0.002 |
| point_shadow_atlas/early_mesh_preprocessing | 0.021 | 0.027 | 0.055 | 0.79 | 0.004 |
| water_mips | 0.021 | 0.022 | 0.023 | 0.92 | 0.002 |
| per_view_shadow_pass | 0.020 | 0.022 | 0.031 | 0.92 | 0.006 |
| lightprobe_radiance_map | 0.017 | 0.219 | 0.230 | 0.08 | 0.004 |
| clouds_fog_light | 0.012 | 0.013 | 0.013 | 0.92 | 0.002 |
| atmosphere_environment | 0.011 | 0.012 | 0.012 | 0.92 | 0.003 |
| point_shadow_atlas/uniform_allocation | 0.010 | 0.012 | 0.030 | 0.79 | 0.003 |
| main_transparent_pass_3d | 0.009 | 0.010 | 0.024 | 0.92 | 0.149 |
| point_shadow_atlas/range_unpacking | 0.008 | 0.010 | 0.022 | 0.79 | 0.002 |
| point_shadow_atlas/bin_unpacking | 0.008 | 0.010 | 0.022 | 0.79 | 0.002 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 0.92 | 0.003 |
| clouds_shadow | 0.003 | 0.003 | 0.004 | 0.92 | 0.003 |
| lightprobe_copy | 0.001 | 0.013 | 0.014 | 0.08 | 0.004 |
| lightprobe_downsampling_first_pass | 0.001 | 0.013 | 0.013 | 0.08 | 0.001 |
| auxiliary_views | 0.001 | 0.001 | 0.002 | 0.92 | 0.003 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.08 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.004 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| main/busy/ms | 10.455 | 11.720 | 16.81 | 45407.6 |
| render/thread/ms | 8.804 | 10.388 | 25.32 | 38235.9 |
| render/busy/ms | 8.215 | 9.677 | 21.61 | 35679.2 |
| stage/main/post_update | 5.783 | 6.558 | 8.98 | 25115.2 |
| stage/render/render | 5.198 | 6.442 | 18.29 | 22575.0 |
| render/graph/ms | 4.538 | 5.681 | 12.84 | 19707.6 |
| encode//sum | 3.406 | 4.062 | 8.96 | 14791.1 |
| stage/render/graph_submit | 3.173 | 4.234 | 11.10 | 13778.2 |
| encode/submit | 1.978 | 2.849 | 4.91 | 8591.2 |
| stage/main/update | 1.817 | 2.242 | 3.12 | 7891.9 |
| stage/main/fixed_main_loop | 1.307 | 2.071 | 3.34 | 5674.4 |
| stage/render/camera_driver | 1.290 | 1.523 | 2.33 | 5600.3 |
| encode/finish_wall | 1.227 | 1.783 | 7.26 | 5330.5 |
| stage/main/pre_update | 0.741 | 0.871 | 1.50 | 3219.0 |
| encode/pass:shadow_directional_light/sum | 0.687 | 1.046 | 2.00 | 2982.3 |
| encode/pass:early prepass/sum | 0.681 | 0.909 | 1.94 | 2956.7 |
| encode/pass:main_opaque_pass_3d/sum | 0.680 | 0.945 | 1.63 | 2953.9 |
| stage/render/prepare_resources | 0.589 | 0.757 | 1.27 | 2558.7 |
| bigspace/total/ms | 0.562 | 1.126 | 2.37 | 2441.0 |
| stage/render/prepare_write_phase_buffers | 0.551 | 0.728 | 1.14 | 2392.9 |
| render/present/ms | 0.498 | 0.610 | 11.69 | 2163.5 |
| stage/render/prepare_assets | 0.424 | 0.525 | 0.95 | 1839.9 |
| stage/render/prepare_bind_groups | 0.414 | 0.573 | 1.26 | 1798.3 |
| stage/render/prepare_meshes | 0.389 | 0.485 | 0.86 | 1690.0 |
| stage/main/first | 0.385 | 0.482 | 6.13 | 1670.5 |
| controller/feed/ms | 0.310 | 0.414 | 0.85 | 1347.4 |
| stage/render/prepare_flush | 0.308 | 0.495 | 2.23 | 1337.9 |
| encode/pass:point_shadow_atlas_live_indirect/sum | 0.277 | 1.498 | 4.71 | 1204.6 |
| encode/pass:main_transparent_pass_3d/sum | 0.250 | 0.348 | 0.72 | 1086.7 |
| stage/render/create_views | 0.239 | 0.305 | 0.66 | 1037.5 |
| stage/main/last | 0.234 | 0.278 | 4.05 | 1017.8 |
| bigspace/low_precision/ms | 0.207 | 0.323 | 2.16 | 899.1 |
| stage/render/extract_commands | 0.205 | 0.239 | 0.55 | 889.3 |
| encode/pass:point_shadow_atlas_live_movers/sum | 0.202 | 0.775 | 1.12 | 879.2 |
| stream/drive/ms | 0.179 | 0.243 | 0.58 | 778.0 |
| anim/evaluate/ms | 0.177 | 0.382 | 2.48 | 767.0 |
| stream/tick/ms | 0.146 | 0.203 | 0.55 | 635.2 |
| anim/evaluate_cpu/ms | 0.141 | 0.183 | 0.49 | 610.6 |
| stage/render/specialize | 0.140 | 0.200 | 0.49 | 609.9 |
| stage/render/queue | 0.140 | 0.202 | 0.50 | 609.0 |
| stage/render/prepare_views | 0.137 | 0.188 | 9.96 | 594.7 |
| stage/render/prepare_batch_phases | 0.116 | 0.297 | 2.56 | 505.2 |
| bigspace/high_precision/ms | 0.110 | 0.158 | 1.58 | 476.1 |
| encode/pass:main_transmissive_pass_3d/sum | 0.091 | 0.146 | 0.61 | 395.6 |
| render/acquire/ms | 0.091 | 0.120 | 9.90 | 393.2 |
| controller/write/ms | 0.066 | 0.086 | 0.40 | 288.3 |
| controller/move/ms | 0.059 | 0.109 | 0.42 | 255.9 |
| physics/step/ms | 0.049 | 0.091 | 0.28 | 212.3 |
| stage/render/prepare_collect_phase_buffers | 0.048 | 0.077 | 0.25 | 206.7 |
| encode/pass:point_shadow_atlas_static_capture/sum | 0.039 | 0.000 | 7.14 | 169.8 |
| terrain/update/ms | 0.038 | 0.048 | 0.19 | 163.7 |
| encode/resolve_diagnostics/sum | 0.032 | 0.043 | 0.24 | 136.9 |
| stage/render/phase_sort | 0.027 | 0.046 | 0.28 | 117.6 |
| stage/render/cleanup | 0.023 | 0.037 | 0.28 | 99.3 |
| anim/apply/ms | 0.018 | 0.022 | 0.50 | 78.9 |
| weather/map/ms | 0.016 | 0.021 | 0.10 | 69.2 |
| encode/camera_driver_span_begin/sum | 0.011 | 0.020 | 0.25 | 47.5 |
| weather/eval/ms | 0.010 | 0.014 | 0.16 | 44.6 |
| encode/camera_driver_span_end/sum | 0.010 | 0.019 | 0.27 | 42.1 |
| script/update/ms | 0.009 | 0.012 | 0.16 | 40.1 |
| controller/avoid/ms | 0.006 | 0.010 | 0.14 | 25.6 |
| script/ui/ms | 0.006 | 0.008 | 0.19 | 24.7 |
| script/input/ms | 0.005 | 0.006 | 0.16 | 21.4 |
| far/select/ms | 0.004 | 0.005 | 0.20 | 18.2 |
| stream/poll_models/ms | 0.004 | 0.005 | 0.24 | 15.4 |
| stream/assets_ready/ms | 0.002 | 0.002 | 0.02 | 6.5 |
| character/finish/ms | 0.001 | 0.002 | 0.02 | 6.1 |
| stream/promote/ms | 0.001 | 0.002 | 0.03 | 5.9 |
| weather/fx/ms | 0.001 | 0.002 | 0.03 | 4.5 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.02 | 3.2 |
| terrain/select/ms | 0.001 | 0.001 | 0.01 | 3.0 |
| shapes/activate/ms | 0.001 | 0.001 | 0.02 | 2.8 |
| stage/render/prepare | 0.001 | 0.003 | 0.02 | 2.6 |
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
| anim/a1/count | count | 1 | 1 | 0 |
| anim/a2/count | count | 6 | 9 | 8 |
| anim/a3/count | count | 467 | 469 | 466 |
| anim/characters/count | count | 474 | 476 | 474 |
| anim/evaluated/count | count | 13 | 15 | 13 |
| controller/movers/count | count | 16 | 18 | 16 |
| crowd/c0/count | count | 23 | 25 | 22 |
| crowd/c0/joints/count | count | 1130 | 1234 | 1075 |
| crowd/c0/meshes/count | count | 331 | 359 | 304 |
| crowd/c1/count | count | 123 | 124 | 124 |
| crowd/c1/joints/count | count | 4641 | 4696 | 4696 |
| crowd/c1/meshes/count | count | 986 | 1013 | 1013 |
| crowd/c2/count | count | 328 | 328 | 328 |
| crowd/c2/joints/count | count | 5373 | 5373 | 5373 |
| crowd/c2/meshes/count | count | 1541 | 1541 | 1541 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 154 | 156 | 154 |
| crowd/joints_extracted/count | count | 700 | 991 | 652 |
| crowd/joints_uploaded/count | count | 3246 | 3350 | 3246 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 46.8 k | 47.0 k | 46.8 k |
| encode//max | ms | 0.35 | 1.04 | 0.32 |
| encode/camera_driver_span_begin/max | ms | 0.01 | 0.25 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.01 | 0.27 | 0.01 |
| encode/finish_critical | ms | 0.86 | 7.14 | 0.75 |
| encode/pass:early prepass/max | ms | 0.70 | 1.16 | 0.49 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.71 | 1.36 | 0.75 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.08 | 0.61 | 0.08 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.25 | 0.69 | 0.35 |
| encode/pass:point_shadow_atlas_live_indirect/max | ms | 1.36 | 4.71 | 3.34 |
| encode/pass:point_shadow_atlas_live_movers/max | ms | 0.21 | 1.12 | 0.20 |
| encode/pass:point_shadow_atlas_static_capture/max | ms | 1.88 | 7.14 | 1.89 |
| encode/pass:shadow_directional_light/max | ms | 0.69 | 1.42 | 0.61 |
| encode/resolve_diagnostics/max | ms | 0.03 | 0.24 | 0.07 |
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
| frame/work/ms | ms | 10.66 | 21.61 | 10.01 |
| gpu/timed/ms | ms | 8.67 | 12.42 | 8.14 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1733 | 1733 | 1733 |
| groundcover/slots/capacity | count | 0 | 0 | 0 |
| groundcover/slots/capacity_bytes | bytes | 0 | 0 | 0 |
| groundcover/slots/live | count | 0 | 0 | 0 |
| groundcover/tiles/capped | count | 0 | 0 | 0 |
| groundcover/tiles/casting | count | 6 | 6 | 6 |
| groundcover/tiles/resident | count | 62 | 62 | 62 |
| groundcover/tiles/scattered | count | 62 | 62 | 62 |
| groundcover/tiles/unplaced | count | 0 | 0 | 0 |
| groundcover/upload/bytes | bytes | 0 | 0 | 0 |
| local_shadows/candidates | count | 13 | 14 | 0 |
| local_shadows/casters | count | 806 | 946 | 0 |
| local_shadows/cost | count | 167 | 256 | 0 |
| local_shadows/downsized | count | 10 | 13 | 0 |
| local_shadows/dynamic_draws | count | 6 | 15 | 0 |
| local_shadows/edge_faded | count | 0 | 0 | 0 |
| local_shadows/lights | count | 13 | 14 | 0 |
| local_shadows/live_fill_pct | % | 30.86 | 33.59 | 0 |
| local_shadows/no_tile | count | 0 | 0 | 0 |
| local_shadows/oldest_wait | count | 0 | 5 | 0 |
| local_shadows/queued | count | 0 | 63 | 0 |
| local_shadows/ready | count | 13 | 14 | 0 |
| local_shadows/scans | count | 358 | 821 | 0 |
| local_shadows/static_draws | count | 0 | 27 | 0 |
| local_shadows/static_fill_pct | % | 46.88 | 46.88 | 0 |
| local_shadows/unconfirmed | count | 18 | 53 | 0 |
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
| phases/opaque3d/batch_sets | count | 22 | 22 | 22 |
| phases/opaque3d/bins | count | 898 | 899 | 885 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5188 | 5188 | 5188 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 3144 | 3176 | 3162 |
| phases/opaque3d/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d/pipelines | count | 20 | 20 | 20 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 19 | 19 | 19 |
| phases/opaque3d_prepass/bins | count | 898 | 899 | 885 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5188 | 5188 | 5188 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 3144 | 3176 | 3162 |
| phases/opaque3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/pipelines | count | 17 | 17 | 17 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 122 | 239 | 93 |
| phases/shadow/bins | count | 858 | 1258 | 799 |
| phases/shadow/instance_batches | count | 4 | 116 | 8 |
| phases/shadow/instance_draws | count | 5773 | 167.4 k | 11.5 k |
| phases/shadow/instance_slots | count | 49.2 k | 1.43 M | 98.3 k |
| phases/shadow/items | count | 2451 | 2915 | 2287 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 68 | 187 | 38 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2347 | 2349 | 2347 |
| physics/items | count | 152 | 152 | 152 |
| physics/pending | count | 0 | 0 | 0 |
| physics/terrain/chunks | count | 60 | 60 | 60 |
| pipelines/total | count | 362 | 362 | 362 |
| pipelines/waiting | count | 0 | 0 | 0 |
| precache/draw_waiting | count | 0 | 0 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 8 | 179 | 40 |
| preprocess/bind_groups_created | count | 3 | 146 | 34 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 33 | 6 |
| preprocess/bind_groups_reused | count | 140 | 166 | 135 |
| process/cpu_usage | % | 24.15 | 39.29 | 25 |
| process/mem_usage | GiB | 3.23 | 3.28 | 3.25 |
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
| script/ctx/mw.legacy/mib | count | 0.42 | 0.42 | 0.42 |
| shadow_atlas/alloc_failures | count | 0 | 0 | 0 |
| shadow_atlas/captures | count | 0 | 6 | 0 |
| shadow_atlas/empty_faces | count | 0 | 0 | 0 |
| shadow_atlas/lamps | count | 13 | 14 | 13 |
| shadow_atlas/lamps_1024 | count | 3 | 3 | 3 |
| shadow_atlas/lamps_128 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_256 | count | 0 | 0 | 0 |
| shadow_atlas/lamps_512 | count | 10 | 11 | 10 |
| shadow_atlas/live_occ_pct | % | 28.12 | 67.19 | 31.25 |
| shadow_atlas/live_tiles | count | 18 | 37 | 20 |
| shadow_atlas/mover_draws | count | 1 | 6 | 4 |
| shadow_atlas/movers | count | 143 | 217 | 143 |
| shadow_atlas/moving_lamps | count | 2 | 3 | 2 |
| shadow_atlas/render/blits | count | 3 | 15 | 3 |
| shadow_atlas/render/clears | count | 0 | 27 | 0 |
| shadow_atlas/render/lamps | count | 13 | 14 | 13 |
| shadow_atlas/render/live_direct | count | 3 | 15 | 3 |
| shadow_atlas/render/live_indirect | count | 0 | 6 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 25 | 0 |
| shadow_atlas/render/views | count | 22 | 31 | 8 |
| shadow_atlas/resizes | count | 0 | 0 | 0 |
| shadow_atlas/static_occ_pct | % | 46.88 | 46.88 | 46.88 |
| shadow_atlas/static_tiles | count | 66 | 66 | 66 |
| shadow_atlas/step_downs | count | 0 | 0 | 0 |
| shadow_atlas/upgrade_failures | count | 0 | 0 | 0 |
| shadow_atlas/views | count | 7 | 31 | 8 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 13 | 21 | 12 |
| skin/blocks_skipped/count | count | 141 | 146 | 142 |
| skin/blocks_walked/count | count | 13 | 17 | 12 |
| skin/joint_bytes_written/bytes | bytes | 50.4 k | 59.9 k | 52.2 k |
| skin/joints_written/count | count | 788 | 936 | 816 |
| skin/upload_writes/count | count | 4 | 7 | 4 |
| started_load_count |  | 5502 | 5509 | 5509 |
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
| system/cpu_usage | % | 31.75 | 51.93 | 29.79 |
| system/mem_usage | % | 58.34 | 58.62 | 58.27 |
| terrain/patches | count | 514 | 514 | 514 |
| textures/gpu_mib | MiB | 2569 | 2569 | 2569 |
| textures/images | count | 2107 | 2107 | 2107 |
| views/all/batch_sets | count | 181 | 298 | 152 |
| views/all/bins | count | 2836 | 3250 | 2765 |
| views/all/count | count | 25 | 35 | 11 |
| views/all/instance_batches | count | 12 | 124 | 16 |
| views/all/instance_draws | count | 17.3 k | 179.0 k | 23.1 k |
| views/all/instance_slots | count | 147.5 k | 1.52 M | 196.6 k |
| views/all/items | count | 9147 | 9609 | 9017 |
| views/all/pipelines | count | 117 | 236 | 87 |
| views/all/pipelines_distinct | count | 70 | 76 | 68 |
| views/all/work_items | count | 154.7 k | 1.53 M | 205.7 k |
| views/cascade/batch_sets | count | 11 | 33 | 29 |
| views/cascade/bins | count | 690 | 723 | 636 |
| views/cascade/count | count | 3 | 3 | 2 |
| views/cascade/instance_batches | count | 4 | 8 | 8 |
| views/cascade/instance_draws | count | 5773 | 11.5 k | 11.5 k |
| views/cascade/instance_slots | count | 49.2 k | 98.3 k | 98.3 k |
| views/cascade/items | count | 2170 | 2217 | 2124 |
| views/cascade/pipelines | count | 24 | 27 | 23 |
| views/cascade/work_items | count | 49.4 k | 100.5 k | 100.4 k |
| views/lamp_face/batch_sets | count | 104 | 207 | 64 |
| views/lamp_face/bins | count | 216 | 556 | 163 |
| views/lamp_face/count | count | 22 | 31 | 8 |
| views/lamp_face/culled | count | 0 | 0 | 0 |
| views/lamp_face/drawn | count | 0 | 0 | 0 |
| views/lamp_face/instance_batches | count | 0 | 108 | 0 |
| views/lamp_face/instance_draws | count | 0 | 155.9 k | 0 |
| views/lamp_face/instance_slots | count | 0 | 1.33 M | 0 |
| views/lamp_face/items | count | 319 | 698 | 163 |
| views/lamp_face/pipelines | count | 44 | 163 | 15 |
| views/lamp_face/revealed | count | 0 | 0 | 0 |
| views/lamp_face/work_items | count | 135 | 1.33 M | 64 |
| views/main/batch_sets | count | 59 | 59 | 59 |
| views/main/bins | count | 1992 | 1994 | 1966 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 11.5 k | 11.5 k | 11.5 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 6694 | 6758 | 6730 |
| views/main/pipelines | count | 49 | 49 | 49 |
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
| anim/bones_written/count | count | 95.95 | 213 | 416.7 k |
| anim/events/count | count | 0.04 | 2 | 162 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 6 |
| assets/Image/removed | count | 0 | 0 | 0 |
| assets/Mesh/added | count | 0 | 0 | 0 |
| assets/Mesh/removed | count | 0 | 0 | 0 |
| assets/StandardMaterial/added | count | 0 | 0 | 0 |
| assets/StandardMaterial/modified | count | 0.35 | 1 | 1500 |
| assets/WorldAsset/added | count | 0 | 0 | 0 |
| assets/WorldAsset/removed | count | 0 | 0 | 0 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0 | 0 | 0 |
| character/finish/uploads | count | 0 | 0 | 0 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | -0.03 | 1 | -149 |
| encode//count | count | 30.13 | 60 | 130.8 k |
| encode/bind_walk/init_textures | count | 9309 | 63.6 k | 40.43 M |
| encode/bind_walk/init_textures_skipped | count | 48.4 k | 106.0 k | 210.16 M |
| encode/bind_walk/inits | count | 492 | 897 | 2.14 M |
| encode/bind_walk/inits_skipped | count | 116 | 161 | 502.1 k |
| encode/bind_walk/merge_textures | count | 9244 | 63.5 k | 40.15 M |
| encode/bind_walk/merge_textures_skipped | count | 7750 | 65.4 k | 33.66 M |
| encode/bind_walk/merges | count | 115 | 223 | 499.7 k |
| encode/bind_walk/merges_skipped | count | 105 | 202 | 455.2 k |
| encode/camera_driver_span_begin/count | count | 1 | 2 | 4343 |
| encode/camera_driver_span_end/count | count | 1 | 2 | 4343 |
| encode/pass:early prepass/count | count | 1 | 2 | 4343 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 2 | 4343 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 2 | 4343 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 2 | 4343 |
| encode/pass:point_shadow_atlas_live_indirect/count | count | 0.20 | 1 | 868 |
| encode/pass:point_shadow_atlas_live_movers/count | count | 0.64 | 1 | 2794 |
| encode/pass:point_shadow_atlas_static_capture/count | count | 0.02 | 1 | 70 |
| encode/pass:shadow_directional_light/count | count | 1 | 2 | 4343 |
| encode/queue/command_buffers | count | 40.99 | 80 | 178.0 k |
| encode/queue/submits | count | 2 | 4 | 8686 |
| encode/queue/write_buffer/bytes | bytes | 2.32 M | 8.53 M | 10.07 G |
| encode/queue/write_buffer/calls | count | 262 | 474 | 1.14 M |
| encode/queue/write_buffer_with/bytes | bytes | 172.4 k | 344.8 k | 748.80 M |
| encode/queue/write_buffer_with/calls | count | 9 | 18 | 39.1 k |
| encode/queue/write_texture/bytes | bytes | 863 | 589.9 k | 3.75 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 4349 |
| encode/resolve_diagnostics/count | count | 1 | 2 | 4343 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 0.69 | 2 | 3000 |
| physics/steps_dropped | count | 0 | 0 | 0 |
| pipelines/after_reveal | count | 0 | 0 | 0 |
| pipelines/created | count | 0 | 0 | 0 |
| precache/hit | count | 0.00 | 1 | 1 |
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
| surface/deform_captures | count | 0.75 | 1 | 3251 |
| surface/deform_casters | count | 24.26 | 33 | 105.4 k |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 28.9 ms; slowest 64, time order; churn = this frame + the one before)

| phase | t s | frame ms | churn |
|---|---:|---:|---|
| warm-up | 2.72 | 2723.7 | main/busy/ms 2677, stage/main/post_update 2567, stage/main/pre_update 52.82, stage/main/update 50.34, stage/main/first 2.68, stage/main/last 1.05, surface/advance_cpu_ms 0.95, stream/drive/ms 0.53, stage/main/fixed_main_loop 0.43, surface/cell_upload_ms 0.29, stream/tick/ms 0.14, bigspace/total/ms 0.09 |
| warm-up | 3.54 | 812.8 | main/busy/ms 2733, stage/main/post_update 2601, render/thread/ms 746, render/busy/ms 583, stage/render/prepare_assets 506, stage/render/prepare_views 160, render/acquire/ms 160, stage/main/update 56.87, stage/main/pre_update 55.21, stage/render/create_views 53.91, stage/main/fixed_main_loop 13.30, stage/render/render 12.31 |
| warm-up | 3.66 | 104.8 | pipelines/compile_ms 315, pipelines/front_ms 287, render/thread/ms 109, pipelines/wait_ms 102, render/busy/ms 100, main/busy/ms 75.64, stage/render/prepare_assets 51.92, stage/render/render 36.82, terrain/update/ms 30.56, render/graph/ms 28.44, pipelines/driver_ms 28.30, stage/main/post_update 25.22 |
| warm-up | 3.81 | 141.1 | pipelines/wait_ms 2895, pipelines/compile_ms 1338, pipelines/front_ms 1255, render/thread/ms 209, render/busy/ms 200, main/busy/ms 162, pipelines/driver_ms 83.11, stage/render/prepare_assets 65.05, stage/main/fixed_main_loop 54.81, stage/main/post_update 52.48, stage/render/render 44.06, stage/render/prepare_resources 43.19 |
| warm-up | 3.91 | 102.0 | pipelines/wait_ms 11.6 k, pipelines/compile_ms 2140, pipelines/front_ms 2015, main/busy/ms 240, render/thread/ms 218, render/busy/ms 216, pipelines/driver_ms 125, stage/main/fixed_main_loop 89.52, stage/main/update 64.93, stage/render/prepare_resources 55.89, stage/main/post_update 48.30, stage/render/prepare_assets 42.63 |
| warm-up | 4.06 | 149.2 | pipelines/wait_ms 9638, pipelines/compile_ms 3539, pipelines/front_ms 3365, render/thread/ms 221, render/busy/ms 219, pipelines/driver_ms 175, main/busy/ms 155, stage/render/prepare_assets 95.78, stage/main/update 68.42, stage/main/fixed_main_loop 44.02, stage/render/prepare_flush 41.30, stage/render/prepare_bind_groups 22.40 |
| warm-up | 4.10 | 43.1 | pipelines/compile_ms 2630, pipelines/front_ms 2499, pipelines/wait_ms 859, render/thread/ms 162, render/busy/ms 159, pipelines/driver_ms 130, stage/render/prepare_assets 86.39, main/busy/ms 81.91, stage/render/prepare_flush 38.64, stage/render/render 23.00, stage/main/post_update 21.18, render/graph/ms 20.70 |
| warm-up | 4.21 | 59.2 | pipelines/compile_ms 634, pipelines/front_ms 552, encode//sum 248, pipelines/wait_ms 187, pipelines/driver_ms 81.79, render/thread/ms 80.97, render/busy/ms 78.86, main/busy/ms 77.41, stage/main/post_update 57.42, stage/render/render 55.54, render/graph/ms 53.37, stage/render/graph_submit 50.43 |
| warm-up | 4.29 | 65.8 | pipelines/compile_ms 1016, pipelines/front_ms 969, render/thread/ms 69.08, render/busy/ms 62.64, main/busy/ms 50.70, pipelines/driver_ms 47.63, stage/render/prepare_assets 34.67, pipelines/wait_ms 28.38, stage/render/render 23.92, stage/main/post_update 21.47, render/graph/ms 17.61, stage/main/update 12.56 |
| warm-up | 4.38 | 59.6 | pipelines/compile_ms 319, pipelines/front_ms 307, render/thread/ms 83.59, stage/render/render 46.89, render/busy/ms 45.88, render/present/ms 37.51, stage/render/prepare_assets 30.82, main/busy/ms 25.35, pipelines/driver_ms 12.90, render/graph/ms 9.04, stage/main/update 8.46, stage/main/post_update 7.30 |
| warm-up | 4.43 | 37.3 | pipelines/compile_ms 849, pipelines/front_ms 763, pipelines/driver_ms 85.95, render/thread/ms 37.19, main/busy/ms 37.02, render/busy/ms 35.08, stage/render/render 23.04, render/graph/ms 20.98, encode//sum 19.57, stage/render/graph_submit 17.48, stage/main/update 15.37, encode/submit 13.31 |
| warm-up | 4.51 | 49.4 | pipelines/compile_ms 479, pipelines/front_ms 458, render/thread/ms 58.56, render/busy/ms 56.03, main/busy/ms 49.91, stage/render/render 24.28, render/graph/ms 21.89, stage/main/update 21.41, stage/main/post_update 21.28, pipelines/driver_ms 20.88, stage/render/prepare_assets 18.24, stage/render/graph_submit 18.21 |
| warm-up | 4.56 | 48.7 | pipelines/compile_ms 543, pipelines/front_ms 523, render/thread/ms 85.17, render/busy/ms 80.01, main/busy/ms 60.87, stage/render/prepare_assets 35.69, pipelines/driver_ms 20.42, stage/main/post_update 20.39, stage/render/render 20.12, render/graph/ms 17.76, stage/main/fixed_main_loop 14.73, stage/main/update 14.67 |
| warm-up | 4.66 | 97.0 | pipelines/compile_ms 1161, pipelines/front_ms 1126, render/thread/ms 138, render/busy/ms 134, main/busy/ms 64.81, stage/render/prepare_assets 62.94, stage/render/prepare_write_phase_buffers 36.94, pipelines/driver_ms 34.49, stage/main/pre_update 17.51, stage/main/fixed_main_loop 16.17, stage/render/render 14.31, stage/main/update 12.84 |
| warm-up | 4.70 | 43.6 | pipelines/compile_ms 1380, pipelines/front_ms 1337, render/thread/ms 138, render/busy/ms 137, main/busy/ms 68.77, stage/render/prepare_assets 57.00, pipelines/driver_ms 42.84, stage/render/prepare_write_phase_buffers 36.54, stage/main/pre_update 23.46, stage/main/post_update 18.54, stage/render/prepare_flush 15.26, stage/main/update 14.06 |
| warm-up | 4.77 | 66.0 | pipelines/compile_ms 1165, pipelines/front_ms 1128, render/thread/ms 107, render/busy/ms 106, main/busy/ms 92.36, stage/render/prepare_assets 62.97, pipelines/driver_ms 36.58, stage/main/update 30.36, stage/main/pre_update 25.11, stage/main/post_update 25.02, stage/render/prepare_flush 16.45, pipelines/wait_ms 13.64 |
| warm-up | 4.88 | 76.5 | pipelines/compile_ms 1339, pipelines/front_ms 1305, render/thread/ms 84.33, main/busy/ms 83.96, render/busy/ms 82.37, pipelines/wait_ms 47.47, stage/render/prepare_assets 40.38, pipelines/driver_ms 34.16, stage/main/post_update 29.56, stage/main/update 23.78, stage/render/prepare_resources 19.64, stage/main/pre_update 16.26 |
| warm-up | 4.93 | 53.1 | pipelines/compile_ms 1838, pipelines/front_ms 1792, render/thread/ms 106, render/busy/ms 104, main/busy/ms 76.99, pipelines/wait_ms 55.87, pipelines/driver_ms 46.32, stage/render/render 37.17, render/graph/ms 35.41, stage/render/prepare_assets 35.40, stage/main/post_update 34.70, stage/main/update 26.27 |
| warm-up | 4.98 | 43.6 | pipelines/compile_ms 1454, pipelines/front_ms 1416, pipelines/wait_ms 173, main/busy/ms 146, render/thread/ms 93.13, render/busy/ms 91.16, stage/main/update 74.86, stage/render/render 45.49, render/graph/ms 43.29, pipelines/driver_ms 38.10, stage/main/post_update 33.61, stage/main/fixed_main_loop 30.29 |
| warm-up | 5.09 | 116.4 | pipelines/compile_ms 1945, pipelines/front_ms 1896, pipelines/wait_ms 241, main/busy/ms 123, render/thread/ms 96.66, render/busy/ms 94.41, stage/main/update 76.54, stage/render/prepare_assets 55.60, pipelines/driver_ms 49.48, stage/main/fixed_main_loop 27.73, stage/render/render 27.45, render/graph/ms 24.94 |
| warm-up | 5.15 | 41.5 | pipelines/compile_ms 568, pipelines/front_ms 551, main/busy/ms 54.02, render/thread/ms 41.21, render/busy/ms 38.84, stage/main/update 22.71, pipelines/driver_ms 16.99, stage/render/render 14.54, pipelines/wait_ms 13.59, stage/main/fixed_main_loop 12.82, render/graph/ms 12.32, stage/main/post_update 11.74 |
| warm-up | 5.20 | 49.7 | pipelines/compile_ms 442, pipelines/front_ms 424, render/thread/ms 73.08, render/busy/ms 69.18, main/busy/ms 58.38, pipelines/wait_ms 54.78, stage/main/update 27.05, stage/main/post_update 19.37, pipelines/driver_ms 17.70, stage/render/render 14.88, render/graph/ms 13.17, stage/render/prepare_assets 10.77 |
| warm-up | 5.26 | 58.9 | pipelines/wait_ms 198, pipelines/compile_ms 190, pipelines/front_ms 179, render/thread/ms 106, render/busy/ms 102, main/busy/ms 79.38, stage/main/update 44.56, stage/main/post_update 21.19, stage/render/prepare_resources 20.25, stage/render/render 19.96, render/graph/ms 18.23, stream/drive/ms 15.09 |
| warm-up | 5.32 | 63.9 | pipelines/compile_ms 1588, pipelines/front_ms 1540, pipelines/wait_ms 474, render/thread/ms 120, render/busy/ms 118, main/busy/ms 97.20, pipelines/driver_ms 47.82, stage/main/update 47.13, stage/main/post_update 32.93, stage/render/render 24.88, render/graph/ms 23.03, stage/render/prepare_resources 22.66 |
| warm-up | 5.37 | 44.0 | pipelines/compile_ms 2009, pipelines/front_ms 1945, pipelines/wait_ms 433, render/thread/ms 104, render/busy/ms 102, main/busy/ms 97.45, pipelines/driver_ms 63.79, stage/main/update 39.92, stage/main/post_update 34.40, stage/render/render 28.03, render/graph/ms 25.81, stage/render/graph_submit 20.98 |
| warm-up | 5.44 | 38.5 | pipelines/compile_ms 776, pipelines/front_ms 749, render/thread/ms 67.84, render/busy/ms 65.86, main/busy/ms 62.53, pipelines/wait_ms 56.91, pipelines/driver_ms 27.56, stage/render/render 25.76, stage/main/post_update 24.79, render/graph/ms 23.51, stage/main/update 23.20, stage/render/graph_submit 17.79 |
| warm-up | 5.59 | 43.4 | pipelines/compile_ms 706, pipelines/front_ms 637, pipelines/driver_ms 68.80, main/busy/ms 52.81, render/thread/ms 50.47, render/busy/ms 48.44, stage/main/post_update 21.88, stage/render/render 18.93, render/graph/ms 16.54, stage/render/prepare_assets 15.11, stage/main/update 14.63, stage/render/graph_submit 10.77 |
| warm-up | 5.67 | 39.4 | pipelines/compile_ms 643, pipelines/front_ms 630, main/busy/ms 69.47, render/thread/ms 60.09, render/busy/ms 58.44, stage/main/update 29.84, stage/main/post_update 23.30, stage/render/render 20.84, render/graph/ms 18.93, stage/render/prepare_assets 18.65, encode//sum 14.41, stage/render/graph_submit 14.11 |
| warm-up | 5.83 | 92.3 | pipelines/compile_ms 467, pipelines/front_ms 459, main/busy/ms 104, render/thread/ms 77.33, render/busy/ms 75.47, stage/main/post_update 52.07, stage/main/update 33.63, stage/render/prepare_assets 20.16, stage/render/render 16.79, render/graph/ms 14.69, stage/render/prepare_resources 11.95, stage/render/prepare_flush 11.56 |
| warm-up | 5.91 | 56.7 | pipelines/compile_ms 1062, pipelines/front_ms 1035, main/busy/ms 70.65, render/thread/ms 51.42, render/busy/ms 49.41, stage/main/update 29.37, pipelines/driver_ms 26.63, stage/render/prepare_assets 20.07, stage/main/fixed_main_loop 18.21, stage/render/render 17.28, stage/main/post_update 17.24, render/graph/ms 15.11 |
| warm-up | 6.00 | 44.7 | main/busy/ms 65.83, stage/main/update 39.81, render/thread/ms 33.61, render/busy/ms 31.80, pipelines/compile_ms 28.87, pipelines/front_ms 26.91, stage/render/render 16.75, render/graph/ms 14.69, stage/main/post_update 14.54, stage/render/graph_submit 10.58, encode//sum 8.88, stage/main/fixed_main_loop 6.56 |
| warm-up | 6.04 | 37.6 | main/busy/ms 51.88, render/thread/ms 46.33, render/busy/ms 44.36, pipelines/compile_ms 29.19, pipelines/front_ms 27.04, stage/main/update 20.06, stage/render/render 17.61, stage/main/post_update 16.35, render/graph/ms 15.38, encode//sum 10.12, stage/render/graph_submit 9.25, stage/render/prepare_assets 8.47 |
| warm-up | 6.13 | 41.3 | pipelines/compile_ms 652, pipelines/front_ms 636, main/busy/ms 84.69, stage/main/update 55.04, render/thread/ms 41.85, render/busy/ms 39.67, stage/render/render 19.29, render/graph/ms 16.89, stage/main/post_update 16.24, pipelines/driver_ms 16.15, stage/render/graph_submit 12.30, stage/render/prepare_assets 9.14 |
| warm-up | 6.19 | 58.2 | pipelines/compile_ms 503, pipelines/front_ms 487, main/busy/ms 87.14, render/thread/ms 54.13, render/busy/ms 49.69, stage/main/update 36.99, stage/main/post_update 28.34, stage/render/render 23.16, render/graph/ms 18.49, pipelines/driver_ms 15.62, stage/render/prepare_assets 14.94, stage/render/graph_submit 12.79 |
| warm-up | 6.23 | 44.7 | pipelines/compile_ms 1029, pipelines/driver_ms 809, pipelines/front_ms 220, pipelines/wait_ms 140, main/busy/ms 70.59, render/thread/ms 65.99, render/busy/ms 61.62, stage/main/post_update 28.33, stage/render/render 21.83, render/graph/ms 17.30, stage/main/fixed_main_loop 16.75, stage/render/prepare_assets 16.63 |
| warm-up | 6.27 | 37.8 | pipelines/compile_ms 953, pipelines/driver_ms 805, pipelines/front_ms 148, pipelines/wait_ms 139, render/thread/ms 71.16, main/busy/ms 70.58, render/busy/ms 69.36, stage/main/post_update 23.39, stage/main/fixed_main_loop 21.46, stage/render/render 18.07, render/graph/ms 16.14, stage/render/prepare_assets 13.89 |
| warm-up | 6.39 | 41.1 | pipelines/compile_ms 1484, pipelines/driver_ms 785, pipelines/front_ms 700, main/busy/ms 71.28, stage/main/update 47.72, render/thread/ms 30.64, render/busy/ms 29.18, stage/render/render 12.45, stage/main/post_update 11.19, render/graph/ms 10.81, encode//sum 7.86, stage/render/graph_submit 7.27 |
| warm-up | 6.43 | 38.7 | pipelines/compile_ms 2376, pipelines/driver_ms 1591, pipelines/front_ms 785, main/busy/ms 70.28, stage/main/update 48.16, render/thread/ms 36.29, render/busy/ms 34.81, stage/render/prepare_assets 10.95, stage/render/render 9.89, stage/main/post_update 8.90, render/graph/ms 8.33, stage/main/fixed_main_loop 7.99 |
| warm-up | 6.62 | 53.1 | main/busy/ms 68.63, pipelines/compile_ms 51.61, pipelines/front_ms 49.58, stage/main/update 42.57, render/thread/ms 31.92, render/busy/ms 30.40, stage/main/post_update 14.18, stage/render/render 13.22, render/graph/ms 11.50, encode//sum 8.13, stage/render/graph_submit 7.42, stage/main/fixed_main_loop 5.63 |
| warm-up | 6.71 | 37.5 | pipelines/compile_ms 696, pipelines/front_ms 677, main/busy/ms 69.49, stage/main/update 44.26, render/thread/ms 43.84, render/busy/ms 42.25, pipelines/driver_ms 18.81, stage/render/prepare_assets 13.13, stage/render/render 12.79, stage/main/post_update 11.63, render/graph/ms 11.00, stage/main/fixed_main_loop 8.39 |
| warm-up | 6.79 | 47.9 | pipelines/compile_ms 323, pipelines/front_ms 316, main/busy/ms 77.29, stage/main/update 52.82, render/thread/ms 35.24, render/busy/ms 33.88, stage/main/post_update 11.72, stage/render/render 11.40, render/graph/ms 9.69, stage/render/prepare_assets 9.45, stage/main/fixed_main_loop 8.74, encode//sum 8.25 |
| warm-up | 6.97 | 79.0 | pipelines/compile_ms 202, pipelines/front_ms 193, main/busy/ms 84.07, stage/main/update 54.24, render/thread/ms 50.13, render/busy/ms 48.53, stage/main/post_update 19.70, stage/render/render 15.61, render/graph/ms 13.84, stage/render/prepare_assets 11.07, pipelines/driver_ms 9.19, encode//sum 9.07 |
| warm-up | 7.07 | 45.4 | pipelines/compile_ms 693, pipelines/front_ms 678, main/busy/ms 101, stage/main/update 69.03, render/thread/ms 43.66, render/busy/ms 42.26, stage/main/post_update 16.80, stage/render/prepare_assets 16.26, pipelines/driver_ms 15.14, stage/render/render 12.80, render/graph/ms 11.11, encode//sum 8.49 |
| warm-up | 7.14 | 68.9 | pipelines/compile_ms 522, pipelines/front_ms 512, main/busy/ms 86.09, render/thread/ms 51.74, render/busy/ms 50.18, stage/main/update 46.52, stage/render/prepare_assets 18.88, stage/main/post_update 18.64, stage/render/render 11.85, render/graph/ms 10.41, pipelines/driver_ms 10.21, stage/main/fixed_main_loop 9.21 |
| warm-up | 7.18 | 39.2 | render/thread/ms 68.56, main/busy/ms 68.51, render/busy/ms 66.50, stage/main/update 27.69, stage/render/prepare_assets 26.51, stage/render/render 17.96, stage/main/post_update 17.66, render/graph/ms 15.86, stage/main/fixed_main_loop 13.68, stage/render/graph_submit 10.15, encode//sum 9.31, encode/submit 6.02 |
| warm-up | 7.25 | 38.4 | pipelines/compile_ms 166, pipelines/front_ms 161, main/busy/ms 59.32, render/thread/ms 53.80, render/busy/ms 51.92, stage/main/update 31.82, stage/render/prepare_assets 19.57, stage/render/render 17.09, render/graph/ms 14.83, stage/main/post_update 13.17, stage/render/graph_submit 10.03, encode//sum 9.29 |
| warm-up | 7.31 | 45.5 | main/busy/ms 58.25, render/thread/ms 56.01, render/busy/ms 54.38, stage/main/update 34.82, stage/render/render 22.75, render/graph/ms 20.85, stage/render/graph_submit 15.97, stage/main/post_update 13.96, stage/render/prepare_assets 10.36, encode/finish_wall 10.27, encode/pass:point_shadow_atlas_static_capture/sum 9.04, encode//sum 8.65 |
| warm-up | 7.40 | 51.2 | main/busy/ms 121, stage/main/update 81.88, render/thread/ms 56.17, render/busy/ms 54.53, stage/render/render 21.21, stage/main/fixed_main_loop 20.11, render/graph/ms 19.31, stage/render/graph_submit 15.93, stage/main/post_update 14.12, stage/render/prepare_assets 13.46, encode/finish_wall 9.92, encode/pass:point_shadow_atlas_static_capture/sum 9.34 |
| warm-up | 7.47 | 70.5 | main/busy/ms 104, stage/main/update 66.62, render/thread/ms 52.72, render/busy/ms 51.33, stage/render/prepare_assets 22.05, stage/main/fixed_main_loop 21.99, stage/render/render 13.64, render/graph/ms 12.10, stage/main/post_update 10.20, stage/render/graph_submit 8.87, encode//sum 7.71, encode/finish_wall 5.24 |
| warm-up | 7.56 | 37.5 | main/busy/ms 64.92, stage/main/update 45.58, render/thread/ms 23.06, render/busy/ms 21.69, stage/render/render 11.28, stage/main/post_update 10.17, render/graph/ms 9.69, encode//sum 7.84, stage/render/graph_submit 6.50, stage/main/fixed_main_loop 5.81, stream/drive/ms 4.40, encode/submit 4.29 |
| warm-up | 7.66 | 38.6 | main/busy/ms 74.61, stage/main/update 51.52, render/thread/ms 34.16, render/busy/ms 32.94, stage/main/post_update 12.68, stage/render/render 10.07, stage/render/prepare_assets 9.83, render/graph/ms 8.63, encode//sum 7.40, stage/render/graph_submit 5.71, stage/main/fixed_main_loop 5.68, stage/render/prepare_meshes 5.06 |
| warm-up | 7.74 | 40.2 | main/busy/ms 67.33, stage/main/update 42.81, render/thread/ms 29.22, render/busy/ms 27.92, stage/main/post_update 12.82, stage/render/render 9.18, encode//sum 7.92, render/graph/ms 7.76, stage/main/fixed_main_loop 6.80, stage/render/prepare_assets 5.91, stage/render/prepare_meshes 5.11, stage/render/graph_submit 4.38 |
| warm-up | 7.84 | 43.4 | main/busy/ms 75.57, stage/main/update 53.23, render/thread/ms 37.81, render/busy/ms 36.36, stage/main/post_update 12.40, stage/render/prepare_assets 10.28, stage/render/render 9.89, render/graph/ms 8.28, encode//sum 7.57, stage/render/prepare_meshes 6.42, stage/main/fixed_main_loop 5.44, stage/render/graph_submit 5.21 |
| warm-up | 7.92 | 42.5 | main/busy/ms 66.94, stage/main/update 41.90, render/thread/ms 32.10, render/busy/ms 30.87, stage/main/post_update 11.90, stage/render/prepare_assets 10.61, stage/render/render 9.11, stage/main/fixed_main_loop 8.68, render/graph/ms 7.72, encode//sum 7.35, stage/render/graph_submit 4.58, stage/render/prepare_meshes 3.92 |
| warm-up | 8.13 | 37.6 | main/busy/ms 74.17, stage/main/update 52.67, render/thread/ms 24.68, render/busy/ms 23.57, stage/main/post_update 11.77, stage/render/render 8.66, encode//sum 7.55, render/graph/ms 7.38, stage/main/fixed_main_loop 5.72, stage/render/prepare_assets 5.66, stage/render/graph_submit 4.28, stage/render/camera_driver 2.92 |
| warm-up | 8.16 | 37.9 | main/busy/ms 64.14, stage/main/update 39.99, render/thread/ms 23.79, render/busy/ms 22.58, stage/main/post_update 12.84, stage/render/render 8.47, encode//sum 7.23, render/graph/ms 7.11, stage/main/fixed_main_loop 5.46, stage/render/prepare_assets 4.58, stage/render/graph_submit 4.15, stage/render/prepare_meshes 2.94 |
| warm-up | 8.33 | 41.0 | main/busy/ms 55.01, stage/main/update 34.27, render/thread/ms 20.21, render/busy/ms 19.02, stage/main/post_update 11.23, stage/render/render 9.17, render/graph/ms 7.67, encode//sum 7.02, stage/main/fixed_main_loop 6.19, stage/render/graph_submit 4.59, stage/render/prepare_assets 3.92, stage/render/camera_driver 2.91 |
| warm-up | 8.41 | 41.6 | main/busy/ms 78.71, stage/main/update 59.97, render/thread/ms 23.70, render/busy/ms 22.63, stage/main/post_update 11.24, stage/render/render 8.21, encode//sum 7.05, render/graph/ms 7.00, stage/render/prepare_meshes 4.94, stage/main/fixed_main_loop 4.25, stage/render/graph_submit 3.97, stage/render/prepare_assets 3.18 |
| warm-up | 8.45 | 38.9 | main/busy/ms 54.65, stage/main/update 34.15, render/thread/ms 23.08, render/busy/ms 22.02, stage/main/post_update 11.24, stage/render/render 8.85, render/graph/ms 7.60, encode//sum 7.05, stage/main/fixed_main_loop 6.04, stage/render/graph_submit 4.40, stage/render/prepare_assets 3.36, stage/render/camera_driver 2.99 |
| warm-up | 8.64 | 38.3 | main/busy/ms 72.77, stage/main/update 55.21, render/thread/ms 19.05, render/busy/ms 17.84, stage/main/post_update 10.82, stage/render/render 10.69, render/graph/ms 9.24, encode//sum 6.77, stage/render/graph_submit 6.44, encode/submit 4.31, stage/main/fixed_main_loop 3.28, stage/render/camera_driver 2.61 |
| warm-up | 8.75 | 41.7 | main/busy/ms 66.15, stage/main/update 46.26, render/thread/ms 18.15, render/busy/ms 17.13, stage/main/post_update 10.74, stage/render/render 8.03, render/graph/ms 6.79, encode//sum 6.78, stage/main/fixed_main_loop 5.65, stage/render/graph_submit 3.84, stage/render/prepare_assets 3.59, stage/render/camera_driver 2.78 |
| warm-up | 9.24 | 41.5 | main/busy/ms 78.34, stage/main/update 58.47, render/thread/ms 19.07, render/busy/ms 17.96, stage/main/post_update 10.85, stage/render/render 8.43, encode//sum 7.37, render/graph/ms 7.13, stage/main/fixed_main_loop 5.86, stage/render/graph_submit 4.37, stage/render/prepare_assets 3.41, encode/finish_wall 2.60 |
| warm-up | 9.28 | 37.5 | main/busy/ms 77.34, stage/main/update 57.47, render/thread/ms 18.00, render/busy/ms 16.91, stage/main/post_update 10.70, stage/render/render 8.79, render/graph/ms 7.51, encode//sum 7.42, stage/main/fixed_main_loop 5.83, stage/render/graph_submit 4.84, encode/submit 2.68, stage/render/camera_driver 2.46 |
| warm-up | 9.32 | 42.6 | main/busy/ms 53.40, stage/main/update 32.33, render/thread/ms 18.95, render/busy/ms 17.87, stage/main/post_update 11.53, stage/render/render 9.06, render/graph/ms 7.81, encode//sum 7.50, stage/main/fixed_main_loop 6.19, stage/render/graph_submit 4.97, encode/submit 2.94, stage/render/prepare_assets 2.79 |

## Run

- `target/profiling/bench-v2.exe` view Balmora --hour 22 --weather clear --bench benchmarks/exterior_balmora.json --ab shadow.lamp.v2=true,false --camera -267.3,4.3,212.6,-292.8,4.0,222.8 --resolution 2560x1440 --bench-out target/perf\v2_balmora_street\balmora_night@2560x1440_--camera_-267.3_4.3_212.6_-292.8_4.0_222.8_ab-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 10%
- during the run: other processes 8% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (1147 pmon samples)
- focus: clean
- nvidia-smi over the window (192 samples): GPU load **82%** (min 72%) · 2625 MHz (min 2625) · memory 8101 MHz · 76.6 W · 72 °C (max 77) · VRAM 7611 MiB · throttled 100% of samples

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
