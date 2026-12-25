//! The map (`map_screen.rs`): the arrow and the target sit where the world says, tiles fill the screen, drag and zoom move it.

use bevy::camera::visibility::VisibilityPlugin;
use bevy::camera::{CameraProjectionPlugin, CameraUpdateSystems};
use bevy::ecs::system::RunSystemOnce;
use bevy::input::ButtonState;
use bevy::input::mouse::{MouseButtonInput, MouseScrollUnit, MouseWheel};
use bevy::math::CompassOctant;
use bevy::picking::events::PointerPress;
use bevy::picking::input::PointerInputPlugin;
use bevy::picking::pointer::PointerButton;
use bevy::render::camera::camera_system;
use bevy::render::texture::ManualTextureViews;
use bevy::ui::UiScale;
use bevy::window::{PrimaryWindow, WindowEvent, WindowPlugin};
use sf_map::{MapLayer, MapLayerId, MapParams, PinId, Rect2, RevealGrid, TileId};
use sf_ui_bevy::page::{Page, PageAim, PagePointer, Pages};
use sf_ui_bevy::{Device, InputMode, UiNavEvent};

use super::*;
use super::tests_legend::{legend_ui, line};
use crate::{Legend, MapIntent, MapLabel, MapScreen, MapScreenEvent, MapScreenParts, MapTiles};

/// 4 km square, 1 m a pixel: five levels.
fn layer() -> MapLayer {
    MapLayer {
        id: MapLayerId::new("land"),
        bounds_m: Rect2::new(Vec2::splat(-2048.0), Vec2::splat(2048.0)),
        reveal_cell_m: None,
        m_per_px: 1.0,
        style: sf_records::RecordId::new("plain"),
    }
}

pub(super) fn screen() -> MapScreen {
    let mut s = MapScreen::new(layer(), MapParams::default());
    s.here = Some((Vec2::new(300.0, -200.0), 90.0));
    s
}

fn parts(ui: &Ui, root: Entity) -> &MapScreenParts {
    ui.world().get::<MapScreenParts>(root).unwrap()
}

/// The middle of a node, in UI pixels.
fn middle(ui: &Ui, entity: Entity) -> Vec2 {
    let scale = ui.world().get::<ComputedNode>(entity).unwrap().inverse_scale_factor();
    ui.world().get::<UiGlobalTransform>(entity).unwrap().translation * scale
}

fn shown(ui: &Ui, entity: Entity) -> bool {
    ui.world().get::<Node>(entity).unwrap().display != Display::None
}

fn name(text: &str, priority: u8, at: Vec2) -> MapLabel {
    MapLabel { id: sf_records::RecordId::new(text), priority, text: text.into(), at }
}

/// The names one can read now.
fn read(ui: &Ui, root: Entity) -> Vec<String> {
    let visible = |e: Entity| ui.world().get::<Visibility>(e) != Some(&Visibility::Hidden);
    parts(ui, root).names().filter(|(_, e)| visible(*e)).map(|(l, _)| l.text.clone()).collect()
}

fn change(ui: &mut Ui, root: Entity, f: impl FnOnce(&mut MapScreen)) {
    f(&mut ui.world_mut().get_mut::<MapScreen>(root).unwrap());
    ui.frames(3);
}

