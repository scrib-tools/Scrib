//! A corridor at an off-mesh link (`docs/specs/nav.md`, "Links"): it stops at the link's start, waits
//! for whoever crosses it, and goes on past it or around it. The test moves the body over.

use glam::Vec3;
use sf_controller::MoverParams;
use sf_controller_bevy::{MoveIntent, Mover};
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{CorridorLink, DEFAULT_EXTENT, LinkRules, TileKey, TraverseEnvelope, TraverseKind};
use sf_world::Location;

use super::corridor_tests::{GROUND, H, build_app, filter, loc, ws, xyz};
use super::*;

/// Only mantles.
const LINKS: LinkRules = LinkRules {
    envelope: TraverseEnvelope {
        mantle: (0.54, 2.25),
        vault: (0.0, 0.0),
        vault_depth: 0.0,
        vault_room: 0.0,
        max_drop: 0.0,
        max_jump_gap: 0.0,
        jump_rise: 0.0,
    },
    spacing_m: 1.0,
    dedupe_m: 0.5,
    max_per_tile: 64,
    area: GROUND,
};

type Tiles = Vec<(TileKey, Vec<u8>)>;

/// A 1 m shelf over `x > 6`, with stairs onto it at `z > 14`. The walker is below it at `z` 2, its
/// goal on it.
fn shelf(links: bool) -> (App, Entity, Tiles) {
    let block = |x0: f32, z0: f32, x1: f32, z1: f32, h: f32| (Vec3::new(x0, 0.0, z0), Vec3::new(x1, h, z1));
    let blocks = [
        block(6.0, 0.0, 16.0, 14.0, 1.0),
        block(6.0, 14.0, 6.6, 16.0, 0.25),
        block(6.6, 14.0, 7.2, 16.0, 0.5),
        block(7.2, 14.0, 7.8, 16.0, 0.75),
        block(7.8, 14.0, 16.0, 16.0, 1.0),
    ];
    let (mut app, tiles) = build_app(&blocks, LINKS);
    let f = if links { filter().with_links() } else { filter() };
    let mut nav = NavCorridor::new(ActorKey(1), H, ws(), 2.2).with_filter(f);
    nav.set_goal(loc(10.0, 1.0, 2.0));
    let mover = Mover::new(loc(2.0, 0.0, 2.0).pos, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    let e = app.world_mut().spawn((mover, MoveIntent::default(), nav)).id();
    (app, e, tiles)
}

fn nav(app: &App, e: Entity) -> &NavCorridor {
    app.world().get::<NavCorridor>(e).unwrap()
}

fn nav_mut(app: &mut App, e: Entity) -> Mut<'_, NavCorridor> {
    app.world_mut().get_mut::<NavCorridor>(e).unwrap()
}

fn at(app: &App, e: Entity) -> Vec3 {
    xyz(app.world().get::<Mover>(e).unwrap().loco.position)
}

/// Runs until the walker waits at a link.
fn reach(app: &mut App, e: Entity) -> CorridorLink {
    for _ in 0..600 {
        app.update();
        if let Some(l) = nav(app, e).at_link() {
            return l.clone();
        }
    }
    panic!("no link reached; at {:?}", at(app, e));
}

/// Runs until the walker is at its goal; the furthest `z` on the way, and whether it met a link.
fn arrive(app: &mut App, e: Entity) -> (f32, bool) {
    let mut far = 0.0_f32;
    for _ in 0..1800 {
        app.update();
        far = far.max(at(app, e).z);
        let n = nav(app, e);
        if n.is_arrived() || n.at_link().is_some() {
            return (far, !n.is_arrived());
        }
    }
    panic!("never arrived; at {:?}, failed {:?}", at(app, e), nav(app, e).failed);
}

/// What an operator does, at once: the body stands at the far end.
fn put_over(app: &mut App, e: Entity) {
    let to = nav(app, e).at_link().unwrap().to.pos;
    app.world_mut().get_mut::<Mover>(e).unwrap().loco.position = to;
}

#[test]
fn the_corridor_waits_at_a_link_and_goes_on_past_it() {
    let (mut app, e, _) = shelf(true);
    let link = reach(&mut app, e);
    assert_eq!(link.kind, TraverseKind::Mantle);
    let gap = xyz(link.from.pos) - at(&app, e);
    assert!(gap.length() < 0.5, "stopped {gap:?} from the link");
    assert!(xyz(link.to.pos).y > 0.9);
    // It waits as long as it takes, and does not push on: no failure, no other link, no path asked.
    for _ in 0..300 {
        app.update();
    }
    assert_eq!(nav(&app, e).at_link(), Some(&link));
    assert!(nav(&app, e).failed.is_none() && nav(&app, e).pending.is_none());
    assert!((at(&app, e) - xyz(link.from.pos)).length() < 0.6, "drifted to {:?}", at(&app, e));

    put_over(&mut app, e);
    nav_mut(&mut app, e).answer_link(LinkAnswer::Done);
    let (far, link) = arrive(&mut app, e);
    assert!(!link && far < 4.0, "walked straight to the goal, not back by z {far}");
}

#[test]
fn a_failed_link_sends_the_walker_round_until_it_forgets() {
    let (mut app, e, _) = shelf(true);
    let first = reach(&mut app, e);
    // The dearer link, then its neighbours: each costs more, and the stairs win in the end.
    let mut links = vec![first.id];
    let end = loop {
        nav_mut(&mut app, e).answer_link(LinkAnswer::Failed(LinkFailure::Blocked));
        app.update();
        let (far, link) = arrive(&mut app, e);
        if !link {
            break far;
        }
        let id = nav(&app, e).at_link().unwrap().id;
        assert!(!links.contains(&id), "the failed link again");
        links.push(id);
    };
    assert!(end > 14.0, "took the stairs, z {end}");
}

