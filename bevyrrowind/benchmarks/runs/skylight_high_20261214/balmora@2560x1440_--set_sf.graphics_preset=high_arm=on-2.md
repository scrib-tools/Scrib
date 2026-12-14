# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 854 frames over 15.0 s · **median 17.61 ms (57 fps)** · mean 17.57 · p95 19.72 · p99 20.55 (1% low 49 fps) · worst 27.28 ms · 1 spikes over 1.5× median · 4.0 stutters/min (work 0.0/min)
- warm-up: 205 frames over 3.7 s, worst 24.4 ms
- hitches (> 44.0 ms): **0** measured, 0 in warm-up
- timed GPU passes: 15.85 ms of a 17.57 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 17.61 ms, limit 11 ms
- pass worst frame 27.28 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 5.016 | 5.022 | 5.309 | 1.00 | 0.081 |
| dlss_super_resolution | 2.203 | 2.206 | 2.491 | 1.00 | 0.182 |
| sky_visibility | 1.011 | 1.013 | 1.370 | 1.00 | 0.004 |
| early prepass | 0.803 | 0.804 | 1.176 | 1.00 | 0.097 |
| water_caustics | 0.794 | 0.795 | 1.155 | 1.00 | 0.017 |
| main_transmissive_pass_3d | 0.655 | 0.656 | 1.042 | 1.00 | 0.007 |
| clouds_irradiance | 0.654 | 0.654 | 0.665 | 1.00 | 0.001 |
| sun_visibility | 0.542 | 0.543 | 0.899 | 1.00 | 0.007 |
| clouds_trace | 0.440 | 0.441 | 0.458 | 1.00 | 0.001 |
| atmosphere_luts | 0.406 | 0.406 | 0.751 | 1.00 | 0.003 |
| atmos_froxel_inject | 0.386 | 0.387 | 1.140 | 1.00 | 0.001 |
| ssao | 0.350 | 0.351 | 0.706 | 1.00 | 0.007 |
| bloom | 0.342 | 0.342 | 0.504 | 1.00 | 0.060 |
| water_velocity | 0.324 | 0.324 | 0.315 | 1.00 | 0.001 |
| clouds_composite | 0.244 | 0.244 | 0.244 | 1.00 | 0.002 |
| water_fft | 0.144 | 0.144 | 0.139 | 1.00 | 0.003 |
| water_sspr | 0.130 | 0.130 | 0.130 | 1.00 | 0.002 |
| clouds_resolve | 0.127 | 0.127 | 0.131 | 1.00 | 0.001 |
| uniform_allocation | 0.124 | 0.124 | 0.151 | 1.00 | 0.021 |
| upscaling | 0.122 | 0.122 | 0.127 | 1.00 | 0.004 |
| render_sky | 0.118 | 0.118 | 0.116 | 1.00 | 0.001 |
| gpu_instance_materialization | 0.097 | 0.097 | 0.094 | 1.00 | 0.004 |
| bin_unpacking | 0.093 | 0.093 | 0.115 | 1.00 | 0.015 |
| tonemapping | 0.091 | 0.091 | 0.093 | 1.00 | 0.003 |
| surface_trail | 0.080 | 0.080 | 0.079 | 1.00 | 0.002 |
| clustering | 0.069 | 0.069 | 0.077 | 1.00 | 0.020 |
| clouds_shadow | 0.065 | 0.065 | 0.073 | 1.00 | 0.003 |
| early_mesh_preprocessing | 0.063 | 0.063 | 0.088 | 1.00 | 0.004 |
| lightprobe_irradiance_map | 0.053 | 0.420 | 0.421 | 0.13 | 0.001 |
| water_snapshot | 0.052 | 0.052 | 0.089 | 1.00 | 0.001 |
| lightprobe_radiance_map | 0.029 | 0.234 | 0.237 | 0.13 | 0.003 |
| atmos_froxel_integrate | 0.029 | 0.029 | 0.032 | 1.00 | 0.001 |
| per_view_shadow_pass | 0.028 | 0.028 | 0.045 | 1.00 | 0.007 |
| main_transparent_pass_3d | 0.024 | 0.024 | 0.038 | 1.00 | 0.170 |
| water_mips | 0.023 | 0.023 | 0.024 | 1.00 | 0.002 |
| range_unpacking | 0.021 | 0.021 | 0.026 | 1.00 | 0.003 |
| surface_exposure_far | 0.014 | 0.041 | 0.042 | 0.33 | 0.002 |
| surface_exposure | 0.013 | 0.044 | 0.042 | 0.29 | 0.001 |
| grass_generate | 0.012 | 0.012 | 0.015 | 1.00 | 0.003 |
| clouds_fog_light | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| atmosphere_environment | 0.010 | 0.010 | 0.014 | 1.00 | 0.003 |
| night_sky | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| grass_cull | 0.010 | 0.010 | 0.013 | 1.00 | 0.004 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| lightprobe_downsampling_first_pass | 0.002 | 0.018 | 0.014 | 0.13 | 0.001 |
| lightprobe_copy | 0.002 | 0.018 | 0.015 | 0.13 | 0.003 |
| auxiliary_views | 0.002 | 0.002 | 0.003 | 1.00 | 0.003 |
| lightprobe_downsampling_second_pass | 0.002 | 0.015 | 0.012 | 0.13 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.005 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 16.566 | 18.679 | 26.28 | 14147.7 |
| render/busy/ms | 8.391 | 9.903 | 18.65 | 7165.6 |
| stage/render/prepare_views | 7.710 | 9.812 | 11.83 | 6584.7 |
| render/acquire/ms | 7.652 | 9.752 | 11.78 | 6534.4 |
| main/busy/ms | 7.630 | 9.198 | 11.73 | 6516.3 |
| encode//sum | 6.521 | 9.209 | 47.35 | 5569.2 |
| stage/render/render | 5.650 | 7.003 | 17.34 | 4825.1 |
| render/graph/ms | 4.999 | 6.313 | 15.33 | 4269.5 |
| stage/render/graph_submit | 3.741 | 5.008 | 14.02 | 3195.1 |
| stage/main/post_update | 3.163 | 3.804 | 6.69 | 2701.2 |
| encode/submit | 2.305 | 3.052 | 4.40 | 1968.2 |
| stage/main/fixed_main_loop | 1.826 | 2.972 | 3.84 | 1559.2 |
| encode/finish_wall | 1.482 | 2.100 | 11.07 | 1265.3 |
| stage/main/update | 1.402 | 1.644 | 3.38 | 1197.6 |
| stage/render/camera_driver | 1.164 | 1.357 | 1.82 | 994.3 |
| encode/pass:shadow_directional_light/sum | 1.011 | 1.655 | 2.38 | 863.7 |
| encode/pass:early prepass/sum | 0.901 | 1.334 | 9.87 | 769.3 |
| encode/pass:main_opaque_pass_3d/sum | 0.834 | 1.215 | 9.53 | 712.3 |
| stage/render/prepare_resources | 0.633 | 0.788 | 1.07 | 541.0 |
| stage/render/prepare_write_phase_buffers | 0.580 | 0.807 | 1.02 | 494.9 |
| render/present/ms | 0.524 | 0.618 | 6.84 | 447.8 |
| stage/main/pre_update | 0.453 | 0.570 | 0.82 | 386.5 |
| stage/render/prepare_bind_groups | 0.406 | 0.578 | 0.77 | 346.4 |
| encode/pass:main_transparent_pass_3d/sum | 0.366 | 0.568 | 0.88 | 312.5 |
| stage/main/first | 0.360 | 0.432 | 1.30 | 307.4 |
| stage/render/prepare_assets | 0.294 | 0.376 | 1.52 | 251.3 |
| bigspace/total/ms | 0.275 | 0.351 | 0.68 | 234.6 |
| stage/render/prepare_flush | 0.271 | 0.368 | 0.63 | 231.8 |
| stage/render/prepare_meshes | 0.249 | 0.324 | 1.25 | 212.5 |
| stage/main/last | 0.247 | 0.345 | 2.57 | 210.6 |
| stage/render/extract_commands | 0.213 | 0.248 | 0.52 | 182.1 |
| controller/move/ms | 0.200 | 0.363 | 0.86 | 170.7 |
| stage/render/create_views | 0.193 | 0.243 | 0.51 | 164.6 |
| stage/render/prepare_batch_phases | 0.164 | 0.290 | 0.66 | 140.1 |
| encode/pass:main_transmissive_pass_3d/sum | 0.147 | 0.233 | 0.40 | 125.4 |
| stream/drive/ms | 0.142 | 0.181 | 0.45 | 121.1 |
| stream/tick/ms | 0.114 | 0.146 | 0.31 | 97.5 |
| stage/render/specialize | 0.100 | 0.125 | 3.23 | 85.5 |
| bigspace/high_precision/ms | 0.095 | 0.118 | 0.34 | 81.0 |
| stage/render/queue | 0.082 | 0.109 | 2.18 | 70.4 |
| stage/render/phase_sort | 0.078 | 0.100 | 0.26 | 66.4 |
| anim/evaluate_cpu/ms | 0.072 | 0.086 | 0.40 | 61.2 |
| bigspace/low_precision/ms | 0.071 | 0.090 | 0.29 | 60.8 |
| encode/resolve_diagnostics/sum | 0.062 | 0.096 | 0.34 | 53.0 |
| controller/write/ms | 0.053 | 0.066 | 0.31 | 45.6 |
| anim/evaluate/ms | 0.051 | 0.067 | 0.38 | 43.8 |
| physics/step/ms | 0.051 | 0.077 | 0.26 | 43.8 |
| controller/feed/ms | 0.043 | 0.057 | 0.28 | 37.0 |
| stage/render/prepare_collect_phase_buffers | 0.041 | 0.066 | 0.24 | 34.8 |
| terrain/update/ms | 0.036 | 0.047 | 0.19 | 31.0 |
| stage/render/cleanup | 0.029 | 0.040 | 0.26 | 24.4 |
| weather/map/ms | 0.027 | 0.036 | 0.15 | 23.3 |
| encode/camera_driver_span_begin/sum | 0.023 | 0.036 | 0.34 | 19.9 |
| encode/camera_driver_span_end/sum | 0.023 | 0.035 | 0.38 | 19.5 |
| weather/eval/ms | 0.010 | 0.014 | 0.15 | 8.6 |
| script/update/ms | 0.009 | 0.010 | 0.04 | 7.3 |
| script/input/ms | 0.006 | 0.007 | 0.03 | 4.9 |
| controller/avoid/ms | 0.006 | 0.009 | 0.03 | 4.9 |
| anim/apply/ms | 0.004 | 0.006 | 0.03 | 3.8 |
| far/select/ms | 0.004 | 0.004 | 0.03 | 3.1 |
| script/ui/ms | 0.003 | 0.004 | 0.02 | 2.8 |
| stream/poll_models/ms | 0.002 | 0.002 | 0.02 | 1.5 |
| stream/assets_ready/ms | 0.001 | 0.002 | 0.06 | 1.2 |
| character/finish/ms | 0.001 | 0.002 | 0.00 | 1.0 |
| stream/promote/ms | 0.001 | 0.001 | 0.00 | 0.8 |
| stage/render/prepare | 0.001 | 0.003 | 0.02 | 0.8 |
| weather/fx/ms | 0.001 | 0.001 | 0.01 | 0.8 |
| shapes/activate/ms | 0.001 | 0.001 | 0.00 | 0.6 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.00 | 0.5 |
| terrain/select/ms | 0.000 | 0.001 | 0.00 | 0.3 |
| weather/apply/ms | 0.000 | 0.001 | 0.00 | 0.3 |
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
| crowd/c1/count | count | 122 | 122 | 122 |
| crowd/c1/joints/count | count | 4848 | 4848 | 4848 |
| crowd/c1/meshes/count | count | 1080 | 1080 | 1080 |
| crowd/c2/count | count | 284 | 284 | 284 |
| crowd/c2/joints/count | count | 4948 | 4948 | 4948 |
| crowd/c2/meshes/count | count | 1381 | 1381 | 1381 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 181 | 181 | 181 |
| crowd/joints_extracted/count | count | 146 | 181 | 67 |
| crowd/joints_uploaded/count | count | 4512 | 4512 | 4512 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 40.3 k | 40.3 k | 40.3 k |
| encode//max | ms | 0.66 | 10.87 | 1.22 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.34 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.38 | 0.02 |
| encode/finish_critical | ms | 1.09 | 10.87 | 1.32 |
| encode/pass:early prepass/max | ms | 0.86 | 9.87 | 1.07 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.80 | 9.53 | 0.56 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.14 | 0.40 | 0.11 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.35 | 0.88 | 0.48 |
| encode/pass:shadow_directional_light/max | ms | 0.96 | 2.38 | 1.32 |
| encode/resolve_diagnostics/max | ms | 0.06 | 0.34 | 0.06 |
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
| frame/work/ms | ms | 16.46 | 18.95 | 16.75 |
| gpu/timed/ms | ms | 16.46 | 18.95 | 16.75 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1445 | 1445 | 1445 |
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
| phases/shadow/batch_sets | count | 5 | 46 | 5 |
| phases/shadow/bins | count | 897 | 1514 | 897 |
| phases/shadow/instance_batches | count | 4 | 16 | 4 |
| phases/shadow/instance_draws | count | 5861 | 23.4 k | 5861 |
| phases/shadow/instance_slots | count | 49.2 k | 196.6 k | 49.2 k |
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
| preprocess/bind_groups | count | 7 | 73 | 7 |
| preprocess/bind_groups_created | count | 2 | 64 | 2 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 9 | 5 |
| preprocess/bind_groups_reused | count | 126 | 126 | 126 |
| process/cpu_usage | % | 22.60 | 38.46 | 25.12 |
| process/mem_usage | GiB | 3.53 | 3.58 | 3.57 |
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
| skin/blocks_changed/count | count | 6 | 7 | 3 |
| skin/blocks_skipped/count | count | 175 | 180 | 178 |
| skin/blocks_walked/count | count | 6 | 7 | 3 |
| skin/joint_bytes_written/bytes | bytes | 10.2 k | 12.5 k | 6912 |
| skin/joints_written/count | count | 160 | 196 | 108 |
| skin/upload_writes/count | count | 4 | 5 | 4 |
| started_load_count |  | 5322 | 5324 | 5324 |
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
| system/cpu_usage | % | 28.24 | 48.57 | 28.06 |
| system/mem_usage | % | 47.99 | 48.13 | 48.07 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2526 | 2526 | 2526 |
| textures/images | count | 2030 | 2030 | 2030 |
| views/all/batch_sets | count | 65 | 106 | 65 |
| views/all/bins | count | 3147 | 3764 | 3147 |
| views/all/count | count | 5 | 8 | 5 |
| views/all/instance_batches | count | 12 | 24 | 12 |
| views/all/instance_draws | count | 17.6 k | 35.2 k | 17.6 k |
| views/all/instance_slots | count | 147.5 k | 294.9 k | 147.5 k |
| views/all/items | count | 9411 | 14.4 k | 9411 |
| views/all/pipelines | count | 78 | 85 | 78 |
| views/all/pipelines_distinct | count | 65 | 65 | 65 |
| views/all/work_items | count | 153.9 k | 309.5 k | 153.9 k |
| views/cascade/batch_sets | count | 5 | 46 | 5 |
| views/cascade/bins | count | 897 | 1514 | 897 |
| views/cascade/count | count | 4 | 7 | 4 |
| views/cascade/instance_batches | count | 4 | 16 | 4 |
| views/cascade/instance_draws | count | 5861 | 23.4 k | 5861 |
| views/cascade/instance_slots | count | 49.2 k | 196.6 k | 49.2 k |
| views/cascade/items | count | 3203 | 8166 | 3203 |
| views/cascade/pipelines | count | 28 | 35 | 28 |
| views/cascade/work_items | count | 49.2 k | 204.8 k | 49.2 k |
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
| anim/events/count | count | 0.17 | 3 | 144 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 3 |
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
| encode//count | count | 32.58 | 35 | 27.8 k |
| encode/bind_walk/init_textures | count | 7261 | 12.2 k | 6.20 M |
| encode/bind_walk/init_textures_skipped | count | 45.6 k | 52.8 k | 38.92 M |
| encode/bind_walk/inits | count | 537 | 651 | 458.6 k |
| encode/bind_walk/inits_skipped | count | 132 | 142 | 112.3 k |
| encode/bind_walk/merge_textures | count | 7174 | 12.0 k | 6.13 M |
| encode/bind_walk/merge_textures_skipped | count | 6529 | 12.3 k | 5.58 M |
| encode/bind_walk/merges | count | 107 | 127 | 91.6 k |
| encode/bind_walk/merges_skipped | count | 115 | 132 | 98.4 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 854 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 854 |
| encode/pass:early prepass/count | count | 1 | 1 | 854 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 854 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 854 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 854 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 854 |
| encode/queue/command_buffers | count | 42.58 | 45 | 36.4 k |
| encode/queue/submits | count | 2 | 2 | 1708 |
| encode/queue/write_buffer/bytes | bytes | 1.07 M | 2.79 M | 914.30 M |
| encode/queue/write_buffer/calls | count | 242 | 318 | 206.6 k |
| encode/queue/write_buffer_with/bytes | bytes | 38.8 k | 38.8 k | 33.12 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 7686 |
| encode/queue/write_texture/bytes | bytes | 20.4 k | 8.39 M | 17.41 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 857 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 854 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 1.06 | 2 | 901 |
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
| surface/deform_captures | count | 1 | 1 | 854 |
| surface/deform_casters | count | 1 | 1 | 854 |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.00 | 1 | 1 |
| surface/shelter_redraws | count | 0.00 | 1 | 1 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 44.0 ms; slowest 0, time order; churn = this frame + the one before)

(none)

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=high --resolution 2560x1440 --bench-out target/perf\skylight_high_20261214\balmora@2560x1440_--set_sf.graphics_preset=high_arm=on-2 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 12%
- during the run: other processes 6% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (322 pmon samples)
- focus: clean
- nvidia-smi over the window (58 samples): GPU load **98%** (min 98%) · 2625 MHz (min 2625) · memory 8101 MHz · 89.8 W · 79 °C (max 81) · VRAM 5940 MiB · throttled 100% of samples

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
