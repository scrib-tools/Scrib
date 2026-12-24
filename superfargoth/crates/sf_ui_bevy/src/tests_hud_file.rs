//! The player's HUD layout beside the profile, and the setting that names the one under it (`hud_layout.rs`).

use std::path::Path;

use bevy::input::InputPlugin;
use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use sf_mods::Profile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui::hud_layout::Anchor9;
use sf_ui::{HudLayoutDef, HudPlace};

use crate::*;

const PART: &str = r#"define(kind: "ui.hud_part", id: "hud.tide", value: (place: (anchor: TopRight, offset: (0, 60)))),"#;
const LAYOUTS: &str = r#"
    define(kind: "ui.hud_layout", id: "quiet_harbour", value: (parts: { "hud.tide": (anchor: Left, opacity: 0.6, scale: 2.0) })),
    define(kind: "ui.hud_layout", id: "of_the_game", value: (parts: { "hud.tide": (anchor: Bottom) })),
"#;

fn records(layouts: &str) -> RecordDb {
    let mut db = RecordDb::new();
    sf_ui::register_hud_kinds(&mut db).unwrap();
    let source = db.add_source("harbour", &[]);
    assert!(apply_record_file(&mut db, source, &format!("[{PART}{layouts}]"), RecordFormat::Ron).unwrap().errors.is_empty());
    db
}

fn app(dir: Option<&Path>, name: &str) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin, SfUiPlugin));
    app.world_mut().resource_mut::<HudLayout>().set_records(&records(LAYOUTS));
    app.insert_resource(profile(dir, name));
    app.finish();
    app.update();
    app
}

fn profile(dir: Option<&Path>, name: &str) -> UiProfile {
    UiProfile { profile: Profile::new(name, []), dir: dir.map(Into::into), dirty: false, last_error: None }
}

fn keep(app: &mut App, place: HudPlace) -> bool {
    let layout = HudLayoutDef { parts: [("hud.tide".to_owned(), place)].into(), ..HudLayoutDef::default() };
    let kept = app.world_mut().run_system_cached_with(
        |In(layout): In<HudLayoutDef>, mut hud: ResMut<HudLayout>, profile: Option<Res<UiProfile>>| hud.keep(layout, profile.as_deref()).is_ok(),
        layout,
    );
    app.update();
    kept.unwrap()
}

fn set(app: &mut App, layout: &str, by: SetBy) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id("ui.hud.layout").unwrap();
    tunables.set_noted(id, Value::Str(layout.into()), by, None).unwrap();
    app.update();
}

fn tide(app: &App) -> HudPlace {
    app.world().resource::<HudLayout>().place("hud.tide")
}

fn moved() -> HudPlace {
    HudPlace { anchor: Some(Anchor9::BottomLeft), offset: Some((12.0, 34.0)), ..HudPlace::default() }
}

#[test]
fn a_kept_layout_is_there_in_a_new_app() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("profiles");
    let mut first = app(Some(&folder), "anna");
    let own = tide(&first);
    assert!(!folder.exists(), "nothing is written before the player keeps a layout");
    assert!(keep(&mut first, moved()));
    let second = app(Some(&folder), "anna");
    assert_eq!(tide(&second), moved());
    assert_eq!(second.world().resource::<HudLayout>().player(), first.world().resource::<HudLayout>().player());

    // Another profile has its own.
    let mut third = app(Some(&folder), "ben");
    assert_eq!(tide(&third), own);
    third.insert_resource(profile(Some(&folder), "anna"));
    third.update();
    assert_eq!(tide(&third), moved());
    third.insert_resource(profile(Some(&folder), "ben"));
    third.update();
    assert_eq!(tide(&third), own);
}

#[test]
fn a_broken_file_stays_until_a_new_layout_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("anna.hud.ron");
    let broken = "(parts: { \"hud.tide\": (anchor: Nowhere) })";
    std::fs::write(&file, broken).unwrap();
    let mut app = app(Some(dir.path()), "anna");
    assert_eq!(tide(&app).anchor, Some(Anchor9::TopRight), "the default");
    let mut layout = app.world_mut().resource_mut::<HudLayout>();
    assert!(layout.take_unread() && !layout.take_unread(), "to be told once");
    // A changed setting and the end of the run save the profile, not this.
    set(&mut app, "quiet_harbour", SetBy::User);
    app.world_mut().resource_mut::<UiProfile>().dirty = true;
    app.world_mut().write_message(AppExit::Success);
    app.update();
    assert!(dir.path().join("anna.toml").exists());
    assert_eq!(std::fs::read_to_string(&file).unwrap(), broken);

    assert!(keep(&mut app, moved()));
    assert_eq!(sf_ui::read_hud_layout(&file).unwrap().as_ref(), Some(app.world().resource::<HudLayout>().player()));
    assert_eq!(std::fs::read_to_string(dir.path().join("anna.hud.broken.ron")).unwrap(), broken);
}

#[test]
fn a_layout_without_a_folder_or_a_file_to_write_is_still_in_use() {
    let mut memory = app(None, "anna");
    assert!(keep(&mut memory, moved()));
    assert_eq!(tide(&memory), moved());
    // The profiles folder is a file: nothing can be written there.
    let dir = tempfile::tempdir().unwrap();
    let blocked = dir.path().join("profiles");
    std::fs::write(&blocked, "").unwrap();
    let mut app = app(Some(&blocked), "anna");
    assert!(!keep(&mut app, moved()));
    assert_eq!(tide(&app), moved());
}

#[test]
fn the_setting_picks_what_the_players_own_goes_over() {
    let mut app = app(None, "anna");
    let own = tide(&app);
    assert_eq!((own.anchor, own.offset), (Some(Anchor9::TopRight), Some((0.0, 60.0))));
    assert!(keep(&mut app, HudPlace { opacity: Some(0.25), ..HudPlace::default() }));
    set(&mut app, "quiet_harbour", SetBy::User);
    let place = tide(&app);
    assert_eq!((place.anchor, place.scale, place.opacity), (Some(Anchor9::Left), Some(2.0), Some(0.25)), "per field, the player's first");
    set(&mut app, "default", SetBy::User);
    assert_eq!(tide(&app), HudPlace { opacity: Some(0.25), ..own });
}

#[test]
fn a_layout_whose_mod_is_gone_falls_back_until_it_is_there_again() {
    let mut app = app(None, "anna");
    let own = tide(&app);
    set(&mut app, "quiet_harbour", SetBy::User);
    app.world_mut().resource_mut::<HudLayout>().set_records(&records(""));
    app.update();
    assert_eq!(app.world().resource::<HudLayout>().chosen(), None);
    assert_eq!(tide(&app), own);
    // A game that names a layout of its own falls back to that one.
    app.world_mut().resource_mut::<HudLayout>().set_records(&records(r#"define(kind: "ui.hud_layout", id: "of_the_game", value: (parts: { "hud.tide": (anchor: Bottom) })),"#));
    set(&mut app, "of_the_game", SetBy::Mod);
    assert_eq!(app.world().resource::<HudLayout>().chosen(), Some("of_the_game"));
    app.world_mut().resource_mut::<HudLayout>().set_records(&records(LAYOUTS));
    app.update();
    assert_eq!(tide(&app).anchor, Some(Anchor9::Left));
}
