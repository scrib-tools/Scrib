# Row 5: state (2026-12-23)

A, the link view, is built (a312790e). B, the level `climb-lab`, is being built by the session ending in `yZCapec5`; if this branch has
been quiet for over an hour, it is yours. Removed with this folder by the last slice.

## Findings for B, from the builder of A (read, not run; they win over the design below)
- Hostile fighter: no NPC id with a high Fight rating is known in the repo, and hitting a guard may start the crime flow. So: a generic
  `hostile: bool` on `sf_level::Actor` (sf_level/src/lib.rs, beside `watchful`, serde default), applied in `script` in `level/actors.rs`
  (~253) by `Option<&mut FightSetting>` in the `fresh` query, `fight = 255`. The struct literal in the actors.rs test (~487) needs the field.
  Test it with made-up ids, like `watchful_level_actors_come_on_watch`.
- Ids already in the repo: creature `nix-hound` (`creature-lab`), climber `dralcea arethi` (`ai-lab`), fighter `elone`. Records, movers and
  mantle clips need an `#[ignore]`d install test.
- Kit: `key:` is optional (`first-person.kit.ron`), leave it out. `nav.draw.links` is a console variable, not in the catalog: the check-bindings
  test accepts it apart, as `village_tests.rs` does for `ai.labels`.
- Ground about 72 x 56 m, so that a creature can back off 12 m on every side.
- Ramps climb toward -z: `yaw: 180` at z -5.247 meets the box.
- Level scenes open on the free camera; F11 drops the player under it. Watch the rounds from `overview` first.
- `PlaceRef::At(Location)` takes an absolute `[x, y, z]`; its RON spelling is unverified, parse it in a test first.
- Tests to copy: `a_levels_link_reports_match_its_tiles` in `level/nav.rs` (rules, `with_links`, `build_with`, `link_reports`, no install).

# Row 5: link view + `climb-lab`. (?) = not verified. Nothing was built or run.
Abbrev: NB=superfargoth/crates/sf_nav_bevy/src, LV=bevyrrowind/crates/mw_exterior_bevy/src/level, B=bevyrrowind/base.
Two commits: (A) link view, (B) level + tests + texts.

## A. Link view
**Seam.** `NavMeshes` is a `Box<dyn NavBackend>` (NB/lib.rs, not clonable) and `link_report` (sf_nav/src/backend.rs:362) needs the
tile's `TileInput`, which only the level still has. So a host resource in new `NB/link_view.rs`:
`trait LinkReports: Send+Sync { fn report(&self, key:&TileKey) -> Option<Result<LinkReport,NavError>>; }`,
`struct NavLinkReports(pub Arc<dyn LinkReports>)`. No new dependency (bevy_tasks is there).
Host: LV/nav.rs `add` (after `build_with`): struct holding `Arc<LevelGeometry>`, the `built_with` HUMANOID config, `areas()`, own
`RecastBackend` (link_report is `&self`, needs no tiles). `LevelGeometry::tile_input` (private, same file) wants a `NavTileBounds`;
make it as `NavBake` does, with `cfg.input_margin()` (?: find the constructor in sf_nav_bake/lib.rs) and set tile_x/tile_z as it does.
Use `built_with`, not `classes()`: the latter has no links. Real world: no source, one line "nav.draw links: no geometry in
this run (levels only)". World links are off (`ai.nav.link.enabled`), so nothing is lost.

**Task.** `Update` system, runs only while the view is on. Cache `BTreeMap<TileKey, Pending(Task)|Done(LinkReport)|Failed>`:
tiles from `tile_summaries()`, shown worldspace, HUMANOID, in range, nearest first, max 2 in flight on `AsyncComputeTaskPool`,
polled with `check_ready` (pattern: sf_groundcover_bevy/src/lib.rs:71,398). Redone only if the tile left residency or
`NavLinkReports` changed (`is_changed` clears all); switching off keeps it. ~10 ms per tile (nav.md) off the frame; 6-9 tiles here.

**Switch.** Console var `nav.draw.links` (bool, false), `add_console_var` as sf_ai_bevy/labels.rs:326: a kit Toggle binds it by
`tunable:` like `ai.labels`. `nav.draw links` flips the same var: remove `"links"` from `not_built` (NB/console.rs:35), add a
match arm; `off` clears it. Do not reuse the name `nav.links` (existing command, console.rs:98).
A test expecting "not built yet (NV9)" may exist in NB/tests.rs (?).

**Drawn** (NB/gizmos.rs, feature `debug`; positions = tile origin via `NavDrawFrame` + region-local point, as `draw_tile`; the origin
comes from `tile_geometry(key).origin`, read once per finished report, not per frame):
- link: arc a->b with a tick at b; mantle green, vault cyan, drop orange, jump magenta.
- refusal: red post 0.3 m at the sample, `Gizmos::text` facing the camera (sf_ai_bevy/gizmos.rs `draw`) only within 8 m:
  "too high", "too low", "too deep", "no landing", "blocked", "full". `Duplicate` is counted, never drawn (it is not a refusal to a player).
