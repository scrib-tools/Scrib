//! Pages in the world, headless: Bevy's own camera, layout, picking and button systems, without a GPU or a window.

use std::time::Duration;

use bevy::camera::visibility::VisibilityPlugin;
use bevy::camera::{CameraProjectionPlugin, CameraUpdateSystems, ImageRenderTarget, NormalizedRenderTarget, RenderTarget};
use bevy::input::mouse::MouseButtonInput;
use bevy::input::{ButtonState, InputPlugin};
use bevy::picking::hover::Hovered;
use bevy::picking::input::{PointerInputPlugin, PointerInputSettings};
use bevy::picking::pointer::{PointerId, PointerLocation, PointerPressState};
use bevy::picking::{InteractionPlugin, PickingPlugin};
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::render::camera::camera_system;
use bevy::render::texture::ManualTextureViews;
use bevy::text::TextPlugin;
use bevy::time::TimeUpdateStrategy;
use bevy::ui::{UiPlugin, UiScale};
use bevy::window::{PrimaryWindow, WindowEvent, WindowPlugin};
use bevy_ui_widgets::{Activate, Button, ButtonPlugin};
use bevy_enhanced_input::prelude::ActionValue;
use bevy_picking::pointer::PointerButton;
use bevy_shape::Ray3d;

use crate::*;

/// The page: 0.6 m by 0.4 m, 900 by 600 UI pixels.
const SIZE: Vec2 = Vec2::new(0.6, 0.4);
const LOGICAL: Vec2 = Vec2::new(900.0, 600.0);

#[derive(Resource, Default)]
struct Pressed(Vec<Entity>);

struct Desk {
    app: App,
    sheet: Entity,
    surface: PageSurface,
    root: Entity,
    button: Entity,
    text: Entity,
}

fn world(ui_scale: f32) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TransformPlugin, AssetPlugin::default(), ImagePlugin::default(), bevy::image::TextureAtlasPlugin))
        .add_plugins((WindowPlugin { primary_window: None, ..default() }, CameraProjectionPlugin, TextPlugin, UiPlugin, InputPlugin))
        .add_plugins((PickingPlugin, PointerInputPlugin, InteractionPlugin, ButtonPlugin, UiPagePlugin))
        .init_resource::<ManualTextureViews>()
        .init_resource::<Pressed>()
        .insert_resource(UiScale(ui_scale))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(20)))
        .init_asset::<Mesh>()
        .init_asset::<bevy::mesh::skinning::SkinnedMeshInverseBindposes>()
        .add_plugins(VisibilityPlugin)
        .add_systems(PostUpdate, camera_system.in_set(CameraUpdateSystems))
        .add_observer(|on: On<Activate>, mut pressed: ResMut<Pressed>| pressed.0.push(on.entity));
    app.world_mut().spawn((Window { resolution: (1600, 900).into(), ..default() }, PrimaryWindow));
    app.finish();
    app.update();
    app
}

/// A sheet that lies flat, turned and away from the origin, with a button at (600, 150) to (800, 250) and a text.
fn desk(ui_scale: f32, image_height: u32) -> Desk {
    let mut app = world(ui_scale);
    let at = Transform::from_xyz(3.0, 1.0, -2.0).with_rotation(Quat::from_rotation_y(0.7) * Quat::from_rotation_x(0.4));
    let sheet = app.world_mut().spawn(at).id();
    let page = Page { image_height, ..Page::flat(SIZE, LOGICAL) };
    let surface = app.world_mut().run_system_once(move |mut pages: Pages| pages.open(sheet, page)).unwrap();
    let whole = Node { width: percent(100), height: percent(100), ..default() };
    let root = app.world_mut().spawn((whole, UiTargetCamera(surface.camera))).id();
    let node = Node { position_type: PositionType::Absolute, left: px(600), top: px(150), width: px(200), height: px(100), ..default() };
    let button = app.world_mut().spawn((node, Button, Hovered::default(), BackgroundColor(Color::WHITE), ChildOf(root))).id();
    let text = app.world_mut().spawn((Text::new("one"), ChildOf(root))).id();
    app.update();
    app.update();
    Desk { app, sheet, surface, root, button, text }
}