#[test]
fn it_opens_on_the_player_and_the_marks_sit_where_the_world_says() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let (arrow, target) = (parts(&ui, root).arrow, parts(&ui, root).target);
    let size = ui.world().get::<MapScreen>(root).unwrap().viewport();
    assert!(size.min_element() > 0.0);
    assert!(middle(&ui, arrow).distance(size * 0.5) < 1.5, "in the middle: {}", middle(&ui, arrow));
    let turn = ui.world().get::<UiTransform>(arrow).unwrap().rotation;
    assert!((turn * Vec2::NEG_Y).distance(Vec2::X) < 1e-4, "north is up, so east is right: {turn:?}");
    assert!(!shown(&ui, target), "nothing gave a target");

    change(&mut ui, root, |s| s.target = Some(Vec2::new(400.0, -200.0)));
    assert!(shown(&ui, target));
    let zoom = ui.world().get::<MapScreen>(root).unwrap().view().zoom;
    assert!((zoom - size.x / MapParams::default().open_span_m).abs() < 1e-4, "{zoom}");
    let off = middle(&ui, target) - middle(&ui, arrow);
    assert!(off.distance(Vec2::new(100.0 * zoom, 0.0)) < 1.5, "100 m east: {off}");
    change(&mut ui, root, |s| s.target = None);
    assert!(!shown(&ui, target));
    change(&mut ui, root, |s| s.here = None);
    assert!(!shown(&ui, arrow), "never seen on a map");
}

#[test]
fn directions_move_it_the_tab_buttons_zoom_and_the_edge_holds() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let view = |ui: &Ui| ui.world().get::<MapScreen>(root).unwrap().view().clone();
    let before = view(&ui);
    ui.tap(GamepadButton::DPadRight);
    assert!(view(&ui).centre.x > before.centre.x, "right looks further east");
    ui.tap(GamepadButton::RightTrigger);
    assert!(view(&ui).zoom > before.zoom);
    ui.tap(GamepadButton::LeftTrigger);
    assert!((view(&ui).zoom - before.zoom).abs() < 1e-4);
    ui.world_mut().write_message(MouseWheel {
        unit: MouseScrollUnit::Line,
        x: 0.0,
        y: 1.0,
        window: Entity::PLACEHOLDER,
        phase: bevy::input::touch::TouchPhase::Moved,
    });
    ui.frames(2);
    assert!(view(&ui).zoom > before.zoom, "a notch up");
    change(&mut ui, root, |s| s.pan(Vec2::splat(1e6)));
    let (v, size) = (view(&ui), ui.world().get::<MapScreen>(root).unwrap().viewport());
    assert!(v.screen_to_world(Vec2::ZERO, size).distance(Vec2::splat(-2048.0)) < 0.5, "the corner of the land, no further");
}

#[test]
fn tiles_cover_the_screen_a_coarse_one_stands_in_and_the_limit_holds() {
    let mut ui = Ui::new();
    let handles = {
        let mut images = ui.world_mut().resource_mut::<Assets<Image>>();
        [images.add(Image::default()), images.reserve_handle()]
    };
    // Only the single tile over everything is ready; the rest never arrives.
    let give = handles.clone();
    let mut s = screen();
    s.params.resident_tiles = 32;
    s.tiles = Some(MapTiles::new(|_| true, move |_, t: TileId| give[usize::from(t.level != 4)].clone()));
    let root = ui.open("lockpick", s);
    let drawn = |ui: &Ui| parts(ui, root).drawn().map(|(t, _)| t).collect::<Vec<_>>();
    assert_eq!(drawn(&ui), [TileId { level: 4, x: 0, y: 0 }]);
    ui.world_mut().resource_mut::<Assets<Image>>().insert(handles[1].id(), Image::default()).unwrap();
    ui.frames(3);
    let fine = drawn(&ui);
    assert!(fine.len() > 1 && fine.iter().all(|t| t.level < 4), "{fine:?}");
    for _ in 0..40 {
        ui.tap(GamepadButton::DPadLeft);
        ui.tap(GamepadButton::DPadUp);
        ui.tap(GamepadButton::RightTrigger);
    }
    let visible = drawn(&ui).len();
    assert!(parts(&ui, root).resident() <= 32.max(visible + 1), "{}", parts(&ui, root).resident());
}

