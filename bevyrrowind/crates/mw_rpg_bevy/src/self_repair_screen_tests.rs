//! The repair screen over the real UI, the shipped words and records, and made-up gear.

use std::time::Duration;

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy::input_focus::InputFocus;
use bevy_app::App;
use bevy_time::TimeUpdateStrategy;
use sf_rpg::{AttrValue, Attrs};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_screens::{SheetRow, SheetScreen, SheetScreenParts};

use crate::alchemy_screen_tests::{real_ui, tap, taps};
use crate::alchemy_tests::use_item;
use crate::magic_window::unmarked;
use crate::self_repair::RepairSession;
use crate::self_repair_screen::SELF_REPAIR;
use crate::self_repair_tests::{HAMMER, SWORD, app_with, set_skill, switch, worn};

use GamepadButton::{DPadDown, DPadLeft, DPadRight, DPadUp, East, South};

/// A certain hand (Armorer 90) with a gamepad, the bag at hand.
fn standing(items: &[(&str, u32, Attrs)]) -> App {
    let mut app = app_with(items, |app| {
        real_ui(app);
        crate::self_repair_screen::add(app);
        app.finish();
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    app.world_mut().spawn(Gamepad::default());
    set_skill(&mut app, 90.0);
    app
}

/// [`standing`], then Use on the hammer.
fn repairing(items: &[(&str, u32, Attrs)]) -> App {
    let mut app = standing(items);
    use_item(&mut app, HAMMER);
    app.update();
    app.update();
    // What `pause_menu` does for the whole game.
    assert!(is_open(&app) && app.world().resource::<ScreenStackRes>().0.pauses_game());
    app.world_mut().resource_mut::<bevy_time::Time<bevy_time::Virtual>>().pause();
    app
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(SELF_REPAIR)
}

fn screen(app: &mut App) -> SheetScreen {
    app.world_mut().query::<&SheetScreen>().single(app.world()).unwrap().clone()
}

/// The damaged pieces' conditions as shown.
fn pieces(app: &mut App) -> Vec<String> {
    screen(app).model.columns[0].iter().flat_map(|s| &s.rows).map(|r| unmarked(r.value.clone())).collect()
}

/// The focused row, which is the one that is drawn focused.
fn focused(app: &mut App) -> SheetRow {
    let parts = app.world_mut().query::<(&SheetScreen, &SheetScreenParts)>().single(app.world()).unwrap();
    let drawn = parts.1.row(parts.0.focus());
    assert!(drawn.is_some() && app.world().resource::<InputFocus>().get() == drawn, "the focus is on a row that is there");
    let mut row = screen(app).focused().expect("a row").clone();
    for text in [&mut row.name, &mut row.value, &mut row.detail] {
        *text = unmarked(std::mem::take(text));
    }
    row
}

fn at(app: &mut App) -> (String, String) {
    let row = focused(app);
    (row.name, row.value)
}

fn texts(name: &str, value: &str) -> (String, String) {
    (name.to_owned(), value.to_owned())
}

#[test]
fn every_row_is_reached_by_pad() {
    let mut app = repairing(&[(SWORD, 1, worn(5)), (SWORD, 1, worn(250)), (SWORD, 1, worn(900)), (HAMMER, 1, Attrs::new())]);
    for condition in ["5 / 1000", "250 / 1000", "900 / 1000"] {
        assert_eq!(at(&mut app), texts("Reed Sword", condition));
        tap(&mut app, DPadDown);
    }
    assert_eq!(at(&mut app).1, "900 / 1000", "the last one stays");
    let bars: Vec<_> = screen(&mut app).model.columns[0][0].rows.iter().map(|r| r.progress.unwrap()).collect();
    assert_eq!(bars, [0.005, 0.25, 0.9]);
    taps(&mut app, &[DPadRight, DPadUp]);
    assert_eq!(at(&mut app), texts("Clay Hammer", "Uses: 3, Quality: 0.5"));
    tap(&mut app, South);
    assert!(is_open(&app) && focused(&mut app).detail.is_empty(), "the tool itself is not chosen");
    tap(&mut app, DPadDown);
    assert_eq!(at(&mut app), texts("Close", ""));
    tap(&mut app, DPadLeft);
    assert_eq!(at(&mut app).0, "Reed Sword");
}

#[test]
fn a_mended_row_leaves_the_list() {
    let marked = worn(998).with("test.mark", AttrValue::Int(8));
    let mut app = repairing(&[(SWORD, 1, worn(999)), (SWORD, 1, worn(900)), (SWORD, 1, marked), (HAMMER, 40, Attrs::new())]);
    assert_eq!(pieces(&mut app), ["999 / 1000", "900 / 1000", "998 / 1000"]);
    tap(&mut app, South);
    assert_eq!(pieces(&mut app), ["900 / 1000", "998 / 1000"]);
    assert_eq!(at(&mut app).1, "900 / 1000", "the next one takes its place");
    // The last of the list, until it is whole.
    tap(&mut app, DPadDown);
    let until = |app: &mut App, left: usize| {
        for _ in 0..100 {
            if pieces(app).len() == left {
                return;
            }
            tap(app, South);
        }
        panic!("not whole after 100 tries");
    };
    until(&mut app, 1);
    assert_eq!(at(&mut app).1, "900 / 1000", "the one before it");
    until(&mut app, 0);
    let row = focused(&mut app);
    assert_eq!(row.name, "Close");
    assert!(row.detail.ends_with("You have nothing left that needs repair."), "{}", row.detail);
    assert!(is_open(&app), "it stays open");
}

#[test]
fn a_whole_repair_with_the_pad_alone() {
    let mut app = repairing(&[(SWORD, 1, worn(5)), (SWORD, 1, worn(999)), (HAMMER, 1, worn(2)), (HAMMER, 1, Attrs::new())]);
    assert_eq!(unmarked(screen(&mut app).model.heading), "Repair");
    tap(&mut app, South);
    let row = focused(&mut app);
    let points = row.detail.strip_prefix("Reed Sword: Repair successful. (+").and_then(|s| s.strip_suffix(')')).unwrap_or_else(|| panic!("{}", row.detail));
    let points: i64 = points.parse().unwrap();
    assert_eq!(row.value, format!("{} / 1000", 5 + points), "the focus stays on it");
    // The other is whole at the first try, which is the tool's last use: the next hammer is taken up.
    taps(&mut app, &[DPadDown, South]);
    let row = focused(&mut app);
    assert_eq!(row.detail, "Reed Sword: Repair successful. (+1)\nYour Clay Hammer is used up.");
    assert_eq!((pieces(&mut app).len(), row.value), (1, format!("{} / 1000", 5 + points)));
    tap(&mut app, DPadRight);
    assert_eq!(at(&mut app), texts("Clay Hammer", "Uses: 3, Quality: 0.5"));
    taps(&mut app, &[DPadDown, South]);
    assert_eq!((is_open(&app), &app.world().resource::<RepairSession>().open), (false, &None), "Close leaves");
}

#[test]
fn use_on_a_hammer_opens_the_screen_only_when_switched_on() {
    let mut app = standing(&[(SWORD, 1, worn(5)), (HAMMER, 1, Attrs::new())]);
    switch(&mut app, false);
    use_item(&mut app, HAMMER);
    app.update();
    assert!(!is_open(&app));
    switch(&mut app, true);
    use_item(&mut app, HAMMER);
    app.update();
    assert!(is_open(&app));
    // Back leaves it, and so does the stack taken away (a load, the main menu).
    tap(&mut app, East);
    assert_eq!((is_open(&app), &app.world().resource::<RepairSession>().open), (false, &None), "Back");
    use_item(&mut app, HAMMER);
    app.update();
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(SELF_REPAIR);
    app.update();
    assert_eq!(app.world().resource::<RepairSession>().open, None);
}

#[test]
fn with_no_tool_or_nothing_to_mend_it_says_so() {
    let mut app = repairing(&[(SWORD, 1, worn(5)), (HAMMER, 1, worn(1))]);
    tap(&mut app, South);
    let row = focused(&mut app);
    assert!(row.muted && row.detail.ends_with("\nYour Clay Hammer is used up.\nYou have no other tool of this kind."), "{}", row.detail);
    tap(&mut app, South);
    let again = focused(&mut app);
    assert_eq!((again.value, again.detail.as_str()), (row.value, "You have no other tool of this kind."));
    tap(&mut app, DPadRight);
    assert_eq!(at(&mut app), texts("None", ""));

    let mut app = repairing(&[(SWORD, 1, Attrs::new()), (HAMMER, 1, Attrs::new())]);
    let row = focused(&mut app);
    assert_eq!((row.name.as_str(), row.detail.as_str()), ("Close", "You have nothing left that needs repair."));
    tap(&mut app, South);
    assert!(!is_open(&app));
}
