//! Main menu entry art (look pass L2): an entry with images shows its image part instead of its
//! label and swaps it by state; an entry without shows its label; the version text slot. And what the two looks
//! ([`MainMenuLook`]) do each their own way: what is lit, what the pointer does, second line, picture and scrim.

use bevy_input_focus::InputFocusVisible;
use bevy_picking::hover::Hovered;
use bevy_ui::Pressed;
use sf_ui::MainMenuLook::{self, Classic, Modern};

use super::*;

fn display(ui: &Ui, entity: Entity) -> Display {
    ui.world().get::<Node>(entity).unwrap().display
}

/// The image the entry's image part draws.
fn drawn(ui: &Ui, entry: Entity) -> Option<Handle<Image>> {
    let art = ui.world().get::<MainMenuEntryArt>(entry).unwrap();
    ui.world()
        .get::<ImageNode>(art.image())
        .map(|i| i.image.clone())
}

fn label_of(ui: &Ui, entry: Entity) -> Entity {
    ui.world().get::<Children>(entry).unwrap()[0]
}

/// Three distinct images.
fn art(ui: &mut Ui) -> MainMenuImages {
    let mut images = ui.world_mut().resource_mut::<Assets<Image>>();
    let [normal, over, pressed] = [(); 3].map(|()| images.add(Image::default()));
    MainMenuImages::new(normal, over, pressed)
}

/// The demo menu with art on New game (the first enabled entry, so focused) and Options.
fn open_with_art(look: MainMenuLook) -> (Ui, Entity, MainMenuImages) {
    let (mut ui, root) = open_main_menu_as(look, demo::main_menu());
    let images = art(&mut ui);
    {
        let mut screen = ui.world_mut().get_mut::<MainMenuScreen>(root).unwrap();
        for entry in &mut screen.model.entries {
            if entry.id == "new" || entry.id == "options" {
                entry.images = Some(images.clone());
            }
        }
    }
    ui.frames(2);
    (ui, root, images)
}

#[test]
fn an_entry_with_art_shows_its_image_instead_of_its_label() {
    let (ui, root, images) = open_with_art(Classic);
    let parts = main_menu_parts(&ui, root);
    for id in ["new", "options"] {
        let entry = parts.entry(id).unwrap();
        let image = ui.world().get::<MainMenuEntryArt>(entry).unwrap().image();
        assert_eq!(display(&ui, image), Display::Flex, "{id}: image shown");
        assert_eq!(display(&ui, label_of(&ui, entry)), Display::None, "{id}: label hidden");
        assert!(ui.class_of(entry).split_whitespace().any(|c| c == "image"));
        assert_eq!(ui.text_of(entry), ui.text_of(label_of(&ui, entry)), "the label stays (fallback)");
    }
    let options = parts.entry("options").unwrap();
    assert_eq!(drawn(&ui, options), Some(images.normal.clone()), "not focused: normal");
    // An entry without art: its label, no image.
    let load = parts.entry("load").unwrap();
    let image = ui.world().get::<MainMenuEntryArt>(load).unwrap().image();
    assert_eq!(display(&ui, image), Display::None);
    assert_eq!(display(&ui, label_of(&ui, load)), Display::Flex);
    assert_eq!(ui.text_of(load), "Load game");
    assert!(!ui.class_of(load).split_whitespace().any(|c| c == "image"));
    assert!(ui.world().get::<Hovered>(load).is_some(), "every entry tracks hover");
}

#[test]
fn art_follows_visible_focus_and_the_press() {
    let (mut ui, root, images) = open_with_art(Classic);
    let new = main_menu_parts(&ui, root).entry("new").unwrap();
    assert_eq!(ui.focus(), Some(new));
    ui.world_mut().insert_resource(InputFocusVisible(false));
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.normal.clone()), "focus not visible (mouse): normal");
    ui.world_mut().insert_resource(InputFocusVisible(true));
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.over.clone()), "pad or key focus: over");
    ui.world_mut().entity_mut(new).insert(Pressed);
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.pressed.clone()), "held: pressed");
    ui.world_mut().entity_mut(new).remove::<Pressed>();
    ui.world_mut().insert_resource(InputFocusVisible(false));
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.normal.clone()));

    // Art taken away by the app: the label again, same entity.
    ui.world_mut()
        .get_mut::<MainMenuScreen>(root)
        .unwrap()
        .model
        .entries[1]
        .images = None;
    ui.frames(1);
    assert_eq!(main_menu_parts(&ui, root).entry("new"), Some(new));
    assert_eq!(display(&ui, label_of(&ui, new)), Display::Flex);
    let image = ui.world().get::<MainMenuEntryArt>(new).unwrap().image();
    assert_eq!(display(&ui, image), Display::None);
}

