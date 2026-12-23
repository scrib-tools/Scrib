//! `nav.draw links` over a fake reporter: when it is asked, what it says, what is drawn.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use glam::{Quat, Vec3};
use sf_console_bevy::sf_console::Level;
use sf_nav::{
    AgentClassId, AreaId, BakedLink, GridBackend, GridCell, GridConfig, LinkRefusal, LinkReport, PolyFlags,
    TileKey, TraverseKind,
};

use super::tests::{app, run, ws};
use super::*;

type Asked = Arc<Mutex<Vec<i32>>>;

/// Three 4 m tiles in a row along x (their middles at 2, 6 and 10 m).
fn three_tiles() -> App {
    let mut grid = GridBackend::new(GridConfig { cell_size: 1.0, tile_cells: 4 }).unwrap();
    grid.insert_rows(&ws(), AgentClassId(0), 0.4, &["............"; 4], |_| {
        Some(GridCell::new(0.0, AreaId(1), PolyFlags::WALK))
    })
    .unwrap();
    let mut app = app();
    app.insert_resource(NavMeshes(Box::new(grid)));
    app
}

/// Every tile: `mantles` mantles, a drop, two posts and a twin.
fn reporter(mantles: usize) -> (NavLinkReports, Asked) {
    let asked = Asked::default();
    let log = asked.clone();
    let report = move |key: &TileKey| {
        log.lock().unwrap().push(key.x);
        let (a, b) = (Vec3::ZERO, Vec3::new(1.0, 1.0, 0.0));
        let mut links = vec![BakedLink::new(TraverseKind::Mantle, a, b); mantles];
        links.push(BakedLink::new(TraverseKind::Drop, b, a));
        let refused = vec![(a, LinkRefusal::TooHigh), (b, LinkRefusal::TooDeep), (b, LinkRefusal::Duplicate)];
        Some(Ok(LinkReport { links, refused }))
    };
    (NavLinkReports(Arc::new(report)), asked)
}

/// Runs frames until the view said something new.
fn until_said(app: &mut App) -> String {
    let before = std::mem::take(&mut app.world_mut().resource_mut::<NavLinkView>().line);
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) {
        app.update();
        let line = &app.world().resource::<NavLinkView>().line;
        if !line.is_empty() {
            return line.clone();
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("the view stayed silent after {before:?}");
}

fn asked(log: &Asked) -> Vec<i32> {
    let mut a = std::mem::take(&mut *log.lock().unwrap());
    a.sort_unstable();
    a
}

#[test]
fn each_tile_is_reported_once_while_the_view_is_on() {
    let mut app = three_tiles();
    let (source, log) = reporter(1);
    app.insert_resource(source);
    for _ in 0..10 {
        app.update();
    }
    assert!(asked(&log).is_empty(), "off: the generator never runs");
    assert!(NavStats::of(app.world()).links.is_none());

    assert!(run(&mut app, "nav.draw links").is_empty());
    let line = until_said(&mut app);
    let counts = "6 links (drop 3, mantle 3), refused: too high 3, too deep 3, duplicate 3";
    assert!(line.starts_with(&format!("nav.draw links: 3 tiles, {counts}; mantle green")), "{line}");
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(asked(&log), [0, 1, 2]);
    assert!(NavStats::of(app.world()).line().ends_with(&format!("; {counts}")));
    let drawn = *app.world().resource::<NavDrawn>();
    let gizmos = cfg!(feature = "debug");
    assert_eq!((drawn.links, drawn.refused), if gizmos { (6, 6) } else { (0, 0) }, "a twin is not drawn");

    // Off and on again: what is known stays known.
    run(&mut app, "nav.draw off");
    app.update();
    assert!(!app.world().resource::<NavLinkView>().on());
    assert_eq!(*app.world().resource::<NavDrawn>(), NavDrawn::default());
    run(&mut app, "nav.draw links");
    app.update();
    assert!(asked(&log).is_empty());

    // Other geometry, given while it is off: every tile again.
    run(&mut app, "nav.draw links");
    let (source, log) = reporter(2);
    app.insert_resource(source);
    app.update();
    run(&mut app, "nav.draw.links true");
    let line = until_said(&mut app);
    assert!(line.contains("mantle 6"), "{line}");
    assert_eq!(asked(&log), [0, 1, 2]);
}

#[test]
fn only_tiles_near_the_camera_are_reported_and_drawn() {
    let mut app = three_tiles();
    let (source, log) = reporter(1);
    app.insert_resource(source);
    // The middle of the last tile is at x 10, the next one 4 m off.
    let eye = DrawEye { at: Vec3::new(13.0, 0.0, 2.0), facing: Quat::IDENTITY };
    app.world_mut().resource_mut::<NavDrawFrame>().eye = Some(eye);
    run(&mut app, "nav.draw.links_range_m 5");
    run(&mut app, "nav.draw links");
    assert!(until_said(&mut app).starts_with("nav.draw links: 1 tiles"));
    assert_eq!(asked(&log), [2]);
    run(&mut app, "nav.draw.links_range_m 8");
    assert!(until_said(&mut app).starts_with("nav.draw links: 2 tiles"));
    assert_eq!(asked(&log), [1]);

    // Far away everything known stays, nothing is drawn.
    app.world_mut().resource_mut::<NavDrawFrame>().eye = Some(DrawEye { at: Vec3::splat(100.0), ..eye });
    app.update();
    app.update();
    assert_eq!(app.world().resource::<NavDrawn>().links, 0);
    assert!(asked(&log).is_empty());
}

#[test]
fn a_run_without_the_geometry_says_so() {
    let mut app = three_tiles();
    assert_eq!(run(&mut app, "nav.draw links"), Vec::<(Level, String)>::new());
    assert!(app.world().resource::<NavLinkView>().line.contains("no geometry"));
}
