# Test levels in Bevyrrowind (TS1)

Synthetic greybox levels opened like any test scene. Format, primitives,
research and the reuse decision (RON now, Skein/glTF later, no BSN files in
Bevy 0.20): `../superfargoth/docs/specs/test-levels.md` (`sf_level`). This
file covers the game side. Owner go 2026-10-18 (ROADMAP "Next up", TS1).

**"Test scene" means one of these levels (owner 2026-11-29):** a dedicated, minimal synthetic scene for one feature
(arena, rock lab, light lab), with fixed conditions and the feature's keys. Every feature that needs the owner's eyes
gets one; a real location (`view` scene) is only the later in-context check (CONTRIBUTING "Tests and visual checks").

## How it runs (built, ts1a)

- **Files:** `levels/<name>.ron`. Lookup: `levels/` in the current folder,
  then next to the exe, then in the checkout it was built from, then the copies built into the exe; a `.ron` path
  works too. No Rust per level.
- **Entry points:** `bevyrrowind view level:<name> [view flags]`, or a
  `scenes.ron` entry with `level: "<name>"` instead of `cell` (`scene
  --list` marks them `[level <name>]`). `--camera <name>` picks one of the
  level's cameras; raw `ex,ey,ez,tx,ty,tz` still works.
- **One viewer, not a second app** (`apps/bevyrrowind/src/level.rs` CLI entry; viewer in `crates/mw_exterior_bevy/src/level.rs`): the
  level is its own worldspace `level/<name>` in the streamed viewer
  (`exterior.rs`). Its streaming index is an empty `sf_world::MemoryIndex`
  layered over the bake's (`LevelIndex`), so nothing of Vvardenfell streams
  and streaming settles at once. Everything else of the viewer comes along
  unchanged: sky at the scene's fixed hour (a worldspace without an interior
  environment shows the sky), clouds, fog, wind, physics, BRP
  (`bevyrrowind/status` reports `ready`), the F1 A/B keys, `--screenshot`,
  the free camera, `V` (throw a ball), `G` (collider wireframes). No
  terrain, sea or far field: those draw in the exterior worldspace only.
- **Greybox:** one mesh per primitive under the worldspace root (big_space
  grid via `to_grid`, the worldspace's render layer), a `StandardMaterial`
  per colour over a procedural 1 m prototype-grid texture (128², full mip
  chain, anisotropic) with meter UVs. Colliders: each `collide` object's
  same triangles as a `Fixed` `MeshShape` on `Layer::STATIC`, inserted into
  the level worldspace's physics world, exactly the body world statics get
  from their `collision.cook`, so the controller's ground and context probes
  and thrown bodies see it the same way.
- **Content still loads** (records, VFS, bake manifest): actors, walkers,
  items and scripts work in a level, which part 2 needs. Measured: content
  0.34 s (warm cache), see "Load time" below.

## Declared parts (planned, owner 2026-11-29: strict)

Today a level gets the whole exterior viewer (sky, clouds, fog, froxels, wind, physics, walkers...) whatever it
shows; the cloud lab's 8 km plate made the unconditional navmesh build (AI47b) take minutes, and the rock lab pays
for clouds and fog it doesn't need. Planned slice: each `levels/<name>.ron` lists its `parts:`; every viewer part
not listed is off, through the existing `--off <part>` switches (`mw_game_core::perf::Part`). Built already: the
navmesh only where something walks (`level::needs_nav`: actors or spawns other than `start`). Report each lab's
"level X ready N s after start" before and after. Industry: UE/Unity test maps carry only their own systems.

## Levels

| level | what | scene |
|---|---|---|
| `flat-slopes` | 80 m floor; 10/20/30/40° ramps (2 m rise) onto a 2 m plateau; stairs 0.15/0.30 (12), 0.18/0.28 (10), 0.25/0.22 (8) with landings; a 2 m post | `level-flat-slopes` |
| `cloud-lab` | 8 km plate, 50 m marker towers every km; clouds old/new key, cloud type keys | `level-cloud-lab` |
| `foot-shapes` | flat ground under held snow (`cover`), five rows of prints (`prints`: boot, bare foot, paw, claw, hoof), three people walking beside them | `level-foot-shapes` |
| `moss` | the same stones, wall and posts on damp ground (east) and dry ground (west) (`moss.climates.ron`, a border of 32 m), a loose crate each, a stone that rolls when sent (`movers`) | `level-moss` |
| `screen-rain` | a yard in the rain, a porch (roof 3 m up on posts), a tower with stairs to look down from, coloured posts and a wall behind the drops; the player has a bow | `level-screen-rain` |
| `weather-lab` | 8 km plate with marker towers and climates of its own (`climates`: `weather-lab.climates.ron`); rain, storms and fog drift over it, a button jumps to the next | `level-weather-lab` |
| `ledges` | boxes 0.3/0.5/0.9/1.2/1.6/2.0/2.5 m (1 × 1.5 m); thin 0.3 m walls at 0.9/1.2 m vs a deep 1.2 m block (vault vs mantle); 1 m platforms with 1/2/3/4 m gaps; a 0.3 m beam (top 1 m, 8 m long); a 3.5 m wall; a pole | `level-ledges` |
| `coast-lab` | the coast test level (`water-seams.md` J1): terrain land (sand/rock/grass layer records) 400 m 1:40 beach turning round a rocky headland, sea at 0 m from the west, shore window on the beach, lake at 5 m and a 12 m river network to its mouth in the window (cameras mouth, upstream, along-beach, headland, under, open-sea, overview; kit: shore, sea wind, river show) | `level-coast` |

Heights follow `locomotion.md` "Context probes as built": thresholds scale
with the capsule height h (vault ≤ 0.7 h and ≤ 0.33 h deep, mantle ≤ 1.5 h,
climb ≤ 2.5 h); colours band the heights (green, yellow, orange, red), the
probe decides.

## Load time

Dev build, warm file cache (2026-10-18): content (records, VFS, bake manifest) 0.32-0.37 s; greybox spawn 1-2 ms
(13-22 objects, 344-494 triangles, one collider each); **ready 2.1-2.8 s after process start** (window, render
and pipeline setup dominate; logged as `level <name> ready <s> after start`).

## Actors, player, props (built, ts1b, 2026-10-18)

- **Actors** (`level/actors.rs`): each `actors` entry is resolved against
  the records (`NPC_` or `CREA`; unknown ids are skipped with a warning) and
  becomes an actor `sf_world::Placement` at its spawn in the level's
  `MemoryIndex` page (`build_pages` in `LevelIndex::new`), so the streamed
  world spawns it like any cell's NPC. A level spawner
  (`LevelActorSpawner`, replacing `CharacterSpawner` for the level) dresses
  it with `CharacterState::worn` = the outfit and tags it `LevelActor`;
  `walkers.rs` gives it its `Mover`; the level's `script` system then drops
  the `AI_W` scaffold and avoidance and adds the script: an
  `sf_controller::PathFollower` (loop, back-and-forth, once; walk or run)
  writing `MoveIntent`, and the periodic action (graph floats + a trigger,
  e.g. `fidget` with `idle_variant`).
- **Coverage markers:** cells with no content count as unloaded, and a mover
  there parks (the processing range). The level index adds invisible
  `Marker` placements every 64 m over `Level::bounds()`, so every streaming
  cell under the level is in the directory and goes active.
- **Player:** the game's own (`player.rs`, ROADMAP 2.1): F11 drops it under the camera
  (third person, jump, camera collision). Level scenes with a camera start on the free
  camera. The `level/walk.rs` U walk mode (a `player` level actor at `start`) is retired
  (2026-10-25: redundant, and U is the dialogue dev key).
- **Props:** `dynamic: Some(mass)` boxes are `BodyKind::Dynamic` bodies on
  `Layer::PROP` (box shape about the center, the render mesh shifted to
  match) with `PhysicsBody` for the pose write-back; `LevelProp` keeps the
  `interact` hook for P11.
  Verified (ts1c): `V` balls (3 kg, 12 m/s) shove the 15 kg crates off their
  stack; with `G` the colliders sit on the meshes. They shove rather than
  topple: a heavier throw or lighter crates if the owner wants a knock-over.
- **`--camera`:** `level::pick_camera` takes a level camera by name (tested);
  `view` lets a repeated flag override the earlier one (`args_override_self`),
  so `scene <name> --camera ...` also replaces a scene's own camera (before:
  a clap error). ts1b's "course camera not applied" did not reproduce: BRP
  status reports (14, 2.5, 3) -> (4, 1, 2) for `scene level-robe-walk --camera course`.
