# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 899 frames over 15.0 s · **median 16.68 ms (60 fps)** · mean 16.69 · p95 18.70 · p99 19.38 (1% low 52 fps) · worst 21.36 ms · 0 spikes over 1.5× median · 0.0 stutters/min (work 0.0/min)
- warm-up: 204 frames over 3.4 s, worst 22.8 ms
- hitches (> 41.7 ms): **0** measured, 0 in warm-up
- timed GPU passes: 14.91 ms of a 16.69 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 16.68 ms, limit 11 ms
- pass worst frame 21.36 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 4.602 | 4.607 | 4.884 | 1.00 | 0.078 |
| dlss_super_resolution | 2.232 | 2.234 | 2.585 | 1.00 | 0.185 |
| sky_visibility | 0.958 | 0.959 | 1.330 | 1.00 | 0.004 |
| early prepass | 0.775 | 0.776 | 1.141 | 1.00 | 0.096 |
| clouds_irradiance | 0.656 | 0.657 | 0.664 | 1.00 | 0.002 |
| water_caustics | 0.631 | 0.632 | 0.996 | 1.00 | 0.017 |
| clouds_trace | 0.547 | 0.548 | 0.694 | 1.00 | 0.001 |
| sun_visibility | 0.538 | 0.538 | 0.900 | 1.00 | 0.007 |
| main_transmissive_pass_3d | 0.450 | 0.450 | 0.842 | 1.00 | 0.007 |
| atmosphere_luts | 0.406 | 0.406 | 0.771 | 1.00 | 0.003 |
| bloom | 0.348 | 0.348 | 0.695 | 1.00 | 0.062 |
| ssao | 0.340 | 0.341 | 0.359 | 1.00 | 0.007 |
| atmos_froxel_inject | 0.334 | 0.334 | 0.669 | 1.00 | 0.001 |
| clouds_composite | 0.227 | 0.227 | 0.222 | 1.00 | 0.002 |
| water_velocity | 0.195 | 0.195 | 0.186 | 1.00 | 0.001 |
| water_fft | 0.141 | 0.141 | 0.138 | 1.00 | 0.003 |
| water_sspr | 0.135 | 0.135 | 0.131 | 1.00 | 0.002 |
| clouds_resolve | 0.132 | 0.133 | 0.138 | 1.00 | 0.001 |
| upscaling | 0.123 | 0.123 | 0.147 | 1.00 | 0.004 |
| uniform_allocation | 0.120 | 0.120 | 0.150 | 1.00 | 0.021 |
| render_sky | 0.117 | 0.117 | 0.115 | 1.00 | 0.002 |
| gpu_instance_materialization | 0.099 | 0.099 | 0.092 | 1.00 | 0.004 |
| bin_unpacking | 0.092 | 0.093 | 0.114 | 1.00 | 0.015 |
| tonemapping | 0.087 | 0.087 | 0.090 | 1.00 | 0.003 |
| surface_trail | 0.075 | 0.075 | 0.073 | 1.00 | 0.002 |
| clustering | 0.073 | 0.074 | 0.079 | 1.00 | 0.020 |
| early_mesh_preprocessing | 0.062 | 0.062 | 0.088 | 1.00 | 0.004 |
| clouds_shadow | 0.058 | 0.058 | 0.062 | 1.00 | 0.003 |
| water_snapshot | 0.052 | 0.052 | 0.083 | 1.00 | 0.001 |
| lightprobe_irradiance_map | 0.052 | 0.414 | 0.414 | 0.12 | 0.001 |
| atmos_froxel_integrate | 0.030 | 0.030 | 0.032 | 1.00 | 0.001 |
| lightprobe_radiance_map | 0.029 | 0.231 | 0.232 | 0.12 | 0.003 |
| per_view_shadow_pass | 0.029 | 0.029 | 0.052 | 1.00 | 0.007 |
| water_mips | 0.025 | 0.025 | 0.024 | 1.00 | 0.002 |
| main_transparent_pass_3d | 0.023 | 0.023 | 0.029 | 1.00 | 0.174 |
| range_unpacking | 0.022 | 0.022 | 0.026 | 1.00 | 0.003 |
| surface_exposure_far | 0.016 | 0.048 | 0.042 | 0.33 | 0.002 |
| surface_exposure | 0.014 | 0.048 | 0.044 | 0.29 | 0.001 |
| grass_generate | 0.012 | 0.012 | 0.016 | 1.00 | 0.003 |
| atmosphere_environment | 0.012 | 0.012 | 0.015 | 1.00 | 0.003 |
| grass_cull | 0.011 | 0.011 | 0.013 | 1.00 | 0.004 |
| night_sky | 0.010 | 0.010 | 0.010 | 1.00 | 0.002 |
| clouds_fog_light | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| lightprobe_copy | 0.002 | 0.018 | 0.016 | 0.12 | 0.004 |
| auxiliary_views | 0.002 | 0.002 | 0.003 | 1.00 | 0.003 |
| lightprobe_downsampling_first_pass | 0.002 | 0.013 | 0.014 | 0.12 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.012 | 0.12 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.005 |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 15.674 | 17.747 | 20.20 | 14090.9 |
| render/busy/ms | 8.667 | 10.284 | 18.64 | 7791.3 |
| main/busy/ms | 7.704 | 8.822 | 16.30 | 6925.9 |
| encode//sum | 6.816 | 9.323 | 13.69 | 6127.6 |
| stage/render/prepare_views | 6.533 | 8.662 | 9.73 | 5873.3 |
| render/acquire/ms | 6.474 | 8.600 | 9.68 | 5820.3 |
| stage/render/render | 5.919 | 7.265 | 9.24 | 5321.3 |
| render/graph/ms | 5.257 | 6.582 | 8.20 | 4725.7 |
| stage/render/graph_submit | 3.986 | 5.274 | 6.70 | 3583.8 |
| stage/main/post_update | 3.351 | 4.232 | 6.10 | 3012.6 |
| encode/submit | 2.473 | 3.226 | 4.16 | 2223.2 |
| stage/main/fixed_main_loop | 1.681 | 1.946 | 4.10 | 1511.3 |
| encode/finish_wall | 1.559 | 2.225 | 3.56 | 1401.2 |
| stage/main/update | 1.410 | 1.679 | 3.25 | 1267.9 |
| stage/render/camera_driver | 1.174 | 1.367 | 2.02 | 1055.4 |
| encode/pass:shadow_directional_light/sum | 1.079 | 1.800 | 3.08 | 970.0 |
| encode/pass:early prepass/sum | 0.935 | 1.397 | 2.39 | 840.5 |
| encode/pass:main_opaque_pass_3d/sum | 0.874 | 1.339 | 1.91 | 786.0 |
| stage/render/prepare_resources | 0.641 | 0.818 | 1.14 | 576.5 |
| stage/render/prepare_write_phase_buffers | 0.585 | 0.791 | 1.07 | 525.8 |
| render/present/ms | 0.533 | 0.634 | 2.42 | 479.3 |
| stage/main/pre_update | 0.464 | 0.578 | 7.67 | 416.8 |
| stage/render/prepare_bind_groups | 0.408 | 0.589 | 1.48 | 366.5 |
| encode/pass:main_transparent_pass_3d/sum | 0.381 | 0.566 | 1.19 | 342.7 |
| stage/main/first | 0.359 | 0.428 | 1.38 | 322.9 |
| stage/render/prepare_assets | 0.296 | 0.374 | 1.57 | 265.9 |
| stage/render/prepare_flush | 0.281 | 0.459 | 0.69 | 252.5 |
| bigspace/total/ms | 0.278 | 0.349 | 1.17 | 250.0 |
| stage/main/last | 0.258 | 0.383 | 0.89 | 231.5 |
| stage/render/prepare_meshes | 0.246 | 0.323 | 1.42 | 221.3 |
| stage/render/extract_commands | 0.208 | 0.241 | 0.36 | 186.8 |
| stage/render/create_views | 0.199 | 0.247 | 0.51 | 179.0 |
| encode/pass:main_transmissive_pass_3d/sum | 0.162 | 0.251 | 0.98 | 145.2 |
| stage/render/prepare_batch_phases | 0.150 | 0.265 | 0.40 | 134.7 |
| stream/drive/ms | 0.143 | 0.175 | 0.44 | 128.3 |
| controller/move/ms | 0.138 | 0.254 | 0.42 | 124.1 |
| stream/tick/ms | 0.115 | 0.144 | 0.42 | 103.2 |
| stage/render/specialize | 0.102 | 0.126 | 3.46 | 91.9 |
| bigspace/high_precision/ms | 0.096 | 0.119 | 0.52 | 85.9 |
| stage/render/queue | 0.084 | 0.123 | 2.46 | 75.8 |
| stage/render/phase_sort | 0.080 | 0.109 | 0.26 | 72.1 |
| anim/evaluate_cpu/ms | 0.073 | 0.086 | 0.38 | 65.7 |
| bigspace/low_precision/ms | 0.073 | 0.093 | 0.91 | 65.2 |
| encode/resolve_diagnostics/sum | 0.066 | 0.102 | 0.28 | 59.3 |
| controller/write/ms | 0.053 | 0.067 | 0.20 | 48.0 |
| anim/evaluate/ms | 0.052 | 0.067 | 0.35 | 46.5 |
| physics/step/ms | 0.050 | 0.069 | 0.33 | 44.5 |
| controller/feed/ms | 0.046 | 0.060 | 0.25 | 41.7 |
| stage/render/prepare_collect_phase_buffers | 0.042 | 0.070 | 0.20 | 37.6 |
| terrain/update/ms | 0.036 | 0.047 | 0.16 | 32.8 |
| stage/render/cleanup | 0.030 | 0.042 | 0.26 | 26.9 |
| encode/camera_driver_span_begin/sum | 0.024 | 0.039 | 0.25 | 21.7 |
| encode/camera_driver_span_end/sum | 0.024 | 0.037 | 0.50 | 21.4 |
| weather/map/ms | 0.017 | 0.022 | 0.29 | 15.4 |
| weather/eval/ms | 0.009 | 0.012 | 0.04 | 8.3 |
| script/update/ms | 0.009 | 0.010 | 0.19 | 8.3 |
| script/input/ms | 0.006 | 0.007 | 0.19 | 5.5 |
| controller/avoid/ms | 0.006 | 0.007 | 0.07 | 5.0 |
| anim/apply/ms | 0.005 | 0.006 | 0.17 | 4.1 |
| far/select/ms | 0.004 | 0.004 | 0.22 | 3.4 |
| script/ui/ms | 0.004 | 0.005 | 0.14 | 3.2 |
| stream/poll_models/ms | 0.002 | 0.002 | 0.04 | 1.5 |
| stream/assets_ready/ms | 0.001 | 0.002 | 0.01 | 1.2 |
| character/finish/ms | 0.001 | 0.002 | 0.02 | 1.1 |
| stage/render/prepare | 0.001 | 0.003 | 0.07 | 1.0 |
| stream/promote/ms | 0.001 | 0.001 | 0.02 | 0.9 |
| weather/fx/ms | 0.001 | 0.002 | 0.01 | 0.9 |
| shapes/activate/ms | 0.001 | 0.001 | 0.02 | 0.6 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.00 | 0.6 |
| weather/apply/ms | 0.000 | 0.001 | 0.00 | 0.3 |
| terrain/select/ms | 0.000 | 0.001 | 0.00 | 0.3 |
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
| anim/a1/count | count | 0 | 0 | 0 |
| anim/a2/count | count | 0 | 0 | 0 |
| anim/a3/count | count | 414 | 414 | 414 |
| anim/characters/count | count | 414 | 414 | 414 |
| anim/evaluated/count | count | 7 | 7 | 7 |
| controller/movers/count | count | 7 | 7 | 7 |
| crowd/c0/count | count | 8 | 8 | 8 |
| crowd/c0/joints/count | count | 272 | 272 | 272 |
| crowd/c0/meshes/count | count | 48 | 48 | 48 |
| crowd/c1/count | count | 123 | 123 | 123 |
| crowd/c1/joints/count | count | 4880 | 4880 | 4880 |
| crowd/c1/meshes/count | count | 1088 | 1088 | 1088 |
| crowd/c2/count | count | 283 | 283 | 283 |
| crowd/c2/joints/count | count | 4916 | 4916 | 4916 |
| crowd/c2/meshes/count | count | 1373 | 1373 | 1373 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 181 | 181 | 181 |
| crowd/joints_extracted/count | count | 136 | 181 | 101 |
| crowd/joints_uploaded/count | count | 4512 | 4512 | 4512 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 40.3 k | 40.3 k | 40.3 k |
| encode//max | ms | 0.74 | 3.52 | 0.73 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.25 | 0.03 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.50 | 0.02 |
| encode/finish_critical | ms | 1.17 | 3.52 | 1.80 |
| encode/pass:early prepass/max | ms | 0.91 | 2.39 | 0.46 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.85 | 1.91 | 0.82 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.15 | 0.98 | 0.19 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.37 | 1.19 | 0.31 |
| encode/pass:shadow_directional_light/max | ms | 1.03 | 3.08 | 1.80 |
| encode/resolve_diagnostics/max | ms | 0.06 | 0.28 | 0.06 |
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
| frame/work/ms | ms | 15.56 | 18.64 | 15.36 |
| gpu/timed/ms | ms | 15.56 | 17.16 | 15.36 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1684 | 1684 | 1684 |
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
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 1931 | 1931 | 1931 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 217.5 k | 217.5 k | 217.5 k |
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
| phases/opaque3d/batch_sets | count | 23 | 23 | 23 |
| phases/opaque3d/bins | count | 877 | 877 | 877 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 5298 | 5298 | 5298 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2785 | 2785 | 2785 |
| phases/opaque3d/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d/pipelines | count | 21 | 21 | 21 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 19 | 19 | 19 |
| phases/opaque3d_prepass/bins | count | 877 | 877 | 877 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 5298 | 5298 | 5298 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2785 | 2785 | 2785 |
| phases/opaque3d_prepass/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d_prepass/pipelines | count | 17 | 17 | 17 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 5 | 46 | 35 |
| phases/shadow/bins | count | 897 | 1514 | 897 |
| phases/shadow/instance_batches | count | 4 | 16 | 12 |
| phases/shadow/instance_draws | count | 5861 | 23.4 k | 17.6 k |
| phases/shadow/instance_slots | count | 49.2 k | 196.6 k | 147.5 k |
| phases/shadow/items | count | 3203 | 8166 | 3203 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 28 | 35 | 28 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2134 | 2134 | 2134 |
| physics/items | count | 19 | 19 | 19 |
| physics/pending | count | 0 | 0 | 0 |
| physics/terrain/chunks | count | 52 | 52 | 52 |
| pipelines/total | count | 500 | 500 | 500 |
| pipelines/waiting | count | 0 | 0 | 0 |
| precache/draw_waiting | count | 0 | 0 | 0 |
| precache/limit | count | 1 | 1 | 1 |
| precache/outstanding | count | 0 | 0 | 0 |
| precache/pending_assets | count | 0 | 0 | 0 |
| precache/throttled | count | 0 | 0 | 0 |
| preprocess/bind_groups | count | 7 | 73 | 55 |
| preprocess/bind_groups_created | count | 2 | 64 | 48 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 9 | 7 |
| preprocess/bind_groups_reused | count | 126 | 126 | 126 |
| process/cpu_usage | % | 26.79 | 35.27 | 22.42 |
| process/mem_usage | GiB | 3.59 | 3.66 | 3.66 |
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
| script/ctx/mw.legacy/mib | count | 0.47 | 0.47 | 0.47 |
| shadow_atlas/render/blits | count | 0 | 0 | 0 |
| shadow_atlas/render/clears | count | 0 | 0 | 0 |
| shadow_atlas/render/lamps | count | 0 | 0 | 0 |
| shadow_atlas/render/live_direct | count | 0 | 0 | 0 |
| shadow_atlas/render/live_indirect | count | 0 | 0 | 0 |
| shadow_atlas/render/static_draws | count | 0 | 0 | 0 |
| shadow_atlas/render/views | count | 0 | 0 | 0 |
| shapes/proxies | count | 0 | 0 | 0 |
| shapes/sets | count | 0 | 0 | 0 |
| shapes/sync/ms | ms | 0 | 0 | 0 |
| skin/blocks_changed/count | count | 6 | 7 | 4 |
| skin/blocks_skipped/count | count | 175 | 179 | 177 |
| skin/blocks_walked/count | count | 6 | 7 | 4 |
| skin/joint_bytes_written/bytes | bytes | 10.2 k | 12.5 k | 9216 |
| skin/joints_written/count | count | 160 | 196 | 144 |
| skin/upload_writes/count | count | 4 | 5 | 3 |
| started_load_count |  | 5321 | 5323 | 5323 |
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
| stream/latency/s | s | 0.07 | 0.07 | 0.07 |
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
| system/cpu_usage | % | 34.08 | 43.86 | 28.48 |
| system/mem_usage | % | 48.06 | 48.27 | 48.27 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2526 | 2526 | 2526 |
| textures/images | count | 2030 | 2030 | 2030 |
| views/all/batch_sets | count | 65 | 106 | 95 |
| views/all/bins | count | 3147 | 3764 | 3147 |
| views/all/count | count | 5 | 8 | 5 |
| views/all/instance_batches | count | 12 | 24 | 20 |
| views/all/instance_draws | count | 17.6 k | 35.2 k | 29.3 k |
| views/all/instance_slots | count | 147.5 k | 294.9 k | 245.8 k |
| views/all/items | count | 9411 | 14.4 k | 9411 |
| views/all/pipelines | count | 78 | 85 | 78 |
| views/all/pipelines_distinct | count | 65 | 65 | 65 |
| views/all/work_items | count | 153.9 k | 309.5 k | 255.4 k |
| views/cascade/batch_sets | count | 5 | 46 | 35 |
| views/cascade/bins | count | 897 | 1514 | 897 |
| views/cascade/count | count | 4 | 7 | 4 |
| views/cascade/instance_batches | count | 4 | 16 | 12 |
| views/cascade/instance_draws | count | 5861 | 23.4 k | 17.6 k |
| views/cascade/instance_slots | count | 49.2 k | 196.6 k | 147.5 k |
| views/cascade/items | count | 3203 | 8166 | 3203 |
| views/cascade/pipelines | count | 28 | 35 | 28 |
| views/cascade/work_items | count | 49.2 k | 204.8 k | 150.6 k |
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
| views/main/batch_sets | count | 60 | 60 | 60 |
| views/main/bins | count | 2250 | 2250 | 2250 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 11.7 k | 11.7 k | 11.7 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 6208 | 6208 | 6208 |
| views/main/pipelines | count | 50 | 50 | 50 |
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
| world/meshes | count | 15.5 k | 15.5 k | 15.5 k |
| world/point_lights | count | 210 | 210 | 210 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 0 | 0 | 0 |
| anim/events/count | count | 0.19 | 4 | 167 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 2 |
| assets/Image/removed | count | 0 | 0 | 0 |
| assets/Mesh/added | count | 0 | 0 | 0 |
| assets/Mesh/removed | count | 0 | 0 | 0 |
| assets/StandardMaterial/added | count | 0 | 0 | 0 |
| assets/StandardMaterial/modified | count | 0.00 | 4 | 4 |
| assets/WorldAsset/added | count | 0 | 0 | 0 |
| assets/WorldAsset/removed | count | 0 | 0 | 0 |
| assets/cutout_decode/count | count | 0 | 0 | 0 |
| character/finish/count | count | 0 | 0 | 0 |
| character/finish/uploads | count | 0 | 0 | 0 |
| draws/skipped_late | count | 0 | 0 | 0 |
| ecs/entities_delta | count | -0.00 | 1 | -2 |
| encode//count | count | 32.57 | 35 | 29.3 k |
| encode/bind_walk/init_textures | count | 7259 | 12.2 k | 6.53 M |
| encode/bind_walk/init_textures_skipped | count | 53.3 k | 60.5 k | 47.90 M |
| encode/bind_walk/inits | count | 537 | 651 | 482.8 k |
| encode/bind_walk/inits_skipped | count | 140 | 150 | 125.4 k |
| encode/bind_walk/merge_textures | count | 7172 | 12.0 k | 6.45 M |
| encode/bind_walk/merge_textures_skipped | count | 6526 | 12.3 k | 5.87 M |
| encode/bind_walk/merges | count | 107 | 127 | 96.4 k |
| encode/bind_walk/merges_skipped | count | 119 | 136 | 107.2 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 899 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 899 |
| encode/pass:early prepass/count | count | 1 | 1 | 899 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 899 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 899 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 899 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 899 |
| encode/queue/command_buffers | count | 42.57 | 45 | 38.3 k |
| encode/queue/submits | count | 2 | 2 | 1798 |
| encode/queue/write_buffer/bytes | bytes | 1.07 M | 2.80 M | 961.71 M |
| encode/queue/write_buffer/calls | count | 242 | 317 | 217.3 k |
| encode/queue/write_buffer_with/bytes | bytes | 38.8 k | 38.8 k | 34.87 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 8091 |
| encode/queue/write_texture/bytes | bytes | 10.0 k | 8.39 M | 9.02 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 901 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 899 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 1.00 | 2 | 901 |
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
| surface/deform_captures | count | 1 | 1 | 899 |
| surface/deform_casters | count | 1 | 1 | 899 |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.00 | 1 | 1 |
| surface/shelter_redraws | count | 0.00 | 1 | 1 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 41.7 ms; slowest 0, time order; churn = this frame + the one before)

