# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); gi.sky.enabled=off (command line: --set); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=20 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=3 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=off (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=low (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=custom (preset: derived from its members); sg.effects=medium (preset: level requested); sg.lighting=medium (preset: level requested); sg.post=high (preset: derived from its members); sg.shadows=medium (preset: level requested); sg.sky=medium (preset: level requested); sg.textures=medium (preset: level requested); sg.view_distance=medium (preset: level requested); sg.water=medium (preset: level requested); shadow.contact=on (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=4096 (preset: sg.shadows medium; industry: HDRP and Godot default local-light atlas 4096 (Shadows-in-HDRP; Godot lights_and_shadows)); shadow.lamp.contact=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows medium; industry + owner 2026-11-30 (far census shadows appeared only up close: 16 of 26 lamps held a map): every lamp inside the fade distance holds one, the 4096 atlas fits them by shrinking all tiles together (URP/HDRP rescale; Godot's default 4096 atlas holds 88 shadows in smaller slots for farther lights, lights_and_shadows); 16 vs 48 lamps measured no ms difference (ledger shadows 2026-11-22); the atlas cap (shadow.lamp.atlas.max_lamps 48)); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=190 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.15 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); sky.clouds.map_per_sample=off (preset: sg.sky medium; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); texture.max_size_px=1024 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=16 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=0 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=medium (preset: sg.water medium; industry: water.md "Performance budgets")
- 999 frames over 15.0 s · **median 15.10 ms (66 fps)** · mean 15.02 · p95 16.94 · p99 17.59 (1% low 57 fps) · worst 33.32 ms · 1 spikes over 1.5× median · 4.0 stutters/min (work 0.0/min)
- warm-up: 203 frames over 3.1 s, worst 27.7 ms
- hitches (> 37.8 ms): **0** measured, 0 in warm-up
- timed GPU passes: 13.29 ms of a 15.02 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 15.10 ms, limit 11 ms
- **FAIL** worst frame 33.32 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 4.672 | 4.677 | 5.131 | 1.00 | 0.065 |
| dlss_super_resolution | 2.220 | 2.222 | 2.502 | 1.00 | 0.187 |
| early prepass | 0.831 | 0.832 | 1.195 | 1.00 | 0.096 |
| clouds_irradiance | 0.656 | 0.656 | 0.662 | 1.00 | 0.002 |
| main_transmissive_pass_3d | 0.610 | 0.610 | 0.993 | 1.00 | 0.008 |
| sun_visibility | 0.548 | 0.549 | 0.902 | 1.00 | 0.007 |
| atmosphere_luts | 0.389 | 0.390 | 0.740 | 1.00 | 0.003 |
| clouds_trace | 0.340 | 0.340 | 0.377 | 1.00 | 0.001 |
| bloom | 0.335 | 0.335 | 0.340 | 1.00 | 0.063 |
| atmos_froxel_inject | 0.330 | 0.330 | 0.462 | 1.00 | 0.001 |
| water_velocity | 0.321 | 0.321 | 0.469 | 1.00 | 0.001 |
| ssao | 0.244 | 0.245 | 0.376 | 1.00 | 0.007 |
| clouds_composite | 0.240 | 0.240 | 0.239 | 1.00 | 0.002 |
| clouds_resolve | 0.127 | 0.127 | 0.130 | 1.00 | 0.001 |
| upscaling | 0.122 | 0.122 | 0.126 | 1.00 | 0.004 |
| uniform_allocation | 0.118 | 0.118 | 0.143 | 1.00 | 0.021 |
| render_sky | 0.116 | 0.116 | 0.116 | 1.00 | 0.002 |
| gpu_instance_materialization | 0.095 | 0.095 | 0.093 | 1.00 | 0.004 |
| tonemapping | 0.091 | 0.091 | 0.093 | 1.00 | 0.004 |
| bin_unpacking | 0.089 | 0.089 | 0.110 | 1.00 | 0.015 |
| surface_trail | 0.084 | 0.084 | 0.080 | 1.00 | 0.002 |
| clustering | 0.069 | 0.069 | 0.083 | 1.00 | 0.021 |
| clouds_shadow | 0.061 | 0.061 | 0.072 | 1.00 | 0.003 |
| early_mesh_preprocessing | 0.060 | 0.060 | 0.082 | 1.00 | 0.004 |
| water_caustics | 0.056 | 0.056 | 0.063 | 1.00 | 0.012 |
| lightprobe_irradiance_map | 0.053 | 0.427 | 0.425 | 0.13 | 0.001 |
| water_snapshot | 0.052 | 0.052 | 0.088 | 1.00 | 0.001 |
| water_sspr | 0.048 | 0.048 | 0.048 | 1.00 | 0.002 |
| water_fft | 0.047 | 0.047 | 0.046 | 1.00 | 0.003 |
| main_transparent_pass_3d | 0.036 | 0.036 | 0.049 | 1.00 | 0.172 |
| atmos_froxel_integrate | 0.032 | 0.032 | 0.032 | 1.00 | 0.001 |
| per_view_shadow_pass | 0.030 | 0.030 | 0.053 | 1.00 | 0.007 |
| lightprobe_radiance_map | 0.030 | 0.238 | 0.338 | 0.13 | 0.005 |
| range_unpacking | 0.026 | 0.026 | 0.032 | 1.00 | 0.003 |
| water_mips | 0.019 | 0.019 | 0.018 | 1.00 | 0.002 |
| grass_generate | 0.013 | 0.013 | 0.016 | 1.00 | 0.003 |
| surface_exposure_far | 0.013 | 0.040 | 0.041 | 0.33 | 0.002 |
| atmosphere_environment | 0.012 | 0.012 | 0.016 | 1.00 | 0.003 |
| surface_exposure | 0.012 | 0.041 | 0.041 | 0.30 | 0.001 |
| grass_cull | 0.011 | 0.011 | 0.014 | 1.00 | 0.004 |
| clouds_fog_light | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| night_sky | 0.009 | 0.009 | 0.010 | 1.00 | 0.002 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| lightprobe_copy | 0.002 | 0.018 | 0.015 | 0.13 | 0.004 |
| auxiliary_views | 0.002 | 0.002 | 0.003 | 1.00 | 0.003 |
| lightprobe_downsampling_first_pass | 0.002 | 0.013 | 0.014 | 0.13 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.012 | 0.13 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.005 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 14.017 | 15.937 | 32.22 | 14003.0 |
| render/busy/ms | 8.248 | 10.231 | 14.85 | 8240.2 |
| main/busy/ms | 7.611 | 9.341 | 11.02 | 7603.5 |
| encode//sum | 5.601 | 8.675 | 15.97 | 5594.9 |
| stage/render/render | 5.579 | 7.265 | 25.01 | 5573.2 |
| stage/render/prepare_views | 5.296 | 7.611 | 8.81 | 5291.1 |
| render/acquire/ms | 5.241 | 7.561 | 8.74 | 5235.4 |
| render/graph/ms | 4.921 | 6.586 | 7.83 | 4916.3 |
| stage/render/graph_submit | 3.659 | 5.245 | 6.45 | 3655.3 |
| stage/main/post_update | 3.497 | 4.733 | 6.35 | 3493.0 |
| encode/submit | 2.319 | 3.274 | 4.40 | 2316.3 |
| stage/main/fixed_main_loop | 1.487 | 1.882 | 3.55 | 1485.6 |
| stage/main/update | 1.386 | 1.704 | 2.27 | 1385.0 |
| encode/finish_wall | 1.374 | 2.108 | 3.17 | 1373.0 |
| stage/render/camera_driver | 1.167 | 1.395 | 1.79 | 1165.7 |
| encode/pass:shadow_directional_light/sum | 0.939 | 1.654 | 2.64 | 937.6 |
| encode/pass:early prepass/sum | 0.832 | 1.293 | 1.87 | 831.2 |
| encode/pass:main_opaque_pass_3d/sum | 0.775 | 1.249 | 1.73 | 773.9 |
| stage/render/prepare_resources | 0.624 | 0.803 | 1.02 | 623.7 |
| stage/render/prepare_write_phase_buffers | 0.537 | 0.785 | 1.06 | 536.7 |
| render/present/ms | 0.528 | 0.622 | 18.17 | 527.4 |
| stage/main/pre_update | 0.458 | 0.566 | 0.80 | 457.2 |
| stage/render/prepare_bind_groups | 0.410 | 0.595 | 0.85 | 409.7 |
| encode/pass:main_transparent_pass_3d/sum | 0.392 | 0.665 | 1.72 | 391.4 |
| stage/main/first | 0.352 | 0.428 | 1.30 | 351.5 |
| stage/render/prepare_assets | 0.332 | 0.441 | 1.76 | 332.0 |
| bigspace/total/ms | 0.289 | 0.503 | 1.88 | 288.7 |
| stage/render/prepare_flush | 0.263 | 0.364 | 0.79 | 262.6 |
| stage/main/last | 0.249 | 0.385 | 1.33 | 248.3 |
| stage/render/prepare_meshes | 0.225 | 0.308 | 1.02 | 224.6 |
| stage/render/extract_commands | 0.208 | 0.244 | 0.44 | 207.7 |
| stage/render/create_views | 0.197 | 0.248 | 0.54 | 196.6 |
| stream/drive/ms | 0.146 | 0.196 | 0.42 | 145.5 |
| encode/pass:main_transmissive_pass_3d/sum | 0.142 | 0.240 | 0.50 | 142.1 |
| stage/render/prepare_batch_phases | 0.135 | 0.269 | 0.38 | 134.8 |
| stream/tick/ms | 0.117 | 0.155 | 0.39 | 116.6 |
| bigspace/high_precision/ms | 0.109 | 0.228 | 1.68 | 109.0 |
| stage/render/specialize | 0.100 | 0.121 | 3.09 | 100.1 |
| controller/move/ms | 0.097 | 0.173 | 0.39 | 96.8 |
| stage/render/phase_sort | 0.082 | 0.116 | 0.27 | 82.0 |
| stage/render/queue | 0.082 | 0.116 | 2.07 | 81.9 |
| anim/evaluate_cpu/ms | 0.075 | 0.090 | 0.24 | 74.6 |
| bigspace/low_precision/ms | 0.073 | 0.137 | 0.85 | 72.9 |
| encode/resolve_diagnostics/sum | 0.057 | 0.102 | 0.45 | 56.5 |
| anim/evaluate/ms | 0.055 | 0.077 | 0.66 | 55.2 |
| controller/write/ms | 0.052 | 0.067 | 0.16 | 51.9 |
| physics/step/ms | 0.048 | 0.069 | 0.20 | 48.1 |
| controller/feed/ms | 0.047 | 0.060 | 0.22 | 47.0 |
| stage/render/prepare_collect_phase_buffers | 0.046 | 0.086 | 0.24 | 46.0 |
| terrain/update/ms | 0.038 | 0.050 | 0.33 | 38.0 |
| stage/render/cleanup | 0.029 | 0.041 | 0.24 | 28.9 |
| weather/map/ms | 0.027 | 0.036 | 0.09 | 26.9 |
| encode/camera_driver_span_end/sum | 0.021 | 0.038 | 0.55 | 20.6 |
| encode/camera_driver_span_begin/sum | 0.020 | 0.035 | 0.28 | 20.2 |
| weather/eval/ms | 0.011 | 0.015 | 0.17 | 10.8 |
| script/update/ms | 0.009 | 0.011 | 0.11 | 9.0 |
| script/input/ms | 0.006 | 0.007 | 0.14 | 5.9 |
| controller/avoid/ms | 0.005 | 0.007 | 0.02 | 5.0 |
| anim/apply/ms | 0.004 | 0.005 | 0.12 | 4.4 |
| far/select/ms | 0.004 | 0.004 | 0.02 | 3.9 |
| script/ui/ms | 0.004 | 0.005 | 0.02 | 3.5 |
| stream/poll_models/ms | 0.002 | 0.002 | 0.05 | 1.8 |
| stream/assets_ready/ms | 0.001 | 0.002 | 0.03 | 1.4 |
| stream/promote/ms | 0.001 | 0.001 | 0.12 | 1.2 |
| character/finish/ms | 0.001 | 0.002 | 0.00 | 1.1 |
| weather/fx/ms | 0.001 | 0.001 | 0.14 | 1.1 |
| stage/render/prepare | 0.001 | 0.003 | 0.05 | 1.0 |
| shapes/activate/ms | 0.001 | 0.001 | 0.01 | 0.8 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.03 | 0.7 |
| terrain/select/ms | 0.000 | 0.001 | 0.00 | 0.4 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 0.4 |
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
| anim/a3/count | count | 356 | 356 | 356 |
| anim/characters/count | count | 356 | 356 | 356 |
| anim/evaluated/count | count | 7 | 7 | 7 |
| controller/movers/count | count | 7 | 7 | 7 |
| crowd/c0/count | count | 8 | 8 | 8 |
| crowd/c0/joints/count | count | 272 | 272 | 272 |
| crowd/c0/meshes/count | count | 48 | 48 | 48 |
| crowd/c1/count | count | 105 | 105 | 105 |
| crowd/c1/joints/count | count | 4268 | 4268 | 4268 |
| crowd/c1/meshes/count | count | 980 | 980 | 980 |
| crowd/c2/count | count | 243 | 244 | 243 |
| crowd/c2/joints/count | count | 3967 | 3999 | 3967 |
| crowd/c2/meshes/count | count | 1086 | 1094 | 1086 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 159 | 159 | 159 |
| crowd/joints_extracted/count | count | 114 | 181 | 135 |
| crowd/joints_uploaded/count | count | 4007 | 4007 | 4007 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 35.6 k | 35.6 k | 35.6 k |
| encode//max | ms | 0.58 | 2.53 | 0.93 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.28 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.55 | 0.05 |
| encode/finish_critical | ms | 1.03 | 2.64 | 1.30 |
| encode/pass:early prepass/max | ms | 0.80 | 1.87 | 1.30 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.74 | 1.73 | 1.30 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.13 | 0.50 | 0.14 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.36 | 1.72 | 0.43 |
| encode/pass:shadow_directional_light/max | ms | 0.86 | 2.64 | 0.60 |
| encode/resolve_diagnostics/max | ms | 0.05 | 0.45 | 0.06 |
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
| frame/work/ms | ms | 14.01 | 15.29 | 14.23 |
| gpu/timed/ms | ms | 14.01 | 15.29 | 14.23 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1491 | 1491 | 1491 |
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
| material_allocator_allocations/bevy_pbr::pbr_material::StandardMaterial |  materials | 1851 | 1851 | 1851 |
| material_allocator_slabs/bevy_pbr::pbr_material::StandardMaterial |  slabs | 1 | 1 | 1 |
| material_allocator_slabs_size/bevy_pbr::pbr_material::StandardMaterial |  bytes | 207.7 k | 207.7 k | 207.7 k |
| materials/normal_no_tangent | count | 0 | 0 | 0 |
| materials/normal_no_uv0 | count | 0 | 0 | 0 |
| mesh_allocator_allocations |  meshes | 10.7 k | 10.7 k | 10.7 k |
| mesh_allocator_slabs |  slabs | 16 | 16 | 16 |
| mesh_allocator_slabs_size |  bytes | 317.67 M | 317.67 M | 317.67 M |
| phases/alpha_mask3d/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d/bins | count | 226 | 226 | 226 |
| phases/alpha_mask3d/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d/instance_draws | count | 506 | 506 | 506 |
| phases/alpha_mask3d/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d/items | count | 296 | 296 | 296 |
| phases/alpha_mask3d/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d/unbatchable | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/batch_sets | count | 9 | 9 | 9 |
| phases/alpha_mask3d_prepass/bins | count | 226 | 226 | 226 |
| phases/alpha_mask3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/alpha_mask3d_prepass/instance_draws | count | 506 | 506 | 506 |
| phases/alpha_mask3d_prepass/instance_slots | count | 8192 | 8192 | 8192 |
| phases/alpha_mask3d_prepass/items | count | 296 | 296 | 296 |
| phases/alpha_mask3d_prepass/non_mesh | count | 0 | 0 | 0 |
| phases/alpha_mask3d_prepass/pipelines | count | 6 | 6 | 6 |
| phases/alpha_mask3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d/batch_sets | count | 19 | 19 | 19 |
| phases/opaque3d/bins | count | 810 | 810 | 810 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d/pipelines | count | 17 | 17 | 17 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 19 | 19 | 19 |
| phases/opaque3d_prepass/bins | count | 810 | 810 | 810 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d_prepass/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d_prepass/pipelines | count | 17 | 17 | 17 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 5 | 46 | 5 |
| phases/shadow/bins | count | 861 | 1447 | 861 |
| phases/shadow/instance_batches | count | 4 | 16 | 4 |
| phases/shadow/instance_draws | count | 5076 | 20.3 k | 5076 |
| phases/shadow/instance_slots | count | 49.2 k | 196.6 k | 49.2 k |
| phases/shadow/items | count | 2724 | 7143 | 2724 |
| phases/shadow/non_mesh | count | 0 | 0 | 0 |
| phases/shadow/pipelines | count | 28 | 35 | 28 |
| phases/shadow/unbatchable | count | 0 | 0 | 0 |
| physics/awake | count | 0 | 0 | 0 |
| physics/bodies | count | 2134 | 2134 | 2134 |
| physics/items | count | 19 | 19 | 19 |
| physics/pending | count | 0 | 0 | 0 |
| physics/terrain/chunks | count | 52 | 52 | 52 |
| pipelines/total | count | 484 | 484 | 484 |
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
| preprocess/bind_groups_reused | count | 118 | 118 | 118 |
| process/cpu_usage | % | 26.92 | 44.02 | 29.02 |
| process/mem_usage | GiB | 3.42 | 3.58 | 3.54 |
| scene/batch/chain/capacity | count | 0 | 0 | 0 |
| scene/batch/chain/count | count | 0 | 0 | 0 |
| scene/batch/chain/high_water | count | 0 | 0 | 0 |
| scene/batch/chain/live | count | 0 | 0 | 0 |
| scene/batch/chain/overflow | count | 0 | 0 | 0 |
| scene/batch/masked/capacity | count | 8192 | 8192 | 8192 |
| scene/batch/masked/count | count | 2 | 2 | 2 |
| scene/batch/masked/high_water | count | 2175 | 2175 | 2175 |
| scene/batch/masked/live | count | 2175 | 2175 | 2175 |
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
| scene/batch/opaque/high_water | count | 14.7 k | 14.7 k | 14.7 k |
| scene/batch/opaque/live | count | 14.7 k | 14.7 k | 14.7 k |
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
| scene/cells/resident | count | 88 | 88 | 88 |
| scene/chains/high_water | count | 1466 | 1466 | 1466 |
| scene/chains/live | count | 1466 | 1466 | 1466 |
| scene/chains/pending | count | 0 | 0 | 0 |
| scene/overflow/instances | count | 0 | 0 | 0 |
| scene/promoted | count | 0 | 0 | 0 |
| scene/slots/batch_bump | count | 16.8 k | 16.8 k | 16.8 k |
| scene/slots/batch_capacity | count | 49.2 k | 49.2 k | 49.2 k |
| scene/slots/batch_capacity_bytes | bytes | 3.15 M | 3.15 M | 3.15 M |
| scene/slots/batch_live | count | 16.8 k | 16.8 k | 16.8 k |
| scene/slots/scene_bump | count | 16.8 k | 16.8 k | 16.8 k |
| scene/slots/scene_live | count | 16.8 k | 16.8 k | 16.8 k |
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
| skin/blocks_changed/count | count | 4 | 7 | 5 |
| skin/blocks_skipped/count | count | 155 | 157 | 154 |
| skin/blocks_walked/count | count | 4 | 7 | 5 |
| skin/joint_bytes_written/bytes | bytes | 7936 | 12.5 k | 9472 |
| skin/joints_written/count | count | 124 | 196 | 148 |
| skin/upload_writes/count | count | 3 | 5 | 4 |
| started_load_count |  | 5048 | 5050 | 5050 |
| statics/bindless | count | 1 | 1 | 1 |
| statics/material_bind_groups | count | 1 | 1 | 1 |
| statics/material_classes | count | 2 | 2 | 2 |
| statics/material_keys | count | 2 | 2 | 2 |
| statics/material_pipelines | count | 2 | 2 | 2 |
| statics/materials | count | 169 | 169 | 169 |
| statics/materials_bound | count | 169 | 169 | 169 |
| statics/materials_unclassed | count | 0 | 0 | 0 |
| stream/activate/queue | count | 0 | 0 | 0 |
| stream/assets/queue | count | 0 | 0 | 0 |
| stream/deactivate/queue | count | 0 | 0 | 0 |
| stream/despawn/queue | count | 0 | 0 | 0 |
| stream/fetch/queue | count | 0 | 0 | 0 |
| stream/latency/s | s | 0.06 | 0.06 | 0.06 |
| stream/model_queue | count | 0 | 0 | 0 |
| stream/models | count | 179 | 179 | 179 |
| stream/oldest_request/s | s | 0 | 0 | 0 |
| stream/page_cache/bytes | bytes | 19.53 M | 19.53 M | 19.53 M |
| stream/parked/entities | count | 0 | 0 | 0 |
| stream/parked/worldspaces | count | 0 | 0 | 0 |
| stream/requests | count | 0 | 0 | 0 |
| stream/resident_cells | count | 961 | 961 | 961 |
| stream/spawn/queue | count | 0 | 0 | 0 |
| stream/upload/queue | count | 0 | 0 | 0 |
| system/cpu_usage | % | 32.07 | 39.86 | 38.19 |
| system/mem_usage | % | 47.57 | 48.01 | 47.87 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2195 | 2195 | 2195 |
| textures/images | count | 1950 | 1950 | 1950 |
| views/all/batch_sets | count | 61 | 102 | 61 |
| views/all/bins | count | 2933 | 3519 | 2933 |
| views/all/count | count | 5 | 7 | 5 |
| views/all/instance_batches | count | 12 | 24 | 12 |
| views/all/instance_draws | count | 15.2 k | 30.5 k | 15.2 k |
| views/all/instance_slots | count | 147.5 k | 294.9 k | 147.5 k |
| views/all/items | count | 7780 | 12.2 k | 7780 |
| views/all/pipelines | count | 74 | 81 | 74 |
| views/all/pipelines_distinct | count | 61 | 61 | 61 |
| views/all/work_items | count | 152.8 k | 307.4 k | 152.8 k |
| views/cascade/batch_sets | count | 5 | 46 | 5 |
| views/cascade/bins | count | 861 | 1447 | 861 |
| views/cascade/count | count | 4 | 6 | 4 |
| views/cascade/instance_batches | count | 4 | 16 | 4 |
| views/cascade/instance_draws | count | 5076 | 20.3 k | 5076 |
| views/cascade/instance_slots | count | 49.2 k | 196.6 k | 49.2 k |
| views/cascade/items | count | 2724 | 7143 | 2724 |
| views/cascade/pipelines | count | 28 | 35 | 28 |
| views/cascade/work_items | count | 49.2 k | 203.7 k | 49.2 k |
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
| views/main/batch_sets | count | 56 | 56 | 56 |
| views/main/bins | count | 2072 | 2072 | 2072 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 10.2 k | 10.2 k | 10.2 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5056 | 5056 | 5056 |
| views/main/pipelines | count | 46 | 46 | 46 |
| views/main/work_items | count | 103.6 k | 103.6 k | 103.6 k |
| views/other/batch_sets | count | 0 | 0 | 0 |
| views/other/bins | count | 0 | 0 | 0 |
| views/other/count | count | 0 | 0 | 0 |
| views/other/instance_batches | count | 0 | 0 | 0 |
| views/other/instance_draws | count | 0 | 0 | 0 |
| views/other/instance_slots | count | 0 | 0 | 0 |
| views/other/items | count | 0 | 0 | 0 |
| views/other/pipelines | count | 0 | 0 | 0 |
| views/other/work_items | count | 0 | 0 | 0 |
| world/meshes | count | 14.0 k | 14.0 k | 14.0 k |
| world/point_lights | count | 178 | 178 | 178 |

