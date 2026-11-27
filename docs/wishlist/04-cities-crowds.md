# 04 Cities and crowds: dense towns, interiors, pedestrians, traffic, city life

Written 2026-11-27. Streaming, HLOD and settlement terrain are in 03; character animation in 05; vehicles and mounts in
06; individual AI, police and wildlife in 07; ownership and crime rules in 09; appearance in 10. Status: `built` /
`partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass (presence and wiring read or grepped, not run),
`D` = docs only (all ms figures are from our ledgers, D). **Every web source below was read as a search summary only, so
all external claims are U** (not read in full).

## Top of the art

- **The Matrix Awakens / City Sample (UE5, tech demo):** 35,000 simulated pedestrians, 17,000 traffic vehicles, 45,073
  parked cars, 260 km of roads ([Epic](https://www.unrealengine.com/en-US/wakeup),
  [PC Gamer](https://www.pcgamer.com/au/the-matrix-awakens-contains-38146-driveable-cars-of-which-we-can-drive-zero), U).
  Mass AI drives crowds and traffic over a procedurally built city with density settings
  ([docs](https://dev.epicgames.com/documentation/unreal-engine/city-sample-project-unreal-engine-demonstration), U).
  MetaHuman crowds: full actors near, instanced meshes with baked GPU animation far
  ([docs](https://dev.epicgames.com/documentation/metahuman/metahuman-crowds-in-unreal-engine), U). The Witcher 4 demo
  (not the game) shows a busy town on that stack at 60 fps on PS5
  ([TechSpot](https://www.techspot.com/news/108172-stunning-new-witcher-4-footage-runs-60fps-base.html), U).
- **Kingdom Come: Deliverance II:** nearly 2,400 NPCs, about half in one city, all keeping daily routines and reacting
  even when the player is far away, with AI level of detail hidden from scripters
  ([GDC 2026](https://schedule.gdconf.com/session/supporting-thousands-of-npcs-in-kingdom-come-deliverance-kingdom-come-deliverance-ii/915120), U).
- **Assassin's Creed Unity:** crowds quoted up to 10,000, with pooled AI level of detail swapping low- and high-detail
  NPCs unseen ([GDC 2015](https://www.gdcvault.com/play/1022141/Massive-Crowd-on-Assassin-s),
  [TechRadar](https://www.techradar.com/news/gaming/inside-assassin-s-creed-unity-ubisoft-s-leap-of-faith-1268435/2), U).
- **Hitman:** over 1,000 crowd NPCs active in a level and reacting to the player, upgraded to full NPCs when needed
  ([Game Developer](https://gamedeveloper.com/design/the-ai-of-hitman-2016-),
  [GDC 2012](https://gdcvault.com/play/1015315/Crowds-in-Hitman), U).
- **Watch Dogs: Legion:** a "Census" system gives every citizen a profile, schedule and relationships
  ([Game Developer](https://gamedeveloper.com/design/how-watch-dogs-legion-s-play-as-anyone-simulation-works),
  [GDC 2021](https://www.gdcvault.com/play/1027018/), U).
- **Cyberpunk 2077:** police pursuit finds lanes on a graph across a vertical city and generates spawn points off the
  main thread ([GDC 2025](https://gdcvault.com/play/1035509/Heat-MaxTac-and-Blockades-Expanding), U). Instanced
  standing crowds, no updates for occluded characters beyond 5 m (Tremblay GDC 2024, via our
  [crowd spec](../../superfargoth/docs/specs/crowd-lod.md), D/U). The sequel's stated aim is a far more reactive crowd
  ([VGC](https://www.videogameschronicle.com/news/cyberpunk-2077s-sequel-is-aiming-for-the-most-realistic-crowds-in-any-game), U).
- **RDR2:** townsfolk follow scripted day routines and react to being followed
  ([PC Gamer](https://www.pcgamer.com/uk/red-dead-redemption-2-npcs-lead-interesting-lives), U).
- **GTA VI (pre-release showings; no post-release analysis read):** many cars and pedestrians at once
  ([DF coverage](https://ixbt.games/en/news/2026/08/28/430928-eksperty-nazvali-gta-vi-odnoi-iz-samyx-vpecatliaiushhix-demonstracii-grafiki-vsex-vremen-i-narodov.html), U);
  an "enormous" number of enterable buildings, no official count
  ([report](https://www.techtroduce.com/gta-vi-enterable-buildings-enormous), U).
- **Crimson Desert:** towns of working residents who need help and turn hostile or set bounties when harmed
  ([Gematsu](https://www.gematsu.com/2026/02/crimson-desert-features-overview-3-life-in-pywel-trailer), U).
- **Windows without rooms:** interior mapping draws a parallax room in the window shader
  ([van Dongen](https://joostdevblog.blogspot.com/2018/09/interior-mapping-real-rooms-without.html); in Marvel's
  Spider-Man per [Automaton](https://automaton-media.com/en/news/20231201-23558/), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### Crowd rendering and animation

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Merged outfit (mesh per material), shared joint palette, off-thread assembly | all | built | `sf/sf_character_bevy/src/lib.rs` | V | CW-7 unchanged-skin skip awaits its A/B (D) | S | |
| Animation LOD tiers and budget | UE Animation Budget Allocator | built | `sf/sf_anim_bevy/src/lod.rs` | V | no occlusion-driven skip (CP2077) | M | occlusion |
| Idle variety: phase and rate desync | all | built | `sf/sf_anim_graph/src/variety.rs` | V | clip variety is content | S | clips |
| Pose sharing between look-alike characters | UE Animation Sharing | missing | audit G5 | V | each near NPC pays in full | M | |
| Representation tiers (rig, proxy, hidden) | UE Mass, AC Unity | partial | `sf/sf_character(_bevy)/src/crowd.rs`: bands, gauges, far-hide switch | V | no proxy swap (CROWD-2; far hiding measured only -0.3 ms, noise, D) | M | CROWD-1 re-test |
| Animated instanced far crowd (bone textures) | City Sample, MetaHuman crowds | specced | CROWD-4, parked | V | far walkers stand frozen | L | CROWD-2, bake |
| Appearance variation for anonymous crowds | City Sample, AC Unity, GTA | missing | outfits come from records only | V | no generated looks | M | 10 |

### Population and simulation

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Persistent authored NPCs across streaming | Bethesda, KCD2 | partial | `mw/mw_walkers_bevy` `poses.rs`, `crossing.rs`, `bodiless.rs` | V | poses saved only once a cell unloads (`persist_actor_poses` is called by a test only); owner checks open | S | saves |
| AI tiers, caps per CPU tier, off-screen logical simulation | KCD2, AC Unity | built | `sf/sf_ai/src/{alloc,logical,promote}.rs`, `sf_ai_bevy`, `mw_walkers_bevy/src/logical.rs` | V | caps (High 128 full / 400 reduced) provisional, unmeasured (AIM); 110 m wake radius | S | |
| Daily schedules: home, work, sleep, shop hours | KCD2, RDR2 | specced | AI11, MA8; only a `next_window_edge` hook returning none | V | nobody has a day | M | doors, AI14 |
| NPCs use the world: sit, work, sleep, vend | UE Smart Objects, RDR2 | partial | `sf/sf_interaction(_bevy)` claims and seats | V | no walker claims a slot on its own | M | AI14 |
| Ambient behaviour: wander, shelter from storms, lamps at dusk | RDR2, KCD2 | partial | wander/idle HTN `mw/mw_ai/src/methods.rs` | V | AI27 not built | M | AI14, weather |
| Anonymous ambient population by place, hour, weather | GTA, Unity, Cyberpunk | missing | owner: parked (2026-11-25) | V | streets only hold authored NPCs | L | tiers, looks, nav |
| Residents for generated settlements | none at this scale | missing | `mw/mw_worldgen/src/town.rs` places buildings only | V | 10x towns and hamlets are empty | XL | schedules, interiors, nav |

### Moving through a city

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Tiled navmesh, corridors, sliced queries | UE, RAGE | partial | `sf/sf_nav*` | V/D | player anchor only, humanoid class only (D) | M | NV5 |
| Local avoidance (ORCA, lanes, doorway yielding) | RVO2, Detour Crowd | built | `sf/sf_controller/src/avoid.rs`, walkers' `Avoider` | V | walls not in the solve (NV7b); crowd cost unmeasured | S | NVM |
| NPCs walk through doors between spaces | Bethesda, KCD2 | partial | `sf_nav` world graph; tier 0 routes it | V | no live door traversal (AI12) | M | AI12 |
| Street/road graph for long walks | RAGE path nodes, UE ZoneGraph | partial | `sf/sf_nav/src/route_graph/`, bake in `sf_nav_bake` | V | no shell loads it (NV12f); no lanes or sidewalks | M | NV12c3-f |
| Vehicle, cart and mount traffic | GTA, City Sample, Cyberpunk | missing | designs `specs/{travel,interaction-vehicles}.md`; only moving-base riding in `sf_controller` | V | nothing drives or rides; mounts and ships frozen by owner | XL | 06, lanes |
| Travel operators and road travellers | RDR2, Mount & Blade | specced | AI45, AI46, TV1; no `sf_travel` crate | V | roads are empty | L | road graph |

### Reactions and city life

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Sight, hearing, search, turn-to-look | all | partial | `sf/sf_ai(_bevy)`, `mw_walkers_bevy/src/reaction.rs` | V | alerted NPCs then do nothing (D) | M | 07 |
| Barks, greetings, NPC-to-NPC chatter | RDR2, KCD2 | partial | `mw_walkers_bevy/src/greeting.rs` | V | voice answer dev builds only (D); no chatter (AI30, AI42) | M | dialogue rules |
| Personal space: bumping, tailing, temperament | RDR2, GTA VI | specced | AI49, AI50 | D | crowds only step aside | S | AI20 |
| Witnesses, guards, wanted response | GTA, Cyberpunk, KCD2 | specced | AI22, AI29; `sf_crime` holds the stealth seam only | V | crime has no street response | L | crime lane |
| Group reactions: panic, gather, brawl, street events | AC Unity, Hitman, GTA | missing | no flee or crowd behaviour; "flee" is only a drive name | V | no crowd as a thing | L | tiers, 07 |
| Blending into crowds for stealth | Hitman, AC | missing | | V | | M | group queries, 08 |

### Dense spaces

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Town draw cost: batching, HLOD, occlusion, many lamps | Anvil, UE5 | partial | see 03 and 01 | D | occlusion and lamp shadows open | L | 01, 03 |
| Interiors behind loading doors | Bethesda | built | `sf/sf_world_bevy` | V | prefetch uncapped (03) | S | |
| Seamless walk-in interiors | GTA VI, KCD2, Crimson Desert | specced | `specs/portals.md` | V | see 03 | XL | portals |
| Rooms behind windows, lit by hour | Spider-Man, Cyberpunk | missing | WISHLIST §14 | V | flat windows | M | material slot |
| Street dressing: decals, props, signs, litter | Cyberpunk, RDR2 | partial | authored props; no decal use in any crate | V | no decals, no dressing scatter | M | 01, 14 |
| Generated towns: streets, lots, buildings | Magna Urbis, UE PCG | partial | sibling repo generator (D); reader `mw_worldgen/src/town.rs` | V/D | draped street ribbons; no interiors | XL | kits, 03 |
| City sound: crowd murmur, trade, occlusion | all | missing | no walla or density-driven ambience | V | silent streets | M | 12, tiers |

## Christmas list

1. A town that lives without you: open shops at dawn, pour into the tavern at dusk, lock up at night, empty in an ash
   storm; follow anyone all day and every step makes sense.
2. Thousands visible down a canton walkway at 120 fps: full actors near, GPU-animated instances far, no frozen figures.
3. Every window a room and every second door open, with generated interiors that match the building outside.
4. Crowds that behave as one: part for a drawn blade, gather round a fight, panic at fire, hide a thief.
5. Streets with traffic: caravans, carts, silt striders and boats on lanes, which can be stopped, boarded or robbed.
6. A census for every resident of a 10x world: home, job, kin, opinions; gossip crosses towns and a death leaves a gap
   someone fills.
7. Towns that change: markets grow with trade, burned houses get rebuilt, a siege empties a district.
8. Mods ship a culture (kits, jobs, schedules, outfits, barks) and a generated town comes out populated.

## What's left (priority for this project)

1. **Measure the cost first:** AIM, NVM and a fresh crowd run in Balmora and Vivec. The 2026-11-12 run put ~1.1 of the
   1.45 ms NPC cost on ~26 near animated characters, so skin skip, pose sharing and GPU time come before proxy tiers.
2. **A day in town:** doors (AI12), slot use (AI14), schedules (AI11), free time and shelter (AI27), the Morrowind
   schedule pack (MA8). The AI lane already orders living world before tactics (`roadmaps/ai.md` decision 4,
   research-based).
3. **Streets that answer:** barks (AI30), personal space (AI50), witnesses and guards (AI22, AI29).
4. **Roads in use:** load the route graph (NV12f), then travellers and operators (AI45, AI46).
5. **Crowd rendering as density demands:** CROWD-2/3, then bone-texture far crowds (CROWD-4); net-safe by design (tiers
   are client presentation, AI stays host-side).
6. **People the generated towns:** residents from site population and culture, as adapter data mods can replace; the
   owner's parked ambient-extras and vehicle decisions gate Cyberpunk-like density and traffic.
7. **Window rooms, decals and city ambience:** cheap density the player notices.
8. **Later:** group behaviour and stealth blending, seamless and generated interiors, traffic.
