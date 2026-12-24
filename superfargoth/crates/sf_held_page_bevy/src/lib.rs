//! A page held up in both hands to be read (`docs/specs/map-in-hand.md`): a map, a letter, a journal. The record
//! ([`sf_interaction::held_page::HeldPage`], `sf.interact.page`) says how the sheet is and which object use holds it; the
//! host says which screen is on it.
//!
//! **Use.** The host asks [`HeldPages::take`] and gets the [`PageSurface`]: it puts `UiTargetCamera(surface.camera)` on the
//! root of its screen and opens the screen on the stack in the same system. `None` (no such page, or [`hands_busy`]): it shows
//! the screen on the window as ever. To put the page away it closes the screen; nothing else is its to clean up.
//!
//! **What only the game knows** is how its bodies run object uses. It observes [`PageTaken`] and gives the holder what a use
//! needs (its use space, bones and host), and takes back what it brought once the use is over; it writes where the use has the
//! sheet to [`HeldAttach`], before [`HeldPageSystems::Place`]; and it says who was hit ([`HolderStruck`]).
//!
//! **While it is held** ([`PageInHands`] on the sheet):
//! - The sheet is where its use has it, and not drawn before it is. The camera looks at it ([`CameraFrame`]).
//! - The page's image has as many rows as the page covers on the screen (up to `ui.held_page.image_px_max`).
//! - The mouse's free cursor points at the page, unless a screen above the page's takes the input (a message box) or the cursor
//!   is on a node that [`CoversPages`]; a drag stays on the side it began. With a gamepad a stick does, on a page that asks for it (`stick_pointer`).
//! - The paper has a light of its own (`ui.held_page.min_page_luminance`), the same in every light: Bevy adds a material's
//!   emission after the exposure, so it is a share of the screen's white, lost in the day and enough at night.
//!
//! **It is put away** when the screen left the stack, or ([`Ended`]) another screen opened above it on its own layer (a message
//! box over the menus does not count), the holder is hit, down, falls, swims, draws a weapon or
//! makes a move that needs its hands, its use ends or does not begin, or holder, camera or world are gone; then the screen
//! closes too. All of that is one thing: the sheet is despawned, by whomever, and [`put_away`] cleans up after it.
//!
//! Without a page in the hands nothing here runs.

mod sheet;
pub mod tunables;

#[cfg(test)]
mod tests;

use bevy_app::{App, First, Plugin, PostUpdate, Update};
use bevy_asset::Assets;
use bevy_camera::visibility::{InheritedVisibility, Visibility};
use bevy_camera::Camera;
use bevy_color::{Color, ColorToComponents, LinearRgba};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_input::ButtonInput;
use bevy_input::mouse::MouseButton;
use bevy_light::NotShadowCaster;
use bevy_log::{info, warn};
use bevy_math::{Quat, Vec2, Vec3};
use bevy_mesh::{Mesh, Mesh3d};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_time::{Real, Time};
use bevy_transform::components::{GlobalTransform, Transform};
use bevy_ui::{ComputedNode, UiGlobalTransform};
use bevy_window::{PrimaryWindow, Window};
use sf_action::MoveKind;
use sf_action_bevy::{ActionCharacter, ActionRules};
use sf_camera_bevy::frame::FrameRect;
use sf_camera_bevy::{CameraFrame, CameraSystems, PlayerCamera};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::sf_interaction::held_page::HeldPage;
use sf_interaction_bevy::sf_interaction::object_use::Bounds;
use sf_interaction_bevy::{ActiveUse, HeldProp, ObjectUseData, ObjectUseSystems, PropPlacement, StartUse, StopUse, UseProp};
use sf_physics_bevy::{HeldAttach, Holder};
use sf_records::RecordId;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::{Device, Layer, ScreenStack};
use sf_ui_bevy::motion::UiCue;
use sf_ui_bevy::page::{Page, PageAim, PagePointer, PageSurface, PageSystems, Pages, view_ray};
use sf_ui_bevy::{InputMode, ScreenStackRes, UiAction};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::to_grid;

pub use sf_interaction_bevy::sf_interaction;
pub use tunables::TUNABLES;