## Churn (per frame)

| counter | unit | mean | max | total |
|---|---|---:|---:|---:|
| anim/bones_written/count | count | 0 | 0 | 0 |
| anim/events/count | count | 0.12 | 3 | 117 |
| assets/Image/added | count | 0 | 0 | 0 |
| assets/Image/modified | count | 0.00 | 1 | 4 |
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
| encode//count | count | 31.57 | 34 | 31.5 k |
| encode/bind_walk/init_textures | count | 6961 | 11.7 k | 6.95 M |
| encode/bind_walk/init_textures_skipped | count | 42.8 k | 52.5 k | 42.74 M |
| encode/bind_walk/inits | count | 521 | 635 | 520.4 k |
| encode/bind_walk/inits_skipped | count | 128 | 140 | 127.9 k |
| encode/bind_walk/merge_textures | count | 6887 | 11.5 k | 6.88 M |
| encode/bind_walk/merge_textures_skipped | count | 9059 | 17.4 k | 9.05 M |
| encode/bind_walk/merges | count | 103 | 123 | 103.2 k |
| encode/bind_walk/merges_skipped | count | 115 | 135 | 115.1 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 999 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 999 |
| encode/pass:early prepass/count | count | 1 | 1 | 999 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 999 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 999 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 999 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 999 |
| encode/queue/command_buffers | count | 41.57 | 44 | 41.5 k |
| encode/queue/submits | count | 2 | 2 | 1998 |
| encode/queue/write_buffer/bytes | bytes | 933.7 k | 2.45 M | 932.77 M |
| encode/queue/write_buffer/calls | count | 228 | 301 | 227.4 k |
| encode/queue/write_buffer_with/bytes | bytes | 35.7 k | 35.7 k | 35.68 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 8991 |
| encode/queue/write_texture/bytes | bytes | 5427 | 2.10 M | 5.42 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 1003 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 999 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 0.90 | 2 | 900 |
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
| surface/deform_captures | count | 1 | 1 | 999 |
| surface/deform_casters | count | 1 | 1 | 999 |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.00 | 1 | 1 |
| surface/shelter_redraws | count | 0.00 | 1 | 1 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 37.8 ms; slowest 0, time order; churn = this frame + the one before)

