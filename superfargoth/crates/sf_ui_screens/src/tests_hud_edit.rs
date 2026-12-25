//! The HUD's edit mode (`hud_edit.rs`) by keys, by pad and by mouse, over the nodes the screens really spawn.
#![allow(clippy::cast_precision_loss)] // screen sizes

use bevy::camera::RenderTarget;
use bevy::input::mouse::MouseScrollUnit;
use bevy::input::touch::TouchPhase;
use bevy::picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{PrimaryWindow, WindowRef};
use sf_mods::Profile;
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_ui::hud_layout::{Anchor9, HudShown};
use sf_ui::{HudLayoutDef, UiRegistry};
use sf_tunables_bevy::{SetBy, Tunables, Value};
use sf_ui_bevy::{HudLayout, ScreenStackRes, UiPart, UiProfile, UiRegistryRes, UiScreenRoot};
use sf_ui_css::UiClass;

use crate::tests_hud_layout::{PARTS, SCREENS, app as hud_app, drawn, frames, set_records};
use crate::*;

const EDIT: &str = "hud_edit";
const FIXED: &str = r#"define(kind: "ui.hud_part", id: "hud.lantern", value: (shows: Text("Lantern"), move: false, resize: false)),"#;

fn open(app: &mut App) {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let row = r#"[define(kind: "ui.screen", id: "hud_edit", value: (layer: Menu, pause: WhileOpen, implementation: Template("hud_edit")))]"#;
    assert!(apply_record_file(&mut db, source, row, RecordFormat::Ron).unwrap().errors.is_empty());
    let registry = UiRegistry::build(&db).0;
    app.world_mut().spawn((UiScreenRoot(EDIT.into()), HudEditScreen::default()));
    app.world_mut().resource_mut::<ScreenStackRes>().0.push(&registry, EDIT).unwrap();
    app.insert_resource(UiRegistryRes(registry));
    frames(app, 3);
}

fn editing(size: UVec2) -> App {
    let mut app = hud_app(size, 1.0, &PARTS);
    open(&mut app);
    app
}

fn tap(app: &mut App, key: KeyCode) {
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(key);
    app.update();
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(key);
    frames(app, 3);
}

fn press(app: &mut App, pad: Entity, button: GamepadButton) {
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().press(button);
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().analog_mut().set(button, 1.0);
    app.update();
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().digital_mut().release(button);
    app.world_mut().get_mut::<Gamepad>(pad).unwrap().analog_mut().set(button, 0.0);
    frames(app, 3);
}

fn screen(app: &mut App) -> &HudEditScreen {
    app.world_mut().query::<&HudEditScreen>().single(app.world()).unwrap()
}

fn pick(app: &mut App, id: &str) {
    for _ in 0..20 {
        if screen(app).picked() == id {
            return;
        }
        tap(app, KeyCode::KeyE);
    }
    panic!("no {id} to pick");
}

/// Down or up to `stop`.
fn walk(app: &mut App, stop: HudEditStop) {
    for _ in 0..12 {
        tap(app, KeyCode::ArrowUp);
    }
    for _ in 0..12 {
        if screen(app).focus() == stop {
            return;
        }
        tap(app, KeyCode::ArrowDown);
    }
    panic!("no way to {stop:?}");
}

fn player(app: &App) -> HudLayoutDef {
    app.world().resource::<HudLayout>().player().clone()
}

fn is_open(app: &App) -> bool {
    app.world().resource::<ScreenStackRes>().0.is_open(EDIT)
}

