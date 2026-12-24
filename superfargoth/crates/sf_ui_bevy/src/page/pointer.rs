//! The mouse pointer on a page. `bevy_picking` has one mouse, Bevy's `Hovered` follows only it, and Bevy moves it over the
//! window. So while the player points at a page, Bevy's mouse input is off (`PointerInputSettings::is_mouse_enabled`) and this
//! module sends the same pointer's input: its place on the page's image, and the mouse buttons and wheel it reads from the
//! window. It gives the mouse back when the pointer leaves the page.
//!
//! - A button held while the pointer changes sides is let go on the side it was pressed: first the pointer is nowhere for a
//!   frame, so what was pressed is not clicked, then the button is released (which ends a drag), then the pointer arrives.
//! - Bevy reads window messages it did not see as soon as its input is on again, and messages stay until a fixed tick has
//!   run. So after leaving a page the input is still sent from here, to the window, until no click it already sent is left.

use bevy_camera::{Camera, NormalizedRenderTarget, RenderTarget};
use bevy_ecs::message::MessageCursor;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_enhanced_input::prelude::ActionValue;
use bevy_input::ButtonState;
use bevy_input::mouse::MouseButton;
use bevy_math::Vec2;
use bevy_picking::input::PointerInputSettings;
use bevy_picking::pointer::{Location, PointerAction, PointerButton, PointerId, PointerInput, PointerLocation, PointerPressState};
use bevy_shape::Ray3d;
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use bevy_window::{CursorMoved, PrimaryWindow, Window, WindowEvent, WindowRef};

use super::{Page, PageSettings, PageSurface};
use crate::actions::{UiAction, UiActionTag};

/// Where the player points. The host writes [`Self::aim`]; it stays until it is written again.
#[derive(Resource, Clone, Debug, Default)]
pub struct PagePointer {
    pub aim: PageAim,
    at: Option<PagePoint>,
    buttons: Vec<(PointerButton, ButtonState)>,
}

/// What moves the pointer over the open pages.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum PageAim {
    /// Nothing: the mouse is the window's.
    #[default]
    Off,
    /// A ray in world space (Bevy's: `GlobalTransform`s), such as [`view_ray`] of the cursor. It points at the nearest page
    /// it meets; where it meets none the mouse is the window's.
    Ray(Ray3d),
    /// A stick, by the UI action it is bound to, moves the pointer over the page on this entity: from where it was on that
    /// page, or from its middle, and never off it.
    Stick(Entity, UiAction),
}

/// A place on a page.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PagePoint {
    /// The entity with the [`Page`].
    pub page: Entity,
    /// (0, 0) top left, (1, 1) bottom right.
    pub uv: Vec2,
}

impl PagePointer {
    /// Where the pointer is, if it is on a page: for a host that draws a cursor there.
    pub fn at(&self) -> Option<PagePoint> {
        self.at
    }

    /// Presses or lets go of a button of the pointer, next to the mouse's own (a gamepad has no other way to click). Does
    /// nothing while the pointer is on no page.
    pub fn button(&mut self, button: PointerButton, state: ButtonState) {
        self.buttons.push((button, state));
    }
}

/// The ray from the eye through a point of the camera's viewport in logical pixels (`Window::cursor_position`), or through
/// its middle (a cursor that is locked).
pub fn view_ray(camera: &Camera, eye: &GlobalTransform, cursor: Option<Vec2>) -> Option<Ray3d> {
    let at = cursor.or_else(|| camera.logical_viewport_rect().map(|view| view.center()))?;
    camera.viewport_to_world(eye, at).ok()
}

/// Whose input the mouse pointer gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Side {
    /// Bevy sends it.
    #[default]
    Bevy,
    /// Sent from here, to the window.
    Window,
    Page(Entity),
}

/// The mouse pointer's way between the window and the pages.
#[derive(Resource, Debug, Default)]
pub(super) struct Route {
    side: Side,
    /// The pointer is nowhere for this frame, its buttons still pressed.
    leaving: bool,
    /// The buttons pressed on this side, in the order of [`PointerButton::iter`].
    held: [bool; 3],
    /// The pointer's last place.
    sent: Option<Location>,
    window: MessageCursor<WindowEvent>,
    /// How many window messages there were at the last click or turn of the wheel sent from here.
    clicks_until: usize,
    /// Whether Bevy's mouse input was on before.
    was_enabled: bool,
}

