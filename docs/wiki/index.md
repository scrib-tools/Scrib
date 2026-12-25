# Scrib wiki

The on-demand reference for how Scrib works **now**, how Bevy 0.20 works, and what the industry does. Read this
index, then only the page you need. Pages are current truth, never history: what was tried and how it went lives
in the ledger (`../ledger/`), old reasoning in history (research, briefs, `archive/` folders: hidden from default
searches by the root `.ignore`, open by path when a page sends you there).

## Rules for pages

- **One page per topic, ≤ 6 KB.** Split a page that grows past that; link, don't repeat.
- **Current state only.** No "as built on date X", no abandoned designs, no measurements older than the last
  change (put dated results in the ledger). A page that is wrong is a bug: fix it in the same slice that changed
  the behaviour.
- **Evidence, not prose.** Every claim about code carries `path:line` (our code) or `bevy_<crate>/src/...:line`
  (Bevy 0.20 source in `~/.cargo/registry/src/*/bevy_*-0.20.0/`, or our vendored copy in `superfargoth/vendor/`).
  Industry claims cite the source (talk, paper, engine doc URL).
- **Fixed shape** for engine pages: *What it does* (3-5 lines) / *How it works* (data flow, the main types and
  systems, path:line) / *Bevy features used* (link to `bevy/`) / *Switches and counters* (`--off` parts, perf gauges)
  / *Known limits* (current, with ledger links) / *Specs* (links to the design spec, if any).
- Plain, direct English. No em dashes.

## Rules for the ledger (`../ledger/<system>.md`)

One line per attempt, newest first, never edited after the fact except to add a later verdict:
`YYYY-MM-DD | what was tried | measured result (scene, ms, counters) | verdict: kept / reverted / opt-in / open | commit or doc`.
Briefs paste the ledger lines of their system. Before proposing a change, grep the ledger for it.
Perf words: a **stutter** is a frame over 1.5x the moving median of 60 frames (report "stutters/min"); a **hitch**
is a frame over 25 ms (report "hitches"). A/B differences under ~0.5 ms are run-to-run noise (old path walk read
10.71, 10.95 and 11.72 ms across 2026-11-11/12); interleave the arms (`perf suite --arm`), 3+ runs each, and give
main/render/GPU ms beside the frame. Below that size the verdict is "inconclusive", which never deletes or freezes code.

## Pages

