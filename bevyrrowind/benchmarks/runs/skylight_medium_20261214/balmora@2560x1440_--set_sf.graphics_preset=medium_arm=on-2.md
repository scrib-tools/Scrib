# `exterior_balmora`

- bench_ground: false · build: release · camera: [-202.6, 90.2, 324.8] -> [-292.6, 2.2, 204.8] · cell: Bevyrrowind - Balmora (4 cells) · focus: clean · gpu: NVIDIA GeForce RTX 4060 Laptop GPU (Vulkan, 617.42) · off: none · prepass: false · present: AutoNoVsync · render: raster dlss=quality · resolution: 2560x1440 · rings: near None far None · tunables: anim.tint.stagger.impulse_gain=1 (mod: mod mw: decision: a combat blow's push is the rules' push (mw_combat::push), applied whole by Delirium's partial ragdoll (delirium-reactions.md D3, owner 2026-12-03; framework default 0.5)); combat.poise.broken_s=1.5 (mod: mod mw: reference: Veloren Dazed stun, its crit window (combat-veloren.md §4; was mw.combat.poise.broken_s)); combat.poise.per_mv=20 (mod: mod mw: reference: Veloren poise ladder on a 100 pool, a 1H light ~20 so a bare body breaks on the third (combat-veloren.md §4, combat-adapter.md; was mw.combat.poise.per_mv, BG-126)); combat.poise.regen_delay_s=1 (mod: mod mw: reference: Veloren 1 s re-stun buffer (combat-veloren.md §4; was mw.combat.poise.regen_delay_s)); combat.poise.regen_per_s=0.1 (mod: mod mw: reference: Veloren 10/s cap on a 100 pool (combat-veloren.md §4; was mw.combat.poise.regen_per_s)); exposure.adapt.dark_near=0.35 (mod: mod mw: measured: 2026-12-08, Balmora at noon: Overcast 1.4 stops under Clear on screen (owner 2026-11-26: about 1.5); 1.2 at the framework's 0.5); exposure.expected.day=0.3 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: +0.33 at 12:00, +0.23 to +0.35 at 8:00 (framework default 2.4: open ground, no buildings)); exposure.expected.horizon=-0.5 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -0.32 at 19:30, -0.78 at 20:00 (framework default 2)); exposure.expected.night=-1.2 (mod: mod mw: measured: 2026-12-08, Balmora, median of 5 views, Clear: -1.5 at 20:30, -1.2 at 3:30; -3.1 at 21:00, where the exposure floor holds (framework default -1.9)); exposure.indoor.expected=-4.7 (mod: mod mw: measured, weakly: 2026-12-08, one view in each of two rooms, 4.5 and 5.3 stops under EV 7 (framework default 0); caves read brighter, -2.6 in the one read); exposure.mode=schedule (command line: benchmark or screenshot run); far.handoff_scale=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); groundcover.blades.enabled=on (mod: mod mw: owner: 2026-12-09: what is built is on in the real game (GC-3: carpet good, trampling nice; framework default off)); lod.bias=0.875 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_distance_m=20 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); lod.size_cull.min_px=3 (preset: sg.view_distance medium; measured: docs/ledger/statics.md 2026-10-12 (bias and size culling per level)); render.bloom=on (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.bloom.intensity=0.1 (preset: sg.post medium; industry: screen-space-effects research 4.11 (bloom); ROADMAP 1.3 (temporal resolve)); render.emitter.flame.floor=0.25 (mod); render.emitter.flame.nits=115.19999694824219 (mod); render.emitter.glow.floor=0.25 (mod); render.emitter.glow.nits=115.19999694824219 (mod); render.gi.probes=off (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.ssao.quality=low (preset: sg.lighting medium; measured: docs/ledger/shadows.md 2026-10-21 (GTAO per level); gi.md slice 1); render.upscaling=quality (command line: env BEVYRROWIND_DLSS (deprecated: --set render.upscaling=value)); sf.graphics_preset=custom (preset: derived from its members); sg.effects=medium (preset: level requested); sg.lighting=medium (preset: level requested); sg.post=high (preset: derived from its members); sg.shadows=medium (preset: level requested); sg.sky=medium (preset: level requested); sg.textures=medium (preset: level requested); sg.view_distance=medium (preset: level requested); sg.water=medium (preset: level requested); shadow.contact=on (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.length_m=0.3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.steps=8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.contact.thickness_m=0.1 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.filter=auto (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.atlas.static_size_px=4096 (preset: sg.shadows medium; industry: HDRP and Godot default local-light atlas 4096 (Shadows-in-HDRP; Godot lights_and_shadows)); shadow.lamp.contact=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.lamp.count=48 (preset: sg.shadows medium; industry + owner 2026-11-30 (far census shadows appeared only up close: 16 of 26 lamps held a map): every lamp inside the fade distance holds one, the 4096 atlas fits them by shrinking all tiles together (URP/HDRP rescale; Godot's default 4096 atlas holds 88 shadows in smaller slots for farther lights, lights_and_shadows); 16 vs 48 lamps measured no ms difference (ledger shadows 2026-11-22); the atlas cap (shadow.lamp.atlas.max_lamps 48)); shadow.lamp.fade_m=35,45 (mod: mod mw: guess: covers Balmora street blocks without nearby lamp shadow pop-in (visual-checks/shadows.md, audit 2026-11-01; framework default 15-25 m)); shadow.lamp.map_size_px=512 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.cascades=3 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.distance_m=190 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.overlap=0.15 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft=off (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.soft_size_texels=10 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); shadow.sun.split_lambda=0.8 (preset: sg.shadows medium; measured: docs/ledger/shadows.md 2026-10-19 (cascades), owner 2026-11-01 (lamp contact), SH-12/SH-14/SH-16); sky.clouds.map_per_sample=off (preset: sg.sky medium; industry: weather.md (distant weather)); sky.clouds.noise.v2=on (mod: mod mw: owner: 2026-12-09: the new clouds are on in the real game, judged there (WE-20 open; framework default off)); surface.puddles=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); surface.shelter=on (preset: sg.effects medium; industry: surface-weather.md "Budget"); texture.max_size_px=1024 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.layers=16 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); texture.parallax.relief_steps=0 (preset: sg.textures medium; measured: docs/ledger/textures.md 2026-11-13 (cap); textures.md §9 T4d (parallax)); water.quality=medium (preset: sg.water medium; industry: water.md "Performance budgets")
- 922 frames over 15.0 s · **median 16.33 ms (61 fps)** · mean 16.27 · p95 18.23 · p99 18.96 (1% low 53 fps) · worst 34.26 ms · 1 spikes over 1.5× median · 4.0 stutters/min (work 0.0/min)
- warm-up: 201 frames over 3.3 s, worst 23.2 ms
- hitches (> 40.8 ms): **0** measured, 0 in warm-up
- timed GPU passes: 14.62 ms of a 16.27 ms mean frame (passes Bevy doesn't time, CPU and waits are the rest)
- verdict: FAIL

## Gates

- **FAIL** Median frame 16.33 ms, limit 11 ms
- **FAIL** worst frame 34.26 ms, limit 33 ms

## GPU passes (Bevy-timed)

Per frame = per run x runs per frame (a time-sliced pass runs every Nth frame).

| pass | GPU ms/frame | GPU ms/run | GPU p95/run | runs/frame | CPU ms |
|---|---:|---:|---:|---:|---:|
| main_opaque_pass_3d | 5.016 | 5.022 | 5.287 | 1.00 | 0.071 |
| dlss_super_resolution | 2.210 | 2.212 | 2.505 | 1.00 | 0.179 |
| sky_visibility | 0.982 | 0.983 | 1.332 | 1.00 | 0.004 |
| early prepass | 0.830 | 0.831 | 1.192 | 1.00 | 0.097 |
| clouds_irradiance | 0.657 | 0.657 | 0.664 | 1.00 | 0.001 |
| main_transmissive_pass_3d | 0.637 | 0.638 | 1.026 | 1.00 | 0.008 |
| sun_visibility | 0.534 | 0.535 | 0.898 | 1.00 | 0.006 |
| atmosphere_luts | 0.389 | 0.389 | 0.726 | 1.00 | 0.003 |
| clouds_trace | 0.356 | 0.356 | 0.378 | 1.00 | 0.001 |
| atmos_froxel_inject | 0.340 | 0.340 | 0.684 | 1.00 | 0.001 |
| bloom | 0.331 | 0.331 | 0.335 | 1.00 | 0.058 |
| water_velocity | 0.315 | 0.315 | 0.308 | 1.00 | 0.001 |
| clouds_composite | 0.248 | 0.248 | 0.251 | 1.00 | 0.002 |
| ssao | 0.239 | 0.239 | 0.257 | 1.00 | 0.007 |
| clouds_resolve | 0.126 | 0.126 | 0.130 | 1.00 | 0.001 |
| upscaling | 0.123 | 0.123 | 0.138 | 1.00 | 0.004 |
| uniform_allocation | 0.121 | 0.121 | 0.146 | 1.00 | 0.020 |
| render_sky | 0.114 | 0.114 | 0.115 | 1.00 | 0.002 |
| gpu_instance_materialization | 0.097 | 0.098 | 0.091 | 1.00 | 0.004 |
| tonemapping | 0.093 | 0.093 | 0.092 | 1.00 | 0.003 |
| bin_unpacking | 0.089 | 0.089 | 0.110 | 1.00 | 0.015 |
| surface_trail | 0.087 | 0.088 | 0.080 | 1.00 | 0.002 |
| clustering | 0.064 | 0.064 | 0.073 | 1.00 | 0.020 |
| clouds_shadow | 0.059 | 0.059 | 0.067 | 1.00 | 0.003 |
| early_mesh_preprocessing | 0.057 | 0.057 | 0.081 | 1.00 | 0.004 |
| lightprobe_irradiance_map | 0.054 | 0.435 | 0.785 | 0.12 | 0.001 |
| water_caustics | 0.051 | 0.051 | 0.058 | 1.00 | 0.012 |
| water_snapshot | 0.051 | 0.051 | 0.087 | 1.00 | 0.001 |
| water_sspr | 0.048 | 0.048 | 0.048 | 1.00 | 0.002 |
| water_fft | 0.048 | 0.048 | 0.047 | 1.00 | 0.002 |
| atmos_froxel_integrate | 0.029 | 0.029 | 0.031 | 1.00 | 0.001 |
| per_view_shadow_pass | 0.029 | 0.029 | 0.045 | 1.00 | 0.006 |
| lightprobe_radiance_map | 0.028 | 0.225 | 0.231 | 0.12 | 0.003 |
| main_transparent_pass_3d | 0.027 | 0.027 | 0.032 | 1.00 | 0.165 |
| range_unpacking | 0.026 | 0.026 | 0.031 | 1.00 | 0.003 |
| water_mips | 0.019 | 0.019 | 0.018 | 1.00 | 0.002 |
| surface_exposure_far | 0.013 | 0.039 | 0.041 | 0.34 | 0.002 |
| grass_generate | 0.013 | 0.013 | 0.015 | 1.00 | 0.003 |
| surface_exposure | 0.012 | 0.040 | 0.041 | 0.30 | 0.001 |
| atmosphere_environment | 0.011 | 0.011 | 0.013 | 1.00 | 0.003 |
| clouds_fog_light | 0.010 | 0.010 | 0.011 | 1.00 | 0.001 |
| night_sky | 0.010 | 0.010 | 0.010 | 1.00 | 0.001 |
| grass_cull | 0.009 | 0.009 | 0.012 | 1.00 | 0.004 |
| sparse buffer updates | 0.006 | 0.006 | 0.007 | 1.00 | 0.003 |
| lightprobe_copy | 0.002 | 0.018 | 0.016 | 0.12 | 0.003 |
| auxiliary_views | 0.002 | 0.002 | 0.003 | 1.00 | 0.003 |
| lightprobe_downsampling_first_pass | 0.002 | 0.014 | 0.014 | 0.12 | 0.001 |
| lightprobe_downsampling_second_pass | 0.001 | 0.011 | 0.011 | 0.12 | 0.001 |
| blas_build | 0.000 | 0.002 | 0.002 | 0.00 | 0.004 |
| weather_map | — | — | — | - | — |

## Per-frame costs (ms)

| counter | mean | p95 | max | total |
|---|---:|---:|---:|---:|
| render/thread/ms | 15.297 | 17.260 | 33.05 | 14103.8 |
| render/busy/ms | 8.001 | 9.153 | 15.62 | 7376.8 |
| main/busy/ms | 7.086 | 8.023 | 11.84 | 6533.1 |
| stage/render/prepare_views | 6.840 | 8.761 | 10.88 | 6306.2 |
| render/acquire/ms | 6.784 | 8.699 | 10.80 | 6254.7 |
| encode//sum | 6.176 | 8.240 | 13.74 | 5694.6 |
| stage/render/render | 5.386 | 6.313 | 22.92 | 4966.0 |
| render/graph/ms | 4.751 | 5.614 | 7.49 | 4380.9 |
| stage/render/graph_submit | 3.535 | 4.373 | 6.27 | 3259.5 |
| stage/main/post_update | 3.005 | 3.589 | 5.98 | 2770.6 |
| encode/submit | 2.158 | 2.583 | 4.03 | 1989.8 |
| stage/main/fixed_main_loop | 1.549 | 1.856 | 3.35 | 1428.1 |
| encode/finish_wall | 1.418 | 1.965 | 3.16 | 1307.1 |
| stage/main/update | 1.325 | 1.535 | 2.09 | 1221.8 |
| stage/render/camera_driver | 1.126 | 1.275 | 1.59 | 1038.5 |
| encode/pass:shadow_directional_light/sum | 0.991 | 1.596 | 2.54 | 914.1 |
| encode/pass:early prepass/sum | 0.839 | 1.182 | 1.48 | 773.5 |
| encode/pass:main_opaque_pass_3d/sum | 0.795 | 1.141 | 1.54 | 733.1 |
| stage/render/prepare_resources | 0.611 | 0.767 | 0.99 | 563.7 |
| stage/render/prepare_write_phase_buffers | 0.547 | 0.746 | 0.92 | 504.4 |
| render/present/ms | 0.512 | 0.603 | 17.17 | 472.3 |
| stage/main/pre_update | 0.448 | 0.551 | 0.75 | 412.9 |
| stage/render/prepare_bind_groups | 0.398 | 0.560 | 0.81 | 366.7 |
| stage/main/first | 0.353 | 0.423 | 1.17 | 325.6 |
| encode/pass:main_transparent_pass_3d/sum | 0.353 | 0.513 | 0.72 | 325.3 |
| stage/render/prepare_assets | 0.290 | 0.375 | 0.68 | 267.0 |
| bigspace/total/ms | 0.263 | 0.319 | 0.75 | 242.2 |
| stage/render/prepare_flush | 0.256 | 0.370 | 0.66 | 236.0 |
| stage/main/last | 0.229 | 0.338 | 0.69 | 211.6 |
| stage/render/prepare_meshes | 0.229 | 0.301 | 1.11 | 211.2 |
| stage/render/extract_commands | 0.210 | 0.248 | 0.41 | 193.4 |
| stage/render/create_views | 0.188 | 0.240 | 0.37 | 173.8 |
| encode/pass:main_transmissive_pass_3d/sum | 0.150 | 0.227 | 0.52 | 138.2 |
| stage/render/prepare_batch_phases | 0.149 | 0.263 | 0.50 | 137.1 |
| stream/drive/ms | 0.138 | 0.166 | 0.36 | 127.0 |
| stream/tick/ms | 0.110 | 0.131 | 0.33 | 101.3 |
| controller/move/ms | 0.103 | 0.151 | 0.44 | 95.3 |
| stage/render/specialize | 0.099 | 0.118 | 3.28 | 91.5 |
| bigspace/high_precision/ms | 0.093 | 0.114 | 0.45 | 85.7 |
| stage/render/queue | 0.079 | 0.102 | 2.30 | 72.6 |
| stage/render/phase_sort | 0.073 | 0.095 | 0.28 | 67.2 |
| bigspace/low_precision/ms | 0.071 | 0.088 | 0.56 | 65.1 |
| anim/evaluate_cpu/ms | 0.070 | 0.081 | 0.27 | 64.3 |
| encode/resolve_diagnostics/sum | 0.065 | 0.106 | 0.41 | 59.9 |
| physics/step/ms | 0.051 | 0.073 | 0.29 | 47.3 |
| controller/write/ms | 0.047 | 0.059 | 0.19 | 43.7 |
| anim/evaluate/ms | 0.046 | 0.060 | 0.25 | 42.4 |
| controller/feed/ms | 0.044 | 0.056 | 0.25 | 40.3 |
| stage/render/prepare_collect_phase_buffers | 0.040 | 0.066 | 0.16 | 37.0 |
| terrain/update/ms | 0.036 | 0.047 | 0.08 | 33.1 |
| stage/render/cleanup | 0.028 | 0.039 | 0.26 | 25.6 |
| weather/map/ms | 0.027 | 0.035 | 0.09 | 24.6 |
| encode/camera_driver_span_end/sum | 0.024 | 0.037 | 0.26 | 21.7 |
| encode/camera_driver_span_begin/sum | 0.023 | 0.035 | 0.09 | 21.1 |
| weather/eval/ms | 0.010 | 0.014 | 0.06 | 9.0 |
| script/update/ms | 0.008 | 0.009 | 0.03 | 7.4 |
| script/input/ms | 0.006 | 0.007 | 0.01 | 5.2 |
| controller/avoid/ms | 0.005 | 0.007 | 0.02 | 4.8 |
| anim/apply/ms | 0.004 | 0.005 | 0.15 | 3.9 |
| far/select/ms | 0.004 | 0.004 | 0.03 | 3.4 |
| script/ui/ms | 0.003 | 0.004 | 0.02 | 3.0 |
| stream/poll_models/ms | 0.002 | 0.002 | 0.02 | 1.6 |
| stream/assets_ready/ms | 0.001 | 0.002 | 0.05 | 1.3 |
| character/finish/ms | 0.001 | 0.002 | 0.00 | 1.1 |
| stream/promote/ms | 0.001 | 0.001 | 0.02 | 1.0 |
| weather/fx/ms | 0.001 | 0.001 | 0.01 | 0.8 |
| stage/render/prepare | 0.001 | 0.003 | 0.02 | 0.8 |
| shapes/activate/ms | 0.001 | 0.001 | 0.00 | 0.6 |
| stream/poll_fetches/ms | 0.001 | 0.001 | 0.01 | 0.6 |
| terrain/select/ms | 0.000 | 0.001 | 0.03 | 0.4 |
| weather/apply/ms | 0.000 | 0.001 | 0.01 | 0.3 |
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
| crowd/c1/count | count | 104 | 105 | 104 |
| crowd/c1/joints/count | count | 4236 | 4268 | 4236 |
| crowd/c1/meshes/count | count | 972 | 980 | 972 |
| crowd/c2/count | count | 244 | 244 | 244 |
| crowd/c2/joints/count | count | 3999 | 3999 | 3999 |
| crowd/c2/meshes/count | count | 1094 | 1094 | 1094 |
| crowd/hidden/count | count | 0 | 0 | 0 |
| crowd/joint_blocks/count | count | 159 | 159 | 159 |
| crowd/joints_extracted/count | count | 136 | 181 | 69 |
| crowd/joints_uploaded/count | count | 4007 | 4007 | 4007 |
| crowd/pinned/count | count | 0 | 0 | 0 |
| ecs/entities | count | 35.6 k | 35.6 k | 35.6 k |
| encode//max | ms | 0.67 | 2.25 | 0.65 |
| encode/camera_driver_span_begin/max | ms | 0.02 | 0.09 | 0.02 |
| encode/camera_driver_span_end/max | ms | 0.02 | 0.26 | 0.02 |
| encode/finish_critical | ms | 1.05 | 2.54 | 1.12 |
| encode/pass:early prepass/max | ms | 0.82 | 1.48 | 0.68 |
| encode/pass:main_opaque_pass_3d/max | ms | 0.78 | 1.54 | 1.01 |
| encode/pass:main_transmissive_pass_3d/max | ms | 0.14 | 0.52 | 0.15 |
| encode/pass:main_transparent_pass_3d/max | ms | 0.35 | 0.72 | 0.36 |
| encode/pass:shadow_directional_light/max | ms | 0.94 | 2.54 | 1.12 |
| encode/resolve_diagnostics/max | ms | 0.06 | 0.41 | 0.05 |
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
| frame/work/ms | ms | 15.27 | 17.81 | 15.14 |
| gpu/timed/ms | ms | 15.27 | 17.81 | 15.14 |
| grass/blades/far |  | 0 | 0 | 0 |
| grass/blades/mid |  | 0 | 0 | 0 |
| grass/blades/near |  | 0 | 0 | 0 |
| grass/overflows |  | 0 | 0 | 0 |
| grass/visible_slices |  | 0 | 0 | 0 |
| groundcover/batches/count | count | 0 | 0 | 0 |
| groundcover/jobs/pending | count | 0 | 0 | 0 |
| groundcover/scatter/us | us | 2218 | 2218 | 2218 |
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
| phases/opaque3d/bins | count | 809 | 809 | 809 |
| phases/opaque3d/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d/pipelines | count | 18 | 18 | 18 |
| phases/opaque3d/unbatchable | count | 0 | 0 | 0 |
| phases/opaque3d_prepass/batch_sets | count | 20 | 20 | 20 |
| phases/opaque3d_prepass/bins | count | 809 | 809 | 809 |
| phases/opaque3d_prepass/instance_batches | count | 2 | 2 | 2 |
| phases/opaque3d_prepass/instance_draws | count | 4570 | 4570 | 4570 |
| phases/opaque3d_prepass/instance_slots | count | 41.0 k | 41.0 k | 41.0 k |
| phases/opaque3d_prepass/items | count | 2232 | 2232 | 2232 |
| phases/opaque3d_prepass/non_mesh | count | 1 | 1 | 1 |
| phases/opaque3d_prepass/pipelines | count | 18 | 18 | 18 |
| phases/opaque3d_prepass/unbatchable | count | 0 | 0 | 0 |
| phases/shadow/batch_sets | count | 5 | 46 | 35 |
| phases/shadow/bins | count | 861 | 1447 | 861 |
| phases/shadow/instance_batches | count | 4 | 16 | 12 |
| phases/shadow/instance_draws | count | 5076 | 20.3 k | 15.2 k |
| phases/shadow/instance_slots | count | 49.2 k | 196.6 k | 147.5 k |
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
| preprocess/bind_groups | count | 7 | 73 | 55 |
| preprocess/bind_groups_created | count | 2 | 64 | 48 |
| preprocess/bind_groups_materialize | count | 0 | 0 | 0 |
| preprocess/bind_groups_ranges | count | 5 | 9 | 7 |
| preprocess/bind_groups_reused | count | 122 | 122 | 122 |
| process/cpu_usage | % | 20.10 | 29.55 | 20.56 |
| process/mem_usage | GiB | 3.40 | 3.42 | 3.42 |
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
| skin/blocks_changed/count | count | 6 | 7 | 3 |
| skin/blocks_skipped/count | count | 153 | 157 | 156 |
| skin/blocks_walked/count | count | 6 | 7 | 3 |
| skin/joint_bytes_written/bytes | bytes | 10.2 k | 12.5 k | 9216 |
| skin/joints_written/count | count | 160 | 196 | 144 |
| skin/upload_writes/count | count | 3 | 5 | 2 |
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
| system/cpu_usage | % | 26.36 | 32.99 | 23.70 |
| system/mem_usage | % | 47.30 | 47.44 | 47.44 |
| terrain/patches | count | 370 | 370 | 370 |
| textures/gpu_mib | MiB | 2195 | 2195 | 2195 |
| textures/images | count | 1950 | 1950 | 1950 |
| views/all/batch_sets | count | 63 | 104 | 93 |
| views/all/bins | count | 2931 | 3517 | 2931 |
| views/all/count | count | 5 | 8 | 5 |
| views/all/instance_batches | count | 12 | 24 | 20 |
| views/all/instance_draws | count | 15.2 k | 30.5 k | 25.4 k |
| views/all/instance_slots | count | 147.5 k | 294.9 k | 245.8 k |
| views/all/items | count | 7780 | 12.2 k | 7780 |
| views/all/pipelines | count | 76 | 83 | 76 |
| views/all/pipelines_distinct | count | 63 | 63 | 63 |
| views/all/work_items | count | 152.8 k | 307.4 k | 253.8 k |
| views/cascade/batch_sets | count | 5 | 46 | 35 |
| views/cascade/bins | count | 861 | 1447 | 861 |
| views/cascade/count | count | 4 | 7 | 4 |
| views/cascade/instance_batches | count | 4 | 16 | 12 |
| views/cascade/instance_draws | count | 5076 | 20.3 k | 15.2 k |
| views/cascade/instance_slots | count | 49.2 k | 196.6 k | 147.5 k |
| views/cascade/items | count | 2724 | 7143 | 2724 |
| views/cascade/pipelines | count | 28 | 35 | 28 |
| views/cascade/work_items | count | 49.2 k | 203.7 k | 150.2 k |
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
| views/main/bins | count | 2070 | 2070 | 2070 |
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
| anim/events/count | count | 0.13 | 3 | 122 |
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
| encode//count | count | 32.58 | 35 | 30.0 k |
| encode/bind_walk/init_textures | count | 6976 | 11.7 k | 6.43 M |
| encode/bind_walk/init_textures_skipped | count | 50.2 k | 59.9 k | 46.27 M |
| encode/bind_walk/inits | count | 527 | 641 | 485.9 k |
| encode/bind_walk/inits_skipped | count | 136 | 148 | 125.4 k |
| encode/bind_walk/merge_textures | count | 6889 | 11.5 k | 6.35 M |
| encode/bind_walk/merge_textures_skipped | count | 9062 | 17.4 k | 8.36 M |
| encode/bind_walk/merges | count | 103 | 123 | 95.2 k |
| encode/bind_walk/merges_skipped | count | 118 | 136 | 108.6 k |
| encode/camera_driver_span_begin/count | count | 1 | 1 | 922 |
| encode/camera_driver_span_end/count | count | 1 | 1 | 922 |
| encode/pass:early prepass/count | count | 1 | 1 | 922 |
| encode/pass:main_opaque_pass_3d/count | count | 1 | 1 | 922 |
| encode/pass:main_transmissive_pass_3d/count | count | 1 | 1 | 922 |
| encode/pass:main_transparent_pass_3d/count | count | 1 | 1 | 922 |
| encode/pass:shadow_directional_light/count | count | 1 | 1 | 922 |
| encode/queue/command_buffers | count | 42.58 | 45 | 39.3 k |
| encode/queue/submits | count | 2 | 2 | 1844 |
| encode/queue/write_buffer/bytes | bytes | 951.6 k | 2.47 M | 877.39 M |
| encode/queue/write_buffer/calls | count | 235 | 310 | 217.1 k |
| encode/queue/write_buffer_with/bytes | bytes | 38.8 k | 38.8 k | 35.76 M |
| encode/queue/write_buffer_with/calls | count | 9 | 9 | 8298 |
| encode/queue/write_texture/bytes | bytes | 5877 | 2.10 M | 5.42 M |
| encode/queue/write_texture/calls | count | 1.00 | 2 | 926 |
| encode/resolve_diagnostics/count | count | 1 | 1 | 922 |
| physics/inserts | count | 0 | 0 | 0 |
| physics/rebases | count | 0 | 0 | 0 |
| physics/removals | count | 0 | 0 | 0 |
| physics/steps | count | 0.98 | 2 | 900 |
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
| surface/deform_captures | count | 1 | 1 | 922 |
| surface/deform_casters | count | 1 | 1 | 922 |
| surface/deform_gaps | count | 0 | 0 | 0 |
| surface/shelter_far_redraws | count | 0.00 | 1 | 1 |
| surface/shelter_redraws | count | 0.00 | 1 | 1 |
| surface/steps | count | 0 | 0 | 0 |
| terrain/upload/bytes | bytes | 0 | 0 | 0 |
| weather/strikes | count | 0 | 0 | 0 |
| window/hidden | count | 0 | 0 | 0 |
| window/unfocused | count | 0 | 0 | 0 |
| world/origin_shifts | count | 0 | 0 | 0 |

## Hitches (> 40.8 ms; slowest 0, time order; churn = this frame + the one before)

(none)

## Run

- `target/profiling/bench-ab.exe` view Balmora --bench benchmarks/exterior_balmora.json --set sf.graphics_preset=medium --resolution 2560x1440 --bench-out target/perf\skylight_medium_20261214\balmora@2560x1440_--set_sf.graphics_preset=medium_arm=on-2 --bench-baseline none
- env: BEVYRROWIND_DLSS=quality
- before the run: GPU 0%, CPU 12%
- during the run: other processes 6% CPU (system minus this process)
- other GPU work during the run: none ≥ 15% SM (322 pmon samples)
- focus: clean
- nvidia-smi over the window (58 samples): GPU load **98%** (min 98%) · 2620 MHz (min 2610) · memory 8101 MHz · 91.3 W · 78 °C (max 80) · VRAM 5425 MiB · throttled 100% of samples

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
