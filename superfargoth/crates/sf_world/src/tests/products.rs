//! Grid products (streaming.md "Grid products"): planning from the scheduler's anchors, hysteresis,
//! the fetch cap, the shared main-thread budgets, cancels, door prefetch, linger and burst. An 8 m
//! grid at the origin; load 16 m, unload 24 m.

use glam::{DVec3, Vec2, Vec3};
use sf_coords::{WorldPos, WorldTransform};

use super::ws;
use crate::*;

const P: ProductId = ProductId("test.tiles");

fn config(fetches: u32) -> ProductConfig {
    ProductConfig { radii: RingRadii::new(16.0, 24.0), fetches_in_flight: fetches }
}

fn grids() -> ProductGrids {
    ProductGrids { worldspaces: std::collections::BTreeMap::default(), default: vec![ProductGrid { origin: WorldPos::ORIGIN, tile_size: 8.0 }] }
}

fn scheduler(fetches: u32, linger_secs: f64) -> Scheduler {
    let mut s = Scheduler::new(SchedulerConfig { linger_secs, ..SchedulerConfig::default() });
    assert!(s.ensure_product(P, config(fetches), grids));
    assert!(!s.ensure_product(P, config(fetches), || unreachable!("registered once")));
    s
}

fn at(world: &str, x: f64, z: f64, role: AnchorRole) -> Anchor {
    Anchor::new(AnchorId(0), role, Location::new(ws(world), WorldPos::from_f64(DVec3::new(x, 0.0, z))))
}

fn tile(world: &str, x: i32, z: i32) -> ProductTile {
    ProductTile { ws: ws(world), grid: 0, x, z }
}

fn tick(s: &mut Scheduler, now: f64, anchors: &[Anchor]) -> ProductEvents {
    s.update(&TickInput { now, anchors });
    s.product_events(P)
}

/// Fetches everything started (attach = whether `keep` says the tile has content), then attaches
/// all of it at `cost` ms each; repeats until nothing is pending.
fn settle(s: &mut Scheduler, now: f64, anchors: &[Anchor], first: ProductEvents) -> Vec<ProductTile> {
    let mut events = first;
    let mut dropped = Vec::new();
    for _ in 0..100 {
        dropped.extend(events.dropped.iter().cloned());
        for t in &events.start {
            assert!(s.product_fetched(P, t, t.z == 0 && t.x >= 0));
        }
        s.run_product_stage(P, Stage::Deactivate, &mut |_| StageStep { cost: 0.01, done: true });
        s.run_product_stage(P, Stage::Activate, &mut |_| StageStep { cost: 0.01, done: true });
        if s.product_counts(P).pending() == 0 && s.product_counts(P).detaching == 0 {
            return dropped;
        }
        events = tick(s, now, anchors);
    }
    panic!("never settled: {:?}", s.product_counts(P));
}

fn phase_of(s: &Scheduler, x: i32, z: i32) -> Option<TilePhase> {
    s.product_phase(P, &tile("w", x, z))
}

fn attached_row(s: &Scheduler) -> Vec<i32> {
    s.product_tiles(P).filter(|(t, p)| t.ws == ws("w") && t.z == 0 && *p == TilePhase::Attached).map(|(t, _)| t.x).collect()
}

#[test]
fn tiles_load_nearest_first_under_the_fetch_cap() {
    let mut s = scheduler(2, 0.0);
    let player = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    // x = 12 (tile 1), 16 m: tiles -1..=3 of row 0, -1..=3 at z = +-1, 0..=2 at z = +-2: 21. Cap 2:
    // tile 1 (inside), then tile 0 (4 m, first of the 4 m ties in tile order).
    let e = tick(&mut s, 0.0, &player);
    assert_eq!(e.start, vec![tile("w", 1, 0), tile("w", 0, 0)]);
    assert_eq!(s.product_counts(P), ProductCounts { queued: 19, fetching: 2, ..ProductCounts::default() });
    // Nothing new while both fetch.
    assert!(tick(&mut s, 0.1, &player).start.is_empty());
    assert!(s.product_fetched(P, &tile("w", 1, 0), true));
    assert!(!s.product_fetched(P, &tile("w", 1, 0), true), "fetched once");
    assert!(s.product_fetched(P, &tile("w", 0, 0), true));
    assert_eq!(phase_of(&s, 1, 0), Some(TilePhase::Attaching));
    assert_eq!(phase_of(&s, 2, 0), Some(TilePhase::Queued));
    let e = tick(&mut s, 0.2, &player);
    assert_eq!(e.start, vec![tile("w", 1, -1), tile("w", 1, 1)]);
    settle(&mut s, 0.3, &player, e);
    assert_eq!(attached_row(&s), vec![0, 1, 2, 3]);
    let c = s.product_counts(P);
    assert_eq!((c.attached + c.held, c.pending()), (21, 0));
}

