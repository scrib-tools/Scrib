# Navmesh and AI

## What it does
The framework has a navmesh core with a Recast backend, a bake, a query service, a corridor driver and a debug overlay,
plus an AI core (HTN planner, directive stacks, drives, primitive move executors, decision traces). In the game, baked
navmesh tiles are resident around the player and ground `AI_W` wanderers plan through the `sf_ai` wander/idle HTN
method set (`mw_ai::methods`) and walk over `sf_nav` via `NavCorridor` (`PathWalkScaffold` is gone).

## How it works
- **Navmesh core** (`sf_nav`, Bevy-free): agent classes (records `sf.nav.agent`, `sf_nav/src/agents.rs`), `AreaTable`, `QueryFilter`, sliced `PathJob`, `PathCorridor`
  (`sf_nav/src/corridor.rs:88`: surface move, local push repair, lookahead trim, topology + visibility optimization,
  string-pulled corners), and the `NavBackend` trait (`sf_nav/src/backend.rs:379`: bake tile, residency, `nearest`,
  sliced `find_path`, `raycast`, `move_along_surface`, `corridor_corners`, `repair_corridor`).
- **Backend** (`sf_nav_recast`): `RecastBackend` over the pure-Rust `navmesh-rs` (Recast + Detour). One Detour mesh per
  (worldspace, agent class, region); tiles are DNAV v7; region-local f32 meters; stale refs fail by salt; corridor
  queries in `sf_nav_recast/src/corridor.rs`.
- **Bake** (`sf_nav_bake`): `nav.tiles` (per tile, reads recorded as dynamic inputs so a moved wall re-bakes only its
  tiles; door volumes get own polygons) and `nav.links` (off-mesh links). Backend-agnostic. One tile at a time over a finished
  bake: `TileBuilder` (`sf_nav_bake/src/builder.rs`), opened by `tile_builder` (`mw_bake/src/nav/live.rs`) from what the bake
  stored for it (`mw.nav.space`, `mw.nav.agents`, every `mw.nav.cell`); the ring's builder threads call it.
  With `ai.nav.bake.start_first` (off) the bake makes the tiles near the start places (`mw.start_place`, `base/records/start.ron`; New Game takes the last whose place is there)
  and lists those still valid, then the game may start and the rest follows: `sf_nav_bake/src/area.rs`, `mw_bake/src/nav/first.rs`.
  One tile costs about 3 ms over deep water, 4 on land and 9.5 in a town on one thread (made-up ground, cloud machine), the grid
  stages most of it, no single one over a third. How closely a tile follows the ground is in the agent's record
  (`detail_spacing` 0.9 m, `detail_error` 0.2 m; at most 127 points a polygon). Read by `nearest`, corridor ends, surface moves,
  debug lines and who has no body yet; feet stand on physics. Stage by stage:
  `sf_nav_recast/src/stage_tests.rs` `measure_tile_stages`; gathering its triangles, 0.03 to 0.5 ms: `mw_bake/src/nav/gather_tests.rs`.
  `tile_bytes_are_the_ones_the_tag_names` fails when tiles hold other bytes under the same `BAKE_TAG`.
- **Morrowind adapter** (`mw_bake/src/nav.rs`): `MwNavSource` feeds the cooked collision of the mover's solid set
  (`is_solid`, `:140`, over `mw_world::source::MOVER_SOLID`: statics, items, doors, containers, activators, generated library rocks; the
  physics hook uses the same list) and baked terrain heights;
  `bake_nav` (`:960`) runs inside `bevyrrowind bake` (`mw_boot_bevy/src/bake.rs:73`). Water is a flat swim-level quad,
  as in OpenMW; terrain a body's height or more under it is left out (`push_terrain`), so the seabed has no navmesh, what stands
  on it does (a sunken deck).
- **Test levels** (`mw_exterior_bevy/src/level/nav.rs`, AI47b): `level:` scenes bake their own tiles at load from the
  level's static colliders (props and `collide: false` left out) through the same `nav.tiles` step: one region at the
  origin, humanoid only, no links, cached in `<store>/level-nav` keyed by the geometry digest; log `nav: level tiles N
  in X ms` (perception lab 60 tiles, ~80 ms cold in debug). The level's `placed` Morrowind records are not in it.
- **Nav runtime shell** (`sf_nav_bevy`): `NavMeshes` resource, `nav.stats`, `nav.path <from> <to>` (the walk between two points, read only; the play scripts steer by it), `nav.draw tiles|paths` debug layers, and
  `NavRingPlugin` (`sf_nav_bevy/src/residency.rs`): nav tiles are the world streaming scheduler's `nav.tiles` grid
  product (`sf_world/src/products.rs`, streaming.md "Grid products"; planned per worldspace, only when its own anchors changed): wanted within `ai.nav.ring.load_m` (256 m) of
  every gameplay anchor and of each door prefetch's arrival point, kept to `unload_m` (320 m), kept 5 s after leaving a
  worldspace; read + decoded on the IO pool (`ai.nav.ring.reads_in_flight` 8), `add_tile`/`remove_tile` on the main
  thread in the scheduler's activate/deactivate budgets (shared with cells, cells first, at least one tile a frame; x20 in burst, the read cap not). `sf_nav::NavRing`
  (`ring.rs`) keeps each tile's outcome for ring-edge coverage and `nav.stats`. A tile the bake left out is built off the frame when
  `NavRingPlugin::live` has a builder (`sf_nav_bevy/src/rebuild.rs`, `ai.nav.rebuild.*`: own threads that live only while one is missing,
  nearest first; `TileState::Building`, not covered meanwhile; `ai.nav.rebuild.enabled` off = holes, on again = built). A disk that
  doesn't answer (`NoTile::Later`) rests them for `retry_s`, `retries` times in a row; a damaged worldspace, a broken kept tile or an
  agent with another tile size costs only itself. The loading screen and the door/save fade wait for the tiles near the arrival
  (`sf_nav_bevy/src/arrival.rs`, hold `"nav"` in `RevealHolds`; `ai.nav.arrival.wait_m` 64, `max_wait_s` 5, 0 = never). A path that ends beside such a tile is "not yet":
  `NavCorridor::awaits_tiles` (`sf_nav_bevy/src/corridor.rs`, from `PathReply::near_end`), `failed` stays unset, an executor's `MoveTo` that stands there gets `NavMoveState::Waiting` (`sf_ai_bevy::nav_move_state`, the game's walks too; no stuck timer), and a change of a tile
  round the path's end or under the goal asks for another path at once; any other mesh change does so once per
  `ai.nav.corridor.far_retry_s` (10 s) at most, on the walker's own tick of that period. Activities and chases wait on it; an activity no longer than
  `interact.activity.way_max_s`. Query service `NavQueryPlugin` (`sf_nav_bevy/src/queries.rs`, core `sf_nav/src/service.rs`): requests
  by `RequestId`, node-budgeted slices on `FixedUpdate`, replies at the next tick. Corridor driver `NavCorridorPlugin`
  (`sf_nav_bevy/src/corridor.rs:189`): `NavCorridor` steps `PathCorridor` in `NavSystems::Corridor` (inside
  `ControllerSystems::Drive`, between `Publish` and `Queries`) and feeds corners into `PathFollower`
  (`sf_controller/src/path.rs:158`) -> `MoveIntent`.