#[test]
fn an_interrupted_crossing_is_tried_again() {
    let (mut app, e, _) = shelf(true);
    let link = reach(&mut app, e);
    nav_mut(&mut app, e).answer_link(LinkAnswer::Failed(LinkFailure::Interrupted));
    app.update();
    assert_eq!(reach(&mut app, e).id, link.id);
}

#[test]
fn a_dear_link_loses_to_a_walk_and_no_opt_in_means_no_link() {
    let (mut app, e, _) = shelf(true);
    app.world_mut().resource_mut::<NavCorridorSettings>().link_costs.set_kind(TraverseKind::Mantle, 40.0);
    let (far, link) = arrive(&mut app, e);
    assert!(!link && far > 14.0);
    let (mut app, e, _) = shelf(false);
    let (far, link) = arrive(&mut app, e);
    assert!(!link && far > 14.0);
}

#[test]
fn a_ledge_above_a_walkers_reach_is_walked_around() {
    for (mantle_m, climbs) in [(0.95, false), (1.05, true)] {
        let (mut app, e, _) = shelf(true);
        let limits = sf_nav::LinkLimits { mantle_m, ..sf_nav::LinkLimits::NONE };
        nav_mut(&mut app, e).filter.links.limits = Some(limits);
        let (far, link) = arrive(&mut app, e);
        assert_eq!((link, far > 14.0), (climbs, !climbs), "reach {mantle_m}: z {far}");
    }
}

/// Links allowed while a path is asked for, or walked, without them.
#[test]
fn a_new_filter_drops_the_path_asked_for_under_the_old_one() {
    for walked in [false, true] {
        let (mut app, e, _) = shelf(false);
        let ready = |n: &NavCorridor| if walked { n.corridor().is_some() } else { n.pending.is_some() };
        assert!((0..60).any(|_| {
            app.update();
            ready(nav(&app, e))
        }));
        nav_mut(&mut app, e).set_filter(filter().with_links());
        assert!(arrive(&mut app, e).1, "walked {walked}: it takes the link");
    }
}

#[test]
fn a_new_goal_waits_for_the_crossing_and_a_dropped_tile_is_told() {
    let (mut app, e, tiles) = shelf(true);
    let link = reach(&mut app, e);
    nav_mut(&mut app, e).set_goal(loc(12.0, 1.0, 5.0));
    app.update();
    assert_eq!(nav(&app, e).at_link(), Some(&link), "still on the link");
    assert!(!nav(&app, e).link_lost());

    let at_link = xyz(link.from.pos);
    let holds = |t: i32, at: f32| (0.0..8.0).contains(&(f64::from(at) - 8.0 * f64::from(t)));
    let gone = tiles.iter().find(|t| holds(t.0.x, at_link.x) && holds(t.0.z, at_link.z)).unwrap();
    app.world_mut().resource_mut::<NavMeshes>().0.remove_tile(&gone.0);
    app.update();
    assert!(nav(&app, e).link_lost() && nav(&app, e).at_link().is_some());
    // The tile comes back while the body lands: a new path from there.
    app.world_mut().resource_mut::<NavMeshes>().0.add_tile(gone.0.clone(), &gone.1).unwrap();
    put_over(&mut app, e);
    nav_mut(&mut app, e).answer_link(LinkAnswer::Done);
    let (_, link) = arrive(&mut app, e);
    assert!(!link);
    assert!((at(&app, e) - Vec3::new(12.0, 1.0, 5.0)).length() < 0.6);
}

/// The walker becomes a body without a mover, as a fighter that follows somebody is.
fn make_body(app: &mut App, e: Entity) {
    let m = app.world_mut().entity_mut(e).take::<Mover>().unwrap();
    app.world_mut().entity_mut(e).insert(NavBody { position: m.loco.position, params: m.params });
}

/// Walks such a body as its intent says, on the ground, until it is at its goal; the furthest `z` on the way.
fn walk_body(app: &mut App, e: Entity) -> f32 {
    let mut far = 0.0_f32;
    for _ in 0..1800 {
        app.update();
        assert!(nav(app, e).at_link().is_none(), "it stands at a link nobody takes it over");
        let v = app.world().get::<MoveIntent>(e).unwrap().0.desired_velocity;
        let to = app.world().get::<NavBody>(e).unwrap().position.offset(v.with_y(0.0) / 60.0);
        let ground = app.world().resource::<NavMeshes>().0.nearest(&Location::new(ws(), to), H, DEFAULT_EXTENT, &filter());
        let y = ground.map_or(0.0, |g| to.delta_f32(g.loc.pos).y);
        app.world_mut().get_mut::<NavBody>(e).unwrap().position = to.offset(Vec3::new(0.0, y, 0.0));
        far = far.max(xyz(to).z);
        if nav(app, e).is_arrived() {
            return far;
        }
    }
    panic!("never arrived; at {:?}", xyz(app.world().get::<NavBody>(e).unwrap().position));
}

#[test]
fn a_body_nobody_takes_over_links_goes_around_them() {
    // From the start; with the path over the link asked for, and walked; and waiting at the link.
    for ticks in [0, 1, 30] {
        let (mut app, e, _) = shelf(true);
        for _ in 0..ticks {
            app.update();
        }
        make_body(&mut app, e);
        assert!(walk_body(&mut app, e) > 14.0, "by the stairs, after {ticks} ticks");
    }
    let (mut app, e, _) = shelf(true);
    reach(&mut app, e);
    make_body(&mut app, e);
    assert!(walk_body(&mut app, e) > 14.0, "by the stairs, from the link");
}
