# The next rows, for any lane without work (`COMMON.md` 5)
Only the coordination writes here and keeps at least five rows free. From the top, unless a row names a lane. None of it goes into version 1: `AFTER-V1.md` holds for all of them (branch, no pull request, no CI, dates, handoff).
**Take a row:** its branch is `claude/after-<row>`. It exists already: the row is taken, next one. Free: from `origin/main`, an empty commit `Claim: <your lane> [skip ci]`, push. Refused: another lane was faster, next row.
**Before you build:** search the code, the ledger and the open branches for it; what is built is not built again. The mechanism goes into `superfargoth/`, proven on made-up content; `bevyrrowind/` gets data and an adapter. Look features are off in the game.

### design-gate
Lane `tools` first, before its running row goes on; else whoever is free. The owner: the procedure of `COMMON.md` 12 shall be enforced. A script like `tools/feature-cost-census.mjs`, `tools/design-census.mjs`: every feature switch (`FeatureSwitch`), every new test level and every new `sf_*` / `mw_*` crate names its spec (a line `// spec: <path>` at the switch, a field in the level's entry), and that spec has the three sections with content: "Industry comparison" with at least three links or `path:line` of opened sources, "Reuse check", "Owner" with an existing sheet or a dated quote. What exists today and fails goes into a baseline that may only shrink; `--check` runs in the policy job of CI; `--self-test` on made-up files. `tools/work_gate.mjs`: a brief for a new agent that builds a feature and names no spec is refused, exception line `DESIGN-GATE: <reason>` logged for the owner. Both into the table of `CONTRIBUTING.md`, one line of the rule under "First: the rules that get broken" (shorten something else: the file stays near 25 KB). Into `claude/after` by 15:00.
### old-branches
Two parked branches of November and December come home behind switches that are off (owner: "everything should be merged"). (1) `origin/wt/loco-regen`, five commits: new loops of walk, jog and sprint that face their travel (BG-38, BG-200). They become a second set of the gait slots, chosen by one live switch `anim.gait.new_loops`, off; the old loops stay the default until the owner's look; the scene `level-gait-lab` with the switch on its panel. The motion files are on the laptop: write down the command that cooks them. About a dozen files conflict; `claude/after` wins where in doubt. (2) `origin/parked/depth-only-skip-material`, one commit in our copy of `bevy_pbr`: `render.depth_only.skip_material`, off, its ledger lines stand. Two commits, in `claude/after` by 18:00.

### ui-words
First of all rows, about one hour, one lane. The owner wants no clumsy words on the screen (`COMMON.md` 11). `docs/briefs/lanes/ui-words.md` on this branch is a list of 138 better texts (`key | old | new | tests`). Put them into the `.ftl` files; where a row says "fallback only", the same words into the Rust default and its test, so that both agree. A key that has changed since (the sample's moved) or that you find worse than the old one: skip it and say so. One name per thing: Inventory (not bag), tracked quest, controller (not pad, gamepad), Key bindings, Character only for the sheet. `dialogue-standing` belongs to lane `menu`: leave it. Into `claude/after` by 14:30, small commit, so that the other lanes meet it early.

## The ready-made human (owner, 25 December, 12:35): read `human.md` on this branch first, it holds the seam and who owns what
From `origin/claude/after`, back into it by 18:30, off in the game. `human-core`, `human-rig`, `human-measures` first, in this order; the others beside them. The owner wants to see by tonight: one adjustable body with one adjustable head, walking.

### human-core
Lane `life` first. Types and tests within 45 minutes, then the converter (reader of `.npz`: a crate if a good one exists, else zip plus the small `.npy` header), the cooked file, evaluation, a skinned figure in the level `human` with sliders on the panel for the strongest identity shapes and a few expressions. Spec `superfargoth/docs/specs/parametric-human.md`.

### human-rig
Lane `people` first. The human moves with the clips we have: its 64 joints mapped by a file to the skeleton of our characters (`sf_character`, `sf_anim`; there is retargeting for imported clips, read it first), rest poses reconciled, feet on the ground when the legs get longer or shorter. No pose corrections come with the model: look at what the 88-joint rig with twists gives to shoulders, elbows and knees. Headless: hands, feet and head end where the clip puts them, for a small, a tall and a heavy body. No new clips.

### human-measures
The model's sliders have no names. Make sliders a person understands: height, weight, muscle, age, shoulder, hip and leg length; for the face jaw, chin, cheek, nose, mouth, brow, eyes. Known way: measure many random bodies on the mesh itself and solve for the direction that changes one measure and leaves the others (Allen and others 2003, Blanz and Vetter 1999; open the papers). A measure is a line in a file (from which vertex group to which), so one more slider needs a file. Then about ten people as preset files. `Anny` (CC0 data) knows gender, age and weight by name: look whether it helps. Clamp to bodies that can exist.

### human-lod
Three to five detail levels of one topology that follow every shape and expression: simplify once on the template, carry shapes, weights and UVs over (`sf_lod`, meshoptimizer; Meta's MHR has seven levels as a yardstick). Target: 30 people on screen cost no more triangles than our people today plus the near ones in full. Print counts, no benches.

### human-looks
Skin, eyes and hair react to light as in shipped games: skin with scattering, a wet eye with depth, hair with its two highlights; today we have none of it. Community Shaders has `Skin.hlsli` and `HairShading.hlsli` (GPL-3.0 with exceptions: port with source and commit; leave its textures). Works on any character of ours, chosen by a material's data. The model has no skin picture: a procedural base (tone, redness, pores by vertex group) as data. High and Medium with a cheaper arm.

### human-dress
Clothes, armour, hair and beards follow a body of any shape: each garment vertex bound once to the nearest place on the template, then carried along; hidden skin is cut away; nothing pokes through on a thin, a heavy and a tall body (headless count). A garment made for another body is first laid onto the template. Look first at what `sf_character` cuts and assembles today, and at how others do it (Outfit Studio's sliders, MakeHuman's clothes: open the sources). Generic, then one Morrowind shirt and one cuirass.

### human-creator
Lane `gaps` first (it made character creation). First the page for the owner (`docs/reviews/sheet-human-creator-2026-12-25.html`): how the player shapes a person: presets to start from, blending between people, sliders by body part, or several of them; how much is shown at first; what Morrowind's own faces become. Read `character-creation.md`, how Baldur's Gate 3, Cyberpunk and MetaHuman do it. Meanwhile what every option needs: the shape by name in the appearance record, saved, loaded, carried by the one figure in the creator.

### human-peoples
Pointed ears, tusks, heavy brows, cat and lizard heads: the model learned adult humans, none of this is in it. Extra shapes on the same mesh as files, from a few pulled points with soft reach, no sculpting program needed; the CC0 targets of MakeHuman have ears. Elf and orc first. Cat and lizard heads: write down honestly whether a shape is enough or another mesh is needed. A page with the ways, before more than one ear is built.

## The owner's picks of 25 December, 12:35 (after `design-gate` and `ui-words`, before every other row)
Owner, on a list of ideas: "let's do 1-2-3 and moss on stones + archers and mages that take cover" (1 = leaves and needles falling from trees in the wind, 2 = footprints with the shape of paws, claws and boots, 3 = tests that feed broken files to our readers). `COMMON.md` 12 holds: research, a page with options, spec, then code; build meanwhile what every option needs. Engine first, on made-up content; each its own small scene, switch on the panel, off in the game. From `origin/claude/after`, back into it by 19:00. The two remasters the ideas came from are closed: take no file or code from them.

### fall-leaves
Leaves and needles come loose from tree crowns, more in a gust, drift down with the shared wind, lie a moment and are gone. Particles of `sf_fx` from effect files (`docs/wiki/engine/particles.md`); which tree sheds what, how much and in which season or weather is a file, one more tree needs a file. Only near the eye, a fixed ceiling on the count, none from a tree under a roof. Today a leaf only sways on its card (`sf_bigworld/src/wind_paint.rs`). `sf_fx` itself is in the hands of lane `touch` (flames): new files, small generic additions.

### foot-shapes
Prints in snow, ash and soft ground show who walked: paw, claw, hoof, bare foot, boot tread, left and right. Today every stamp is an oriented ellipse (`sf_surface/src/trail.rs` `Stamp`, `sf_surface_bevy/src/trail.wgsl`, `deform.rs` `Deformer`). A shape is a small height picture or a few primitives in a file, a creature or shoe names its shape in its record, the ellipse stays the fallback. Mud as one more ground that takes prints, by wetness, if the page's answer wants it. No more cost for a far print. The same lane then takes `moss`.

### moss
Moss on the top and the shady side of stones, walls and trunks where it is wet. The mask of snow and ash (`sf_surface_bevy`, upward faces) is the way: one more layer, by wetness of the place, shade, side of the sky and age, all data; a climate or region says how mossy it is. No seam between a stone and the ground, no moss on moving things or people. Look first at how Skyrim's open shaders and shipped games do it. Whoever has `foot-shapes` takes this too: same files.

### ranged-cover
Lane `combat` first, before `hit-host`. Archers and mages use cover: a place near them that hides them from the foe and from which they can still shoot; go there, lean or step out, loose, back; change place when it is flanked or the foe is close; none near: today's keeping of distance. Cover comes from the world's own collision and navmesh, found off the frame with a fixed budget, never marked by hand; who does it and how gladly is data (a guard, a wild creature: no). Two people never share one place. Every move has its animation, with the clips we have. Hearing and speech know cover already (`sf_rpg/src/exchange.rs` `occluded_mul`), a fight does not. Read how The Last of Us, Killzone or Unreal's query system pick such places. No tuning of any one fight; headless tests on a made-up yard with four walls.

### broken-files
No page needed: tests. Every reader of files that a player or modder can put in (`sf_vfs`, records, levels, effect files, models, textures, sounds, plugins and archives of the game, saves) gets the same treatment: cut short, bytes flipped, lengths and counts absurd, nested too deep, empty. Wanted: an error with the file's name, never a panic, an endless loop or gigabytes of memory. Small seeded generator of ours in a normal test (runs on Windows and in CI in seconds), plus a long run as `#[ignore = "measurement: ..."]`; `cargo-fuzz` only if it brings more, never as a new Bevy variant. The idea is from `carlosdanielpohlod/redgem` `tests/fuzz/` (MIT). Repair what it finds, worst first; list the rest in `docs/bugs.md`.

## From the Renzora engine (owner, 25 December, 11:55: "all the good ideas from renzora should be included yes"): first of all rows
Survey with their files and ours: `docs/briefs/lanes/renzora.md` on this branch; the number of the candidate stands in the row. Their code: `github.com/renzora/engine` at `b16ad202f`, MIT or Apache-2.0: port with source and commit in the module docs and a line in `THIRD_PARTY_NOTICES.md`. Their Bevy is a development version, ours is released 0.20: check each call. Check first that ours really lacks it. From `origin/claude/after`; small scene of its own, switch on its panel, off in the game, cost not measured (say so). In `claude/after` by 19:00.

### env-clouds
Candidate 1. The clouds are in the light and the reflections from the sky: overcast shows in water, wet ground and metal. With our own cloud march; the refresh is spread over frames.
### sun-glare
Candidate 2. A low sun bleeds around trees, roofs and ridges. It must not add to the glare our sky already draws.
### hair-colliders
Candidate 3. Tails, hair and ears are pushed out of legs and shoulders by the capsules our cloth already uses; which chain meets which body part is a field of the rig's file.
### screen-rain
Candidate 9, the rain only. Drops and runnels on the camera in heavy rain, gone under a roof, less when looking down. Origin of their shader unconfirmed: if you find none, write it from public sources.
### keep-sculpting
Candidate 4. A generated ground that is built again keeps what was sculpted by hand: what was changed is stored as the difference per tile and added again. Engine side in `sf_worldgen` / the world's files; no code of the AGPL generator here.
### head-rig
Candidate 8. An offline tool that gives a head without face shapes a jaw, lids and brows from a few points in a text file, so that any modded head can talk and blink. Only after the rows above; the smallest piece: jaw and lids on one made-up head.

### golden-frames
After the rows of Renzora 1 to 3. The owner: "Maybe we can procedurally generate a hd version that is higher quality than vanilla." An offline tool in `superfargoth/` draws window frames, strips and buttons from a text file: metal relief, ornament, wear, corners that fit, at any size (2x, 4x), sharp when sliced. Our own art, never made from or copied after Bethesda's files; so it may go into git. A theme choice, not the default: the owner compares it first. Scene: the same window in several sizes.

## Features for today (owner, 25 December, 09:40), before every other free row
From `origin/claude/after` if it exists, else `origin/claude/after-hosts`, not from `main`. The direction is approved, the design is not: `COMMON.md` 12 holds for every row here (changed 25th 12:15, owner). Then the smallest piece one can see, in a scene of its own, off in the game, with one line in plain words for the owner (scene, switch, what to look for). In `claude/after` by 14:30 = the owner can try it this afternoon. Look in the code first: some of it may exist.

### wading
Feet that wade splash. The rule is built and nothing plays it: go on from `claude/after-splashes` (merge it in), its handoff `docs/briefs/after/splashes.md`, "Next" 1 to 3. `sf_water_fx_bevy`, `sf_controller_bevy`; the game only feeds. Scene: `level-coast` or the water lab.
### world-reacts
For lane `items` first (after it started `claude/after`), others from 13:00. Magic that changes the world, the "later" row of `superfargoth/docs/specs/magic.md`: a tag on a body or a patch of ground that lasts (wet, burning, frozen). Fire lights what burns and spreads a little, water puts it out and makes wet, frost makes a slippery patch and slows. First three tags and their rules between each other as a text file, one scene with crates, a puddle and two dummies. Rain wets, if `sf_weather` says so. The look comes from `sf_fx` records.
### parkour
`superfargoth/docs/specs/parkour.md` PK0 to PK3: the test level, speed that builds up and the slide, a long jump with a roll on landing, running along a wall. On the keys that exist (jump, run, crouch): no new key. With the clips we have; no new clips. Clean room: only the spec and public sources. `sf_action*`, `sf_controller*`.
### water-volumes
`superfargoth/docs/specs/water-volumes.md` V1, then V4, then V5 (nothing of it is built): water in any shape at any height, and dry rooms under water. The two open questions take their defaults (a hold is always dry; no wall of water through a hatch). V2 and V3 need the drawing of the water map: only once V1 and V4 are in.
### world-life
Animals in a generated world: which kinds live in which climate, by water, in woods, how many, in herds or alone, awake when, is a text file beside the world's species file (no such thing exists today). They wander, drink, flee or attack through the AI that is there (`sf_ai*`). Placed from the world's seed, the same each time; far ones cost nothing. Proof on a made-up world with made-up animals; the game names its creatures in data.
### world-grass
Grass and small plants on a generated world's ground, from its climate and ground materials, through `sf_groundcover*` (today neither `sf_worldgen` nor the world's host mentions it). None in water, on roads, on cliffs. One table as a file: climate class and material give kinds and density. WG-N3 of `worldgen.md`.
### night-camp
Sleep can be broken off by a visitor (BG-332: `RestPlan::interrupt_at` in `sf_rpg/src/rest.rs` exists, nothing sets it): who comes, how likely, where, by day or night, is a record. The sleeper wakes, the visitor stands at a distance that leaves time to react. Then lying down first and the choice of hours after it (BG-333).
### call-outs
What people and foes shout in a fight and on a search ("I saw something", hurt, a friend down, losing you, running away): when, how often, not two at once, not through walls, as records on the AI's own events; the game hands in Morrowind's voices, the sample shows text over the head. Look first at what `mw_audio/src/voice.rs` does already and move what is general into `sf_audio` / `sf_ai`.
### pick-things
Owner, 22 December: select objects through the console. BG-107 first (with the console open a click selects nothing in the game), then an outline round what is selected, then move, turn, scale, copy, delete, and put the result into a text file that a level or a mod can load. Engine: `sf_console*`; ROADMAP HOUSE-4.

### noticed
The player sees whether somebody notices them while sneaking: today nothing shows it. `sf_ai` already has perception, light and search (`perception.rs`, `light.rs`, `search.rs`); what is missing is one quiet sign on the HUD fed by them (unseen, somebody grows suspicious, seen, searched for), in the style of `superfargoth/docs/specs/ui-style.md`, tokens and words as data, off in the game. Scene: a small level with two guards, light and shade.
### fence
A thief's trade. `sf_crime` has stolen goods and `sf.crime.fence` records (`stolen.rs`); find out whether any fence exists in the game's data and whether one can sell to them on the trade screen. Then: fences as records (made-up ones in the sample level, Morrowind's in `bevyrrowind/base`), the trade screen says what is stolen and what a fence pays, a headless test from the theft to the gold.
### pad-all
The whole game by gamepad: CHAIN-6 and BG-46. Cast, rest, map, magic window, every screen of the new interface; each action reachable with no new key, by the bindings file; a headless test walks every screen by pad and names those that cannot be left or used. The line of keys shows the pad's signs.
### item-spells
For lane `items` first, others from 13:00. Things that carry a spell: an item record names a sentence of the magic of `superfargoth/docs/specs/magic.md`, when it acts (worn, on a hit, on use), its charge and how that comes back. The spec gets the section first, short; no port of Morrowind's enchanting. Shown on the item's tooltip; Morrowind's enchanted items are mapped as data where the words exist, the others say that they do nothing yet. Off in the game.

## Moves and engine rows

### level-host
For lane `answers` first (it built `repeat:` for level files), others from the 25th 02:00. From the general reviewer (`docs/reviews/direction.md` on `claude/direction`, 21:40, finding 2). What makes a level file a place (meshes, colliders, doors, dynamic props, the metre grid: `spawn` in `bevyrrowind/crates/mw_exterior_bevy/src/level.rs`) moves into the engine beside `sf_level_bevy`; the game keeps what reads its own records. Proof: the sample opens one of the existing water or forest levels of `bevyrrowind/base/levels`, unchanged, and its benchmark can name it. Moved, not rewritten; the game's level tests stay as they are. Merge `claude/after-sample` in first: it changes the level format and the sample.
### arrows
For lane `combat` first, others from the 25th 08:00. Arrows and thrown weapons stick in what they hit (ground, wood, bodies), move with it, can be taken back, and vanish by a budget; stone turns them away. `docs/roadmaps/combat.md` C8a, C8b; `sf_combat*`, `sf_physics*`.
**CHANGE, 25th 01:30 (general reviewer, `direction.md` 25th 01:50, finding 2): the next slice, before surfaces of real walls and before more sounds, on this same branch.** The host of a shot moves from `bevyrrowind/crates/mw_rpg_bevy/src/shot.rs`, `shot_stick.rs`, `shot_body.rs` into the engine beside `sf_combat_bevy`: ammunition asked from the game by a hook, launch, landing, what stays in the world, on movers and in bodies, the cap, the hand-over of the look. Its tunables become `combat.ranged.*` (today `mw.combat.ranged.*`), the game's values overrides in its base mod. The game keeps what a shot is worth by its records, the chance to get one back, the quiver. Proof: a made-up thrower and target in the sample, its projectile a file. Moved, not rewritten; the game's tests stay as they are.
### hosts
From the general reviewer (`docs/reviews/direction.md` on `claude/direction`, finding 1). The player's host in the engine: spawn, body, input, camera, what the player faces, stopping the game under a screen (`superfargoth/docs/specs/sample.md` "What the engine lacks" 1, 2, 7, 10). One crate in `superfargoth/`; the sample deletes its `src/player.rs` and `src/controls.rs` for it, the game's `mw_player_bevy` keeps only what is Morrowind's. One host per slice, both users in the same commit. Then 9, 11, 12, 24, 25 of that list (3 is the row `level-host`, another lane). The files still change for version 1: merge `origin/main` before every slice, move code without rewriting it, existing tests stay as they are.
### people-host
Same finding. What makes an AI order a body that walks, does an activity and uses a seat moves from `mw_walkers_bevy` (`activity.rs`, `slot_use.rs`, `directive_drive.rs`) into the engine. Proof: two made-up people with a routine in the sample, no line of theirs in Rust. The game keeps its records and adapters; its tests stay as they are. Merge `origin/main` before every slice.
### dev-panel
Same finding. The perf panel, the panel of the feature switches and the live A/B (`mw_devtools_bevy`: `perf_panel*.rs`, `features_panel*.rs`, `live_ab.rs`) into the engine beside the console, so that the sample can measure itself: its benchmark scene needs them. The game's catalog becomes a list the game hands in.
### swim-host
Same finding; small. Swimming and breath (`mw_environment_bevy/src/swim.rs`, `breath.rs`) into the engine: who floats, dives, rises, runs out of air. Morrowind's effects (water breathing, swift swim), its water and its numbers stay in the game as data and an adapter. Proof: a pool in the sample where a made-up person dives and drowns. The game's tests stay as they are.
### menu-host
Same finding; one slice at a time. What any game needs of a main menu, a pause menu, a loading screen and graphics presets moves from `mw_exterior_bevy/src/` (`loading_screen.rs` first, it is nearly free of the game; then `pause_menu.rs`, `main_menu.rs`, `quality_presets.rs`) into the engine; which rows, which presets and what they set are files the game hands in. The sample uses each in the same commit and drops its own (`sf_sample/src/menu.rs`; `claude/after-sample` changes it now: look there first). Stopping the game under a screen belongs to `hosts`, the setup screen to `claude/after-setup`. Merge `origin/main` before every slice; the game's tests stay as they are.
### sample
The engine without Morrowind, the measure of whether it is one (`superfargoth/docs/specs/sample.md`): options and keys, then the benchmark scene, then the list of what a new game still cannot do without code from `bevyrrowind/`, each with the place where it sits today. Crate `sf_sample`.
### sea
A stormy sea: slices 2 to 6 of `docs/reviews/storm-sea-diagnosis-2026-12-21.md` section 5 (owner's go 2026-12-21; slice 1 is built), BG-325, BG-351. `sf_water`, `sf_water_bevy`. Not `sf_shore*`.
### shore
The owner's look of 24 December (WA-43): waves and wet sand are right. Wrong: BG-334, a stall at every move of the square along the beach (strip fill on the main thread; 31 to 48 ms); BG-559, about 2 m into the sea the ground suddenly gets lighter; BG-560, spray barely visible. Then BG-349, BG-350. `superfargoth/docs/specs/shore-sim.md`; `sf_shore*`.
### lamps
Shadows only for the lamps where one sees them (owner: "no brainer"): ROADMAP 1.23, full row in `bevyrrowind/docs/archive/ROADMAP-to-2026-12-21.md`:93, `superfargoth/docs/specs/lamp-shadow-cache.md`, `local-shadows.md`. The choice is testable without a graphics card. No milliseconds claimed.
### splashes
Splashes from legs, bodies and things that fall into water (WH-1, then WH-2 to WH-4; same archive file, :164). TIDAL 07 is method only, it has no licence. On `sf_fx`; `sf_water_fx_bevy`. Agree with `claude/after-particles` on `sf_fx` changes: small and generic.
### haze
Heat haze over fires, lava and hot ground (owner 2026-12-16; same archive file, :161, from `bevy-coven/bevy_elements`). An emitter is data on a record; levels by preset; a test level.
### switches
Live switches for what can only be changed by a restart: lamps, water, rain, particles (`superfargoth/docs/specs/feature-switches.md` FS-L4 to FS-L8), so that the laptop can measure each. Off must cost nothing: a test counts it.
### upscaler
ROADMAP 1.24 (owner 2026-12-20: important): a card without DLSS gets an upscaler with the same quality steps. The research is done and the choice made: `superfargoth/docs/specs/upscaler.md`, build its section "Work" in order, beside DLSS in `sf_sky_bevy/src/upscale.rs`. DLSS stays first where it runs. Only the licences the spec names; `cargo deny` and `cargo hakari` in your session. Here: it compiles, its shaders pass naga, a picture comes out on llvmpipe with numbers in it (no NaN, right size). Look and milliseconds belong to the laptop; off until then.
### sample-world
The general reviewer, 24 December 21:40, finding 2: the sample has no streaming and no terrain, so nothing measures the engine's open world without Morrowind. With it what is left of WG-G1 (ROADMAP; owner 2026-12-22: a level to walk in opens, then stop): the sample opens a small world that `sf_worldgen` made from one of its recipes, streamed (`sf_world_bevy`, `sf_bigworld_bevy`), walked with a floating origin, and a benchmark file names it. No new generator work, no rivers, roads or settlements. What of the wiring sits only in `mw_exterior_bevy` moves into the engine, not copied. Merge `claude/after-level-host` in first; `hosts` changes the sample too: keep to files of your own.
### fight-host
From the list "What the engine lacks" in `superfargoth/docs/specs/sample.md` as it stands on `claude/after-hosts`: points 13, 14, 15. The dead who block no one, falling out of the world for an action-driven body, hits that make a foe hostile and send it home, the death screen and its choice. One point per slice, both games on it in the same commit. Point 12 belongs to `hosts`: look what it did first. Moved, not rewritten; the game's tests stay as they are. Merge `origin/main` before every slice.
### save-host
Same list, points 16 and 18. The keys for saving and loading, the line that says what came of it, closing windows on a load, the folder of the user's data; and a save section for lamps and doors, which none holds today. Saves are data a fault can destroy: old saves must open as before, with a test on a save written before the change. `mw_saves_bevy`, `sf_saves*`.
### quest-host
Same list, points 17 and 20. Carrying out a quest's stage, following a quest and telling the HUD, rules that move a quest on by themselves; a quest's steps know their quest's name; a name missing from the words file is said at the start. The game keeps its scripts and journal. Point 11 (talk) belongs to `hosts`: look what it did first.
### water-host
For lane `answers` first, others from the 25th 08:00. From the general reviewer (`direction.md`, 25th 01:50, finding 3). What makes a level's `water`, `sea` and `shore` words drawn and felt water (`bevyrrowind/crates/mw_environment_bevy/src/water.rs`: `add`, `pools`, `mark_camera`, `sync`) moves into the engine; the game hands in its optics, wind and bakes. Proof: the sample opens the game's `water-lab` unchanged and its benchmark can name it. Then the same for `weather`. Merge `claude/after-level-host` in first. Moved, not rewritten; the game's tests stay as they are.
### sample-model
Same finding: the sample has no model file, its people are capsules and boxes (`sf_sample/src/view.rs`). One made-up person that is a real model with a skeleton and two clips (stand, walk), brought as files through the engine's own import (`sf_anim/src/gltf_import.rs`), with a licence that allows it (named in `superfargoth/THIRD_PARTY_NOTICES.md`). No new animation feature: what is missing between import and a walking body goes into `superfargoth/docs/specs/sample.md`. Merge `claude/after-sample` in first.
### engine-look
**Not before the interface pass is in `main`**; lane `menu` only until 20:00 on the 25th. After the interface pass is in `main`; for lane `menu` first. From `direction.md`, 25th 05:20, finding 1. The look "quiet" becomes the engine's own: its sheets move from `bevyrrowind/base/ui/themes/quiet/` to `superfargoth/base/framework/ui/`, complete without Morrowind's sheet under them, with tokens that name no game (`--text`, `--title`, `--owned`), the old names kept as aliases in the game's theme. `morrowind` becomes the theme that is based on it. `ScreenColors::default` (`sf_ui_screens/src/widgets.rs`:122) takes the same values or goes. The picture tool moves to `sf_ui_screens/examples/`, the game adding its frames by a hook. Proof: the sample opens every screen it has in quiet with no file from `bevyrrowind/`; the game's pictures before and after are the same. Moved, not redesigned.
### hit-host
For lane `combat`, with step five of the shot host, on `claude/after-arrows`. What plays a swing's, a hit's and a guard's sound and a wall's burst (`mw_player_bevy/src/blow_sounds.rs`, `surface_fx.rs`) moves beside `sf_combat_bevy/src/sounds.rs`; the game keeps what a body and a weapon are made of (`hit_feel.rs`). Proof: the sample's duel sounds and bursts from record files.
### screens-split
**Not before the interface pass is in `main` and `engine-look` is done.** From `direction.md`, 25th 09:25, finding 2. `sf_ui_screens` (48,600 lines, 97 files) gets a plan in `superfargoth/docs/specs/crate-splits.md` (its line there still says 19.0k, "leave") and is split along the parts of the pass: the shared parts and rules (`kit.rs`, `widgets.rs`, the list, the question box) in one crate every screen uses, then groups that change together (menus and saves; bag, crate and trade; talk and services; person, creation and magic; HUD and notices). What a screen works out without Bevy goes to a plain crate where one exists (`sf_rpg_ui`, `sf_ui_inventory`). Moved, not rewritten; tests go with their screen. Proof: a change in one screen's file compiles and tests one group; the pictures before and after are the same.