#[test]
fn modern_art_follows_the_focus_alone() {
    let (mut ui, root, images) = open_with_art(Modern);
    let new = main_menu_parts(&ui, root).entry("new").unwrap();
    assert_eq!(ui.focus(), Some(new));
    assert_eq!(drawn(&ui, new), Some(images.over.clone()), "focused, by any device: over");
    ui.world_mut().entity_mut(new).insert(Pressed);
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.pressed.clone()), "held: pressed");
    ui.world_mut().entity_mut(new).remove::<Pressed>();
    ui.frames(1);
    assert_eq!(drawn(&ui, new), Some(images.over.clone()));
}

#[test]
fn hover_picks_over_and_the_press_wins() {
    let images = MainMenuImages::new(
        Handle::default(),
        Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(1), default()),
        Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(2), default()),
    );
    assert_eq!(images.pick(false, false), &images.normal);
    assert_eq!(images.pick(true, false), &images.over, "hovered or visibly focused");
    assert_eq!(images.pick(true, true), &images.pressed);
    assert_eq!(images.pick(false, true), &images.pressed);
}

#[test]
fn the_version_text_shows_when_set() {
    let (mut ui, root) = open_main_menu(demo::main_menu());
    let version = main_menu_parts(&ui, root).version();
    assert_eq!(display(&ui, version), Display::None, "empty: hidden");
    ui.world_mut()
        .get_mut::<MainMenuScreen>(root)
        .unwrap()
        .model
        .version = "Demo 1.2.3".into();
    ui.frames(1);
    assert_eq!(display(&ui, version), Display::Flex);
    assert_eq!(ui.text_of(version), "Demo 1.2.3");
    ui.world_mut()
        .get_mut::<MainMenuScreen>(root)
        .unwrap()
        .model
        .version
        .clear();
    ui.frames(1);
    assert_eq!(display(&ui, version), Display::None);
}

/// The entries that show themselves as focused: the class and the marker together.
fn lit(ui: &Ui, root: Entity) -> Vec<String> {
    let parts = main_menu_parts(ui, root);
    let on = |id: &&String| {
        let entry = parts.entry(id).unwrap();
        let class = ui.class_of(entry).split_whitespace().any(|c| c == "focused");
        let marker = ui.world().get::<MainMenuEntryArt>(entry).unwrap().marker();
        assert_eq!(class, display(ui, marker) == Display::Flex, "{id}");
        class
    };
    parts.order().iter().filter(on).cloned().collect()
}

/// The pad and the mouse move one focus: one entry is lit, and a disabled one never is.
#[test]
fn one_entry_is_lit_whatever_moves_the_focus() {
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    assert_eq!(lit(&ui, root), ["new"]);
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(lit(&ui, root), ["load"]);
    let point = |ui: &mut Ui, id: &str| {
        let entity = main_menu_parts(ui, root).entry(id).unwrap();
        let (pointer, hit) = pointer_hit(ui);
        ui.world_mut().trigger(PointerMove { entity, pointer, hit, delta: Vec2::X });
        ui.frames(2);
    };
    point(&mut ui, "options");
    assert_eq!(lit(&ui, root), ["options"]);
    assert_eq!(ui.focus(), main_menu_parts(&ui, root).entry("options"), "Enter takes the one under the mouse");
    point(&mut ui, "continue");
    assert_eq!(lit(&ui, root), ["options"], "disabled");
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(lit(&ui, root), ["load"]);
}

#[test]
fn an_entry_shows_its_second_line_when_it_has_one() {
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    let entry = main_menu_parts(&ui, root).entry("new").unwrap();
    let line = ui.world().get::<MainMenuEntryArt>(entry).unwrap().detail();
    assert_eq!(display(&ui, line), Display::None);
    ui.world_mut().get_mut::<MainMenuScreen>(root).unwrap().model.entries[1].detail = "Somewhere, day 3".into();
    ui.frames(1);
    assert_eq!((display(&ui, line), ui.text_of(line)), (Display::Flex, "Somewhere, day 3".into()));
}

/// An entry's picture shows only while that entry is lit, whichever way the focus went, and follows the model.
#[test]
fn the_lit_entrys_picture_shows() {
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    let part = main_menu_parts(&ui, root).picture();
    assert_eq!(display(&ui, part), Display::None, "nothing has one");
    let [first, second] = {
        let mut images = ui.world_mut().resource_mut::<Assets<Image>>();
        [(); 2].map(|()| images.add(Image::default()))
    };
    let give = |ui: &mut Ui, picture: Option<Handle<Image>>| {
        let mut screen = ui.world_mut().get_mut::<MainMenuScreen>(root).unwrap();
        screen.model.entries[1].picture = picture;
        ui.frames(1);
    };
    let shows = |ui: &Ui| {
        (display(ui, part) == Display::Flex).then(|| ui.world().get::<ImageNode>(part).unwrap().image.clone())
    };
    give(&mut ui, Some(first.clone()));
    assert_eq!(shows(&ui), Some(first), "\"new\" is lit");
    ui.tap(GamepadButton::DPadDown);
    assert_eq!(shows(&ui), None);
    give(&mut ui, Some(second.clone()));
    assert_eq!(shows(&ui), None);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(shows(&ui), Some(second));
    give(&mut ui, None);
    assert_eq!(shows(&ui), None);
}

