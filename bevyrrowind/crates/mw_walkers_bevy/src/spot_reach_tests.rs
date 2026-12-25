//! Where an activity has its body stand, and the walk there ([`sf_people_bevy::activity`], "Jobs"): real Balmora's baked navmesh, and
//! made-up floors.

use sf_nav::{
    DEFAULT_EXTENT, Goal, GridBackend, GridCell, GridConfig, JobState, NavBackend, PathJob, PathQuery, PathStatus, PolyFlags, QueryFilter, SliceBudget, TileKey,
    ClassTiling, RegionFrame, RingLayout, TileState,
};
use sf_nav_bevy::{BakedNavRing, NavMeshes};
use sf_nav_recast::{RecastBackend, RecastConfig};

use super::*;

const THINGS: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
    define(kind: "sf.interact.landmark", id: "t_brazier", value: (is: "glow")),
    define(kind: "sf.interact.activity", id: "t.pace", value: (bases: ["loiter"], spot: (away_m: (3.0, 8.0)), moves: [(rest: (60.0, 60.0))])),
    define(kind: "sf.interact.activity", id: "t.glow", value: (
        bases: ["loiter"], roles: {"it": landmark(is: "glow", within_m: 12.0)}, spot: (before: "it", off_m: 1.2), moves: [(rest: (60.0, 60.0))],
    )),
]"#;

/// A lane 4 m wide along X through home. Beside it, past a gap no step crosses, there is floor too (a ledge, a roof: the
/// navmesh has them, and nobody gets there).
fn lane(app: &mut App) {
    let mut nav = GridBackend::new(GridConfig { cell_size: 0.5, tile_cells: 80 }).unwrap();
    let rows: Vec<String> = (0..80).map(|z| if z == 35 || z == 44 { "#".repeat(80) } else { ".".repeat(80) }).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    let cell = |c| (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK));
    nav.insert_rows(&nav_ws(), mw_bake::nav::HUMANOID, 0.5, &rows, cell).unwrap();
    app.insert_resource(NavMeshes(Box::new(nav)));
}

fn doing_now(app: &App, e: Entity) -> String {
    let at = app.world().get::<Mover>(e).unwrap().loco.position;
    format!("{:?} {:.1} m from home", activity(app, e).map(WalkerActivity::doing), at.delta_f32(home()).length())
}

/// Some steps off is where the body gets to by walking them: not floor it has no way to (real Balmora, 2026-12-08: 40 of 64
/// walks to a spot never arrived).
#[test]
fn a_spot_some_steps_off_is_one_the_body_walks_to() {
    let mut late = Vec::new();
    for run in 0..8 {
        let (mut app, _) = room(THINGS);
        lane(&mut app);
        let npc = sitter(&mut app, NPC, Vec3::new(-1.0, 0.0, 0.0));
        for _ in 0..=run {
            app.update();
        }
        run_activity(&mut app, NPC, "t.pace");
        // 8 m at 1.5 m/s, and the turn.
        if !until(&mut app, 10, |app| activity(app, npc).is_some_and(|a| a.doing() == "wait")) {
            late.push(doing_now(&app, npc));
        }
    }
    assert!(late.is_empty(), "{} of 8 never arrived: {late:?}", late.len());
}

/// A thing it has no way to: it says so at once, instead of standing where the way ends until something else is chosen.
#[test]
fn a_walk_that_cannot_arrive_fails_at_once() {
    let (mut app, _) = room(THINGS);
    lane(&mut app);
    super::super::mannerism_tests::light(&mut app, "t_brazier", 900, Vec3::new(0.0, 0.0, 7.0));
    let npc = sitter(&mut app, NPC, Vec3::new(-1.0, 0.0, 0.0));
    app.update();
    run_activity(&mut app, NPC, "t.glow");
    assert!(until(&mut app, 5, |app| !results(app).is_empty()), "{}", doing_now(&app, npc));
    assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
}

/// The table of tiles round the lane's: all there, but the next one along Z is `next`.
fn next_tile(app: &mut App, next: TileState) {
    if !app.world().contains_resource::<BakedNavRing>() {
        let dir = tempfile::tempdir().unwrap();
        let layout = RingLayout {
            classes: vec![ClassTiling { class: mw_bake::nav::HUMANOID, tile_size: 40.0 }],
            regions: std::collections::BTreeMap::new(),
            default_regions: vec![RegionFrame { region: 0, origin: home() }],
        };
        let store = sf_bake::Store::open(dir.path()).unwrap();
        app.insert_resource(BakedNavRing::new(store, Arc::default(), layout, None));
    }
    let mut ring = app.world_mut().resource_mut::<BakedNavRing>();
    for (x, z) in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))) {
        let state = if (x, z) == (0, 1) { next } else { TileState::Resident };
        ring.ring_mut().settle(TileKey { ws: nav_ws(), class: mw_bake::nav::HUMANOID, region: 0, x, z }, state);
    }
}

