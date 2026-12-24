# AI adapter: Morrowind's packages, AI settings, crime and schedules on `sf_ai` / `sf_nav`

Status: **draft (2026-11-08); MA1 (NV4b) and MA3 built (2026-11-18, awaiting owner check AI-2)**. Framework design: `../../../superfargoth/docs/specs/ai.md`
(directives, drives, HTN, tiers) and `../../../superfargoth/docs/specs/nav.md` (navmesh, links, worldspace graph).
Research: `../../../superfargoth/docs/research/npc-ai-2026-11-08.md` §4, §7.2-7.3. Proposed ROADMAP 3.9 / 3.10.
OpenMW source for every port: `gitlab.com/OpenMW/openmw` at **`b8285cc95d19e080fe0532f9f5154b0c3f727735`** (GPL-3.0);
ported code cites file + commit in its module docs, gets a `superfargoth/THIRD_PARTY_NOTICES.md` entry and lives
**only in `mw_*`**.

## Crates

- **`mw_ai`** (exists, Bevy-free, hakari `final-excludes`): `pathgrid`, `wander`, `methods` (`WanderVocabulary`,
  `WanderDriver`, `wander_library`; `PathWalkScaffold` removed in MA3). Gains: `packages` (AI_W/T/E/F/A → directives), `policy` (the OpenMW `StackPolicy`), `settings`
  (Hello/Fight/Flee/Alarm considerations), `awareness` (the `DetectionModel`), `perception` (profile, AI0g),
  `fast_forward`, `schedules` (loader, anchors, quest-safety validator), `nav` (agent classes, area table, pathgrid links, door approach points), and the
  Morrowind HTN method set as data (`bevyrrowind/base/ai/methods/*.ron`).
- **`mw_rpg::crime`** (Bevy-free; crime is a content mechanic): offences, witnesses, bounty, guards, arrest. Not a new
  `mw_crime` crate (decided 2026-11-08, `superfargoth/docs/research/ai-nav-decisions-2026-11-08.md` (h)): OpenMW keeps
  crime beside disposition and persuasion (`mechanicsmanagerimp.cpp`), which `mw_rpg` already holds, with the bounty
  functions. No `sf_ai` dependency: witnesses in, effects out (bounty, Fight, reporters, pursuers, crime fact); the Bevy
  glue pushes *Pursue* and appends the fact. Split out only if it ever needs `sf_ai`/`sf_nav` types.
- **`mw_bake`**: the `NavGeometrySource` over cooked collision (`collision.cook` products), LAND heights and water.
- **Glue**: `mw_walkers_bevy` (owns NPC walkers; installs `sf_ai_bevy` for them), `mw_script` (AI functions),
  `mw_doors_bevy` (door activation rules for the `Traverse` operator).
- **`mw_rules`** (later, never early): classic executors (`AiWander` etc.) and classic combat AI behind the seams.

## Rules or content (ARCHITECTURE §1b)

| Mechanism | Kind | Here |
|---|---|---|
| Package stacking, completion, repeat, `GetAIPackageDone` | content (scripts depend on it) | **port** `aisequence.cpp`, `aipackage.hpp` |
| AI settings Hello/Fight/Flee/Alarm, greeting, aggression, flee rating | content data + rules | **port** `actors.cpp`, `aicombataction.cpp`, `mechanicsmanagerimp.cpp` |
| Crime, witnesses, bounty, guards | content (listed as a content mechanic) | **port** `mechanicsmanagerimp.cpp` |
| Awareness (sneak detection) | content formula | **port** `awarenessCheck` |
| `fastForward` on rest/wait | content | **port** |
| How packages are walked (paths, wander movement, follow spacing) | feel | **modern** on `sf_nav`/`sf_ai` |
| Combat AI | feel | **modern** (combat.md C6); classic `aicombataction.cpp` ratings later in `mw_rules` |
| Schedules | modern addition (owner 2026-11-08) | data pack, `ScheduleRules` seam |

## Navigation (`sf_nav` data)

Rewritten for the nav lane roadmap (`../../../docs/roadmaps/nav.md`, NV0d 2026-11-26); the earlier text and the NV4b
as-built paragraph are in [archive/ai-adapter-history.md](archive/ai-adapter-history.md).

- **Agent classes** (`sf.nav.agent` records, `bevyrrowind/base/records/nav_agents.ron`; nav.md "Data model"): `humanoid`
  only (radius and height from the human capsule at race scale 1.0; every creature uses it too). One more is one more
  record and a bake. A `large` one (creature collision bounds above a size threshold) was baked until 2026-12-23 and no
  actor used it: it comes back as a record when one does. **No `small`** (decisions (a)): no vanilla passage admits only
  small creatures, and a small class would cost ~4× the humanoid bake. MA1 prints the creature-radius histogram per class (a revisit trigger). OpenMW bakes one mesh
  per agent bounds (`components/detournavigator/navigator.hpp`).
- **Areas** (`sf.nav.area`), from OpenMW's `areatype.hpp` (ground, water, door, pathgrid) plus ours: `ground` 1,
  `water` (cost per actor profile, below), `door` 2 (OpenMW's door cost; door leaves excluded from the bake geometry,
  the doorway footprint marked), `door_closed` (set at runtime on those polygons), `path` (pathgrid corridors, slightly
  cheaper so NPCs keep to streets), `hazard` (lava: avoid filter). No vanilla record sets `carves_nav`.
- **Geometry**: exactly the cooked collision the mover uses (`collision.cook`), terrain from LAND, water level per
  worldspace; NIF collision quirks are the bake's (actors-adapter "Static collision"). Source as built: NV4b
  `mw_bake::nav` `MwNavSource` (history file above).
- **Every worldspace has a navmesh; pathgrids are bake input only** (nav roadmap decision 6). Tiles are baked, or a
  missing one is built off the frame and cached (NV10c; owner 2026-11-26: never a stall while playing), so there is no
  runtime pathgrid route. PGRD (`mw_ai::pathgrid`) feeds: off-mesh links only where the navmesh has no connection
  between the endpoints (OpenMW `offmeshconnectionsmanager.hpp`; NV9d), wander hints, door approach points (MA21,
  "Doors and followers"), road chains (route source below).
- **Scaffold `PgrdFallback`** (named, to delete): `mw_walkers_bevy/src/walkers.rs` `drive`, the off-navmesh branch
  calling `mw_ai::methods::WanderDriver::update_fallback` (fliers, swimmers and walkers without a resident tile walk
  PGRD polylines), and `setup_of`'s swimmer `MoverMode::Fly { hover: None }` (fallfix). Removed by **MA12**
  (`docs/roadmaps/ai.md`), after NV13b, NV13c, AI34 and AI35.
- **Movement classes** (CREA flags, in `mw_anim::rig::CreatureMover::from_crea_flags` order, `Flies` first). An
  actor = a class plus an area-cost profile (a per-actor Detour query filter: nothing re-bakes; costs in NV9d):
  - NPCs (every race): ground class by size, `water` ×5: they swim after you, slower (decision 8, owner Q2).
  - `Walks` without `Swims`, and creatures with neither (biped dremora carry only `Biped`): ground class by size,
    `water` excluded: they wait at the shore (owner Q2).
  - `Walks | Swims` (mudcrab): **amphibious = ground class with `water` ×1**, no class swap at the shore (decision 8:
    swimming costs, not links; the swim quad already joins the shore polys).
  - `Swims` without `Walks` (slaughterfish, dreugh): **swimmer** class in the water-body volume (decision 2, NV13c),
    never the navmesh.
  - `Flies` (cliff racer, netch): **flier** class on the clearance field (decision 2, NV13a-b).
  - Levitate active (NPC or creature): class swap to the field; at its end, back to the ground class at the nearest
    poly (decision 2).
- **Water bodies (Morrowind inputs to nav.md "Volumes", NV0b; built in NV13c, costs NV9d).** One flat water plane per
  worldspace: the exterior sea at 0 m (`mw_world::WorldRecords`, `sea_level`), and each interior whose CELL has
  `HAS_WATER` at its WHGT height (`CellEnvironment::water_level`, 0 m when WHGT is absent). Per body the adapter hands:
  the worldspace id, the surface height (m), the extent (the worldspace's nav extent: exterior = the bake's tile extent,
  interior = placement bounds + `INTERIOR_PAD`) and the bed from the same `NavGeometrySource` geometry the tiles bake
  (baked terrain heights + cooked collision), so no second source; a column with neither (open sea past the last
  cell) has no bed (depth rule: NV0b). Vanilla and Morrowind-format mods have no lakes or rivers at their own heights
  (the Odai is the sea), so one body per space; generated worlds' lakes and rivers come from world10x water bodies
  (NV9e, `sf_worldgen`). The navmesh swim quad (OpenMW `getSwimLevel`) stays for ground classes; the volume serves
  swimmers. Dependencies: CELL flags and WHGT, the tiles' terrain and collision products.
