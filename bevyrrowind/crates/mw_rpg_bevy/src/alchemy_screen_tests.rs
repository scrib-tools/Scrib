//! The brewing screen over the real UI, the shipped words and records, and made-up ingredients.

use std::time::Duration;

use bevy::input::gamepad::{Gamepad, GamepadButton};
use bevy_app::App;
use bevy_time::TimeUpdateStrategy;
use sf_records::RecordDb;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::{CraftPart, CraftScreen, CraftScreenModel};

use crate::alchemy::AlchemySession;
use crate::alchemy_screen::ALCHEMY;
use crate::alchemy_tests::{ASH, LEAF, MORTAR, ROOT, app_with, bag, set_skill, use_item};

/// The real UI without a window, with the shipped words.
pub(crate) fn real_ui(app: &mut App) {
    use bevy::prelude::*;
    app.add_plugins((TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin, bevy::text::TextPlugin, bevy::ui::UiPlugin))
        .add_plugins((bevy::input::InputPlugin, PickingPlugin, InteractionPlugin, bevy_enhanced_input::prelude::EnhancedInputPlugin))
        .add_plugins((sf_ui_bevy::SfUiPlugin, sf_ui_bevy::UiTextPlugin, sf_ui_screens::SfScreensPlugin))
        .insert_resource(sf_ui_bevy::UiRegistryRes(sf_ui::UiRegistry::build(&RecordDb::new()).0));
    let en: sf_ui::LanguageIdentifier = "en".parse().unwrap();
    let words = sf_ui::L10nSource { mod_id: "bevyrrowind".into(), locale: en.clone(), path: "l10n/en/bevyrrowind.ftl".into(), text: mw_base::GAME.text("l10n/en/bevyrrowind.ftl") };
    let (localizer, issues) = sf_ui::Localizer::build(&[en], &[words], false);
    assert!(issues.is_empty(), "{issues:?}");
    app.insert_resource(UiLocalizer(localizer));
}

/// The brewer at the open screen, a gamepad in hand.
fn brewing(items: &[(&str, u32)], skill: f32) -> App {
    use bevy::prelude::*;
    let mut app = app_with(items, |app| {
        real_ui(app);
        crate::alchemy_screen::add(app);
        app.finish();
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(16)));
    app.world_mut().spawn(Gamepad::default());
    set_skill(&mut app, skill);
    use_item(&mut app, MORTAR);
    app.update();
    app.update();
    // What `pause_menu` does for the whole game.
    assert!(is_open(&app) && app.world().resource::<ScreenStackRes>().0.pauses_game());
    app.world_mut().resource_mut::<Time<Virtual>>().pause();
    app
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(ALCHEMY)
}

pub(crate) fn tap(app: &mut App, button: GamepadButton) {
    for down in [true, false] {
        let mut pads = app.world_mut().query::<&mut Gamepad>();
        let mut pad = pads.single_mut(app.world_mut()).unwrap();
        if down {
            pad.digital_mut().press(button);
        } else {
            pad.digital_mut().release(button);
        }
        pad.analog_mut().set(button, if down { 1.0 } else { 0.0 });
        (0..3).for_each(|_| app.update());
    }
}

pub(crate) fn taps(app: &mut App, buttons: &[GamepadButton]) {
    for button in buttons {
        tap(app, *button);
    }
}

fn screen(app: &mut App) -> CraftScreen {
    app.world_mut().query::<&CraftScreen>().single(app.world()).unwrap().clone()
}

/// The model without Fluent's direction marks.
fn shown(app: &mut App) -> CraftScreenModel {
    let bare = |s: &mut String| s.retain(|c| !matches!(c, '\u{2068}' | '\u{2069}'));
    let mut model = screen(app).model;
    for item in &mut model.items {
        bare(&mut item.name);
        item.detail.blocks[0].lines.iter_mut().for_each(|l| bare(&mut l.name));
    }
    model.slots.iter_mut().for_each(|s| bare(&mut s.text));
    model.result.blocks.iter_mut().flat_map(|b| &mut b.lines).for_each(|l| [&mut l.name, &mut l.about, &mut l.value].into_iter().for_each(bare));
    [&mut model.amount, &mut model.note, &mut model.name].into_iter().for_each(bare);
    model
}

fn items(model: &CraftScreenModel) -> Vec<(String, String, bool)> {
    let effects = |i: &sf_ui_screens::CraftItemView| i.detail.blocks[0].lines.iter().map(|l| l.name.clone()).collect::<Vec<_>>().join(", ");
    model.items.iter().map(|i| (format!("{} × {}", i.name, i.value), effects(i), i.matches)).collect()
}

use GamepadButton::{DPadDown, DPadLeft, DPadRight, DPadUp, East, South};