- console on switching on and on each finished batch, one line, also the headless check:
  `nav.draw links: 7 tiles, 84 links (mantle 40, drop 44), refused: too high 24, too deep 12, ...; mantle green, vault cyan, drop orange, jump magenta, refused red`.
- `NavDrawn` gets `links`, `refused`. Note a refusal is per sample and direction: a 3 m wall says "too high" from below AND may carry a drop from above.
Tunable: `nav.draw.links_range_m` 30 (5-200, Guess), declared in NB, bound live, in mw_devtools_bevy/src/perf/tunables.rs `CATALOG`. The
8 m label range and 2 in flight: `// tunables: const (debug layout)` / (capacity).
Tests (NB): fake `LinkReports`; off = never called; on = each tile once, over many frames; replaced source = again; log line counts.

## B. Level
`needs_nav` is true (actors). Links are always on in levels (`with_links`, exterior.rs:491). `stand_ins_on` (level.rs:207) already
turns `ai.nav.link.walkers` on at preset layer; add `ai.nav.link.fighters` there once row 3 has declared it (not in the tree when I read).
`B/levels/climb-lab.ron`:
```ron
(
    name: "climb-lab",
    description: "tops at 1, 2 and 3 m and a 5 m pillar: people climb, a creature goes round by the ramps",
    hour: Some(10.0), weather: Some("clear"), player_held: ["iron longsword"],
    cameras: [
        (name: "overview", eye: (0.0, 11.0, 20.0), target: (0.0, 1.0, -1.0)),
        (name: "ramps", eye: (3.0, 8.0, -18.0), target: (3.0, 1.0, -2.0)),
    ],
    spawns: [
        (name: "start", at: (0.0, 0.0, 12.0)),
        (name: "climber", at: (-12.0, 1.0, 0.0)),
        (name: "creature", at: (-18.0, 0.0, -12.0)),
        (name: "hostile", at: (18.0, 0.0, -14.0)),
    ],
    objects: [
        (name: "floor", shape: Ground(size: (48.0, 40.0))),
        (name: "top-1m", shape: Box(size: (5.0, 1.0, 5.0)), at: (-12.0, 0.0, 0.0), material: Green),
        (name: "top-2m", shape: Box(size: (5.0, 2.0, 5.0)), at: (-2.0, 0.0, 0.0), material: Yellow),
        (name: "ramp-2m", shape: Ramp(width: 2.0, rise: 2.0, angle: 20.0), at: (-2.0, 0.0, -5.247), yaw: 180.0, material: Yellow),
        (name: "top-3m", shape: Box(size: (5.0, 3.0, 5.0)), at: (9.0, 0.0, 0.0), material: Orange),
        (name: "ramp-3m", shape: Ramp(width: 2.0, rise: 3.0, angle: 25.0), at: (9.0, 0.0, -5.717), yaw: 180.0, material: Orange),
        (name: "pillar-5m", shape: Box(size: (3.0, 5.0, 3.0)), at: (17.0, 0.0, 0.0), material: Red),
    ],
    actors: [
        (id: "dralcea arethi", spawn: "climber", ai: true),
        (id: "<creature>", spawn: "creature", ai: true),
        (id: "<hostile npc>", spawn: "hostile", ai: true),
    ],
)
```
Tops are 5-6 m apart: over the 2.8 m jump, and no 1 m step from the 2 m top to the 3 m one. Pillar: above mantle 2.25, below-drop 5 > 3.9.
Do NOT name the hostile's spawn `sparring*`/`dummy*`: mw_player_bevy/dummy.rs:100 makes those duelists that ignore nav.

**Routine across links: possible today with data only.** `path` and `steps` are NOT: they use a straight `PathFollower`
(LV/actors.rs `drive`, LV/steps.rs `walk_and_stand`) and `script` removes `Walker`. An `ai: true` NPC on a schedule is: `PlaceRef::At(Location)`
(sf_ai/src/schedule.rs:113) is a fixed place, `anchor_place` passes it (mw_ai/src/schedules.rs:494), at each window edge the stack gets
`GoTo` + `StayNear`, driven over `NavCorridor`; `link_bodies::opt_in` lets that corridor use links. No existing record uses `At` in RON, so
parse it in a test first: `WorldPos` reads an absolute `[f64;3]` in text (sf_coords/serde_impl.rs:22), RON spelling (?).
New `B/records/climb_lab.ron` (is the folder globbed, as village.ron is? (?)): `define(kind: "sf.ai.schedule", id: "climb.rounds", value: (windows: [...]))`,
24 one-hour windows cycling 1 m -> 2 m -> 3 m:
`(from: "10:00", to: "11:00", place: At((worldspace: "level/climb-lab", pos: (-2.0, 2.0, 0.0))), act: Stay(radius_m: 0.5)),`
(1 m = (-12,1,0); 3 m = (9,3,0); last window 23:00-24:00.) An edge may be staggered per actor (`stagger_minutes`) (?).
New `B/ai/labs/climb-lab.ron` (read for any level, `ai_lab::wire`):
`(edge_lead_min: 2, schedules: [(actor: "dralcea arethi", pattern: "climb.rounds")], day: (speeds: [30.0, 120.0], hours: {"start": 10}))`.
One hour = 2 min, 30 s at x4. dralcea arethi passes the quest vetoes (ai-lab comment).
**Creature:** labs schedules take NPCs only (LV/ai_lab_data.rs `actor`), so no fixed rounds; it shows "goes round" by chasing. `B/records/moves.ron`
row `creature` = `()` = no moves. Needs a hostile, walking creature. **Hostile:** any `ai: true` NPC with high Fight (fight_sight.rs:127).
Both ids are (?): no install here. The builder picks from ids already in repo tests/levels and an `#[ignore]`d install test checks
kind, Fight and ground mover. If both chase at once the look is muddled: they start in opposite far corners; no code for it.

