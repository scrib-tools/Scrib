# The mega wishlist: master list (2026-11-27)

What a Crimson Desert, Cyberpunk 2077 or GTA VI-class open world should have, what Scrib has, and what is left.
Sources, code paths and gaps are in the area files; this page adds the priority tiers and the roadmap.
Owner's report: [`../reviews/wishlist-2026-11-28.html`](../reviews/wishlist-2026-11-28.html).
Adversarial check of the statuses: [`review.md`](review.md).

## Areas and headline numbers

| # | Area | built | partial | specced | missing | rows |
|---|---|---:|---:|---:|---:|---:|
| 01 | [Rendering](01-rendering.md) | 14 | 13 | 0 | 16 | 43 |
| 02 | [Sky, weather, water](02-sky-weather-water.md) | 16 | 7 | 6 | 9 | 38 |
| 03 | [World scale](03-world-scale.md) | 15 | 12 | 4 | 8 | 39 |
| 04 | [Cities and crowds](04-cities-crowds.md) | 6 | 12 | 6 | 9 | 33 |
| 05 | [Animation](05-animation.md) | 7 | 13 | 2 | 9 | 31 |
| 06 | [Physics, vehicles, water bodies](06-physics.md) | 6 | 11 | 11 | 8 | 36 |
| 07 | [AI](07-ai.md) | 6 | 10 | 15 | 6 | 37 |
| 08 | [Combat, movement, stealth](08-combat-movement.md) | 8 | 13 | 18 | 11 | 50 |
| 09 | [Systemic world](09-systemic-world.md) | 8 | 15 | 10 | 9 | 42 |
| 10 | [Characters](10-characters.md) | 8 | 6 | 0 | 16 | 30 |
| 11 | [Narrative](11-narrative.md) | 4 | 10 | 9 | 6 | 29 |
| 12 | [Audio](12-audio.md) | 7 | 12 | 1 | 14 | 34 |
| 13 | [UI and UX](13-ui-ux.md) | 10 | 10 | 7 | 8 | 35 |
| 14 | [Tools and modding](14-tools-modding.md) | 14 | 8 | 5 | 9 | 36 |
| 15 | [Engine tech](15-engine-tech.md) | 6 | 8 | 3 | 9 | 26 |
| 16 | [Game checklist](16-game-checklist.md), lines no area covers | 0 | 1 | 1 | 10 | 12 |
| | **Total** | **135** | **161** | **98** | **157** | **551** |

How to read the numbers:

- They count table rows, not unique features. Some features are seen from two or three areas (fighting NPCs in 07 and
  08, mouths in 05, 10 and 11, swimming in 02, 06 and 08).
- Rows differ widely in weight: one XL row can outweigh twenty S rows. Do not read 135/551 as "25 % done".
- `built` means seen in code, not tested in a running game: no build or game run happened in this research loop.
- Fixed during synthesis (area files edited): foliage back-lighting in 03 is `built` (as in 01); diving and fall
  damage in 06 and fighting NPCs in 07 are `specced` (as their roadmap or spec IDs show).

## Tiers

A tier is this synthesis's recommendation, not an owner decision. Order inside a tier follows the roadmap below.
It differs from the cross-lane order of 2026-11-26 (`docs/roadmaps/order.md`), which has a day in town in wave 1 and
the fight in wave 2; here the fight is P0 and the day in town P1.

| Tier | Meaning |
|---|---|
| P0 | Makes it a game: the play loop, wiring of things already built, the frame target, the crash floor |
| P1 | Makes the world live: the next wave once P0 holds |
| P2 | AAA parity: wanted, after the world lives |
| P3 | Later: parked or frozen by the owner, needs a go, waits upstream, only a modern setting needs it, or not wanted |
| - | Built (residual gaps stay in the area file) |

## What's left, by tier

Sizes are S/M/L/XL from the area files. Small wiring items belong inside their lane's slices, not as milestones of
their own (owner 2026-11-25).

### P0: make it a game

1. **A fight that happens.** Actors that fight (C17), an alerted NPC that acts, drive arbitration, attack tokens
   (07.2, 07.10, 07.27, 07.28, 08.15). Fix villagers treating a lawful player as an intruder (MA4g).
2. **A fight that reads.** Morrowind attack clips, directional reactions, hit sound, camera kick, sparks (05.16,
   05.17, 08.6, 08.40, 08.41, 12.19).
3. **A loop that closes.** Death and reload, skill use from play, wait/rest, level-up and stats screens, equip that
   changes the look, fall damage, stats that move you, look settings (16.1, 16.7, 09.36, 13.20, 09.6, 13.15, 10.7,
   06.34, 08.32, 08.33, 13.5).
4. **A story that moves the world.** Quest scripts that enable, lock and move things, and their edge events
   (11.8-11.11; DQ-6..9).
5. **Switch on what is built.** Mouths from voice, voices in release builds, impact, creature and UI sounds, NPC
   sight honouring a snuffed lamp (05.27, 11.13, 11.19, 12.16, 12.18, 12.21, 12.22, 06.9, 09.19).
6. **The floor.** 8.3 ms frame (ROADMAP 1.22), outfit LOD, log file and crash handler; also the floor hole and load
   drop PH-12/13 (01.43, 15.1, 15.4, 10.4, 14.34, 15.11).

### P1: make the world live

1. **A day in town:** doors, slot use, schedules, shelter, barks (04.10-04.12, 04.17, 07.15, 07.16, 07.18).
2. **Stakes:** locks, ownership, witnesses, guards, concerns, followers, morale (09.38-09.40, 07.12, 07.23, 07.24,
   07.29, 07.30).