#[test]
fn a_brew_with_the_pad_alone() {
    let mut app = brewing(&[(MORTAR, 1), (LEAF, 3), (ROOT, 2), (ASH, 1)], 90.0);
    let model = shown(&mut app);
    let names: Vec<_> = items(&model).iter().map(|i| i.0.clone()).collect();
    assert_eq!(names, ["test_ash × 1", "test_leaf × 3", "test_root × 2"], "by name");
    assert_eq!((model.note.as_str(), model.ready), ("Choose at least two ingredients.", false));
    assert_eq!(model.amount, "", "no number while nothing is chosen");
    // The leaf; the focus is then on the root, which goes with it.
    taps(&mut app, &[DPadDown, South]);
    let model = shown(&mut app);
    assert_eq!(items(&model).iter().map(|i| i.2).collect::<Vec<_>>(), [false, true], "{model:?}");
    assert_eq!(model.amount, "", "nor with one");
    taps(&mut app, &[South]);
    let model = shown(&mut app);
    assert_eq!(model.slots.iter().filter(|s| s.filled).count(), 2);
    assert!(model.ready && model.note.is_empty(), "{model:?}");
    let made = &model.result.blocks[0].lines;
    assert_eq!(made.last().unwrap().value, "100%");
    assert!(made[0].about.contains(" points, for ") && !model.name.is_empty(), "{model:?}");
    // Up to the amount: two of two, then Brew.
    taps(&mut app, &[DPadRight, DPadUp, DPadRight, DPadRight]);
    assert_eq!(shown(&mut app).amount, "Brew 2 of 2");
    taps(&mut app, &[DPadDown, South]);
    let bag = bag(&app);
    assert_eq!((bag.len(), &bag[1], bag[3].1), (4, &(LEAF.to_owned(), 1), 2), "{bag:?}");
    let model = shown(&mut app);
    assert_eq!((model.note.as_str(), model.ready), ("Made 2 of 2.", false), "the roots are used up");
    tap(&mut app, East);
    assert!(!is_open(&app), "Back leaves");
}

#[test]
fn closing_gives_everything_back() {
    let kept = [(MORTAR, 1), (LEAF, 1), (ROOT, 1)];
    let mut app = brewing(&kept, 90.0);
    let before = bag(&app);
    taps(&mut app, &[South, South]);
    assert_eq!(app.world().resource::<AlchemySession>().open.as_ref().unwrap().slots.len(), 2);
    tap(&mut app, East);
    assert_eq!((is_open(&app), &app.world().resource::<AlchemySession>().open), (false, &None), "Back");
    assert_eq!(bag(&app), before);
    // Opened again it is empty; the stack taken away (a load, the main menu) ends the session too.
    use_item(&mut app, MORTAR);
    app.update();
    assert_eq!(shown(&mut app).slots.iter().filter(|s| s.filled).count(), 0);
    app.world_mut().resource_mut::<ScreenStackRes>().0.close(ALCHEMY);
    app.update();
    assert_eq!(app.world().resource::<AlchemySession>().open, None);
}

/// A place is emptied by confirm; its ingredient is in the list again.
#[test]
fn a_filled_place_gives_its_ingredient_back_to_the_list() {
    let mut app = brewing(&[(MORTAR, 1), (LEAF, 1), (ROOT, 1)], 90.0);
    taps(&mut app, &[South, DPadRight, DPadUp, DPadUp, DPadUp, DPadUp, DPadUp, DPadUp]);
    assert_eq!(screen(&mut app).focus(), Some(CraftPart::Slot(0)));
    tap(&mut app, South);
    assert_eq!(shown(&mut app).items.len(), 2);
    tap(&mut app, DPadLeft);
    assert!(matches!(screen(&mut app).focus(), Some(CraftPart::Item(_))));
}

/// Nothing gives away what a brewer without skill cannot know: no names, no marks.
#[test]
fn an_unskilled_brewer_is_told_nothing_hidden() {
    let mut app = brewing(&[(MORTAR, 1), (LEAF, 1), (ROOT, 1)], 10.0);
    assert_eq!(items(&shown(&mut app)), [("test_leaf × 1", "One effect you cannot tell yet", false), ("test_root × 1", "2 effects you cannot tell yet", false)].map(|(name, effects, matches)| (name.to_owned(), effects.to_owned(), matches)));
    tap(&mut app, South);
    assert!(!shown(&mut app).items[0].matches);
    tap(&mut app, South);
    let model = shown(&mut app);
    assert_eq!((model.result.blocks[0].lines[0].name.as_str(), model.name.as_str()), ("One effect you cannot tell yet", "Unknown potion"), "{model:?}");
}

/// Use on a tool plays its own sound, not the drink's; the shipped rows.
#[test]
fn a_tool_does_not_sound_like_a_drink() {
    let mut db = RecordDb::new();
    sf_ui::motion::register_feel_kind(&mut db).unwrap();
    let src = db.add_source("base", &[]);
    let _ = sf_records::apply_record_file(&mut db, src, &mw_base::GAME.text("records/inventory.ron"), sf_records::RecordFormat::Ron).unwrap();
    let cue = sf_ui::motion::FeelTable::from_db(&db).resolve("inventory.use", Some("apparatus")).sound;
    assert_eq!(cue.expect("a sound").as_str().to_ascii_lowercase(), "item apparatus up");
}

/// The potion's name goes in a record: none of the marks Fluent puts around the attribute's name.
#[test]
fn the_suggested_name_has_no_hidden_marks() {
    let mut app = brewing(&[(MORTAR, 1), (ROOT, 1), (ASH, 1)], 90.0);
    taps(&mut app, &[South, South]);
    let name = screen(&mut app).model.name;
    assert!(name.contains(": ") && !name.contains(['\u{2068}', '\u{2069}']), "{name:?}");
}