#[test]
fn a_part_is_moved_by_keys_kept_and_read_by_a_new_app() {
    let dir = tempfile::tempdir().unwrap();
    let profile = || UiProfile { profile: Profile::new("anna", []), dir: Some(dir.path().to_owned()), dirty: false, last_error: None };
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    app.insert_resource(profile());
    open(&mut app);
    pick(&mut app, "hud.compass");
    let before = drawn(&mut app, "hud.compass");
    tap(&mut app, KeyCode::Enter);
    assert!(screen(&mut app).holds());
    for _ in 0..5 {
        tap(&mut app, KeyCode::ArrowUp);
    }
    tap(&mut app, KeyCode::ArrowLeft);
    let moved = drawn(&mut app, "hud.compass").min - before.min;
    assert!((moved - Vec2::new(-1.0, -5.0)).abs().max_element() <= 1.0, "{moved}");
    tap(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).holds());
    walk(&mut app, HudEditStop::Keep);
    tap(&mut app, KeyCode::Enter);
    assert!(!is_open(&app));
    let kept = player(&app);
    assert_eq!(kept.parts["hud.compass"].anchor, Some(Anchor9::BottomRight));

    let mut again = hud_app(SCREENS[1], 1.0, &PARTS);
    again.insert_resource(profile());
    frames(&mut again, 4);
    assert_eq!(player(&again), kept);
    let there = drawn(&mut again, "hud.compass").min - before.min;
    assert!((there - moved).abs().max_element() <= 1.0, "{there} {moved}");
}

#[test]
fn a_pad_moves_scales_fades_and_hides_and_back_restores_all() {
    let mut app = editing(SCREENS[1]);
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    let start = player(&app);
    let compass = drawn(&mut app, "hud.compass");
    while screen(&mut app).picked() != "hud.compass" {
        press(&mut app, pad, GamepadButton::RightTrigger);
    }
    press(&mut app, pad, GamepadButton::South);
    press(&mut app, pad, GamepadButton::DPadUp);
    // Back puts a held part back, and stays.
    press(&mut app, pad, GamepadButton::East);
    assert!(is_open(&app) && player(&app) == start);
    press(&mut app, pad, GamepadButton::South);
    press(&mut app, pad, GamepadButton::DPadUp);
    press(&mut app, pad, GamepadButton::South);
    for _ in 0..3 {
        press(&mut app, pad, GamepadButton::DPadDown);
        press(&mut app, pad, GamepadButton::DPadRight);
        press(&mut app, pad, GamepadButton::DPadLeft);
        press(&mut app, pad, GamepadButton::DPadLeft);
    }
    let place = player(&app).parts["hud.compass"];
    assert_eq!((place.scale, place.opacity), (Some(0.9), Some(0.9)), "from 100 a step down, from the top two");
    assert_eq!(place.shown, Some(HudShown::Never));
    press(&mut app, pad, GamepadButton::East);
    assert!(is_open(&app) && screen(&mut app).asks(), "it asks first");
    press(&mut app, pad, GamepadButton::DPadUp);
    press(&mut app, pad, GamepadButton::South);
    frames(&mut app, 2);
    assert!(!is_open(&app));
    assert_eq!(player(&app), start);
    assert_eq!(drawn(&mut app, "hud.compass"), compass);
}

/// The screen says its buttons in its own line, the pad's as well: the legend adds no second one.
#[test]
fn its_own_line_names_the_pads_buttons_and_the_legend_none() {
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    app.insert_resource(LegendShown(true));
    open(&mut app);
    let hint = |app: &mut App| {
        let mut lines = app.world_mut().query::<(&UiClass, &Text)>();
        lines.iter(app.world()).find(|(c, _)| c.0.split_whitespace().any(|c| c == "sf-hud-edit-hint")).expect("the line").1.0.clone()
    };
    let keys = hint(&mut app);
    let pad = app.world_mut().spawn(Gamepad::default()).id();
    press(&mut app, pad, GamepadButton::RightTrigger);
    assert_eq!(app.world().resource::<InputMode>().0, sf_ui::Device::Gamepad);
    let on_pad = hint(&mut app);
    assert!(!on_pad.is_empty() && on_pad != keys, "{keys:?} {on_pad:?}");
    let bars = app.world_mut().query_filtered::<&Node, With<Legend>>().iter(app.world()).map(|n| n.display).collect::<Vec<_>>();
    assert!(!bars.is_empty() && bars.iter().all(|d| *d == Display::None), "{bars:?}");
}

