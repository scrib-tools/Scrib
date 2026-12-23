//! The HUD layout's records, settling and place (`hud_layout.rs`).
#![allow(clippy::float_cmp)] // exact values copied, not computed

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::hud_file::{hud_layout_path, read_hud_layout, write_hud_layout};
use crate::hud_layout::{
    Anchor9, HUD_SAFE_PCT, HUD_UNITS, HudLayoutDef, HudPartDef, HudPlace, HudScreenSize, HudShown, HudShows,
    SHOWN_ANCHOR, hud_layouts, hud_parts, place_of, register_hud_kinds,
};

const ROWS: &str = r#"[
    define(kind: "ui.hud_part", id: "hud.tide", value: (place: (anchor: TopRight, offset: (0, 60)))),
    define(kind: "ui.hud_part", id: "hud.moon", value: ()),
    define(kind: "ui.hud_part", id: "hud.aim", value: (move: false, resize: false)),
    define(kind: "ui.hud_layout", id: "quiet_harbour", value: (parts: {
        "hud.tide": (anchor: Top, offset: (0, 12), opacity: 0.6),
        "hud.moon": (shown: Never),
        "hud.aim": (anchor: Top, offset: (5, 5), scale: 2.0, opacity: 0.5),
    })),
]"#;

/// 16:9 three times, 21:9 and 16:10.
const SCREENS: [(f32, f32); 5] = [(1280.0, 720.0), (1920.0, 1080.0), (2560.0, 1440.0), (3440.0, 1440.0), (1280.0, 800.0)];
const ANCHORS: [Anchor9; 9] = [
    Anchor9::TopLeft,
    Anchor9::Top,
    Anchor9::TopRight,
    Anchor9::Left,
    Anchor9::Center,
    Anchor9::Right,
    Anchor9::BottomLeft,
    Anchor9::Bottom,
    Anchor9::BottomRight,
];

fn screens() -> impl Iterator<Item = HudScreenSize> {
    SCREENS.into_iter().map(|(w, h)| HudScreenSize::new(w, h, HUD_SAFE_PCT.default_value()))
}