impl Desk {
    /// The player's eye looks at `uv` of the page (off it for a value outside 0 to 1).
    fn look(&mut self, uv: Vec2) {
        let page = *self.app.world().get::<Page>(self.sheet).unwrap();
        let sheet = *self.app.world().get::<GlobalTransform>(self.sheet).unwrap();
        let to = sheet.transform_point(page.point(uv));
        let from = to + page.in_world(&sheet).rotation * Vec3::new(0.3, -0.2, 1.0);
        self.app.world_mut().resource_mut::<PagePointer>().aim = PageAim::Ray(Ray3d::new(from, Dir3::new(to - from).unwrap()));
    }

    fn mouse(&mut self, state: ButtonState) {
        let window = self.app.world_mut().query_filtered::<Entity, With<PrimaryWindow>>().single(self.app.world()).unwrap();
        self.app.world_mut().write_message(WindowEvent::MouseButtonInput(MouseButtonInput { button: MouseButton::Left, state, window }));
        self.app.update();
    }

    fn click(&mut self) {
        self.mouse(ButtonState::Pressed);
        self.mouse(ButtonState::Released);
        self.app.update();
    }

    fn pressed(&self) -> usize {
        self.app.world().resource::<Pressed>().0.iter().filter(|e| **e == self.button).count()
    }

    fn active(&self) -> bool {
        self.app.world().get::<Camera>(self.surface.camera).unwrap().is_active
    }

    /// Runs `frames` and counts those the page was drawn in.
    fn drawn(&mut self, frames: usize) -> usize {
        (0..frames).filter(|_| {
            self.app.update();
            self.active()
        }).count()
    }

    fn mouse_state(&mut self) -> (Option<NormalizedRenderTarget>, bool) {
        let mut all = self.app.world_mut().query::<(&PointerId, &PointerLocation, &PointerPressState)>();
        let (_, at, pressed) = all.iter(self.app.world()).find(|(id, ..)| id.is_mouse()).unwrap();
        (at.location().map(|l| l.target.clone()), pressed.is_any_pressed())
    }

    fn bevy_has_the_mouse(&self) -> bool {
        self.app.world().resource::<PointerInputSettings>().is_mouse_enabled
    }
}

const ON_BUTTON: Vec2 = Vec2::new(790.0 / 900.0, 160.0 / 600.0);
const BESIDE: Vec2 = Vec2::new(810.0 / 900.0, 160.0 / 600.0);

#[test]
fn a_ray_and_a_place_on_the_page_agree() {
    let page = Page::flat(SIZE, LOGICAL);
    // Flat on the ground: the top edge away from the reader, seen from above only.
    assert!((page.point(Vec2::ZERO) - Vec3::new(-0.3, 0.0, -0.2)).length() < 1e-6);
    let down = |x: f32, z: f32| Ray3d::new(Vec3::new(x, 1.0, z), Dir3::NEG_Y);
    assert!((page.uv(down(0.15, 0.1)).unwrap() - Vec2::new(0.75, 0.75)).length() < 1e-5);
    assert_eq!(page.uv(down(0.31, 0.0)), None);
    assert_eq!(page.uv(Ray3d::new(Vec3::NEG_Y, Dir3::Y)), None, "from behind");
    assert_eq!(page.uv(Ray3d::new(Vec3::Y, Dir3::Y)), None, "behind the eye");
    assert_eq!(Page::flat(Vec2::ZERO, LOGICAL).uv(down(0.0, 0.0)), None, "a page without a size");
}

#[test]
fn a_click_presses_what_is_drawn_there_at_any_scale() {
    for (ui_scale, image_height) in [(1.0, 600), (1.0, 1700), (1.5, 600), (1.5, 1700)] {
        let mut desk = desk(ui_scale, image_height);
        let node = desk.app.world().get::<ComputedNode>(desk.root).unwrap();
        // In UI pixels, `UiScale` included, the page has its own size.
        assert!((node.size() * node.inverse_scale_factor() - LOGICAL).abs().max_element() < 1.0, "{ui_scale} {image_height}: {node:?}");
        desk.look(BESIDE);
        desk.click();
        assert_eq!(desk.pressed(), 0, "{ui_scale} {image_height}: beside the button");
        desk.look(ON_BUTTON);
        desk.app.update();
        assert!(desk.app.world().get::<Hovered>(desk.button).unwrap().get(), "{ui_scale} {image_height}: hovered");
        desk.click();
        assert_eq!(desk.pressed(), 1, "{ui_scale} {image_height}: on the button");
    }
}