- **No land unless `land_draw: Terrain`:** a level worldspace gets
  `TerrainCamera` only when it draws its land through the terrain (C1,
  `shore-sim.md`; `doors::terrain_here`: the `TerrainWorld` provider serves
  the level's worldspace). Other levels never get it: before, the terrain
  streamed Vvardenfell's patches around the camera and each new patch drew
  for a frame before `terrain_layers` moved it to the exterior's layer
  (black flashes, TS-1 failed 2026-10-18).
- **Headless runner:** framework side (`sf_level/tests/course.rs`, see the
  framework spec); `level.rs` tests check its `ledges.ron` copy matches ours.

- **The pack** (`level/pack.rs`, any level): `player_items` go into the pack once the player's body is there; `player_equipped` too, then used as
  from the inventory, so Morrowind's rules pick the slot. A pack with `p_restore_health_s` makes it the quick item (`sparring_drinks.rs`; no key drinks yet: the kit action `drink`).
- **Known spells** (2026-12-22, `level/known.rs`): `player_known` are SPEL ids, learned once when the player's book is there,
  the first selected; an id without a record is warned. First used by `spell-range` (scene `level-spell-range`, CB-25).

| level | what | scene |
|---|---|---|
| `robe-walk` | the Balmora temple priest (own robe) walks a flat loop and fidgets at its corner; Fargoth (common robe) walks and Elone (extravagant robe) runs back and forth over a 15° ramp, a 1 m plateau and stairs (5 × 0.20/0.32); a table (30 kg) and three stacked crates (15 kg) | `level-robe-walk` (cloth PH-3) |
| `anim-lab` | animation lab, six areas: ledges 0.5/1/1.5/2 m + 3 m wall (player start); props (crate row an NPC brushes, stack, light/heavy boxes, table); walk loop (12 m walker, 24 m runner); 10/20/30° ramps + 0.15/0.25 m stairs to a 2 m plateau with walkers; 3 m / 6 m drops over a 15° slope (walker steps off, `@impact` knockdown dummy); idles (three races fidgeting, hit and knockdown dummies, guar, mudcrab) | `level-anim-{overview,loop,stairs,ledges,props,drop,idles}` (AL-1..7) |

Leftovers: compound props (a table with legs),
a start flag for player mode in level scenes (F11 only; BRP `send_keys` F11).

## Creature lab (built, MQ25, 2026-12-03)

`levels/creature-lab.ron`, scene `level-creature` (noon, clear; cameras guar, nixhound, mudcrab, overview), visual
check ANIM-18. Guar, nix-hound and mudcrab (biped walker, quadruped, crab; the cliff racer waits on BG-185), each twice
side by side (west, blue
post: Morrowind's groups through the `creature.<action>.game` slots; east, green post: the UniMate clips generated
on that creature's own skeleton, `creature.<action>.unimate`, a native source in `animation/sources.ron`). Both
twins run the same step list (idle 4 s at the spawn, walk 5 s south, attack, idle 2 s) with `feet: true`.
Reachable: `level::creature_lab_reach_tests` (records, the creature graph per skeleton, every clip resolves on its
own body, foot placement on the bodies with support legs). Spec of the clips: `motion-quality.md` "MQ25".

## Life lab (built, MQ19, 2026-12-02)

`levels/life-lab.ron`, scene `level-life` (noon, clear; cameras overview, bed, bed-foot, chair, ledge), visual check
ANIM-15. One NPC (Elone) runs a step list (framework spec "Step lists"): walk to the bed, `bed.lie.b52.enter.left`,
`bed.lie.b52.loop` 4 s, `bed.lie.b52.exit.left`, walk to the chair, `seat.chair.b48.enter.front` / `.loop` 4 s /
`.exit.front`, walk to the 1 m ledge, `ledge.jump_down.1m` (no clip: red label), repeat.

- **Host** (`level/steps.rs`): walks are a one-node `PathFollower` on the fixed tick (after the reactions and the
  corridor, as `actors::drive`); a `Play` is the humanoid graph's slot clip of that name in the full-body montage slot
  (`Ignore` root, loops for `hold`), the actor `Held` meanwhile (no walker or ground probe: the bed's collider would
  lift it) with its root `Transform` written each frame after `Evaluate` from `anchor * root_at(t)` scaled by the
  race scale. The next piece starts a frame before the current one ends. One `life steps: ... join` line per join
  (largest joint rotation between the outgoing pose and the incoming first frame, root and yaw jump when `at`
  places the actor); a missing clip: a warning and a red gizmo label above the actor until its step finds the clip.
- **Placement.** The bake re-bases a generated take on its first frame's hips (`root_from_pelvis`: position and
  heading), so a piece starts where the actor stands and the level puts the furniture where the enter piece takes
  the body. `level/steps_reach_tests.rs` proves it on the real bake for the actor's body (race scale): the bed enter
  ends with the pelvis over the bed's centre just above the top and no joint far under it, the chair enter on the
  seat; it also checks every clip resolves but the jump down. Moving a `*-stand` spawn moves its furniture with it.

## Life actions (built, MQ23, 2026-12-03)

`levels/life-actions.ron`, scene `level-life-actions` (noon, clear; cameras morning, waiting, greet, fire, furniture,
wall-bar, bench-bed, overview), visual check ANIM-19. 28 stock-body NPCs on the life lab's step lists, each looping one
action with a short `Wait`: three rows of 5-7 facing their camera (22 free-standing `life.*` clips that start and end on
the stand.idle hub, replayed `at` their spawn), a pit fire (`light_pitfire00`) with two warming their hands and one
sitting on the ground (`seat.floor.b14.*`), and four greybox stations (wall, counter, bench, bed) whose boxes are placed
from their `*-stand` spawn by motiongen's `furniture.toml` frames (`lean.wall.*`, `counter.bar.*`,
`seat.bench.b48.auto.*`, `seat.bed_edge.b52.*`). No new level fields. Reachable:
`level/life_actions_reach_tests.rs` (every step resolves on each body, free clips end within 0.25 m of their start,
furniture pieces land on their boxes through the loop).

## Object-use lab (built, OU5, 2026-12-03)