/// How pages in the hands are read (`ui.held_page.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct HeldPageSettings {
    pub lean_s: f32,
    pub lean_back_s: f32,
    pub near_m: f32,
    pub image_px_max: u32,
    pub min_page_luminance: f32,
    pub close_on_damage: bool,
    pub start_wait_s: f32,
}

impl Default for HeldPageSettings {
    fn default() -> Self {
        Self {
            lean_s: tunables::LEAN_S.default_value(),
            lean_back_s: tunables::LEAN_BACK_S.default_value(),
            near_m: tunables::NEAR_M.default_value(),
            image_px_max: tunables::IMAGE_PX_MAX.default_value(),
            min_page_luminance: tunables::MIN_PAGE_LUMINANCE.default_value(),
            close_on_damage: tunables::CLOSE_ON_DAMAGE.default_value(),
            start_wait_s: tunables::START_WAIT_S.default_value(),
        }
    }
}

/// A sheet in somebody's hands. Despawning it puts the page away.
#[derive(Component, Clone, Debug, PartialEq)]
pub struct PageInHands {
    /// The `sf.interact.page` record.
    pub page: RecordId,
    pub holder: Entity,
    /// The player camera that reads it.
    pub camera: Entity,
    /// The screen drawn on it.
    pub screen: String,
    /// The material of the page's side.
    front: Entity,
    /// The holder's use has begun.
    started: bool,
    /// Seconds since it was taken.
    age_s: f32,
}

/// A page is about to be held: the game readies `holder` to run an object use on `sheet` (crate docs). The request to start
/// the use follows it.
#[derive(Event, Clone, Debug, PartialEq, Eq)]
pub struct PageTaken {
    pub holder: Entity,
    pub sheet: Entity,
    pub use_id: RecordId,
}

/// Somebody was hit, from the game: a hit that does not make the body move is known only there.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct HolderStruck {
    pub holder: Entity,
}

/// Why a page was put away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Its screen left the stack.
    Closed,
    /// Another screen is above its own on the same layer: nobody would see the page.
    Covered,
    Busy(Busy),
    /// The use ended, or never began.
    Use,
    /// The holder or the camera is gone, or in another world.
    Gone,
}

/// Why a body has no hands for a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Busy {
    Struck,
    Down,
    Swimming,
    /// A weapon is drawn.
    Armed,
    /// A move that is not standing, walking or sneaking.
    Moving(MoveKind),
    /// Another object use, or something carried or dragged: the hands are full.
    Using,
}

/// Why `c` can't hold a page now, if it can't.
#[must_use]
pub fn hands_busy(rules: Option<&ActionRules>, c: &ActionCharacter) -> Option<Busy> {
    if rules.is_some_and(|r| r.down(c)) {
        return Some(Busy::Down);
    }
    if rules.is_some_and(|r| r.forced(c)) {
        return Some(Busy::Struck);
    }
    if c.state.body.swimming {
        return Some(Busy::Swimming);
    }
    if c.state.mode.combat {
        return Some(Busy::Armed);
    }
    let kind = rules.and_then(|r| r.rules.get(c.state.mov))?.rule.kind;
    (!matches!(kind, MoveKind::Locomotion | MoveKind::Sneak)).then_some(Busy::Moving(kind))
}

/// What a holder carries, if anything: the link to it, and the physics that hold it (on the player nothing else does).
type Carried = (Has<HeldProp>, Option<&'static Holder>);

fn carries((linked, holder): (bool, Option<&Holder>)) -> bool {
    linked || holder.is_some_and(|h| h.carrier.held().is_some())
}

/// A node on the window that is before every page (a tool's panel): the mouse on it is the window's.
#[derive(Component, Clone, Copy, Debug, Default)]
pub struct CoversPages;

/// Where the parts of a held page run; none without one.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HeldPageSystems {
    /// `First`: the mouse or the stick to the page.
    Aim,
    /// `Update`, once uses are stepped: whether it is put away.
    Watch,
    /// `PostUpdate`, before the camera's rig: the sheet to the hands, the camera's frame to the sheet. The game orders it after
    /// what writes [`HeldAttach`].
    Place,
    /// `PostUpdate`: the size of the page's image, and the image to the sheet's material.
    Show,
}