/// Entries that come late go first and take the focus, but only from a player who has not touched the menu.
#[test]
fn a_late_first_entry_takes_the_focus_only_before_the_player_does() {
    let late = |ui: &mut Ui, root: Entity| {
        ui.world_mut().get_mut::<MainMenuScreen>(root).unwrap().model.set_enabled("continue", true);
        ui.frames(1);
        lit(ui, root)
    };
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    assert_eq!(late(&mut ui, root), ["continue"]);

    // Moved, though the focus is where it was.
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    ui.tap(GamepadButton::DPadDown);
    ui.tap(GamepadButton::DPadUp);
    assert_eq!(late(&mut ui, root), ["new"]);

    // The mouse on the entry that has the focus already.
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    let entity = main_menu_parts(&ui, root).entry("new").unwrap();
    let (pointer, hit) = pointer_hit(&mut ui);
    ui.world_mut().trigger(PointerMove { entity, pointer, hit, delta: Vec2::X });
    ui.frames(1);
    assert_eq!(late(&mut ui, root), ["new"]);

    // Chosen.
    let (mut ui, root) = open_main_menu_as(Modern, demo::main_menu());
    ui.tap(GamepadButton::South);
    assert_eq!(take_main_menu(&mut ui), ["new"]);
    assert_eq!(late(&mut ui, root), ["new"]);
}

fn scrims(ui: &mut Ui) -> usize {
    let mut names = ui.world_mut().query::<&Name>();
    names.iter(ui.world()).filter(|n| n.as_str() == "sf-main-menu-scrim").count()
}

/// Moves the pointer onto an entry: the move message and hover, as the picking backend writes them.
fn point_at(ui: &mut Ui, root: Entity, id: &str) {
    let entity = main_menu_parts(ui, root).entry(id).unwrap();
    let (pointer, hit) = pointer_hit(ui);
    ui.world_mut().trigger(PointerMove { entity, pointer, hit, delta: Vec2::X });
    ui.frames(2);
    // Hover comes from the backend's hit map before each update, empty here: set for the one system that reads it.
    ui.world_mut().entity_mut(entity).insert(Hovered(true));
    ui.world_mut().run_system_cached(main_menu::main_menu_entry_art).unwrap();
}

/// The classic look lights what the pointer is on and leaves the focus where the keys put it; it shows no mark, second line,
/// picture or scrim, though the model has them. The modern one is the same model with one focus and all of them.
#[test]
fn the_look_decides_what_the_same_model_shows() {
    let model = |images: &MainMenuImages, picture: &Handle<Image>| {
        let mut model = demo::main_menu();
        for entry in &mut model.entries {
            *entry = entry.clone().images(Some(images.clone())).detail("Day 3").picture(Some(picture.clone()));
        }
        model
    };
    for look in [Classic, Modern] {
        let modern = look == Modern;
        let (mut ui, root) = open_main_menu_as(look, demo::main_menu());
        let (images, picture) = (art(&mut ui), Handle::Uuid(bevy::asset::uuid::Uuid::from_u128(9), default()));
        ui.world_mut().insert_resource(InputFocusVisible(false));
        ui.world_mut().get_mut::<MainMenuScreen>(root).unwrap().model = model(&images, &picture);
        ui.frames(2);
        assert!(ui.class_of(root).split_whitespace().eq(["sf-main-menu", look.id()]), "{}", ui.class_of(root));
        assert_eq!(scrims(&mut ui), usize::from(modern));
        let entry = |ui: &Ui, id: &str| main_menu_parts(ui, root).entry(id).unwrap();
        let (new, options) = (entry(&ui, "new"), entry(&ui, "options"));

        point_at(&mut ui, root, "options");
        assert_eq!(ui.focus(), Some(if modern { options } else { new }), "{look:?}");
        assert_eq!(drawn(&ui, options), Some(images.over.clone()));
        assert_eq!(drawn(&ui, new), Some(images.normal.clone()));
        assert_eq!(lit(&ui, root).len(), usize::from(modern), "{look:?}: class and mark");
        let line = ui.world().get::<MainMenuEntryArt>(new).unwrap().detail();
        assert_eq!(display(&ui, line) == Display::Flex, modern);
        assert_eq!(display(&ui, main_menu_parts(&ui, root).picture()) == Display::Flex, modern);
        ui.world_mut().trigger(Activate { entity: options });
        ui.frames(1);
        assert_eq!(take_main_menu(&mut ui), ["options"]);
    }
}
