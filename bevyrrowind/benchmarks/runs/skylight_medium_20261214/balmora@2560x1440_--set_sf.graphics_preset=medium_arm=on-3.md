# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=20 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=3 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=off (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=low (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=custom (preset: derived from its members); sg.effects=medium (preset: level requested); sg.lighting=medium (preset: level requested); sg.post=high (preset: derived from its members); sg.shadows=medium (preset: level requested); sg.sky=medium (preset: level requested); sg.textures=medium (preset: level requested); sg.view_distance=medium (preset: level requested); sg.water=medium (preset: level requested); shadow.contact=on (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=4096 (preset: sg.shadows medium; industry: HDRP and Godot default local-light atlas 4096 (Shadows-in-HDRP; Godot lights_and_shadows)); shadow.lamp.contact=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows medium; industry + owner 2026-11-30 (far census shadows appeared only up close: 16 of 26 lamps held a map): every lamp inside the fade distance holds one, the 4096 atlas fits them by shrinking all tiles together (URP/HDRP rescale; Godot's default 4096 atlas holds 88 shadows in smaller slots for farther lights, lights_and_shadows); 16 vs 48 lamps measured no ms difference (ledger shadows 2026-11-22); the atlas cap (shadow.lamp.atlas.max_lamps 48)); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=190 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.15 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); sky.clouds.map_per_sample=off (preset: sg.sky medium; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); texture.max_size_px=1024 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=16 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=0 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=medium (preset: sg.water medium; industry: water.md "Performance budgets")
- 902 frames over 15.0 s · **median 16.68 ms (60 fps)** · mean 16.64 · p95 18.75 · p99 19.39 (1% low 52 fps) · worst 32.70 ms · 2 spikes over 1.5× median · 8.0 stutters/min (work 0.0/min)
- warm-up: 208 frames over 3.6 s, worst 24.6 ms
- hitches (> 41.7 ms): **0** measured, 0 in warm-up
- timed GPU passes: 14.86 ms of a 16.64 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 16.68 ms, limit 11 ms
- pass worst frame 32.70 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 5.118 | 5.124 | 5.522 | 1.00 | 0.075 |
| dlss_super_resolution | 2.254 | 2.256 | 2.767 | 1.00 | 0.179 |
| sky_visibility | 0.971 | 0.972 | 1.560 | 1.00 | 0.004 |
| early prepass | 0.834 | 0.835 | 1.261 | 1.00 | 0.101 |
| clouds_irradiance | 0.657 | 0.657 | 0.664 | 1.00 | 0.002 |
| main_transmissive_pass_3d | 0.647 | 0.648 | 1.037 | 1.00 | 0.008 |
| sun_visibility | 0.552 | 0.552 | 0.907 | 1.00 | 0.007 |
| atmosphere_luts | 0.391 | 0.391 | 0.513 | 1.00 | 0.003 |
| clouds_trace | 0.353 | 0.353 | 0.376 | 1.00 | 0.001 |
| bloom | 0.350 | 0.351 | 0.711 | 1.00 | 0.062 |
| atmos_froxel_inject | 0.340 | 0.340 | 0.687 | 1.00 | 0.001 |
| water_velocity | 0.326 | 0.326 | 0.467 | 1.00 | 0.001 |
| clouds_composite | 0.251 | 0.252 | 0.243 | 1.00 | 0.002 |
| ssao | 0.251 | 0.251 | 0.374 | 1.00 | 0.007 |
| upscaling | 0.130 | 0.130 | 0.145 | 1.00 | 0.004 |
| uniform_allocation | 0.127 | 0.128 | 0.148 | 1.00 | 0.021 |
| clouds_resolve | 0.126 | 0.126 | 0.131 | 1.00 | 0.001 |
| render_sky | 0.114 | 0.114 | 0.116 | 1.00 | 0.002 |
| gpu_instance_materialization | 0.099 | 0.099 | 0.092 | 1.00 | 0.004 |
| tonemapping | 0.092 | 0.092 | 0.093 | 1.00 | 0.003 |
| bin_unpacking | 0.091 | 0.091 | 0.112 | 1.00 | 0.015 |
| surface_trail | 0.087 | 0.087 | 0.080 | 1.00 | 0.002 |
| clustering | 0.069 | 0.069 | 0.075 | 1.00 | 0.021 |
| clouds_shadow | 0.060 | 0.060 | 0.068 | 1.00 | 0.004 |
| early_mesh_preprocessing | 0.059 | 0.059 | 0.081 | 1.00 | 0.005 |
| water_caustics | 0.055 | 0.055 | 0.060 | 1.00 | 0.012 |
| lightprobe_irradiance_map | 0.053 | 0.424 | 0.415 | 0.13 | 0.001 |
| water_snapshot | 0.050 | 0.050 | 0.083 | 1.00 | 0.001 |
| water_fft | 0.049 | 0.049 | 0.047 | 1.00 | 0.003 |
| water_sspr | 0.048 | 0.048 | 0.046 | 1.00 | 0.002 |
| atmos_froxel_integrate | 0.030 | 0.030 | 0.032 | 1.00 | 0.001 |
| main_transparent_pass_3d | 0.030 | 0.030 | 0.034 | 1.00 | 0.170 |
| lightprobe_radiance_map | 0.028 | 0.220 | 0.229 | 0.13 | 0.004 |
| per_view_shadow_pass | 0.026 | 0.026 | 0.051 | 1.00 | 0.007 |
| range_unpacking | 0.024 | 0.024 | 0.030 | 1.00 | 0.003 |
| water_mips | 0.021 | 0.021 | 0.018 | 1.00 | 0.002 |
| atmosphere_environment | 0.015 | 0.015 | 0.015 | 1.00 | 0.003 |
| surface_exposure_far | 0.014 | 0.043 | 0.041 | 0.33 | 0.002 |
| grass_generate | 0.013 | 0.013 | 0.015 | 1.00 | 0.003 |
| surface_exposure | 0.012 | 0.040 | 0.041 | 0.29 | 0.001 |
| clouds_fog_light | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| night_sky | 0.010 | 0.010 | 0.010 | 1.00 | 0.001 |
| grass_cull | 0.010 | 0.010 | 0.013 | 1.00 | 0.004 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| auxiliary_views | 0.004 | 0.004 | 0.003 | 1.00 | 0.004 |
| lightprobe_copy | 0.002 | 0.014 | 0.015 | 0.13 | 0.004 |
| lightprobe_downsampling_first_pass | 0.002 | 0.013 | 0.014 | 0.13 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.012 | 0.13 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.005 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 15.635 | 17.718 | 31.57 | 14103.2 |
| render/busy/ms | 8.325 | 9.976 | 21.85 | 7509.1 |
| main/busy/ms | 7.409 | 8.670 | 11.81 | 6683.3 |
| stage/render/prepare_views | 6.847 | 9.101 | 10.92 | 6176.3 |
| render/acquire/ms | 6.789 | 9.069 | 10.86 | 6123.5 |
| encode//sum | 5.952 | 9.048 | 16.70 | 5368.7 |
| stage/render/render | 5.586 | 7.074 | 19.90 | 5038.3 |
| render/graph/ms | 4.934 | 6.322 | 18.43 | 4450.4 |
| stage/render/graph_submit | 3.671 | 5.027 | 17.02 | 3311.5 |
| stage/main/post_update | 3.146 | 3.937 | 6.35 | 2837.5 |
| encode/submit | 2.255 | 3.052 | 4.15 | 2034.3 |
| stage/main/fixed_main_loop | 1.651 | 1.999 | 4.01 | 1489.6 |
| encode/finish_wall | 1.455 | 2.159 | 12.89 | 1312.6 |
| stage/main/update | 1.372 | 1.626 | 2.89 | 1237.7 |
| stage/render/camera_driver | 1.169 | 1.357 | 2.09 | 1054.8 |
| encode/pass:shadow_directional_light/sum | 1.024 | 1.739 | 12.07 | 923.9 |
| encode/pass:early prepass/sum | 0.878 | 1.324 | 1.88 | 792.1 |
| encode/pass:main_opaque_pass_3d/sum | 0.814 | 1.238 | 1.57 | 734.5 |
| stage/render/prepare_resources | 0.646 | 0.829 | 1.12 | 582.8 |
| stage/render/prepare_write_phase_buffers | 0.567 | 0.771 | 0.93 | 511.1 |
| render/present/ms | 0.522 | 0.616 | 14.94 | 470.6 |
| stage/main/pre_update | 0.461 | 0.572 | 0.82 | 416.1 |
| stage/render/prepare_bind_groups | 0.416 | 0.596 | 0.82 | 375.7 |
| encode/pass:main_transparent_pass_3d/sum | 0.363 | 0.580 | 1.83 | 327.6 |
| stage/main/first | 0.362 | 0.438 | 1.18 | 326.3 |
| stage/render/prepare_assets | 0.301 | 0.383 | 0.71 | 271.6 |
| bigspace/total/ms | 0.268 | 0.330 | 0.98 | 241.9 |
| stage/render/prepare_flush | 0.263 | 0.388 | 0.61 | 237.0 |
| stage/render/prepare_meshes | 0.240 | 0.319 | 1.21 | 216.9 |
| stage/main/last | 0.236 | 0.378 | 0.99 | 213.0 |
| stage/render/extract_commands | 0.217 | 0.254 | 0.42 | 195.9 |
| stage/render/create_views | 0.201 | 0.251 | 0.57 | 181.0 |
| stage/render/prepare_batch_phases | 0.152 | 0.273 | 0.46 | 136.8 |
| encode/pass:main_transmissive_pass_3d/sum | 0.149 | 0.245 | 0.57 | 134.3 |
| stream/drive/ms | 0.143 | 0.181 | 0.51 | 129.1 |
| controller/move/ms | 0.125 | 0.230 | 0.54 | 112.7 |
| stream/tick/ms | 0.115 | 0.144 | 0.48 | 103.6 |
| stage/render/specialize | 0.103 | 0.123 | 3.31 | 93.2 |
| bigspace/high_precision/ms | 0.096 | 0.120 | 0.47 | 86.6 |
| stage/render/queue | 0.083 | 0.113 | 2.30 | 75.1 |
| stage/render/phase_sort | 0.074 | 0.097 | 0.20 | 66.8 |
| anim/evaluate_cpu/ms | 0.072 | 0.083 | 0.23 | 64.7 |
| bigspace/low_precision/ms | 0.070 | 0.091 | 0.33 | 63.1 |
| physics/step/ms | 0.056 | 0.081 | 0.45 | 50.7 |
| encode/resolve_diagnostics/sum | 0.056 | 0.099 | 0.17 | 50.7 |
| anim/evaluate/ms | 0.050 | 0.064 | 0.81 | 44.9 |
| controller/write/ms | 0.048 | 0.060 | 0.10 | 43.1 |
| controller/feed/ms | 0.045 | 0.058 | 0.33 | 40.4 |
| stage/render/prepare_collect_phase_buffers | 0.040 | 0.065 | 0.17 | 36.3 |
| terrain/update/ms | 0.037 | 0.049 | 0.21 | 33.1 |
| stage/render/cleanup | 0.029 | 0.039 | 0.24 | 26.0 |
| weather/map/ms | 0.029 | 0.037 | 0.13 | 25.7 |
| encode/camera_driver_span_begin/sum | 0.021 | 0.036 | 0.21 | 18.8 |
| encode/camera_driver_span_end/sum | 0.021 | 0.036 | 0.26 | 18.7 |
| weather/eval/ms | 0.011 | 0.015 | 0.04 | 9.7 |
| script/update/ms | 0.009 | 0.011 | 0.14 | 8.0 |
| script/input/ms | 0.006 | 0.007 | 0.06 | 5.4 |
| controller/avoid/ms | 0.006 | 0.008 | 0.08 | 5.2 |
| anim/apply/ms | 0.004 | 0.005 | 0.02 | 3.9 |
| far/select/ms | 0.004 | 0.004 | 0.26 | 3.6 |
| script/ui/ms | 0.003 | 0.004 | 0.02 | 3.1 |
| stream/poll_models/ms | 0.002 | 0.002 | 0.31 | 2.0 |
| stream/assets_ready/ms | 0.002 | 0.002 | 0.15 | 1.4 |
| character/finish/ms | 0.001 | 0.002 | 0.01 | 1.0 |
| stage/render/prepare | 0.001 | 0.004 | 0.03 | 1.0 |
| stream/promote/ms | 0.001 | 0.001 | 0.01 | 0.9 |
| weather/fx/ms | 0.001 | 0.001 | 0.00 | 0.9 |
| shapes/activate/ms | 0.001 | 0.001 | 0.15 | 0.8 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.00 | 0.6 |
| weather/apply/ms | 0.000 | 0.001 | 0.02 | 0.3 |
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
| crowd/joints_extracted/count | count | 149 | 181 | 2 |
| crowd/joints_uploaded/count | count | 4007 | 4007 | 4007 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 35.6 k | 35.6 k | 35.6 k |
| encode//max | ms | 0.64 | 2.37 | 0.60 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.21 | 0.03 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.26 | 0.02 |
| encode/finish_critical | ms | 1.07 | 12.07 | 1.03 |
| encode/pass:early prepass/max | ms | 0.85 | 1.88 | 1.03 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.79 | 1.57 | 0.81 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.14 | 0.57 | 0.13 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.34 | 1.83 | 0.33 |
| encode/pass:shadow_directional_light/max | ms | 0.93 | 12.07 | 1.03 |
| encode/resolve_diagnostics/max | ms | 0.05 | 0.17 | 0.04 |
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
| frame/work/ms | ms | 15.44 | 21.85 | 15.17 |
| gpu/timed/ms | ms | 15.43 | 17.25 | 15.17 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 1456 | 1456 | 1456 |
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
| phases/opaque3d/batch_sets | count | 20 | 20 | 20 |
| phases/opaque3d/bins | count | 810 | 810 | 810 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d/pipelines | count | 18 | 18 | 18 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 20 | 20 | 20 |
| phases/opaque3d_prepass/bins | count | 810 | 810 | 810 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d_prepass/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d_prepass/pipelines | count | 18 | 18 | 18 |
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
| preprocess/bind_groups_reused | count | 122 | 122 | 122 |
| process/cpu_usage | % | 24.28 | 37.80 | 24.40 |
| process/mem_usage | GiB | 3.40 | 3.55 | 3.55 |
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
| skin/blocks_changed/count | count | 6 | 7 | 2 |
| skin/blocks_skipped/count | count | 153 | 157 | 157 |
| skin/blocks_walked/count | count | 6 | 7 | 2 |
| skin/joint_bytes_written/bytes | bytes | 10.5 k | 12.5 k | 512 |
| skin/joints_written/count | count | 164 | 196 | 8 |
| skin/upload_writes/count | count | 5 | 6 | 2 |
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
| stream/latency/s | s | 0.07 | 0.07 | 0.07 |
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
| system/cpu_usage | % | 29.09 | 39.23 | 28.18 |
| system/mem_usage | % | 47.49 | 47.91 | 47.91 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2195 | 2195 | 2195 |
| textures/images | count | 1950 | 1950 | 1950 |
| views/all/batch_sets | count | 63 | 104 | 63 |
| views/all/bins | count | 2933 | 3519 | 2933 |
| views/all/count | count | 5 | 8 | 5 |
| views/all/instance_batches | count | 12 | 24 | 12 |
| views/all/instance_draws | count | 15.2 k | 30.5 k | 15.2 k |
| views/all/instance_slots | count | 147.5 k | 294.9 k | 147.5 k |
| views/all/items | count | 7780 | 12.2 k | 7780 |
| views/all/pipelines | count | 76 | 83 | 76 |
| views/all/pipelines_distinct | count | 63 | 63 | 63 |
| views/all/work_items | count | 152.8 k | 307.4 k | 152.8 k |
| views/cascade/batch_sets | count | 5 | 46 | 5 |
| views/cascade/bins | count | 861 | 1447 | 861 |
| views/cascade/count | count | 4 | 7 | 4 |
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
| views/main/batch_sets | count | 58 | 58 | 58 |
| views/main/bins | count | 2072 | 2072 | 2072 |
| views/main/count | count | 1 | 1 | 1 |
| views/main/instance_batches | count | 8 | 8 | 8 |
| views/main/instance_draws | count | 10.2 k | 10.2 k | 10.2 k |
| views/main/instance_slots | count | 98.3 k | 98.3 k | 98.3 k |
| views/main/items | count | 5056 | 5056 | 5056 |
| views/main/pipelines | count | 48 | 48 | 48 |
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
| anim/events/count | count | 0.17 | 3 | 150 |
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
| encode//count | count | 32.58 | 35 | 29.4 k |
| encode/bind_walk/init_textures | count | 6976 | 11.7 k | 6.29 M |
| encode/bind_walk/init_textures_skipped | count | 42.8 k | 52.5 k | 38.60 M |
| encode/bind_walk/inits | count | 527 | 641 | 475.4 k |
| encode/bind_walk/inits_skipped | count | 128 | 140 | 115.5 k |
| encode/bind_walk/merge_textures | count | 6889 | 11.5 k | 6.21 M |
| encode/bind_walk/merge_textures_skipped | count | 9062 | 17.4 k | 8.17 M |
| encode/bind_walk/merges | count | 103 | 123 | 93.2 k |
| encode/bind_walk/merges_skipped | count | 114 | 132 | 102.6 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 902 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 902 |
| encode/pass:early prepass/count | count | 1 | 1 | 902 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 902 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 902 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 902 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 902 |
| encode/queue/command_buffers | count | 42.58 | 45 | 38.4 k |
| encode/queue/submits | count | 2 | 2 | 1804 |
| encode/queue/write_buffer/bytes | bytes | 966.0 k | 2.49 M | 871.34 M |
| encode/queue/write_buffer/calls | count | 236 | 312 | 213.3 k |
| encode/queue/write_buffer_with/bytes | bytes | 38.8 k | 38.8 k | 34.98 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 8118 |
| encode/queue/write_texture/bytes | bytes | 6006 | 2.10 M | 5.42 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 906 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 902 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 1.00 | 2 | 900 |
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
| surface/deform_captures | count | 1 | 1 | 902 |
| surface/deform_casters | count | 1 | 1 | 902 |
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

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=medium --resolution 2560x1440 --bench-out target/perf\skylight_medium_20261214\balmora@2560x1440_--set_sf.graphics_preset=medium_arm=on-3 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 6%
- during the run: other processes 5% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (322 pmon samples)
- focus: clean
- nvidia-smi over the window (58 samples): GPU load **98%** (min 96%) · 2623 MHz (min 2610) · memory 8101 MHz · 90.8 W · 79 °C (max 80) · VRAM 5139 MiB · throttled 100% of samples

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