(none)

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=high --weather cloudy --resolution 2560x1440 --bench-out target/perf\storm_clouds_20261214\balmora@2560x1440_--set_sf.graphics_preset=high_arm=cloudy-4 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 18%
- during the run: other processes 7% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (345 pmon samples)
- focus: clean
- nvidia-smi over the window (58 samples): GPU load **98%** (min 98%) · 2625 MHz (min 2625) · memory 8101 MHz · 90.5 W · 79 °C (max 81) · VRAM 5682 MiB · throttled 100% of samples

## Tunables

- `anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03`
- `framework default 0.5))`
- `combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4`
- `was mw.combat.poise.broken_s))`
- `combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md`
- `was mw.combat.poise.per_mv, BG-126))`
- `combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4`
- `was mw.combat.poise.regen_delay_s))`
- `combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4`
- `was mw.combat.poise.regen_per_s))`
- `exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5)`
- `1.2 at the framework's 0.5)`
- `exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings))`
- `exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2))`
- `exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30`
- `-3.1 at 21:00, where the exposure floor holds (framework default -1.9))`
- `exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0)`
- `caves read brighter, -2.6 in the one read)`
- `exposure.mode=schedule (command line: benchmark or screenshot run)`
- `far.handoff_scale=1 (preset: sg.view_distance high`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice`
- `framework default off))`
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
- `render.emitter.flame.floor=0.25 (mod)`
- `render.emitter.flame.nits=115.19999694824219 (mod)`
- `render.emitter.glow.floor=0.25 (mod)`
- `render.emitter.glow.nits=115.19999694824219 (mod)`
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
- `sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open`
- `framework default off))`
- `surface.puddles=on (preset: sg.effects high`
- `industry: surface-weather.md "Budget")`
- `surface.shelter=on (preset: sg.effects high`
- `industry: surface-weather.md "Budget")`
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