impl Route {
    /// The pointer as Bevy leaves it: where it is, and what it holds.
    fn take_over(&mut self, mouse: Option<(&PointerLocation, &PointerPressState)>, input: &Messages<PointerInput>) {
        (self.sent, self.held) = (None, [false; 3]);
        if let Some((at, pressed)) = mouse {
            self.sent = at.location().cloned();
            self.held = [pressed.is_primary_pressed(), pressed.is_secondary_pressed(), pressed.is_middle_pressed()];
        }
        // What the pointer has not received yet; what it has comes to the same.
        for sent in input.get_cursor().read(input).filter(|sent| sent.pointer_id.is_mouse()) {
            match sent.action {
                PointerAction::Press(button) => self.held[index(button)] = true,
                PointerAction::Release(button) => self.held[index(button)] = false,
                PointerAction::Move { .. } => self.sent = Some(sent.location.clone()),
                _ => {}
            }
        }
    }
}

/// Whether the mouse is not back with Bevy yet.
pub(super) fn routing(route: Res<Route>) -> bool {
    route.side != Side::Bevy
}

fn index(button: PointerButton) -> usize {
    match button {
        PointerButton::Primary => 0,
        PointerButton::Secondary => 1,
        PointerButton::Middle => 2,
    }
}

/// No camera draws there, so nothing is under the pointer.
fn nowhere(position: Vec2) -> Location {
    Location { target: NormalizedRenderTarget::None { width: u32::MAX, height: u32::MAX }, position }
}

/// The sticks as the UI's actions have them.
type Sticks<'w, 's> = Query<'w, 's, (&'static UiActionTag, &'static ActionValue)>;

/// The open pages.
#[derive(SystemParam)]
pub(super) struct OpenPages<'w, 's> {
    pages: Query<'w, 's, (Entity, &'static Page, &'static PageSurface, &'static GlobalTransform)>,
    targets: Query<'w, 's, &'static RenderTarget>,
}

impl OpenPages<'_, '_> {
    /// Where `aim` points, given where it pointed before.
    fn aimed(&self, aim: PageAim, before: Option<PagePoint>, tilt: impl Fn(UiAction) -> Vec2) -> Option<PagePoint> {
        match aim {
            PageAim::Off => None,
            PageAim::Ray(ray) => {
                let hits = self.pages.iter().filter_map(|(page, it, _, sheet)| it.hit(sheet, ray).map(|(uv, far)| (PagePoint { page, uv }, far)));
                hits.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(point, _)| point)
            }
            PageAim::Stick(page, action) => {
                let (_, it, ..) = self.pages.get(page).ok()?;
                let uv = before.filter(|b| b.page == page).map_or(Vec2::splat(0.5), |b| b.uv);
                let step = tilt(action) * Vec2::new(it.logical.y / it.logical.x, -1.0);
                Some(PagePoint { page, uv: (uv + step).clamp(Vec2::ZERO, Vec2::ONE) })
            }
        }
    }

    /// That place on the page's image, in the pixels its camera counts in.
    fn location(&self, at: PagePoint) -> Option<Location> {
        let (_, _, surface, _) = self.pages.get(at.page).ok()?;
        let RenderTarget::Image(image) = self.targets.get(surface.camera).ok()? else { return None };
        // The far edges are off the image.
        let px = (at.uv * surface.px.as_vec2()).min(surface.px.as_vec2() - 0.5);
        Some(Location { target: NormalizedRenderTarget::Image(image.clone()), position: px / image.scale_factor })
    }
}