#[test]
fn a_new_resolution_is_a_new_image_and_the_pointer_follows() {
    let mut desk = desk(1.0, 600);
    desk.look(ON_BUTTON);
    desk.app.update();
    desk.app.world_mut().get_mut::<Page>(desk.sheet).unwrap().image_height = 1200;
    desk.app.world_mut().resource_mut::<UiScale>().0 = 1.5;
    desk.app.update();
    desk.app.update();
    let now = desk.app.world().get::<PageSurface>(desk.sheet).unwrap().clone();
    assert!(now.image != desk.surface.image && now.px == UVec2::new(1800, 1200) && now.camera == desk.surface.camera);
    let RenderTarget::Image(ImageRenderTarget { handle, .. }) = desk.app.world().get::<RenderTarget>(now.camera).unwrap() else { panic!() };
    assert_eq!(*handle, now.image);
    desk.click();
    assert_eq!(desk.pressed(), 1);
}

#[test]
fn off_the_page_the_mouse_is_the_windows_and_nothing_stays_pressed() {
    let mut desk = desk(1.0, 600);
    assert!(desk.bevy_has_the_mouse());
    let cursor = Vec2::new(400.0, 300.0);
    let mut windows = desk.app.world_mut().query::<&mut Window>();
    windows.single_mut(desk.app.world_mut()).unwrap().set_cursor_position(Some(cursor));
    desk.look(ON_BUTTON);
    desk.mouse(ButtonState::Pressed);
    // The click the mouse still had to deliver to the window went there; the page takes the next.
    desk.app.update();
    desk.mouse(ButtonState::Released);
    desk.mouse(ButtonState::Pressed);
    assert!(desk.mouse_state().1 && !desk.bevy_has_the_mouse());
    let clicks = desk.pressed();

    desk.look(Vec2::new(1.5, 0.5));
    for _ in 0..4 {
        desk.app.update();
    }
    let (at, pressed) = desk.mouse_state();
    assert!(matches!(at, Some(NormalizedRenderTarget::Window(_))), "{at:?}");
    assert!(!pressed && desk.bevy_has_the_mouse());
    assert!(!desk.app.world().get::<Hovered>(desk.button).unwrap().get());
    assert!(!desk.app.world().entity(desk.button).contains::<bevy::ui::Pressed>());
    assert_eq!(desk.pressed(), clicks, "letting go by leaving is no click");
    assert_eq!(desk.app.world().resource::<PagePointer>().at(), None);

    // The button is let go at last, and the page takes the mouse again.
    desk.mouse(ButtonState::Released);
    desk.look(ON_BUTTON);
    desk.app.update();
    desk.app.update();
    desk.click();
    assert_eq!(desk.pressed(), clicks + 1);
}

#[test]
fn a_closed_page_leaves_nothing_behind() {
    for despawn in [false, true] {
        let mut desk = desk(1.0, 600);
        desk.look(ON_BUTTON);
        desk.app.update();
        desk.mouse(ButtonState::Pressed);
        let (sheet, camera, image) = (desk.sheet, desk.surface.camera, desk.surface.image.id());
        if despawn {
            desk.app.world_mut().despawn(sheet);
        } else {
            desk.app.world_mut().run_system_once(move |mut pages: Pages| pages.close(sheet)).unwrap();
        }
        desk.app.world_mut().despawn(desk.root);
        desk.surface.image = Handle::default();
        for _ in 0..6 {
            desk.app.update();
        }
        assert!(desk.app.world().get_entity(camera).is_err());
        assert!(!desk.app.world().resource::<Assets<Image>>().contains(image), "the image is freed");
        assert!(desk.bevy_has_the_mouse() && !desk.mouse_state().1);
        assert_eq!(desk.app.world_mut().query::<&Camera>().iter(desk.app.world()).count(), 0);
    }
}

