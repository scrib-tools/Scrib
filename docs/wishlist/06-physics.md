# 06 Physics: bodies, ragdolls, destruction, vehicles, ships, mounts, buoyancy, swimming

Written 2026-11-27. Animation of physical reactions is in 05, water rendering in 02, climbing and gliding in 08, fire
and systemic rules in 09. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen in code this pass
(presence and wiring read or grepped, not run), `D` = docs only. **Every web source below was read as a search summary
only, so all external claims are U** (not read in full).

## Top of the art

- **Zelda TotK:** a physics-driven world where nearly every movable thing is simulated so player-built contraptions
  work, with the team's own layer over Havok ([GDC 2024](https://www.gdcvault.com/play/1034667/Tunes-of-the-Kingdom-Evolving),
  [report](https://digitaltrends.com/computing/how-nintendo-designed-tears-of-the-kingdom-physics), U).
- **The Finals:** systemic building destruction simulated only on the server, so every player sees the same rubble
  ([GDC 2024 listing](https://gdcvault.com/play/1034280/Eng),
  [PC Gamer](https://pcgamer.com/i-almost-dont-believe-the-destructibility-in-this-fps-is-real), U).
- **UE5 Chaos Destruction:** pre-fractured Geometry Collections with a cache system that replays large destruction
  ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/destruction-overview), U).
- **Guerrilla (Horizon Forbidden West):** moved to Jolt, an open-source multicore physics engine, for performance and
  memory ([talk](https://guerrilla-games.com/read/architecting-jolt-physics-for-horizon-forbidden-west), U).
- **Crimson Desert:** force-dependent destruction, GPU cloth, FFT ocean plus shallow-water simulation
  ([80.lv](https://80.lv/articles/pearl-abyss-demonstrated-crimson-desert-s-blackspace-engine-tech-advancements),
  [Wccftech](https://wccftech.com/crimson-desert-blackspace-engine-showcase-demonstrates-big-tech-advancements/), U);
  30+ mounts including bears, raptors, dragons and mechs, rowboats, horses that swim
  ([Beebom](https://beebom.com/crimson-desert-mounts), [GamingBolt](https://gamingbolt.com/crimson-desert-guide-everything-you-need-to-know-about-mounts), U).
- **GTA VI (release coverage, secondhand):** panel deformation that changes handling, parts and wheels coming off,
  handling between GTA IV weight and GTA V response ([VGTimes on Digital Foundry](https://vgtimes.com/gaming-news/175004-ray-tracing-realistic-physics-and-30-fps-digital-foundry-takes-a-technical-deep-dive-into-gta-6.html), U).
  The Digital Foundry original was not read.
- **RDR2:** Euphoria reactions for people and animals ([Wccftech](https://wccftech.com/rockstar-euphoria-evolved-rdr2/), U);
  horses steer round marked terrain by their lateral velocity and stop at cliffs
  ([PC Gamer](https://www.pcgamer.com/the-mind-boggling-work-that-went-into-red-dead-2s-incredibly-lifelike-horses), U).
- **Sea of Thieves:** an FFT ocean, plus a GPU shallow-water sim for effects such as water on deck
  ([SIGGRAPH 2018](https://history.siggraph.org/wp-content/uploads/2022/09/2018-Talks-Ang_The-Technical-Art-of-Sea-of-Thieves.pdf), U).
- **Boats and water coupling:** hull buoyancy and resistive forces for Just Cause 3
  ([Kerner](https://gamedeveloper.com/programming/water-interaction-model-for-boats-in-video-games-part-2), U);
  wave particles for boats that push the surface ([SIGGRAPH 2007](https://history.siggraph.org/?p=48412), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. IN IDs are `docs/roadmaps/interaction.md`, TV
`travel.md`, PH visual checks. Size: S days, M 1-2 weeks, L 1-2 months, XL more.

### World, bodies, characters

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Rigid-body world behind own API, fixed tick, layers, CCD, floating-origin rebase | Jolt (Decima), Chaos | built | `sf/sf_physics/src/world.rs`, Rapier 0.36 | V | one world per worldspace; co-op regions are N5 | M | net |
| Multicore solver | Jolt, Chaos | partial | `sf_physics` feature `parallel` | V | no crate enables it; single-threaded step; re-measure under load | S | |
| Cooked static collision, streamed under a budget | all | built | `mw/mw_bake/src/collision.rs`, `sf/sf_physics_bevy/src/stream.rs` | V | PH-12 floor hole, PH-13 drop on load open | M | |
| Loose items: sleep until touched, carry, drag, throw | Bethesda, TotK | built | `sf_physics/src/carry.rs`, `mw/mw_physics` | V | PH-11 partial; third-person held prop (IN35) | M | 05 |
| Player collides with moving bodies | all | partial | capsules for `Mover` only (`sf_physics_bevy/src/character.rs`) | V | player has no capsule: thrown items pass through (slice 11 waits for owner) | S | owner |
| Moving platforms: ride, push, crush, lifts | UE MovementBase, Jolt | partial | `sf/sf_controller/src/mover.rs`, doors in `mw_interaction_bevy/src/door_body.rs` | V | pitch/roll, deck frame, deck drawing (IN11c2d-c3b, IN21); no game platform yet | M | |
| Active ragdoll, hit pushes, knockdowns, deaths | Euphoria | built | `mw/mw_delirium(_bevy)`, `sf/sf_ragdoll` | V | humans only (GPL-3 optional); framework fallback is limp/powered; corpse drag and saves | M | 05 |
| Joints and constraints for gameplay (ropes, chains, gluing, motors) | TotK, RDR2 lasso | partial | `sf_physics/src/joint.rs` (ball, hinge, fixed, free) | V | used by ragdolls; no rope, spring or player-made assemblies | L | 09 |
| Surface materials on contacts (sound, damage, noise) | all | partial | `SurfaceId`, `sf_interaction_bevy/src/impact.rs`, `sf_audio_bevy/src/physics.rs` | V | breaks and AI noise only: `PhysicsAudioPlugin` is added by no app crate, so impacts are silent | S | 12 |
| Transient ground deformation (snow, ash, prints) | RDR2, Death Stranding | built | `sf/sf_surface_bevy/src/{deform,trail}.rs`, `mw_exterior_bevy/src/trails.rs` | V | visual only, no wheel or hoof depth in movement | M | 02 |
| Wind acting on bodies, cloth and debris | Crimson Desert, TotK | missing | no `sf_wind` use in physics, ragdoll or anim crates | V | | M | 02, 05 |

### Destruction

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Staged breakable props with health, spill, saved state | Bethesda `DEST`, Chaos | partial | `sf_interaction_bevy/src/destroy.rs`, `mw_interaction_bevy/src/breakable.rs`, `mw_rpg_bevy` | V | thrown impacts break; weapon hits not wired (C14); owner IN-1 | M | 08 |
| Debris with caps, fade, distance LOD | all | partial | `sf_interaction_bevy/src/debris.rs` | V | framework only; the game fills no debris sets, so nothing shatters visibly | S | debris art |
| Bashing doors and locks | KCD2 | partial | `sf_interaction_bevy/src/bash.rs` | V | no game crate reads `Bashed`; framework only | M | crime |
| Pre-fractured chunks, cluster thresholds | Chaos, Cyberpunk | specced | IN12, later | D | | L | cook step |
| Building and structural destruction | The Finals, Red Faction | specced | IN13 parked (owner); authored damage states first | D | needs structural graph, nav and interior handling | XL | 03, nav |
| Grass trampling, cutting, burning | Crimson Desert, TotK | partial | trample: `sf_groundcover_bevy/src/blade_press.rs` | V | trample only; no cutting found; ground burn grid planned (IN40) | M | 03, 09 |
| Voxel or runtime fracture | Teardown | missing | rejected in the spec | D | not wanted | | |

### Vehicles, ships, mounts

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Seats on moving owners, enter/exit by side, jump off | GTA, RDR2 | specced | IN7, IN23, IN24 (`interaction-vehicles.md`); static sit exists | V (no `SeatLink`) | | L | 05 |
| Route rides: walk the deck, skip, leave anywhere | RDR2 trains, Witcher | specced | TV stages 3-4, `travel.md` | V (no `sf_travel`) | instant travel first (Stage 1) | L | IN11, IN22 |
| Horse-style mounts: gaits, inertia, whistle, stamina, buck-off | RDR2, Elden Ring | specced | IN25, IN26, IN10, TV17-18; research TV-R2 parked | D | nothing rideable | XL | IN7, 05 |
| Flying mounts, gliders | Crimson Desert, TotK | missing | `MoverMode::Fly` is for creatures | V | no spec | L | mounts, 08 |
| Wheeled vehicles: suspension, tyres, carts | GTA, Cyberpunk | missing | Rapier ships `ray_cast_vehicle_controller`; unused | V | no spec; kind 3 "later" | L | owner |
| Vehicle damage and deformation | GTA VI | missing | | V | | XL | vehicles |
| Player-sailed ships and boats | Sea of Thieves, AC | missing | vessels spec frozen (owner 2026-11-25) | D | | XL | buoyancy, decks |
| Deck-local NPC navigation | AC, Sea of Thieves | specced | IN22 | D | | M | IN11c3a |

### Water

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| CPU water query shared by gameplay and render, currents | Crest, UE | built | `sf/sf_water/src/query.rs` | V | interior pools not in the query | S | |
| Surface swimming and wading in currents | all | partial | `mw/mw_environment_bevy/src/swim.rs`, `MoverMode::Swim` | V | owner: no swim animation (WA-16); interiors | M | 05 |
| Diving, breath, drowning, underwater movement | TotK, AC, KCD2 | specced | ROADMAP 3.6 | V/D | swimmer stays at float depth | M | 3.7 |
| Underwater view | all | partial | `water_underwater.wesl`, `sf_water_bevy/src/medium.rs` | V | surface from below, waterline polish, caustics, shafts (U2, U4-U6) | M | 02 |
| Buoyancy: floating items, corpses, boats | Sea of Thieves, RDR2 | specced | `water.md` "Buoyancy" (pontoons, W6; ROADMAP 3.7) | V (no force or pontoon code) | everything sinks or ignores water | M | |
| Bodies disturb water: wakes, rings, splashes | Crimson Desert, RDR2 | specced | FL wading rings, dynamic ripples (W5) | D/V (only rain ripples found) | | M | 02 |
| Water on decks, flooding, pushable shallow water | Sea of Thieves, Crimson Desert | missing | | D | | XL | ships |

### Traversal consequences and co-op

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Fall damage | all | specced | action.md Air row; `sf_action` computes landing speed, no damage found | V | falls are free | S | 08 |
| Levitation, slow fall, water walking, water breathing effects | Morrowind | missing | effect records only (`mw_effects/src/mgef.rs`) | V | no movement effect | M | 08, 09 |
| Replicated physics (host simulates, clients interpolate) | The Finals | specced | `net.md` replication table, N5 | D | no `sf_net` | L | 15 |

## Christmas list

1. Everything small is physical: knock a table, the cups fall, the candle sets the rug alight, rain puts it out.
2. Crates, pots, fences, stalls and walls that break where struck, with material debris, sound and consequences.
3. A siege that brings down a gatehouse, saved forever, the same for both players, with the navmesh following.
4. A silt strider you walk on while it strides; a deck you fight on while it rolls; jump overboard and swim.
5. Boats you row and sail in swell, with wakes, spray, water over the gunwale and cargo that shifts.
6. Mounts with weight and nerves: guars that balk at ledges, swim rivers and throw a bad rider.
7. Flight, gliding and levitation sharing wind: updraughts over lava, ash storms that push you off course.
8. A mod defines a vehicle, boat or mount in data: seats, decks, pontoons, gaits, no code.
9. Ropes, planks and hinges the player can combine, inside a hard body budget.

## What's left (priority for this project)

1. **Trust the floor:** PH-12 and PH-13 first, then the player capsule decision.
2. **Make built things felt:** debris sets in the game, impact sounds, weapon hits on props, fall damage (all small).
3. **Water you can be in:** swim clip, interior water in the query, buoyancy with pontoons (W6), then wakes and diving.
4. **Moving bodies:** finish IN11c2d-c3b and IN21, seats (IN7, IN23, IN24), then strider and boat rides (TV).
5. **Mounts:** unpark TV-R2, then profile, N-leg placement and the rider path. Biggest player-visible gap here.
6. **Budgets before scale:** one measured physics stress scene; try `parallel`; if Rapier misses the 8.3 ms frame
   with debris, ragdolls and floaters together, compare Jolt behind the same `sf_physics` API.
7. **Net-ready:** keep host-only simulation and event-plus-seed debris (no peer determinism needed).
8. **Later, owner's call:** wheeled vehicles (try Rapier's controller first), sailing, chunk fracture, structures,
   player-built assemblies.
