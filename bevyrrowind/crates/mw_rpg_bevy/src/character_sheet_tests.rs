//! The window's rows over the shipped sections file and a real player sheet.

use bevy_math::CompassOctant;
use mw_game_core::player::PlayerCharacter;
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::page::{SheetSection, register_kinds};
use sf_ui_screens::{SheetPart, SheetScreen, SheetScreenModel};

use crate::level_up_tests::{app, fill_tally};
use crate::stats::MwStats;

fn shown(app: &mut bevy_app::App) -> SheetScreenModel {
    let mut db = sf_records::RecordDb::new();
    register_kinds(&mut db).unwrap();
    let source = db.add_source("made up", &[]);
    let file = mw_base::GAME.text("records/character_sheet.ron");
    let outcome = sf_records::apply_record_file(&mut db, source, &file, sf_records::RecordFormat::Ron).unwrap();
    assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
    assert_eq!(db.iter::<SheetSection>().count(), 5);
    let stats = app.world().resource::<MwStats>().clone();
    let sheet = app.world_mut().query::<(&PlayerCharacter, &Stats)>().single(app.world()).unwrap().1.clone();
    super::model(&db, None, &stats, None, &sheet.view(&stats.table.table))
}

#[test]
fn the_window_lists_every_attribute_and_skill_once_and_follows_the_sheet() {
    let mut app = app();
    let before = shown(&mut app);
    let rows = |title: &str| before.columns.iter().flatten().filter(|s| s.title == title).map(|s| s.rows.len()).sum::<usize>();
    assert_eq!(rows("character-attributes"), 8);
    assert_eq!(rows("chargen-major") + rows("chargen-minor") + rows("character-misc"), 27);
    let level = |m: &SheetScreenModel| m.columns[0][0].rows[0].progress;
    assert_eq!(level(&before), Some(0.0));
    fill_tally(&mut app);
    assert_eq!(level(&shown(&mut app)), Some(1.0), "a full tally fills the level's line");
}

#[test]
fn focus_moves_over_rows_and_columns_and_stops_at_the_edges() {
    let mut app = app();
    let mut screen = SheetScreen::new(shown(&mut app));
    screen.navigate(CompassOctant::North);
    screen.navigate(CompassOctant::West);
    assert_eq!(screen.focus(), SheetPart { column: 0, row: 0 });
    for _ in 0..99 {
        screen.navigate(CompassOctant::South);
    }
    assert_eq!(screen.focus().row, 12, "five of the condition, eight attributes");
    screen.navigate(CompassOctant::East);
    assert_eq!(screen.focus().column, 1);
    assert!(screen.focused().is_some());
}