#[test]
fn a_page_is_drawn_only_when_something_on_it_changed() {
    let mut desk = desk(1.0, 600);
    assert!(desk.active(), "just opened");
    desk.drawn(60);
    assert_eq!(desk.drawn(100), 0, "nothing changed");
    let frames = desk.app.world().resource::<PageSettings>().redraw_frames as usize;

    desk.app.world_mut().get_mut::<Text>(desk.text).unwrap().0 = "two".into();
    assert_eq!(desk.drawn(20), frames, "a text");
    desk.app.world_mut().get_mut::<TextColor>(desk.text).unwrap().0 = Color::BLACK;
    assert_eq!(desk.drawn(20), frames, "its colour");
    desk.app.world_mut().get_mut::<BackgroundColor>(desk.button).unwrap().0 = Color::BLACK;
    assert_eq!(desk.drawn(20), frames, "a node's colour");
    let mut images = desk.app.world_mut().resource_mut::<Assets<Image>>();
    let picture = images.add(Image::default());
    desk.app.world_mut().entity_mut(desk.button).insert(ImageNode::new(picture.clone()));
    desk.drawn(20);
    desk.app.world_mut().resource_mut::<Assets<Image>>().get_mut(&picture).unwrap().data = None;
    assert!(desk.drawn(20) >= frames, "a picture that was written to");
    desk.app.world_mut().entity_mut(desk.button).remove::<ImageNode>();
    assert!(desk.drawn(20) >= frames, "a picture taken off");
    desk.app.world_mut().despawn(desk.text);
    assert!(desk.drawn(20) >= frames, "a node removed");
    desk.app.world_mut().get_mut::<Page>(desk.sheet).unwrap().set_changed();
    assert_eq!(desk.drawn(20), frames, "asked for");

    // Another screen, on the window, is not on this page.
    desk.app.world_mut().spawn((Text::new("elsewhere"), Node::default()));
    assert_eq!(desk.drawn(20), 0);
}

#[test]
fn a_stick_moves_the_pointer_and_stays_on_the_page() {
    let mut desk = desk(1.0, 600);
    desk.app.world_mut().resource_mut::<PageSettings>().stick_speed = 1.0;
    let stick = desk.app.world_mut().spawn((UiActionTag(UiAction::ScrollStick), ActionValue::Axis2D(Vec2::new(1.0, 1.0)))).id();
    desk.app.world_mut().resource_mut::<PagePointer>().aim = PageAim::Stick(desk.sheet, UiAction::ScrollStick);
    for _ in 0..15 {
        desk.app.update();
    }
    // 0.3 s from the middle, a page height a second: 180 px right and up.
    let at = desk.app.world().resource::<PagePointer>().at().unwrap().uv * LOGICAL;
    assert!((at - Vec2::new(630.0, 120.0)).length() < 1.0, "{at}");
    *desk.app.world_mut().get_mut::<ActionValue>(stick).unwrap() = ActionValue::Axis2D(Vec2::new(0.5, -0.5));
    for _ in 0..10 {
        desk.app.update();
    }
    *desk.app.world_mut().get_mut::<ActionValue>(stick).unwrap() = ActionValue::Axis2D(Vec2::ZERO);
    for state in [ButtonState::Pressed, ButtonState::Released] {
        desk.app.world_mut().resource_mut::<PagePointer>().button(PointerButton::Primary, state);
        desk.app.update();
    }
    desk.app.update();
    assert_eq!(desk.pressed(), 1, "the host's click");
    *desk.app.world_mut().get_mut::<ActionValue>(stick).unwrap() = ActionValue::Axis2D(Vec2::new(1.0, 0.0));
    for _ in 0..100 {
        desk.app.update();
    }
    assert!((desk.app.world().resource::<PagePointer>().at().unwrap().uv.x - 1.0).abs() < 1e-6);
    assert!(matches!(desk.mouse_state().0, Some(NormalizedRenderTarget::Image(_))));
}

#[test]
fn the_settings_follow_their_tunables() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, sf_tunables_bevy::TunablesPlugin, UiPagePlugin));
    app.update();
    let mut tunables = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
    let id = tunables.id("ui.page.stick_speed").unwrap();
    tunables.set_noted(id, sf_tunables_bevy::Value::Float(2.0), sf_tunables_bevy::SetBy::Console, None).unwrap();
    app.update();
    assert!((app.world().resource::<PageSettings>().stick_speed - 2.0).abs() < 1e-6);
}