- **Game side** (`mw_walkers_bevy/src/nav.rs:67`, added at `exterior.rs:313`): Recast backend, a mesh for every
  walking agent of the records (shipped: `humanoid`, `bevyrrowind/base/records/nav_agents.ron`; actors path as `humanoid`),
  `NavPlugin`, `NavQueryPlugin`, `NavCorridorPlugin` and `NavRingPlugin`, anchor = the first `Gameplay` streaming
  anchor, draw frame from the floating origin. Tiles the bake left out are built in play
  (`mw_walkers_bevy/src/nav_tiles.rs` `GameTiles`, kept in `<bake store>/nav-live`): the builder is opened with the first tile that is
  really missing, never over a whole bake. A bake that can't be built on (older: no `mw.nav.space` or `mw.nav.agents`; another navmesh
  version) logs one line and its holes stay; one whose tiles have another size than the records' agents now gives a warning
  to bake again and no navmesh at all; without any `nav.tiles` as well there is no navmesh. Debug draw is
  compiled into every build for now (the crate enables `debug`).
- **AI core** (`sf_ai`, Bevy-free): ids, decision `trace`, typed `WorldState`, HTN `Library` and planner (`htn`,
  MTR compare, bounded backtracking), per-actor `DirectiveStack` with `ModernPolicy` (`directive`), `AiSave` shape for
  the `sf/ai` section (`save`), drives (`drive`: `sf.ai.drive`/`sf.ai.consideration` records, IAUS curves, pure
  `arbitrate` at `drive.rs:614` with momentum, minimum commit and the directive floor), and primitive move executors
  (`exec`: `MoveTo`, `Wait`, `Face`, `Traverse`, `OperatorExec`, `PlanRunner` at `exec.rs:589` with dirty-key
  MTR replan, `Library::holds` per-step monitoring and `Pause` resume). `Traverse` (AI12a) crosses one world-graph
  door link: `leg_operators(leg)` = `[MoveTo(depart), Traverse]`; the host feeds `feed_link(LinkInput { state,
  seen })` each tick; `Locked` fails `LinkRefused`, seen (or no feed) holds with `Stop`, the first unseen tick sets
  `ExecOutput::cross` and succeeds. `AiExecPlugin` steps it for `AiExecutor`s (AI12b, below); the game's `GoTo` runs
  it for a goal in another worldspace (AI12d, `directive_drive.rs` `cross_leg`: first route leg, creatures without
  Biped/Weapon flag take none), fed `seen` = a player's view (`logical::seen_at`, the promotion's test) holds the
  body at `depart` or `arrive` (AI12e2): it holds at the door while seen, crosses when unseen and writes
  `AiLinkCrossed`; the host `link_cross::cross_bodies` (exclusive, after the drive) takes the body off its cell with
  `Streaming::despawn_from`, moves the kept placement to `arrive` (overlay + away map) and demotes it there, so an
  Active arrival gets one body through the bodiless spawn, an unloaded one stays tier 0 (`LinkCrossStats`). The drive
  counts crossings, holds (once each) and refusals in `sf_ai_bevy::AiLinkStats` (AI12g): `ai.stats` `links:` line,
  proof line `ai.links: N crossed, M held seen, K refused` (`link_cross::report_links`, on change, <= 1/s). No content
  sends an NPC into another cell yet; the console's `ai.sendto <cell>` does (AI12h, `send_to.rs`): a `Script` `GoTo` to
  the cell's first door front inside, for the selected (else clicked) body, refused with nothing pushed when no route.
- **AI shell** (`sf_ai_bevy`): `AiPlugin`, trace store, `AiLibrary` loaded from records, `ai.select`, optional gizmos,
  and `AiExecPlugin` (`exec.rs:242`: `AiExecutor`, `AiSystems::Execute` in `FixedUpdate` inside
  `ControllerSystems::Drive` before `NavSystems::Corridor`, tunables `ai.exec.*`). A running `Traverse` gets an
  `AiTraversing { link, side, seen }` component (inserted seen, removed when it ends; the host writes `seen`), is fed
  from it and `NavDoorStates`, and its crossing is written as an `AiLinkCrossed` message (AI12b).
  Added by `mw_walkers_bevy::walkers::add` (`walkers.rs:768`); the `sf/ai` save section
  (`sf_save_bevy/src/sections/mod.rs:285`) is registered by `mw_saves_bevy::register` (MA22a): directive stacks
  and tier-0 logical states (`AiLogical`, with their due instants; section v2, MA22b) save and load.