#[test]
fn hysteresis_keeps_the_band_and_detaches_past_unload() {
    let mut s = scheduler(64, 0.0);
    let mut player = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    let e = tick(&mut s, 0.0, &player);
    settle(&mut s, 0.0, &player, e);
    // x = 28 (tile 3): tiles 4 and 5 join; tile 0 is 20 m away, in the band: it stays.
    player[0] = at("w", 28.0, 4.0, AnchorRole::Gameplay);
    let e = tick(&mut s, 1.0, &player);
    settle(&mut s, 1.0, &player, e);
    assert_eq!(attached_row(&s), vec![0, 1, 2, 3, 4, 5]);
    // x = 44 (tile 5): tiles 0 (36 m) and 1 (28 m) detach, oldest request first.
    player[0] = at("w", 44.0, 4.0, AnchorRole::Gameplay);
    let e = tick(&mut s, 2.0, &player);
    assert_eq!(phase_of(&s, 0, 0), Some(TilePhase::Detaching));
    let mut detached = Vec::new();
    s.run_product_stage(P, Stage::Deactivate, &mut |t| {
        detached.push(t.x);
        StageStep { cost: 0.01, done: true }
    });
    assert!(detached.contains(&0) && detached.contains(&1), "{detached:?}");
    assert_eq!(phase_of(&s, 0, 0), None);
    settle(&mut s, 2.1, &player, e);
    assert_eq!(attached_row(&s), vec![2, 3, 4, 5, 6, 7]);
}

#[test]
fn a_detach_not_run_yet_is_undone_back_in_the_band() {
    let mut s = scheduler(64, 0.0);
    let e = tick(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)]);
    settle(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)], e);
    tick(&mut s, 1.0, &[at("w", 44.0, 4.0, AnchorRole::Gameplay)]);
    assert_eq!(phase_of(&s, 1, 0), Some(TilePhase::Detaching));
    // Back to x = 28: tile 1 is 12 m away (load radius): attached again, nothing to redo.
    let e = tick(&mut s, 1.1, &[at("w", 28.0, 4.0, AnchorRole::Gameplay)]);
    assert_eq!(phase_of(&s, 1, 0), Some(TilePhase::Attached));
    assert!(!e.start.contains(&tile("w", 1, 0)));
}

#[test]
fn loads_past_the_unload_radius_are_cancelled() {
    let mut s = scheduler(64, 0.0);
    let e = tick(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)]);
    assert!(e.start.contains(&tile("w", 0, 0)) && e.start.contains(&tile("w", 3, 0)));
    assert!(s.product_fetched(P, &tile("w", 3, 0), true));
    // Far away: the fetching tile 0 and the attaching tile 3 are cancelled; held ones would drop.
    let e = tick(&mut s, 1.0, &[at("w", 500.0, 4.0, AnchorRole::Gameplay)]);
    assert!(e.cancelled.contains(&tile("w", 0, 0)) && e.cancelled.contains(&tile("w", 3, 0)));
    assert!(!s.product_fetched(P, &tile("w", 0, 0), true), "a late fetch is refused");
    let mut attached = 0;
    s.run_product_stage(P, Stage::Activate, &mut |_| {
        attached += 1;
        StageStep { cost: 0.01, done: true }
    });
    let near_500 = s.product_tiles(P).all(|(t, _)| t.x >= 59);
    assert!(near_500, "only tiles around x = 500 remain");
    assert_eq!(attached, 0, "nothing fetched there yet");
}