#[test]
fn resets_and_undo_and_a_hidden_part_found_again() {
    let mut app = editing(SCREENS[1]);
    for id in ["hud.compass", "hud.marks"] {
        pick(&mut app, id);
        walk(&mut app, HudEditStop::Shown);
        tap(&mut app, KeyCode::Enter);
    }
    assert_eq!(player(&app).parts.len(), 2);
    // Its box is still there; the same row shows it again.
    assert!(screen(&mut app).box_of("hud.marks").unwrap().size().min_element() > 0.0);
    tap(&mut app, KeyCode::Enter);
    assert!(!player(&app).parts.contains_key("hud.marks"), "as without the player: nothing to keep");
    walk(&mut app, HudEditStop::Undo);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(player(&app).parts.len(), 2);
    tap(&mut app, KeyCode::KeyR);
    assert_eq!(player(&app).parts.keys().collect::<Vec<_>>(), ["hud.compass"], "the part reset");
    walk(&mut app, HudEditStop::ResetAll);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Enter);
    assert_eq!(player(&app).parts.len(), 1, "No is what the question starts on");
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowUp);
    tap(&mut app, KeyCode::Enter);
    assert!(player(&app).parts.is_empty());
}

#[test]
fn a_fixed_part_offers_only_what_it_allows() {
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    set_records(&mut app, &PARTS, FIXED);
    open(&mut app);
    pick(&mut app, "hud.lantern");
    tap(&mut app, KeyCode::Enter);
    assert!(!screen(&mut app).holds());
    tap(&mut app, KeyCode::ArrowDown);
    assert_eq!(screen(&mut app).focus(), HudEditStop::Opacity);
}

#[test]
fn only_a_box_with_nothing_to_see_carries_its_name() {
    let mut app = editing(UVec2::new(1920, 1080));
    let mut boxes = app.world_mut().query::<(&HudEditBox, &UiClass, &Children)>();
    let world = app.world();
    let (mut bare, mut named) = (0, 0);
    for (part, class, children) in boxes.iter(world) {
        let text = children.iter().find_map(|child| world.get::<Text>(child)).expect("a name's node");
        let unseen = class.0.split(' ').any(|c| c == "empty" || c == "hidden");
        assert_eq!(!text.0.is_empty(), unseen, "{}: {:?}, {}", part.0, text.0, class.0);
        *(if unseen { &mut named } else { &mut bare }) += 1;
    }
    assert!(bare > 0 && named > 0, "both kinds: {bare} shown, {named} empty");
}

#[test]
fn every_box_is_on_the_screen_at_every_size() {
    for size in SCREENS {
        let mut app = editing(size);
        for id in PARTS {
            let rect = screen(&mut app).box_of(id).unwrap();
            assert!(rect.min.min_element() >= -1.0 && rect.max.x <= size.x as f32 + 1.0 && rect.max.y <= size.y as f32 + 1.0, "{id} {size}: {rect:?}");
            assert!(rect.size().min_element() > 0.0, "{id}");
        }
        // Pushed far beyond the edge it stops there.
        pick(&mut app, "hud.compass");
        tap(&mut app, KeyCode::Enter);
        for _ in 0..100 {
            tap(&mut app, KeyCode::ArrowDown);
        }
        let rect = drawn(&mut app, "hud.compass");
        assert!((rect.max.y - size.y as f32).abs() <= 1.5, "{size}: {rect:?}");
    }
}

/// An override as a base mod or the console sets one.
fn tune(app: &mut App, name: &str, value: f64) {
    let mut tunables = app.world_mut().resource_mut::<Tunables>();
    let id = tunables.id(name).unwrap_or_else(|| panic!("{name} is not declared"));
    tunables.set_noted(id, Value::Float(value), SetBy::Mod, None).unwrap();
    frames(app, 2);
}

/// The middle of the box of `id`, in window pixels.
fn middle(app: &mut App, id: &str) -> Vec2 {
    let scale = app.world().resource::<UiScale>().0;
    screen(app).box_of(id).unwrap().center() * scale
}

/// A mouse over the real picking: a window, so the camera has a target the pointer can be on.
pub(crate) struct Mouse {
    at: Location,
    /// Physical pixels to one of the window's.
    dpi: f32,
}

