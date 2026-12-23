//! The climb lab (`levels/climb-lab.ron`, owner check AI-CLIMB) is what its brief says, on its own tiles with the game's move rules:
//! who gets onto which top, over which links, and who has no way.

use bevy::prelude::*;
use mw_bake::nav::{HUMANOID, areas, classes};
use sf_bake::Store;
use sf_coords::WorldPos;
use sf_level::Level;
use sf_nav::{BuildConfig, DEFAULT_EXTENT, Goal, LinkRefusal, NavBackend, PathQuery, PathResult, PathStatus, QueryFilter, TraverseKind as Kind};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_world::{Location, WorldspaceId};

use super::nav::{LevelGeometry, LevelNav, LevelNavClasses, build_with, insert, link_reports, with_links};

const LEVEL: &str = "climb-lab";

fn level() -> Level {
    crate::level::find(LEVEL).expect("the climb lab").1
}

/// The level's navmesh as the game builds it.
struct Lab {
    ws: WorldspaceId,
    built_with: Vec<BuildConfig>,
    nav: LevelNav,
    backend: RecastBackend,
}

impl Lab {
    fn build() -> Self {
        let rules = sf_vfs::MemSource::new("rules").with(sf_action::BASE_RULES_PATH, sf_action::BASE_RULES.as_str());
        let vfs = sf_vfs::Vfs::builder().mount(rules.with(sf_action::TRAVERSAL_RULES_PATH, sf_action::TRAVERSAL_RULES.as_str())).build();
        let mut app = App::new();
        with_links(&mut app, &vfs, &[]);
        let built_with = app.world().resource::<LevelNavClasses>().0.clone();
        let ws = crate::level::worldspace(LEVEL);
        let dir = tempfile::tempdir().unwrap();
        let nav = build_with(&level(), &[], &ws, Store::open(dir.path()).unwrap(), built_with.clone()).unwrap();
        let mut backend = RecastBackend::new(RecastConfig::new(classes())).unwrap();
        assert_eq!(insert(&mut backend, &nav), 0);
        Self { ws, built_with, nav, backend }
    }

    fn at(&self, p: [f64; 3]) -> Location {
        Location::new(self.ws.clone(), WorldPos::from_f64(p.into()))
    }

    /// The way of a body that takes links (`climbs`) or of one that has only its legs, and the kinds of link on it.
    fn way(&self, from: &Location, to: &Location, climbs: bool) -> (PathResult, Vec<Kind>) {
        let filter = QueryFilter::for_class(&areas(), HUMANOID);
        let filter = if climbs { filter.with_links() } else { filter };
        let r = self.backend.find_path_now(PathQuery::new(HUMANOID, from.clone(), Goal::Point(to.clone()), filter)).unwrap();
        let kinds = r.polys.iter().filter_map(|&p| self.backend.poly_link(p)).map(|l| l.kind).collect();
        (r, kinds)
    }

    /// A way to the very spot `to`, not to one near it.
    fn arrives(&self, from: [f64; 3], to: [f64; 3], climbs: bool) -> Option<Vec<Kind>> {
        let (from, to) = (self.at(from), self.at(to));
        let (r, kinds) = self.way(&from, &to, climbs);
        let last = r.waypoints.last()?;
        (r.status == PathStatus::Complete && last.pos.delta_f32(to.pos).length() < 0.3).then_some(kinds)
    }
}

/// Green 1 m: a climber mantles up and drops off, legs alone have no way. Yellow 2 m: a climber mantles, legs take the ramp.
/// Orange 3 m: no link leads up, everybody takes the ramp, a climber drops off. Red 5 m: nobody.
#[test]
fn each_top_takes_who_the_check_says() {
    let lab = Lab::build();
    let (green, yellow, orange, red) = ([-12.0, 1.0, 0.0], [-2.0, 2.0, 0.0], [9.0, 3.0, 0.0], [17.0, 5.0, 0.0]);
    let south = |top: [f64; 3]| [top[0], 0.0, 8.0];

    let up = lab.arrives(south(green), green, true).expect("a climber gets onto the green top");
    assert!(up.contains(&Kind::Mantle), "{up:?}");
    let down = lab.arrives(green, south(green), true).expect("and off it");
    assert!(down.contains(&Kind::Drop), "{down:?}");
    assert_eq!(lab.arrives(south(green), green, false), None, "legs alone have no way onto the green top");

    let up = lab.arrives(south(yellow), yellow, true).expect("a climber gets onto the yellow top");
    assert!(up.contains(&Kind::Mantle), "it climbs the near side and leaves the ramp: {up:?}");
    assert_eq!(lab.arrives(south(yellow), yellow, false), Some(vec![]), "legs take the yellow ramp");

    let up = lab.arrives(south(orange), orange, true).expect("a climber gets onto the orange top");
    println!("orange top, on the climber's way: {up:?}");
    assert_eq!(lab.arrives(south(orange), orange, false), Some(vec![]), "legs take the orange ramp");
    let down = lab.arrives(orange, south(orange), true).expect("and off it");
    assert!(down.contains(&Kind::Drop), "{down:?}");

    for climbs in [true, false] {
        assert_eq!(lab.arrives(south(red), red, climbs), None, "nobody gets onto the red pillar (climbs: {climbs})");
    }
}

/// No climb ends on the orange or the red top, and the link view says why at the red one: too high from below, too deep from above.
#[test]
fn the_link_view_says_why_the_pillar_has_no_way() {
    let lab = Lab::build();
    let reports = link_reports(LevelGeometry::of(&level(), &[]), &lab.ws, lab.built_with.clone()).unwrap().0;
    let (mut links, mut refused) = (Vec::new(), Vec::new());
    for (key, _) in &lab.nav.tiles {
        let r = reports(key).expect("the level's own tile").unwrap();
        links.extend(r.links);
        refused.extend(r.refused);
    }
    assert!(links.iter().filter(|l| l.kind == Kind::Mantle).all(|l| l.b.y < 2.6), "a climb onto the orange or the red top");
    assert!(links.iter().all(|l| l.kind != Kind::Jump), "nobody jumps from top to top");
    let near = |why, y: f32| refused.iter().any(|(p, w)| *w == why && (p.x - 17.0).abs() < 3.0 && p.z.abs() < 3.0 && (p.y - y).abs() < 0.3);
    assert!(near(LinkRefusal::TooHigh, 0.0) && near(LinkRefusal::TooDeep, 5.0));
}

/// Everybody starts on the mesh, so it can set off.
#[test]
fn every_start_is_on_the_mesh() {
    let lab = Lab::build();
    let filter = QueryFilter::for_class(&areas(), HUMANOID);
    for s in &level().spawns {
        let at = Location::new(lab.ws.clone(), WorldPos::from_f64(s.at.as_dvec3()));
        let near = lab.backend.nearest(&at, HUMANOID, DEFAULT_EXTENT, &filter).unwrap_or_else(|| panic!("{}: off the mesh", s.name));
        assert!(near.loc.pos.delta_f32(at.pos).length() < 0.3, "{}: {near:?}", s.name);
    }
}