`B/levels/climb-lab.kit.ron`:
```ron
Kit(
  title: "Climb lab",
  sections: [( name: "Links", rows: [
    Toggle( id: "links", label: "Show links and refusals", tunable: "nav.draw.links", key: "Alt+5" ),
    Toggle( id: "walkers", label: "Walkers use links", tunable: "ai.nav.link.walkers", key: "Alt+6" ),
    Toggle( id: "fighters", label: "Fighters use links", tunable: "ai.nav.link.fighters", key: "Alt+7" ),
    Choice( id: "speed", label: "Day speed", action: "day.speed", options: ["Normal", "Fast (x4)"], key: "Alt+8" ),
  ])],
  checks: [( id: "AI-CLIMB", look_for: "<Do line below>", questions: [ <Q1-Q4 below> ])],
)
```
`fighters` must exist first: an unknown tunable is a load error (`check_bindings`).

## Headless proof (no install): new `LV/climb_lab_tests.rs`, `#[cfg(test)] mod` in level.rs
Copy LV/nav.rs tests: `a_level_gets_links_and_an_override_changes_them` (rules from a `MemSource`, `with_links`, `build_with`, tempdir store)
plus `perception_lab_gets_a_navmesh...` (`find`, `insert`, `find_path_now`). Load into a `RecastBackend` made with the linked classes;
filter `QueryFilter::for_class(&areas(), HUMANOID).with_links()`; kinds on a path via `poly_link` (`route`, sf_nav_recast/links_tests.rs:97).
1. floor (-12,0,6) -> 1 m top: Complete, has Mantle; back: Drop. Without links: not Complete.
2. floor (-2,0,8) -> 2 m top: Mantle; without links (the creature): Complete by the ramp, longer.
3. floor -> 3 m top: Complete; every link in the tiles has `b.y < 2.6` where kind is Mantle, i.e. none lands on the top. Do NOT assert "no
   link on the path": a body may mantle the low SIDE of a ramp and walk on. Without links: Complete by the ramp.
4. pillar top: not Complete from the floor (Partial or GoalOffMesh), with and without links; its report has TooHigh and TooDeep.
5. every `At` in climb.rounds is on the mesh within 0.3 m; each consecutive pair Complete with links.
6. kit parses, `check_bindings` against `catalog_store()` plus `nav.draw.links` (LV/kit.rs first-person test); scenes.ron names level + check.
Real AI walking the rounds: `LiveLevel::open("climb-lab", "overview", &[])` (LV/live.rs) skips without install and bake. Crossing itself is
already covered by link_bodies_tests.rs `two_walkers_mantle_a_ledge...`.

## Texts
scenes.ron, after `level-ai`: `(name: "level-climb", level: "climb-lab", camera: "overview", hour: 10.0, description: "Climb lab: tops at 1, 2 and 3 m, a 5 m
pillar; a walker on rounds, a creature that cannot climb, a hostile fighter", look_for: "people climb and drop, the creature takes the ramps", flags: ["--weather", "clear"], checks: ["AI-CLIMB"]),`
visual-checks.md: `AI-CLIMB | awaiting owner | [ai](visual-checks/ai.md) | people climb to the tops, a creature goes round (scene level-climb, NV9)`.
visual-checks/ai.md, format of AI-22 (Kind / Do / Q / Status; next free number (?)):
- Do: day speed x4, watch the walker one round from `overview`; then stand on the yellow 2 m top until both enemies come; then the green 1 m top. Alt+5 shows links.
- Q1: Does the walker climb onto the green and yellow tops with a real climbing move, and reach the orange one by its ramp?
- Q2: On the yellow top: does the fighter climb up to you while the creature runs round to the ramp?
- Q3: On the green top (no ramp): does the creature give up and back off instead of standing under you staring?
- Q4: With Alt+5, can you tell where people may climb and why the red pillar has no way up?

## Census, risks
- One new tunable (one Guess), no hardcoded content: places, schedule, cast, kit are files. "One more needs: a line in the level and the schedule."
- Docs: nav.md "Debug draw", wiki nav-and-ai.md, test-levels.md section.
- Risks: ids (?); `At` RON spelling (?); the 2 m mantle must beat the ramp by cost (8 m + length vs ~22 m, close to the south side only; test 2 decides);
  Q3 depends on row 3's "no path" behaviour for creatures (?); level nav holds HUMANOID tiles only, so the creature plans with a human's radius;
  other agents hold level.rs and corridor.rs now: B's two lines in level.rs wait for them.