- **What NPCs actually do** (`mw_ai`, Bevy-free; `mw_walkers_bevy/src/walkers.rs`, added at `exterior.rs:229`):
  `WanderVocabulary` + `WanderDriver` (`mw_ai/src/methods.rs:55,156`: HTN tasks `wander` / `do_idle` / `do_walk` over
  `sf_ai::exec::PlanRunner`, `AI_W` idle rolls and PGRD wander destination hints from `wander.rs`) drive ground
  wanderers over the resident navmesh via `NavCorridor` (`walkers.rs:703`), recording decisions into `AiTraces`
  (`AiActor` from `CharacterPlacement`), and falling back to PGRD polyline `PathFollower` walks only for fliers/swimmers
  or unbaked cells (`PathWalkScaffold` removed in MA3).
  A served `Follow` (`AI_F`, `AIFollow`) walks with its leader, the player or an actor (`sf_people_bevy/src/follow.rs`; pace and
  speed `sf_ai/src/follow.rs`, tunables `ai.follow.*` in `sf_ai_bevy/src/follow.rs`): stands within 3.66 m and turns to them, runs past
  6.43 m and as long as the leader is faster than its walk, at most 7.5 m/s; the second follower on 2.74 m farther out. Beside a leader who stands it
  stops early by its glide and keeps its place (`Following::holds`), so the next one behind does not push it on. The corridor
  re-aims with `NavCorridor::move_goal`, which walks on along the old path until the new one is in. It ends by its hours or at its
  end point (`PackageExtra::FollowUntil`: in the named cell, or outside when none is named; a script's is kept by actor and directive in
  `follow_ends.rs` `FollowEnds`, saved as `mw/follow_ends`, not on the body). A follower minds no crowding or
  tailing by its leader (`personal_space.rs`) and says no Hello. Left
  behind, it stays where it stood (tier 0 knows no place of the player's, so it never jumps there) and walks on once they are back.
  Near a drawn weapon a follower is a fighter like everybody (so it can be struck): with no fight of its own `drive_directives` goes on
  serving its `Follow` or `Escort` (`in_company`), the corridor reads its feet from `sf_nav_bevy::NavBody`, and `AiWalks` has
  `sf_ai_bevy/src/fighter.rs` `walk_fighters` steer the fighter by its `MoveIntent` (`NpcSteer`, `NpcLook`). A fight takes over at once,
  and so does a flight (`AiFlight`: a timid one that is struck; a weapon merely drawn frightens nobody): it runs, and once that is over `drive_directives` takes the flight off and the company goes on from
  there (an escort waits there until who it leads comes).
  Through a load door (`follow_doors.rs`; both kinds of body, `AiBody`): `StartTravel.party` (true for doors and paid trips) has the living followers within
  `mw.ai.follow.door_m` (11.43 m; followers of followers too) noted until the fade moves the player; that frame they are taken out
  of their cell and written into the overlay at the landing (so the arrival autosave has them there), and the screen stays black until
  their body stands beside the player (`mw.ai.follow.door_step_m`). Staying: `stayoutside` (hook `StaysOutside`, answered by
  `mw_rpg_bevy`) going inside from the exterior, a fighter against the player, who gives up, and one on the run (`AiFlight`
  not `over`; no fare either), and one a script hid (`hidden.rs`); hidden on the way, they are left at the landing without a body.
  A paid trip is the same move (`TripStarter`: `party` = the plan's `with_followers`); `travel_company` tells the counter whom to charge
  for (`mw_rpg_bevy/src/dialogue/travel.rs`): a fare per head, by route, for who stays outside pays for no trip that lands inside.
  A served `Escort` (`AI_E`, `AIEscort`) is the `GoTo` walk (`sf_people_bevy/src/directive_drive.rs`) without its range: it stands once the one it leads is
  over `ai.escort.wait_m` (6.43 m plus half its size) behind, goes on within `ai.escort.resume_m` (3.57 m), waits when the place is in
  another worldspace (no doors), and finishes at the place with them near. At tier 0 it holds while it leads a player.
  An `AI_W` distance of 0 (shopkeepers, guards: 705 of `Morrowind.esm`'s 2675 NPCs) is a post (`WanderPlanner::keeps_post`,
  `mw_ai/src/wander.rs`): the same `Walker`, which stands, rolls its idles, makes gestures, can be given errands and activities, and
  walks back when it is more than `mw.ai.wander.post_m` off (a walk that fails is tried again, each time after twice the
  wait, up to `post_wait_max_s`). Its post is the directive's saved home and the placement's yaw (`mw_walkers_bevy/src/post.rs`; a script's, or one
  reached after an `AI_T`: where it first serves), for tier 0 too. Turned on the spot (gesture, greeting, talk) it turns back once nobody has the
  pose and it does not look at or talk with the player (`WanderDriver::turn_back` in `mw_ai/src/methods.rs`, `post::attend`). Every turn on the
  spot is a `MoveIntent` with no velocity and a `desired_facing`; the mover turns the body (`sf_controller` `MotionState::goals` / `advance`). Whoever the player talks to (`AiPin(Pin::Dialogue)`) is held standing, facing the player, by the greeting (`greeting.rs` `decide`); only a fight or a flight wins, any other reaction pauses and goes on after the talk (`reaction.rs` `pause`, `resume`). While it stands it is not pushed aside (`Avoider::holds`, `sf_controller_bevy`); in a reaction it steps aside as others do.
  A level's scripted actor is `walkers::Scripted`: no directive gives it a `Walker`.
- **Schedules** (AI11, `superfargoth/docs/specs/ai-schedules.md`): an `AiSchedules` resource (rules + calendar) pushes
  a window's `GoTo` + `StayNear` pair at its edges: tier 0 in its own step, tiers 1-2 in `AiScheduleSystems::Edges`
  (`mw_walkers_bevy/src/schedule_edges.rs`, before the drive, `MorrowindPolicy`: the pair sits above the record
  packages and keeps them), a fresh stack on seed. Between edges no stack is walked, there or in the free-time edges
  (`AiAmbientSystems::Edges`): only when somebody came, went or changed tier, or an edge or key turned. In play the rules are Morrowind's day patterns (MA8,
  `mw_exterior_bevy/src/ai_schedules.rs`: `mw_ai::schedules::ScheduleIndex` built at load, report in the log): shops
  08-20, commoners 07-21, then home to an owned bed (a shopkeeper has an evening there, 20-22, before it lies down);
  publicans, guards and quest NPCs stay vanilla. Those hours are `Do` windows (LF-3): the NPC does one thing after another that
  its place offers for the window's occasion (`work`, `evening`), or stays when nothing fits (`sf_people_bevy/src/doing.rs`
  chooses, `activity.rs` performs; a stay counts from when the body is in place, `ActivityInPlace`). Places and offers are `places.ron`: `mw.ai.place_rule` gives an interior its kind by who is
  placed in it, its furniture and its town, and a street around posts (`mw_ai/src/places.rs`, loaded by
  `mw_exterior_bevy/src/ai_places.rs`); log lines start with `life:`. Nothing refills an emptied cup, so drinks run out.
  `mw.rules.ai.schedules` (on; Classic off) inserts or removes `AiSchedules` live. Each NPC's hours move by its own
  seeded offset within `ai.schedule.offset_max_s` (20 game min either way; `sf_ai::stagger_minutes`,
  `MorrowindSchedules::staggered`, rebuilt live), so a town's shops don't all switch on one minute; a rule by NPC or
  cell (`Who::Npc`, `Who::Cell`) gives one business its own pattern (AIX-1).
  Dev builds reload them live (AIX-3): `schedules.ron` is read from the checkout (AIX-2), and on `RecordsChanged`
  `reload_schedules` rebuilds the index (the AI lab's cast re-fed by its `IndexExtender`) and replaces `AiSchedules`, so
  each NPC re-picks its window and walks there; a reload with record errors keeps the old schedules.
  Shops lock at night (MA8f, Modern, `mw.rules.ai.shops_lock_at_night`; `mw_exterior_bevy/src/shop_locks.rs`): while
  none of a shop's keepers is in a post window, its free street doors read `Locked` in `NavDoorStates` and its keepers
  pass them (`LockOpeners::keepers`); level from the rule's `night_lock`; taverns never. The player's door gate (crime
  lane) is not in the game yet, so only NPC routes see it.
- **Free time: storms** (AI27, `superfargoth/docs/specs/ai-freetime.md`): `mw_exterior_bevy/src/ai_ambient.rs` inserts
  `AiAmbient` (shelterers and public interiors from `mw_ai::AmbientIndex`) and each fixed tick reads storm / rain as the
  storm and rain presets' blend shares (hysteresis 0.5/0.3, 0.6/0.4) and night 19-6 (vanilla; the held torches' hour from
  `Morrowind.ini` `[Weather]`, `HeldDayCycle`, BG-83). When the storm or rain key comes on,
  a wandering commoner outdoors gets an `Ambient` `GoTo` + `StayNear` to the nearest public interior within 60 s
  (`mw_walkers_bevy/src/ambient.rs`), else to the nearest covered spot within 20 m (upward rays, tiers 1-2, from the
  sight ray budget); guards, essential and scripted NPCs stay out. Each leaves at its own minute up to 10 game min after
  the clear. **Lamp rounds** (AI27e, `mw_walkers_bevy/src/lamp_round.rs`): a lamp is a registered interaction light,
  out when unlit; at dusk the lamplighter's `Ambient` `Use(lamp)`s are walked to the navmesh point at each lamp's foot and
  relit with an explicit `VERB_RELIGHT` (a lamp someone lit first refuses it, never toggles), each use then finishes; tier
  0 finishes them inside its step (`LogicalEnv::use_arrived`), so a wait lights the same lamps. The rounds are data
  (`bevyrrowind/base/ai/lamp_rounds.ron`, `mw_ai::lamp_rounds`, AI27f; read through the VFS at `ai/lamp_rounds.ron`, so
  a mod replaces it, and reloaded live in dev builds on `DataChanged` / `RecordsChanged`, AIX-3b, the lab's round kept;
  the new set lights at the next dusk edge): Seyda Neen only, `eldafire` and the 8 hanging lanterns; Balmora's street lamps are glow lights the interaction shell never registers (BG-85). A lantern hung higher
  than the 4 m on-navmesh box is walked to the ground under it, down to `ai.ambient.lamp_hang_max_m` (8 m, AI27e2).
  **Dark by day** (AI27g, `mw.rules.ai.lamps_dark_by_day`, on in Modern): at dawn the lamplighter walks a round of its
  lit lamps and snuffs them (`VERB_SNUFF`); the verb is read from the clock at each lamp (`sf_ai::lamp_act`), each night
  edge ends the previous round. Off: lamps stay lit all day (vanilla).