/// The same walk while a tile beside its end is being built: it waits. A build that fails ends the walk as if the tile had
/// never been there; one that never ends, the time an activity has to get there.
#[test]
fn a_walk_that_ends_at_a_tile_being_built_waits_for_it() {
    for fails in [true, false] {
        let (mut app, _) = room(THINGS);
        lane(&mut app);
        next_tile(&mut app, TileState::Building);
        if !fails {
            app.world_mut().resource_mut::<InteractionSettings>().0.activity_way_max_s = 20.0;
        }
        super::super::mannerism_tests::light(&mut app, "t_brazier", 900, Vec3::new(0.0, 0.0, 7.0));
        let npc = sitter(&mut app, NPC, Vec3::new(-1.0, 0.0, 0.0));
        app.update();
        run_activity(&mut app, NPC, "t.glow");
        assert!(!until(&mut app, 15, |app| !results(app).is_empty()), "{:?}", results(&app));
        assert!(app.world().get::<sf_nav_bevy::NavCorridor>(npc).unwrap().awaits_tiles());
        if fails {
            next_tile(&mut app, TileState::Failed);
        }
        assert!(until(&mut app, 8, |app| !results(app).is_empty()), "{}", doing_now(&app, npc));
        assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
    }
}

/// The baked navmesh of real Balmora, `tiles` tiles round `at`. `None` without an install or a bake.
fn balmora(at: Vec3, tiles: i32) -> Option<RecastBackend> {
    let mw_testkit::Baked { store, manifest } = mw_testkit::bake()?;
    let mut nav = RecastBackend::new(RecastConfig::new(mw_bake::nav::base_classes())).expect("a navmesh");
    let size = mw_bake::nav::base_classes()[0].tile_size();
    #[allow(clippy::cast_possible_truncation, reason = "tile numbers")]
    let (x, z) = ((at.x / size).floor() as i32, (at.z / size).floor() as i32);
    for (x, z) in (x - tiles..=x + tiles).flat_map(|x| (z - tiles..=z + tiles).map(move |z| (x, z))) {
        let key = TileKey { ws: mw_world::ids::exterior(), class: mw_bake::nav::HUMANOID, region: mw_bake::nav::REGION, x, z };
        let tile = store.get(&manifest.get(sf_nav_bake::TILES, &sf_nav_bake::tile_subject(&key))?).ok()?;
        if let Some(t) = sf_nav::BakedTile::decode(&tile).expect("a baked tile") {
            nav.add_tile(key, &t.blob).expect("a tile");
        }
    }
    Some(nav)
}

#[test]
#[ignore = "measurement: how far the walk to a spot a few metres off is in real Balmora"]
#[allow(clippy::print_stdout, clippy::cast_precision_loss, reason = "a measurement")]
fn measure_walks_to_spots_in_balmora() {
    const N: u32 = 360;
    let Some(nav) = balmora(Vec3::new(-290.0, 8.0, 205.0), 5) else { return };
    let ws = mw_world::ids::exterior();
    let loc = |p: Vec3| Location::new(ws.clone(), WorldPos::from_f64(p.as_dvec3()));
    for from in [[-301.55, 11.89, 232.56], [-301.5, 11.9, 234.9], [-336.2, 7.4, 223.6], [-323.7, 7.3, 241.3], [-284.5, 2.6, 189.0], [-240.1, 2.5, 191.3], [-342.5, 13.9, 183.8], [-354.2, 13.8, 180.4], [-324.6, 8.7, 178.9], [-224.2, 5.8, 179.9]] {
        let from = Vec3::from_array(from);
        let (mut off_mesh, mut partial, mut failed, mut straight, mut walks) = (0, 0, 0, 0, Vec::new());
        let start = nav.nearest(&loc(from), mw_bake::nav::HUMANOID, DEFAULT_EXTENT, &QueryFilter::default()).expect("on the mesh");
        for k in 0..N {
            let turn = (k as f32 * 0.618_034).fract() * std::f32::consts::TAU;
            let off = 2.0 + 6.0 * (k as f32 * 0.754_877).fract();
            let want = from + bevy_math::Quat::from_rotation_y(turn) * Vec3::Z * off;
            let filter = QueryFilter::default();
            let Some(n) = nav.nearest(&loc(want), mw_bake::nav::HUMANOID, DEFAULT_EXTENT, &filter) else { off_mesh += 1; continue };
            let to = n.loc.pos.to_f64().as_vec3();
            if (to - want).with_y(0.0).length() > 0.15 {
                off_mesh += 1;
                continue;
            }
            // As the host asks ([`sf_people_bevy::errand::ErrandWorld::straight`]).
            let ray = nav.raycast(&start, &n.loc, &filter).is_ok_and(|r| !r.hit && r.polys.last() == Some(&n.poly));
            straight += u32::from(ray);
            let mut job = PathJob::new(PathQuery::new(mw_bake::nav::HUMANOID, loc(from), Goal::Point(loc(to)), filter));
            match nav.find_path(&mut job, &mut SliceBudget::unlimited()) {
                JobState::Done(p) if p.status == PathStatus::Complete => {
                    let at: Vec<Vec3> = p.waypoints.iter().map(|w| w.pos.to_f64().as_vec3()).collect();
                    let len: f32 = at.windows(2).map(|w| (w[1] - w[0]).with_y(0.0).length()).sum();
                    walks.push((len, (to - from).length(), to.y - from.y));
                }
                JobState::Done(_) => {
                    assert!(!ray, "straight to {to}, and no way there");
                    partial += 1;
                }
                _ => failed += 1,
            }
        }
        walks.sort_by(|a, b| a.0.total_cmp(&b.0));
        let over = |m: f32| walks.iter().filter(|w| w.0 > m).count();
        println!("{from}: {} walks, {partial} partial, {failed} failed, {off_mesh} off the mesh; {straight} straight; over 10 m {}, over 16 m {}, over 30 m {}, over 60 m {}; longest {:?}", walks.len(), over(10.0), over(16.0), over(30.0), over(60.0), walks.last());
    }
}
