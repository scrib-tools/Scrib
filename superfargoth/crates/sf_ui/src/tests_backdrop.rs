//! The backdrop's records, choice and fit (`backdrop.rs`).

use std::collections::BTreeMap;
use std::io::Cursor;

use sf_records::{RecordDb, RecordFormat, apply_record_file};

use crate::{
    BackdropDef, BackdropFile, BackdropMode, backdrops, contain_size, cover_size, fit_backdrop, pick_backdrop, picture_size,
    shown_aspect,
};

const ROWS: &str = r#"[
    define(kind: "ui.backdrop", id: "last", value: (kind: Picture, path: "c.dds", order: 3, first_found: true)),
    define(kind: "ui.backdrop", id: "first", value: (kind: Video, path: "a.vid", order: 1, named: Some("film"), sharp_px: Some(1000), first_found: true)),
    define(kind: "ui.backdrop", id: "own", value: (kind: Picture, path: "b.dds", order: 2, only_when_chosen: true,
        shown_at: [(own: (2, 1), shown: (4, 3))])),
]"#;

fn rows(named: &[(&str, &str)]) -> Vec<BackdropDef> {
    let mut db = RecordDb::new();
    crate::register_kinds(&mut db).unwrap();
    let source = db.add_source("made_up", &[]);
    let out = apply_record_file(&mut db, source, ROWS, RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    let named: BTreeMap<_, _> = named.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
    backdrops(&db, &named)
}

#[test]
fn records_go_by_order_and_a_named_file_stands_in() {
    let paths = |rows: Vec<BackdropDef>| rows.into_iter().map(|r| r.path).collect::<Vec<_>>();
    assert_eq!(paths(rows(&[])), ["a.vid", "b.dds", "c.dds"]);
    assert_eq!(paths(rows(&[("film", "other.vid"), ("unused", "x")])), ["other.vid", "b.dds", "c.dds"]);
}

#[test]
fn the_mode_and_the_real_sizes_choose() {
    use BackdropFile::{Size, Unknown, Unusable};
    let rows = rows(&[]);
    let pick = |mode, files: [BackdropFile; 3]| pick_backdrop(mode, &rows, &files, 1920);
    let (auto, drawn, original) = (BackdropMode::Automatic, BackdropMode::Drawn, BackdropMode::Original);
    let all = [Size(1000, 600), Size(64, 32), Size(1920, 1080)];
    assert_eq!((pick(auto, all), pick(drawn, all), pick(original, all)), (Some(0), None, Some(1)));
    // A small one is passed over, the row's own width before the common one.
    assert_eq!(pick(auto, [Size(999, 600), Size(4096, 2048), Size(1920, 1080)]), Some(2));
    assert_eq!(pick(auto, [Unusable, Size(64, 32), Size(1919, 1080)]), None);
    // Original without its own goes on as automatic.
    assert_eq!(pick(original, [Unusable, Unusable, Size(1920, 1080)]), Some(2));
    // Nothing later shows while an earlier one may still win.
    assert_eq!(pick(auto, [Unknown, Unknown, Size(1920, 1080)]), None);
    assert_eq!(pick_backdrop(auto, &rows, &[], 1920), None);
    assert!(BackdropMode::IDS.iter().map(|id| BackdropMode::from_id(id)).eq([auto, drawn, original]));
}

/// The first marked row whose file is there, however small, and past a file that failed: no size test, no other rows.
#[test]
fn the_first_found_wins_whatever_its_size() {
    use BackdropFile::{Size, Unknown, Unusable};
    let rows = rows(&[]);
    let pick = |files: [BackdropFile; 3]| pick_backdrop(BackdropMode::FirstFound, &rows, &files, 1920);
    assert_eq!(pick([Size(64, 48), Size(4096, 2048), Size(4096, 2048)]), Some(0));
    assert_eq!(pick([Unusable, Size(4096, 2048), Size(64, 32)]), Some(2), "\"own\" is not marked");
    assert_eq!(pick([Unusable, Size(4096, 2048), Unusable]), None);
    assert_eq!(pick([Unknown, Unknown, Size(64, 32)]), None, "the first may still be there");
    assert!(!BackdropMode::IDS.iter().any(|id| BackdropMode::from_id(id) == BackdropMode::FirstFound), "no option of the player");
}

#[test]
fn a_shape_is_shown_at_the_one_it_is_meant_for() {
    let rows = rows(&[]);
    let near = |got: f32, want: f32| (got - want).abs() < 1e-6;
    assert!(near(shown_aspect(&rows[1], (1024.0, 512.0), 0.02), 4.0 / 3.0));
    assert!(near(shown_aspect(&rows[1], (2560.0, 1440.0), 0.02), 16.0 / 9.0), "another shape is as it is");
    assert!(near(shown_aspect(&rows[0], (1024.0, 512.0), 0.02), 2.0));
    let screen = (1920.0, 1080.0);
    assert_eq!(fit_backdrop(screen, 4.0 / 3.0, 1.6), contain_size(screen, (4.0 / 3.0, 1.0)), "narrow: whole");
    assert_eq!(fit_backdrop(screen, 1.6, 1.6), cover_size(screen, (1.6, 1.0)), "16:10 fills");
}

#[test]
fn a_header_gives_a_pictures_size() {
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend([0, 0, 10, 0, 0, 0, 5, 160, 8, 2, 0, 0, 0]);
    assert_eq!(picture_size(Cursor::new(png)), Ok((2560, 1440)));
    // An uncompressed TGA without a footer: its header is all there is.
    let mut tga = vec![0u8; 64];
    (tga[2], tga[16]) = (2, 24);
    tga[12..16].copy_from_slice(&[0, 4, 0, 2]);
    assert_eq!(picture_size(Cursor::new(tga)), Ok((1024, 512)));
    assert!(picture_size(Cursor::new(b"no picture at all, only words".to_vec())).is_err());
}

#[test]
fn cover_fills_and_keeps_the_aspect() {
    // 640x480 in 16:9: full width, cropped top and bottom.
    assert_eq!(cover_size((1920.0, 1080.0), (640.0, 480.0)), (1920.0, 1440.0));
    // In a tall window: full height, cropped at the sides.
    assert_eq!(cover_size((960.0, 1280.0), (640.0, 480.0)), (1_706.666_7, 1280.0));
    // Same aspect: exact fit.
    assert_eq!(cover_size((1280.0, 960.0), (640.0, 480.0)), (1280.0, 960.0));
    // Degenerate: stretch, no NaN.
    assert_eq!(cover_size((1920.0, 1080.0), (0.0, 480.0)), (1920.0, 1080.0));
    assert_eq!(cover_size((0.0, 0.0), (640.0, 480.0)), (0.0, 0.0));
}

#[test]
fn contain_shows_all_and_keeps_the_aspect() {
    // 640x480 in 16:9: full height, black bars at the sides.
    assert_eq!(contain_size((1920.0, 1080.0), (640.0, 480.0)), (1440.0, 1080.0));
    // In a tall window: full width, bars above and below.
    assert_eq!(contain_size((960.0, 1280.0), (640.0, 480.0)), (960.0, 720.0));
    assert_eq!(contain_size((1280.0, 960.0), (640.0, 480.0)), (1280.0, 960.0));
    assert_eq!(contain_size((1920.0, 1080.0), (640.0, 0.0)), (1920.0, 1080.0));
}