- **Errands** (AI31, ai.md "Errands"; `sf_ai/src/errand.rs` stages, `sf_people_bevy/src/errand.rs` host, the game says who fights: `Fights`): `StartErrand
  { holder, prop, to: Place | Give }` walks to the navmesh point nearest the prop, picks it up through the one held-prop
  link (`npc_hold::HoldProp`), carries it at walk speed x its carry class's `speed_mul`, and puts it down upright on the
  spot `pick_spot` chose near the anchor (`LetGo { at }`) or hands it over (IN45); `ErrandDone` says `Delivered`,
  `Missing`, `Refused` (Give waited `ai.errand.give_wait_s`) or `Blocked` (no path, no carry use). A fight interrupts the
  carry use (its `on_interrupt` drops it); back in the routine the prop is fetched again. Tier 0 runs none yet (AI32).
- **Slot use** (AI14d, `superfargoth/docs/specs/ai-slots.md`; `sf_people_bevy/src/slot_use.rs`): a serving `UseNear`
  claims a chair through the interaction claim table (`sf_interaction::npc::pick_slot`, only families the body's graph
  loops), walks to its entrance, is pinned on the slot frame with the loop on the `full` montage slot (wander paused,
  senses on), and gets up and releases at the directive's end, a pre-emption or tier 0. A movable chair whose class
  has a use leading into the slot's verb (`chair.pull_out`, IN9b, `lead_in.rs`) is pulled out first (the use's
  slide moves the chair body, the slot follows, the walker's claim is kept) and pushed back (`on_leave`) after the
  exit, before the claim is released; a body without the use clip warns and sits on the unmoved chair. A use with an
  `approach` (IN9b2) is started from that stand spot (behind the backrest): the walker's corridor goes there instead
  of to an entrance, then to the moved chair's entrance; after the exit it walks back to the spot for the push-in
  (spot off the navmesh or no path: from where it stands). No content pushes a `UseNear`
  yet (schedules MA8); the console's `ai.use <tag> [radius]` does (AI14h, `use_verb.rs`: a `Script` `UseNear` at the
  selected or clicked NPC's spot, radius default `mw.ai.use_radius_m`, refused when no slot of the tag in range is one
  its body plays); counters and beds wait for their clips (AN30). What the body is in is
  its base record (`sf.interact.clip_family` `base`, the slot's family's else its kind's; `interaction.ron`): the slot use
  plays its parts (enter, loop, exit; `"{slot}"` = the slot's own clip set at its band and side), `hips_on_top` fits the
  hips to the seat (the skeleton's `hips` tag), and in a base that `sleeps` (the bed) the NPC is asleep (AI14e: no
  sight; loud noise, touch, damage wake it) and wakes as it gets up or demotes. A new base is a record and its clips.
  Still a parallel host to the player's seat rules (2026-12-07): its fallback is its own `ai.slots.pose_blend_s` blend,
  not the action layer's procedural enter (`sf_action/src/pose.rs`); merging the two is the open one-path slice.
- **Swing doors** (AI14f; `mw_walkers_bevy/src/door_pass.rs`): a walker whose corridor crosses a shut swing door within
  `ai.slots.door_probe_m` queues on its doorway slot, stands clear of the leaf's arc, opens it through `ActivateCommand`
  (`open`), walks through and releases (the door closes behind). Doors in `NpcRefusedDoors` (locked, trapped or `OnActivate`-scripted swing doors, AI14f2: the AI12c rule) or
  kept shut by a gate fail the pass (`WalkerDoorRefused`) and retry after `ai.slots.repick_s`; the corridor still runs
  through them (NV10a). A walker holding a chair claim opens without a ticket and the door stays open (BG-100).
  A leaf waits for whoever stands in its path, so every walker in the arc of a swinging leaf steps out of it, and an opener who
  starts inside the arc does so before it opens (BG-408). Creatures without the Biped or Weapon flag open no doors. Fighters
  (combat moves them, not `MoveIntent`) are steered out by `fighters_make_way` (`NpcSteer`, over what their fight asks).
- **Foe or not** (`fighter.rs` `stand_down`): combat marks whoever engages a target `Fighter::hostile` (locks, soft aim). The AI
  takes its own mark (`AiFoe`) back once the fighter has no `AiCombat`, no target and no hostility left; losing sight ends nothing.
- **Death** (`fighter.rs` `end_fight`, called on `Dead` by `mw_walkers_bevy/src/flee_rating.rs`): the fight's components, hurry and search go,
  or they would keep the AI and the law awake (`rest.rs`). `AiCombat` stays, for hosts that read whom it fought.
- **Flight** (AI37's first piece, `sf_ai_bevy/src/flight.rs`; switch `ai.flight.enabled`, off in the game until the owner has seen it, on in scene `level-ai`; off: whoever would run stands, struck or a witness. Death, despawn or `Dormant` ends or parks it cleanly: `release`, `sleep`, `end_flights_of_the_dead`): an `AiFleeRequest` with a known threat puts `AiFlight` on the
  actor and cues one `bark.flee`. It is no hostility (rest, sneak and screen edges never call the person an enemy); the combat drive cannot win while it runs, and the threat
  counts as a concern for sight and hearing. `run_flights` asks `NavQueries` for a `Goal::Away` (`ai.morale.flee_m` from the last known place, that much farther still when struck from beyond it, on the actor's own
  `NavCorridor` class and filter, but over no link: `opt_in` in `mw_player_bevy/src/link_bodies.rs` keeps a walker's own corridor off them too), again when the threat moved `ai.morale.replan_m` or a replaced tile broke the search (`NavError::MeshChanged`); a way that leads past the threat (`ai.morale.clear_m`), or comes more than `ai.morale.nearer_m` nearer to it than they stand, is dropped (struck from afar: asked again for half as much farther, down to `replan_m`, so they run to the end of a street): cornered, as is one already in the farthest corner (the way ends where they stand). Over = standing farther than `rally_m` and unseen for `rally_s`, or `give_up_s` after the
  last blow unless the threat is still at its heels (known within `rally_m`) and it has somewhere to run: the meter forgets the threat and the host walks it home. Walkers: `Phase::Flee` in `mw_walkers_bevy/src/reaction.rs` (runs at `ai.morale.hurry` x walk to `AiFlight::refuge`, stands facing the threat, then
  Return). A promoted fighter (anyone near a drawn weapon): `engage_fighters` (`sf_ai_bevy/src/fighter.rs`) engages it with nobody and steers it (`NpcSteer`) from point to point
  of `AiFlight::way`, `NpcLook` at the threat once it stands; far from the weapon it is demoted and the walker finishes the flight and goes to `AiFlight::home`. Not saved.
  Who else asks for one: a crime's witness or victim (`sf_crime_bevy/src/pursuit.rs` `apply_reactions` asks `AttackAnswers` before a `Fight`; the law always fights), and without
  a temperament (creatures, Classic) the Flee of the sheet (`SetFlee` counts; the record's without a sheet) and health (`mw_walkers_bevy/src/flee_rating.rs`, OpenMW's rating >= 100). Fliers and swimmers have no corridor: they fight on.
- **Perception** (AI8, 2026-11-25; `sf_ai` perception/profile/sight/light/search, `sf_ai_bevy` sight.rs, light.rs,
  hearing.rs): walkers are `AiObserver`s, the player is `Perceivable` (`mw_walkers_bevy/src/sight.rs`); per fixed tick,
  before `ControllerSystems::Drive`: profiles resolve, light is sampled (`AiLightInputs` from `light_inputs.rs`: sky
  with a twilight floor down to -6° sun (MA17), interior AMBI, LIGH lamps, dropped when their placement leaves R0), sight rays batch under `max_rays_per_tick`, `NoiseEvent`s are heard (AI8c3: tier-2
  listeners by `WorldGraph::path_distance` through doors and into other worldspaces, closed doors + `closed_door_m`,
  `hearing.rs` `PortalPaths`; tier 1 straight line in its space; no `NavWorldGraph`: straight line, same space only). A landed hit (`HitLanded`) is an `AiDamaged` (`sf_ai_bevy/src/damage.rs` `add_hits`, set
  `AiPerceptionSystems::Damage`, after combat's `Apply`): the defender is Alerted toward the hit's credit at its feet on
  that tick (MA15b). A body whose chest and head are covered is still seen by a shoulder, hip or knee (`AiSightPoints`, `sf_ai/src/sight.rs` `RayRequest::partial`; only a
  concerned observer within `ai.perception.partial_m` tries them, at `partial_gain` of the gain, BG-378). A target an observer looks for (`AiSeeks` on the observer) concerns it and is noticed `ai.awareness.sought_alertness` times as fast. Until their look both are neutral in the game (gain 0, times 1: `bevyrrowind/base/records/tunables.ron`); the scenes `level-perception*`, `level-ai` and `level-screen-edges` switch them on. Damage and a landed notify (MA15a) force the next tick's sight check. An Alerted actor keeps contact with its target behind its back within `ai.perception.keep_m` of where it last saw it (`AwarenessMeter::keeps`, BG-419). Hostility (AI15a2, `sf_ai_bevy/src/combat.rs`, `AiCombatSystems` after Damage): the victim's temperament answers the hit through the `attacked` concern row: fight back = an `Attacked` entry in `AiHostilities` (by actor key, threat += `AiDamaged::harm`, the game's damage / max health), flee = an `AiFleeRequest` (read by `flight.rs`, next bullet), freeze = nothing; an entry the meter does not place again for `ai.combat.forget_s` is dropped; a hostile target's sight and footsteps are concerned (climb to Alerted); saved in `sf/ai` v6, rebased to the clock on load. The combat drive (AI15b, `decide_combat`, weight 5 in `drives.ron`) acts on it: an NPC with an Alerted or Searching hostile carries `AiCombat` (target, engage/search/hold, LKP, ring radius) and `AiPin(Combat)`, cues one `bark.attack`; walkers run it as `Phase::Combat` (`reaction.rs`: walk to ring range and face, wait on no path, search, Return when the drive drops). Fighters (C17a) are driven by AI15c (`sf_ai_bevy/src/fighter.rs`): inside its ring a walker gets combat's `NpcEngage` (the game promotes it and keeps it while engaged), a fighter is steered to C6's standoff (`NpcSteer`, arrival `ai.combat.arrive_m`) and C6 presses the buttons; sight, hearing and the drive read a `Mover` or an `ActionBody` (`body.rs`). A walker whose strongest entry is Searching stops wandering and searches (`search.rs`: LKP, look,
  widening rings) while the band is held, until the ttl gives up, then decays and wanders again.
- **Who attacks on sight** (BG-428): only a *concerned* observer's awareness rises (`AiWatchful`, `AiConcerning`, or hostile already). The game puts an actor on watch
  while its Fight rating would make it attack from where it stands (`mw_walkers_bevy/src/fight_sight.rs` `watch_whom_it_would_fight`, mark `Aggressive`) and marks it `AiFightsOnSight`; once Alerted,
  the engine makes it hostile (`sf_ai_bevy/src/on_sight.rs` `hostile_on_sight`; not one in flight from the target). The rating is the *modified* Fight of the actor's sheet, a creature's too, so `SetFight`, `ModFight` and a taunt count from
  the next tick on (`mw_rpg_bevy/src/dialogue/fight_disposition.rs`, set `FightSettingSystems`, before Sight); no sheet = the record's. Both read walkers and fighters. A fighter with no fight turns to what it notices (`sf_ai_bevy/src/fighter.rs` `wary_fighters`,
  the walkers' `ReactState` rule, through `NpcLook`).
- **Fights by script** (`StartCombat` / `StopCombat`; `mw_walkers_bevy/src/script_fights.rs`, one message `ScriptFight`, after Damage and before the
  combat decision): a start is a `Script` entry in `AiHostilities` plus Alerted at the target's feet, as a blow does, so someone looking away engages; one running from that target runs on, and fights when it sees them again after the flight;
  already hostile, dead or absent = nothing. A stop drops the actor's fights on both sides, and both forget each other (`AwarenessMeter::forget`), so a
  follower follows on instead of searching. Gap: actor against actor does not come to blows (only the player is a sight target, and a walker's blows
  need a fighter opposite); allies neither join nor stop with it.
- **Tiers** (AI9; `sf_ai_bevy/src/alloc.rs`): the allocator gives each awake `AiActor` an `AiTier` (Full / Reduced /
  Logical, caps per CPU tier) and a staggered `first_decide_tick`. Sight checks at its tier's period (AI9e). The wander
  HTN plans on its decide ticks only (AI9g, `mw_walkers_bevy/src/walkers.rs:840` `AiDecideGate::due` ->
  `ExecContext::decide`, gate in `sf_ai/src/exec.rs:659` `ensure_plan`): Full every `ai.alloc.full_decide_s` (0.15 s),
  Reduced every `ai.alloc.reduced_decide_s` (1 s); a walker whose step ran out stands until then. Operators and events
  (dirty read key, failed precondition, failed walk) run every tick; untiered actors plan every tick; a tier-0 body
  stands (below); the pathgrid fallback is not gated. `ai.tiers` prints the plans of the last second.
  **Tier 0 in the game** (AI10c2, `mw_walkers_bevy/src/logical.rs:318` `add`, FixedUpdate, only with a `GameClock`):
  Enter (`:377`) stores every `AiActor` body with a stack whose `AiTier` is `Logical` or that is `Dormant` (past the AI
  radius, another worldspace, ground not loaded), not `Held`, at its body; Step (`:415`) runs the due states on
  `WorldGraphEnv` (`NavWorldGraph` routes at the walker's walk speed, door states, straight legs until NV12f) with
  `Renewing`, ends feed `AiRuns` and repeats move their extras/home (`:442`); Promote (`:485`) resolves the shell's
  queue on `ViewsEnv` (the `AiViewer` frusta in the active worldspace, `NavMeshes` nearest) and moves each placed
  body (position, zero velocity, `Mover::snap`, corridor goal cleared, wander re-chosen, `GoTo` restarted); a
  placement in another worldspace puts the state back (AI10c3 moves bodies). A marked body stays rendered where it
  stood: `drive` stands it first (`walkers.rs:809`), `drive_directives` skips it (`sf_people_bevy/src/directive_drive.rs`); script
  pushes and late packages `wake` it; a script push to a bodiless tier-0 actor lands on its stored stack (MA2c3a,
  `script_ai.rs` `apply_script_pushes`), and a dead actor reads `GetCurrentAIPackage` -1 (`clear_dead_runs`); the reads' `AiRuns` ride saves as `mw/ai_runs`
  (MA2c3b, `mw_saves_bevy` `AiRunsSave`).
  Proof line `tier0: N logical, Q queued, P placed (X other-space)` (≤ 1/s).
  **Bodies keep their pose across a cell unload** (AI10c3a, `mw_walkers_bevy/src/poses.rs:86` `ActorPoseHook`,
  installed on the actor class at `directives.rs:273`): when an actor placement leaves R0 (not a discard), a body
  that moved more than 1e-3 m on the ground plane or 1e-3 rad of yaw is `PlacementOverlay::move_to` its
  `ActorSpace`, feet and yaw (spawn turn taken off), so it reloads with the cell it stands in and `attach` respawns it
  there; tier 0 re-marks it (Enter). `persist_actor_poses` (`:127`) is the save path (MA22, not wired). Proof line
  `actors: N poses kept at unload` (≤ 1/s).
  **A body that walks into another loaded cell becomes that cell's** (AI10c3b2, `mw_walkers_bevy/src/crossing.rs`):
  `attach` gives each body a `BodyCell` (`:54`) from its ancestor `StreamCell`; `rehome_crossers` (`:178`, `Update`,
  after the streaming drive) compares it with the cell under the body's feet and asks `Streaming::rehome`
  (streaming.md "Re-homing a placement"). On success it writes the pose to the overlay (`poses.rs:178`
  `write_crossing`), then one entity command sets `ChildOf`, the local translation, `Mover.frame_origin` and
  `BodyCell` together, so the drawn position does not move; a refusal changes nothing and is asked again next
  frame. `Held` bodies wait for their release. Gap: a body whose placement no Active list and no overlay entry
  holds is not re-homed. Proof line `actors: N re-homed` (`, M without a held placement` when some wait; ≤ 1/s).
  **A bodiless tier-0 actor's placement follows it** (AI10c3c2a, `mw_walkers_bevy/src/bodiless.rs`): deactivation
  keeps the placement as the overlay holds it (`ResidentActors` away map); `follow_bodiless`, last of the Step chain,
  moves it in the overlay (kept rotation) on the tick a routed, non-following stored actor's logical position enters
  another cell or worldspace, so that cell's next fetch spawns the body there; no body and no state = pruned. Gaps:
  an actor never loaded since start has nothing kept. Into an Active cell (AI10c3c2b1) it gets its body at once:
  the promotion rules pick an unseen spot on the navmesh (else it waits `ai.tier.promote_retry_s`),
  `spawn_bodiless` calls `Streaming::spawn_into` there, and the body is re-marked and promoted like any stored one.
  Proof (AI10c3c2b2): `ai.tier0: N bodies spawned into loaded cells, M kept placements moved` (counts since start in
  `sf_ai_bevy::AiBodilessStats`, also on `ai.stats`).
  Tier 0 core (AI10a, `sf_ai/src/logical.rs`): `LogicalState::step` jumps event to event
  (route arrival, `DirectiveStack::next_deadline`, `LogicalEnv::next_window_edge` hook), each served kind taken up
  through `LogicalTransitions::transition` (StayNear waits in place or walks home, GoTo/Escort walk (not an escort of a player: it holds) and end
  `Completed` at the arrival minute, Follow stands at the leader's logical position, Use walks then holds, Fight holds,
  Custom registered; `validate` fails at load for an unregistered custom kind). Routes advance at walk speed in
  simulated seconds (game ms / `time_scale`), arrival fixed when the route is taken up. `fast_forward` = step + the
  adapter's `FastForwardRules`: Morrowind's is `mw_ai::MorrowindFastForward` (MA7a, `mw_ai/src/fast_forward.rs`:
  a `StayNear` top with radius > 0 is placed on one of OpenMW's `allowed_positions` of its cell's pathgrid, one roll
  seeded by actor key and span end, nudged 5/15/30 % toward a neighbour when the occupancy seam says taken). Time skip
  (MA7b): `advance_sky` records the span in `AiTimeSkips`; next tick the game demotes every awake actor with a stack
  (not dead, knocked down or paralysed) at the span start, `AiTierZero::fast_forward` crosses the whole store with
  `MorrowindFastForward` (live occupancy), and `promote_dark` places every queued body with no view test, retries
  cleared and no per-tick cap (`mw_walkers_bevy/src/logical.rs` module docs, 6). Promotion core (AI10b, `sf_ai/src/promote.rs`):
  `PromoteQueue` holds every actor granted tier 1/2 still tier 0 (pins, then nearest player, then key), tries at most
  `per_tick` a tick, a waiter retried after `retry_s` (skips free, so seen waiters never starve unseen ones);
  `resolve_promotion` places at `position_at(t)` snapped, else back along its route (`backtrack_step_m` up to
  `backtrack_m`), else `PromoteEnv::approaches` (the game's: door fronts `exits_from` the spot's worldspace within
  `mw.ai.promote_door_radius_m`, nearest first, AI12f), only where `PlayerViews::unseen`, else waits; a refused `Use` slot
  claim stands it there. `demote(body, now)` = a fresh `LogicalState`; the allocator alone grants demotion.
  Shell (AI10c1, `sf_ai_bevy/src/logical.rs`; the game's systems above): `AiLogical` holds the states by key, and
  an actor is tier 0 in fact iff stored; its body carries `AiLogicalBody` (`demote_body`). FixedUpdate sets
  `AiLogicalSystems::{Hold, Step, Promote, Cleanup}`, after `AiAllocSystems::Allocate`, before sight and `Drive`: Hold
  pins a held body's `AiTier` to `Logical` and queues the allocator's tier-1/2 grants (its distance and pin); the
  game's Step and Promote systems call `AiTierZero::step` (due index: new states and `until <= now`, leaders before
  followers, followers read leaders through the store) and `AiTierZero::promote` (a body already on its state's spot
  is placed with no view test, else `resolve_promotion`); Cleanup gives a body that left the store its allocated tier
  (staggered). Tunables `ai.tier.promote_*`; `ai.stats` prints a `logical:` line.
- **Greeting** (MA4c2, 2026-11-26; `mw_walkers_bevy/src/greeting.rs`): every awake AI actor steps `mw_ai`'s OpenMW
  greeting machine (`greeting_step`, MA4c1) on the fixed tick in `GreetSystems` (`add` `greeting.rs:271`): Decide
  (`:311`, after `ReactionSystems::React`; asks for the Hello when a greeting starts), the voices' answer
  (`mw_audio_bevy` `say_hellos`, dev only), Apply (`:400`, before `drive_directives`), Hold (`:438`, after
  `ReactionSystems::Apply`: stand + facing). While it holds, the wander and a `GoTo` pause (`walkers.rs` drive,
  `directive_drive.rs`). No voice answer (non-dev builds): the greeting goes Done, no turn. "In combat" is a serving
  `Fight` directive only (`:358`, OpenMW `isInCombat`), not the Alerted band (AI-13: sight latches a seen player at
  Alerted within a second, which reset every greeting); gap: no drive pushes `Fight` yet (MA10 / AI15), so an NPC
  OpenMW would fight greets. A perception reaction still pauses it: in plain view at 1.5 m the NPC reacts, searches,
  walks back to its post, then greets about 2 s after first sight. Proof line on full updates, on change, at most once
  a second (`:393`): `greeting: N in reach (C in combat, P other package, U not seen, H player hidden or dead), G greeting`.
- **Worldspace graph** (MA21, 2026-11-26; `mw_exterior_bevy/src/nav_links.rs`, added next to `mw_doors_bevy::add`):
  `NavWorldGraphPlugin` over `DoorLinks`; each link end's approach point is the PGRD node nearest its arrival, in front
  of the door plane and within `mw.nav.door_approach_m` (4 m), else the arrival (vanilla: 77% of 3656 ends from PGRD);
  classic fade-only flags; links whose door reference NPCs may not cross read `Locked` (static, from the load;
  `refused_doors`, AI12c: lock level > 0, a trap set, or a door script with an `OnActivate` block). An only-locked
  door opens for its owner, its owning faction at rank or its key holder (`DoorOpeners`, MA8g1, Creation Kit rule:
  81 links in vanilla, e.g. every commoner's own house door): the directive drive's `GoTo` route and `Traverse` read
  it per actor, and so does tier 0 (`WorldGraphEnv::with_actor_doors`, MA8g2: a commoner off screen walks home
  through its own door); `ai.sendto` does not yet.
  The pathgrids are the walkers' `Pathgrids`, built once per load (`walkers::shared_pathgrids`, MA21b).

**Idle costs** (`mw_walkers_bevy`): a wanderer asks the navmesh whether it stands on it only when its body, corridor filter or
the tiles changed (`mesh_memo.rs`, counted in `WanderModes::navmesh_asked`). So does who walks to a place by its directive, once it stands there
(`directive_drive.rs`, `DirectiveDriveStats::navmesh_asked`). While a wanderer stands out an idle only the idle's clock moves (`WanderDriver::step_rest`, `sf_ai` `PlanRunner::step_rest`): the same output and trace without the planner's step (`WanderDriver::planner_steps`). `activity::drive_activities` reads a whole body only of those
that run an activity or are to start one (`ActivityBodiesRead`); a host (activity, directive walk, lamp round) asks for a body part through
`performer::ask_for`, which writes `WalkerBody` only for another ask. `slot_use::drive_slot_uses` looks up what seats a body has
clips for at a pick and on the way in, not while it sits (`SeatListsRead`). `ambient::apply_ambient` gathers the held cover spots only while the weather keys shelter. `crossing::rehome_crossers` compares each body's cell with its own and writes a pose out only for one away from home. `light_inputs.rs` keeps the placed lights between ticks (`PlacedLightsRead`). `greeting::decide` steps a greeting at rest on full updates only (`GreetingsRead`). `reaction::react` steps nobody who noticed no one and has nothing to end (`ReactionsStepped`); `mannerism::drive_mannerisms` reads whole only who is due for a look or plays a gesture (`MannerismLooks`). Key to entity goes through one `ActorIndex`
(`actor_index.rs`), kept by observers on `AiActor`; the reader's query decides whether the entity counts. A system that waits for an ask or a component
(`StartErrand`, `WalkerErrand`, `MannerismRun`, `UseAlign`, `AiLinkCrossed`, ...) has a run condition for it; new ones get one too
and a line in `drive_tests.rs` `what_waits_for_a_cause_does_not_run`, which reads each system's last run (the ones that would run there without their condition).

- **Call-outs** (`superfargoth/crates/sf_ai_bevy/src/callouts.rs`): records `sf.ai.callout` say when a hunter speaks (loses, finds, gives up, is hurt, a friend falls); it only sends `BarkCue`s, after `decide_combat`. Read with the concern rows (`load_concern_feeds`). Switch `ai.callouts.enabled`: off, on in the sample. Morrowind: `bevyrrowind/base/records/callouts.ron`; what it has no voice for is a subtitle from `base/dialogue/callouts.ron`.

## Bevy features used
Resources and console commands only; gizmos behind feature `debug`. No Bevy navmesh crate (surveyed in the spec).

## Switches and counters
- **AI off**: console `ai.run [on|off]` (`tai`) turns `AiThinking` on the fixed tick (`sf_ai_bevy/src/think.rs`). Every set that senses, decides
  or steers is in `AiThinkSystems` (one run condition; order nothing against it): a new AI set or drive joins it with `.in_set`. In the
  game: directives, wander, reactions, greetings, activities, lamps, errands, gestures, door passes, tier 0. Outside: slot uses (who sits
  down sits; an approach whose claim lapses picks again), script orders, link crossings in their move, head tracking. console.md "AI off".
`nav.stats` (tiles per class, polys, MiB, queue/tick stats, and a `ring` part: pending, empty, unbaked, waiting, building, built, failed, loaded, dropped, last ms),
`nav.draw tiles|paths|links|off` (outlines along the detail mesh, `TileGeometry::for_each_edge`; `links` = variable `nav.draw.links`,
the generated links and why there is none elsewhere, `sf_nav_bevy/src/link_view.rs`, levels only: the host gives `NavLinkReports`,
`mw_exterior_bevy/src/level/nav.rs` `link_reports`), tunables `ai.nav.ring.*`,
`ai.nav.query.*`, `ai.nav.corridor.*`, `ai.exec.*` (live). Log: `nav ring: N tiles resident in <worldspace> (...)` once
per worldspace. `ai.select`, `ai.trace`, `ai.tiers`, `ai.stats`, `ai.gizmos` and `ai.near [metres]` (what each actor nearby has noticed, whom and how it fights) work in game on `AiActor` entities.
`ai.labels` (off; dev builds draw it) puts two lines over every NPC near the camera: what it does -> where, and why
(directive source, origin, `until HH:MM` / `for N min`), tier colour, path line (`sf_ai_bevy/src/labels.rs` text and
selection, `labels_draw.rs` drawing + `pick_in_view`; Morrowind names `mw_walkers_bevy/src/labels.rs`: nearest seat,
bed or door, interior name, exterior grid; tunables `ai.labels.*`, `mw.ai.labels.place_near_m`). Walkers' physics follows
`--off physics` (`exterior.rs:241`). No nav or AI `--off` part yet.

## Known limits

- Generated links between ledges (`superfargoth/crates/sf_nav_recast/src/links.rs`, limits from the move rules in
  `sf_nav_bake/src/links.rs`): in every synthetic level, in the game only after `bevyrrowind bake --set
  ai.nav.link.enabled=true`. Walkers opt in (`QueryFilter::with_links`) with `ai.nav.link.walkers`: off in the game, on in levels.
- Who may cross what: `sf.ai.moves_of` rows (`bevyrrowind/base/records/moves.ron`; person > class > `npc`, creatures none),
  put in each walker's filter by `mw_walkers_bevy/src/moves.rs`, less a mantle or vault its body has no root-motion clip for.
- Crossing a link (`sf_nav_bevy/src/corridor.rs` `at_link` / `answer_link`, `sf_ai_bevy/src/link_cross.rs`): the corridor
  holds at the link's start, the operator drives an action body over by commands and its own move rules, one body at a
  ledge at a time. A walker borrows that body for the link and keeps its goal; asleep, or after
  `ai.nav.link.loan_s` with no place to stand, it is back at the link's start (`LentBody`,
  `bevyrrowind/crates/mw_player_bevy/src/link_bodies.rs`). A body nobody takes over links (`CorridorBody::crosses_links` false:
  every `NavBody`, a fighter that follows or leads) gets paths on the ground only, whatever its filter says, and leaves a link it
  waits at (nav.md "Links"). A fighter in a fight follows its corridor in its own body when a mesh ray to its target is not clear
  (`sf_ai_bevy/src/chase.rs`, `ai.nav.link.fighters`: on in the game since 2026-12-25, BG-572). A way counts when it ends on the target's
  level, or where one of its openers hits by the picker's own height rule (`Standing::hits`, `MoveReach::goes_to`). With none it
  backs off `ai.combat.unreachable_back_m`, waits and asks again, or takes a target it can reach; one that shoots stays where it shoots from.
  All of it on one floor: level `climb-lab` (scene `level-climb`), proven by `bevyrrowind/crates/mw_exterior_bevy/src/level/climb_lab_tests.rs`.
One anchor (the player), every actor on the `humanoid` agent, synchronous store reads: portals and which body takes which
agent wait for NV5 ([ledger](../../ledger/nav.md)). Only `AI_W` wander and search run on `sf_ai` so far; packages (`MA2`), drives
(`MA4`), Classic awareness (`MA5`) are next. No game noise emitters yet (AI8c2); pitch dark hides fully from sight
(visibility from crime's `DetectionRules` via `AiDetectionRules`, default `StandardDetection`: light, stance, speed, facing; `sf_ai_bevy/src/detection.rs`, LW4b1; the player's sneak mode sets `Stance::Crouched` there, `mw_walkers_bevy/src/visibility.rs`, MA18); Reactions (AI8i, `mw_walkers_bevy/src/reaction.rs`) are a layer over the routine: Searching pre-empts wander, post or level script for any ground actor with a corridor, then the actor walks back to its anchor and facing (its walks borrow an ORCA `Avoider` when it has none, returned at the hand-back, AI8j); Curious turns to face the stimulus and Suspicious walks `ai.perception.react_step_m` (3 m) toward the last-known position, then stands facing it until the band drops (AI8h2). Alerted NPCs do nothing yet. Only a concern climbs the bands (MA4g, ai.md "Who sight concerns"): an observer on watch (`sf_ai_bevy::AiWatchful`; level actors `watchful: true`, the perception lab's guards) or a target that concerns everyone (`AiConcerning`: wanted, trespassing; nothing sets it until crime does); otherwise sight and footsteps stop at `ai.awareness.unconcerned_cap` (0: Unaware, contact refreshed for greetings and head looks), so villagers keep their routine around a lawful player. Who witnessed an event is asked at event time, at any tier: `sf_ai_bevy::AiWitnesses` (`witness.rs`, AI19b) lists every observer within `ai.perception.witness_radius_m` (25 m) nearest first, capped at `witness_max` (32), each with whether it saw the culprit (sight range, cone, visibility, a synchronous chest/head ray), its band and whether it can report; `CrimeWitnesses` is crime's `WitnessQuery` over it. The world's lasting changes (a door opened, a lamp snuffed, a crate destroyed: `sf_interaction` `WorldChanged`, forwarded by `mw_walkers_bevy/src/concerns.rs`) become concerns on `sf_ai_bevy::AiConcernBoard` (`concerns.rs`, AI19c) through the records `sf.ai.concern_kind` / `sf.ai.concern_feed` (framework rows `superfargoth/base/framework/records/sf_ai_concerns.ron`): one per object, merged, capped per cell, forgotten after their ttl; only the witnesses who saw the culprit know who did it. An actor's lasting state is a concern too (AI28b, `sf_ai_bevy/src/actor_concerns.rs`): the player's drawn weapon and sneaking (`mw_walkers_bevy/src/actor_states.rs`) each raise one concern about the player that follows it and ends when the weapon is sheathed or the player stands up (feed rows `actor.weapon_drawn`, `actor.sneaking`; a guard confronts a drawn weapon and investigates sneaking, others glance). Staying within `ai.concern.loiter_r_m` (3 m) of one owner's places for `ai.concern.loiter_s` (30 s) is loitering (AI28c, `sf_ai_bevy/src/loiter.rs`): the game lists the owned doors and furniture near the player (`actor_states.rs`), the concern carries the place's owner, who barks if they see it (kin, employer and guards glance); another owner's place restarts the clock, leaving ends it. Standing within `ai.concern.personal_r_m` (1.2 m) of one NPC for `ai.concern.crowd_s` (3 s) is crowding, staying within `ai.concern.tail_r_m` (5 m) of one who walked `ai.concern.tail_travel_m` (8 m) for `ai.concern.tail_s` (12 s) is tailing (AI50, `sf_ai_bevy/src/personal_space.rs`; the player body carries `AiPersonalSpace`): the concern carries that NPC as owner, so only it answers, barking first and confronting once pressed `ai.concern.press_s` (8 s) longer, bent by its temperament (fight walks up at once, freeze watches, flee leaves). Morrowind's answers over the framework rows are `bevyrrowind/base/records/reactions.ron` (MWR1a: a faction's members answer for its property as the framework's kin do), and `mw.rules.ai.reactions` off (Classic, `mw_walkers_bevy/src/reactions.rs`) loads no concern tables at all. What an NPC would do about one is the record table `sf.ai.concern_rule` (AI20a, `sf_ai/src/concern_rules.rs`): concern kind x the NPC's relation to it (owner, kin, employer, faction, stranger, guard; the game answers) x whether it saw the culprit -> a rung of the ladder Ignore, Glance, Bark, Investigate, Confront, Report, Tidy, Flee (no row = Ignore), then bent by the NPC's temperament (AI49, `sf_ai/src/temperament.rs`: `confront` keeps it, `fight` walks up instead of calling out, `test` calls out instead of looking, `freeze` only watches, `flee` gets away instead of confronting; the game picks one per NPC from its record, else its class, `bevyrrowind/base/records/temperaments.ron`, in `mw_walkers_bevy/src/relations.rs`; `mw.rules.ai.temperament` off = Classic, none). `sf_ai::notice` (AI20b) turns a noticed concern into an act: Glance and Bark are overlays; heavier rungs feed the weight-2 `notice` drive (framework drive records `superfargoth/base/framework/records/sf_ai_drives.ron`; it beats the directive's floor only above severity ~0.38) and a win pushes a `Reaction` `Investigate` directive (above free time, below memory goals) for `ai.notice.investigate_min` game minutes; each NPC notices a concern again only after `ai.notice.repeat_s`. Who finds which concern is `sf_ai_bevy::AiDiscovery` (AI21, `discovery.rs` over `sf_ai/src/discover.rs`): a full-detail NPC tests the nearest `ai.discover.max_checks` concerns within 15 m by queued rays (at most 2 each), a reduced one notices what is within 8 m of it (its room), an off-screen one finds every concern within 12 m of the place its schedule brought it to (`ai.discover.edges_per_tick`, 64, such arrivals a tick, the rest the next ticks, so a town changing shift on the hour is no hitch; BG-143); the same concern leads to the same act on every tier, and every notice is an `AiNoticed` message. What an NPC says about it is a `BarkCue` (AI30, `sf_ai_bevy/src/barks.rs`): a Bark act says the concern kind's `say` concept (data on `sf.ai.concern_kind`: trespass and loitering `bark.intruder`), else the generic `bark.notice` with the kind as `event.reason`; a Flee rung says `bark.flee` (Alarm); glances, heavy rungs and off-screen actors say nothing (a Glance, and the Flee stand-in, turns the NPC's head to the concern's place for `ai.notice.glance_s` (3 s) instead: AI20g, `sf_ai_bevy/src/glance.rs`, read by the game's head tracking ahead of the player; a concern about the player keeps the player target); the dialogue's bark queue in the game's rpg host picks, gates and voices the line (Morrowind's Voice topics; `bark.notice` has no Morrowind line). The framework's relation is owner (the concern's owning actor) or stranger; the game answers through `mw_ai::relations::MwRelations` (AI21c, filled as NPCs spawn by `mw_walkers_bevy/src/relations.rs`): owner, else guard (class Guard, whoever owns it), else faction-mate (the object's owning faction, its owning NPC's or the actor's), else stranger; kin and employer are not read yet. The game runs it every fixed tick (`mw_walkers_bevy/src/concerns.rs`, AI21b) with the drives from the builtin mod (reloaded with the records in dev builds, `mw_exterior_bevy/src/ai_concerns.rs`); an NPC with an investigation walks to the place and stands there until its time runs out, then resumes its routine (`directive_drive.rs`). See `bevyrrowind/docs/ROADMAP.md` 3.9/3.10.

## Specs
`superfargoth/docs/specs/nav.md`, `ai.md`, `ai-as-built.md`, `orca.md`; `bevyrrowind/docs/specs/ai-adapter.md`,
`actors-adapter.md`.

Who knows of which deed (AI13, AI43): `sf_ai_bevy/src/memory.rs` over `sf_ai/src/memory.rs`; `AiDeedDone` in, `AiNewsTold` out (its `cue` makes it two people talking aloud, `sf_rpg::exchange`), off by `ai.memory.enabled`, on in the sample (`sf_sample/src/word.rs`). Spec: `superfargoth/docs/specs/ai-memory.md`.