(none)

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=medium --set gi.sky.enabled=false --resolution 2560x1440 --bench-out target/perf\skylight_medium_20261214\balmora@2560x1440_--set_sf.graphics_preset=medium_arm=off-1 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 4%
- during the run: other processes 5% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (322 pmon samples)
- focus: clean
- nvidia-smi over the window (59 samples): GPU load **98%** (min 98%) · 2625 MHz (min 2625) · memory 8101 MHz · 90.4 W · 79 °C (max 81) · VRAM 5423 MiB · throttled 100% of samples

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
- `far.handoff_scale=0.875 (preset: sg.view_distance medium`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `gi.sky.enabled=off (command line: --set)`
- `groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice`
- `framework default off))`
- `lod.bias=0.875 (preset: sg.view_distance medium`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `lod.size_cull.min_distance_m=20 (preset: sg.view_distance medium`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `lod.size_cull.min_px=3 (preset: sg.view_distance medium`
- `measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level))`
- `render.bloom=on (preset: sg.post medium`
- `industry: screen-space-effects research 4.11 (bloom)`
- `ROADMAP 1.3 (temporal resolve))`
- `render.bloom.intensity=0.1 (preset: sg.post medium`
- `industry: screen-space-effects research 4.11 (bloom)`
- `ROADMAP 1.3 (temporal resolve))`
- `render.emitter.flame.floor=0.25 (mod)`
- `render.emitter.flame.nits=115.19999694824219 (mod)`
- `render.emitter.glow.floor=0.25 (mod)`
- `render.emitter.glow.nits=115.19999694824219 (mod)`
- `render.gi.probes=off (preset: sg.lighting medium`
- `measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level)`
- `gi.md slice 1)`
- `render.ssao.quality=low (preset: sg.lighting medium`
- `measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level)`
- `gi.md slice 1)`
- `render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value))`
- `sf.graphics_preset=custom (preset: derived from its members)`
- `sg.effects=medium (preset: level requested)`
- `sg.lighting=medium (preset: level requested)`
- `sg.post=high (preset: derived from its members)`
- `sg.shadows=medium (preset: level requested)`
- `sg.sky=medium (preset: level requested)`
- `sg.textures=medium (preset: level requested)`
- `sg.view_distance=medium (preset: level requested)`
- `sg.water=medium (preset: level requested)`
- `shadow.contact=on (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.length_m=0.3 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.steps=8 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.contact.thickness_m=0.1 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.filter=auto (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.lamp.atlas.static_size_px=4096 (preset: sg.shadows medium`
- `industry: HDRP and Godot default local-light atlas 4096 (Shadows-in-HDRP`
- `Godot lights_and_shadows))`
- `shadow.lamp.contact=off (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.lamp.count=48 (preset: sg.shadows medium`
- `industry + owner 2026-11-30 (far census shadows appeared only up close: 16 of 26 lamps held a map): every lamp inside the fade distance holds one, the 4096 atlas fits them by shrinking all tiles together (URP/HDRP rescale`
- `Godot's default 4096 atlas holds 88 shadows in smaller slots for farther lights, lights_and_shadows)`
- `16 vs 48 lamps measured no ms difference (ledger shadows 2026-11-22)`
- `the atlas cap (shadow.lamp.atlas.max_lamps 48))`
- `shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01`
- `framework default 15-25 m))`
- `shadow.lamp.map_size_px=512 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.cascades=3 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.distance_m=190 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.overlap=0.15 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.soft=off (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.soft_size_texels=10 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `shadow.sun.split_lambda=0.8 (preset: sg.shadows medium`
- `measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16)`
- `sky.clouds.map_per_sample=off (preset: sg.sky medium`
- `industry: weather.md (distant weather))`
- `sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open`
- `framework default off))`
- `surface.puddles=on (preset: sg.effects medium`
- `industry: surface-weather.md "Budget")`
- `surface.shelter=on (preset: sg.effects medium`
- `industry: surface-weather.md "Budget")`
- `texture.max_size_px=1024 (preset: sg.textures medium`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `texture.parallax.layers=16 (preset: sg.textures medium`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `texture.parallax.relief_steps=0 (preset: sg.textures medium`
- `measured: docs/ledger/textures.md 2026-11-13 (cap)`
- `textures.md §9 T4d (parallax))`
- `water.quality=medium (preset: sg.water medium`
- `industry: water.md "Performance budgets")`