### Engine (`engine/`)
<!-- one line each: link to engine/NAME.md, then what it covers -->
[Shadows](engine/shadows.md): sun cascades and PCSS, lamp shadow budget and cache, mover shadows, contact shadows, presets
[Lights](engine/lights.md): lamp lights from content, reach, clustering, night ambient and moonlight
[Sky, atmosphere, weather](engine/sky-atmosphere-weather.md): Bevy atmosphere and our patches, clouds, fog, weather state driving them
[Streaming](engine/streaming.md): exterior cell streaming, spawning, floating origin, what a placement becomes, origin-shift guard, `--off` parts and stream counters
[Statics and LOD](engine/statics-and-lod.md): precombine, far field, experimental static scene (`--scene`), opt-in `NoCpuCulling` path
[Frame and views](engine/frame-and-views.md): cameras and shadow views in an exterior frame, driving plugins, perf suite and report sections
[Pipeline warm-up](engine/pipeline-warmup.md): reveal gate, compile pool, pipeline precache and baked catalog, how to measure load holds
[Characters](engine/characters.md): NPC and player assembly, merged parts, skin joint blocks (P5), first-person roles and view copies
[The adjustable human](engine/parametric-human.md): one human model shaped by named weights, live expressions, its word in a level, its sliders
[Skin, eyes and hair](engine/skin-eyes-hair.md): how they answer to light, the file of looks, putting a look on any mesh
[Animation](engine/animation.md): graph runtime, ops, humanoid graph, LOD tiers A0-A3, foot IK, clip sources and bake
[Locomotion, action, camera](engine/locomotion-and-action.md): fixed tick, mover, action chooser, player feel, camera, first-person eye
[Content pipeline](engine/content-pipeline.md): VFS, records, mods, Morrowind ESM/BSA/NIF adapters, the bake steps and store
[Content as data](engine/content-as-data.md): what is a text file and what is Rust, which file to edit for a routine, gesture, object use, schedule or clip, the census
[Terrain and water](engine/terrain-and-water.md): baked tiles, clipmaps, CDLOD, far shadow map; FFT ocean, wave twin, shore, pools
[Terrain](engine/terrain.md), [tiles](engine/terrain-tiles.md), [switches](engine/terrain-switches.md): bake, clipmaps, tile providers, far shadow map, ground shapes, selection gate
[Water surface](engine/water-surface.md), [level map](engine/water-level-map.md), [switches](engine/water-switches.md): WaterPlugin, FFT ocean, clipmap, foam, M1-M4, visibility gate
[Water bodies](engine/water-bodies.md): rivers, lakes, falls, spray, reactive water, rest bodies, networks off meshes, query across joins
[Water shore](engine/water-shore.md), [shore window](engine/water-shore-window.md): shore bed, ground window, sand look, rim targets, Swash foam, window state machine
[Swimming and floating](engine/swimming-and-floating.md): swimming FL-5c, floating BY-6
[Particles](engine/particles.md): effects from text files, how gameplay asks for one, the pool and its budget
[Cloth](engine/cloth.md): kinds of cloth from text files, how one hangs, a level's cloths, wind and shelters
[Heat haze](engine/heat-haze.md): hot air over fires, lava and hot ground bends the picture; records, choice, the pass
[Textures](engine/textures.md): BCn KTX2 cook, de-light, normal-map companions, tangents, runtime layer
[Physics](engine/physics.md): rapier world, collision from NIF, item bodies, carry, Rapier ragdolls, Delirium takeovers
[Interaction](engine/interaction.md): smart-object defs and bake, point index, claims, focus and verbs, activation pipeline, seats, swing doors, rest hook
[World map](engine/map.md): the map screen, its marks and target seam, baked tiles, what is not wired yet
[UI and menus](engine/ui-and-menus.md): UI kit, CSS theme, screen stack, main and pause menus, options, intro, dev console
[Changing the interface with a mod](engine/modding-the-interface.md): for people who write mods: colours, font, a screen's layout, themes, HUD parts and layouts, menu background, with examples a test loads; what a mod cannot do
[Saves](engine/saves.md): save file format, atomic write, sections, quickload, save/load screens
[RPG and scripting](engine/rpg-and-scripting.md): dialogue, journal, quests, stats, MWScript interpreter, parked Luau
[Navmesh and AI](engine/nav-and-ai.md): Recast bake, nav and AI cores, what the game wires (PGRD wander only)
[Audio](engine/audio.md): buses, mixer, cues, music, footsteps, Morrowind sound adapter
[App and dev tools](engine/app-and-dev-tools.md): subcommands, scenes, `--off`, perf suite, BRP, cargo_turn and owner_launch
[Feature switches](engine/feature-switches.md): one live switch per costly feature, `toggle`/`features`, Features panel (Ctrl+F3), flip delta and A/B cost, part rows

### Bevy 0.20 (`bevy/`)
[Render and visibility](bevy/render-and-visibility.md): extraction, visibility and culling (CPU/GPU, `NoCpuCulling`, ranges), retained bins, GPU preprocessing, views, shadow views; path:line in Bevy 0.20
[Render assets and materials](bevy/render-assets-and-materials.md): RenderAsset flow, AssetEvent to render world, GpuImage reuse, material bind groups and bindless slabs, mesh slab allocator
[Skinning and animation](bevy/skinning-and-animation.md): SkinnedMesh extraction, joint buffers and motion vectors, morph targets, skinned batching, bevy_animation graph
[Schedules, transforms, ECS](bevy/schedules-transforms-ecs.md): main and render schedules, pipelined rendering, transform propagation and static optimisation, big_space grids and floating origin
[Shadows and lights](bevy/shadows-and-lights.md): cascades, point/spot shadow views, retained state, vendored shadow cache patch, clustering, probes
<!-- one line each -->