pub struct HeldPagePlugin;

impl Plugin for HeldPagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HeldPageSettings>()
            .add_message::<HolderStruck>()
            .add_message::<StartUse>()
            .add_message::<StopUse>()
            .add_message::<UiCue>()
            .add_observer(put_away);
        let _ = app.add_tunable(&tunables::LEAN_S).bind_resource(|s: &mut HeldPageSettings, v| s.lean_s = v);
        let _ = app.add_tunable(&tunables::LEAN_BACK_S).bind_resource(|s: &mut HeldPageSettings, v| s.lean_back_s = v);
        let _ = app.add_tunable(&tunables::NEAR_M).bind_resource(|s: &mut HeldPageSettings, v| s.near_m = v);
        let _ = app.add_tunable(&tunables::IMAGE_PX_MAX).bind_resource(|s: &mut HeldPageSettings, v| s.image_px_max = v);
        let _ = app.add_tunable(&tunables::MIN_PAGE_LUMINANCE).bind_resource(|s: &mut HeldPageSettings, v| s.min_page_luminance = v);
        let _ = app.add_tunable(&tunables::CLOSE_ON_DAMAGE).bind_resource(|s: &mut HeldPageSettings, v| s.close_on_damage = v);
        let _ = app.add_tunable(&tunables::START_WAIT_S).bind_resource(|s: &mut HeldPageSettings, v| s.start_wait_s = v);
        let held = any_with_component::<PageInHands>;
        app.configure_sets(First, HeldPageSystems::Aim.before(PageSystems::Point).run_if(held))
            .configure_sets(Update, HeldPageSystems::Watch.after(ObjectUseSystems::Step).run_if(held))
            .configure_sets(
                PostUpdate,
                (HeldPageSystems::Place.before(CameraSystems::Rig).run_if(held), HeldPageSystems::Show.run_if(held)),
            )
            .add_systems(First, aim.in_set(HeldPageSystems::Aim))
            .add_systems(Update, watch.in_set(HeldPageSystems::Watch))
            .add_systems(PostUpdate, place.in_set(HeldPageSystems::Place))
            .add_systems(PostUpdate, (sharpen.before(PageSystems::Fit), show.after(PageSystems::Fit)).in_set(HeldPageSystems::Show));
    }
}

/// Puts pages into hands.
#[derive(SystemParam)]
pub struct HeldPages<'w, 's> {
    commands: Commands<'w, 's>,
    pages: Pages<'w, 's>,
    data: Option<Res<'w, ObjectUseData>>,
    settings: Option<Res<'w, HeldPageSettings>>,
    rules: Option<Res<'w, ActionRules>>,
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    holders: Query<'w, 's, (&'static ActionCharacter, Has<ActiveUse>, Carried, Option<&'static ChildOf>)>,
    cameras: Query<'w, 's, Option<&'static Camera>, With<PlayerCamera>>,
    held: Query<'w, 's, &'static PageInHands>,
}