#[test]
fn held_tiles_drop_without_main_thread_work() {
    let mut s = scheduler(64, 0.0);
    let player = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    let e = tick(&mut s, 0.0, &player);
    settle(&mut s, 0.0, &player, e);
    let held = s.product_counts(P).held;
    assert!(held > 0);
    let e = tick(&mut s, 1.0, &[at("w", 500.0, 4.0, AnchorRole::Gameplay)]);
    assert_eq!(e.dropped.len(), held);
    assert_eq!(s.product_counts(P).detaching, 4, "the four attached tiles of row 0");
}

#[test]
fn a_held_tile_whose_content_comes_late_is_attached_and_ranked_by_the_last_plan() {
    let mut s = scheduler(64, 0.0);
    let player = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    let first = tick(&mut s, 0.0, &player);
    // Nothing is there yet for any of them.
    for t in &first.start {
        assert!(s.product_fetched(P, t, false));
    }
    let (near, far) = (tile("w", 1, 0), tile("w", 3, 0));
    assert_eq!((s.product_rank(P, &near), s.product_rank(P, &far)), (Some((0, 0.0)), Some((0, 12.0))));
    let plans = s.product_plans(P);
    tick(&mut s, 1.0, &player);
    assert_eq!(s.product_plans(P), plans, "the anchor moved to no other tile");
    // A step along: held tiles are ranked again.
    let on = [at("w", 20.0, 4.0, AnchorRole::Gameplay)];
    tick(&mut s, 20.0, &on);
    tick(&mut s, 20.1, &on);
    assert!(s.product_plans(P) > plans);
    assert_eq!((s.product_rank(P, &near), s.product_rank(P, &far)), (Some((0, 4.0)), Some((0, 4.0))));

    let held = s.product_counts(P).held;
    assert!(s.product_late(P, &far) && !s.product_late(P, &far), "once");
    let c = s.product_counts(P);
    assert_eq!((c.held, c.attaching, c.attached), (held - 1, 1, 0), "counted as they change");
    let mut attached = Vec::new();
    s.run_product_stage(P, Stage::Activate, &mut |t| {
        attached.push(t.clone());
        StageStep { cost: 0.0, done: true }
    });
    assert_eq!(attached, std::slice::from_ref(&far));
    assert_eq!(phase_of(&s, 3, 0), Some(TilePhase::Attached));
    let c = s.product_counts(P);
    assert_eq!((c.held, c.attaching, c.attached), (held - 1, 0, 1));
    // Late for a tile nobody wants any more, or an attached one: nothing.
    assert!(!s.product_late(P, &far) && !s.product_late(P, &tile("w", 90, 0)));
}

#[test]
fn attaches_share_the_frame_budget_and_burst_lifts_it() {
    let mut s = scheduler(64, 0.0);
    let player = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    let e = tick(&mut s, 0.0, &player);
    for t in &e.start {
        s.product_fetched(P, t, true);
    }
    // Activate budget 0.5 ms; items of 0.2 ms start while the frame's usage is under it: 3.
    let r = s.run_product_stage(P, Stage::Activate, &mut |_| StageStep { cost: 0.2, done: true });
    assert_eq!((r.items, r.limit), (3, 0.5));
    // A second run in the same frame finds the budget spent (as after the cells' activations):
    // one item still runs, so a product never starves.
    let r = s.run_product_stage(P, Stage::Activate, &mut |_| StageStep { cost: 0.2, done: true });
    assert_eq!(r.items, 1);
    // The next update is a new frame.
    tick(&mut s, 0.1, &player);
    let r = s.run_product_stage(P, Stage::Activate, &mut |_| StageStep { cost: 0.2, done: true });
    assert_eq!(r.items, 3);
    // Burst mode (behind a fade): budgets x20; the fetch cap is not scaled (cells keep the I/O pool).
    s.begin_burst();
    let r = s.run_product_stage(P, Stage::Activate, &mut |_| StageStep { cost: 0.2, done: true });
    assert_eq!((r.items, r.limit), (21 - 7, 10.0));
    let mut s = scheduler(2, 0.0);
    s.begin_burst();
    assert_eq!(tick(&mut s, 0.0, &player).start.len(), 2);
}