/// Asking whether a tile exists loads nothing: one load per tile the view wants, however many frames pass.
#[test]
fn only_wanted_tiles_are_loaded_and_each_once() {
    let mut ui = Ui::new();
    let loads = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (log, mut s) = (loads.clone(), screen());
    // The finest level was never made: the view asks for it and gets the next one.
    s.tiles = Some(MapTiles::new(
        |t| t.level > 0,
        move |_, t| {
            log.lock().unwrap().push(t);
            Handle::default()
        },
    ));
    s.params.open_span_m = 400.0;
    let root = ui.open("lockpick", s);
    ui.frames(20);
    let loaded = loads.lock().unwrap().clone();
    assert!(loaded.len() > 1, "{loaded:?}");
    assert!(loaded.iter().all(|t| t.level > 0), "never made: {loaded:?}");
    let once: std::collections::BTreeSet<_> = loaded.iter().collect();
    assert_eq!(once.len(), loaded.len(), "each once: {loaded:?}");
    assert_eq!(parts(&ui, root).resident(), loaded.len(), "all of them are held for the view");
    assert!(loaded.len() < 16, "a corner of the land, not all of it: {loaded:?}");
}

#[test]
fn names_and_the_notice_are_read_and_a_new_list_replaces_the_old() {
    let mut ui = Ui::new();
    let mut s = screen();
    s.notice = "Nobody drew this map".into();
    s.labels = vec![name("Old Mill", 1, Vec2::new(300.0, -200.0))];
    let root = ui.open("lockpick", s);
    let text = ui.text_of(root);
    assert!(text.contains("Nobody drew this map") && text.contains("Old Mill"), "{text}");
    assert_eq!(parts(&ui, root).drawn().count(), 0, "no pictures, and it still opens");
    change(&mut ui, root, |s| s.labels = vec![name("Ford", 1, Vec2::ZERO)]);
    let text = ui.text_of(root);
    assert!(text.contains("Ford") && !text.contains("Old Mill"), "{text}");
}

/// Boxes come from the texts as they were laid out: of two in each other's way the higher priority stays, and zooming in
/// makes room for both.
#[test]
fn names_that_would_overlap_give_way_and_come_back_with_room() {
    let mut ui = Ui::new();
    let mut s = screen();
    s.labels = vec![name("Old Mill by the River", 1, Vec2::new(300.0, -200.0)), name("Great Harbour", 5, Vec2::new(320.0, -200.0)), name("Far Ford", 1, Vec2::new(300.0, 100.0))];
    let root = ui.open("lockpick", s);
    ui.frames(3);
    assert_eq!(read(&ui, root), ["Great Harbour", "Far Ford"]);
    let node = parts(&ui, root).names().nth(1).unwrap().1;
    let (view, size) = { let s = ui.world().get::<MapScreen>(root).unwrap(); (s.view().clone(), s.viewport()) };
    assert!(middle(&ui, node).distance(view.world_to_screen(Vec2::new(320.0, -200.0), size)) < 1.5, "centred on its place");
    change(&mut ui, root, |s| {
        s.labels[1].at = Vec2::new(320.0, -170.0);
        s.zoom(10.0, None);
    });
    ui.frames(3);
    assert!(read(&ui, root).contains(&"Old Mill by the River".to_owned()), "{:?}", read(&ui, root));
}

/// How opaque the cover's picture is under a place on the map, going through the node's rectangle on screen; `None`: not
/// under the cover's node.
fn covered(ui: &Ui, root: Entity, world: Vec2) -> Option<u8> {
    let s = ui.world().get::<MapScreen>(root).unwrap();
    let cover = parts(ui, root).cover;
    let image = ui.world().resource::<Assets<Image>>().get(&ui.world().get::<ImageNode>(cover).unwrap().image).unwrap();
    let node = ui.world().get::<ComputedNode>(cover).unwrap();
    let size = node.size() * node.inverse_scale_factor();
    let part = (s.view().world_to_screen(world, s.viewport()) - (middle(ui, cover) - size * 0.5)) / size;
    let inside = part.min_element() >= 0.0 && part.max_element() < 1.0;
    let texel = (part * image.size_f32()).as_uvec2();
    inside.then(|| image.data.as_ref().unwrap()[((texel.y * image.width() + texel.x) * 4 + 3) as usize])
}