impl HeldPages<'_, '_> {
    /// Puts the page of record `page` into `holder`'s hands, for `camera` (its [`PlayerCamera`]) to read `screen` on. `None`: it
    /// can't be held now, and nothing was done.
    pub fn take(&mut self, holder: Entity, camera: Entity, page: &RecordId, screen: &str) -> Option<PageSurface> {
        let Some(def) = self.data.as_ref().and_then(|d| d.page(page)).cloned() else {
            warn!("held page: no page `{}`", page.as_str());
            return None;
        };
        let (character, using, carried, parent) = self.holders.get(holder).ok()?;
        let view = self.cameras.get(camera).ok()?;
        if let Some(why) = hands_busy(self.rules.as_deref(), character).or((using || carries(carried)).then_some(Busy::Using)) {
            info!("held page: `{}` not taken out: {why:?}", page.as_str());
            return None;
        }
        // One pair of hands, one mouse, one camera.
        if self.held.iter().any(|h| h.holder == holder || h.camera == camera) {
            return None;
        }
        let (settings, meshes, materials) = (self.settings.as_ref()?, self.meshes.as_mut()?, self.materials.as_mut()?);

        let paper = Color::srgb_from_array(def.paper);
        let mut on = Page { pose: sheet::pose(def.thickness), clear: paper, ..Page::new(def.size, def.logical) };
        if let Some(rows) = view.and_then(|v| rows(&def, v, settings.image_px_max)) {
            on.image_height = rows;
        }
        let material = StandardMaterial { base_color: paper, perceptual_roughness: def.roughness, ..Default::default() };
        let back = (Mesh3d(meshes.add(sheet::back(def.size, def.thickness))), MeshMaterial3d(materials.add(material.clone())), Transform::default());
        let entity = self.commands.spawn((Name::new("held page"), CellCoord::default(), Transform::default(), Visibility::Hidden)).id();
        if let Some(parent) = parent {
            self.commands.entity(entity).insert(ChildOf(parent.parent()));
        }
        let surface = self.pages.open(entity, on);
        let front = lit(StandardMaterial { base_color: Color::WHITE, ..material }, &surface, settings);
        let front = (Mesh3d(meshes.add(sheet::front(&on))), MeshMaterial3d(materials.add(front)), Transform::default(), NotShadowCaster);
        self.commands.spawn((back, ChildOf(entity)));
        let front = self.commands.spawn((front, ChildOf(entity))).id();
        let held = PageInHands { page: page.clone(), holder, camera, screen: screen.to_owned(), front, started: false, age_s: 0.0 };
        self.commands.entity(entity).insert(held);

        self.commands.trigger(PageTaken { holder, sheet: entity, use_id: def.use_id.clone() });
        // The use holds the sheet before the body: where it was before is nowhere.
        let prop_world = Frame { translation: Vec3::ZERO, rotation: Quat::IDENTITY };
        let half = Vec3::new(0.5 * def.size.x, 0.0, 0.5 * def.size.y);
        let bounds = Bounds { min: -half, max: half.with_y(def.thickness) };
        self.commands.write_message(StartUse { holder, prop: entity, use_id: def.use_id, prop_world, bounds, place: None, travel: None });
        if let Some(cue) = def.open_cue {
            self.commands.write_message(UiCue { cue, volume: 1.0 });
        }
        Some(surface)
    }
}


/// `material` with the page on it, and its own light.
fn lit(mut material: StandardMaterial, surface: &PageSurface, settings: &HeldPageSettings) -> StandardMaterial {
    material.base_color_texture = Some(surface.image.clone());
    material.emissive_texture = Some(surface.image.clone());
    material.emissive = LinearRgba::from_vec3(Vec3::splat(settings.min_page_luminance));
    material.emissive_exposure_weight = 0.0;
    material
}

/// The rows of pixels the page covers on `view`'s screen while it is read.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of pixels
fn rows(def: &HeldPage, view: &Camera, max: u32) -> Option<u32> {
    let px = view.physical_viewport_size()?.as_vec2();
    let shape = def.size.x / def.size.y;
    let high = (px.y * def.fill).min(px.x * def.fill / shape);
    (high >= 1.0).then(|| (high.round() as u32).min(max))
}