#[test]
fn a_teleport_lookahead_scans_two_squares_not_the_way_between() {
    let mut s = scheduler(1000, 0.0);
    // A 10 km jump in one frame reads as a huge velocity: the lookahead is ~5 km away.
    let mut jumper = at("w", 12.0, 4.0, AnchorRole::Gameplay);
    jumper.velocity = Vec3::new(10_000.0, 0.0, 10_000.0);
    let e = tick(&mut s, 0.0, &[jumper]);
    // 21 tiles at each end, nothing between.
    assert_eq!(e.start.len(), 42);
    assert!(e.start.iter().all(|t| t.x <= 3 || t.x >= 624));
}

#[test]
fn visual_anchors_load_nothing_and_radii_ignore_the_anchor_scale() {
    let mut s = scheduler(64, 0.0);
    let e = tick(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Visual)]);
    assert!(e.start.is_empty());
    let mut big = at("w", 12.0, 4.0, AnchorRole::Gameplay);
    big.radius_scale = 4.0;
    assert_eq!(tick(&mut s, 0.1, &[big]).start.len(), 21);
}

#[test]
fn velocity_lookahead_loads_ahead() {
    let mut s = scheduler(64, 0.0);
    let mut runner = at("w", 12.0, 4.0, AnchorRole::Gameplay);
    runner.velocity = Vec3::new(40.0, 0.0, 0.0);
    // Lookahead starts at clamp(2 x 0.25 s, 0.5, 4) = 0.5 s: 20 m ahead, x = 32.
    let e = tick(&mut s, 0.0, &[runner]);
    assert!(e.start.contains(&tile("w", 5, 0)), "tile 5 is 8 m from x = 32");
    assert!(!e.start.contains(&tile("w", 7, 0)));
}

fn link() -> DoorLink {
    DoorLink {
        a: LinkEnd {
            worldspace: ws("w"),
            frame: WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(12.0, 0.0, 4.0))),
            arrival: WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(12.0, 0.0, 6.0))),
            door: None,
            extent: Vec2::ZERO,
        },
        b: LinkEnd {
            worldspace: ws("inside"),
            frame: WorldTransform::IDENTITY,
            arrival: WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(4.0, 0.0, 4.0))),
            door: None,
            extent: Vec2::ZERO,
        },
        two_way: true,
    }
}

#[test]
fn an_open_portal_gets_tiles_at_its_far_end() {
    let mut s = scheduler(64, 0.0);
    s.set_links(vec![link()]);
    let e = tick(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)]);
    let inside: Vec<&ProductTile> = e.start.iter().filter(|t| t.ws == ws("inside")).collect();
    assert!(inside.contains(&&tile("inside", 0, 0)), "the arrival tile");
    // Gameplay tiles first (class 0), then the prefetch's (class 1).
    let first_inside = e.start.iter().position(|t| t.ws == ws("inside")).unwrap();
    assert!(e.start[..first_inside].iter().all(|t| t.ws == ws("w")));
    assert_eq!(first_inside, 21);
}

#[test]
fn a_worldspace_change_drops_the_old_tiles_after_the_linger() {
    // No linger: they go at once.
    let mut s = scheduler(64, 0.0);
    let e = tick(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)]);
    let inside = [at("inside", 0.0, 0.0, AnchorRole::Gameplay)];
    settle(&mut s, 0.0, &[at("w", 12.0, 4.0, AnchorRole::Gameplay)], e);
    let e = tick(&mut s, 1.0, &inside);
    settle(&mut s, 1.0, &inside, e);
    assert!(s.product_tiles(P).all(|(t, _)| t.ws == ws("inside")));
    // A 5 s linger (the residency cache of a door): kept until it ends, nothing new loads there.
    let mut s = scheduler(64, 5.0);
    let outside = [at("w", 12.0, 4.0, AnchorRole::Gameplay)];
    let e = tick(&mut s, 0.0, &outside);
    settle(&mut s, 0.0, &outside, e);
    let e = tick(&mut s, 1.0, &inside);
    settle(&mut s, 1.0, &inside, e);
    assert_eq!(attached_row(&s), vec![0, 1, 2, 3]);
    let e = tick(&mut s, 7.0, &inside);
    settle(&mut s, 7.0, &inside, e);
    assert!(attached_row(&s).is_empty());
}

