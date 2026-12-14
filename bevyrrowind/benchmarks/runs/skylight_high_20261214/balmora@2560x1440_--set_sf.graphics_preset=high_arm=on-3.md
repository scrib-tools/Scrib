# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=1 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=24 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=2 (preset: sg.view_distance high; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post high; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=on (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=medium (preset: sg.lighting high; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=high (preset: level requested); sg.effects=high (preset: level requested); sg.lighting=high (preset: level requested); sg.post=high (preset: level requested); sg.shadows=high (preset: level requested); sg.sky=high (preset: level requested); sg.textures=high (preset: level requested); sg.view_distance=high (preset: level requested); sg.water=high (preset: level requested); shadow.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=8192 (preset: sg.shadows high; guess: near lamps at 1024 (6 M texels per lamp) plus the rest at 128-512 for 48 lamps need ~25-35 M texels, over 4096^2 (16.8 M); 8192^2 Depth32Float is 256 MB (shadow fix F4)); shadow.lamp.contact=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows high; owner 2026-11-05 + measured: unshadowed lamps keep full reach and leak (lit look over short reach), so High shadows as many as the atlas holds; 16 vs 48 lamps no ms difference (ledger shadows 2026-11-22); Godot's default atlas holds 88 slots, 44 omni lights); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=205 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.16 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=on (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows high; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows high; owner 2026-11-29 (SH-39, High): the F5 arm 0.92 (cascade 0 to 10.9 m, texels 1.27 / 4.98 / 23.6 cm) looked a bit worse than 0.8 (2.15 / 6.40 / 23.6), especially from afar: 0.8 kept; a finer near cascade must not coarsen cascade 1 (more resolution or a 4th cascade, to measure)); sky.clouds.map_per_sample=on (preset: sg.sky high; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects high; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects high; industry: surface-weather.md "Budget"); texture.max_size_px=2048 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=32 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=5 (preset: sg.textures high; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=high (preset: sg.water high; industry: water.md "Performance budgets")
- 828 frames over 15.0 s · **median 18.09 ms (55 fps)** · mean 18.12 · p95 20.32 · p99 21.23 (1% low 47 fps) · worst 34.64 ms · 1 spikes over 1.5× median · 4.0 stutters/min (work 4.0/min)
- warm-up: 211 frames over 3.8 s, worst 30.9 ms
- hitches (> 45.2 ms): **0** measured, 0 in warm-up
- timed GPU passes: 16.26 ms of a 18.12 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 18.09 ms, limit 11 ms
- **FAIL** worst frame 34.64 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 5.172 | 5.178 | 5.610 | 1.00 | 0.082 |
| dlss_super_resolution | 2.289 | 2.292 | 2.788 | 1.00 | 0.182 |
| sky_visibility | 1.043 | 1.044 | 1.628 | 1.00 | 0.004 |
| water_caustics | 0.837 | 0.838 | 1.440 | 1.00 | 0.017 |
| early prepass | 0.816 | 0.817 | 1.434 | 1.00 | 0.096 |
| main_transmissive_pass_3d | 0.677 | 0.678 | 1.312 | 1.00 | 0.008 |
| clouds_irradiance | 0.652 | 0.653 | 0.668 | 1.00 | 0.002 |
| sun_visibility | 0.550 | 0.551 | 0.958 | 1.00 | 0.006 |
| clouds_trace | 0.443 | 0.443 | 0.462 | 1.00 | 0.001 |
| atmosphere_luts | 0.420 | 0.420 | 0.857 | 1.00 | 0.003 |
| ssao | 0.358 | 0.358 | 0.717 | 1.00 | 0.007 |
| bloom | 0.351 | 0.352 | 0.658 | 1.00 | 0.059 |
| atmos_froxel_inject | 0.350 | 0.351 | 0.684 | 1.00 | 0.001 |
| water_velocity | 0.340 | 0.340 | 0.651 | 1.00 | 0.001 |
| clouds_composite | 0.249 | 0.249 | 0.247 | 1.00 | 0.002 |
| water_fft | 0.149 | 0.149 | 0.139 | 1.00 | 0.003 |
| water_sspr | 0.138 | 0.138 | 0.130 | 1.00 | 0.002 |
| uniform_allocation | 0.133 | 0.133 | 0.153 | 1.00 | 0.022 |
| clouds_resolve | 0.127 | 0.127 | 0.132 | 1.00 | 0.001 |
| render_sky | 0.122 | 0.122 | 0.117 | 1.00 | 0.002 |
| upscaling | 0.121 | 0.121 | 0.123 | 1.00 | 0.004 |
| gpu_instance_materialization | 0.106 | 0.106 | 0.099 | 1.00 | 0.004 |
| bin_unpacking | 0.097 | 0.098 | 0.115 | 1.00 | 0.016 |
| tonemapping | 0.090 | 0.090 | 0.093 | 1.00 | 0.003 |
| surface_trail | 0.081 | 0.081 | 0.080 | 1.00 | 0.002 |
| clustering | 0.068 | 0.068 | 0.076 | 1.00 | 0.021 |
| clouds_shadow | 0.065 | 0.065 | 0.071 | 1.00 | 0.003 |
| early_mesh_preprocessing | 0.064 | 0.064 | 0.088 | 1.00 | 0.005 |
| water_snapshot | 0.052 | 0.052 | 0.089 | 1.00 | 0.001 |
| lightprobe_irradiance_map | 0.051 | 0.411 | 0.415 | 0.12 | 0.001 |
| lightprobe_radiance_map | 0.030 | 0.238 | 0.231 | 0.12 | 0.003 |
| atmos_froxel_integrate | 0.029 | 0.029 | 0.031 | 1.00 | 0.001 |
| per_view_shadow_pass | 0.028 | 0.028 | 0.045 | 1.00 | 0.007 |
| main_transparent_pass_3d | 0.026 | 0.026 | 0.035 | 1.00 | 0.174 |
| water_mips | 0.025 | 0.025 | 0.024 | 1.00 | 0.002 |
| range_unpacking | 0.021 | 0.021 | 0.028 | 1.00 | 0.003 |
| surface_exposure_far | 0.015 | 0.043 | 0.042 | 0.34 | 0.002 |
| surface_exposure | 0.013 | 0.041 | 0.042 | 0.30 | 0.001 |
| grass_generate | 0.012 | 0.012 | 0.015 | 1.00 | 0.003 |
| grass_cull | 0.012 | 0.012 | 0.013 | 1.00 | 0.004 |
| clouds_fog_light | 0.011 | 0.011 | 0.012 | 1.00 | 0.001 |
| atmosphere_environment | 0.010 | 0.010 | 0.013 | 1.00 | 0.003 |
| night_sky | 0.010 | 0.010 | 0.010 | 1.00 | 0.001 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| auxiliary_views | 0.002 | 0.002 | 0.003 | 1.00 | 0.003 |
| lightprobe_copy | 0.002 | 0.014 | 0.014 | 0.12 | 0.003 |
| lightprobe_downsampling_first_pass | 0.002 | 0.013 | 0.014 | 0.12 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.012 | 0.12 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.006 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 17.115 | 19.318 | 33.64 | 14171.2 |
| render/busy/ms | 8.497 | 9.893 | 26.19 | 7035.5 |
| stage/render/prepare_views | 8.161 | 10.512 | 11.99 | 6757.2 |
| render/acquire/ms | 8.100 | 10.438 | 11.89 | 6707.1 |
| main/busy/ms | 7.600 | 8.931 | 15.78 | 6292.9 |
| encode//sum | 6.661 | 9.040 | 14.67 | 5515.3 |
| stage/render/render | 5.702 | 6.855 | 23.07 | 4721.4 |
| render/graph/ms | 5.059 | 6.171 | 22.35 | 4188.5 |
| stage/render/graph_submit | 3.793 | 4.913 | 21.12 | 3141.0 |
| stage/main/post_update | 3.142 | 3.627 | 7.16 | 2601.4 |
| encode/submit | 2.299 | 2.914 | 4.95 | 1903.6 |
| stage/main/fixed_main_loop | 1.805 | 3.001 | 3.73 | 1494.4 |
| encode/finish_wall | 1.539 | 2.148 | 16.29 | 1274.0 |
| stage/main/update | 1.400 | 1.637 | 2.57 | 1159.0 |
| stage/render/camera_driver | 1.171 | 1.360 | 1.56 | 969.8 |
| encode/pass:shadow_directional_light/sum | 1.063 | 1.712 | 15.06 | 880.2 |
| encode/pass:early prepass/sum | 0.906 | 1.292 | 2.55 | 750.1 |
| encode/pass:main_opaque_pass_3d/sum | 0.843 | 1.201 | 1.61 | 698.2 |
| stage/render/prepare_resources | 0.647 | 0.818 | 1.09 | 536.1 |
| stage/render/prepare_write_phase_buffers | 0.593 | 0.797 | 1.07 | 490.9 |
| render/present/ms | 0.518 | 0.621 | 1.80 | 428.7 |
| stage/main/pre_update | 0.470 | 0.572 | 7.66 | 389.5 |
| stage/render/prepare_bind_groups | 0.411 | 0.599 | 0.94 | 340.7 |
| encode/pass:main_transparent_pass_3d/sum | 0.371 | 0.545 | 1.07 | 307.4 |
| stage/main/first | 0.365 | 0.438 | 1.15 | 301.8 |
| stage/render/prepare_assets | 0.301 | 0.383 | 1.46 | 249.1 |
| stage/render/prepare_flush | 0.274 | 0.411 | 0.68 | 227.0 |
| bigspace/total/ms | 0.274 | 0.352 | 0.63 | 226.7 |
| stage/render/prepare_meshes | 0.250 | 0.334 | 1.09 | 206.7 |
| stage/main/last | 0.242 | 0.337 | 0.58 | 200.4 |
| stage/render/extract_commands | 0.216 | 0.251 | 0.49 | 178.7 |
| stage/render/create_views | 0.194 | 0.239 | 0.47 | 160.7 |
| encode/pass:main_transmissive_pass_3d/sum | 0.162 | 0.249 | 0.75 | 134.5 |
| stage/render/prepare_batch_phases | 0.162 | 0.283 | 0.48 | 134.0 |
| stream/drive/ms | 0.140 | 0.171 | 0.40 | 115.9 |
| controller/move/ms | 0.131 | 0.249 | 0.55 | 108.1 |
| stream/tick/ms | 0.112 | 0.133 | 0.35 | 92.4 |
| stage/render/specialize | 0.100 | 0.116 | 3.64 | 82.7 |
| bigspace/high_precision/ms | 0.093 | 0.114 | 0.43 | 77.0 |
| stage/render/queue | 0.084 | 0.111 | 2.29 | 69.4 |
| stage/render/phase_sort | 0.079 | 0.102 | 0.24 | 65.2 |
| anim/evaluate_cpu/ms | 0.071 | 0.082 | 0.30 | 58.7 |
| bigspace/low_precision/ms | 0.071 | 0.098 | 0.30 | 58.6 |
| encode/resolve_diagnostics/sum | 0.065 | 0.096 | 0.25 | 53.8 |
| controller/write/ms | 0.055 | 0.068 | 0.19 | 45.2 |
| physics/step/ms | 0.051 | 0.080 | 0.22 | 42.6 |
| anim/evaluate/ms | 0.050 | 0.064 | 0.28 | 41.4 |
| controller/feed/ms | 0.046 | 0.058 | 0.23 | 38.0 |
| stage/render/prepare_collect_phase_buffers | 0.039 | 0.063 | 0.19 | 32.3 |
| terrain/update/ms | 0.036 | 0.047 | 0.21 | 29.8 |
| stage/render/cleanup | 0.029 | 0.041 | 0.25 | 23.6 |
| weather/map/ms | 0.028 | 0.036 | 0.29 | 22.8 |
| encode/camera_driver_span_end/sum | 0.024 | 0.039 | 0.30 | 19.7 |
| encode/camera_driver_span_begin/sum | 0.023 | 0.035 | 0.09 | 18.9 |
| weather/eval/ms | 0.010 | 0.014 | 0.04 | 8.6 |
| script/update/ms | 0.009 | 0.010 | 0.04 | 7.1 |
| script/input/ms | 0.006 | 0.007 | 0.13 | 5.1 |
| controller/avoid/ms | 0.006 | 0.010 | 0.03 | 5.0 |
| anim/apply/ms | 0.005 | 0.006 | 0.02 | 3.9 |
| script/ui/ms | 0.003 | 0.004 | 0.02 | 2.9 |
| far/select/ms | 0.003 | 0.004 | 0.01 | 2.9 |
| stream/poll_models/ms | 0.002 | 0.003 | 0.02 | 1.6 |
| stream/assets_ready/ms | 0.001 | 0.002 | 0.02 | 1.2 |
| character/finish/ms | 0.001 | 0.002 | 0.01 | 1.0 |
| stream/promote/ms | 0.001 | 0.001 | 0.03 | 0.9 |
| stage/render/prepare | 0.001 | 0.003 | 0.01 | 0.8 |
| weather/fx/ms | 0.001 | 0.001 | 0.00 | 0.8 |
| shapes/activate/ms | 0.001 | 0.001 | 0.00 | 0.6 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.00 | 0.5 |
| terrain/select/ms | 0.000 | 0.001 | 0.01 | 0.3 |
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
| crowd/joints_extracted/count | count | 145 | 181 | 181 |
| crowd/joints_uploaded/count | count | 4512 | 4512 | 4512 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 40.3 k | 40.3 k | 40.3 k |
| encode//max | ms | 0.70 | 2.95 | 0.62 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.09 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.30 | 0.02 |
| encode/finish_critical | ms | 1.11 | 15.06 | 0.93 |
| encode/pass:early prepass/max | ms | 0.88 | 2.55 | 0.93 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.82 | 1.61 | 0.50 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.15 | 0.75 | 0.12 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.36 | 1.07 | 0.22 |
| encode/pass:shadow_directional_light/max | ms | 1.00 | 15.06 | 0.91 |
| encode/resolve_diagnostics/max | ms | 0.06 | 0.25 | 0.06 |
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
| frame/work/ms | ms | 16.85 | 26.19 | 17.66 |
| gpu/timed/ms | ms | 16.85 | 19.90 | 17.66 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1539 | 1539 | 1539 |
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
| process/cpu_usage | % | 22.37 | 36.16 | 18.75 |
| process/mem_usage | GiB | 3.51 | 3.61 | 3.61 |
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
| skin/blocks_changed/count | count | 6 | 7 | 7 |
| skin/blocks_skipped/count | count | 175 | 181 | 174 |
| skin/blocks_walked/count | count | 6 | 7 | 7 |
| skin/joint_bytes_written/bytes | bytes | 10.5 k | 12.5 k | 12.5 k |
| skin/joints_written/count | count | 164 | 196 | 196 |
| skin/upload_writes/count | count | 5 | 6 | 6 |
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
| system/cpu_usage | % | 28.07 | 36.93 | 27.11 |
| system/mem_usage | % | 47.84 | 48.11 | 48.11 |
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
| anim/events/count | count | 0.15 | 3 | 128 |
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
| encode//count | count | 32.59 | 35 | 27.0 k |
| encode/bind_walk/init_textures | count | 7259 | 12.2 k | 6.01 M |
| encode/bind_walk/init_textures_skipped | count | 48.9 k | 54.7 k | 40.52 M |
| encode/bind_walk/inits | count | 537 | 651 | 444.6 k |
| encode/bind_walk/inits_skipped | count | 135 | 144 | 111.8 k |
| encode/bind_walk/merge_textures | count | 7171 | 12.0 k | 5.94 M |
| encode/bind_walk/merge_textures_skipped | count | 6524 | 12.3 k | 5.40 M |
| encode/bind_walk/merges | count | 107 | 127 | 88.8 k |
| encode/bind_walk/merges_skipped | count | 117 | 133 | 96.9 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 828 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 828 |
| encode/pass:early prepass/count | count | 1 | 1 | 828 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 828 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 828 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 828 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 828 |
| encode/queue/command_buffers | count | 42.59 | 45 | 35.3 k |
| encode/queue/submits | count | 2 | 2 | 1656 |
| encode/queue/write_buffer/bytes | bytes | 1.06 M | 2.78 M | 878.45 M |
| encode/queue/write_buffer/calls | count | 243 | 315 | 200.9 k |
| encode/queue/write_buffer_with/bytes | bytes | 38.8 k | 38.8 k | 32.11 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 7452 |
| encode/queue/write_texture/bytes | bytes | 21.0 k | 8.39 M | 17.41 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 831 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 828 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 1.09 | 2 | 900 |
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
| surface/deform_captures | count | 1 | 1 | 828 |
| surface/deform_casters | count | 1 | 1 | 828 |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.00 | 1 | 1 |
| surface/shelter_redraws | count | 0.00 | 1 | 1 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 45.2 ms; slowest 0, time order; churn = this frame + the one before)

(none)

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=high --resolution 2560x1440 --bench-out target/perf\skylight_high_20261214\balmora@2560x1440_--set_sf.graphics_preset=high_arm=on-3 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 13%
- during the run: other processes 6% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (322 pmon samples)
- focus: clean
- nvidia-smi over the window (58 samples): GPU load **98%** (min 96%) · 2615 MHz (min 2610) · memory 8101 MHz · 89.2 W · 79 °C (max 80) · VRAM 5958 MiB · throttled 100% of samples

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