/// The last device used to the pages: the mouse where its cursor is free, or the stick.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn aim(
    mode: Option<Res<InputMode>>,
    data: Res<ObjectUseData>,
    held: Query<(Entity, &PageInHands)>,
    // cameras: all (the reader's, by entity)
    cameras: Query<(&Camera, &GlobalTransform)>,
    windows: Query<&Window, With<PrimaryWindow>>,
    screens: Res<ScreenStackRes>,
    covers: Query<(&ComputedNode, &UiGlobalTransform, &InheritedVisibility), With<CoversPages>>,
    buttons: Option<Res<ButtonInput<MouseButton>>>,
    mut covered: Local<bool>,
    mut pointer: ResMut<PagePointer>,
) {
    let Some((sheet, page)) = held.iter().next() else { return };
    let physical = windows.iter().next().and_then(Window::physical_cursor_position);
    // A button down since an earlier frame: what it drags (a slider, the map) keeps the mouse past the panel's edge.
    if buttons.is_none_or(|b| b.get_pressed().next().is_none()) {
        *covered = physical.is_some_and(|at| covers.iter().any(|(node, place, seen)| seen.get() && node.contains_point(*place, at)));
    }
    pointer.aim = if *covered || screens.0.input_target().is_some_and(|top| top.id.as_str() != page.screen) {
        PageAim::Off
    } else if mode.is_some_and(|m| m.0 == Device::Gamepad) {
        let stick = data.page(&page.page).is_some_and(|d| d.stick_pointer);
        if stick { PageAim::Stick(sheet, UiAction::NavStick) } else { PageAim::Off }
    } else {
        let cursor = windows.iter().next().and_then(Window::cursor_position);
        let view = cameras.get(page.camera).ok();
        cursor.zip(view).and_then(|(at, (camera, eye))| view_ray(camera, eye, Some(at))).map_or(PageAim::Off, PageAim::Ray)
    };
}

/// Whether another screen is above `screen` on its own layer.
fn is_under(stack: &ScreenStack, screen: &str) -> bool {
    let own = Layer::ALL.iter().map(|l| stack.layer(*l)).find(|on| on.iter().any(|s| s.id.as_str() == screen));
    own.and_then(<[_]>::last).is_some_and(|top| top.id.as_str() != screen)
}

/// Whether each page is still held (crate docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn watch(
    mut commands: Commands,
    time: Res<Time<Real>>,
    settings: Res<HeldPageSettings>,
    data: Res<ObjectUseData>,
    rules: Option<Res<ActionRules>>,
    stack: Res<ScreenStackRes>,
    mut held: Query<(Entity, &mut PageInHands, Option<&ChildOf>)>,
    holders: Query<(Option<&ActionCharacter>, Option<&ActiveUse>, Option<&ChildOf>)>,
    cameras: Query<(), With<PlayerCamera>>,
    mut struck: MessageReader<HolderStruck>,
    mut cues: MessageWriter<UiCue>,
) {
    let struck: Vec<Entity> = struck.read().map(|s| s.holder).collect();
    for (sheet, mut page, parent) in &mut held {
        page.age_s += time.delta_secs();
        let why = 'why: {
            if !stack.0.is_open(&page.screen) {
                break 'why Some(Ended::Closed);
            }
            if is_under(&stack.0, &page.screen) {
                break 'why Some(Ended::Covered);
            }
            let Ok((character, using, world)) = holders.get(page.holder) else { break 'why Some(Ended::Gone) };
            if world.map(ChildOf::parent) != parent.map(ChildOf::parent) || cameras.get(page.camera).is_err() {
                break 'why Some(Ended::Gone);
            }
            let busy = character.and_then(|c| hands_busy(rules.as_deref(), c)).or(struck.contains(&page.holder).then_some(Busy::Struck));
            if let Some(busy) = busy.filter(|b| *b != Busy::Struck || settings.close_on_damage) {
                break 'why Some(Ended::Busy(busy));
            }
            let runs = using.is_some_and(|u| u.prop == sheet);
            page.started |= runs;
            (!runs && (page.started || page.age_s > settings.start_wait_s)).then_some(Ended::Use)
        };
        let Some(why) = why else { continue };
        if why == Ended::Use && !page.started {
            warn!("held page: `{}` was never in the hands", page.page.as_str());
        } else {
            info!("held page: `{}` put away: {why:?}", page.page.as_str());
        }
        if let Some(cue) = data.page(&page.page).and_then(|d| d.close_cue.clone()) {
            cues.write(UiCue { cue, volume: 1.0 });
        }
        commands.entity(sheet).try_despawn();
    }
}