`levels/object-use.ron`, scene `level-object-use` (noon, clear, player at `start` east of the table; camera `table`),
visual check IN-OU. A 1.2 x 0.8 m greybox table (top 0.80 m, the use clips' height), `misc_com_tankard_01` (metal: no drop breaks it, BG-218) on it
near its south edge, `furn_com_r_chair_01` (yaw 180: the seat faces the table) at its south side with room for the pull-out,
Fargoth (`ai: true`) at `cup_approach`. The lab (`level/object_use_lab.rs`) gives him the activity `tavern.drink_and_sit`
(`bevyrrowind/base/records/activities.ron`: take the tankard, drink, put it back, sit, leave; its times are the record's), and again
each time it is over and he is free; one that did not finish shows why and starts again after 1 s. How he does it is the game's
(`docs/wiki/engine/interaction.md` "Activities"). Each round puts the cup back if it is off its spot (BG-215) and places it again if
it is gone (BG-218). Kit `object-use.kit.ron`: `restart` (Alt+5: he puts back what he has, leaves the chair, then starts again),
`reload` (Alt+6); the toast names each step and every record reload. Reachable: `level/object_use_lab_tests.rs` (the activity
validates and the cup fills its role, clips and marks on the last bake, seat facing, where he stands for the cup from the spawn and
from the chair, the walks on the level navmesh); the round on a drawn body is `mw_walkers_bevy` `activity_tests`.

## Touch lab (built, IN49b, IN34, 2026-12-22)

`levels/touch-lab.ron`, scene `level-touch-lab` (noon, clear, player at `start` facing the row), visual check IN-TOUCH.
Greybox objects 2 m apart, each a level object whose `interact:` names a def of `bevyrrowind/base/records/touch.ron`, west to east:
stuck lever, button, bell, supply crate, basin (two uses), cookpot, shrine, lever, gate; behind the row a mat and a brewing table that each open a screen (IN-SCREEN) a drumble that is played until stopped (IN-HELD), a board to knock on and a wash stand. What each does is its `sf.interact.outcome`
record, what acts on what its `sf.interact.link` record (lever and gate, button and bell); there is no lab module and the kit has
only the questions. An object whose def has a door slot (the gate) swings: `level::spawn` gives it a kinematic body and a pivot. The defs are bound to nothing, so the real game never shows them. One more object: a def and its outcomes, a level
object, its texts. South-east (z 5) things to break (IN-BREAK, C14): `placed` records, a crate, a barrel, a pot and a cup; greybox objects do not break. `stands: true`
on a `placed` record puts its lowest point at `at` (`level::nav::stand`, from its baked collision), for a model whose origin nobody measured. Reachable: `level/touch_lab_tests.rs` (the shipped files, the game's focus ray and prompt, taps of both interact
keys, the bag, pools, toasts and sounds after each).

## Furniture lab (built, IN6, 2026-12-22)

`levels/furniture-lab.ron`, scene `level-furniture-lab` (noon, clear, Move switched on), visual check IN-MOVE. A stool, a chair, a
bench, a table and a bar counter as `placed` records, lightest first. No lab module; the kit has only the questions. One more piece: a
`placed` line, and a bind in `records/object_use.ron` if its record has none. The mechanism is tested headless in `mw_interaction_bevy`
`tests_furniture_carry.rs`; the table's `at.y` is not measured.

## Grip lab (built, OU5a, 2026-12-03)

`levels/grip-lab.ron`, scene `level-grip-lab` (noon, clear, player at `start` facing the table; camera `table`),
visual check IN-OU-grip. A 2.8 x 0.7 m greybox table (top 0.75 m) with one loose item per object-use class
(`misc_com_redware_cup`, `misc_com_bottle_01`, `bk_briefhistoryempire1`, `hammer_repair`, `misc_com_bucket_01`,
`misc_com_broom_01`), `furn_com_r_chair_01` and `furn_de_p_stool_01` beside it with room behind for the pull-out,
and Fargoth (`ai: true`) to the east. No clips: the player carries each prop (Carry, IN35) on its guessed grip and
the owner edits `object_use.ron` live. Kit `grip-lab.kit.ron` (`level/grip_lab.rs`): `fetch` (Alt+5) sends the NPC
for the bucket (`StartErrand` `Give(player)`; the errand's end on the toast), `reload` (Alt+6) says what the table
holds; every `ObjectUseChanged` shows `object_use.ron reloaded: N uses, K issues`. Props are loose item pivots, not
furniture statics (no BG-208). Reachable: `level/grip_lab_tests.rs` (Carry offered and a carry use per table prop
over the real install, the chair's pull-out with its stand spot, the errand's paths on the level navmesh).

## Map hold (built, map-in-hand.md H2b, 2026-12-22)

`levels/map-hold.ron`, scene `level-map-hold`, visual check IN-MAP-hold. The player at `start` and Fargoth (no AI, he stands) facing
them, a white 0.60 x 0.004 x 0.42 m sheet on a small table beside each. A sheet is a level box with `held: Some((use_id: "map.read", by: ..))`,
no collider and no body. Kit `map-hold.kit.ron` (`level/held.rs`): the switch `hold` starts each sheet's use on its holder and stops it;
two sliders for the hands' reach and let-go times. Reachable: `level/held_tests.rs`.

## Pose lab (built, pose slots, 2026-12-07)

`levels/pose-lab.ron`, scene `level-pose-lab` (noon, clear, camera `row`, player at `start` facing the row), visual
check IN-POSE. One piece per pose clip family with a baked loop, in a row 3 m apart: `furn_com_r_chair_01`
(`seat.chair`), `furn_de_p_stool_01` (`seat.stool`), `furn_com_rm_bench_02` (`seat.bench`),
`furn_velothi_prayer_stool_01` (`seat.floor`), `active_de_r_bed_01` (`bed.lie` + `seat.bed_edge`), `furn_de_bar_01`
(`counter.bar`), and a greybox wall with a lean spot: a 1 cm mat without collider whose `interact: Some("mw/lean_wall")`
indexes the base mod's unbound wall lean def there (`sf_level_bevy/src/points.rs`, the generic `Object::interact` hook). Each
`placed` y lifts the model onto the floor (BG-212). `seat.chair.old` is not in the lab: it is a character style (old
person) that no def or character selects. Fargoth (`ai: true`) visits the pieces through the walker host's `UseNear`
(`level/pose_lab.rs`, stops `STOPS`, radius 1.5 m): kit `pose-lab.kit.ron`, `next` (Alt+5) the next stop, `stand`
(Alt+6) gets up; the toast names each stop and when the use starts and ends. The player uses the game's prompts. The
wall spot is NPC-only (a hook object has no body for the player's focus ray). Proof: `level/pose_lab_tests.rs` (kit,
stops, hook, floor; ignored `the_player_uses_every_pose_lab_piece`) and `mw_walkers_bevy` `slot_use_real_tests.rs`
(ignored `the_npc_uses_every_pose_lab_piece`), both on their own bake of this checkout (`mw_bake::proof`).

## Street life (animated life L1, 2026-12-08; awaiting owner, IN-LIFE)

`levels/street-life.ron` + `.kit.ron`, scene `level-street-life` (camera `street`, noon, clear), owner check IN-LIFE: the
everyday gestures (`interaction-activities.md` "Mannerisms"). Six `ai: true` NPCs whose records have them stand where they
are placed (`AI_W` distance 0, with Idle2-9 chances): two at `light_pitfire00`, two in the open, two under a roof.
- Keys (`level/street_life.rs`): Alt+5 weather (dry, rain, snow; forced at once, no transition), Alt+6 hour (the clock skips
  forward to 07:00, 12:00 or 23:00), Alt+7 the gestures' own tunable `mw.rules.ai.mannerisms` (off: Morrowind's idles).
- The scene, and only it, sets `interact.mannerism.gap_min_s=2` and `gap_max_s=8` (game: 6 and 25), so that each state shows
  its gestures within a minute, most often within 20 s.
- The level's worldspace is in `AmbientShelters::also_outdoors` and is the `exterior::RainyLevel`: its precipitation is drawn
  (`exterior::weather_site`). Opt-in: every other level stays dry whatever its weather (`rain_falls_in_no_other_level`).
- Reachability: `level::street_life::tests::every_state_of_the_street_shows_its_gestures` (~110 s), the game's own plugins over
  the real install and bake, no window; a system that lacks a resource fails it, none is skipped. All 9 states of weather and
  hour: the state's own gestures start within 60 s and none of another state's, nobody under the roof shivers in
  the rain (in the snow they do: it is cold there too); no Idle2-9 with the gestures on, some with them off; all six
  stay awake with the camera up to 25 m away.

## Village (NPC life, 2026-12-09; awaiting owner, IN-VILLAGE)

`levels/village.ron` + `.kit.ron`, scene `level-village` (camera `green`, 10:00, clear): 18 `ai: true` people on `Do` schedules.
- Data: `base/ai/labs/village.ron` (who keeps which pattern and bed, the level's places, the kit's hours and speeds), `base/records/
  village.ron` (the patterns and what the places offer). Any level with a file `ai/labs/<level>.ron` is wired so (`level::ai_lab::wire`).
- `level/day.rs`: the kit's `day.*` actions. An hour's jump also puts every thing of the level back home, fresh.
- A level's navmesh has its `placed` solids cut out, as a town's bake does, chairs too (`level::nav::solids`, BG-249).
- Test: `level::village_tests::the_village_loads_and_its_people_choose`.

## Climb lab (NV9, 2026-12-23; awaiting owner, AI-CLIMB)

Scene `level-climb` (`levels/climb-lab.ron` + `.kit.ron`, no keys): tops of 1 m (green, no ramp), 2 m (yellow, ramp) and 3 m (orange,
ramp), a 5 m pillar (red), 72 x 56 m of floor. Links are on in every level (nav.md "Links"). A climber goes round the three tops, a new one
every half hour (a minute at the game's own speed): `ai/labs/climb-lab.ron` names it, `records/climb_lab.ron` has the stops, fixed places
(`At((worldspace: "level/climb-lab", pos: [x, y, z]))`). Two actors are `hostile`: a creature, which has no moves (`records/moves.ron`) and
takes the ramp or gives up, and a fighter, who stands where its shortest way is a climb. One more top is an object and a line in the hours.
Proof: `level/climb_lab_tests.rs`, on the level's own tiles; the cast's records need an install (`#[ignore]`d there).

## Parkour lab (parkour.md PK0, 2026-12-25; awaiting owner, MOVE-PK)

Scene `level-parkour` (`levels/parkour-lab.ron` + `.kit.ron`, no keys): four lanes north from one line: a beam 1.2 m up (green, slide),
gaps of 3, 4.5 and 5.5 m (blue, long jump), a 4 m drop (orange, roll), a 9 m gap beside a long wall (purple, wall run). The scene turns
`move.freerun.enabled` on. Proof: `level/parkour_lab_tests.rs`, one run down each lane on the level's own bodies.

## Turns in place (2026-12-08; awaiting owner, ANIM-22)

`levels/turns.ron` + `.kit.ron`, scene `level-turns` (cameras `row`, `feet`), owner check ANIM-22: NPCs turning on their spot with the
owner's kept clips (superfargoth `locomotion.md` "Turns, starts, stops and pivots"). Five NPCs in trousers and shoes, from the left 90,
175, 120, 140 and 70 degrees, each there and back, so both sides play; every 3 to 4 s.
- No code of its own: a turn is a `Walk` step to a spawn on the NPC's own spot with another yaw (`level/steps.rs`), so its walker stands
  and turns there as any NPC told where to face.
- Key: Alt+5 is the tunable `anim.turn.on` (off: the turn as it was, the body turned over Morrowind's turn loop).
- Reachability: `level::turns_tests::every_turn_clip_plays_in_the_scene_and_none_with_the_toggle_off` through the game's plugins
  (`level/live.rs`, the headless run shared with the street) over the last bake: run `bevyrrowind bake` first.

## Gait lab (BG-38, 2026-12-25; awaiting owner, ANIM-20)

Scene `level-gait-lab` (`levels/gait-lab.ron` + `.kit.ron`): 560 m of flat ground, the player in third person. Panel, no keys: the moves
(`anim.gait.new_loops`: Morrowind's or the new loops) and the pace, walk, jog or sprint (`level/gait_lab.rs` edits the tick's command). For
any later set of gait clips too. Proof: `level/gait_lab_tests.rs`.

## Settle steps (2026-12-25; awaiting owner, ANIM-24)

`levels/steps.ron` + `.kit.ron`, scene `level-steps` (cameras `row`, `feet`): four NPCs go a short way and stop, over and over, at 1.0, 1.7 and 1.4 m/s
and at a run, one of them stopping turned off its way; the player is free on the same floor. The scene's flags set `anim.steps.on`, `start_phase` and `clip_parts`; the panel has the
switches and the sliders, no key. Reachability: `level/foot_steps_tests.rs`.

## Body lab (2026-12-08; ANIM-23, PASS)

`levels/body-lab.ron` + `.kit.ron`, scene `level-body-lab`, owner check ANIM-23: how the player's body sits over its feet (superfargoth `locomotion.md` "Hips, lean
and spring"). The player only, noon, clear; the scene names no camera, so it starts as the player in third person. A 40 m floor, a 20 degree ramp and
stairs of 0.15 / 0.30 m with landings, a stair tower with platforms 1, 2 and 4 m up, open to the sides.
- Keys: Alt+5 is the tunable `anim.body.hips`, Alt+6 `anim.body.lean` (both default on); a slider for `anim.body.lean_scale`. The landing gets its own (Alt+7, slider) with its slice.
- Reachability: `mw_player_bevy` `tests_body_lab` (the player's bindings, rules and feed on the level's colliders): onto every landing and platform and off it, and
  each switch of the kit changes the drawn hips and not the player's path.

## Perception lab (built, AI47, 2026-11-25)

`levels/perception-lab.ron`, scenes `level-perception` + `-light`, `-cover`, `-hearing`, `-search`, `-impacts` (hour 23,
`--set ai.perception=true`; check AI-11). Six still `imperial guard`s 40 m apart; lamps are `light_de_streetlight_01`
LIGH placements on collider-less posts. New level field `placed` (`sf_level::Level::placed`: record id, at, yaw;
`resolve_placed` in `mw_exterior_bevy/src/level/actors.rs`): records placed like cell references, so a lamp gets its
mesh, light and the AI light hook. `LevelActorSpawner` now inserts `CharacterPlacement` (as `CharacterSpawner`), so
level actors perceive and get a dialogue/script key in every level. No level navmesh: search can't walk (AI47b).

## Light lab (built, lightlab, 2026-10-21)

Controlled cost model for lights and shadows (owner 2026-10-21: one variable at a time, fixed camera; real scenes stay
pass/fail gates). `levels/light-lab.ron`, scene `level-light-lab`, suite scenario `light_lab`.

- **Room:** closed 20 x 20 x 5 m (walls, ceiling), a 4 x 4 grid of pillars (r 0.3, 2.5 m) and boxes (1 x 1.2 x 1 m),
  two NPCs walking an 8 m loop (movers; `--off actors` drops them). Cameras `wide` (eye height, whole room), `close`, `top`.
- **Interior:** the level's `interior` registers a `CellEnvironment` (no sky) for its worldspace, so
  `doors::worldspace_look` treats it exactly as a Morrowind interior cell (cell ambient, sun and moon off its layer).
- **Lights:** the level's `lights` rig (`sf_level::LightRig`) spawns through `mw_assets::lights::spawn_light`, the
  lamp path: `LightCalibration` range (radius x `--range`) and power, `BudgetedShadow`, the worldspace's layer, so the
  point-shadow budget, contact shadows and the shadow cache treat them as lamps. Default 8 lamps, grid 4 m, 3.5 m up,
  radius 3 m (range 12 m). Differences from game lamps: steady (no flicker), no lamp mesh, no `AttachLight` parent.
- **Flags:** `--lab-lights N`, `--lab-ring D` (ring of radius D about the room center), `--lab-radius R`,
  `--lab-orbit DEG_S` (all lights orbit the center: carried torches; moving lights defeat the shadow cache). With the
  existing `--point-shadows N`, `--range`, `--off contactshadows|actors`, `BEVYRROWIND_SHADOW_FILTER`.
- **Sweeps:** `perf sweep` (docs/perf.md "Light lab cost model").

## Shadow lab (built, shadow fix pass 1.38 F1, 2026-11-29)

Reusable sun- and lamp-shadow lab. `levels/shadow-lab.ron`, scene `level-shadow-lab` (SH-35), code
`crates/mw_exterior_bevy/src/level/shadow_lab.rs`.

- **Ground and casters:** flat 300 x 120 m ground under the sky (no `interior`); three identical clusters (posts 3/5/8 m,
  a 6 m pole, a 1.5 m picket fence, a 3 m pergola lattice) at x = 0, 50 and 100 m (z = -6). The level origin is the
  floating origin's cell centre while the camera stays within ~160 m, so the clusters sit at ~8, 50 and 100 m from the
  sun's shadow-basis pivot. Cameras `far`, `mid`, `near`, `top`.
- **Clock:** the level resumes the game clock once at start (a scene's clock starts paused), so the sun turns; `T`
  speeds it up, `P` pauses.
- **A/B:** the scene's `ab:` switches `shadow.sun.step` on Tab.
- **Lantern corner (F2, scene `level-shadow-lab-lantern`, SH-36, 22:00):** a placed `light_de_streetlight_01` (model root
  + child light, as in a cell) at (-1, 2.7, 20) before an 8 m wall (z = 16.5) with two crates, a stool and a post between;
  camera `lantern`. `B` carries the model root 2 m east at 1.3 m/s and puts it down (again: back), `I` sways it in place
  (1.5 cm, 3 s period: 0.26 mm per frame at 120 fps); one line names the state. Its `ab:` switches
  `shadow.lamp.cache.settle_handover`.
- **Close sun view (F5, scene `level-shadow-lab-sun-near`, SH-39, 12:00):** camera `close` at (-1.6, 1.7, -3.4), 2 m
  from `near-figure` (a 0.5 x 1.8 x 0.3 m box at (-2.5, 0, -5)) and 3-4 m from the near posts. Its `ab:` switches
  `shadow.sun.split_lambda` 0.92 / 0.8.
- **Cage corner (F4, scene `level-shadow-lab-cage`, SH-38, 22:00):** a second `light_de_streetlight_01` at
  (0.6, 2.9, 39) (lantern at 2.2 m), 1.6 m south of a bar lattice (13 vertical 3 cm bars 20 cm apart, 7 horizontal 30 cm
  apart, z = 37.4) 0.9 m in front of a 6 m wall (z = 36.5); camera `cage` 2 m from the bars. The lantern keys move the
  lantern corner's light only (the placed light with the smaller z). Its `ab:` switches `shadow.lamp.atlas.screen_tiers`.
- **Contact corner (F8, scene `level-shadow-lab-contact`, SH-43, 22:00, clock held, no lantern keys):** a 1.2 x 0.7 m
  table (z = 58) with a cup and a book within 0.25 m of a placed `light_com_candle_01` (on the table top), a bottle and a
  1.2 cm plate; a figure (legs, feet, torso) 0.7 m east of it; a third `light_de_streetlight_01` at (0.65, 2.7, 58.3)
  between them; camera `contact` 2.4 m away. Its `ab:` switches `shadow.lamp.bias.texel`.
- **Attach corner (BG-119, scene `level-shadow-lab-attach`, SH-52, 22:00, clear):** a fourth `light_de_streetlight_01`
  at (25, 2.9, 22) (lantern 2.2-2.9 m, no `AttachLight` node) alone 1.5 m south of an 8 x 3.5 m wall (z = 20.5); camera
  `attach` 4.5 m from the lamp. Its `ab:` switches `light.attach.emitter` (light at the lantern's glass with only the
  glass out of its shadow, or at the hook with the whole lamp out).

## Texture lab (built, tx-lab, 2026-11-13)

An asset viewer for texture-pack maps (owner 2026-11-13: "I don't think normals work", "a test scene, like a specific
asset viewer"): one texture or model at a time, under light that shows relief, with an info panel that tells "no data"
from "weak effect". `levels/texture-lab.ron` (an open grey plate, 07:30 clear), scene `level-texture-lab`; content is
the game's (`mw_exterior_bevy/src/level/texture_lab.rs`), so the level file stays plain `sf_level`.

- **Swatches** (`--lab-textures a,b,...`; default 6: `tx_hlaalu_sideedge_01`, `tx_wg_cobblestones_01`,
  `tx_carvedwood_beam_01`, `tx_dwrv_metal00`, `tx_rock_wg_01`, `tx_wg_dirtroad_01`): a 1.6 m panel, a sphere and a cube
  per texture, 3 m apart along z = 0, generated with UVs and MikkTSpace tangents; the material is
  `mw_assets::cooked::cooked_material_with` over the bake's `TextureCompanions`, the statics' own path. The last three
  are land textures: if the bake lists no companion for them, the panel names the pack files it found instead.
- **Models** (`--lab-models a.nif,...`; default `ex_hlaalu_b_01`, `ex_hlaalu_wall_01`, `terrain_rock_wg_01`, `_05`):
  `CookedModelRoot`s 14 m apart along z = -14 (the viewer's cooked path; no cooked product = NIF fallback, said in the
  panel), on a 10 deg/s turntable. Their parts get the worldspace layer so the sun and lamps light them.
- **Light:** the level hour (low sun; `[` / `]`), one steady lamp per swatch (radius 1.5 m, `spawn_light`) orbiting it
  1.4 m out at 1.5 m height, 30 deg/s.
- **Cameras:** `wide`, `models`, `top` from the file, plus `swatch-N` and `model-N` added for the content.
- **Keys:** Z turntable, X lamp orbit, I info panel, N normal maps, M ORM maps, L parallax (the global switches, as console
  `flip normalmaps` / `flip orm` / `flip parallax`; L because P is the clock pause).
- **Info panel / log:** per swatch the served file and its source (cooked layer, and the original's mod), size, format
  and mips from the loaded `Image`; normal and ORM companions (file, format, mips, bound or switched off); depth (tx-pom: the BC4
  map, bound, the material's method / layers / scale, or why none); tangents. Per model: cooked or fallback, parts, materials with a normal / ORM map bound, parts with
  tangents (GPU-only meshes via the texture gauge's render-world probe). Log at spawn
  `texture-lab: N swatches, M models; normals K/N, orm L/N`, then `texture-lab swatch i: ...` / `texture-lab model i: ...`
  once the images load; the gauge's `materials.live:` line counts this scene alone.
- Any level takes `--lab-textures` / `--lab-models` (e.g. `level:light-lab` for interior lamp light only).

## Cloud lab (built, clouds CL-1..CL-5, 2026-11-29)

The clouds' test scene (`weather/clouds.md` CL-1..CL-7, visual checks WE-20, WE-22): `levels/cloud-lab.ron`, an 8 km flat
plate with a 7 x 7 grid of 50 m white towers (one per km: scale, and markers for where each cloud shadow falls),
nothing else; 07:16 like cloudscape's opening (clock paused, as every scene). Cameras `tower` (300 m up at a corner, clouds
and shadows in one view), `ground`, `horizon`, `top`. **One panel, no lab keys** (`levels/cloud-lab.kit.ron`, open at the
start, Insert toggles; `mw_exterior_bevy/src/level/cloud_lab.rs`), three tabs, **one source of truth: the weather
book**. *Weather*: one button per weather of the loaded book (a Choice row with `options_from`, so a new weather is a new
button; a pick forces it on every climate at once), a Showing line (weather, genus, "edited"), the genus (a Choice over the
genus records) and sliders that ARE that weather's own values from `weather/clouds.ron` (coverage, base, thickness, density,
wetness, cirrus, cloud wind): a move edits the weather in the live book (`WeatherBook::set_clouds` / `set_genus`, copy on
write; no pin or override), its button then reads "(edited)", edits stay per weather; "Reset this weather" restores the file's
values; "Save to clouds.ron" writes each edited weather's changed keys into its patch row (`sf_records::file_edit`, text
edit that keeps comments), after which the hot reload sees no change. *All weathers*: the `sky.clouds.*` look tunables
every weather shares (Console layer, never saved; the tab's reset peels them). *Scene*: sky shafts, the hour. Starts on
Cloudy. One line on screen: weather, genus, "edited". Rain and snow: the lab sets no surface weather and shows no
precipitation; only the clouds are tested.

## Rock lab (built, rockgen RG-3, 2026-11-22)

The procedural rock viewer (`superfargoth/docs/specs/rockgen.md` RG-3; visual check RG-3): `levels/rock-lab.ron` (a 400 m
plate, a 30 deg `slope` ramp onto a plateau, 09:00 clear), scene `level-rock-lab`; content is the game's
(`mw_exterior_bevy/src/level/rock_lab.rs`). One column of `sf_rockgen` boulders per class, 22 m apart (RG-4: eroded block, platy, cobble,
chipped at -x; sharp talus, jagged, columnar, scoria, slab at +x; keys N crease normals, Q edge snap; cameras `eroded`,
`sharp`, `sharp_near`), 10 power-law sizes 0.5-12 m, plus 2 on the slope face and 2 at its toe per class (the game reads the ramp from
the level's `slope` object). Rocks generate on the async compute pool from the live `rockgen.boulder.*` tunables, LODs are
`VisibilityRange` children, the material is `sf_rockgen_bevy::RockMaterial` (triplanar, the statics' texture companions,
the terrain's land-texture tiling). No colliders yet (RG-2). Keys: X texture, Z class, R new seed, L LOD tint, M wireframe,
I info; `--rock-textures a,b,...` replaces the four defaults.

## Texture-stream lab (built, textures S4d, 2026-11-30)

The texture-streaming check (`superfargoth/docs/specs/textures.md` §6, S4d; visual check TX-3): `levels/texture-stream-lab.ron`
(60 x 260 m ground, 12:00 clear; cameras `start`, `mid`, `top`), scene `level-texture-stream-lab` (`--set
texture.stream.enabled=true`), code `crates/mw_exterior_bevy/src/level/texture_stream_lab.rs`. 16 upright 4 m unlit panels
facing the start camera, alternating 2.4 m left / right of x = 0 at 3-200 m along -z (geometric steps), each with its own
4096² BC1 level chart (`sf_texture::stream::chart`: the level's number on every mip; tinted = one colour per level, neutral =
the panel's colour). The charts are written once to `<bake cache>/labs/texture-stream-lab` and mounted by `view
level:texture-stream-lab` as a loose top layer of the VFS (`texture_stream_lab::mount`), the game's default asset source: they
load, cap and stream through the same loader and reads as game textures. Keys: Up/Down fly along the row, B halves the room
the levels above the floors have (`texture.stream.budget_mib`, console layer), Shift+B automatic budget, N tinted/neutral
(T stays the dev clock key). Two lines: keys + last key's confirmation; resident / budget MiB, queue, largest upload per
frame of the last second. Headless reachability test: `level::texture_stream_lab::tests`.

## Water lab (WL-S, 2026-11-29; built WL-1, WL-2)

The swimming lab (owner 2026-11-29: a test scene is a minimal synthetic level, CONTRIBUTING "Tests and visual checks"):
Water Walking (WW-3), wading (WD-2) and later swim checks get one still pool with nothing else on screen.
**Reuse check.** Bevy 0.20 has no water. Crates: none needed (the level format is ours). Our own: the interior pool
path already does everything a lab needs: `mw_environment_bevy::water::add_interiors` (`water.rs:579-597`) gives
every worldspace with no terrain and a `sea_level` a still CPU pool (swimming, floaters, breath, Water Walking read
it), and `Pools` + `pools` (`water.rs:198-205`, `:656-669`) draw `WaterSurface::pool` with the interior look when
that worldspace is active. A level is its own worldspace (`level/<name>`) but is not in the map `water::add` takes
(`exterior.rs:751`, `options.world.worldspaces`), so it is dry. **Industry:** the framework spec's "Research and
reuse" (greybox gyms); one feature per gym.

**WL-1 plumbing.** `sf_level` `water` (framework spec "Water"). `mw_exterior_bevy` `level::water_worldspace(&LevelSetup)
-> Option<(WorldspaceId, Worldspace)>`: the level's worldspace with `has_terrain: false`, `sea_level: Some(level)`;
`exterior.rs` takes it from `options.level.as_ref()` before `level::add` consumes the setup (`exterior.rs:414-416`)
and passes `water::add` (`:751`) a copy of `options.world.worldspaces` (`mw_doors_bevy::WorldLinks`, also the doors'
map, so it stays untouched) plus that one, only when the level has water. No new water code: `add_interiors` makes
it a `Pool` with `WaterShape::Bounds` (`sf_water/src/records.rs:110-128`: the whole worldspace, no bed, so the CPU
pool is bottomless, `water.rs:1074`; the basin is only drawn and collided), interior optics (`mw_water` `bodies`,
`lib.rs:177-186`); `pools` draws `WaterSurface::pool` once the registry has the level's entry (it retries each frame
until then, `water.rs:656-670`): its drawn chop is a ripple the CPU plane does not have, as in flooded interiors.
Swimming, breath, floaters and Water Walking read the CPU query and the active worldspace, so they follow. Not
claimed (U): caustics and shafts in a sunlit pool (`WaterFrame::enabled` is exterior-only, `water.rs:769-772`).
Tests: `sf_level` parses `water`, defaults to `None`, rejects a non-finite level; `mw_exterior_bevy`
`a_wet_level_gets_a_pool` (`water_worldspace` over a level with `water: Some((level: 0.0))` has no terrain and sea
level 0, and `add_interiors` over the extended map returns that worldspace at 0) and `a_dry_level_stays_dry` (`None`).

**WL-2 the lab.** `levels/water-lab.ron`, scene `level-water` (12:00, clear, sky and sun: not an interior). Water at
Y 0; a 30 x 30 m basin, floor at -4, walled on three sides from -4 to +1.5 (above `step_up` 0.45 over the deck, so a
water walker cannot step out of the lab: the plane covers the whole level). West: a 20 x 20 m dry deck, top +0.3 (a
walker steps off it onto the water within `step_down` 0.45), the spawn on it facing east. From the deck's edge a 6 m
wide, 10 m long ramp down to -2.0 (13 deg, walkable under `max_slope_deg` 46): the wade strip, depth 0 at 1.3 m along
it, 0.5 m at 3.5 m, 1.0 m at 5.7 m, the swim entry at 8.3 m, 2.0 m at its end. Numbers for the player's capsule
(`mw_player_bevy` `feel::mover_params`: `MoverParams::default`, h 1.8, r 0.3) and `fSwimHeightScale` 0.9 on the Mod layer:
swim entry 0.9 x 1.8 = 1.62 m of water over the feet; Water Walking refusal (0.9 + 1) x 1.8 = 3.42 m, so on the -4
floor N does nothing until the player rises (a swimmer floats with its feet 0.75 x 1.8 = 1.35 m under: within it).
East: a dock, top +0.42 over the water (WA-18's lip). North: a roof slab over the water, underside +1.0 (a standing
body, head at +1.8, cannot be lifted under it and swims there; a swimmer's head at +0.45 fits). Cameras `shore`
(default, behind the spawn), `under` (2 m under the surface by the roof). Content `mw_exterior_bevy/src/level/water_lab.rs`
(by `LEVEL` name, as `rock_lab`): key N (bound only in labs: `rock_lab`, `texture_lab`; free in play) toggles Water
Walking on the player, owner `StatOwner::Player(HOST_KEY)` (as `mw_rpg_bevy` `item_use.rs:158`): on =
`EffectOp::Inflict` of the game's `WaterWalking`, class `SourceClass::Innate` from source record `water_lab` (a
`lives_with_source` class lands with no duration, `sf_effects/src/step.rs:617-623`); off = `EffectOp::EndBySource
{ record: water_lab }` (`op.rs:74-75`). The one overlay line `N: Water Walking ON|OFF` updates on each press (the
confirmation). Tests: `water_lab_depths` (over the parsed level's objects: the deck is dry, the ramp reaches 0.5 m and
1.0 m and passes the 1.62 m swim entry, the floor is deeper than the 3.42 m refusal, the walls top above the deck by
more than `step_up`, the roof's underside is under a standing player's head and over a swimmer's);
`the_lab_key_toggles_water_walking` (headless: N gives the player's sheet a running `WaterWalking`, N again removes it,
the overlay says ON then OFF); the scene registered and naming its check (`scenes.ron`, as `interior_swim_reach_tests.rs`).

**Review (WL-V, 2026-11-29).** Checked against code. Fixed: the ramp ended at 1.5 m, short of the player's 1.62 m swim
entry (WD-2 asks where wading turns into swimming), now -2.0 at 13 deg; walls at +0.3 let a water walker step out over
them, now +1.5; the -4 floor is beyond the Water Walking refusal (stated, not a bug: OpenMW's rule); the on/off ops
named (`Innate` + `EndBySource`, the player's owner); `water_worldspace` is read before `level::add` takes the setup and
the doors' map stays untouched; the CPU pool is bottomless and covers the whole level; caustics and shafts not claimed.

**As built (WL-1, 2026-11-29).** `sf_level::LevelWater { level }` + `Level::water` (checked finite); `mw_exterior_bevy`
`level::water_worldspace` and `level::water_worldspaces` (borrows the doors' map for a dry level, a copy plus the
level otherwise); `exterior.rs` reads it before `level::add` and hands the result to `water::add`. Tests: `sf_level`
`water_parses_defaults_dry_and_is_checked`; `mw_exterior_bevy` `a_wet_level_gets_a_pool`, `a_dry_level_stays_dry`.

**As built (WL-2, 2026-11-29).** `levels/water-lab.ron` (built in): water at 0; the deck spans the basin's full 30 m
width (20 x 30, not 20 x 20, so no strip of water beside it), walls (-4 to +1.5) all round the 50 x 30 m level, the
deck included; ramp `Ramp(width 6, rise 2.3, angle 12.952)` yaw 90 over a solid `ramp_base`; dock, roof, cameras
`shore`/`under` as specified. `mw_exterior_bevy` `level::water_lab` (`level::add` adds it by name; no app hook needed):
N lands/ends the `water_lab` source on the player's sheet, the overlay line reads the sheet. Scene `level-water`
(12:00, `--weather clear`, check WA-22 reserved for WW-3). Tests: `water_lab_depths`,
`the_lab_key_toggles_water_walking` (game effect table), app `the_water_lab_scene_is_registered`.

**As built (WT-5a, 2026-11-29).** `placed`: two `active_bubbles00` on the floor at x 15 and 25 (z 0, in line with the
`shore` camera) and a `light_tikitorch00` on the dock (27, 1.91, 2.5) for the translucents check (`water-translucents.md`
WT-5); `the_lab_translucents_resolve_on_the_install` (real install) proves they resolve, carry emitters and sit under
/ above the water. WT-5b adds the camera `bubbles` (11, -2, 0.5) under the water looking east, for scene `level-water-fog`.

## Talk lab (built, DQ-39d, 2026-12-01)

`levels/talk-lab.ron`, scene `level-talk-lab` (camera `talk`, noon, clear; check DJ-15). Three NPCs from the real
records standing still 20 m apart facing the player's lane: `imperial guard` (the `guard` reply set), `arrille` and
`elone` (the `common` set). 20 m is past `dialogue.replies.leave_m` (15 m), so walking on to the next NPC is walking
away from the last one's offer. No lab keys: the reply keys are the game's (1-4, D-pad) and the reply panel confirms each
pick; one overlay line says what to do (`mw_exterior_bevy/src/level/talk_lab.rs`). Reachability:
`mw_rpg_bevy` `every_talk_lab_npc_greets_with_quick_replies` reads the cast from the level file. Checks and gated
options (DJ-11, DQ-42b): Arrille offers the showcase set (`bevyrrowind/base/dialogue/checks.ron`) under his greeting and "latest
rumors"; lab keys `=` (Speechcraft and Mercantile +5) and `-` (forget the checks: the dialogue memory is cleared), each
confirmed by a green line under the overlay for 3 s (`LabCommand`, `mw_rpg_bevy::dialogue::checks`); reachability
`the_talk_lab_trader_offers_checks_and_gated_options`. Overheard exchange (DJ-16, DQ-45c): `fargoth` and
`hrisskar flat-foot` stand 3 m apart on a white pad behind the trader (z = -10, 16 m off the lane, out of earshot);
lab key `0` (`LabCommand::Chat`) starts their next chat from `bevyrrowind/base/dialogue/chat.ron` (weather, then a rumour that
teaches "Dwemer"), confirmed by the green line; reachability `the_lab_pair_chats_and_only_a_near_player_reads_it` +
`the_talk_lab_stands_the_pair_side_by_side`. Voice barks (DJ-7, DQ-25b): lab keys `7` / `8` (`LabCommand::Thief` /
`Attack`, `mw_rpg_bevy::dialogue::lab_voices`) cue the nearest NPC's Thief / Attack voice, confirmed by the green line;
reachability `every_talk_lab_npc_says_its_voice_lines_on_the_lab_keys`. How much a person likes the player (DJ-19): on in this
scene, switched on the panel (`ui.dialogue.standing`). Later dialogue checks add their NPCs and keys here.

## AI lab (spec AIL-S 2026-12-01; built AIL-2a1..AIL-2b2; to build AIL-2b3)

`levels/ai-lab.ron`, scene `level-ai` (camera `overview`, start hour 12, weather clear, `--set ai.labels=true --set ai.flight.enabled=true`; the
labels: `superfargoth/docs/specs/ai-debug.md`). Every AI owner check runs here from now on (lane roadmap AIL rows);
real towns are the later in-context check. NPCs come from the real records and the game's own AI drives them
(schedules, free time, slots, doors), nothing scripted.

**What the level format lacks today (checked 2026-12-01):** (1) every level actor loses its walker AI:
`level/actors.rs` `script` removes `Walker` and `Avoider` from all of them (a path or not); (2) `sf_level::Placed` has
no name, so lab data cannot point at a placed bed or door; (3) door links come only from the record db's cell
references (`mw_doors_bevy` `WorldLinks::build`), so a placed door leads nowhere; (4) schedules anchor on db placements
(`mw_ai::schedules` `ScheduleIndex::build`: post = placement, bed = an owned bed in the NPC's cell or town) and lamp
rounds on a town's exterior cells (`mw_ai::lamp_rounds`): a level has neither. Additions (AIL-2a):
- `sf_level::Actor.ai: bool` (default false, framework-neutral: "the host's own AI drives it"; no `path`/`action`
  allowed with it, a load error): `script` keeps `Walker` + `Avoider` for these; the level spawner gives them the same
  components `CharacterSpawner` gives a cell NPC.
- `sf_level::Placed.name: Option<String>` (unique when given, as `Object.name`).
- Game-side lab data `bevyrrowind/base/ai/labs/ai-lab.ron` (read through `sf_vfs`, patchable by a mod; mw kinds):
  `schedules: [(actor, pattern, bed: <placed name>)]` (the pattern = a real `sf.ai.schedule` id such as `mw.shop`;
  post = the actor's spawn; the MA8c vetoes still apply and report), `lamp_round: (lamplighter: <actor>, lamps:
  [<placed names>])`, `doors: [(placed: <name>, to: (cell, at, yaw), locked: bool)]`. The lab module turns them into
  `ScheduleIndex` entries, a `LampRounds` round, `DoorLinks` entries and `NpcRefusedDoors` (+ `NavDoorStates` via
  `nav_links::door_states`, which already rebuilds when `DoorLinks` changes: `sf_nav_bevy/src/world_graph.rs:165-187`).
  Feeding these needs one insertion API per index in `mw_ai` / `mw_doors_bevy` (no level-specific code there).
  One way only: no link back from the tavern (its own door leads to Balmora, so a player who follows the NPC in and
  walks out lands in Balmora: relaunch the scene). `locked` refuses the door to NPCs only: level placements carry no
  lock data, so the player can still open it.

**Stations** (a 100 x 80 m greybox floor, 25 m apart, each with a camera of its name):
| station | what | behaviour (row) |
|---|---|---|
| `seats` | an open-sided roofed room: 2 `furn_de_p_chair_01`, 1 `furn_de_r_bench_01`, a table, a bed (a real bed record with a `bed.lie` slot, AIL-2a picks it from the AI14c/MA8e lists) | sit (AI14b-d), schedule bed window (MA8); lying down waits for the animation lane's lie clips (AN30c, not baked): until then `bed.lie` is never offered (`ai-slots.md` "Only playable slots") and the bed window is a stay within its 3 m radius |
| `doors` | a wall with a swing door (a real `DOOR` record, no destination) and a second one `locked: true` | door pass (AI14f), refused door (AI12c/AI14f2) |
| `load door` | a facade with a placed door linked to `Balmora, Eight Plates` | a traveller fades through out of view (AI12, AI-18) |
| `shelter` | a roofed shed (collide) beside an open yard | storm shelter (AI27d) |
| `lamps` | a row of 6 `light_com_lantern_02` on posts, out at load (the lab snuffs them through the IN19 light API) | dusk lamp round (AI27e); dark by day once AI27g lands |
| `street` | two small houses (beds) and a shop counter on one lane | schedules: post by day, bed at night (AI11, MA8) |

**Cast (real records, AIL-2a confirms each passes the MA8c vetoes and the lamp rule):** a shopkeeper on `mw.shop`
(post at the counter, bed in house 1), two commoners on `mw.commoner` (beds in house 2 and the seats room), the
lamplighter `eldafire` (the Seyda Neen round's, refuse rules already pass), one wanderer with no schedule (record
`AI_W` only, the control). Five NPCs: tier 2 all, well under the High cap of 128 (AIM).

**Controls: the scene kit** (`superfargoth/docs/specs/test-scene-kit.md`, merged 2026-12-01; replaces the bare key
table AIL-S planned): `levels/ai-lab.kit.ron`, Insert (pad L3+R3) opens the panel, the kit's toast confirms
every press with the action's own text, nothing global on screen. Quick keys are `Alt+5`..`Alt+9` only (`Alt+1..4`
would collide with the reply digits: TK-6's `quick_keys_and_the_open_chord_collide_with_no_game_or_dev_key` checks
every kit). Sections and buttons (action id, quick key):
| section | buttons |
|---|---|
| NPC | Select nearest (`select`, Alt+5), Previous (`prev`), Next (`next`), Through the load door (`door`, Alt+8), Sit on a free seat (`sit`, Alt+9) |
| Time | Dawn 06:00 (`dawn`), Noon 12:00 (`noon`), Dusk 19:00 (`dusk`), Night 23:00 (`night`), Next schedule edge (`edge`, Alt+6) |
| Weather | Storm on/off (`storm`, Alt+7) |
- `select` picks the NPC whose head is nearest the screen centre (`pick_actor`); `prev` / `next` cycle the cast.
- `dawn`..`night` skip forward to the next 06:00 / 12:00 / 19:00 / 23:00 as the game's services do (`mw_rpg_bevy/src/
  dialogue/services.rs:1155-1168`): `GameClock::skip` **and** `AiTimeSkips::record(from, now)`, without which no
  fast-forward runs (`sf_ai_bevy/src/logical.rs:516-527`); the NPCs are then placed by the tier-0 fast-forward (MA7b).
  The MWScript calendar is not moved (the lab runs no scripts); `edge` skips to `edge_lead_min` game minutes (lab
  data, 2) before the selected NPC's next schedule edge (else any cast member's), so the walk can be watched starting.
  Hours only go forward (the stack ignores a past clock, ai-schedules.md AI11-REV), so there is no reset: relaunch.
- `storm` toggles a forced **Ashstorm** and back to clear, on every climate (`mw_environment_bevy::weather::force_live`,
  the C key's path, `mw_devtools_bevy/src/live_ab.rs:533-551`). Not a thunderstorm: the AI's storm key counts only
  Ashstorm, Blight and Blizzard, Rain and Thunderstorm feed the rain key (`mw_exterior_bevy/src/ai_ambient.rs:13-16`).
- `door` sends the selected NPC through the load door (`mw_walkers_bevy::send_to::send_to`, the `ai.sendto` verb, AI-18).
- `sit` tells the selected NPC to sit on a free seat (`use_verb::use_near` with `seat`, the `ai.use` verb, AI-20)
  within the lab data's `sit_radius_m` (70 m, the whole lab; AIL-4), else `mw.ai.use_radius_m` (`use_verb.rs:43`):
  the room radius (8 m) reaches no seat from any cast post.
- Confirmations (the action's return, shown by the kit's toast), e.g. `selected: eldafire`, `skipped to 19:00 (7 h 0
  min)`, `storm on`, `eldafire -> Balmora, Eight Plates: 1 door`, `no NPC selected`.

**Seams the storm station needs (found at AIL-2b, 2026-12-01; not in AIL-2a1):** free time shelters only the
shelterers `mw_ai::AmbientIndex` finds in cell placements (`MorrowindAmbientRules::new(night, shelterers)`,
`mw_ai/src/ambient.rs:157`), and "outdoors" is Morrowind's exterior only (`AmbientShelters::exterior`,
`mw_walkers_bevy/src/ambient.rs:149,429`): a level worldspace is neither. The lab adds its shelterers (every `ai`
actor that passes `shelter_veto`, the same rule as the index) to the rules it builds, and `AmbientShelters` gains a
set of extra outdoor worldspaces (the lab's), framework-neutral, empty in the game. The lab's lamp round goes into
the same rules (`with_round`), its schedules into the index before `MorrowindSchedules::new` (`ai_schedules::add`):
all at app build, where the level setup is known.

**Reachability (AIL-2b3, headless over the real install, read from the level file):**
`every_ai_lab_station_is_reached_in_a_day` (fast-forward a day from 12:00: the shopkeeper at the counter by 08:00
and within its bed window's 3 m after 20:00, each commoner within its bed's 3 m after 21:00, the lamplighter's round
relights all 6 lamps after dusk, an Ashstorm forced at noon puts the commoners under the shed roof),
`the_ai_lab_storm_key_turns_the_storm_on` (the `0` key's force makes `ai_ambient`'s storm share reach
`ai.ambient.storm_on` in the level worldspace: a level's weather site is not proven yet; if it reads 0 the lab feeds
its own site and says so), `the_ai_lab_load_door_links_to_the_eight_plates` (a `send_to` route of one door),
`the_ai_lab_seats_offer_slots_every_cast_body_can_play` (the AI14c probe on the lab's furniture). The kit's keys are
checked by TK-6's test over every `levels/*.kit.ron` (the planned `the_ai_lab_keys_are_bound_by_nothing_else` is that).

**Reactions yard (AI-19, 2026-12-01):** a guard (`hlaalu guard`, class Guard: `fight`) and a scholar (`ienas
sarandas`, Savant: `flee`) west of the start, camera `reactions`; the lab data's `owners` gives the shopkeeper its bed
(`ChangeOwners`, so loitering by it is on its property); `player_held` is the iron longsword (F). No lab key: the check
uses the game's own (F, E). Reachability: `level::ai_lab::react_tests`.

Review (AIL-REV, 2026-12-01): time keys must also `AiTimeSkips::record` (skip alone fast-forwards nothing); the storm
key forces Ashstorm (Thunderstorm is the rain key); beds are a stay until AN30c bakes lie clips (the spec said
"sleep"); no return link from the tavern (one way) and `locked` binds NPCs only; `Z`'s radius is the existing
`mw.ai.use_radius_m`; the storm in a level worldspace gets its own reachability test.

As built (AIL-2a1, 2026-12-01; AIL-2a split in two): `sf_level::Actor.ai` (a path or action with it is a load
problem), `Placed.name` (unique, `Level::placed_named`); `level/actors.rs` `script` leaves `ai` actors their walker and
avoider (the spawner already gave them what `CharacterSpawner` gives). Insertion APIs, no level code in them:
`mw_ai::schedules::ScheduleIndex::insert_placed` (named pattern, given post and bed, same vetoes / post radius /
report; `PlacedSkip`), `mw_ai::lamp_rounds::LampRounds::insert_placed` (same lamplighter rules), and
`mw_doors_bevy::placed_door_link` (one-way point link from the door; the caller pushes it into `DoorLinks`).
`NpcRefusedDoors` is already a public set. The lab data file and its feed are AIL-2a2.

As built (AIL-2a2, 2026-12-01): `bevyrrowind/base/ai/labs/ai-lab.ron` parsed by `mw_ai::lab::AiLabData` (Bevy-free; unknown
fields are errors; a mod's file at `ai/labs/ai-lab.ron` in the VFS wins, `level::ai_lab_data::load`), fed by
`mw_exterior_bevy::level::ai_lab_data::feed` (actor record ids and placed names resolved against the level; each miss
or refusal one report line, the rest lands). A door `to` may omit `at`: it then arrives at the cell's own entrance,
the first world link into it. Cast (from the real Balmora schedule report, vetoes rechecked by `mw_ai`
`the_ai_lab_cast_passes_the_vetoes`): `clagius clanler` on `mw.shop`, `dralcea arethi` and `dralosa athren` on
`mw.commoner`, `eldafire` lights the round. Placed names the level must carry (AIL-2b): `bed house 1`, `bed house 2`,
`bed seats`, `lamp 1`-`lamp 6`, `locked door`, `load door`.

As built (AIL-2b1, 2026-12-01): `levels/ai-lab.ron` (six stations as tabled, real furniture records checked on the
install: `active_de_r_bed_01` beds, `in_hlaalu_door` swing + locked, `ex_common_door_01` load door, `furn_de_r_table_03`
counter and table; wanderer = `fargoth`), `levels/ai-lab.kit.ron` (rows only), scene `level-ai` (`--set ai.labels=true --set ai.flight.enabled=true`).
`level::ai_lab::wire` runs at the end of the app build (after `mw_doors_bevy::add`): feed into `ScheduleSwitch`'s index,
`DoorLinks`, `NpcRefusedDoors`; free time via the new `ai_ambient::AmbientBuild` (lab round + `shelter_veto` shelterers,
`AiAmbient` rebuilt); `AmbientShelters::also_outdoors` (empty in the game) holds the lab worldspace.

As built (AIL-2b2, 2026-12-01): `level::ai_lab::add` registers the eleven actions and `AiLab` (cast in level order,
load door cell and `edge_lead_min` from the lab data via `wire`, storm flag). `select` takes the cast member on screen
nearest the centre (no radius: the overlay pick's `pick_px` would miss a far NPC), the pick is `AiSelected`; hours wrap
to the next day when pressed on the hour; `edge` asks `AiSchedules` (none: "schedules are off"); `storm` forces
Ashstorm / Clear with the climate's own transition (the C key's); `sit` reads `mw.ai.use_radius_m` live.

As built (AIL-2b3, 2026-12-01): `level/ai_lab_reach_tests.rs`, the four tests above over the real install (the seats
one also needs a bake). The day runs the game's env chain at tier 0 every game minute from 12:00 (the lab cast's
stations are in one worldspace: a straight walk). The storm test reads the real region raster's site under the lab's
spawn: a level's weather site exists, so the lab feeds no site of its own. Not proven headless: shelter under the
shed (tier 0 casts no roof rays, `TierZeroShelter`); AI-21 asks the owner.

As built (AIL-4, 2026-12-01): AI-18 (load door) and AI-20 (sit) run in `level-ai` (kit checks + entries; Balmora stays
the later in-context check). The review's "existing `mw.ai.use_radius_m`" for `sit` reached no seat from any post (8 m;
the nearest post is ~34 m away): lab data `sit_radius_m` (`mw_ai::lab`, 70 m) replaces it in the lab; reachability
`the_ai_lab_sit_key_reaches_every_seat_from_every_post`.

## Sky light (outdoor GI O1, 2026-12-09; awaiting owner, GI-sky-1)

`levels/sky-light.ron` + `.kit.ron`, scene `level-sky-light` (camera `overview`, noon, clear, `exposure.mode=schedule`, `gi.sky.enabled=true`): grey
ground with five spots within 35 m of the start: open ground, an alley (two 8 m walls, 3 m clear), a house wall under a 2.5 m eave, a bridge (deck
underside 3 m, piers 9 m apart), an open stall (roof on four posts). Roofs are boxes; no NPCs, nothing else.
- Format: `Level::surface_weather` (the start camera is a surface weather camera: shelter maps and the sky visibility; opt-in, `exterior::LevelSurface`
  in `surface_glue`) and `Object::no_shelter` (the ground stays out of the shelter maps, `NoSurfaceShelter`). Both generic, default off.
- Kit: Alt+5 is an A/B row on `gi.sky.enabled`; the scene line shows the live arm (`sf_scenekit_bevy::live_label`, any A/B row with a quick key).
  Panel sliders: `gi.sky.strength`, `gi.sky.floor`.
- The camera needs a depth prepass for the effect: the presets have it through contact shadows or GTAO (not Low).
- Proof: `level/sky_light_tests.rs`.

## Inventory lab (INV1, 2026-12-14; awaiting owner, INV1)

Scene `level-inventory` (`levels/inventory.ron`, kit `inventory.kit.ron`, `mw_exterior_bevy` `level/inventory_lab.rs`): a 10 m room,
the player in the middle, a stocked pack (`player_items`) and three items on the floor. The inventory opens with the game's key
(I, pad Y). Panel rows: Add 1,000 items (one of each of the first 1,000 named item records, round-robin across classes), Fill
past capacity (20 of each of the 10 heaviest records; no capacity until INV7), Move to a tight corner (spawn `corner`, 0.7 m
from two walls, facing them: the camera's wide framings are blocked), Back to the middle; readout of stacks and weight.

A level's `player_items` go into the pack in any level (`level/pack.rs`), its `player_worn` on the player at their condition. In the
player's hands the worn gear takes the place of `player_held`; a sparring partner keeps that.

## Brewing room (2.7 A2, 2026-12-22; awaiting owner, AL-1)

Scene `level-alchemy` (`levels/alchemy.ron` + `.kit.ron`): the inventory lab's room without its corner and floor items; the bag holds a mortar,
a worse and a better calcinator and seven ingredients, one of which goes with none of the others. `alchemy.enabled` is on in the scene
and on the panel. Proof: `level/alchemy_lab_tests.rs`.

## Spellmaker's room (2.7 A3, 2026-12-23; awaiting owner, SPM-1)

Scene `level-spellmaking` (`levels/spellmaking.ron` + `.kit.ron`): the brewing room with a spellmaker 3 m in front of the player, who has
5,000 gold and knows a Fire Damage, a Fortify Attribute and a Restore Health spell (`player_known`). `spellmaking.enabled` is on in the
scene and on the panel, `magic.bolt.enabled` in the scene. Proof: `level/spellmaking_lab_tests.rs`.

## Repair room (2.7 RP3, 2026-12-23; awaiting owner, SR-1)

Scene `level-self-repair` (`levels/self-repair.ron` + `.kit.ron`): the brewing room with the player in damaged iron (`player_worn`: sword 40,
cuirass 30, helmet 20, boots 10; guesses) and two hammers in the bag. `self_repair.enabled` is on in the scene and on the panel.
A bag item has no condition in a level, so the damaged pieces are worn. Proof: `level/self_repair_lab_tests.rs`.

## Worn-out gear (BG-395, 2026-12-22; awaiting owner, WR-1)

Scene `level-gear-wear` (`levels/gear-wear.ron` + `.kit.ron`): a 24 m floor, the sparring partner 3 m ahead, the player in iron that is nearly
worn out (`player_worn`: sword 5, tower shield 30, cuirass 3, boots 2, helmet 1; guesses). `mw.rules.item_wear` is on in the scene and on the
panel. It shows breaking and the refusal to put a broken piece on, not the repair: there is no smith. Proof: `level/gear_wear_lab_tests.rs`.

## Forest lab (BW-8, 2026-12-22; awaiting owner, BW-far)

Scene `level-forest` (`levels/forest-lab.ron` + `.kit.ron`): 32 km of hills (`waves`) with a `scatter` of two species (models by record id, `flora_tree_ai_*`: `level/scatter.rs` `resolve_models`), a 900 m clearing and
bare tops above 425 m; cameras `glade`, `ridge`, `clearing`, `skyline`, `wood`, `overview`; the start, `glade`, in a 22 m clearing on a wooded slope. Any level with a `scatter` gets a `CanopyForest` over its
own trees (`level/scatter.rs`), made anew when `bigworld.density_scale` changes; the game never has one. `CanopyPlugin` runs in the game,
off by default. Near trees (`NearTreesPlugin`, also off by default) stand to about 200 m, cards (`TreeImpostorsPlugin`, off by default too) from there to where the far forest is complete. Proof: `level/forest_lab_tests.rs`.

## Fight music level (row 6b, 2026-12-22; awaiting owner, AU-7)

Scene `level-fight-music` (`levels/fight-music.ron` + `.kit.ron`): a 40 m floor, the player with a sword, one guard of the
game's own AI 6 m ahead, `audio.music.battle` and `audio.script.enabled` on. No Rust of its own; the panel's rows are the tunables and three buttons that run
console lines (AU-8). Any kit has such buttons: `action: "console <line>"` (`level/kit.rs` `console_rows`).

## Impact sounds level (row 6a, 2026-12-23; awaiting owner, AU-9)

Scene `level-impact-sounds` (`levels/impact-sounds.ron` + `.kit.ron`): a 20 m floor, a wall, a table with four things to carry and throw,
a wooden and a metal box on a plinth, seven other kinds of things in the pack; `audio.impact.enabled` on. No Rust of its own. A prop
(`dynamic`) may name its `surface` now, as static objects do. Proof: `level/impact_sounds_tests.rs`.

## Upscaler level (upscaler.md U5, 2026-12-25; awaiting owner, UP-1)

Scene `level-upscale` (`levels/upscale-lab.ron` + `.kit.ron`): fences at 5, 16 and 40 m, wires, cables, thin steps, two trees, a runner behind the near
fence, the effect stands at the right; FSR at Quality on. Panel: which upscaler, quality, FSR's sharpening, camera; the kit value `upscaler` (`level/kit.rs`) says
what runs, for any kit. Proof: `level/upscale_lab_tests.rs`.

## Particle level (CHAIN-2b, 2026-12-22; awaiting owner, FX-1)

Scene `level-particles` (`levels/particles.ron` + `.kit.ron`): 26 m floor at dusk, `fx.enabled` on. `level/effects.rs`, for any level with the
word `effects`: a stand with its name for every effect of `FxLibrary` (mods' too), by id; a file saved in `records/fx/` while a dev build runs
adds one at once (the level file itself is not reloaded). Every round each effect follows a new carrier and the old ones go, so rounds that
wait for a shader never pile up over `fx.max_instances`; what is born by the metre goes round a circle for half the round. Panel: on / off,
camera, amount, limits, what runs (`fx-load`). Proof: `level/effects_tests.rs`; more or longer effects than the budget holds fail
`the_shipped_effects_fit_the_games_budget`.

## Wading level (2026-12-25; awaiting owner, WA-48)

Scene `level-wade` (`levels/wade.ron` + `.kit.ron`): one pool over terraces from ankle to chest depth; one person walks, one runs to and fro, the
player starts on the dry deck. Panel: legs splash, who jumps in, ripples, how many drops. Proof that feet in water ask: `mw_environment_bevy` `wading_fx_tests.rs`.

Scene `level-wade-river` (`levels/wade-river.ron` + `.kit.ron`; WA-51): a solved river, wide and slow, then narrow and fast, a person standing in each; the
player starts on the bank. Panel: foam round who stands, from which current, legs splash, ripples. Proof: `level/wade_tests.rs`.

## Fire level (2026-12-24; awaiting owner, FX-2)

Scene `level-fire` (`levels/fire-lab.ron` + `.kit.ron` + `.emitters.ron`): 60 m floor at dusk. `level/burning.rs`, for any level with the word
`standing`: a loaded effect by its name (needs `fx.enabled`), or with `as_model` an emitter of `levels/<name>.emitters.ron` made into a
model's own (`mw_assets::gpu_particles::as_model`), so `mw.particles.gpu` compares the two paths without the game's data. Panel: the switch,
camera, limits, what stands (`burning-load`). Proof: `level/burning_tests.rs`. Rain: a roof, a pool (the level's water 0.1 m below the floor)
and a weather row from drizzle to storm. Any level gets rain by such a row (`action: "weather"`, options by name; `level/weather_pick.rs`).

## Cloth level (2026-12-24; awaiting owner, CLO-1)

Scene `level-cloth-lab` (`levels/cloth-lab.ron` + `.kit.ron`): one row before a low western sun (18:30), `cloth.enabled` on: a flag, a banner, a tent
wall, a sail, a booth with a lamp behind its cloth, and the same flag in a corner whose two walls stand before the wind. Cloths, wind and shelters
are lines of the level file, for any level (superfargoth test-levels.md "Cloth and wind"). Panel: on / off, camera, strength, how many hang; wind
speed, gustiness, direction, back to the level's own. Proof: `level/cloth_tests.rs`.

## Heat haze level (HH-2, 2026-12-25; awaiting owner, HAZE-1)

Scene `level-heat-haze` (`levels/heat-haze.ron` + `.kit.ron`): four plumes before a barred wall, a post before the largest, a 30 m hot slab
seen at a flat angle; `heat.enabled` on. `level/heat.rs`, for any level with the word `heat`: a `HeatSource` at each place. The kinds of hot
air are `records/heat.ron`, live in a dev build. Panel: on / off, camera, strength, speed. Proof: `level/heat_tests.rs`.

## Human level (2026-12-25; awaiting owner, HUM-1)

Scene `level-human` (`levels/human.ron` + `.kit.ron`): three people of the model `made-up` side by side, `character.human.enabled` on.
`level/human.rs`, for any level with the word `humans`: a `Human` at each place. The kit's rows act on the first: `human.shape.<name>`,
`human.face.<name>`; one more slider is one more row. They walk on the spot: `level/human_moves.rs` reads
`human/moves.ron` (Quaternius `Walk_Loop`, `Idle_Loop` on the pack's own skeleton, Git LFS, no install needed). Panel: shown or not, what they do, camera, leg length, weight, jaw, open mouth. Proof: `level/human_tests.rs`.

## Peoples level (2026-12-25; awaiting owner, HUM-3)

Scene `level-human-races` (`levels/human-races.ron` + `.kit.ron`): three persons of each of two made-up peoples (`records/human_lab.ron`), by the
words `race` and `person` of `humans`. Panel: of which people the first is (every loaded `sf.human.race`), who of them, leg length on top, skin in
the light, camera. Proof: `level/human_tests.rs` `the_peoples_of_their_scene_are_there_and_the_panel_picks_among_them`.

## Looks level (2026-12-25; awaiting owner, LOOKS-1)

Scene `level-looks` (`levels/looks.ron` + `.kit.ron`): skin, an ear, eyes and hair in a dark room under a lamp that goes round;
`character.looks.enabled` and `.full` on. `level/body_parts.rs`, for any level with the word `body_parts`: a piece with a look of
`framework/human/looks.ron`, live in a dev build. Panel: on / off, fine detail, camera, lamp. Proof: `level/body_parts_tests.rs`.

## Falling leaves level (2026-12-25; awaiting owner, LEAF-1)

Scene `level-fall-leaves` (`levels/fall-leaves.ron` + `.kit.ron`): a glade on a wooded slope; `sheds` of a `scatter` species names a `sf.fx.shed` record. Panel: on / off,
how many, reach, ceilings, wind, season (`level/season.rs`, any kit's row with the action `season`). Proof: `level/fall_leaves_tests.rs`.

## Night colours and glitter levels (2026-12-26; awaiting owner, NV-1, GLIT-1)

Scene `level-night-colour` (`levels/night-colour.ron` + `.kit.ron`): seven coloured blocks before a wall at 1:00 under two full moons (`--day 168`), three of them again beside a
lamp; `render.night_vision.enabled` on. Scene `level-glitter-lab` (`levels/glitter-lab.ron` + `.kit.ron`): rods and small balls of metal, 2 to 11 pixels wide, at 4, 10 and 25 m and one
ball of 2.4 m, the low sun of 19:00; `render.specular_aa.enabled` on. It needs `Rod` and `Ball`: on the flat-shaded `Cylinder` the filter shows nothing. Proof: `level/look_labs_tests.rs`.

## Sun glare level (2026-12-25; GLARE-1 dropped, the owner kept today's look)

Scene `level-sun-glare` (`levels/sun-glare.ron` + `.kit.ron`): the sun of 19:00 behind a bare tree, on a roof's ridge, between pillars, behind a
wall; `sky.sun_glare.enabled` on. Panel: on / off, the glow round the sun and its strength, camera, strength, reach, time to follow. Proof: `level/sun_glare_tests.rs`.