impl Mouse {
    /// `app` with a mouse, on a screen of `dpi` physical pixels to one of the window's.
    pub(crate) fn new(app: &mut App, dpi: f32) -> Self {
        let window = app.world_mut().spawn((Window { resolution: SCREENS[1].into(), ..default() }, PrimaryWindow)).id();
        app.world_mut().spawn(PointerId::Mouse);
        // Nothing here passes a node's visibility down, and the picking skips what nobody can see.
        app.add_systems(PostUpdate, |mut nodes: Query<&mut InheritedVisibility>| nodes.iter_mut().for_each(|mut n| *n = InheritedVisibility::VISIBLE));
        let mut cameras = app.world_mut().query::<&mut Camera>();
        for mut camera in cameras.iter_mut(app.world_mut()) {
            camera.computed.target_info.as_mut().unwrap().scale_factor = dpi;
        }
        frames(app, 3);
        let target = RenderTarget::Window(WindowRef::Primary).normalize(Some(window)).unwrap();
        Self { at: Location { target, position: Vec2::ZERO }, dpi }
    }

    fn does(&self, app: &mut App, action: PointerAction) {
        app.world_mut().write_message(PointerInput::new(PointerId::Mouse, self.at.clone(), action));
        app.update();
    }

    /// To `at`, in window pixels.
    pub(crate) fn go(&mut self, app: &mut App, at: Vec2) {
        let delta = at - self.at.position;
        self.at.position = at;
        self.does(app, PointerAction::Move { delta });
    }

    pub(crate) fn press(&self, app: &mut App) {
        self.does(app, PointerAction::Press(PointerButton::Primary));
    }

    pub(crate) fn release(&self, app: &mut App) {
        self.does(app, PointerAction::Release(PointerButton::Primary));
        frames(app, 2);
    }

    pub(crate) fn turn(&self, app: &mut App, y: f32) {
        self.does(app, PointerAction::Scroll { unit: MouseScrollUnit::Line, x: 0.0, y, phase: TouchPhase::Moved });
        frames(app, 2);
    }

    /// Picks `id` up and moves it by `by` window pixels, in three steps; the button is still down.
    fn drag(&mut self, app: &mut App, id: &str, by: Vec2) {
        let from = middle(app, id);
        self.go(app, from);
        self.press(app);
        for share in [0.3, 0.7, 1.0] {
            self.go(app, from + by * share);
        }
        frames(app, 2);
    }
}

fn with_mouse(dpi: f32, ui_scale: f32) -> (App, Mouse) {
    let mut app = hud_app(SCREENS[1], ui_scale, &PARTS);
    let mouse = Mouse::new(&mut app, dpi);
    open(&mut app);
    (app, mouse)
}

#[test]
fn a_drag_follows_the_pointer_at_every_scale() {
    for (dpi, ui_scale) in [(1.0, 1.0), (1.0, 1.5), (2.0, 1.5)] {
        let (mut app, mut mouse) = with_mouse(dpi, ui_scale);
        tune(&mut app, "ui.hud.snap_px", 0.0);
        let before = drawn(&mut app, "hud.compass");
        let by = Vec2::new(-150.0, -90.0);
        mouse.drag(&mut app, "hud.compass", by);
        assert_eq!(screen(&mut app).picked(), "hud.compass", "{dpi} {ui_scale}");
        assert!(screen(&mut app).holds(), "the panel makes room");
        let moved = drawn(&mut app, "hud.compass").min - before.min;
        assert!((moved - by * mouse.dpi).abs().max_element() <= 1.5, "{dpi} {ui_scale}: {moved}");
        mouse.release(&mut app);
        assert!(!screen(&mut app).holds());
        // Let go it stays, and one undo takes the whole drag back.
        mouse.go(&mut app, Vec2::new(700.0, 300.0));
        assert_eq!(drawn(&mut app, "hud.compass").min - before.min, moved);
        walk(&mut app, HudEditStop::Undo);
        tap(&mut app, KeyCode::Enter);
        assert!(player(&app).parts.is_empty());
    }
}