/// A sheet is gone, whatever the reason: its use, its screen, the camera's frame and the mouse go with it (its page camera is
/// [`Page`]'s own to end).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn put_away(
    gone: On<Remove<PageInHands>>,
    mut commands: Commands,
    pages: Query<&PageInHands>,
    uses: Query<&ActiveUse>,
    stack: Option<ResMut<ScreenStackRes>>,
    pointer: Option<ResMut<PagePointer>>,
    mut stop: MessageWriter<StopUse>,
) {
    let Ok(page) = pages.get(gone.entity) else { return };
    if uses.get(page.holder).is_ok_and(|u| u.prop == gone.entity) {
        stop.write(StopUse { holder: page.holder });
    }
    if let Some(mut stack) = stack
        && stack.0.is_open(&page.screen)
    {
        stack.0.close(&page.screen);
    }
    if let Some(mut pointer) = pointer {
        pointer.aim = PageAim::Off;
    }
    if let Ok(mut camera) = commands.get_entity(page.camera) {
        camera.try_remove::<CameraFrame>();
    }
}

/// Each sheet where its use has it, and the camera's frame on its page.
#[allow(clippy::type_complexity, clippy::needless_pass_by_value)] // system parameters
fn place(
    mut commands: Commands,
    settings: Res<HeldPageSettings>,
    data: Res<ObjectUseData>,
    mut sheets: Query<(Entity, &PageInHands, &Page, Option<&UseProp>, &mut CellCoord, &mut Transform, &mut Visibility)>,
    holders: Query<(&ActiveUse, &HeldAttach)>,
    mut cameras: Query<(Option<&mut CameraFrame>, Option<&Camera>), With<PlayerCamera>>,
) {
    for (sheet, held, page, prop, mut cell, mut transform, mut visible) in &mut sheets {
        // Until the hands have it, it lies where the use began: nowhere.
        let taken = prop.is_some_and(|p| p.placement != PropPlacement::Rest);
        let at = holders.get(held.holder).ok().filter(|(u, _)| taken && u.prop == sheet).and_then(|(_, at)| at.0);
        let Some(at) = at else { continue };
        let (c, mut t) = to_grid(at.pos);
        t.rotation = at.rotation;
        cell.set_if_neq(c);
        transform.set_if_neq(t);
        visible.set_if_neq(Visibility::Inherited);

        let (Ok((frame, view)), Some(def)) = (cameras.get_mut(held.camera), data.page(&held.page)) else { continue };
        let rect = FrameRect {
            at: at.pos.offset(at.rotation * Vec3::from(page.pose.translation)),
            rotation: at.rotation * page.pose.rotation,
            width: page.size.x,
            height: page.size.y,
        };
        let aspect = |frame: Option<&CameraFrame>| {
            let of = |px: Vec2| px.x / px.y.max(1.0);
            frame.map(|f| f.aspect).or_else(|| view.and_then(Camera::logical_viewport_size).map(of)).unwrap_or(1.0)
        };
        let next = CameraFrame { rect, fill: def.fill, ease_s: [settings.lean_s, settings.lean_back_s], near: settings.near_m, aspect: aspect(frame.as_deref()) };
        match frame {
            Some(mut frame) => {
                frame.set_if_neq(next);
            }
            None => {
                commands.entity(held.camera).insert(next);
            }
        }
    }
}

/// Each page's image as sharp as the screen shows it.
#[allow(clippy::needless_pass_by_value)] // system parameters
// cameras: all (the reader's, by entity)
fn sharpen(settings: Res<HeldPageSettings>, data: Res<ObjectUseData>, mut pages: Query<(&PageInHands, &mut Page)>, cameras: Query<&Camera>) {
    for (held, mut page) in &mut pages {
        let rows = data.page(&held.page).zip(cameras.get(held.camera).ok()).and_then(|(def, view)| rows(def, view, settings.image_px_max));
        if let Some(rows) = rows.filter(|r| *r != page.image_height) {
            page.image_height = rows;
        }
    }
}

/// A page's image to its material: another one after a change of size.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn show(
    settings: Res<HeldPageSettings>,
    pages: Query<(&PageInHands, Ref<PageSurface>)>,
    fronts: Query<&MeshMaterial3d<StandardMaterial>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    for (held, surface) in &pages {
        if (surface.is_changed() || settings.is_changed())
            && let Ok(front) = fronts.get(held.front)
            && let Some(mut material) = materials.get_mut(&front.0)
        {
            let next = lit(material.clone(), &surface, &settings);
            *material = next;
        }
    }
}