#[test]
fn unexplored_land_is_covered_and_an_explored_cell_is_clear_where_it_lies() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let (inside, beside) = (Vec2::new(310.0, -210.0), Vec2::new(310.0, -280.0));
    assert_eq!((covered(&ui, root, inside), covered(&ui, root, beside)), (Some(255), Some(255)), "no grid: all of it");
    for corner in [Vec2::splat(-2047.0), Vec2::splat(2047.0)] {
        assert_eq!(covered(&ui, root, corner), Some(255), "the whole layer: {corner}");
    }
    let mut grid = RevealGrid::new(&layer().bounds_m, 64.0);
    let (i, j) = grid.cell_of(inside).unwrap();
    grid.set(i, j);
    change(&mut ui, root, |s| s.set_explored(Some(&grid)));
    assert_eq!((covered(&ui, root, inside), covered(&ui, root, beside)), (Some(0), Some(255)));
    change(&mut ui, root, |s| {
        s.zoom(3.0, None);
        s.pan(Vec2::new(-40.0, 25.0));
    });
    assert_eq!((covered(&ui, root, inside), covered(&ui, root, beside)), (Some(0), Some(255)), "it moves with the land");
    change(&mut ui, root, |s| s.set_explored(None));
    assert_eq!(covered(&ui, root, inside), Some(255));
    let image = ui.world().get::<ImageNode>(parts(&ui, root).cover).unwrap().image.clone();
    let sampler = &ui.world().resource::<Assets<Image>>().get(&image).unwrap().sampler;
    assert_eq!(*sampler, bevy::image::ImageSampler::linear(), "soft edges whatever the game's default is");
    // Over the tiles, under the names and the marks.
    let p = parts(&ui, root);
    let order: Vec<Entity> = ui.world().get::<Children>(p.surface).unwrap().iter().collect();
    let place = |e: Entity| order.iter().position(|o| *o == e).unwrap();
    assert_eq!(place(p.cover), 1, "the tiles are first");
    assert!(place(p.cover) < place(p.arrow) && place(p.cover) < place(p.target));
}

#[test]
fn the_cover_is_made_again_only_when_other_land_is_explored() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let id = ui.world().get::<ImageNode>(parts(&ui, root).cover).unwrap().image.id();
    // Messages last two frames: counted after each.
    let made = |ui: &mut Ui, f: &dyn Fn(&mut MapScreen)| {
        f(&mut ui.world_mut().get_mut::<MapScreen>(root).unwrap());
        let mut count = 0;
        for _ in 0..4 {
            ui.frames(1);
            count += ui.world_mut().resource_mut::<Messages<AssetEvent<Image>>>().drain().filter(|e| e.is_modified(id)).count();
        }
        count
    };
    let mut grid = RevealGrid::new(&layer().bounds_m, 64.0);
    grid.set(3, 3);
    assert_eq!(made(&mut ui, &|s| s.set_explored(Some(&grid))), 1);
    let same = |s: &mut MapScreen| {
        s.set_explored(Some(&grid.clone()));
        s.zoom(1.0, None);
    };
    assert_eq!(made(&mut ui, &same), 0, "the same land");
    // One cell less and one more: a loaded game's grid may count its changes from anywhere.
    let mut other = RevealGrid::new(&layer().bounds_m, 64.0);
    other.set(4, 3);
    assert_eq!(other.revision(), grid.revision());
    assert_eq!(made(&mut ui, &|s| s.set_explored(Some(&other))), 1);
}

