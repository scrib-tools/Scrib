# First person on shared movement: what ships, what clips, what to build (research, 2026-12-16)

Status: research only, web and source read 2026-12-16. Every claim carries the link of the page or file opened in this
run; "not found" means searched and not confirmed. Our own notes (`animation/02-faith-runner-animation.md` s5-7, `s11`,
`first-person-arms-2026-11-05.md`, `docs/wiki/industry/first-person.md`, `specs/first-person.md`) were read first and are
not repeated. Clean room: nothing here comes from faith-runner's code; only our notes' ideas are referenced.

## Short answer

1. The sources agree on one recipe for "full body, one skeleton": the camera is NOT the head bone. Position follows the
   body loosely, rotation follows the player's view, and a constraint or counter-rotation keeps the eye pointed at a
   far point. DICE tried a head-parented mocap camera first and called it bad
   ([DICE slides](https://www.slideshare.net/DICEStudio/creating-first-person-movement-for-mirrors-edge-3151885)).
2. Star Citizen is the only shipped game found that states one simulation and one animation set for both views; its
   stabilisation removed about 80 percent of the bounce, and it still failed in confined spaces
   ([Kotaku](https://kotaku.com/star-citizens-first-person-view-is-based-on-birds-1787021141)).
3. GTA V went the other way for animation: Rockstar rebuilt animations and timings for first person
   ([Gaming Trend](https://gamingtrend.com/reviews/california-dreaming-grand-theft-auto-v-ps4-review/), per search summary).
4. Head clipping has three working fixes: hide head by splitting mesh or scaling the node, move the eye forward, and
   shrink the near plane when looking down. All three are presentation only.
5. Mirror's Edge feel came from hand-keyed "perceived movement" per move, not from a stabiliser. We have no such clips, so
   we get a cheaper 70 percent: eye rig, FOV, lean, landing dip, sound sync, all presentation.
6. Acceleration, stopping and turn-rate feel are simulation. No published numbers were found for Mirror's Edge or Dying
   Light; we must tune our own once, for both views.
7. Motion-sickness evidence for desktop games is thin and anecdotal; VR studies support FOV restriction and a fixed
   reference. Ship comfort options.
8. Best code to read: Improved Camera SE NG (MPL-2.0), `bevy_vrm` first_person.rs, Epic's First Person Rendering doc.
   No Bevy project with a full body plus head-bone camera was found.

## 1. Shipped games with both views on one character

| Game | What the sources say | Source |
|---|---|---|
| Star Citizen | Same skeleton, animation and mesh in both views; "a fire animation in third is the same as first". Camera on head was "a bobble head"; fix = eye stabilisation (counter-rotation), ~80% of bounce gone, weak in confined spaces and strafing near walls. Tracy: unification is "more of a workflow thing". | [Kotaku](https://kotaku.com/star-citizens-first-person-view-is-based-on-birds-1787021141), [Gamers Nexus](https://gamersnexus.net/gg/2627-sean-tracy-interview-p2-cpu-threads-character-tech-ai) |
| GTA V | First person added late; Rockstar said animations and timings had to be remade for the camera; reviewers: cover is the worst transition, passengers still just sit. | [Gaming Trend](https://gamingtrend.com/reviews/california-dreaming-grand-theft-auto-v-ps4-review/) (search summary, page not opened) |
| RDR2 | Whole game playable in first person except cutscenes; reviewers praise aiming. Whether body or simulation is shared: not found. | [GameSpot](https://www.gamespot.com/articles/red-dead-redemption-2-has-a-first-person-mode/1100-6461906/) (search summary) |
| Cyberpunk 2077 | 100% first person bar a few scenes; "body presence" (arm, then body when sitting); GoPro-on-chest prototyping. Hidden third-person body, shared simulation: not found. | [VGC](https://videogameschronicle.com/news/cyberpunk-will-be-100-first-person-apart-from-some-cut-scenes), [PC Gamer](https://www.pcgamer.com/story-comes-first-in-the-making-of-cyberpunk-2077/) (search summaries) |
| Dying Light | First-person only. Techland: response time "had to tweak back and forth", players pressed parkour too early; camera was first locked to centre during movement animations and releasing it made a "really tangible" difference. | [MCV](https://www.mcvuk.com/development-news/the-vaulting-dead-implementing-first-person-parkour-in-dying-light/), [Game Developer](https://www.gamedeveloper.com/design/game-design-deep-dive-i-dying-light-i-s-natural-movement-system) |
| Kingdom Come | Full first person with head bob; criticism is melee: disjointed clash animations feel "disorientating". | [PC Gamer](https://www.pcgamer.com/games/rpg/i-didnt-realize-how-important-headbob-was-until-i-played-an-rpg-without-it), [Fandom review](https://www.fandom.com/articles/kingdom-come-deliverance-review) (search summaries) |
| Skyrim, Fallout | Separate first-person arms skeleton; Skyrim mods add a visible body (below). Movement parity between views: not found. | [Improved Camera SE NG](https://github.com/ArranzCNL/ImprovedCameraSE-NG) |
| Arma, DayZ, PUBG, Avowed, Indiana Jones | Not found. No claim. | - |

Reading: the "same simulation, different animation" pattern (GTA V) and "same everything" (Star Citizen) both exist.
Nothing found says either view uses a different speed or turn rate; that is "not found", not "no".
The documented first-person-specific costs are timing (Dying Light input forgiveness), melee readability (KCD) and cover
(GTA V). Our wiki already notes OpenMW swaps skeleton for first person
([our note](../research/first-person-arms-2026-11-05.md) s2).

## 2. Camera clipping into head and body

Concrete fixes, with who uses them.

- **Hide head by node scale.** Improved Camera SE NG treats a head node with `local.scale < 0.002` as hidden and arms
  are hidden with scale `0.001`
  ([ImprovedCameraSE.cpp:440-447, 471-474](https://github.com/ArranzCNL/ImprovedCameraSE-NG/blob/main/ImprovedCamera/source/skyrimse/ImprovedCameraSE.cpp);
  commit 2e441c1, last push 2025-08-31, licence **MPL-2.0**). Its profile has `bEnableHead` per situation (on in most,
  off for werewolf), which "may make hair visible"
  ([Default.ini](https://github.com/ArranzCNL/ImprovedCameraSE-NG/blob/main/assets/ImprovedCameraSE/Profiles/Default.ini)).
- **Hide head by splitting the mesh.** `bevy_vrm` removes every triangle that uses a vertex weighted to the head bone
  into a first-person-only copy and keeps the full mesh on a third-person layer (render layers 7 and 8)
  ([first_person.rs](https://docs.rs/crate/bevy_vrm/0.3.0/source/src/first_person.rs); licence not visible, check before
  reuse). This is the technique our spec already uses (roles to layers); it removes hair and neck skin too if they are
  weighted to the head chain.
- **Engine-level.** Unreal's First Person Rendering: "World Space Representation" meshes are invisible to the owner but
  cast shadows and reflect; "First Person" meshes have their own FOV and scale toward the camera; legs can use a 0-1
  material gradient so feet stay in world space; hair grooms unsupported
  ([Epic docs](https://dev.epicgames.com/documentation/en-us/unreal-engine/first-person-rendering)).
- **Eye ahead of the head.** Improved Camera SE: camera offset 8 units forward of the head node in first person, and 19 on
  a horse (Default.ini `[CAMERA]`). Forums repeat the forward offset and its cost (see through thin walls)
  ([Roblox DevForum](https://devforum.roblox.com/t/how-could-i-go-showing-the-player-body-in-first-person-with-offset-without-clipping-through-walls/4021098),
  anecdotal).
- **Near plane by pitch.** Same mod: near distance 15 by default, 4 once pitch is at or below -69 degrees; 2 to 4 for
  furniture, kill moves and scripted scenes
  ([Default.ini `[NEARDISTANCE]`](https://github.com/ArranzCNL/ImprovedCameraSE-NG/blob/main/assets/ImprovedCameraSE/Profiles/Default.ini),
  logic at ImprovedCameraSE.cpp:1079-1100). Side effect it had to patch: water turning opaque (CHANGELOG).
- **Look limits per situation.** Same file `[RESTRICT ANGLES]`: look-down 70 seated, 60 mounted, scripted pitch 65.
- **Swan neck, bending spine.** Our own notes already describe the eye moving forward and down when looking down. Outside
  sources for "swan neck" by that name: not found. DICE's solution was animators keying it per move, not a rule.
- **Separate arm projection.** Skyrim mod FOV: world 80, hands 65 (Default.ini `[FOV]`); UE per-primitive FOV and scale.
- **What still clips:** hair, helmets and shoulder tops at steep look-down; long weapons in walls; the neck stump when
  the head is cut (Improved Camera's own caveat on hair).

Skyrim mods read: Improved Camera SE NG is the useful one. Immersive First Person View fork
([Dakraid](https://github.com/Dakraid/ImmersiveFirstPersonView)): no licence shown, README only says it fixes head bob
applied to the horizontal axis and normalises camera orientation against skeleton translation; no source read.
True Directional Movement ([ersh1](https://github.com/ersh1/TrueDirectionalMovement)): GPL-3.0-or-later plus modding
exception; first-person handling not read. "Enhanced Camera" (Fallout/Oblivion) source: not found.

## 3. What makes Mirror's Edge and Dying Light movement satisfying

Sourced facts only.

- **Mirror's Edge** ([DICE GDC slides](https://www.slideshare.net/DICEStudio/creating-first-person-movement-for-mirrors-edge-3151885)):
  mocap with the camera parented to the head failed ("eyes must compensate for head movement"); an aim constraint on a
  point about 15 m ahead was better but dull; final: animators hand-key the perception of movement per move, 5-6
  iterations each, about a year in total. Too much camera motion caused sickness; reducing it was a main task. Camera
  reacts to impacts (wall hit); landings are layered and context-dependent, each jump has a matching landing; momentum is
  rewarded. Arms and legs are visible; run pose raised the hands slightly.
- **DICE comfort:** head bob removed, camera at the eyes not the head, centre dot, peripheral cues
  ([Engadget](https://www.engadget.com/2008/07/17/how-mirrors-edge-fights-simulation-sickness/)).
- **Dying Light:** release the camera from locked animations, shorten animations to stay responsive, tweak FOV, motion
  blur and reticle for sickness ([Game Developer](https://www.gamedeveloper.com/design/game-design-deep-dive-i-dying-light-i-s-natural-movement-system)).
- **Not found:** speed build-up curves, stopping distance, turn momentum, landing dip depths, footstep sync timing, FOV
  changes with speed for either game. Do not invent them; tune ours by feel and record it in the ledger.

Split for us:

| Presentation only (third person untouched) | Needs simulation change (both views) |
|---|---|
| Eye rig, FOV widen with speed, lean/roll into turns, landing dip and kick, footstep sound on foot-plant events, arms layer, bob amount, centre dot, look-down eye offset | Acceleration and stop ramps (no instant start or halt), turn-rate smoothing and body yaw catch-up, jump and land timing, input buffering and forgiveness windows (Dying Light), speed tiers |

Our own notes (faith-runner s5) put "bob, tilt, landing dip" in authored clips; we have none, so these become procedural
camera layers driven by the sim's speed, slip and landing events. That is presentation only and is the key to sharing
with third person.

## 4. A usable camera from clips without camera tracks

Published recipes:

- Aim constraint on the head toward a far point, other body motion layered as separate tunable rotations; call the
  camera update after player input, not in the character tick, to avoid a frame of lag; clamp yaw to +-91 and pitch to
  90 minus a threshold ([Game Developer](https://gamedeveloper.com/programming/true-first-person-camera-in-unreal-engine-4)).
- Eye compensation like the vestibulo-ocular reflex: counter-rotate to cancel head and body motion; about 80% bounce
  removed ([Kotaku](https://kotaku.com/star-citizens-first-person-view-is-based-on-birds-1787021141)); Tracy used the
  chicken-head image, "gimbal" is the Gamers Nexus writer's word.
- Far point about 15 m ([DICE slides](https://www.slideshare.net/DICEStudio/creating-first-person-movement-for-mirrors-edge-3151885)).
- Skyrim mods: position follows the head only when bob is on, rotation follows head by a 0 to 1 amount per movement type
  (idle, walk, run, sprint, sneak, sneak roll), all defaults 0 (Default.ini `[HEADBOB]`).
- Anchoring to pelvis or capsule: not found as a published recipe; it is our inference from "camera should not ride the
  head" and from our wiki. Mark as a design choice, not a sourced one.

Numbers beyond the above (filter cut-offs, spring constants): not found.

## 5. Motion sickness

- Developers: remove or reduce bob, eye-level camera, centre dot, peripheral cues ([Engadget](https://www.engadget.com/2008/07/17/how-mirrors-edge-fights-simulation-sickness/)); FOV, blur, reticle position, free look ([Game Developer](https://www.gamedeveloper.com/design/game-design-deep-dive-i-dying-light-i-s-natural-movement-system)).
- Players report default shake and bob causing nausea even at "reduced" ([EA forum](https://forums.ea.com/discussions/battlefield-6-general-discussion-en/head-bobbing-and-camera-shake-causing-nausea/12766132), anecdotal).
- VR studies: dynamic FOV restriction reduces sickness for controller locomotion but lowers experience and in one study
  increased sickness ([Norouzi et al. via NSF](https://par.nsf.gov/servlets/purl/10105867)); smaller displays give less
  vection ([search summary of a game FOV study](https://arxiv.org/pdf/2107.08432)). Peripheral motion drives most vection.
- Desktop-specific controlled evidence for bob, roll or centre dot: not found. A "low FOV makes you nauseous" PC Gamer
  piece exists but its body could not be read.

Consequence: bob, roll, lean and FOV-with-speed are tunables with an accessibility scale from 0; defaults modest.

## 6. Open-source code

| Project | Licence | Activity | Use |
|---|---|---|---|
| [ImprovedCameraSE-NG](https://github.com/ArranzCNL/ImprovedCameraSE-NG) | MPL-2.0 (file-level copyleft; fine to read, port with notice) | last push 2025-08-31 | body visible in first person, head node hide, near-distance by pitch, per-state offsets, look limits. Files: `ImprovedCameraSE.cpp` near 440, 1079, 1286; `assets/.../Default.ini` |
| [Dakraid/ImmersiveFirstPersonView](https://github.com/Dakraid/ImmersiveFirstPersonView) | none stated | 24 commits | head-bob axis fix, orientation normalisation (not read) |
| [TrueDirectionalMovement](https://github.com/ersh1/TrueDirectionalMovement) | GPL-3.0-or-later + modding exception | 49 commits | third-person movement; first-person not read |
| `bevy_vrm` | not visible | 0.3.0 | head split by layers, `first_person.rs` |
| [foxtrot](https://github.com/janhohenheim/foxtrot) | MIT (also Apache, CC0 files) | active, 2,021 commits | Bevy first-person demo, `gameplay/player/camera.rs` adapted from the Bevy view-model example (not read) |
| [bevy_fps_controller](https://de.github.com/qhdwight/bevy_fps_controller) | Apache-2.0 | not checked | Source-style movement, no body |
| Bevy example `first_person_view_model` | MIT/Apache | in repo | two cameras, view-model layer (already in our notes) |

No Bevy project with a full body plus head-bone or eye-rig camera was found.

## Technique table

| Technique | Who ships it | Presentation or simulation | Needs new clips | Source |
|---|---|---|---|---|
| Eye rig: rotation from view, position damped, far-point look-at | Mirror's Edge test, Star Citizen, UE tutorial | Presentation | No | DICE slides, Kotaku, Game Developer |
| Hand-keyed camera per move | Mirror's Edge | Presentation (authored) | Yes | DICE slides |
| Head hidden by mesh split or layer | bevy_vrm, our spec, UE | Presentation | No | bevy_vrm, Epic |
| Head hidden by node scale | Improved Camera SE | Presentation | No | ImprovedCameraSE.cpp:440 |
| Forward eye offset | Improved Camera SE | Presentation | No | Default.ini |
| Near plane smaller when looking down | Improved Camera SE | Presentation | No | Default.ini, .cpp:1079 |
| Separate arm FOV / scale | UE 5.5, Skyrim mods, Bevy example | Presentation | No | Epic, Default.ini |
| Pitch limits per situation | Improved Camera SE, UE tutorial | Presentation (look limit) | No | Default.ini |
| Landing dip, kick, bob, lean | Mirror's Edge (keyed), Star Citizen | Presentation | No (procedural) | DICE slides |
| Acceleration and stop ramps, turn smoothing | Not found for any title | Simulation, both views | No | not found |
| Input forgiveness and timing | Dying Light | Simulation | No | MCV |
| Free look during animations | Dying Light | Presentation | No | Game Developer |
| Centre dot, no bob default, FOV | Mirror's Edge, Dying Light | Presentation | No | Engadget |
| Separate first-person animations | GTA V, Skyrim/OpenMW | Presentation/asset | Yes | Gaming Trend, our note |

## Open questions

- Pelvis or capsule anchoring numbers (offset, damping): not found; needs a prototype and the owner's eye.
- Whether the Morrowind first-person arm set may play as an optional arms override while the body stays shared.
- Improved Camera's other source files (FirstPerson.cpp, 293 lines) were only grepped; head bob rotation mixing
  (`ImprovedCameraSE.cpp` ~1367-1404) not read in depth.
- GDC Vault "Creating First Person Movement for Mirror's Edge" video is members-only; slides read.