fn db() -> RecordDb {
    let mut db = RecordDb::new();
    register_hud_kinds(&mut db).unwrap();
    let source = db.add_source("harbour", &[]);
    let outcome = apply_record_file(&mut db, source, ROWS, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    db
}

fn layout(id: &str, place: HudPlace) -> HudLayoutDef {
    HudLayoutDef { parts: [(id.to_owned(), place)].into(), ..HudLayoutDef::default() }
}

#[test]
fn a_part_is_settled_by_the_player_then_the_layout_then_its_record() {
    let db = db();
    let (parts, layouts) = (hud_parts(&db), hud_layouts(&db));
    let (tide, harbour) = (&parts["hud.tide"], &layouts["quiet_harbour"]);
    let own = place_of("hud.tide", tide, []);
    assert_eq!((own.anchor, own.offset), (Some(Anchor9::TopRight), Some((0.0, 60.0))));

    let player = layout("hud.tide", HudPlace { offset: Some((3.0, 4.0)), scale: Some(1.5), ..HudPlace::default() });
    let place = place_of("hud.tide", tide, [harbour, &player]);
    assert_eq!((place.anchor, place.offset), (Some(Anchor9::Top), Some((3.0, 4.0))), "the layout's anchor, the player's offset");
    assert_eq!((place.scale, place.opacity, place.shown), (Some(1.5), Some(0.6), None));

    // An offset measured from another anchor means nothing.
    let player = layout("hud.tide", HudPlace { anchor: Some(Anchor9::BottomLeft), ..HudPlace::default() });
    assert_eq!(place_of("hud.tide", tide, [harbour, &player]).offset, None);

    // A part nobody says anything of has no place at all; `Never` can be taken back above.
    assert_eq!(place_of("hud.moon", &parts["hud.moon"], []), HudPlace::default());
    assert_eq!(place_of("hud.moon", &parts["hud.moon"], [harbour]).drawn_opacity(), 0.0);
    let shown = layout("hud.moon", HudPlace { shown: Some(HudShown::Auto), ..HudPlace::default() });
    assert_eq!(place_of("hud.moon", &parts["hud.moon"], [harbour, &shown]).drawn_opacity(), 1.0);
}

#[test]
fn a_part_that_must_stay_is_only_faded() {
    let db = db();
    let place = place_of("hud.aim", &hud_parts(&db)["hud.aim"], [&hud_layouts(&db)["quiet_harbour"]]);
    assert_eq!(place, HudPlace { opacity: Some(0.5), ..HudPlace::default() });
}

/// A part its record makes has no code that places it: the record's place stays also where a layout may not touch it, and a
/// record without an anchor gets one.
#[test]
fn a_part_the_record_makes_always_has_a_place() {
    let part = |rest: &str| {
        let mut db = RecordDb::new();
        register_hud_kinds(&mut db).unwrap();
        let source = db.add_source("harbour", &[]);
        let row = format!(r#"[define(kind: "ui.hud_part", id: "hud.tide", value: (label: "The tide", sample: (180, 24), {rest}))]"#);
        let outcome = apply_record_file(&mut db, source, &row, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{row}: {:?}", outcome.errors);
        hud_parts(&db).remove("hud.tide").unwrap()
    };
    let over = layout("hud.tide", HudPlace { anchor: Some(Anchor9::Bottom), scale: Some(2.0), opacity: Some(0.5), ..HudPlace::default() });
    let fixed = part(r#"shows: Some(Mark("tide")), place: (anchor: TopRight, offset: (0, 60), scale: 1.5), move: false, resize: false"#);
    assert_eq!((fixed.shows.clone(), fixed.label.as_str(), fixed.sample), (Some(HudShows::Mark("tide".into())), "The tide", (180.0, 24.0)));
    let place = place_of("hud.tide", &fixed, [&over]);
    let own = HudPlace { anchor: Some(Anchor9::TopRight), offset: Some((0.0, 60.0)), scale: Some(1.5), opacity: Some(0.5), shown: None };
    assert_eq!(place, own);

    for (rest, shows) in [
        (r#"shows: Bar("tide")"#, HudShows::Bar("tide".into())),
        (r#"shows: Text("harbour-tide"), move: false"#, HudShows::Text("harbour-tide".into())),
        (r#"shows: Image("ui/harbour/tide.png")"#, HudShows::Image("ui/harbour/tide.png".into())),
    ] {
        let part = part(rest);
        assert_eq!(part.shows.as_ref(), Some(&shows));
        assert_eq!(place_of("hud.tide", &part, []), HudPlace { anchor: Some(SHOWN_ANCHOR), ..HudPlace::default() }, "{rest}");
        let anchor = if part.can_move { Anchor9::Bottom } else { SHOWN_ANCHOR };
        assert_eq!(place_of("hud.tide", &part, [&over]).anchor, Some(anchor), "{rest}");
    }
}

#[test]
fn numbers_that_cannot_be_drawn_are_left_out() {
    let bad = |scale, opacity, x| HudPlace { scale: Some(scale), opacity: Some(opacity), offset: Some((x, 0.0)), ..HudPlace::default() };
    for (scale, opacity) in [(0.0, f32::NAN), (-1.0, f32::INFINITY), (f32::NAN, f32::NAN)] {
        let place = place_of("p", &HudPartDef::default(), [&layout("p", bad(scale, opacity, f32::NAN))]);
        assert_eq!((place.drawn_scale(), place.drawn_opacity(), place.offset), (1.0, 1.0, None));
    }
    assert_eq!((bad(1.0, 7.0, 0.0).drawn_opacity(), bad(1.0, -7.0, 0.0).drawn_opacity()), (1.0, 0.0));
}

#[test]
fn a_place_keeps_its_distance_from_its_corner_on_every_screen() {
    for screen in screens() {
        let unit = screen.height / HUD_UNITS;
        let (x, y) = screen.corner(Anchor9::BottomRight, (10.0, 20.0), (100.0, 30.0));
        assert!((screen.width - (x + 100.0) - (27.0 + 10.0) * unit).abs() < 1e-3, "{screen:?}: {x}");
        assert!((screen.height - (y + 30.0) - (27.0 + 20.0) * unit).abs() < 1e-3, "{screen:?}: {y}");
        let (x, y) = screen.corner(Anchor9::Center, (0.0, 54.0), (100.0, 30.0));
        assert!((x + 50.0 - screen.width / 2.0).abs() < 1e-3 && (y + 15.0 - screen.height * 0.55).abs() < 1e-3, "{screen:?}: {x} {y}");
    }
}

#[test]
fn the_nearest_anchor_gives_the_same_place_back() {
    let size = (180.0, 24.0);
    for screen in screens() {
        for (across, down) in [(0.0, 0.0), (0.1, 0.9), (0.4, 0.5), (0.33, 0.66), (0.5, 0.2), (0.95, 0.4), (1.0, 1.0)] {
            let corner = (across * (screen.width - size.0), down * (screen.height - size.1));
            let (anchor, offset) = screen.nearest_anchor(corner, size);
            let back = screen.corner(anchor, offset, size);
            assert!((back.0 - corner.0).abs() < 0.01 && (back.1 - corner.1).abs() < 0.01, "{screen:?} {corner:?}: {anchor:?} {offset:?} {back:?}");
        }
        for anchor in ANCHORS {
            assert_eq!(screen.nearest_anchor(screen.corner(anchor, (4.0, 4.0), size), size).0, anchor, "{screen:?}");
        }
    }
}

#[test]
fn a_part_stays_on_the_screen() {
    for screen in screens() {
        for anchor in ANCHORS {
            for offset in [(-9000.0, -9000.0), (9000.0, 9000.0), (-9000.0, 9000.0), (0.0, 0.0)] {
                let (w, h) = (300.0, 200.0);
                let (x, y) = screen.corner(anchor, offset, (w, h));
                assert!(x >= -0.01 && x + w <= screen.width + 0.01 && y >= -0.01 && y + h <= screen.height + 0.01, "{screen:?} {anchor:?} {offset:?}: {x} {y}");
            }
            // Larger than the screen: it covers it.
            let (x, _) = screen.corner(anchor, (9000.0, 0.0), (screen.width + 100.0, 10.0));
            assert!((-100.01..=0.01).contains(&x), "{screen:?} {anchor:?}: {x}");
        }
    }
}

fn files(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir).unwrap().map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// The player's file is read back as written, and its text in a `define` is a mod's layout.
#[test]
fn a_players_file_is_a_layout_in_the_words_of_the_records() {
    let dir = tempfile::tempdir().unwrap();
    let path = hud_layout_path(&dir.path().join("profiles"), "anna.b");
    assert!(read_hud_layout(&path).unwrap().is_none(), "no file yet");
    let place = HudPlace { anchor: Some(Anchor9::TopRight), offset: Some((-3.5, 60.0)), opacity: Some(0.6), ..HudPlace::default() };
    let mut kept = layout("hud.tide", place);
    kept.parts.insert("hud.moon".into(), HudPlace { shown: Some(HudShown::Never), ..HudPlace::default() });
    for layout in [HudLayoutDef::default(), kept.clone()] {
        assert_eq!(write_hud_layout(&path, &layout).unwrap(), None);
        assert_eq!(read_hud_layout(&path).unwrap(), Some(layout));
        assert_eq!(files(path.parent().unwrap()), ["anna.b.hud.ron"]);
    }

    let text = std::fs::read_to_string(&path).unwrap();
    let mut db = RecordDb::new();
    register_hud_kinds(&mut db).unwrap();
    let source = db.add_source("harbour", &[]);
    let rows = format!("[define(kind: \"ui.hud_layout\", id: \"mine\", value: {text})]");
    let outcome = apply_record_file(&mut db, source, &rows, RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?} in {text}", outcome.errors);
    assert_eq!(hud_layouts(&db)["mine"], kept);
}

/// What does not read is moved aside by a new layout, each time under a free name, and never lost.
#[test]
fn a_file_that_does_not_read_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    let path = hud_layout_path(dir.path(), "anna");
    for (n, broken) in ["(parts: {", "(partz: {})"].into_iter().enumerate() {
        std::fs::write(&path, broken).unwrap();
        assert!(read_hud_layout(&path).is_err(), "{broken}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), broken);
        let aside = write_hud_layout(&path, &HudLayoutDef::default()).unwrap().expect("moved aside");
        assert_eq!(std::fs::read_to_string(aside).unwrap(), broken);
        assert_eq!(read_hud_layout(&path).unwrap(), Some(HudLayoutDef::default()));
        assert_eq!(files(dir.path()).len(), n + 2);
    }
    assert_eq!(files(dir.path()), ["anna.hud.broken.ron", "anna.hud.broken2.ron", "anna.hud.ron"]);
}