/// Switched off, the cover is not drawn and its picture is not made; back on, it lies where the land is now and shows what was
/// explored meanwhile.
#[test]
fn the_cover_goes_when_switched_off_and_comes_back_up_to_date() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let (cover, inside, beside) = (parts(&ui, root).cover, Vec2::new(310.0, -210.0), Vec2::new(310.0, -280.0));
    assert!(shown(&ui, cover));
    let mut grid = RevealGrid::new(&layer().bounds_m, 64.0);
    let (i, j) = grid.cell_of(inside).unwrap();
    grid.set(i, j);
    let texels = |ui: &Ui| {
        let image = &ui.world().get::<ImageNode>(cover).unwrap().image;
        ui.world().resource::<Assets<Image>>().get(image).unwrap().data.clone().unwrap()
    };
    let before = texels(&ui);
    change(&mut ui, root, |s| {
        s.params.cover_enabled = false;
        s.set_explored(Some(&grid));
        s.zoom(2.0, None);
        s.pan(Vec2::new(-40.0, 25.0));
    });
    assert!(!shown(&ui, cover));
    assert_eq!(texels(&ui), before, "no picture while nobody sees it");
    change(&mut ui, root, |s| s.params.cover_enabled = true);
    assert!(shown(&ui, cover));
    assert_eq!((covered(&ui, root, inside), covered(&ui, root, beside)), (Some(0), Some(255)));
    // Off before it opens.
    let mut off = screen();
    off.params.cover_enabled = false;
    let mut ui = Ui::new();
    let root = ui.open("lockpick", off);
    assert!(!shown(&ui, parts(&ui, root).cover));
}

/// The notice has its own dark plate; without a notice there is none.
#[test]
fn the_notice_stands_on_a_plate_and_an_empty_one_is_gone() {
    let mut ui = Ui::new();
    let mut s = screen();
    s.notice = "Nobody drew this map".into();
    let root = ui.open("lockpick", s);
    let plate = |ui: &mut Ui| {
        let (node, color) = ui.world_mut().query_filtered::<(&Node, &BackgroundColor), With<Text>>().iter(ui.world()).find(|(_, c)| c.0.alpha() > 0.0).unwrap();
        (node.display, color.0)
    };
    assert_eq!(plate(&mut ui), (Display::Flex, ScreenColors::default().panel));
    change(&mut ui, root, |s| s.notice.clear());
    assert_eq!(plate(&mut ui).0, Display::None);
}

/// What the screen asked for since the last call; the messages are gone after it.
fn asked(ui: &mut Ui) -> Vec<MapIntent> {
    ui.world_mut().resource_mut::<Messages<MapScreenEvent>>().drain().map(|e| e.intent).collect()
}

/// A right press on the map's surface, `at` UI pixels, as the picking backend sends it.
fn right_press(ui: &mut Ui, root: Entity, at: Vec2) {
    let (mut pointer, hit) = pointer_hit(ui);
    pointer.position = at;
    let entity = parts(ui, root).surface;
    ui.world_mut().trigger(PointerPress { entity, pointer, hit, button: PointerButton::Secondary, count: 1 });
}

/// The app's part: what was asked is done.
fn answer(ui: &mut Ui, root: Entity) -> Vec<MapIntent> {
    let asked = asked(ui);
    for intent in &asked {
        change(ui, root, |s| match *intent {
            MapIntent::Pin(at) => s.pins.push((PinId(7), at)),
            MapIntent::Unpin(id) => s.pins.retain(|p| p.0 != id),
        });
    }
    asked
}

/// As [`Ui::tap`], short enough that what was asked can still be read.
fn confirm(ui: &mut Ui) {
    for down in [true, false] {
        ui.set_button(GamepadButton::South, down);
        ui.frames(1);
    }
}

fn on_screen(ui: &Ui, root: Entity, world: Vec2) -> Vec2 {
    let s = ui.world().get::<MapScreen>(root).unwrap();
    s.view().world_to_screen(world, s.viewport())
}