3. **Fighting depth:** poise, parry, heavy attacks, weapon classes, bows and casting, takedowns, sneak eye.
4. **Movement:** turns, starts and stops, ladders and ledges, swimming, buoyancy.
5. **Light and image:** outdoor GI, decals, upscaler for AMD/Intel, exposure and grade, GPU VFX, texture streaming,
   skin shading, wind on trees.
6. **Finding your way:** quest status and tracking, world map, subtitles, HUD content, gamepad, display settings.
7. **Systemic elements:** material rules, visible fire, spells and weather as rule inputs.
8. **Shipping basics:** setup screen, save policy, device-lost recovery, dist package, input record and replay.
9. **Sound space:** DSP backend decision, limiter and occlusion, ambience layers.

### P2: AAA parity

1. **Faces and bodies:** heads, visemes already in P1, hair, cloth, dirt and blood, creator extras, crowd looks.
2. **Scale:** playable generated world, tree tiers, terrain virtual texture, crowd tiers and far crowds.
3. **Image:** many shadowed lights, reflections, HDR, area lights, material layers, path-traced Ultra.
4. **Sky and water:** seasons, storm sea, waterline, waterfalls, wakes, local fog, sky extras.
5. **Wild and social life:** wildlife spec, gossip and memory, group reactions, travel operators, crafting.
6. **Story craft:** cinematic conversations, cutscene sequencer, rule database, authoring and localisation.
7. **Tools:** world editor (XL, spec first), mod docs and manager, live reload, bots, Linux and Steam Deck.
8. **Unowned design:** modern progression, activity and encounter director, discovery rewards.

### P3: later

Owner-parked or frozen: traffic, anonymous street population, mounts, ships and wheeled vehicles, Luau growth,
vegetation beyond the go already given, seamless interiors, motion matching. Phase-later: co-op and replication.
Waiting upstream or on a measured need: meshlets, frame generation, Reflex, GPU decompression. Setting-dependent:
guns, police dispatch, phones, multiple heroes, async messages. Not wanted or non-goals: voxel fracture,
performance capture, bit-exact determinism, consoles without an owner and legal decision.

## Master table

ID = area number and row order in that area's feature table (16 = the checklist lines no area covers).