#[test]
fn a_press_picks_and_a_shaking_hand_moves_nothing() {
    let (mut app, mut mouse) = with_mouse(1.0, 1.5);
    for id in ["hud.compass", "hud.bars", "hud.subtitles"] {
        mouse.drag(&mut app, id, Vec2::new(1.0, 1.0));
        mouse.release(&mut app);
        assert_eq!(screen(&mut app).picked(), id);
        assert_eq!(screen(&mut app).focus(), HudEditStop::Part);
    }
    assert!(player(&app).parts.is_empty());
    // Held by keys, then a press beside every box: let go.
    tap(&mut app, KeyCode::Enter);
    assert!(screen(&mut app).holds());
    let at = (1..60).map(|i| Vec2::splat(12.0 * i as f32)).find(|at| {
        let scale = 1.5;
        PARTS.iter().all(|id| !screen(&mut app).box_of(id).unwrap().inflate(4.0).contains(*at / scale))
    });
    mouse.go(&mut app, at.unwrap());
    mouse.press(&mut app);
    mouse.release(&mut app);
    assert!(!screen(&mut app).holds());
}

/// Back while the button is down puts the part back, and the rest of the movement does nothing.
#[test]
fn back_in_the_middle_of_a_drag_puts_the_part_back() {
    let (mut app, mut mouse) = with_mouse(1.0, 1.0);
    mouse.drag(&mut app, "hud.compass", Vec2::new(-200.0, -200.0));
    assert!(!player(&app).parts.is_empty());
    tap(&mut app, KeyCode::Escape);
    assert!(is_open(&app) && player(&app).parts.is_empty());
    mouse.go(&mut app, Vec2::new(300.0, 300.0));
    mouse.release(&mut app);
    assert!(player(&app).parts.is_empty() && !screen(&mut app).holds());
}

/// Moved, then made larger with the wheel, still held: Back takes back both.
#[test]
fn back_after_the_wheel_puts_the_held_part_back_too() {
    let (mut app, mut mouse) = with_mouse(1.0, 1.0);
    mouse.drag(&mut app, "hud.compass", Vec2::new(-200.0, -200.0));
    mouse.release(&mut app);
    let kept = player(&app).clone();
    tap(&mut app, KeyCode::Enter);
    assert!(screen(&mut app).holds());
    tap(&mut app, KeyCode::ArrowLeft);
    let at = middle(&mut app, "hud.compass");
    mouse.go(&mut app, at);
    mouse.turn(&mut app, 1.0);
    mouse.turn(&mut app, 1.0);
    assert!(screen(&mut app).holds() && player(&app).parts["hud.compass"].scale.is_some());
    tap(&mut app, KeyCode::Escape);
    assert!(is_open(&app) && !screen(&mut app).holds());
    assert_eq!(player(&app), kept);
}

#[test]
fn the_wheel_scales_the_part_under_the_pointer() {
    let (mut app, mut mouse) = with_mouse(1.0, 1.5);
    let at = middle(&mut app, "hud.bars");
    mouse.go(&mut app, at);
    mouse.turn(&mut app, 1.0);
    mouse.turn(&mut app, 1.0);
    assert_eq!(screen(&mut app).picked(), "hud.bars");
    assert_eq!(player(&app).parts["hud.bars"].scale, Some(1.2));
    mouse.turn(&mut app, -1.0);
    assert_eq!(player(&app).parts["hud.bars"].scale, Some(1.1));
    // A fine wheel adds up to a step.
    mouse.turn(&mut app, 0.5);
    assert_eq!(player(&app).parts["hud.bars"].scale, Some(1.1));
    mouse.turn(&mut app, 0.5);
    assert_eq!(player(&app).parts["hud.bars"].scale, Some(1.2));
}