#[test]
fn a_right_press_pins_the_spot_and_again_removes_it() {
    let mut ui = Ui::new();
    let root = ui.open("lockpick", screen());
    let spot = Vec2::new(420.0, -260.0);
    let at = on_screen(&ui, root, spot);
    right_press(&mut ui, root, at);
    let made = answer(&mut ui, root);
    assert!(matches!(made[..], [MapIntent::Pin(p)] if p.distance(spot) < 0.5), "{made:?}");
    let drawn: Vec<_> = parts(&ui, root).pins().collect();
    let &[(id, node)] = &drawn[..] else { panic!("{drawn:?}") };
    assert!(middle(&ui, node).distance(at) < 1.5, "{} at {at}", middle(&ui, node));
    // It stays on its land when the map moves, and is taken away where it is now.
    change(&mut ui, root, |s| s.pan(Vec2::new(-60.0, 30.0)));
    let moved = on_screen(&ui, root, spot);
    assert!(moved.distance(at) > 50.0 && middle(&ui, node).distance(moved) < 1.5);
    right_press(&mut ui, root, moved + Vec2::new(3.0, 0.0));
    assert_eq!(answer(&mut ui, root), [MapIntent::Unpin(id)]);
    assert_eq!(parts(&ui, root).pins().count(), 0);
    assert!(ui.world().get_entity(node).is_err(), "its node is gone");
}

#[test]
fn confirm_pins_the_middle() {
    let mut ui = legend_ui(Device::Gamepad);
    let root = ui.open("lockpick", screen());
    confirm(&mut ui);
    let made = answer(&mut ui, root);
    assert!(matches!(made[..], [MapIntent::Pin(p)] if p.distance(Vec2::new(300.0, -200.0)) < 0.5), "{made:?}");
    ui.frames(1);
    let last = |ui: &mut Ui| line(ui).pop().unwrap();
    assert_eq!(last(&mut ui), "ARemove pin", "what the next press does");
    confirm(&mut ui);
    assert_eq!(answer(&mut ui, root), [MapIntent::Unpin(PinId(7))]);
    ui.frames(1);
    assert_eq!(last(&mut ui), "APin");
}

#[test]
fn a_press_off_the_land_does_nothing() {
    let mut ui = Ui::new();
    // A strip: zoomed out it does not fill the screen, so there is something beside it.
    let mut s = screen();
    s.layer.bounds_m = Rect2::new(Vec2::new(-2048.0, -100.0), Vec2::new(2048.0, 100.0));
    s.here = Some((Vec2::ZERO, 0.0));
    let root = ui.open("lockpick", s);
    change(&mut ui, root, |s| s.zoom(-20.0, None));
    let off = Vec2::new(ui.world().get::<MapScreen>(root).unwrap().viewport().x * 0.5, 2.0);
    let world = { let s = ui.world().get::<MapScreen>(root).unwrap(); s.view().screen_to_world(off, s.viewport()) };
    assert!(world.y.abs() > 100.0, "beside the land: {world}");
    right_press(&mut ui, root, off);
    assert_eq!(asked(&mut ui), []);
    // The left button drags: it pins nothing.
    let (mut pointer, hit) = pointer_hit(&mut ui);
    pointer.position = on_screen(&ui, root, Vec2::ZERO);
    let entity = parts(&ui, root).surface;
    ui.world_mut().trigger(PointerPress { entity, pointer, hit, button: PointerButton::Primary, count: 1 });
    assert_eq!(asked(&mut ui), []);
}