### Industry standards (`industry/`)
<!-- one line each -->
[Open-world streaming](industry/open-world-streaming.md): partitions, HLOD, async budgets, large-world coordinates, UE5/CDPR/RAGE/Decima
[GPU-driven rendering](industry/gpu-driven-rendering.md): retained scenes, per-view GPU culling, indirect draws, CPU cost per entity
[Shadows](industry/shadows.md): cascades, virtual and cached shadow maps, local-light budgets, contact and far shadows
[Character animation](industry/character-animation.md): motion matching vs blend graphs, warping, foot placement, anim budget, crowds, modular merge
[First person](industry/first-person.md): true first person vs arms rig, view model FOV, camera styles, first-person melee
[Bevy projects](industry/bevy-projects.md): what other Bevy open-world projects do, and that none reach the target scale
[Clouds and weather](industry/clouds-and-weather.md): Nubis/HZD coverage maps, regional influence, envelope clouds, rain under cloud density, UE local fog, why local storms must not be pillars
[Crimson Desert](industry/crimson-desert.md): per-pixel RT GI and RT AO, SSR with an RT fallback, lit volumes, displacement/parallax and screen-space displacement; what fits our CPU-bound frame (screen-space lamp shadows)
[Cyberpunk: one frame](industry/cyberpunk-frame.md): the raster frame pass by pass from two published captures: G-buffer, AO, shadows, light tiles, GI and fog volumes, SSR, post, with sizes and formats
[Cyberpunk: the look](industry/cyberpunk-look.md): area lights, portal lights, probe GI, layered materials, transparency, with published ms; benchmark runs on the owner's laptop
[Decima: the look](industry/decima-look.md): irradiance volumes over the day, baked sky visibility, height fog + atmosphere, cubemaps, antialiasing (Horizon, Death Stranding)
[Seamless doors](industry/seamless-doors.md): seeing and walking through a doorway into another space; the OpenMW fork, render to texture vs stencil in Bevy, the recommended design, who said what
[FableFlight](industry/fableflight.md): code study of an open-source flight sim with a horizon-wide view; what makes its distance cheap (satellite far albedo, SSE LOD, sliced map refresh, 160 km clouds, shadowed haze), ranked takeaways for us

## Ledgers (`../ledger/`)
<!-- one line each: link to ../ledger/NAME.md, N entries, last date -->
[audio](../ledger/audio.md): 1 entry, last 2026-12-22 (battle music)
[shadows](../ledger/shadows.md): 22 entries, last 2026-11-12 (sun cascades, lamp cache, resets A1-B2, PCSS, lamp reach)
[sky-weather](../ledger/sky-weather.md): 17 entries, last 2026-11-12 (atmosphere medium P1, clouds, fog, night lighting, rain)
[effects](../ledger/effects.md): magic effects, casting clocks, triggers
[water](../ledger/water.md): 1 entry, last 2026-11-12 (water pass, SSPR reflections; older water lines in sky-weather)
[perf](../ledger/perf.md): 27 entries, last 2026-11-12 (frame time: culling, bind groups, skinning, ceilings, A/B)
[streaming](../ledger/streaming.md): 16 entries, last 2026-11-12 (cell streaming, origin shift, stutters)
[statics](../ledger/statics.md): 22 entries, last 2026-11-15 (precombine, static scene, far field, LOD, NoCpuCulling)
[animation](../ledger/animation.md): 15 entries, last 2026-11-12 (IK P-IK1..5, gaits, foot lock, anim LOD, 2026-11-12 audit, AN-/AL-/PL- verdicts)
[combat-feel](../ledger/combat-feel.md): 13 entries, last 2026-11-12 (combat C1-C4, guard, lock-on, first-person melee and view model, CB-/FP- verdicts)
[physics](../ledger/physics.md): 20 entries, last 2026-11-11 (fix plan slices 1-10, Delirium takeovers and hits, collision rules, PH- verdicts)
[textures](../ledger/textures.md): 5 entries, last 2026-11-13 (pack profiles per source, TX- verdicts)