- **Route source (NV12c, `mw_bake`, input of `nav.routes`; nav.md "Route graph").** `RouteSource::route_input` gives
  one `RouteInput` for the exterior worldspace (`ids::exterior()`); interiors, "behave like exterior" ones included,
  give none (a straight clique of their exits in `journey`, NV12e).
  1. **Nodes and edges**: every node of every exterior PGRD (`PathGrids`, `CellKey::Exterior`) is `add_node(pos,
     Junction)` (the builder sets Junction/End from degree); every stored connection is one `two_way` edge, kind
     `Path`, `cost_m: None` (polyline length; NV12d measures). One-way connections become two-way (a road walks both
     ways; OpenMW keeps them directed per cell, `pathgrid.cpp` 174-190), counted. Vanilla has no road flag: every
     edge is `Path` in v1 (road LTEX under an edge is a possible later signal).
  2. **Cross-cell joins** (ours: OpenMW builds one `PathgridGraph` per `ESM::Pathgrid`, `apps/openmw/mwmechanics/
     pathgrid.cpp` 174, cached per record in `aipackage.cpp` 320-328, and crosses cells on the navmesh only; read at
     `4e718b500ffee6657db90297d7b8a08a57d439bc`). Each pair of 8-neighbour exterior cells is visited once (offsets
     (1,0), (0,1), (1,1), (1,−1) from the lower `(x, y)`); nodes a in A and b in B get a two-way `Path` edge when each
     is the other's nearest node in the other cell and their 3D distance ≤ `mw.nav.route.join_m`. Distances squared
     in f64; ties: lower `(cell x, cell y, point index)`. No height test: NV12d's Detour walk clears the class bit of
     a join nobody can walk.
  3. **Chains**: the adapter folds nothing; `RouteGraphBuilder::build` turns degree-2 nodes into polyline points and
     keeps junctions, ends, anchors and doors as nodes.
  4. **Settlement anchors**: exterior CELL records with a non-empty name (region-only cells have none), grouped by
     ASCII-lowercased name; tag = that name (`balmora`, `caldera`). One anchor per group: among the group's PGRD nodes
     in the largest component (union-find over the input after joins, by node count; tie: the component with the
     lowest `(x, y, index)` node) touching the group, the node nearest (XZ) the mean of the group's cell centres; ties
     lower `(x, y, index)`. That node goes in as `Anchor(tag)` instead of `Junction`. A group with no node: no anchor,
     counted.
  5. **Door ends**: each end of a `DoorLink` (`WorldRecords::door_links`) in the exterior is `add_door(link.id(), side,
     approach)` with MA21's approach (PGRD node of the arrival's square + 8 neighbours, not behind the door plane, ≤
     `mw.nav.door_approach_m`, else the arrival). NV12c moves `approach_point` (with the yaw of
     `mw_doors_bevy::arrival_rotation`) from `mw_exterior_bevy/src/nav_links.rs` into Bevy-free `mw_ai::nav` (new module, no new dependency: `glam`, `sf_world`, `mw_world` are there); the bake
     and MA21 call that one function, so door nodes equal `WorldGraph` approaches bit for bit. Node id = `RouteNodeId`
     over (`LinkId`, side) (nav.md), the key NV12e joins on; the builder connects doors (`door_connect_m`). The bake's
     own approach (`mw.nav.links`, ≤ 6 m from the door volume's floor centre, NV4b) has no reader (`nav.coarse` is gone) and goes
     with it in NV12d.
  6. **No island filter**: small components are real places (camps, shrines, islets) and carry door nodes; queries
     answer `Unreachable` or `NoJoin`. The measurement prints a component-size histogram (revisit trigger).
  7. **Dynamic dependencies**: every exterior PGRD, every CELL record (names, door references, destinations), plan
     params `mw.nav.route.join_m` and `mw.nav.door_approach_m`; a mod editing any of them re-bakes the exterior. A
     live change of `door_approach_m` moves `WorldGraph` approaches only until the next bake (ids stay).
  8. **Determinism**: the builder is order-free; adapter choices break ties by `(cell x, cell y, point index)` and
     `LinkId`, never by record iteration order.
  - **Tunable**: `mw.nav.route.join_m` 20 m (0-117, one cell; Guess; bake). Reused: `mw.nav.door_approach_m` (MA21).
  - **Tests (NV12c, exact, synthetic records, `simplify_m` 0)**: two cells (0,0)/(1,0), one 3-node line each ending
    4 m from the shared border: one join, one edge, exact node/point counts; gap of `join_m` + 0.01 m: two components
    (`Unreachable`); mutual nearest (one node in A, two in B at 3 and 5 m: only 3 m joins; equal: lower index);
    diagonal (1,1) join; Y-shaped PGRD folds to 1 Junction + 3 End, 3 edges; a one-way connection is two-way and
    counted; anchor on the node nearest the group's centre, a nearer node in a smaller component skipped, tie by
    index, unnamed cell none, named cell without PGRD counted, `anchor("testtown")` found; door node position ==
    `mw_ai::nav::approach_point` (behind-plane node ignored, none within 4 m → arrival), id == `RouteNodeId` of
    (`LinkId`, side), interior end adds nothing, MA21's `nav_links` tests unchanged; interior and behave-like-exterior
    PGRDs ignored; shuffled record order → identical postcard bytes.
  - **Measurement** (`#[ignore = "measurement: ..."]`, real install): nodes, edges, points in and out vs nav.md
    "Budgets" (Vvardenfell ≤ 5k nodes, 6k edges, 60k points, ≤ 1.5 MiB), joins, one-way count, anchors (groups
    without one), door nodes (pathgrid vs arrival; joined vs isolated), component histogram, bake ms; asserts the
    Balmora → Caldera anchor route is `RouteKind::Graph`, not `Direct`.
  - **As built (NV12c2, 2026-11-26):** `mw_bake::nav::routes` (`MwRouteSource`, `exterior_route_input`, `bake_routes`
    called from `bake_nav`, `NavReport::routes`). The input is built once from the records; its postcard bytes plus
    both tunables are plan params (rule 7, as `mw.nav.cell`), `route_input` reads nothing. `mw_ai::nav` holds
    `approach_point` + `DOOR_APPROACH_M` (+ `sf_tunables` dep on mw_ai and mw_bake); door ends dedup by (`LinkId`, side).
- **Reuse check**: Bevy has no navigation (nav roadmap decision 1); no crate builds road graphs from waypoint grids;
  `mw_ai::pathgrid` (PGRD → `petgraph`, exists) reads, `sf_nav::route_graph` (NV12a) merges, folds and simplifies.
  OpenMW is the behaviour reference above (per-cell graphs, pathgrid off-mesh links), not a design to copy.

## Packages → directives

Records' AI_W/AI_T/AI_E/AI_F/AI_A (with CNDT cells) and the MWScript functions push the same directives.

| Morrowind | Directive | Modern execution | Completion (ported) |
|---|---|---|---|
| `AI_W` / `AIWander d, h, t, idles` | `StayNear { home, radius: d }` + idle table | slot activities when present, else pathgrid-node wander + Idle2-9 chances × `fIdleChanceMultiplier` (today's `mw_ai::wander` rules); `t` (time of day) stays inert as in OpenMW | `h` game hours; repeat |
| `AI_T` / `AITravel x y z` | `GoTo(Location)` | `WorldGraph` + nav, `Traverse` through doors | within tolerance (`aitravel.cpp`) |
| `AI_E` / `AIEscort(Cell)` | `Escort { who, to }` | lead; wait when the escorted falls behind; resume | arrival or duration (`aiescort.cpp`) |
| `AI_F` / `AIFollow(Cell)` | `Follow(who)` (`PlayerId` resolved to `PlayerKey`) | spacing at distance (as built: `sf_people_bevy/src/follow.rs`), through doors (`followTargetThroughDoors`, as built: `mw_walkers_bevy/src/follow_doors.rs`) | duration, or near the end point: in the named cell, outside when none is named (`aifollow.cpp`); a script's end point lives in `FollowEnds` and saves as `mw/follow_ends` v1 |
| `AI_A` / `AIActivate obj` | `Use(PlacementId)` | approach (slot if any), fire activation | activated (`aiactivate.cpp`) |
| `StartCombat` / Fight | *Combat* drive target (as built: `AiHostilities` entry, `mw_walkers_bevy/src/script_fights.rs`) | C6 operators | `StopCombat`, death, target lost |
| Pursue (guards), AvoidDoor, Face, Cast, Breathe | operators or drives (`aipursue.cpp`, `aiavoiddoor.cpp`, `aiface.cpp`, `aicast.cpp`, `aibreathe.cpp`) | modern | as OpenMW |

AI_E/AI_F framework side (slots, catch-up, commands, Classic `FollowRules` with `commandable: false`): [followers.md](../../../superfargoth/docs/specs/followers.md).

As built (MA2a, 2026-11-26): `mw_ai::packages::directives(&[AiPackage], &PackageCtx) -> PackageDirectives`
(`RecordDirective { index, spec, extra }` in record order + `skipped` with reasons). `PackageCtx` = origin record id,
spawn `home`, a `PackageResolver` (actor, placement). AI_W -> `StayNear` (idle table in `PackageExtra`, from
`Wander::from_package`), AI_T -> `GoTo`, AI_E -> `Escort`, AI_F -> `Follow` (+ `FollowUntil` end point), AI_A -> `Use`;
coordinates via `mw_world::convert::world_pos`, a CNDT cell -> `mw_world::ids::interior`. OpenMW @ 5f3aafb: record
packages are priority 0 (`aipackage.hpp:39`, `typedaipackage.hpp:16-19`), repeat from the flag (`aisequence.cpp`
`fill` 492-534); a positive duration (game hours, int16) -> `Limit::For`, zero or negative = none (`aiwander.cpp` 160,
378; `aiescort.cpp` 82-90; `aifollow.cpp` 159-171). An escort with FLT_MAX coordinates is skipped (`NoDestination`;
OpenMW ends it once in range); a no-destination follow runs until its duration ends.

**Stack policy** (`mw_ai::policy`): `AiSequence::stack` (`aisequence.cpp` 386) inserts by `getPriority()`, honours
`shouldCancelPreviousAi`/`canCancel`, sends repeating packages back to the end, keeps the combat/pursue counters;
`execute` (249) and the `Options` in `aipackage.hpp` (priority, repeat, canCancel, sideWithTarget,
followTargetThroughDoors, alwaysActive) map to `Directive` fields and `ParamBag`. `mDone` → `Directive::done`.

As built (MA2b, 2026-11-26): `mw_ai::MorrowindPolicy` (`policy.rs`), `options(&DirectiveKind) -> Options` (OpenMW
`aipackage.hpp` 37-46 + each package's `makeDefaultOptions` @ 5f3aafb). Priority comes from the kind as in OpenMW
(combat 1, packages 0), so `DirectiveSpec::priority` is ignored. `stack` (386-477): an actual package (wander, travel,
escort, follow, activate) first cancels every `Fight` (`stopCombat`), then `shouldCancelPreviousAi` cancels what
`canCancel`; insert before the first entry of lower or equal priority (newest on top among equals, no source rank).
Record pushes (`fill` 492-534) append in order and cancel nothing. `execute` 346-366: a finished repeating actual
package goes to the bottom (a `Limit::For` running out counts as finished; cancelled never returns). Not expressible
yet (no kinds or one actor's stack only): Pursue/Cast/Face/AvoidDoor/Breathe/InternalTravel, the return-travel push
under combat (408-430: our wander resumes below the fight instead), Cast replacing Cast, follow/escort ending allies'
fights, follow resetting packages below (MA2d executor), combat target rotation (Combat drive), combat counters.

As built (MA2d1, 2026-11-26): `mw_walkers_bevy/src/directives.rs` `seed_directives` (Update, after `attach`, on
`Added<AiActor>`): base record (same levelled pick as `setup_of`), home = `ActorSpace` + spawn feet, packages pushed in
record order through `MorrowindPolicy`; a stack already in `AiDirectives` (save, earlier spawn) is never replaced;
every actor gets one (empty = seeded, no packages). Resolver: `actor(id)` = lowest spawned placement of that base;
the player and AI_A objects resolve to `None` (skipped, `info!` count per batch; no retry) -> MA2d3. Extras
(`AiPackageExtras`, wander idles, follow end) re-mapped by kind order for kept stacks. Clock: `sf_sky_bevy::GameClock`.
As built (MA2d3, 2026-11-26): `player` = `ActorKey::player(HOST_KEY)` (`sf_ids`: tag `sfplayer` in the high 64 bits, PlayerKey in the low 64; placement hashes land there with p = 2^-64); AI_A = lowest R0 placement of the record in `PlacedObjects` (index of the content's AI_A targets, kept by `PlacedObjectsHook` on activate/deactivate, enabled only); an unresolved AI_E/AI_F/AI_A waits in `PendingPackages` (by actor, not saved) and `retry_pending` (on `Added<CharacterPlacement>` or `PlacedObjects` change) inserts it before the first directive of a later record package, through `Renewing`. Script pushes still resolve without `PlacedObjects`.

**MWScript** (`mw_script/src/functions.txt`: "AI, combat" block, `Get/Set/Mod{$AISTATS}` 188-190, `GetLineOfSight`
90; "later" or "stub" today): `AIWander`, `AITravel`, `AIEscort(Cell)`, `AIFollow(Cell)`, `AIActivate` push
directives; `GetAIPackageDone`, `GetCurrentAIPackage` read the stack (MA2); `StartCombat`/`StopCombat` (as built 2026-12-22: `GameOp::Fight` -> `ScriptFight`), `GetTarget`,
`GetAttacked`, `Face` (MA2/MA10); `GetDetected` (awareness) and `GetLineOfSight` (perception via `portal_query`)
(MA5); `Get/Set/ModHello|Fight|Flee|Alarm` on the sheet (MA4; as built MA4b 2026-11-26: Get = modified, Set/Mod write
this actor's base only, not the record as OpenMW's `setBaseAISetting` does; a negative base reads 0;
as built 2026-12-22: the on-sight check reads the modified Fight, NPC or creature: `fight_disposition.rs` -> `FightSetting`); crime's `PayFine`, `PayFineThief`, `GoToJail` (crime-adapter A3; MA6 only routes guards).

As built (MA2d2, 2026-11-26): `sf_people_bevy/src/directive_drive.rs` `drive_directives` (the game fills `Routines` in `mw_walkers_bevy/src/directive_drive.rs`) (FixedUpdate, after
`ReactionSystems::React`, before `walkers::drive` and `NavSystems::Corridor`): `advance(now, &MorrowindPolicy)` on
`GameClock`, then the serving directive. `walkers::drive` skips while any part has the pose (`WalkerBody::moved`);
a reaction keeps priority (the stack still advances; a GoTo restarts from where the reaction left the actor).
StayNear copies home/radius/idles into the walker planner only when they differ (record-seeded wander untouched).
GoTo walks an `OpRunner` `MoveTo` over the corridor and finishes on arrival or on OpenMW's end rule (planar distance
minus half height within max(64 units, speed x dt) for 2 s; `aitravel.cpp` 101-123 @ 5f3aafb); beyond 7168 units it
stands (`isWithinMaxRange` 23-29). Tunables `ai.travel.{end_tolerance_m, finish_s, max_range_m}` (OpenMW) +
`retry_s` (Guess 2 s). Follow/Escort/Use/Fight/Custom, GoTo into another worldspace or off the navmesh: routine as
today (debug log). Gaps -> MA2d4.

As built (MA2d4, 2026-11-26): StayNear home = actor position at the directive's first serve with no reaction owning
(OpenMW `aiwander.cpp` 293-297 `mInitialActorPosition`), in `DirectiveDrive` by id, not saved (re-taken on the first
serve after load/respawn); `directives::Renewing` (MorrowindPolicy + renewal ids) moves extras + home to a repeat's new
id; `WanderDriver` keeps no AI_W timer (the stack's `Limit` is the one count); a StayNear on an actor
without `Walker` gets `walkers::new_walker` (not one a level scripts, `walkers::Scripted`); an empty stack makes the walker stand (`DirectiveDrive::stands`,
`aisequence.cpp` 264-268).

As built (posts, 2026-12-08): an `AI_W` of distance 0 runs the same wander as any other, as OpenMW's does (`aiwander.cpp` @
5f3aafb: 587 no idle and no distance never moves on to a walk, 308-335 and 886 no positions to walk to; the idle rolls run). Before,
those actors got no `Walker`: no idles, gestures or errands. `Avoider::holds` (orca.md) keeps it on its spot.

- **Which place** (`mw_walkers_bevy/src/post.rs`, one definition for the drive and tier 0): the `StayNear` radius 0 directive's own saved
  `home`, for a `Schedule` source and for a record `AI_W` before any package that goes somewhere (`PackageExtra::Post`). Its yaw is the
  placement's, from the content (`mw_ai::placed::PlacedActors`, built at load), so nothing more is saved; a placement the content does not
  hold (a test level's) has the pose its body came in with. Kept where the actor stands at first serve, as above: a script's `AIWander 0`,
  and an `AI_W` reached after an `AI_T` (its directive's `home` is the `AI_T`'s destination, so tier 0 keeps it there too).
- **Back to it**: it walks (`WanderPlanner::to_post`) from more than `mw.ai.wander.post_m` (0.5 m, Guess) off, then turns to the yaw; turned
  on the spot by a gesture, a greeting or a talk it turns back as soon as no part has the pose (`WanderDriver::turn_back`, navmesh and
  pathgrid). Not while it is in a talk (`Pin::Dialogue`), nor while it looks at the player and would turn its back to them
  (`post::attend`: the head tracking's rule on the tick's poses).
- **Where we differ**: OpenMW walks an actor back after combat, pursuit and casting only (`aisequence.cpp` 408-430 @ 5f3aafb: an
  `AiInternalTravel` under the new package, to where the actor stood or was walking to, `aiwander.cpp` 367-373), and never turns it back.
  Whatever else moved it (a shove, a package that ended), it stays there. Ours goes back from anything, since errands and activities take it
  away far more often; there is no Classic switch.
- Known limits: the post of a script's `AIWander 0` and of an `AI_W` after an `AI_T` is taken again after a load or a respawn. When scripts
  get `Position` / `SetAngle`, what they set must become the post.

As built (MA2c1, 2026-11-26): `mw_script::aifn` (`AiFn`, `AiCall` Wander/Travel/Escort/Follow/PackageDone/
CurrentPackage, OpenMW type ids), `Host::ai(target, &AiCall) -> Option<f64>` (`None` = unhandled), rows live.
`mw_rpg::script_ai`: `GameOp::Ai { target, push: AiPush }`, `AiPush::package()` rebuilds the exact `tes3` record
struct so the host maps it with `mw_ai::packages::directive` (+ `DirectiveSource::Script`): mw_rpg doesn't depend on
mw_ai (the spec needs world data: escorted key, worldspace, home). Reads through `MwAi` (`NoAi`: done 0, current -1);
reads ignore the run's own pushes (OpenMW `getLastRunTypeId`). OpenMW `aiextensions.cpp` @ 5f3aafb: any optional arg
makes travel/escort/follow repeat; escort hours truncated, follow hours float (kept in `AiPush::Follow.hours`);
AIWander drops the first optional (Idle chance), Idle2-9 clamped 0-255, next = reset; pushes on the player or an
item do nothing; AIEscortCell with an empty cell does nothing. The game host applies pushes in MA2c2.

As built (MA2c2, 2026-11-26): every script kind goes through `Rpg::apply` (`mw_rpg_bevy/src/dialogue.rs`): target ->
actor key, queued `ScriptAiPush { actor, package }`, sent as a message by `send_ai_pushes` (Update). The walker side
(`mw_walkers_bevy/src/script_ai.rs`) `apply_script_pushes` (FixedUpdate, before `drive_directives`) maps with
`mw_ai::packages::directive` (home = current position/worldspace, spawn resolver `SpawnedActors::of`), Script source,
pushes through `MorrowindPolicy`. Reads: `drive_directives` records each stack's served package before advancing;
`record_runs` keeps `AiRuns` (OpenMW `aisequence.cpp` 258-372: empty stack -> last none, done kept; a served actual
package becomes last; done true when it finishes/expires that tick; cancel never sets done; Fight/Custom leave last
alone); `sync_ai_runs` copies it into the RPG host; `impl MwAi for View`. Fixed: `mw_script` `Scoped` host
(`instances.rs`) didn't forward `ai()` (global/local scripts pushed nothing). `mw_rpg_bevy` now depends on
`mw_walkers_bevy` directly (already reachable through `mw_scripts_bevy`). Gaps -> MA2c3, MA2d4.

As built (MA2c3a, 2026-11-27): `clear_dead_runs` (FixedUpdate, after `drive_directives`) clears the last package of an
actor whose root just got `Dead`, so `GetCurrentAIPackage` reads -1 (OpenMW `OpGetCurrentAIPackage` :403-422; ours from
the death, OpenMW once the death animation finished); `GetAIPackageDone` keeps its value (:181-195, no death test). A push
to a bodiless tier-0 actor (key in `AiLogical`, no entity) lands on its stored stack, home = the state's `pos`, origin =
its record directives' origin, and wakes the state; its later body serves it (the stored stack wins over the seed). Gap:
a bodiless push keeps no extras (a script wander's idles), as any script directive across a respawn.

As built (MA2c3b, 2026-11-27): section `mw/ai_runs` v1 (`mw_saves_bevy` `AiRunsSave`, its own `SavedPackage` enum)
saves `AiRuns` as OpenMW saves `mDone` / `mLastAiPackage`: placement-id keys only (entity bits dropped, as `mw/rpg`),
default runs left out, no section written when empty; load replaces the runs (a save without it loads none). A done
flag on an emptied stack now survives a load. `mw_saves_bevy` depends on `mw_walkers_bevy` (already in its closure).

## AI settings (stats + considerations)

Hello, Fight, Flee, Alarm (`aisetting.hpp`) are magnitude stats on the sheet (`sf_stats`, stats-adapter naming),
initialised from the NPC/creature AIDT. As built (MA4a, 2026-11-26): `mw_stats` defs `hello`/`fight`/`flee`/`alarm`
(indices 140-143, `MwIdx::ai_settings`, appended after the magnitudes), AIDT read unsigned, floor 0 and no cap (OpenMW
`stat.cpp` 22-28: Hello is a distance and may pass 100). As built (MA4e, 2026-11-26): persuasion reads the speaker's
*base* Flee/Fight from its sheet (`mw_rpg::persuasion_input`; OpenMW @ 5f3aafb `mechanicsmanagerimp.cpp` 664-669/705-710
`getBase`), so script `Set/ModFight` reach it, and writes the clamped 0..=100 nudge back as `SetBase` (`persuasion_ai_ops`,
a `StatCommand` on the speaker); the unsaved `ai_settings` overlay and `Actor.ai` are gone. Considerations in `mw_ai::settings`:
- **Greeting** (React drive): every 0.25 s, target within `Hello × iGreetDistanceMultiplier`, LOS and awareness
  (`actors.cpp` `updateGreetingState` 481-560); turn, look-at, Greeting bark from dialogue.
  As built (MA4c1, 2026-11-26): `mw_ai::settings::greeting_step(&mut GreetState, &GreetInput, &GreetGmst) ->
  GreetAction { say_hello, play_idle2, hold_still, turn_to }` (OpenMW @ 5f3aafb `actors.cpp` `updateGreetingState`
  500-596, `turnActorToFacePlayer` 598-619, the shared 0.25 s `HelloTimer` 241/1556/1674/1706; `steering.cpp` 16-43
  5-degree check only). Combat, swimming or a package other than Wander/Travel/none clears the state every frame; the
  count rises only on full updates (LOS, awareness (caller rolls), live player, not hidden, not paralysed); at 2 it says
  hello (or Done with no line), faces the player `iGreetDuration / 0.25` updates, then Done; re-arms at
  `fGreetDistanceReset`. Kept quirk: the count never decays out of range. GMSTs `iGreetDistanceMultiplier` 6,
  `iGreetDuration` 4, `fGreetDistanceReset` 512 (confirmed). `greet_geometry` converts to game units + heading.
- **Aggression** (Combat drive): `engageCombat` and `isAggressive` (Fight + disposition + `getFightDistanceBias`;
  `actors.cpp` 618-760, `mechanicsmanagerimp.cpp` 1429); allies side with allies.
  As built (MA4d, 2026-11-26): `mw_ai::settings` `fight_rating`/`is_aggressive` (OpenMW @ 5f3aafb `combat.cpp`:
  `getFightTerm` 556-565 = Fight + trunc(distance bias + disposition bias); disposition `(50 - disp) x fFightDispMult`
  (creature observers 50) 567-575; distance `iFightDistanceBase - fFightDistanceMultiplier x d`, `getAggroDistance`
  ignores height for swimmers/flyers 577-603; `isAggressive` 623-647: in combat = true, immobile/calmed = false,
  `iWerewolfFightMod` vs a known werewolf, aggressive at >= 100). GMSTs via `FightGmst::from_db` (vanilla fallbacks 20,
  0.005, 0.2; `iWerewolfFightMod` is a Bloodmoon GMST, fallback 100 unverified). `engages_on_sight` + `EngageGates` =
  the aggression branch of `actors.cpp` `engageCombat` (dead, hidden/unreachable, player followers, LOS + awareness);
  ally-siding, guards and processing range are the caller's.
- **Flee** (Flee drive): `vanillaRateFlee` (`aicombataction.cpp` 457-488 @ 5f3aafb), `updateFleeing` (`aicombat.cpp` 378-482),
  intimidation raising Flee (`mechanicsmanagerimp.cpp` 664-708). The rating is ported; flee movement is modern (nav
  `Goal::Away`, toward allies or a door).
  As built (MA4f, 2026-11-26): `mw_ai::settings` `flee_rating` (`vanillaRateFlee`: Flee >= 100 returns Flee; else
  `(1 - health ratio) x fAIFleeHealthMult + Flee x fAIFleeFleeMult`, werewolf `iWereWolfFleeMod` below
  `iWereWolfLevelToAttack`, + the Fight distance bias when non-zero), `wants_to_flee` (`makeFleeDecision` 490-503:
  under 100 counts 0), `flee_step` (flee half of `AiCombat::execute`/`attack`, 139-353: 3 s `ActionFlee` cooldown,
  start/keep/stop/end combat, immobile/paralysed gates), `flee_run_step` (`updateFleeing` modes, 378-482). GMSTs
  confirmed in `defaultgmsts.cpp`: 7.0, 0.3, 20, 100, 3000. Vanilla never flees below Flee 100 (best case 56.7): this
  is the Classic rule; the modern response (flee by temperament and danger) is AI49. Intimidation already lives in
  `mw_rpg::persuasion`.
  Wired 2026-12-22 (`mw_walkers_bevy/src/flee_rating.rs`): whoever has no temperament (creatures, a class without a row,
  all of Classic) and is hostile to someone runs once the rating reaches 100 (`sf_ai_bevy::flight`), only with `ai.flight.enabled` (off by default). Health is the sheet's,
  Flee the sheet's modified value (`mw_rpg_bevy` `fight_disposition.rs`), the record's without a sheet; the best action's rating counts as 0 (fists).
- **Temperament** (AI49, Modern; `superfargoth/docs/specs/ai.md` "Temperament"): every class of the shipped content
  has an `sf.ai.temperament_of` row `class:<class>` (`bevyrrowind/base/records/temperaments.ron`): fight for guards,
  Ordinators, Armigers and combat classes (and their service variants), test for rogues, thieves, agents, acrobats,
  smugglers, monks, hunters and Dreamers, flee for savants, bards, pilgrims, healers, priests, alchemists, enchanters,
  wise women, freeze for paupers and slaves, confront for the rest (merchants, nobles, casters, townsfolk). An
  `npc:<record id>` row overrides one NPC. `mw.rules.ai.temperament` off (Classic) picks none.
- **Awareness** (`DetectionModel`): `awarenessCheck` (`mechanicsmanagerimp.cpp` 1603) with its sneak, attribute,
  fatigue, chameleon/invisibility and facing terms; light enters only through `VisibilityFactors` (AI8d, crime LW0b), never inside MA5.
  **As built (MA5, 2026-12-01):** `mw_ai::awareness` (OpenMW `ca5e2576`, `mechanicsmanagerimp.cpp` 1603-1674 and
  `creaturestats.cpp` 39-53 read from source): `AwarenessGmst::from_db` (fallbacks = OpenCS `defaultgmsts.cpp`; the
  install's Morrowind.esm reads the same: `fSneakSkillMult` 1, `fSneakBootMult` -1, distance 0.5 + 0.002/unit, view
  1.5 / 0.5), `target_term` (x, the Meter's concealment), `observer_term` (y; 0 without a facing; behind = more than
  90 degrees), `classic_concealment` (x - y), `awareness_check(roll)` (dead or disabled never). Pure: the Classic
  preset's `AiDetectionRules` wiring (observer stats from crime's views) is a later row.
- **Perception profile** (`mw_ai::perception`, AI0g; ai.md "Perception profile"): presets and state records in
  `bevyrrowind/base/ai/perception.ron`, curves as `mw.perception.*` tunables (source `Guess` unless OpenMW gives the
  number; OpenMW lines below checked on a local checkout at `4e718b50`, `awarenessCheck` at 1603 as at `b8285cc9`).
  Split for **Meter**: `awarenessCheck`'s observer half becomes the profile, its target half (sneak term, chameleon,
  invisibility) stays in `DetectionRules::concealment`, its facing test is `f_cone`.
  - *Stats:* `obs = Sneak + 0.2 Agility + 0.1 Luck - Blind` (OpenMW `obsTerm`, `mechanicsmanagerimp.cpp` 1651;
    creatures use the record's Stealth skill, `creature.cpp` `getSkill` 725-732); `x = obs / obs_ref`; `sight_gain` and
    `hearing` = `clamp(1 + slope × (x - 1), mul_min, mul_max)` with `sight_slope` / `hearing_slope`. Willpower →
    `search_ttl` (`willpower_slope`), Intelligence → `search_error` (`1 - int_slope × (Int / attr_ref - 1)`), same clamp.
    Refilled when a term moves by ≥ `refill_step` (Blind on and off included).
  - *Traits* (preset rows by race, creature type, or id): Khajiit `darkness` 0.5 (their Eye of Night power; vanilla
    Night Eye only brightens the player's view, so the NPC trait is a modern reading); undead `darkness` 0.3, daedra 0.5;
    beasts (CREA type Creature) `hearing` 1.3, `sight_cone` 1.2; Argonians none (water breathing is not perception). All
    `Guess`; a mod row can make a blind creature (`sight_gain` 0).
  - *States:* **tired** (condition): `sight_gain` × OpenMW's fatigue term `fFatigueBase - fFatigueMult × (1 - fatigue /
    max)` (`creaturestats.cpp` 39-53, applied to `obsTerm` as OpenMW does), re-pushed per `refill_step` of the fraction.
    **drunk** (timed): while an active effect sourced from an item in the `alcohol` list (sujamma, flin, greef, mazte,
    shein, skooma, moon sugar) lasts, or `drunk_s` from a tavern drink activity (MA8): `sight_gain` 0.7, `alertness` 0.7,
    `decay` 1.3, `search_error` 1.5. **injured** (condition, health fraction < `injured_below`): `sight_gain` 0.85,
    `search_ttl` 0.6. **fleeing** (condition, while MA4's Flee holds): `sight_cone` 0.7, `hearing` 1.2, `search_ttl` 0.
    **on duty** (condition, guard class as OpenMW's crime code `isClass(victim, "guard")`, 1193, while awake and not
    off-shift in MA8): `alertness` 1.2, `decay` 0.7, `search_ttl` 1.5. State numbers live in the records (data, `Guess`).
  - **Classic** (MA5): the roll already holds `obsTerm`, Blind and the observer fatigue term, so the stat part, `tired`
    and every sight field (`sight_*`, `darkness`, `alertness` on sight) of profile and states are not applied: MA5
    stays exact vs the formula, and drunk, injured, fleeing and on duty have no vanilla number to bend its odds with.
    Their hearing, decay and search fields still apply, since Classic keeps the framework meter there (vanilla has no
    hearing or search rule).
  - Tunables (`mw.perception.*`, net `Gameplay`): `obs_ref` 30 (≈ a commoner: Sneak 15, Agility 40, Luck 40), `attr_ref`
    50, `sight_slope` 0.5, `hearing_slope` 0.3, `willpower_slope` 0.5, `int_slope` 0.4, `mul_min` / `mul_max` 0.5 / 2,
    `refill_step` 0.1 (fraction of the term), `injured_below` 0.5, `drunk_s` 300.

## Reactions (MWR1a)

- **Rows**: Morrowind's answers to the framework's concern kinds are base-mod overrides of `sf.ai.concern_rule`
  (`bevyrrowind/base/records/reactions.ron`, applied after `sf_ai`'s concerns.ron). Morrowind records no households or
  employers (the hook answers owner, guard, faction, stranger) and a faction owns property as often as a person
  (`CNAM`); a faction-owned ref is owned only against actors outside the faction or below its rank (OpenMW
  mechanicsmanagerimp.cpp `isAllowedToUse`, 80-105 @ b6bd7832), so members are its household: the faction relation
  takes the framework's kin rows (trespass Confront/Investigate, darkened Tidy, harm unknown Investigate, nuisance and
  loitering Glance); harm a member saw stays Report. Everything else is the framework's.
- **Classic**: `mw.rules.ai.reactions` (bool, on; `mw_walkers_bevy::reactions`) off loads empty concern tables: no
  change or actor state raises a concern, nothing on the board is answered. Vanilla NPCs answer crimes only (crime's
  rules); a high-Alarm witness's "intruder" line on trespass (OpenMW `reportCrime`) is crime's and AI30's.
- *As built MWR1a (2026-12-01):* boot (`walkers::add`) and the live reload (`mw_exterior_bevy::ai_concerns`) both
  load through `reactions::load`, which keeps the db so flipping the switch rebuilds from the latest records.
- *As built MWR1c (2026-12-01):* the same file overrides `sf.ai.concern_kind` `crowding` and `tailing` to say
  `bark.greet` (Morrowind's Hello lines are the "what do you want?" at someone close; the generic `bark.notice` has no
  vanilla line, so these barks were silent). Pressed stages confront silently; `weapon_drawn` keeps the generic concept.

## Crime, witnesses, guards (`mw_crime`; this section is the AI side only, the law is crime-adapter's)

- `commitCrime` → `reportCrime` (`mechanicsmanagerimp.cpp` 1137-1450): offence kinds (trespass, pickpocket, theft,
  assault, murder, werewolf); witnesses = the framework's event-time witness query over every simulated actor within
  `fAlarmRadius` with LOS + awareness, through open seamless doors via `portal_query` (no per-package hacks).
- Bounty is added when the witness's report is delivered to a guard (crime-adapter `reportCrime` "At delivery"), never
  at sight; GMSTs in stats-adapter ("Factions, reputation, bounty"); Fight raised by
  `iFightTrespass/Pickpocket/Attack/Killing`; Alarm decides who reports; **guards** (`Alarm ≥ 100` and class Guard)
  get a *Pursue* directive (OpenMW `AiPursue`), across doors; arrest dialogue on contact (pay, jail, resist);
  `iCrimeThreshold`, faction expulsion.
- Crime records are world facts in the `sf_ai` fact store (per faction, with witnesses), so they save once.

## Fast-forward (rest, wait)

`fastForward` (`aipackage.hpp` 89, `actors.cpp` `fastForwardAi` 2413): wanderers to a random pathgrid point within
their radius, travellers to their destination. Implemented as the adapter half of `sf_ai::fast_forward`, also used by
tier-0 actors when a player rests.

As built (MA7a, `mw_ai/src/fast_forward.rs`, port of `aiwander.cpp` :770-922 at `b8285cc9`): `allowed_positions(graph,
spawn, distance_m)` = `fillAllowedPositions` in metres (nodes within the distance of the spawn and in the strongly
connected component of the node nearest it; one such node adds the spawn and a point `min(max(d/2, 128 units), edge)`
along each of its edges; the position closest to the spawn removed). `MorrowindFastForward` (`FastForwardRules`;
seams: `Arc<PathGrids>`, occupancy `Fn(&Location, r_m)`, `is_water_only`, a seed) acts only on a `StayNear` top with
radius > 0 that the state serves, in its home worldspace: one roll seeded `seed ^ key ^ span end ms`; occupied within 60
units: OpenMW's neighbour nudge (5/15/30 %, not reset between neighbours); placed as a `Wait`er at the span end (route
cleared, `until` rebuilt by a `step` at the same instant). Divergences: no `mRemainingDuration--` (`Limit::For`), one
roll per span (OpenMW: per waited hour), no `z += 60` / ground snap (promotion snaps), water-only and unconscious /
paralysed actors not moved (seam; caller, MA7b), travellers not teleported (tier 0 walked the `GoTo`). Gap:
`WanderPlanner`'s allowed set differs (no connectivity, no closest removal, no single-node extension).

As built (MA7b, `OpenMW` `Actors::fastForwardAi` 2413 at `b8285cc9`): `advance_sky` (`mw_rpg_bevy` services) records each
clock skip in `sf_ai_bevy::AiTimeSkips` (merged spans; a resource, since a frame may run no fixed tick). Next tick
(`mw_walkers_bevy/src/logical.rs`): Enter demotes every awake body with a stack, not dead, held (knocked down) or
paralysed (`paralyze` > 0), at the span start; Step runs `AiTierZero::fast_forward` (whole store, not only due states)
with `MorrowindFastForward` plus live occupancy (every state, other bodies, the player; each actor's entry moved as it
is placed); Promote is `promote_dark` (no views, retries cleared, no per-tick cap). Gaps: water-only = a body moving as
a pure swimmer (bodiless: never); tier 0 does not know paralysis (a dormant paralysed actor still crosses the span).

## Schedules for vanilla NPCs (owner 2026-11-08, modern addition)

Checked 2026-11-29 (MA8-S) against today's code: AI11a-f built the framework (`sf_ai/src/schedule.rs`: `ScheduleDef`,
`resolve`, `ScheduleRules`, `reconcile`, `ScheduledEnv`; `AiSchedules` inserted by the game; `MorrowindPolicy` stacks a
`Schedule` push above the top `Record`/`Schedule` entry, AI11f), AI14 the beds (`WindowAct::Use { tags: ["bed.lie"] }`,
asleep while lying, AI14e), AI27 free time (ranks above `Schedule`). Nothing implements `ScheduleRules` for Morrowind
yet and no schedule record ships: MA8 is that.

- **Vanilla, Classic.** Morrowind NPCs have no schedules and businesses are always open [UESP-Time] (U); OpenMW adds
  none. Classic = `mw.rules.ai.schedules = false`: `NoSchedules`, every NPC keeps its record packages.
- **Industry.** Skyrim: most stores ~08:00-20:00, innkeepers always open, inside after hours is trespass
  [UESP-SkyStores] (U). Morrowind mods: Living Cities of Vvardenfell locks shops at night and sends NPCs home, more
  guards at night [UESP-LC] (U); "Go Home" (OpenMW Lua) sends NPCs home at night, travel NPCs excluded [GH-OMW] (U); a
  Nexus mod stops barter/services 22:00-07:00 except healers [NX-56629] (U). KCD2: shops keep hours, a keeper may be
  absent at night (player reports only, no source read in full, so not used).
- **Records (moddable).** The three patterns are `sf.ai.schedule` records in the builtin mod
  (`bevyrrowind/base/records/schedules.ron`, kind registered in `register_kinds`); who gets which is a Morrowind record kind
  `mw.ai.schedule_rule { schedule, who, order }` (`who`: `Serves` = barter or any service flag but travel, `Class(name)`,
  `Wanderer` = exterior placement with an `AI_W` distance; AIX-1: `Npc(id)` one NPC, `Cell(name)` every NPC placed in
  that cell, so a mod gives one business its own pattern with a lower `order`). The first rule by `order` whose `who` matches and whose
  anchors all resolve gives the schedule; none = vanilla.
  As built AIX-3 (dev builds): a record hot reload (`mw_boot_bevy::RecordsChanged`, now with the reload's `errors`)
  rebuilds the index from `LiveRecords` (`ai_schedules::reload_schedules`, `ScheduleSwitch::rebuild`; extenders re-feed
  NPCs placed outside the cells, the AI lab's cast) and replaces `AiSchedules` (a rules change: windows re-picked, no
  teleport); a reload with record errors keeps the old index. Lamp rounds (`ai/lamp_rounds.ron`, a data file the builtin
  mod serves, `bevyrrowind/base/`) reload on the new `mw_boot_bevy::DataChanged` (non-record files changed, with the
  new VFS) and on `RecordsChanged` (AIX-3b, `ai_ambient::reload_lamp_rounds`): town rounds re-resolved over the live
  records, placed rounds kept (`AmbientBuild::placed_rounds`), a file that does not parse keeps the last good one.
- **Anchors** (`mw_ai::schedules`, resolved once at load): `post` = the NPC's placement (cell, position); a `Stay` at
  `post` takes the record `AI_W` distance as its radius (capped by the window's), so by day an NPC wanders as in vanilla;
  `bed` = a bed reference (`mw_interaction::classify` gives `Kind::Bed`) whose owner is the NPC, in the NPC's own cell
  or in an interior of its town (the cell name up to the first comma equals the exterior cell name or the NPC cell's
  prefix: "Balmora, ..."), lowest placement id first. No owned bed = the pattern does not apply (vanilla, like
  homeless commoners): no one is sent to sleep on a floor.
- **Patterns** (tile 24 h, AI11-REV; times `Guess` from Skyrim's 08-20, tune by play):
  1. **Shop** (`Serves`): `post` 08:00-20:00, `bed` 20:00-08:00. A merchant whose bed is in the shop sleeps there.
  2. **Tavern** (`Class("Publican")`, ordered before `Serves`): `post` 10:00-02:00, `bed` 02:00-10:00 (taverns are the
     late trade; Skyrim keeps innkeepers up always, owner Q3 "night trades" work at night).
  3. **Commoner** (`Wanderer`): `post` 07:00-21:00, `bed` 21:00-07:00 (out after dawn 06:00, in after dusk 19:00).
  Guards are never scheduled (one per post in vanilla; shifts change the crime-witness balance; wait for a pack with
  relief guards). Travel-service NPCs never.
- **Quest safety** (validator; vetoed NPCs answer `None`): essential, attached script (except `nolore`), class Guard,
  travel destinations (`mw_ai::shelter_veto`'s list minus its wander test), plus: **addressed by position in a script**
  (`<id>->` followed by `Position`, `PositionCell`, `AITravel`, `AIEscort`, `AIFollow`, `MoveWorld`, `SetPos`, or the id
  as `GetDistance`'s argument, ASCII case-insensitive over every `SCPT` text) and **own-cell dialogue** (an `INFO` whose
  speaker is the NPC and whose cell filter is set). Scripts and quests outrank schedules anyway. The report prints per
  pattern: resolved, vetoed by reason, no bed (vanilla).
- **Merchants never refuse service** (decisions (f)): a merchant found at home trades as vanilla.
- **Night locks** (owner 2026-12-01, ai-schedules Q2: Modern only, Classic as authored; Skyrim stores lock after hours
  [UESP-SkyStores], Living Cities locks shops at night [UESP-LC]): a rule's `night_lock: Some(level)` (builtin: the shop
  rule, 30 = vanilla's Balmora house doors, Guess; taverns none) makes the interior its NPC is placed in a shop whose
  street doors lock while none of its keepers is in a post window. Locked: `Door` references outside the shop leading
  into it with no lock of their own (no level, no key), no trap, no script; never its door out. An interior where
  someone serves without such hours (a publican, a vetoed merchant) never locks. Keepers pass their own door (as
  owners, MA8g1). Switch `mw.rules.ai.shops_lock_at_night` (on); schedules off = nothing locks. Derived from the clock.
  **As built (MA8f):** `mw_ai::schedules` (`ScheduleRule::night_lock`, `ScheduleIndex::keepers` / `always_open`),
  `mw_ai::night_locks` (`ShopDoors::build`, `locked_at`), `mw_exterior_bevy::shop_locks` (each new game minute:
  `NavDoorStates` = load states + `Locked` entrances, `DoorOpeners` + `LockOpeners::keepers`; `ShopNightLocks::locked`
  holds door, level, keepers for the player's gate). The player's door gate is crime's lock host, not in the game
  yet: until then only NPC routes see the locks.
- **Seam**: `mw.rules.ai.schedules` (bool tunable, default true = Modern, Classic preset false) installs
  `MorrowindSchedules` or `NoSchedules` into `AiSchedules` at load; a change at runtime is a rules change (AI11d
  reconciles every stack).

**As built (MA8a, 2026-11-29):** `mw_ai::schedules` holds `ScheduleRule { schedule, who, order }` (`Who::Serves |
Class(id) | Wanderer`), `ANCHOR_POST`/`ANCHOR_BED`, `register_schedule_kinds` (both kinds; `mw_mods` calls it in
`register_kinds` and `base_record_db`) and `ordered_rules` (order, then id). `bevyrrowind/base/records/schedules.ron`
(4th `bevyrrowind/base/records/` file): `mw.shop`, `mw.tavern`, `mw.commoner` patterns and rules (orders 10 tavern, 20 shop, 30
commoner); post caps 16 / 16 / 32 m, bed `Use(3 m, ["bed.lie"])` (Guess). Test `mw_mods` builtin schedules: 3 + 3, order,
every minute of a Tamrielic day in exactly one window.
**As built (MA8b):** `ScheduleIndex::build(db, cal)` over every placed NPC: `quest_veto` first (`shelter_veto` minus the
wander test, now split out in `ambient.rs`), then the first picking rule whose `resolve` succeeds; post `Stay` radius =
min(window cap, record wander m); bed = lowest owned bed placement (owner case-insensitive; `furn_`/`active_` ids via
`mw_interaction::classify` over STAT/ACTI/CONT) in the NPC's cell or its town's interiors (`town_of`). Counts `vetoed`
by reason, `unanchored` (picked, no anchors), `bad_rules` (missing or invalid schedule). `MorrowindSchedules` answers
`schedule_of` from it. Tests `mw_ai` `tests_schedules` (2).
**As built (MA8c):** `QuestSafety::build(db)`: ids addressed by position in every `SCPT` text **and `INFO` result
script** (comments outside quotes dropped; `<id>->` + `Position`, `PositionCell`, `AITravel`, `AIEscort[Cell]`,
`AIFollow[Cell]`, `MoveWorld`, `SetPos`; `GetDistance <id>` with or without a caller) and speakers of a cell-filtered
`INFO`; `ScheduleVeto` = `Quest(NoShelter)` | `AddressedByScript` | `CellDialogue`. `ScheduleIndex::report`: per
pattern of the first picking rule, resolved / vetoed by reason / no bed; `report_lines()` for the log. Real install
(Morrowind.esm): shop 122 resolved, 387 no bed, 116 vetoed; commoner 30 / 229 / 207 (86 guards); **tavern 0**: all 20
publicans carry their tavern's room-rental script (`Pub_*`: the BEDS topic sets its `rent`, its cleanup needs the
publican in the tavern's cell), so they stay vanilla and **taverns never close** (as Skyrim's innkeepers
[UESP-SkyStores]); the pattern serves mods' unscripted publicans. Balmora: 7 shopkeepers (Clagius Clanler, Dorisa
Darvel, Todwendy, Meldor, Milie Hastien, Ra'Virr, Thorek), 2 commoners; guards scheduled 0.

**As built (MA8d):** `mw_exterior_bevy/src/ai_schedules.rs`, added with the walkers beside `ai_ambient::add`: the
index built once at load on the AI calendar (`ai_ambient::ai_calendar`), its report logged; `mw.rules.ai.schedules`
(`mw_ai::schedules::SCHEDULES`, bool, on, live; Classic off) decides whether `AiSchedules` exists (`sync_schedules`,
`FixedUpdate` before `AiLogicalSystems::Step`, on change): off = no rules (`NoSchedules`), so a flip is an `sf_ai_bevy`
rules change. Real install: Meldor (Balmora armorer) seeded at 07:59 is still in the shop's 20-08 bed window (bed pair
over its record wander), post pair at 08:00, bed pair at 20:00; off = its record wander alone at all three times.

**As built (MA8e):** reachability for AI-4 (`ai_schedules_tests.rs`, real install + bake): all 9 scheduled Balmora NPCs
route post -> bed and their bed's def has a `bed.lie` slot. The 7 shopkeepers sleep in their shop (0 doors); the 2
commoners (Dralosa Athren, Dralcea Arethi) need their own house door, which vanilla locks (lock 30, owner = the NPC, no
key): refused today, so they route only with the **owner rule** the test applies (an actor passes a locked door it owns
or holds the key to, Creation Kit "Locking and Unlocking Doors" [CK-Doors], U). MA8g builds that rule into the game.

**As built (MA8g1):** `mw_walkers_bevy::door_openers`: `LockOpeners` (a reference's `owner`, `owner_faction` +
`owner_faction_rank`, `key`, lowercase), `Opener::of(db, character)` (NPC id, faction + `NPDT` rank, base inventory),
`DoorOpeners` (link -> its refused ends' locks; `state_for` reads `Locked` as `Closed` for an actor opening every end).
`nav_links::refused` keeps the only-locked doors (no trap, no `OnActivate`) in `RefusedDoors::locks`; `door_openers`
lists the links whose every refused end is one, someone opening each (vanilla: 81 links). The directive drive sees
doors through it, the opener looked up lazily the first time a door asks in a tick: the `GoTo` route and the
`Traverse`'s door feed. The console's `ai.sendto` still opens no lock.

**As built (MA8g2):** `sf_ai::LogicalEnv::point_on` and `LogicalState::position_at` take the actor's key (the step
and promotion pass it), so a route is placed as it was planned for that actor. `WorldGraphEnv::with_actor_doors`
gives each actor its own door states (route cache keyed by actor); the tier-0 step and promotion feed it
`TierZeroOpeners`: the body's `Opener` read once a tick, only when a locked link in `DoorOpeners` asks.

Sources (read 2026-11-29 as search summaries, U): [UESP-Time] https://en.uesp.net/wiki/Morrowind:Time ;
[UESP-SkyStores] https://en.uesp.net/wiki/Skyrim:Stores ; [UESP-LC] https://en.uesp.net/wiki/Morrowind_Mod:Living_Cities ;
[GH-OMW] https://modding-openmw.gitlab.io/go-home ; [NX-56629] https://www.nexusmods.com/morrowind/mods/56629 ;
[CK-Doors] https://ck.uesp.net/wiki/Locking_and_Unlocking_Doors (read 2026-11-29 as a search summary, U: "actors pass a locked door
they own, whose owning faction they belong to, or whose key they carry; they need not unlock it").

## Doors and followers

Approach points from the nearest PGRD node in front of each door. Swing doors open through the activation pipeline
(`UseSlot(door)`, interaction IN33 + AI14: locked, trapped and scripted doors that never `Activate` stay shut; close
behind). Load doors are never activated by NPCs: `Traverse` admits by the link's state, set at load (AI12c below). Load (portal) doors swing ~1 s and auto-close when the passage is clear and no player is near; in-cell
doors keep vanilla behaviour (stay as left). Seamless vs classic is the host world rule `world.doors` (pack default
classic until seamless M9a passes; seamless research §7). Fade-only links (and every link while seamless is off) are
crossed only when no player sees either end. Followers walk through; vanilla's follower teleport is the fallback when
blocked for N s and unseen (decided, seamless research §7 Q7).

**As built (MA21, 2026-11-26):** `mw_exterior_bevy/src/nav_links.rs` adds `NavWorldGraphPlugin` over `DoorLinks`.
Approach: the PGRD node of the end's cell (exterior: arrival square + 8 neighbours) nearest the arrival, not behind the
door plane along the arrival yaw, within `mw.nav.door_approach_m` (4 m, Guess); none: the arrival. Flags stay
`classic_flags` until `world.doors` exists. `NavDoorStates`: `Locked` for a link with a door reference whose lock level
is > 0 at load, nothing else (static; runtime locks come with the interaction lane). Vanilla: 1828 links, 0 skipped,
2803/3656 ends on PGRD, 121 locked; pathgrids + graph 18.8 ms, locks 4.8 ms at load; log `nav: door approach ...`.
**As built (MA21b, 2026-11-27):** one pathgrid build per load: `mw_walkers_bevy::walkers::shared_pathgrids` returns
the `Pathgrids` resource or builds, inserts and counts it (`PathgridBuilds`); `walkers::add` builds, `nav_links::add`
reuses the same `Arc` (builds itself only when the walkers are off). `NavPathGrids` is gone.

**AI12 game side (spec 2026-11-27; framework part: ai.md "Traverse (AI12)").** Vanilla NPCs never take load doors
(OpenMW @ 5f3aafb `mwclass/door.cpp` 116-123 fails a non-player's teleport-door use "like vanilla"); ours do, out of
view, as a modern addition. Load doors need no opening, so the NPC never activates one: an NPC use would run the
door's mwscript `OnActivate` block (OpenMW `RefData::activate` sets the flag whoever uses it, `mwworld/refdata.cpp`
307-317), and those blocks show message boxes to the player. Admission is decided at load instead. Rows (reviewed
AI12-R 2026-11-27 against the code and OpenMW @ 5f3aafb, every cited line read):

| Slice | Deliverable | Test |
|---|---|---|
| AI12c | `nav_links::locked_doors` becomes `refused_doors` (counts per reason): a load-door reference (either end of a link) is refused when locked (as now), trapped (`tes3` `Reference::trap` set and non-empty) or its `Door::script` names a `Script` whose `text` holds the token `onactivate` (ASCII case-insensitive; a comment match over-refuses, the safe side). OpenMW `openDoors` refuses trapped and locked doors (`aipackage.cpp` 302-308). Log line gains `T trapped, S scripted` | exact on fixture records: plain door absent, locked / trapped / scripted each `Locked`, counts exact; vanilla counts printed by the existing measurement test |
| AI12d | `drive_directives` `GoTo` whose goal is in another worldspace (today: stands, logged once, `directive_drive.rs:347-350`): `NavWorldGraph::route` (walk speed, `NavDoorStates::state`, `unlock` never, as tier 0's `WorldGraphEnv`) → `leg_operators(&route.legs[0])` into the `GoTo`'s `OpRunner`; `max_range_m` measures to the leg's `depart`, not the goal. The game feeds a running Traverse `seen = true` until AI12e2 (it walks to the door and holds: no cross without a host). A cross is `GoToStep::Crossed`, never `Done` (the directive is not fulfilled). No route: stands as today. Creatures without OpenMW's `canOpenDoors` (Bipedal or Weapon flag, `aipackage.cpp` 45-48, `creature.cpp` 476-479, 657-660) take no links: same-space goals only | headless: exterior → interior goal gives exactly `[MoveTo(depart), Traverse]`, the NPC stands at `depart` holding; a mudcrab with the same goal gets none; a locked-only route gets none; the stack keeps the `GoTo` |
| AI12e1 | `Streaming::despawn_from(world, ws, cell, id) -> Option<Entity>` in `sf_world_bevy` (exclusive, outside `StreamingSystems::Drive`, as `spawn_into`): the placement leaves the cell's Active list, its class spawner's `deactivate` runs with the cell's `ActivateCx` (not discarding: the game's `ActorPoseHook::deactivate` keeps it in `ResidentActors`' away map), the entity despawns. Refuses as `spawn_into` does (cell not resident, stage in flight, id not listed, static scene covers it) | headless `sf_world_bevy`: a listed placement leaves the list, `deactivate` ran once, entity gone, the cell's unload runs no second `deactivate`; each refusal changes nothing |
| AI12e2 | host of the crossing: before the runner step, a running Traverse is fed `seen` = any player's gameplay view (`in_view::seen_by_any`, body radius) holds either end, and `NavDoorStates::state`; on `AiLinkCrossed` the body leaves through `despawn_from`, the kept entry moves to `arrive` (`PlacementOverlay::move_to` + the away map, as `bodiless::follow` writes it; the old cell's next fetch spawns no twin) and `AiLogical::demote` stores it there, so an Active arrival cell gets its body through AI10c3c2b1 at an unseen spot | headless, real `Streaming` (as `crossing_wiring_tests.rs`): unloaded interior → no body, tier-0 state at `arrive`, exterior reload no twin; Active arrival → exactly one body after the cross; a seen end → no cross until unseen |
| AI12f | `PromoteEnv::approaches` on `ViewsEnv` (given `Option<&NavWorldGraph>`): the `depart` points of `WorldGraph::exits_from(at.worldspace)` (each door's front in that space, the reverse crossing's `arrive`) within `mw.ai.promote_door_radius_m` of `at` (m, 5-100, default 30, Guess; game-owned: the `ai.tier.*` `Def`s are `sf_ai_bevy`'s), nearest first. Gap (named): one-way links into the space have no exit there and are left out | headless: seen spot + unseen door front 10 m away → placed there (`EnteredFrom::Approach`); both seen → waits; door 40 m away → waits |
| AI12g | proof line `ai.links: N crossed, M held seen, K refused` (once a second when non-zero, counters on the `ai.stats` console) | headless counter test on the AI12e2 scenario |
| AI12h | the owner's way to send an NPC through a door (no content source of a cross-worldspace `GoTo` exists: `AiTravel` stays in the actor's worldspace, `packages.rs` `at(ctx.home.worldspace, ..)`) + owner scene in `visual-checks/ai.md` (status awaiting owner: an NPC sent by console into a Balmora interior leaves out of view, no vanish in view, arrives inside once, no twin) | headless reachability test over the real record db (the verb routes a Balmora NPC to the door) |

**As built (AI12c, 2026-11-27):** `nav_links::refused_doors` -> `RefusedDoors { doors, counts }` (a resource; each
door counted once under its first `DoorRefusal`: Locked, Trapped, Scripted), `door_states` reads its `doors`; the
`OnActivate` test uses `mw_world::source::script_tokens`, one lookup per door record. Log `... L locked links (doors K
locked, T trapped, S scripted)`. Vanilla: 147 links refused (121 by locks alone); doors 129 locked, 2 trapped, 28 scripted.

**As built (AI12d, 2026-11-27):** `directive_drive` `GoToLinks` (graph, doors, traverse tunables) routes a cross-worldspace
`GoTo` once per walk start (`cross_leg`; a failed route waits `ai.travel.retry_s`, the routine keeping the actor) and
runs `leg_operators(&legs[0])`; the game's `OpRunner` gained `active_link`/`feed_link`/`take_cross` (a cross is kept past
the runner's `Done`). `walkers::record_opens_doors` = OpenMW `canOpenDoors` (leveled picks resolved; recipes and unknown
records open). New stat `goto_crossings`. Tests: `cross_goto_tests.rs` (3).

**As built (AI12e1, 2026-11-27):** `Streaming::despawn_from(world, spawners, ws, cell, id, entity) -> Option<IndexedPlacement>`
(`sf_world_bevy` stream.rs): the caller passes the body root (the runtime keeps no id-to-entity map; it must sit under the
cell's near group or one of its batches) and gets back the entry that left the Active list; a batch the body leaves empty
despawns with it. Refuses also for a Near-only cell (no list). Tests: `tests.rs` `despawn_from_*` (3); the covered-id
refusal is checked in code, not by a test (needs a scene fixture with an Active cell).

**As built (AI12e2, 2026-11-27):** `directive_drive` feeds a running Traverse `seen` = `logical::seen_at` (the promotion's
worldspace-filtered view test, now shared) at `depart` or `arrive` with `body_radius_m`, and writes `AiLinkCrossed` on a cross.
`link_cross::cross_bodies` (exclusive, `FixedUpdate` after the drive) reads it: `despawn_from` (placement from
`CharacterPlacement`, cell from `BodyCell`), the kept placement (the away map's, else the listed one) `move_to` `arrive` +
away map, `AiLogical::demote` there. Refusals stay put and re-cross (`LinkCrossStats { moved, unmoved }`). Kept rotation
unchanged (gap). Tests: `link_cross_tests.rs` (2, real `Streaming`), `cross_goto_tests.rs` seen-hold test.

**As built (AI12f, 2026-11-27):** `ViewsEnv` gains `graph` (`NavWorldGraph.0`) and `door_radius_m`; `approaches(at)` = the
`depart` of every `exits_from(at.worldspace)` within the radius, nearest first. Tunable `mw.ai.promote_door_radius_m`
(`logical::PROMOTE_DOOR_RADIUS_M`, `PromoteDoorSettings`, in `walkers::TUNABLES`); both `promote_tier0` and `follow_bodiless`
pass it. Test: `logical_tests::a_seen_spot_walks_in_through_an_unseen_door_front` (grid navmesh, real `resolve_promotion`).

**As built (AI12g, 2026-11-27):** `sf_ai_bevy::AiLinkStats { crossed, held_seen, refused }` (since start; `ai.stats` prints
`links: ...` when the game inserts it). The `GoTo` drive counts a hold on its first seen tick (`GoTo::held`, reset when the walk
restarts or the Traverse ends), a refusal on the tick a `Locked` state reaches the Traverse, a crossing per `AiLinkCrossed`.
`link_cross::report_links` logs `ai.links: ...` on change, at most 1/s. Test: `cross_goto_tests::link_counters_count_each_hold_refusal_and_crossing_once`.
The owner scene moved to AI12h: nothing in content sends an NPC into another worldspace yet.

**As built (AI12h, 2026-11-29):** console `ai.sendto <cell>` (`mw_walkers_bevy::send_to`, registered with the drive): the
`ai.select`ed (else clicked) actor's body gets a `Script` `GoTo` to the `depart` of the cell's first exit (its door front
inside), pushed through `MorrowindPolicy` (the record wander is cancelled, as a script `AITravel`); `plan` checks first:
another cell, `record_opens_doors`, a route at its walk speed with the live door states; refusals push nothing. Tests:
`send_to_tests` (2, harness door) and `mw_exterior_bevy` `real_install_send_to_routes_a_balmora_npc_through_a_balmora_door`.
Owner check AI-18.

Followers keep vanilla's teleport with the player (`actionteleport.cpp` 82-108: within 800 units, not in combat with
them, `stayoutside` respected) until AI38 walks them through. As built for load doors: `mw_walkers_bevy/src/follow_doors.rs`
(module docs: who comes, who stays, how one body is kept); paid trips are the same move, and `travel_company` counts the
fares (travel-adapter.md "Followers"). Escorts as built: `sf_people_bevy/src/directive_drive.rs` (module docs); they stay at a
door, as in OpenMW. Open: pursuit through doors, a follower's own walk through one.

## Memory (Nemesis-style) for Morrowind

Fact kinds as records: attacked me, stole from me, spared me, defeated me, helped me (quest), crime witnessed.
Facts feed the `DispositionModel` input (stats-adapter "Factions, reputation, bounty, disposition") and dialogue
filters through a new function family; named enemies remembering and returning are content for later packs.

## Industry comparison

| Item | OpenMW | Bethesda (later games) | Ours |
|---|---|---|---|
| Packages | `AiSequence` stack, ported semantics | conditioned packages, procedure trees | ported semantics over directives (**match** OpenMW) |
| Schedules | none | conditioned packages (Oblivion on) | data pack, optional (**match** Bethesda; **differ** from vanilla by owner choice) |
| Doors | followers teleport; no cross-cell nav | door markers, out-of-view teleport | `WorldGraph` + traverse (**ahead** of OpenMW) |
| Crime | `commitCrime`/`reportCrime` | crime factions + witnesses | ported, witnesses through doors |
| Off-screen | processing range only; `fastForward` | process levels | tiers + `fastForward` port |
| Long routes | per-cell pathgrids, navmesh across cells; off-range actors freeze | Travel packages advance unloaded along the path (Skyrim, Starfield; CK "Persistence") | PGRD chains → route graph, tier 0 moves along it (**match** RDR2 road network, UE ZoneGraph lanes; nav roadmap decisions 3-4) |
| Fliers, swimmers | navmesh per agent bounds, swim flag | navmesh + water flag | clearance field + water-body volume (**match** Horizon Zero Dawn, decision 2) |

## Build plan (adapter slices)

| Slice | Deliverable | Test | After |
|---|---|---|---|
| **MA1** nav data | two agent classes, area table, `NavGeometrySource` (door leaves out, doorway areas), pathgrid links, door approach points | real install: tile and link counts, bake time per class, creature-radius histogram printed | NV4 |
| **MA2** packages | AI_* records and MWScript functions → directives, OpenMW `StackPolicy`, `GetAIPackageDone` | exact stack orders vs OpenMW cases; script tests per function | AI4 |
| **MA3** wander methods (**built 2026-11-18**) | Morrowind wander/idle method set on `sf_ai`; `PathWalkScaffold` removed | headless: wanderers stay within radius; idle chances exact (`roll_idle_with` vs OpenMW `getRandomIdle` at b8285cc; `drive_tests.rs` runs the real Bevy `drive`) | AI6 |
| **MA4** settings | Hello/Fight/Flee stats + considerations | exact ratings vs OpenMW formulas | AI7 |
| **MA5** awareness | `awarenessCheck` port as `DetectionModel` Classic; Meter profile split (AI0g) | exact vs formula cases; Classic ignores profile sight fields; **port done 2026-12-01** (`mw_ai::awareness`, 4 + 1 real-install tests), game wiring with the Classic preset | AI8 |
| **MA6** crime | glue only: a guard's crime `Stance` (crime.md ladder) -> directives (`Warn` approach, `Arrest` talk, `Pursue`, `Attack`); witnesses, reports and bounty are `mw_crime`'s (crime lane decision 14) | scripted stance changes give the expected directive | MA5 |
| **MA7** fast-forward | `fastForward` rules | exact placement for wanderers and travellers | AI10 |
| **MA8** schedules | data pack (three patterns, guards unscheduled), anchors, validator, `ai.schedules` setting | validator report per pattern on a real install; classic = vanilla stacks; unresolved anchors keep vanilla | AI10, AI11, AI12 |
| MA8a | records: `sf.ai.schedule` + `mw.ai.schedule_rule` kinds registered (`mw_mods`), builtin `schedules.ron` (3 schedules, 3 rules) | `base_record_db` holds them; each resolves on the Tamrielic calendar with no overlap and no gap (24 h) | AI11a |
| MA8b | `mw_ai::schedules`: `ScheduleIndex::build(db)` (rules in order, anchors `post` + `bed`, `shelter_veto` minus wander), `MorrowindSchedules: ScheduleRules` | fixture db exact: shopkeeper, publican before `Serves`, commoner; no bed / bed in another town = none; guard, essential, scripted vetoed; post radius = `AI_W` distance | MA8a |
| MA8c | validator: script position-addressing and own-cell dialogue vetoes + the report | fixture scripts/infos exact per token; real install report printed, guards 0, Balmora has resolved shop, tavern and commoner NPCs | MA8b |
| MA8d | game wiring: `mw.rules.ai.schedules` tunable, `AiSchedules::new` of `MorrowindSchedules` or `NoSchedules` at load (`mw_exterior_bevy`) | headless over the real db: a resolved Balmora shopkeeper's stack at 07:59 / 08:00 / 20:00 (bed pair, post pair, bed pair: the patterns tile 24 h); false = record stacks unchanged; **done 2026-11-29** | MA8c |
| MA8e | AI-4 reachability: real install, each pattern's first Balmora NPC routes post -> bed (`WorldGraph::route`, unrefused doors) and its bed has a `bed.lie` slot | exact counts printed; feeds the AI-4 check entry; **done 2026-11-29** (9/9, commoners need MA8g) | MA8d |
| MA8g1 | owners pass their own locked doors (tiers 1-2): a refused link opens for an actor when every refused end is a locked load door it owns (reference `owner`), whose owning faction it is in at rank, or whose key it carries; trapped and scripted stay shut; `DoorOpeners` beside `refused_doors`, read per actor by the directive drive (`GoTo` route + `Traverse` door state) [CK-Doors] | **done 2026-11-29**; a commoner's `GoTo` to her bed crosses her door; another NPC's into the same house is refused; MA8e uses `DoorOpeners` | MA8e |
| MA8f | night locks (owner Q2, Modern): shops whose keepers keep hours lock their street doors while no keeper is at its post; level from the rule's data; keepers pass; Classic as authored | **done 2026-12-01**; fixture: locked 20:00 / 22:00 / 07:59, open 08:00, level 30, keeper passes, stranger refused, switch and schedules off open; real install (staggered hours): 115 entrances locked at 20:30 (10 in Balmora), each keeper passes, all open at 08:30 | MA8g1 |
| MA8g2 | the same at tier 0: `LogicalEnv::point_on` / `position_at` / promotion take the actor key, so `WorldGraphEnv` routes and re-places with the actor's `DoorOpeners` view | a tier-0 owner routes through its locked door and is placed past it; a stranger holds | MA8g1 |
| **MA9** doors | escort/follow/pursue through doors, follower fallback | headless: follower through the Census door, guard pursues out | AI12 |
| **MA10** combat sheets | NPC and creature combat through C6 | scripted fight, no NaN | AI15 |
| **Nav adapter** (nav lane IDs) | NV12c route source, NV13c water bodies, NV9d pathgrid links + area-cost profiles, MA12 `PgrdFallback` removal ("Navigation") | rows in `docs/roadmaps/nav.md`, `docs/roadmaps/ai.md`; NV12c list in "Navigation" | there |

As built (MA14, 2026-11-25): `mw_walkers_bevy/src/sight.rs` adds `AiSightPlugin` on the controller's ground
(`Physics`, `MwGround` with `--off physics`); walkers get `AiObserver` with `AiActor` (`walkers.rs` `attach`); the
player body gets `Perceivable { Player(HOST_KEY) }` + `PerceivablePose` (fed each tick, survives F11 re-spawn).
Eye 0.936 x, chest 0.720 x standing height (Drillis-Contini 1966; NPC height = 1.8 m capsule x race `body_scale.y`,
creatures their fitted capsule, player `ActionBody.params.height`). Perception record kinds registered in `mw_mods`
(`sf_ai::register_perception_kinds`, moved from `sf_ai_bevy`). Not yet: profile/state adapter, NPCs as targets,
player race height, record reload, explicit worldspace filter (dormant observers skip checks).

As built (MA16, 2026-11-25): `mw_walkers_bevy/src/light_inputs.rs` writes `AiLightInputs` each fixed tick (after
`ActionSystems::Move`, before `AiPerceptionSystems::Sight`). Interior = interior CELL without "behave like exterior".
Sky outdoors `saturate(ln(E/3 lx) / ln(10000 lx / 3 lx))`, E = sun + moon ground illuminance × sin elevation + fill
from `CurrentSky` (weather dims it; the renderer's night ambient floor left out); indoors AMBI Rec. 709 luminance /
0.25 (no AMBI: 0.3 grey). Sources: R0 LIGH placements via a `LightHook` (LHDT radius in metres, `OFF_BY_DEFAULT` =
off, lifted 0.3 m off the base), carried lights at the carrier's chest. Tunables `mw.ai.light.*` (5). Known: with
light-only visibility (until crime LW4) pitch dark = unseen by sight; no light spells; dusk drops fast (MA17).

As built (MA17, 2026-11-27): `light_inputs.rs` `twilight_lux`: the sun's term outdoors never reads below the clear-sky
twilight curve, log-linear in the sun's depth from `mw.ai.light.twilight_horizon_lux` (400 lx at 0°) to
`mw.ai.light.twilight_civil_lux` (3.4 lx at -6°, end of civil twilight; Schlyter / IES), the horizon value as a floor
above it, 0 past -18°; cloud cover dims it by the sun's own weather factor (`SkyState` sun over `SkyConfig` sun).
Scripts switching lights: Morrowind's switch is `Disable`/`Enable`, which leaves/enters R0 through the spawner
(`OpenMW` `World::disable` removes the object from the scene), so `LightHook` drops the lamp next tick; DQ-7's world
functions must take that path. `level:` interiors not changed (a greybox reads outdoors).

As built (AI8f2, 2026-11-25): `mw_walkers_bevy/src/search.rs` `Searcher` (required by `Walker`): `arbitrate` picks
search when the strongest entry is Searching (start at its `LastSeen`; restart only on fresher evidence outside the
radius, another target, or after give-up), `step` runs `SearchGoal`s through the wander vocabulary's MoveTo/Face
executors on the navmesh branch of `drive`; ends at the ttl tick or when the band leaves Searching, then resumes the
wander (`driver.face`). Reachable = `NavMeshes::nearest` within `DEFAULT_EXTENT`. Alerted does not search yet; off-mesh
aborts; not saved. AI8f3: the running search holds the band (`hold_searching`), released at give-up.

As built (AI8c2, 2026-11-25): `mw_walkers_bevy/src/noise_emitters.rs`: the player's `StrideClock` advances by ground
distance / stride (gait from the action intent: sneak 0.5, walk 0.75, run 1.5, sprint 2.0 m), one revealing footstep
per stride (reach sneak 2, walk 6, run 12, sprint 18 m, Guess); landing reach = min(30, 8 + 4 × (drop - 0.5 m)) from
the impact speed; teleports and non-ground modes emit nothing; `surface_gear_mul` = 1 seam. Written after
`ActionSystems::Move`, before `AiPerceptionSystems::Hearing`. Tunables `mw.ai.noise.*` (12). Not yet: NPC steps,
surface/gear, action `noise: Loud`, IN18 object noises.

As built (MA18, 2026-11-25): `mw_walkers_bevy/src/visibility.rs` writes the player body's `AiVisibilityFactors` each
fixed tick (after `ActionSystems::Move`, before `AiPerceptionSystems::Sight`) from the action state's mode: `Mode::Sneak`
= `Stance::Crouched` (+30 concealment under `StandardDetection`), `Normal`/`FreeRun` = `Upright`; written only on
change. Modifiers from the host sheet (`StatIdx` as `StatId`): `sneak` always, `chameleon` when the table has it (not
yet: MA19); `StandardDetection` ignores both, MA5 reads them. Measured (light 0.40, guard 10 m facing): awareness at
90 ticks 1.00 standing vs 0.24 sneaking; sneaking reaches 0.77 at 240.

As built (AI8i, 2026-11-25): `mw_walkers_bevy/src/reaction.rs`: perception reactions are a layer over the routine.
`react` (before `NavSystems::Corridor`) runs for every ground actor with a `NavCorridor` + `Reaction` (wanderers, AI_W
distance-0 NPCs, scripted level actors): Searching pre-empts the routine and records an anchor (pose + yaw at
pre-emption), runs the search, then walks back to the anchor and turns to its yaw, then hands back; a new Searching
episode can pre-empt the return. Routines read the `WalkerBody` (wander and level scripts pause);
`apply_reaction_intent` keeps a standing reaction's facing; level path drives run after the corridor. Off the navmesh:
no reaction. `ReactionStats` preempted / returns / returned / return_failed.

As built (AI8j, 2026-11-27): a reaction's walks avoid other actors (ORCA, reactive) for every reacting actor. One with
no `Avoider` (a scripted level actor; until 2026-12-08 also AI_W distance 0) gets `walkers::walk_avoider` lent on its first reaction `MoveTo` and
keeps it through the reaction's stands; at the hand-back it is removed (`Reaction::lent_avoider`; a `Walker`'s own
`Avoider` is never taken), so stands on post and scripted paths stay non-reactive.

As built (AI8h2, 2026-11-25): `Phase::React` in the same layer. `Reaction` keeps a `sf_ai::ReactState` (+ the revision its
`OpRunner` started with); `ReactState::update` runs every tick for every actor with awareness and a perception setup, even
during a search or off the navmesh (double take and no-re-react need every band change). Order per tick: Search (`Run`),
a search that ended starts the Return, React (any phase but Search; pre-empts Routine or Return, records the anchor,
restarts the operators on a new revision, Walk gait), then the Return steps. An idle goal (band dropped, hold over)
returns to the anchor. Curious = face the stimulus; Suspicious walks one `react_step_m` toward the LKP and stands facing
it (no creep). Tunables `ai.perception.react_{step_m,retarget_m,hold_s,face_delay_s}` bound into
`AiPerceptionSettings.react` (`sf_ai_bevy/src/perception.rs`). A Curious wanderer now stops to look.

As built (MA20a, 2026-11-26): `sf_people_bevy/src/in_view.rs` writes the allocator's `AiInView` (FixedUpdate, before
`AiAllocSystems::Allocate`, insert/remove on change) on every awake `AiActor` + `Mover` whose bounding sphere is inside
any `AiViewer`'s frustum widened by `ai.view.margin_m` (2 m) and within `ai.view.max_m` (60 m, past sight's lose
range; Guess). `AiViewer` (eye, rotation, vertical FOV, aspect: MassLOD viewer info) is gameplay data on the player's
character: the host body's from `PlayerCamera::pose` + `Projection`; a remote player's later from its replicated look;
never `ViewVisibility`. `sees` / `seen_by_any` / `AiViewers` are public for AI12 (unseen by every player). MA20b adds
the dialogue pin from `mw_rpg_bevy`.

As built (MA20b, 2026-11-26): `mw_rpg_bevy/src/dialogue/pin.rs` inserts `AiPin(Pin::Dialogue)` on the speaker's `AiActor`
when the private `ActiveTalk` appears or changes speaker and removes it when the talk ends (PostUpdate, run only on
`resource_changed_or_removed::<ActiveTalk>`, so the next frame's `AiAllocSystems::Allocate` reads it). It removes only a pin
it set: an actor already pinned (combat, scripted) keeps its pin and is not re-pinned if that pin ends mid-talk.

## Open questions

None open. Decided 2026-11-08 (owner-delegated; `superfargoth/docs/research/ai-nav-decisions-2026-11-08.md` (e), (f),
(h)): three first patterns with guards unscheduled; merchants never refuse service; crime in `mw_rpg::crime`. Shop
hours and pattern choice are taste calls the owner may overturn cheaply (data and one setting).