#[test]
fn the_ring_is_there_only_without_a_mouse() {
    let mut ui = legend_ui(Device::Kbm);
    let root = ui.open("lockpick", screen());
    let ring = parts(&ui, root).ring;
    let hint = |ui: &mut Ui| line(ui).pop().unwrap();
    let notch = |ui: &mut Ui| {
        ui.world_mut().write_message(MouseWheel {
            unit: MouseScrollUnit::Line,
            x: 0.0,
            y: 1.0,
            window: Entity::PLACEHOLDER,
            phase: bevy::input::touch::TouchPhase::Moved,
        });
        ui.frames(2);
    };
    let mouse = hint(&mut ui);
    assert!(!shown(&ui, ring) && mouse.contains("Mouse"), "a mouse until told otherwise: {mouse}");
    ui.tap(GamepadButton::DPadRight);
    let pad = hint(&mut ui);
    assert!(shown(&ui, ring) && !pad.is_empty() && pad != mouse, "{pad}");
    let size = ui.world().get::<MapScreen>(root).unwrap().viewport();
    assert!(middle(&ui, ring).distance(size * 0.5) < 1.5, "around the middle");
    notch(&mut ui);
    assert!(!shown(&ui, ring), "the mouse again");
    ui.world_mut().resource_mut::<InputMode>().0 = Device::Kbm;
    assert_eq!(hint(&mut ui), mouse);
    // The keyboard's own directions: the device stays the same, the ring comes.
    ui.world_mut().write_message(UiNavEvent { screen: "lockpick".into(), direction: CompassOctant::East, repeated: false });
    ui.frames(2);
    assert_eq!(ui.world().resource::<InputMode>().0, Device::Kbm);
    assert!(shown(&ui, ring));
    let keys = hint(&mut ui);
    assert!(!keys.is_empty() && keys != mouse && keys != pad, "{keys}");
}

/// Dragged away, one key brings the player back to the middle at the same zoom; it is offered only where they are on the map.
#[test]
fn find_me_goes_back_to_the_player() {
    let mut ui = legend_ui(Device::Gamepad);
    let root = ui.open("lockpick", screen());
    change(&mut ui, root, |s| {
        s.zoom(2.0, None);
        s.pan(Vec2::new(-300.0, 200.0));
    });
    let zoom = map(&ui, root).view().zoom;
    assert!(map(&ui, root).view().centre.distance(Vec2::new(300.0, -200.0)) > 50.0);
    assert!(line(&mut ui).contains(&"XFind me".to_owned()), "{:?}", line(&mut ui));
    ui.tap(GamepadButton::West);
    let view = map(&ui, root).view();
    assert!(view.centre.distance(Vec2::new(300.0, -200.0)) < 0.5 && (view.zoom - zoom).abs() < 1e-6, "{view:?}");
    change(&mut ui, root, |s| s.here = None);
    assert!(line(&mut ui).iter().all(|h| !h.contains("Find me")));
}

/// The land ends where the line of keys begins, so its south edge can be read, and every key of the map stands in that line.
#[test]
fn the_line_of_keys_is_one_and_covers_no_land() {
    let mut ui = legend_ui(Device::Kbm);
    let root = ui.open("lockpick", screen());
    let words = line(&mut ui);
    for word in ["Zoom out", "Zoom in", "Find me", "Back", "Pin"] {
        assert_eq!(words.iter().filter(|h| h.ends_with(word)).count(), 1, "{word}: {words:?}");
    }
    let bar = ui.world_mut().query_filtered::<Entity, With<Legend>>().single(ui.world()).unwrap();
    let top = |ui: &Ui, e: Entity| middle(ui, e).y - ui.world().get::<ComputedNode>(e).unwrap().size().y * 0.5;
    let surface = parts(&ui, root).surface;
    let land = middle(&ui, surface).y + ui.world().get::<ComputedNode>(surface).unwrap().size().y * 0.5;
    assert!(land <= top(&ui, bar) + 0.5, "land to {land}, keys from {}", top(&ui, bar));
}

fn map(ui: &Ui, root: Entity) -> &MapScreen {
    ui.world().get::<MapScreen>(root).unwrap()
}