| ID | Feature | Status | Size | Tier |
|---|---|---|---|---|
| 01.1 | Physical lights, clustered shading | built | S | - |
| 01.2 | Area lights | missing | S-M | P2 |
| 01.3 | Sun cascades, soft shadows | built | L | - |
| 01.4 | Distant terrain shadow | built | M | - |
| 01.5 | Screen-space contact shadows | built | - | - |
| 01.6 | Many shadowed local lights | partial | XL | P2 |
| 01.7 | Dynamic diffuse GI, raster | partial | L | P1 |
| 01.8 | GI without ray tracing hardware | missing | L | P2 |
| 01.9 | Path-traced Ultra tier | partial | M | P2 |
| 01.10 | Sky ambient and sky reflections | built | - | - |
| 01.11 | Local reflection probes | missing | M | P2 |
| 01.12 | Screen-space / ray-traced reflections | partial | S-L | P2 |
| 01.13 | Screen-space ambient occlusion | built | - | - |
| 01.14 | Metal-rough PBR, pack maps, texture cook | built | - | - |
| 01.15 | Albedo de-lighting of legacy art | built | S | - |
| 01.16 | PBR map generation for legacy textures | missing | L | P2 |
| 01.17 | Texture streaming under a VRAM budget | partial | L | P1 |
| 01.18 | Layered materials | partial | XL | P2 |
| 01.19 | Skin, eye and cloth shading | missing | M-L | P1 |
| 01.20 | Strand or card hair shading | missing | L | P2 |
| 01.21 | Foliage back-lighting | built | - | - |
| 01.22 | Parallax / displacement | partial | S-L | P2 |
| 01.23 | Decals | missing | M | P1 |
| 01.24 | Virtualized geometry | missing | XL | P3 |
| 01.25 | GPU-driven draws, instancing, bindless | built | - | - |
| 01.26 | Occlusion culling | partial | M | P2 |
| 01.27 | TAA | built | - | - |
| 01.28 | DLSS Super Resolution + Ray Reconstruction | built | S | - |
| 01.29 | Vendor-neutral upscaler | missing | M | P1 |
| 01.30 | Motion vectors / reactive mask for transparents | partial | M | P1 |
| 01.31 | Frame generation | missing | M | P3 |
| 01.32 | Low-latency mode | missing | M | P3 |
| 01.33 | Exposure and eye adaptation | partial | M | P1 |
| 01.34 | Local exposure | missing | M | P2 |
| 01.35 | Tonemapper choice and colour grading | partial | S | P1 |
| 01.36 | HDR display output | missing | M-L | P2 |
| 01.37 | Bloom | built | - | - |
| 01.38 | Depth of field, motion blur, lens effects | missing | S | P2 |
| 01.39 | Sharpening, SMAA option | missing | S | P2 |
| 01.40 | GPU VFX system | partial | L | P1 |
| 01.41 | Order-independent transparency | missing | S | P2 |
| 01.42 | Quality presets, live switches, perf gates | built | M | - |
| 01.43 | 120 fps target (8.3 ms) | partial | L | P0 |
| 02.1 | Physical atmosphere, aerial perspective | built | - | - |
| 02.2 | Clock, calendar, sun path | built | - | - |
| 02.3 | Night sky, moons, moonlight | built | S | - |
| 02.4 | Aurora, rainbow, milky way, meteors | missing | S-M | P2 |
| 02.5 | Volumetric clouds and cloud shadows | built | M | - |
| 02.6 | Regional weather seen from afar | partial | M | P1 |
| 02.7 | Fly-through, voxel or authored clouds | missing | L | P3 |
| 02.8 | Height fog, ground banks, god rays | built | S | - |
| 02.9 | Local fog volumes | missing | S-M | P2 |
| 02.10 | Fog that swirls around actors | missing | M | P3 |
| 02.11 | Data-driven weather | built | S | - |
| 02.12 | Simulated weather (humidity, fronts) | missing | L | P3 |
| 02.13 | Rain, snow, ash particles blocked by roofs | built | S-M | - |
| 02.14 | Rain on lens, drips and runoff | missing | M | P2 |
| 02.15 | Lightning | partial | M | P2 |
| 02.16 | Hurricanes, tornadoes, debris | missing | L | P3 |
| 02.17 | Shared wind field (trees do not sway) | partial | M | P1 |
| 02.18 | Wetness, puddles, rain rings | built | M | - |
| 02.19 | Snow and ash cover with shelter | built | S | - |
| 02.20 | Deep-snow deformation, footprints | built | S | - |
| 02.21 | Character and gear wetness, mud | specced | S-M | P2 |
| 02.22 | Seasons | missing | L | P2 |
| 02.23 | Weather sound and ambience | built | - | - |
| 02.24 | Weather affects gameplay | partial | M-L | P1 |
| 02.25 | FFT ocean with CPU water query | built | S | - |
| 02.26 | Storm sea, crests and spray | partial | L | P2 |
| 02.27 | Shore waves, foam, wet sand | partial | M | P1 |
| 02.28 | Refraction, absorption, water reflections | built | M | - |
| 02.29 | Underwater medium and fog | built | S | - |
| 02.30 | Waterline, Snell window, caustics, shafts | specced | M-L | P2 |
| 02.31 | Lakes, pools, rivers with flow | built | M | - |
| 02.32 | River shear and solved flow | specced | M | P2 |
| 02.33 | Waterfalls | specced | M | P2 |
| 02.34 | Rain rings on water | built | S | - |
| 02.35 | Interactive ripples, wakes, splashes | specced | M | P2 |
| 02.36 | Swimming and currents | partial | M | P1 |
| 02.37 | Buoyancy | specced | M | P1 |
| 02.38 | Hull water masking, flooding, shallow water | missing | L | P3 |
| 03.1 | Streaming rings, lookahead, ms budgets | built | M | - |
| 03.2 | Large-world coordinates | built | L | - |
| 03.3 | Door loads and teleports behind a fade | built | M | - |
| 03.4 | Changes persist across streaming | built | S | - |
| 03.5 | Size-scaled draw distance | built | S | - |
| 03.6 | Size-tiered loading | missing | M | P1 |
| 03.7 | Memory budgets with eviction | partial | M | P1 |
| 03.8 | Interior prefetch within a budget | partial | S | P1 |
| 03.9 | Seamless interiors | specced | XL | P3 |
| 03.10 | Compressed IO, GPU decompression | missing | M | P2 |
| 03.11 | World-state layers | missing | M | P2 |
| 03.12 | Mesh LOD chains, dithered fades | built | - | - |
| 03.13 | Near merging, retained instance batches | built | - | - |
| 03.14 | HLOD, impostors, distant lights | built | - | - |
| 03.15 | GPU-only culling of statics | partial | M | P2 |
| 03.16 | Occlusion and terrain horizon culling | partial | M | P2 |
| 03.17 | Virtualized geometry | missing | XL | P3 |
| 03.18 | Far terrain shadows | built | S | - |
| 03.19 | Planet curvature, 10x view distance | specced | M | P3 |
| 03.20 | Streamed heightfield, CPU height queries | built | - | - |
| 03.21 | Terrain material blending and tiling | built | S | - |
| 03.22 | Terrain virtual texture | missing | L | P2 |
| 03.23 | Rock-to-ground blending | missing | M | P2 |
| 03.24 | Transient ground deformation | built | - | - |
| 03.25 | Persistent terrain edits | partial | M | P3 |
| 03.26 | Caves, overhangs, holes | specced | L | P3 |
| 03.27 | Grass and small plants | partial | M | P1 |
| 03.28 | Millions of trees | partial | L | P2 |
| 03.29 | GPU run-time scatter | specced | L | P2 |
| 03.30 | Foliage backlight and transmission | built | - | - |
| 03.31 | Generated landforms and erosion | built | - | - |
| 03.32 | Generated terrain in game | built | - | - |
| 03.33 | Climate, geology, lakes and rivers | partial | L | P2 |
| 03.34 | Ecological scatter | partial | M | P2 |
| 03.35 | Procedural rocks | partial | M | P2 |
| 03.36 | Points of interest with reachability | partial | L | P2 |
| 03.37 | Generated settlements and roads | partial | L | P2 |
| 03.38 | Interiors and dungeons for generated sites | missing | XL | P3 |
| 03.39 | Playable generated world | missing | XL | P2 |
| 04.1 | Merged outfits, shared joint palette | built | S | - |
| 04.2 | Animation LOD and budget | built | M | - |
| 04.3 | Idle variety | built | S | - |
| 04.4 | Pose sharing | missing | M | P2 |
| 04.5 | Representation tiers | partial | M | P2 |
| 04.6 | Instanced animated far crowd | specced | L | P2 |
| 04.7 | Appearance variation for crowds | missing | M | P2 |
| 04.8 | Persistent authored NPCs | partial | S | P1 |
| 04.9 | AI tiers and off-screen simulation | built | S | - |
| 04.10 | Daily schedules | specced | M | P1 |
| 04.11 | NPCs use the world | partial | M | P1 |
| 04.12 | Ambient behaviour | partial | M | P1 |
| 04.13 | Anonymous ambient population | missing | L | P3 |
| 04.14 | Residents for generated settlements | missing | XL | P3 |
| 04.15 | Tiled navmesh and queries | partial | M | P1 |
| 04.16 | Local avoidance | built | S | - |
| 04.17 | NPCs walk through doors | partial | M | P1 |
| 04.18 | Street and road graph | partial | M | P2 |
| 04.19 | Vehicle, cart and mount traffic | missing | XL | P3 |
| 04.20 | Travel operators and road travellers | specced | L | P2 |
| 04.21 | Sight, hearing, search | partial | M | P0 |
| 04.22 | Barks, greetings, chatter | partial | M | P1 |
| 04.23 | Personal space | specced | S | P2 |
| 04.24 | Witnesses, guards, wanted response | specced | L | P1 |
| 04.25 | Group reactions | missing | L | P2 |
| 04.26 | Blending into crowds | missing | M | P3 |
| 04.27 | Town draw cost | partial | L | P1 |
| 04.28 | Interiors behind loading doors | built | S | - |
| 04.29 | Seamless walk-in interiors | specced | XL | P3 |
| 04.30 | Rooms behind windows | missing | M | P2 |
| 04.31 | Street dressing | partial | M | P2 |
| 04.32 | Generated towns | partial | XL | P2 |
| 04.33 | City sound | missing | M | P2 |
| 05.1 | Data-driven pose graph | built | L | - |
| 05.2 | Parallel evaluation, LOD tiers | built | M | - |
| 05.3 | Compressed clips and cook | built | - | - |
| 05.4 | Animation streaming | missing | M | P3 |
| 05.5 | Retargeting onto any rig | built | M | - |
| 05.6 | Generated-clip factory and review | partial | M | P1 |
| 05.7 | Walk/jog/sprint locomotion | partial | M | P1 |
| 05.8 | Starts, stops, pivots | partial | M | P1 |
| 05.9 | Turn in place, orientation warp, lean | partial | M | P1 |
| 05.10 | Motion matching | missing | XL | P3 |
| 05.11 | Locomotion styles per person | partial | L | P2 |
| 05.12 | Foot placement and slope posture | partial | M | P1 |
| 05.13 | Creature and quadruped IK | missing | L | P3 |
| 05.14 | Swim, jump, mantle with hand contact | partial | M | P2 |
| 05.15 | Warping clips to targets | partial | M | P1 |
| 05.16 | Combat clip set with timed windows | partial | L | P0 |
| 05.17 | Directional, tiered hit reactions | partial | M | P0 |
| 05.18 | Sit, eat, doors, carry, props | partial | L | P1 |
| 05.19 | Two-character synced animation | missing | L | P2 |
| 05.20 | Gestures and social reactions | specced | M | P2 |
| 05.21 | Active ragdoll and get-up | built | S | - |
| 05.22 | Standing physical stagger | specced | M | P2 |
| 05.23 | Tails, ears, loose chains | built | S | - |
| 05.24 | Cloth: robes and skirts | partial | M | P2 |
| 05.25 | Hair with motion | missing | XL | P2 |
| 05.26 | ML or corrective deformers | missing | L | P3 |
| 05.27 | Blink and mouth morphs (voice not wired) | partial | S | P0 |
| 05.28 | Visemes from audio or text | missing | M | P1 |
| 05.29 | Expressions and emotion | missing | XL | P2 |
| 05.30 | Head tracking | built | S | - |
| 05.31 | Eye gaze and saccades | missing | M | P2 |
| 06.1 | Rigid-body world | built | - | - |
| 06.2 | Multicore solver | partial | S | P2 |
| 06.3 | Cooked, streamed static collision | built | M | - |
| 06.4 | Loose items: carry, drag, throw | built | M | - |
| 06.5 | Player collides with moving bodies | partial | S | P1 |
| 06.6 | Moving platforms | partial | M | P2 |
| 06.7 | Active ragdoll, knockdowns, deaths | built | M | - |
| 06.8 | Joints and constraints for gameplay | partial | L | P3 |
| 06.9 | Surface materials on contacts | partial | S | P0 |
| 06.10 | Transient ground deformation | built | M | - |
| 06.11 | Wind on bodies, cloth, debris | missing | M | P2 |
| 06.12 | Staged breakable props | partial | M | P1 |
| 06.13 | Debris with caps and fade | partial | S | P1 |
| 06.14 | Bashing doors and locks | partial | S | P1 |
| 06.15 | Pre-fractured chunks | specced | L | P3 |
| 06.16 | Building destruction | specced | XL | P3 |
| 06.17 | Grass trampling, cutting, burning | partial | M | P2 |
| 06.18 | Voxel or runtime fracture (not wanted) | missing | - | P3 |
| 06.19 | Seats on moving owners | specced | L | P2 |
| 06.20 | Route rides | specced | L | P2 |
| 06.21 | Mounts | specced | XL | P3 |
| 06.22 | Flying mounts, gliders | missing | L | P3 |
| 06.23 | Wheeled vehicles | missing | L | P3 |
| 06.24 | Vehicle damage and deformation | missing | XL | P3 |
| 06.25 | Player-sailed ships | missing | XL | P3 |
| 06.26 | Deck-local NPC navigation | specced | M | P3 |
| 06.27 | Shared CPU water query | built | S | - |
| 06.28 | Surface swimming and wading | partial | M | P1 |
| 06.29 | Diving, breath, drowning | specced | M | P2 |
| 06.30 | Underwater view | partial | M | P2 |
| 06.31 | Buoyancy | specced | M | P1 |
| 06.32 | Bodies disturb water | specced | M | P2 |
| 06.33 | Water on decks, flooding | missing | XL | P3 |
| 06.34 | Fall damage | specced | S | P0 |
| 06.35 | Levitation, slow fall, water walking | missing | M | P1 |
| 06.36 | Replicated physics | specced | L | P3 |
| 07.1 | Directive stacks, HTN planner | built | - | - |
| 07.2 | Utility drives that pick actions | partial | M | P0 |
| 07.3 | AI tiers, off-screen simulation | built | S | - |
| 07.4 | AI state saved and loaded | partial | S | P1 |
| 07.5 | Decision traces and overlays | built | M | - |
| 07.6 | Morrowind AI packages and script calls | partial | M | P1 |
| 07.7 | Graded sight | built | S | - |
| 07.8 | Hearing through doors | partial | M | P1 |
| 07.9 | Curious, search, return to post | built | S | - |
| 07.10 | Reaction when alerted | missing | L | P0 |
| 07.11 | Shared alerts and shouts | partial | S | P1 |
| 07.12 | Noticing the world (weapon, body, theft) | specced | L | P1 |
| 07.13 | Greetings, head turns, barks | partial | M | P1 |
| 07.14 | Temperament, personal space | specced | M | P2 |
| 07.15 | Daily schedules | specced | L | P1 |
| 07.16 | Using the world (smart objects) | partial | M | P1 |
| 07.17 | Errands | specced | L | P2 |
| 07.18 | Walking through doors | partial | M | P1 |
| 07.19 | Local avoidance | built | S | - |
| 07.20 | NPC jump, climb, vault links | specced | L | P2 |
| 07.21 | Flying and swimming paths | specced | L | P2 |
| 07.22 | Several navmesh sizes and anchors | partial | M | P2 |
| 07.23 | Witness walks to report | specced | L | P1 |
| 07.24 | Guards: warn, arrest, pursue | specced | L | P1 |
| 07.25 | Suspect description, disguise, heat | specced | M | P2 |
| 07.26 | Police dispatch and vehicle chases | missing | XL | P3 |
| 07.27 | NPCs and creatures that fight | specced | L | P0 |
| 07.28 | Attack tokens, move picker, skill | specced | L | P0 |
| 07.29 | Morale: flee, yield, surrender | specced | M | P1 |
| 07.30 | Companions | specced | L | P1 |
| 07.31 | Creatures placed and levelled | partial | M | P1 |
| 07.32 | Wildlife behaviour | missing | L | P2 |
| 07.33 | Ecosystem | missing | L | P3 |
| 07.34 | Memory, gossip, reputation | specced | L | P2 |
| 07.35 | NPC-to-NPC social life | missing | M | P2 |
| 07.36 | Group behaviour | missing | L | P2 |
| 07.37 | Language-model advisor | specced | L | P3 |
| 08.1 | Fixed-tick data moves, input buffer | built | - | - |
| 08.2 | Melee core: hits, stamina, hit-stop | built | - | - |
| 08.3 | Dodge roll with i-frames | built | S | - |
| 08.4 | Lock-on and soft aim | built | S | - |
| 08.5 | Guard | partial | S | P1 |
| 08.6 | Attack clips that look good | partial | L | P0 |
| 08.7 | Weapon classes with movesets | partial | M | P1 |
| 08.8 | Heavy, charged, running, jump attacks | specced | M | P1 |
| 08.9 | Poise and hyper-armour | specced | M | P1 |
| 08.10 | Backstep, knockdown, get-up | specced | M | P1 |
| 08.11 | Parry, riposte, backstab | specced | M | P1 |
| 08.12 | Kick, hazards, environmental kills | specced | M | P2 |
| 08.13 | Non-lethal, yield, mercy | specced | M | P2 |
| 08.14 | Per-limb hit shapes | partial | M | P2 |
| 08.15 | NPCs and creatures that fight | specced | L | P0 |
| 08.16 | Bows, throwing, spell delivery | specced | L | P1 |
| 08.17 | Guns, recoil, cover | missing | XL | P3 |
| 08.18 | Grapples, throws, wrestling | missing | L | P3 |
| 08.19 | Co-op hit authority | specced | L | P3 |
| 08.20 | Classic dice combat | specced | M | P3 |
| 08.21 | Kinematic mover | built | - | - |
| 08.22 | Sneak, walk, run, sprint | built | - | - |
| 08.23 | Start, stop, pivot, weight | partial | M | P1 |
| 08.24 | Mantle and vault | partial | M | P2 |
| 08.25 | Wall brace and stop | partial | S | P2 |
| 08.26 | Ledge hang, shimmy, ladders | specced | L | P1 |
| 08.27 | Free climbing with stamina | missing | L | P3 |
| 08.28 | Slide, dash, air moves | missing | M | P2 |
| 08.29 | Glide, grapple, swing | missing | L | P3 |
| 08.30 | Surface swimming and currents | partial | S | P1 |
| 08.31 | Diving and underwater | specced | L | P2 |
| 08.32 | Fall damage and hard landing | specced | S | P0 |
| 08.33 | Stats, load and magic change movement | missing | M | P0 |
| 08.34 | Mounts and mounted combat | specced | XL | P3 |
| 08.35 | Third-person camera rig | built | - | - |
| 08.36 | First person and view model | partial | M | P1 |
| 08.37 | Framed cameras | specced | M | P2 |
| 08.38 | Camera rigs as moddable data | partial | M | P2 |
| 08.39 | Rebinding, gamepad, hold/toggle | partial | S | P1 |
| 08.40 | Combat camera shake | partial | S | P0 |
| 08.41 | Hit sound, sparks, blood, decals | missing | M | P0 |
| 08.42 | Rumble, adaptive triggers | missing | S | P1 |
| 08.43 | Slow motion | missing | M | P3 |
| 08.44 | Difficulty, aim assist, combat accessibility | partial | M | P1 |
| 08.45 | Light, stance, speed detection | built | S | - |
| 08.46 | Detection HUD | specced | S | P1 |
| 08.47 | Silent takedowns | specced | M | P1 |
| 08.48 | Throw to distract | specced | M | P2 |
| 08.49 | Hide in grass or containers, hide bodies | missing | M | P2 |
| 08.50 | Prone | missing | M | P3 |
| 09.1 | Smart-object slots and verbs | built | L | - |
| 09.2 | Seats, beds, lean | partial | M | P1 |
| 09.3 | Swing doors | built | S | - |
| 09.4 | Carry, drag, throw | partial | M | P2 |
| 09.5 | Take items, containers, levelled loot | built | - | - |
| 09.6 | Equip, drop, weight, eat, read | partial | M | P0 |
| 09.7 | Breakables with spilled contents | built | M | - |
| 09.8 | Impact damage and interaction noise | built | M | - |
| 09.9 | Bash locks and crates | partial | S | P2 |
| 09.10 | Levers, switches, ladders, workstations | specced | L | P1 |
| 09.11 | Weld, rope, contraptions | missing | XL | P3 |
| 09.12 | Per-object persistence | built | - | - |
| 09.13 | Reset, respawn, tidy and repair | specced | M | P2 |
| 09.14 | World-change events for reactions | partial | M | P1 |
| 09.15 | Element and material rule table | partial | M | P1 |
| 09.16 | Fire spread | partial | M | P1 |
| 09.17 | Flames, smoke, char visuals | missing | M | P1 |
| 09.18 | Ground and grass fire | specced | M | P2 |
| 09.19 | Snuff and relight lamps | partial | S | P0 |
| 09.20 | Water wets and douses | partial | S | P1 |
| 09.21 | Electricity, ice, oil, steam | missing | L | P3 |
| 09.22 | Temperature on bodies | missing | M | P3 |
| 09.23 | Effect instances and stacking | built | S | - |
| 09.24 | Potions | built | S | - |
| 09.25 | Casting | partial | M | P1 |
| 09.26 | Enchanted items, scrolls, ingredients | specced | M | P1 |
| 09.27 | World-changing magic | specced | L | P2 |
| 09.28 | Spells and elements feed world rules | missing | S | P1 |
| 09.29 | Barter, disposition, persuasion | partial | S | P1 |
| 09.30 | Training, travel, spell buying, repair | partial | M | P2 |
| 09.31 | Alchemy, enchanting, spellmaking | specced | L | P2 |
| 09.32 | Recipes, smithing, cooking | missing | L | P3 |
| 09.33 | Gathering, skinning, fishing, farming | missing | L | P3 |
| 09.34 | Supply, demand, regional prices | missing | L | P3 |
| 09.35 | Housing, camp, storage | missing | L | P3 |
| 09.36 | Needs: rest and healing by sleep | partial | S | P0 |
| 09.37 | Scripted object behaviour | partial | M | P1 |
| 09.38 | Locks, keys, traps, lockpicking | specced | M | P1 |
| 09.39 | Ownership, stolen goods, fences | specced | M | P1 |
| 09.40 | Witnesses, bounty, arrest, jail | specced | L | P1 |
| 09.41 | Pickpocket, trespass, disguise | specced | M | P2 |
| 09.42 | Rules as mod data | partial | M | P2 |
| 10.1 | Modular parts, merged outfits | built | S | - |
| 10.2 | Shared joint palette | built | S | - |
| 10.3 | Slots with coverage and layers | built | M | - |
| 10.4 | Outfit mesh LOD (always LOD 0) | partial | S-M | P0 |
| 10.5 | Morph-bearing parts | built | - | - |
| 10.6 | Held items and hand lights | built | S | - |
| 10.7 | Player look follows equipment | missing | S-M | P0 |
| 10.8 | NPCs change look | missing | M | P1 |
| 10.9 | First-person body | built | S | - |
| 10.10 | Smooth joints on legacy bodies | partial | M | P2 |
| 10.11 | Cloth robes, skirts, capes | partial | L | P2 |
| 10.12 | Dyes, tints, wardrobe | missing | M | P2 |
| 10.13 | Character creator | missing | L | P1 |
| 10.14 | Class and birthsign choice | partial | M | P1 |
| 10.15 | Face and body sliders | partial | L | P3 |
| 10.16 | Modern head and body packs | missing | XL | P2 |
| 10.17 | Appearance saved and replicated | missing | S | P2 |
| 10.18 | Barber, tattoos | missing | M | P3 |
| 10.19 | Blink and talk morphs | partial | S | P0 |
| 10.20 | Expressions, visemes, quality heads | missing | XL | P2 |
| 10.21 | Skin and eye shading | missing | M-L | P1 |
| 10.22 | Card or strand hair | missing | L-XL | P2 |
| 10.23 | Race and beast skeletons, scale | built | - | - |
| 10.24 | Creatures with own rigs | built | - | - |
| 10.25 | Body build changes motion and stats | missing | M | P3 |
| 10.26 | Rule-driven appearance variety | missing | M | P2 |
| 10.27 | Hair growth, weight change | missing | M | P3 |
| 10.28 | Dirt, blood, wetness per character | missing | M-L | P2 |
| 10.29 | Wounds, scars, severed parts | missing | L | P3 |
| 10.30 | Enchantment glow | missing | S-M | P2 |
| 11.1 | Conversation session | built | - | - |
| 11.2 | Conditional line selection and results | built | S | - |
| 11.3 | Dialogue window with topic links | built | S | - |
| 11.4 | Persuasion and services | partial | S | P1 |
| 11.5 | Journal | built | - | - |
| 11.6 | Quest status, objectives, failure | specced | M | P1 |
| 11.7 | Tracked quest and guidance | specced | M | P1 |
| 11.8 | Global and object quest scripts | partial | M | P0 |
| 11.9 | Script edge events | specced | M | P0 |
| 11.10 | Quests changing the world | missing | L | P0 |
| 11.11 | Main quest completable | partial | L | P0 |
| 11.12 | Rule-database line selection | specced | M | P2 |
| 11.13 | Voiced greetings and chatter | partial | S | P0 |
| 11.14 | Combat, crime and event barks | partial | M | P1 |
| 11.15 | Subtitles for barks and scenes | missing | S | P1 |
| 11.16 | Timed quick replies | specced | M | P3 |
| 11.17 | Cinematic conversations | specced | L | P2 |
| 11.18 | Interrupts and resume | specced | M | P2 |
| 11.19 | Lip sync from voice | partial | S-M | P0 |
| 11.20 | Gaze, gestures, emotion in talk | partial | L | P2 |
| 11.21 | In-engine cutscenes | missing | XL | P2 |
| 11.22 | Performance capture (out of scope) | missing | - | P3 |
| 11.23 | Video playback | partial | S | P2 |
| 11.24 | Authoring format for new content | specced | L | P2 |
| 11.25 | Line IDs, string tables, voice keys | specced | M | P2 |
| 11.26 | Visible consequences and reactivity | partial | L | P1 |
| 11.27 | Event-started and generated quests | missing | L | P3 |
| 11.28 | Phone, letters, remote talk | missing | M | P3 |
| 11.29 | Co-op conversations, shared journal | partial | M | P3 |
| 12.1 | Bus tree, volumes, ducking | built | - | - |
| 12.2 | Cues, variants, instance caps | built | S | - |
| 12.3 | Voice priority and virtualisation | missing | M | P2 |
| 12.4 | Distance attenuation and panning | partial | S | P1 |
| 12.5 | HRTF, surround | missing | M | P3 |
| 12.6 | Occlusion and obstruction | missing | M | P1 |
| 12.7 | Propagation through rooms and portals | missing | L | P2 |
| 12.8 | Noise propagation for AI hearing | partial | M | P2 |
| 12.9 | Reverb and acoustic zones | missing | M | P2 |
| 12.10 | Indoor/outdoor snapshot | built | S | - |
| 12.11 | Weather beds, thunder, region sounds | built | M | - |
| 12.12 | Layered ambience | partial | M | P1 |
| 12.13 | World emitters | built | S | - |
| 12.14 | Wildlife and crowd soundscape | missing | M | P2 |
| 12.15 | Footsteps by surface | partial | M | P1 |
| 12.16 | Physics impact and slide sounds | partial | S-M | P0 |
| 12.17 | Water audio | missing | S-M | P1 |
| 12.18 | Creature sounds | partial | S | P0 |
| 12.19 | Combat sounds and telegraphs | specced | M | P0 |
| 12.20 | Door sounds | built | - | - |
| 12.21 | UI sounds | partial | S | P0 |
| 12.22 | NPC voices and idle chatter | partial | S | P0 |
| 12.23 | Bark priority and overlap | partial | M | P2 |
| 12.24 | Movie audio | built | - | - |
| 12.25 | Mood music and crossfade | partial | S | P1 |
| 12.26 | Adaptive music | missing | L | P2 |
| 12.27 | Diegetic music | missing | M | P3 |
| 12.28 | Vehicle, mount, machine audio | missing | L | P3 |
| 12.29 | DSP effects, master limiter | missing | M | P1 |
| 12.30 | Loudness, dynamic range, output device | missing | S-M | P2 |
| 12.31 | Procedural and synthesised sources | missing | L | P3 |
| 12.32 | Audio as mod content | partial | M | P2 |
| 12.33 | Audio debugging and profiling | partial | S | P2 |
| 12.34 | Co-op voice chat | missing | M | P3 |
| 13.1 | Screens, slots, themes as mod records | built | - | - |
| 13.2 | CSS theming per mod | built | S | - |
| 13.3 | Gamepad navigation and glyphs | partial | M | P1 |
| 13.4 | Rebinding and conflicts | built | S | - |
| 13.5 | Look sensitivity, invert, dead zones, FOV | missing | S | P0 |
| 13.6 | Main menu, pause, loading, intro | built | M | - |
| 13.7 | Save and load menu | built | S | - |
| 13.8 | Options and graphics pages | partial | M | P1 |
| 13.9 | Display settings | specced | M | P1 |
| 13.10 | First-run setup screen | specced | M | P1 |
| 13.11 | HUD | partial | M | P1 |
| 13.12 | Compass | partial | S | P2 |
| 13.13 | World map, places, pins | specced | L | P1 |
| 13.14 | Minimap, route line, guidance | specced | M | P2 |
| 13.15 | Inventory screen | partial | M | P0 |
| 13.16 | Container, barter, service list | built | - | - |
| 13.17 | Dialogue window and journal screens | built | - | - |
| 13.18 | Books and scrolls | partial | S | P1 |
| 13.19 | Toasts and message boxes | built | - | - |
| 13.20 | Stats, magic, level-up, rest screens | missing | L | P0 |
| 13.21 | Nameplates, markers, diegetic screens | partial | M | P2 |
| 13.22 | Text entry, on-screen keyboard, IME | missing | M | P1 |
| 13.23 | Subtitles and captions | specced | M | P1 |
| 13.24 | Text, HUD and menu scale | partial | M | P2 |
| 13.25 | High contrast, colour-blind, reduce motion | partial | M | P2 |
| 13.26 | Narration and navigation assist | missing | XL | P3 |
| 13.27 | Safe area and ultrawide | specced | S | P2 |
| 13.28 | Localisation | partial | M | P2 |
| 13.29 | Mod settings and UI extension points | built | - | - |
| 13.30 | Mod manager screen | specced | M | P2 |
| 13.31 | Photo mode | missing | M | P2 |
| 13.32 | Rumble and adaptive trigger settings | missing | S | P1 |
| 13.33 | Tutorials, hints, help | missing | M | P2 |
| 13.34 | Difficulty and assists menu | missing | S | P1 |
| 13.35 | Console, perf and feature panels | built | - | - |
| 14.1 | Layered VFS, load order, profiles | built | S | - |
| 14.2 | Record database, patches, conflicts | built | M | - |
| 14.3 | Importers into the bake | built | M | - |
| 14.4 | Content-addressed incremental bake | built | M | - |
| 14.5 | First-run setup and bake progress | specced | M | P1 |
| 14.6 | Asset hot reload | partial | S | P2 |
| 14.7 | Record hot reload | partial | M | P2 |
| 14.8 | Script hot reload | partial | S | P3 |
| 14.9 | Re-bake during play, CSS reload | specced | M | P2 |
| 14.10 | Sandboxed Luau scripting | partial | M | P3 |
| 14.11 | Rule hooks | specced | M | P3 |
| 14.12 | Script debugger and profiler view | missing | M | P3 |
| 14.13 | Mod API docs and examples | missing | M | P2 |
| 14.14 | In-game mod manager | specced | M | P2 |
| 14.15 | Mod packaging, portal, co-op sync | missing | L | P3 |
| 14.16 | World editor | missing | XL | P2 |
| 14.17 | Greybox test levels as data | built | S | - |
| 14.18 | Worldgen tooling | partial | L | P2 |
| 14.19 | Quest and dialogue authoring | specced | L | P2 |
| 14.20 | Animation, VFX, material editors | missing | XL | P3 |
| 14.21 | Asset viewers | built | S | - |
| 14.22 | Developer console | built | S | - |
| 14.23 | Live tunables and A/B | built | M | - |
| 14.24 | Entity inspector | partial | M | P2 |
| 14.25 | Debug draw | partial | M | P2 |
| 14.26 | Render-target viewer | built | S | - |
| 14.27 | Perf panel | built | S | - |
| 14.28 | CPU/GPU timeline capture | built | S | - |
| 14.29 | Scripted benchmarks and A/B suite | built | M | - |
| 14.30 | Remote inspection for agents | built | S | - |
| 14.31 | CI gate | built | M | - |
| 14.32 | Automated play and soak | partial | L | P2 |
| 14.33 | Input record and replay | missing | M | P1 |
| 14.34 | Crash reporter and log file | missing | S | P0 |
| 14.35 | Opt-in telemetry | missing | M | P3 |
| 14.36 | Multi-user world editing | missing | L | P3 |
| 15.1 | Multithreaded frame at target | partial | L | P0 |
| 15.2 | Background task pools | built | S | - |
| 15.3 | Frame-budgeted streaming scheduler | built | - | - |
| 15.4 | Retained GPU scene and GPU culling | partial | L | P0 |
| 15.5 | Pipeline precache behind a reveal gate | built | S | - |
| 15.6 | Virtualised geometry, mesh shaders | missing | XL | P3 |
| 15.7 | GPU decompression, direct IO | missing | L | P3 |
| 15.8 | Memory budgets and gauges | partial | M | P1 |
| 15.9 | Custom allocator, frame pools | missing | S | P3 |
| 15.10 | Renderer error and device-lost recovery | missing | M | P1 |
| 15.11 | Crash handler and minidumps | missing | S | P0 |
| 15.12 | Shipping build and packaging | partial | M | P1 |
| 15.13 | Windows PC | built | S | - |
| 15.14 | Linux and Steam Deck | partial | M | P2 |
| 15.15 | macOS | missing | M | P3 |
| 15.16 | Consoles | missing | XL | P3 |
| 15.17 | Versioned, atomic, off-thread saves | built | S | - |
| 15.18 | Save UX: autosave, thumbnails, fallback | partial | M | P1 |
| 15.19 | Mod-aware saves | specced | M | P2 |
| 15.20 | Cloud saves | missing | S | P3 |
| 15.21 | 60 Hz tick, input as commands | built | - | - |
| 15.22 | Net-ready player identity | partial | M | P2 |
| 15.23 | Seeded, order-independent RNG | partial | S | P2 |
| 15.24 | Replication, prediction, co-op | specced | XL | P3 |
| 15.25 | Steam lobbies, invites, achievements | specced | M | P3 |
| 15.26 | Bit-exact determinism (non-goal) | missing | - | P3 |
| 16.1 | Death screen, reload, respawn | missing | S | P0 |
| 16.2 | Romance, friendship, hangouts | missing | L | P3 |
| 16.3 | Minigames | missing | M | P3 |
| 16.4 | Repeatable activities | missing | L | P2 |
| 16.5 | Random encounters and world events | specced | L | P2 |
| 16.6 | Companion jobs from a camp | missing | L | P3 |
| 16.7 | Skills improve by use | partial | S | P0 |
| 16.8 | Perks or skill trees | missing | L | P2 |
| 16.9 | More than one hero | missing | L | P3 |
| 16.10 | Messages and ghosts from other players | missing | L | P3 |
| 16.11 | New Game Plus, endgame | missing | M | P3 |
| 16.12 | Discovery rewards and collectibles | missing | M | P2 |