#[test]
fn a_drag_near_the_middle_the_edge_or_the_grid_lines_up() {
    for ui_scale in [1.0, 1.5] {
        let (mut app, mut mouse) = with_mouse(1.0, ui_scale);
        let compass = drawn(&mut app, "hud.compass");
        // 3 px beside the middle, at a height where nothing else is near: nearer to it than its edge is to the crosshair's.
        let to = Vec2::new(960.0 + 3.0 - compass.center().x, 0.0);
        mouse.drag(&mut app, "hud.compass", to);
        let now = drawn(&mut app, "hud.compass");
        assert!((now.center().x - 960.0).abs() <= 1.0, "{ui_scale}: the middle, {now:?} from {compass:?}");
        mouse.release(&mut app);
        let safe = 1080.0 * sf_ui::hud_layout::HUD_SAFE_PCT.default_value() / 100.0;
        let now = drawn(&mut app, "hud.compass");
        mouse.drag(&mut app, "hud.compass", Vec2::new(safe + 6.0 - now.min.x, 0.0));
        let at = drawn(&mut app, "hud.compass");
        assert!((at.min.x - safe).abs() <= 1.0, "{ui_scale}: the safe edge, {at:?}");
        mouse.release(&mut app);

        // Only the grid's lines are near: without it the part stays where it is let go.
        let spacing = 200.0_f32;
        tune(&mut app, "ui.hud.grid_px", f64::from(spacing));
        let now = drawn(&mut app, "hud.compass");
        let to = 960.0 - spacing * 2.0 + 6.0 - now.min.x;
        mouse.drag(&mut app, "hud.compass", Vec2::new(to, 0.0));
        let free = drawn(&mut app, "hud.compass").min.x;
        assert!((free - (now.min.x + to)).abs() <= 1.0, "{ui_scale}: {free}");
        mouse.release(&mut app);
        tap(&mut app, KeyCode::KeyT);
        mouse.drag(&mut app, "hud.compass", Vec2::new(0.0, 60.0));
        let lined = drawn(&mut app, "hud.compass").min.x;
        assert!((lined - (960.0 - spacing * 2.0)).abs() <= 1.0, "{ui_scale}: {lined}, a line");
        mouse.release(&mut app);
    }
}

/// Keep on a folder that is a file: the screen stays, says so, and leaves the arrangement to the player; with the folder there
/// the same Keep works.
#[test]
fn a_failed_write_keeps_the_screen_open_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("profiles");
    std::fs::write(&folder, "in the way").unwrap();
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    app.insert_resource(UiProfile { profile: Profile::new("anna", []), dir: Some(folder.clone()), dirty: false, last_error: None });
    open(&mut app);
    let start = player(&app);
    let says = |app: &mut App, what: &str| app.world_mut().query::<&Text>().iter(app.world()).any(|t| t.0.contains(what));
    pick(&mut app, "hud.compass");
    walk(&mut app, HudEditStop::Shown);
    tap(&mut app, KeyCode::Enter);
    let hidden = player(&app);
    walk(&mut app, HudEditStop::Keep);
    tap(&mut app, KeyCode::Enter);
    assert!(is_open(&app) && says(&mut app, "not written"));
    assert_eq!((screen(&mut app).focus(), player(&app)), (HudEditStop::Keep, hidden.clone()));
    // The keys' line is back with the next key.
    tap(&mut app, KeyCode::ArrowRight);
    assert!(!says(&mut app, "not written"));
    // Left now, all is as it was.
    tap(&mut app, KeyCode::Escape);
    assert!(screen(&mut app).asks(), "nothing was kept, so it asks");
    tap(&mut app, KeyCode::Escape);

    std::fs::remove_file(&folder).unwrap();
    walk(&mut app, HudEditStop::Keep);
    tap(&mut app, KeyCode::Enter);
    assert!(!is_open(&app));
    assert_eq!(player(&app), hidden);
    assert_ne!(player(&app), start);
    assert!(sf_ui::hud_layout_path(&folder, "anna").is_file());
}