/// A door at `x` in the street to a worldspace of its own.
fn house(i: usize, x: f64) -> DoorLink {
    let mut l = link();
    l.a.frame = WorldTransform::from_pos(WorldPos::from_f64(DVec3::new(x, 0.0, 4.0)));
    l.b.worldspace = ws(&format!("house {i}"));
    l
}

/// A street with `doors` doors within prefetch range of x = 0, each to a worldspace of its own, on
/// a 19.2 m grid with the navmesh ring's radii (256 / 320 m). Settled at x = 1.
fn street(doors: usize) -> Scheduler {
    let mut s = Scheduler::new(SchedulerConfig { linger_secs: 0.0, ..SchedulerConfig::default() });
    let street = ProductConfig { radii: RingRadii::new(256.0, 320.0), fetches_in_flight: 100_000 };
    s.ensure_product(P, street, || ProductGrids { default: vec![ProductGrid { origin: WorldPos::ORIGIN, tile_size: 19.2 }], ..ProductGrids::default() });
    s.set_links((0..doors).map(|i| house(i, 12.0)).collect());
    let e = tick(&mut s, 0.0, &[at("w", 1.0, 4.0, AnchorRole::Gameplay)]);
    for t in &e.start {
        s.product_fetched(P, t, false);
    }
    s
}

/// The tiles one tick's plans look at when the player walks into the next tile.
fn crossing(s: &mut Scheduler) -> u64 {
    let before = s.product_visited(P);
    tick(s, 1.0, &[at("w", 20.0, 4.0, AnchorRole::Gameplay)]);
    s.product_visited(P) - before
}

#[test]
fn a_step_in_the_street_never_plans_the_houses_near_it_again() {
    let mut alone = street(0);
    let mut among = street(8);
    let one = crossing(&mut alone);
    assert!(one > 0, "a new tile plans the street");
    assert_eq!(crossing(&mut among), one, "eight doors near cost nothing more (BG-497)");
    // A house that comes near plans itself only: its anchor stands still, one square.
    let mut links: Vec<DoorLink> = (0..8).map(|i| house(i, 12.0)).collect();
    links.push(house(8, 60.0));
    among.set_links(links);
    let before = among.product_visited(P);
    tick(&mut among, 2.0, &[at("w", 37.0, 4.0, AnchorRole::Gameplay)]);
    assert!(among.product_tiles(P).any(|(t, _)| t.ws == ws("house 8")));
    let work = among.product_visited(P) - before;
    assert!(work > 0 && work < 2 * one, "the new house, not the street (same tile) nor the other houses: {work}");
}

#[test]
#[ignore = "measurement: ms of a tick that crosses into the next tile, 0 to 16 doors near"]
fn crossing_a_tile_ms() {
    for doors in [0, 1, 4, 8, 16] {
        let mut s = street(doors);
        let mut worst = f64::MAX;
        let mut visited = 0;
        for i in 0..20 {
            let x = if i % 2 == 0 { 20.0 } else { 1.0 };
            let before = s.product_visited(P);
            let t = std::time::Instant::now();
            let e = tick(&mut s, 1.0, &[at("w", x, 4.0, AnchorRole::Gameplay)]);
            worst = worst.min(t.elapsed().as_secs_f64() * 1000.0);
            visited = s.product_visited(P) - before;
            for t in &e.start {
                s.product_fetched(P, t, false);
            }
        }
        println!("{doors} doors: {visited} tiles, best {worst:.3} ms");
    }
}