/// See the module docs.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_pointer(
    time: Res<Time<Real>>,
    settings: Res<PageSettings>,
    mut pointer: ResMut<PagePointer>,
    mut route: ResMut<Route>,
    pages: OpenPages,
    sticks: Sticks,
    window: Query<(Entity, &Window), With<PrimaryWindow>>,
    mouse: Query<(&PointerId, &PointerLocation, &PointerPressState)>,
    mut bevy: Option<ResMut<PointerInputSettings>>,
    mut messages: ResMut<Messages<WindowEvent>>,
    mut input: ResMut<Messages<PointerInput>>,
) {
    let route = &mut *route;
    let tilt = |action| {
        let tilt: Vec2 = sticks.iter().filter(|(tag, _)| tag.0 == action).map(|(_, value)| value.as_axis2d()).sum();
        tilt * settings.stick_speed * time.delta_secs()
    };
    let aimed = pages.aimed(pointer.aim, pointer.at, tilt).and_then(|at| Some((at, pages.location(at)?)));
    let asked = std::mem::take(&mut pointer.buttons);
    pointer.at = aimed.as_ref().map(|(at, _)| *at);

    if route.side == Side::Bevy {
        if aimed.is_none() {
            return;
        }
        // Bevy has read this frame's messages by now.
        route.was_enabled = bevy.as_ref().is_none_or(|b| b.is_mouse_enabled);
        if let Some(bevy) = &mut bevy {
            bevy.is_mouse_enabled = false;
        }
        route.window = messages.get_cursor_current();
        route.side = Side::Window;
        route.take_over(mouse.iter().find(|(id, ..)| id.is_mouse()).map(|(_, at, pressed)| (at, pressed)), &input);
    }

    let mut send = |location: &Location, action| {
        input.write(PointerInput::new(PointerId::Mouse, location.clone(), action));
    };
    let last = route.sent.clone().map_or(Vec2::ZERO, |l| l.position);
    if std::mem::take(&mut route.leaving) {
        for button in PointerButton::iter().filter(|b| route.held[index(*b)]) {
            send(&nowhere(last), PointerAction::Release(button));
        }
        route.held = [false; 3];
    }
    let side = aimed.as_ref().map_or(Side::Window, |(at, _)| Side::Page(at.page));
    if side != route.side && route.held.contains(&true) {
        // Any delta but zero: a press that never moved becomes a drag, whose end lets the pressed widget go.
        send(&nowhere(last), PointerAction::Move { delta: Vec2::ONE });
        route.sent = Some(nowhere(last));
        route.leaving = true;
        return;
    }
    route.side = side;

    let window = window.single().ok();
    let cursor = window.and_then(|(_, w)| w.cursor_position());
    let on_window = || {
        let (entity, position) = (window?.0, cursor?);
        let target = RenderTarget::Window(WindowRef::Entity(entity)).normalize(Some(entity))?;
        Some(Location { target, position })
    };
    let here = aimed.map(|(_, location)| location).or_else(on_window).unwrap_or_else(|| nowhere(last));
    if route.sent.as_ref() != Some(&here) {
        send(&here, PointerAction::Move { delta: here.position - last });
        route.sent = Some(here.clone());
    }

    let mut press = |button: PointerButton, state: ButtonState| {
        let held = &mut route.held[index(button)];
        match state {
            ButtonState::Pressed => send(&here, PointerAction::Press(button)),
            // Let go on the other side already.
            ButtonState::Released if !*held => {}
            ButtonState::Released => send(&here, PointerAction::Release(button)),
        }
        *held = state == ButtonState::Pressed;
    };
    let mut clicked = false;
    let mut turns = Vec::new();
    for event in route.window.read(&messages) {
        match event {
            WindowEvent::MouseButtonInput(event) => {
                clicked = true;
                match event.button {
                    MouseButton::Left => press(PointerButton::Primary, event.state),
                    MouseButton::Right => press(PointerButton::Secondary, event.state),
                    MouseButton::Middle => press(PointerButton::Middle, event.state),
                    _ => {}
                }
            }
            WindowEvent::MouseWheel(wheel) => {
                clicked = true;
                turns.push(PointerAction::Scroll { unit: wheel.unit, x: wheel.x, y: wheel.y, phase: wheel.phase });
            }
            _ => {}
        }
    }
    if side != Side::Window {
        for (button, state) in asked {
            press(button, state);
        }
    }
    for turn in turns {
        send(&here, turn);
    }
    if clicked {
        route.clicks_until = messages.oldest_message_count() + messages.len();
    }

    if side == Side::Window && messages.oldest_message_count() >= route.clicks_until {
        // Bevy keeps the cursor's place for its clicks, and has not seen it move.
        if let (Some((window, _)), Some(position)) = (window, cursor) {
            messages.write(WindowEvent::CursorMoved(CursorMoved { window, position, delta: None }));
        }
        if let Some(bevy) = &mut bevy {
            bevy.is_mouse_enabled = route.was_enabled;
        }
        route.side = Side::Bevy;
    }
}