/// The map on a page in the world: it is as large as the page, and the wheel, a drag and a right press are where the mouse is on
/// the page, whatever the interface size and the page's sharpness.
#[test]
fn on_a_page_it_fills_the_page_and_the_mouse_is_where_it_points() {
    const LOGICAL: Vec2 = Vec2::new(900.0, 600.0);
    for (ui_scale, image_height) in [(1.0, 600), (1.5, 600), (1.5, 1377)] {
        let mut ui = Ui::with(|app| {
            app.add_plugins((WindowPlugin { primary_window: None, ..default() }, CameraProjectionPlugin, PointerInputPlugin))
                .init_asset::<Mesh>()
                .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
                .add_plugins(VisibilityPlugin)
                .init_resource::<ManualTextureViews>()
                .insert_resource(UiScale(ui_scale))
                .add_systems(PostUpdate, camera_system.in_set(CameraUpdateSystems));
        });
        let window = ui.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow)).id();
        let sheet = ui.world_mut().spawn(Transform::default()).id();
        let page = Page { image_height, ..Page::new(Vec2::new(0.6, 0.4), LOGICAL) };
        let surface = ui.world_mut().run_system_once(move |mut pages: Pages| pages.open(sheet, page)).unwrap();
        let root = ui.open("lockpick", (screen(), UiTargetCamera(surface.camera)));
        let on = format!("interface {ui_scale}, {image_height} rows");
        let size = map(&ui, root).viewport();
        assert!(size.distance(LOGICAL) < 1.5, "{on}: the page, not the window: {size}");
        let land = |ui: &Ui, at: Vec2| map(ui, root).view().screen_to_world(at, map(ui, root).viewport());
        let aim = |ui: &mut Ui, at: Vec2| {
            let to = page.point(at / LOGICAL);
            ui.world_mut().resource_mut::<PagePointer>().aim = PageAim::Ray(Ray3d::new(to + Vec3::Z, Dir3::NEG_Z));
            ui.frames(2);
        };
        let wheel = |ui: &mut Ui| {
            ui.world_mut().write_message(MouseWheel { unit: MouseScrollUnit::Line, x: 0.0, y: 1.0, window, phase: bevy::input::touch::TouchPhase::Moved });
            ui.frames(2);
        };
        let button = |ui: &mut Ui, button, state| {
            ui.world_mut().write_message(WindowEvent::MouseButtonInput(MouseButtonInput { button, state, window }));
            ui.frames(1);
        };

        let at = Vec2::new(200.0, 450.0);
        aim(&mut ui, at);
        let (spot, zoom) = (land(&ui, at), map(&ui, root).view().zoom);
        wheel(&mut ui);
        assert!(map(&ui, root).view().zoom > zoom);
        assert!(land(&ui, at).distance(spot) < 2.0, "{on}: the land under the mouse stays: {spot} is now {}", land(&ui, at));

        button(&mut ui, MouseButton::Right, ButtonState::Pressed);
        let pinned = asked(&mut ui);
        assert!(matches!(pinned[..], [MapIntent::Pin(p)] if p.distance(spot) < 2.0), "{on}: {pinned:?} for {spot}");
        button(&mut ui, MouseButton::Right, ButtonState::Released);

        button(&mut ui, MouseButton::Left, ButtonState::Pressed);
        let to = Vec2::new(330.0, 380.0);
        aim(&mut ui, to);
        button(&mut ui, MouseButton::Left, ButtonState::Released);
        assert!(land(&ui, to).distance(spot) < 2.0, "{on}: the land comes with the mouse: {spot} is at {}", on_screen(&ui, root, spot));

        // Off the page the mouse is the window's, and the wheel zooms at the middle.
        let window_mouse = Vec2::new(1500.0, 100.0);
        ui.world_mut().get_mut::<Window>(window).unwrap().set_cursor_position(Some(window_mouse));
        ui.world_mut().resource_mut::<PagePointer>().aim = PageAim::Off;
        ui.frames(3);
        let middle = land(&ui, size * 0.5);
        wheel(&mut ui);
        assert!(land(&ui, size * 0.5).distance(middle) < 2.0, "{on}: {middle} is now {}", land(&ui, size * 0.5));
    }
}
