# 05 Animation: locomotion, motion matching, IK, faces, cloth, hair, creatures

Written 2026-11-27. Far crowds are in 04, physics in 06, NPC behaviour in 07, combat and traversal rules in 08,
appearance in 10, cinematics and voice in 11. Status: `built` / `partial` / `specced` / `missing`. Evidence: `V` = seen
in code this pass (presence and wiring read or grepped, not run), `D` = docs only. **Every web source below was read as
a search summary only, so all external claims are U** (not read in full).

## Top of the art

- **Motion matching:** pose search over a large clip library replaces state machines; UE ships it with Choosers and a
  500+ animation sample ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/motion-matching-in-unreal-engine),
  [GASP 5.7](https://www.unrealengine.com/en-US/tech-blog/explore-the-updates-to-the-game-animation-sample-project-in-ue-5-7), U);
  The Last of Us Part II shipped it ([GDC 2021](https://gdcvault.com/play/1027118/Motion-Matching-in-The-Last), U).
- **The Witcher 4 tech demo (UE 5.6, not the game):** motion matching across rider and horse so any mount angle stays
  in sync, ML-deformed horse muscles, a new Unreal Animation Framework
  ([session](https://forums.unrealengine.com/t/talks-and-demos-unreal-animation-framework-in-the-witcher-4-unreal-engine-5-tech-demo-unreal-fest-orlando-2025/2674003),
  [report](https://gamesbeat.com/the-witcher-4-tech-demo-shows-off-new-features-in-unreal-engine-5-6/), U).
- **GTA VI (pre-release):** a reported 600,000 animations against 55,000 in GTA V and 300,000 in RDR2
  ([Creative Bloq](https://www.creativebloq.com/news/rockstar-art-directed-600-000-animations-so-that-gta-6s-passers-by-feel-like-real-people), U);
  simulated hair and soft-body motion seen in trailers, no Rockstar technical breakdown
  ([GamesRadar](https://gamesradar.com/games/grand-theft-auto/from-jiggle-physics-to-individually-modeled-blades-of-grass-this-game-dev-proves-how-gta-6-is-taking-red-dead-redemption-2s-visuals-to-the-next-level), U).
- **RDR2:** dedicated GDC talks on player locomotion and on horses that steer round marked obstacles and stop at cliffs
  ([locomotion](https://gdconf.com/news/learn-secrets-red-dead-redemption-2s-player-locomotion-gdc),
  [horses](https://www.pcgamer.com/the-mind-boggling-work-that-went-into-red-dead-2s-incredibly-lifelike-horses), U).
- **Cyberpunk 2077:** audio plus tagged transcript drives procedural lip sync in 10 voiced languages (JALI)
  ([Engadget](https://www.engadget.com/cyberpunk-2077-dialogue-language-lip-sync-artificial-intelligence-dubbing-154523977.html), U).
  Parallel per-bucket updates and a 40 MB animation streaming budget for 3-4k animations
  ([Tremblay GDC 2024](https://media.gdcvault.com/gdc2024/Slides/GDC+slide+presentations/Tremblay_Charles_Anatomy_of_a.pdf), via our wiki, D/U).
- **Horizon Forbidden West:** 168 hero heads and a pipeline for about 24 hours of narrative facial animation
  ([Guerrilla](https://www.guerrilla-games.com/read/creating-the-many-faces-of-horizon-forbidden-west),
  [SIGGRAPH 2023](https://history.siggraph.org/learning/facial-animation-at-scale-producing-facial-animation-for-24-hours-of-narrative-content-in-horizon-forbidden-west-by-bannink), U).
- **Faces from audio:** MetaHuman Animator solves facial animation from voice, offline or in real time
  ([docs](https://dev.epicgames.com/documentation/en-us/metahuman/audio-driven-animation), U).
- **Hair:** Indiana Jones and the Great Circle shipped strands for all character grooms and facial hair
  ([SIGGRAPH 2025](https://www.advances.realtimerendering.com/s2025/content/Strand%20Hair%20in%20IJGC%20-%20Final%20Slides%20(Post-Conference).pdf), U).
- **Cloth:** Crimson Desert's engine is shown with GPU cloth and hair reacting to wind and movement
  ([Wccftech](https://wccftech.com/crimson-desert-blackspace-engine-showcase-demonstrates-big-tech-advancements/), U);
  neural cloth shipped in Madden NFL 21 ([EA SEED](https://www.ea.com/seed/news/swish-neural-network-cloth-sim-in-madden-nfl-21), U),
  and UE trains deformers from offline simulation ([docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/machine-learning-cloth-simulation-overview), U).
- **KCD2:** motion-captured weapon techniques
  ([Deep Silver](https://www.deepsilver.com/games/kingdom-come-deliverance-ii/news/weapons-and-combat-mechanics-in-kingdom-come-deliverance-2), U).

## Feature table

`sf/` = `superfargoth/crates/`, `mw/` = `bevyrrowind/crates/`. AN/B/C IDs are `docs/roadmaps/anim.md`. Size: S days,
M 1-2 weeks, L 1-2 months, XL more.

### Runtime and pipeline

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Data-driven pose graph: states, blend spaces, layers, additive, slots, inertialization, mirror | UE AnimBP | built | `sf/sf_anim_graph/src` | V | graphs are authored in Rust/RON, no visual editor | L | 14 |
| Parallel evaluation, LOD tiers, animation budget | UE, REDengine | built | `sf/sf_anim_bevy/src/{lib,lod}.rs` | V | no occlusion skip, pose sharing or GPU far crowd (04) | M | 04 |
| Quantized compressed clips, cook-time loop cut, mirror, distance curves | ACL, UE | built | `sf/sf_anim/src/{clip,cook,loop_cut,mirror,distance}.rs` | V | | | |
| Animation streaming under a budget | REDengine | missing | no clip streaming found in `sf_anim_bevy` | V | fine at today's clip count only | M | content growth |
| Retargeting onto any rig, retarget-pose edits | UE IK Retargeter | built | `sf/sf_anim/src/retarget.rs`, `sf_character/src/align.rs` | V | no arm-vs-body collision (AN2) | M | |
| Generated-clip factory and review tool | none at this scale (own approach) | partial | sibling `scrib-motiongen`; `mw/mw_viewers_bevy/src/clip_preview` | V/D | review is the bottleneck; in-context playback (AN11), fitted gates (AG3) | M | owner picks |

### Locomotion

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Walk/jog/sprint blend, speed match, stride warp, sync groups | UE Lyra | partial | `mw/mw_graphs/src/build.rs` | V | owner: generated cycles still bad; weak arm swing, jog skate, no usable new sprint (D) | M | AN6 |
| Starts, stops, pivots by distance matching | UE, GTA | partial | `sf/sf_anim_graph/src/distance.rs`, `sf/sf_controller/src/stop.rs` | V/D | machinery built, no state or clip uses it (B4) | M | AN6 clips |
| Turn in place, orientation warp, acceleration lean | UE, RDR2 | partial | `OrientationWarp` op exists, unused by game graphs | V | capsule spins under the legs (A5, AN7) | M | AN6 |
| Motion matching | TLOU2, UE | missing | parked (no shippable dataset) | D | | XL | large consistent clip set |
| Locomotion styles per person (age, injury, drunk, load, mood) | RDR2, GTA | partial | `sf/sf_anim_graph/src/style*`, `set_style` | V | core and switch built, only tests call it; no style clips or posture/limp ops (AN15-22) | L | AN6 |
| Foot placement and slope posture (humanoid) | UE Foot Placement | partial | `FootPlacement`, `Lean` ops; `sf_controller_bevy::FootProbes` | V | strafe lock slide (AN1e), steep slopes; walk unsigned by owner | M | |
| Creature and quadruped foot IK, gait adaptation | RDR2, Horizon | missing | `FootPlacement` is humanoid-template only | V | parked by owner (IN26); creatures float or sink on slopes | L | |
| Swim, jump, mantle and vault with hands on the lip | AC, Crimson Desert | partial | swim states; `Owner::Warp` in `sf_action`; `mw/mw_player_bevy/src/grip.rs` | V | no ladders or free climbing (08) | M | 08 |

### Actions and interaction

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Warping clips to targets (melee step-in, assassinations) | UE Motion Warping | partial | `Owner::Warp` (ledges, seats) | V | not on attacks yet (AN34, C4) | M | |
| Combat clip set with timed windows | Elden Ring, KCD2 | partial | sword sheet `mw/mw_combat/data/movesets` | V/D | owner rejected the pack chains; Morrowind clips by text keys specced, not built (AN33-37) | L | 08 |
| Directional, tiered hit reactions | all | partial | `HitReact` springs, walker hits | V | no reaction clips by side and tier (AN35) | M | AN33 |
| Sit, eat, doors, carry, beds, handled props | RDR2, KCD2 | partial | `seat.*` slots, player seat binding | V/D | NPCs do not play them; props, doors, carry not baked or wired (AN27-30); owner checks open | L | 07, AI slots |
| Two-character synced animation (grabs, mounting, hand-off) | Witcher 4, RDR2 | missing | | V | nothing pairs two skeletons | L | warp, 06 |
| Gestures, social and fear reactions | RDR2, Cyberpunk | specced | AN31, DQ-30 | D | NPCs talk with still bodies | M | 07, 11 |

### Physical and secondary motion

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Active ragdoll, knockdown, get-up pick | Euphoria (RDR2, GTA) | built | `mw/mw_delirium(_bevy)` (GPL-3.0-only, humans) | V | beasts use limp/powered Rapier; framework has no own active ragdoll (06) | S | 06 |
| Standing physical stagger and stumble (partial drive) | GTA, UE Physics Control | specced | AN39-42; no `PhysicsTint` code | V | cost measured about 0.8 ms flat for 2-5 bodies on worker threads (D) | M | AN40 |
| Tails, ears, loose chains | UE AnimDynamics | built | `SpringBones` op on the rig profile's tails | V | no hair or accessory chains declared | S | rig data |
| Cloth: robes, skirts | RDR2, Crimson Desert | partial | XPBD lattice `sf/sf_anim/src/cloth.rs`, `--cloth robes` | V | off by default (owner chose authored skin); no wind input, self-collision or capes; cooked at load | M | 06, bake |
| Strand or card hair with motion | Indiana Jones, GTA VI | missing | hair is a rigid head part | V | | XL | 01, hair assets |
| ML or corrective deformers, muscle, helper bones | UE ML Deformer | missing | | V | joints collapse on Morrowind bodies | L | 10 |

### Face and eyes

| Feature | Best in class | Status | Where | Ev | Gap | Size | Depends on |
|---|---|---|---|---|---|---|---|
| Blink and mouth morphs | all | partial | `mw/mw_actors_bevy/src/faces.rs`, `sf_character_bevy/src/morph.rs` | V | **voice never moves mouths:** `mw_audio_bevy` computes `LipSync` loudness but nothing writes `Talking`; only the dev Y key does | S | |
| Visemes from audio or text | Cyberpunk (JALI), MetaHuman | missing | | V | one loudness-driven shape range | L | face rig |
| Expressions and emotion | Horizon, Cyberpunk | missing | | V | needs a face rig vanilla heads lack | XL | 10 |
| Head tracking at the player | all | built | `LookAt` op, `mw/mw_walkers_bevy/src/head_track.rs` | V | wiki still says no target is set (stale) | S | |
| Eye gaze, saccades | all AAA | missing | no eye bones | V | dead stare | M | head assets |

## Christmas list

1. Everyone moves like themselves: age, wound, drink, mood and load read from across the street.
2. Planted feet on any slope for people and creatures; hands that brace on walls, doors and each other.
3. Physical hits: stagger, grab a table, stumble, get up the way you fell.
4. Synced pairs: mount from any side, carry a wounded friend, finishers that fit both bodies.
5. Every voiced line in any language lip-synced and emoted from audio alone, mods included.
6. Cloth, hair and banners that answer wind, rain and water.
7. Creatures with weight: silt strider legs finding footholds, guars shifting under a rider.
8. A mod drops in a rig and a prompt; the bake returns a graded, style-matched move set.

## What's left (priority for this project)

1. **A walk worth looking at:** finish AN1e, owner picks batch 2 (AN6), then turns, starts and stops (A5, B4). Style
   variety waits on this base.
2. **Cheap wins:** feed `LipSync` into `Talking` so voiced NPCs move their mouths (S); fix the stale wiki line.
3. **Combat clips from Morrowind keys** (AN33, AN34, AN35) and step-in warping: the core of the combat feel goal.
4. **People using the world:** NPC playback of seat, door and carry clips (AN27-30 with the AI slot work in 07).
5. **Style classes** (AN15-22), data-only batches; keep the style id saved and tick-based so co-op replicates it.
6. **Physics tint** (AN40) under its cap, with the clip fallback for Classic and over-budget cases.
7. **Faces:** a viseme seam fed by audio (adapter data, mods included) before any new face rig.
8. **Cost watch:** animation streaming and pose sharing when clip count and crowds grow; measure before building.
9. **Later:** creature foot IK, paired animation, hair and cloth wind, deformers; motion matching only if a large
   consistent clip set exists.