/// Leaving after a failed Keep does not leave the arrangement that was not written.
#[test]
fn back_after_a_failed_write_restores_the_arrangement() {
    let dir = tempfile::tempdir().unwrap();
    let folder = dir.path().join("profiles");
    std::fs::write(&folder, "in the way").unwrap();
    let mut app = hud_app(SCREENS[1], 1.0, &PARTS);
    app.insert_resource(UiProfile { profile: Profile::new("anna", []), dir: Some(folder), dirty: false, last_error: None });
    open(&mut app);
    let start = player(&app);
    walk(&mut app, HudEditStop::Shown);
    tap(&mut app, KeyCode::Enter);
    walk(&mut app, HudEditStop::Keep);
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::Escape);
    tap(&mut app, KeyCode::ArrowUp);
    tap(&mut app, KeyCode::Enter);
    assert!(!is_open(&app));
    assert_eq!(player(&app), start);
}

/// The first step of a held direction is a small one, each repeat a large one.
#[test]
fn a_held_direction_goes_faster() {
    let mut app = editing(SCREENS[1]);
    tune(&mut app, "ui.hud.step_fast", 25.0);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(std::time::Duration::from_millis(100)));
    pick(&mut app, "hud.compass");
    tap(&mut app, KeyCode::Enter);
    let at = |app: &mut App| drawn(app, "hud.compass").min.y;
    let before = at(&mut app);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::ArrowUp);
    frames(&mut app, 3);
    assert!((before - at(&mut app) - 1.0).abs() <= 0.6, "one step so far: {}", before - at(&mut app));
    frames(&mut app, 10);
    app.world_mut().resource_mut::<ButtonInput<KeyCode>>().release(KeyCode::ArrowUp);
    frames(&mut app, 3);
    let moved = before - at(&mut app);
    assert!(moved >= 50.0, "{moved}");
    let steps = (moved - 1.0) / 25.0;
    assert!((steps - steps.round()).abs() <= 0.1, "whole fast steps after the first: {moved}");
    // One hold is one change to undo.
    tap(&mut app, KeyCode::Escape);
    assert!(player(&app).parts.is_empty());
}

/// Each of the screen's tunables, overridden while it is open, changes what it does.
#[test]
fn an_override_of_an_edit_tunable_changes_the_behaviour() {
    let mut app = editing(SCREENS[1]);
    for (name, value) in [
        ("ui.hud.step", 7.0),
        ("ui.hud.scale_step", 25.0),
        ("ui.hud.scale_min", 75.0),
        ("ui.hud.scale_max", 125.0),
        ("ui.hud.opacity_step", 30.0),
        ("ui.hud.opacity_min", 40.0),
        ("ui.hud.grid_px", 200.0),
    ] {
        tune(&mut app, name, value);
    }
    pick(&mut app, "hud.compass");
    let before = drawn(&mut app, "hud.compass").min.y;
    tap(&mut app, KeyCode::Enter);
    tap(&mut app, KeyCode::ArrowUp);
    tap(&mut app, KeyCode::Enter);
    assert!((before - drawn(&mut app, "hud.compass").min.y - 7.0).abs() <= 1.0);
    walk(&mut app, HudEditStop::Size);
    let scale = |app: &App| player(app).parts["hud.compass"].scale;
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(scale(&app), Some(1.25));
    tap(&mut app, KeyCode::ArrowRight);
    assert_eq!(scale(&app), Some(1.25), "the largest");
    (0..4).for_each(|_| tap(&mut app, KeyCode::ArrowLeft));
    assert_eq!(scale(&app), Some(0.75), "the smallest");
    walk(&mut app, HudEditStop::Opacity);
    let opacity = |app: &App| player(app).parts["hud.compass"].opacity;
    tap(&mut app, KeyCode::ArrowLeft);
    assert_eq!(opacity(&app), Some(0.9));
    (0..4).for_each(|_| tap(&mut app, KeyCode::ArrowLeft));
    assert_eq!(opacity(&app), Some(0.4), "the faintest");
    tap(&mut app, KeyCode::KeyT);
    let lines = |app: &mut App| app.world_mut().query::<&UiPart>().iter(app.world()).filter(|p| p.0 == "sf-hud-edit-grid-line").count();
    // The middle and every 200 on both sides of it: 4 across each half of 960, 2 down each half of 540.
    assert_eq!(lines(&mut app), 9 + 5);
}
