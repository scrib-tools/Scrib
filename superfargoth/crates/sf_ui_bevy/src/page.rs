//! A page: UI drawn on a flat rectangle in the world (a sheet in the hands, a board on a wall, a screen on a desk).
//!
//! The host puts a [`Page`] on the entity of the sheet with [`Pages::open`] and gets the page's camera and image at once
//! ([`PageSurface`]). It puts `UiTargetCamera(surface.camera)` on the root of any screen, which is then laid out and drawn on
//! the page and knows nothing of it, and `surface.image` in the material of the sheet (this crate makes none). [`Pages::close`],
//! or despawning the sheet, takes the camera away and lets go of the image: it is freed once no material holds it either.
//! The screen's root is the host's to despawn.
//!
//! **Size.** [`Page::logical`] is the page's size in UI pixels: screens are laid out for it whatever the window, `UiScale` or
//! [`Page::image_height`] is. That last one is only how sharp it is, and may change while the page is open: the page gets a new
//! image, so a host that changes it follows `Changed<PageSurface>`.
//!
//! **Drawing.** The camera is active only when the page has to be drawn: for `ui.page.settle_s` after opening, then for
//! `ui.page.redraw_frames` after something on it changed; the image keeps what was drawn last. A change is: a node laid out
//! differently, moved, hidden, shown, clipped, restacked, added or removed; its colours, gradients, borders, outline, shadow or
//! picture; its text, or the look of a part of the text; a picture that finished loading or was written to. **Not noticed**,
//! because nothing in the UI changes: UI materials (`MaterialNode`) and their time or uniforms, a picture another camera
//! or a shader draws into, `ViewportNode`s, the caret and the selection of a text field, borders' `OuterColor`, a shader
//! that was not compiled yet when the page was drawn. For those the host touches [`Page`] (`set_changed`), in every frame it
//! wants drawn.
//!
//! **Pointer.** [`PagePointer`] says where the player points: along a ray, or with a stick. While that is on a page, the
//! mouse pointer of `bevy_picking` is on the page's image, so clicks, drags, `Hovered` and `:hover` work as in a window. The
//! wheel's own message (`MouseWheel`) is not touched. Pages are flat: a ray meets the rectangle, not the mesh, and what stands
//! between the eye and the page does not cover it.
//!
//! Without an open page nothing here runs.

mod pointer;

use std::time::Duration;

use bevy_app::{App, First, Plugin, PostUpdate};
use bevy_asset::{AssetEvent, Assets, Handle};
use bevy_camera::visibility::{InheritedVisibility, VisibilitySystems};
use bevy_camera::{Camera, Camera2d, CameraUpdateSystems, ClearColorConfig, ImageRenderTarget, Projection, RenderTarget};
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_image::Image;
use bevy_math::{Isometry3d, Quat, UVec2, Vec2, Vec3, Vec3A};
use bevy_picking::PickingSystems;
use bevy_picking::input::mouse_pick_events;
use bevy_picking::pointer::PointerInput;
use bevy_shape::Ray3d;
use bevy_text::{Strikethrough, StrikethroughColor, TextBackgroundColor, TextColor, TextLayoutInfo, Underline, UnderlineColor};
use bevy_time::{Real, Time};
use bevy_transform::components::GlobalTransform;
use bevy_ui::prelude::{BackgroundColor, BackgroundGradient, BorderColor, BorderGradient, BoxShadow, ImageNode, Outline, TextShadow};
use bevy_ui::{CalculatedClip, ComputedNode, ComputedStackIndex, ComputedUiTargetCamera, UiGlobalTransform, UiScale};
use bevy_window::WindowEvent;
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::page::{REDRAW_FRAMES, SETTLE_S, STICK_SPEED};

pub use pointer::{PageAim, PagePoint, PagePointer, view_ray};

/// A page on the entity it lies on: the rectangle, and how UI is laid out on it. Its own axes: X along the text, Y to its top
/// edge, Z out of it to the reader.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Page {
    /// The middle of the rectangle and its axes, in the entity's space.
    pub pose: Isometry3d,
    /// Width and height, metres in the entity's space.
    pub size: Vec2,
    /// Width and height in UI pixels. The same shape as `size`, or the UI is stretched.
    pub logical: Vec2,
    /// Height of the image, pixels; its width follows from `logical`.
    pub image_height: u32,
    /// What the page is where no node covers it.
    pub clear: Color,
    /// The order of its camera: below the camera that shows the sheet, which is then drawn after it.
    pub order: isize,
}

impl Page {
    /// An upright page round the entity's origin, read from +Z, one image pixel per UI pixel, clear where nothing is drawn.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // counts of pixels
    pub fn new(size: Vec2, logical: Vec2) -> Self {
        let image_height = logical.y.round().max(1.0) as u32;
        Self { pose: Isometry3d::IDENTITY, size, logical, image_height, clear: Color::NONE, order: -1 }
    }

    /// A sheet that lies flat: read from +Y, its top edge towards -Z.
    pub fn flat(size: Vec2, logical: Vec2) -> Self {
        let rotation = Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2);
        Self { pose: Isometry3d::from_rotation(rotation), ..Self::new(size, logical) }
    }

    /// The image's size, and the scale of its camera that keeps the logical size at this `UiScale`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // counts of pixels
    fn resolution(&self, ui_scale: f32) -> (UVec2, f32) {
        let scale = self.image_height.max(1) as f32 / self.logical.y.max(1.0);
        let width = (self.logical.x * scale).round().max(1.0) as u32;
        (UVec2::new(width, self.image_height.max(1)), scale / ui_scale)
    }

    /// Where `ray`, in the entity's space, meets the page from its front: (0, 0) top left, (1, 1) bottom right.
    pub fn uv(&self, ray: Ray3d) -> Option<Vec2> {
        self.meet(ray.origin, *ray.direction).map(|(uv, _)| uv)
    }

    /// [`Self::uv`] of a ray in world space for a page whose entity is at `sheet`, and how far along the ray it is.
    pub fn hit(&self, sheet: &GlobalTransform, ray: Ray3d) -> Option<(Vec2, f32)> {
        let local = sheet.affine().inverse();
        self.meet(local.transform_point3(ray.origin), local.transform_vector3(*ray.direction))
    }

    fn meet(&self, origin: Vec3, direction: Vec3) -> Option<(Vec2, f32)> {
        let to_page = self.pose.inverse();
        let (from, along) = (to_page * origin, to_page.rotation * direction);
        let distance = -from.z / along.z;
        if along.z >= 0.0 || distance < 0.0 {
            return None;
        }
        let at = from + along * distance;
        let uv = Vec2::new(at.x / self.size.x + 0.5, 0.5 - at.y / self.size.y);
        // A page without a size gives no number here, and no hit.
        ((0.0..=1.0).contains(&uv.x) && (0.0..=1.0).contains(&uv.y)).then_some((uv, distance))
    }

    /// The point of the page at `uv`, in the entity's space.
    pub fn point(&self, uv: Vec2) -> Vec3 {
        (self.pose * Vec3A::new((uv.x - 0.5) * self.size.x, (0.5 - uv.y) * self.size.y, 0.0)).into()
    }

    /// The page's middle and axes in world space, for a camera that faces it.
    pub fn in_world(&self, sheet: &GlobalTransform) -> Isometry3d {
        Isometry3d::new(sheet.transform_point(self.pose.translation.into()), sheet.rotation() * self.pose.rotation)
    }
}

/// What an open page is drawn with, beside its [`Page`]. Changed only when the image is another one.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct PageSurface {
    /// The UI camera that draws the page. The host may add to it (`Msaa::Off`: UI has no use for it).
    pub camera: Entity,
    pub image: Handle<Image>,
    /// The image's size, pixels.
    pub px: UVec2,
}

/// Until when an open page is drawn, and how many nodes it had.
#[derive(Component, Debug)]
struct PageDraw {
    settled: Duration,
    frames: u32,
    nodes: usize,
}

/// How pages are drawn and pointed at (`ui.page.*`).
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct PageSettings {
    /// Page heights a second at full tilt.
    pub stick_speed: f32,
    /// Seconds a page is drawn after it opened.
    pub settle_s: f32,
    /// Frames a page is drawn after a change.
    pub redraw_frames: u32,
}

impl Default for PageSettings {
    fn default() -> Self {
        Self { stick_speed: STICK_SPEED.default_value(), settle_s: SETTLE_S.default_value(), redraw_frames: REDRAW_FRAMES.default_value() }
    }
}

/// Opens and closes pages.
#[derive(SystemParam)]
pub struct Pages<'w, 's> {
    commands: Commands<'w, 's>,
    images: ResMut<'w, Assets<Image>>,
    ui_scale: Option<Res<'w, UiScale>>,
    settings: Res<'w, PageSettings>,
    time: Res<'w, Time<Real>>,
}

impl Pages<'_, '_> {
    /// Opens `page` on `sheet` (in place of the one it has). The camera is there once the commands are applied.
    pub fn open(&mut self, sheet: Entity, page: Page) -> PageSurface {
        let (px, scale_factor) = page.resolution(self.ui_scale.as_ref().map_or(1.0, |s| s.0));
        let image = self.images.add(target_image(px));
        let camera = self
            .commands
            .spawn((
                Name::new("page camera"),
                Camera2d,
                Camera { order: page.order, clear_color: ClearColorConfig::Custom(page.clear), ..Default::default() },
                RenderTarget::Image(ImageRenderTarget { handle: image.clone(), scale_factor }),
            ))
            .id();
        let surface = PageSurface { camera, image, px };
        let settled = self.time.elapsed() + Duration::from_secs_f32(self.settings.settle_s.max(0.0));
        self.commands.entity(sheet).insert((page, surface.clone(), PageDraw { settled, frames: 0, nodes: 0 }));
        surface
    }

    /// Closes the page on `sheet`: its camera goes, and the mouse goes back to the window.
    pub fn close(&mut self, sheet: Entity) {
        if let Ok(mut sheet) = self.commands.get_entity(sheet) {
            sheet.try_remove::<(Page, PageSurface, PageDraw)>();
        }
    }
}

/// An image a camera draws into. It has no pixels on the CPU's side, and the default texture format.
fn target_image(px: UVec2) -> Image {
    let format = Image::default_uninit().texture_descriptor.format;
    let mut image = Image::new_target_texture(1, 1, format, None);
    image.data = None;
    image.copy_on_resize = false;
    (image.texture_descriptor.size.width, image.texture_descriptor.size.height) = (px.x, px.y);
    image
}

/// The systems of open pages; none runs without one.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageSystems {
    /// `First`, after Bevy's own mouse input: [`PagePointer`] to the mouse pointer. A host that aims with this frame's cursor
    /// writes [`PagePointer::aim`] before it.
    Point,
    /// `PostUpdate`, before cameras take their targets: a page's size, image and scale to its camera.
    Fit,
    /// `PostUpdate`, once the UI is laid out: which pages are drawn this frame.
    Draw,
}

/// Pages in the world. Part of [`crate::SfUiPlugin`].
pub struct UiPagePlugin;

impl Plugin for UiPagePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<PageSettings>()
            .init_resource::<PagePointer>()
            .init_resource::<pointer::Route>()
            .add_message::<PointerInput>()
            .add_message::<WindowEvent>()
            .add_observer(end_surface);
        let _ = app.add_tunable(&STICK_SPEED).bind_resource(|s: &mut PageSettings, v| s.stick_speed = v);
        let _ = app.add_tunable(&SETTLE_S).bind_resource(|s: &mut PageSettings, v| s.settle_s = v);
        let _ = app.add_tunable(&REDRAW_FRAMES).bind_resource(|s: &mut PageSettings, v| s.redraw_frames = v);
        app.configure_sets(
            First,
            PageSystems::Point
                .in_set(PickingSystems::Input)
                .after(mouse_pick_events)
                .run_if(any_page.or_else(pointer::routing)),
        )
        .configure_sets(
            PostUpdate,
            (
                PageSystems::Fit.before(CameraUpdateSystems),
                PageSystems::Draw
                    .after(bevy_ui::UiSystems::PostLayout)
                    .after(bevy_ui::UiSystems::Stack)
                    .after(VisibilitySystems::VisibilityPropagate),
            )
                .run_if(any_page),
        )
        .add_systems(First, pointer::drive_pointer.in_set(PageSystems::Point))
        .add_systems(PostUpdate, (fit_surfaces.in_set(PageSystems::Fit), draw_on_change.in_set(PageSystems::Draw)));
    }
}

fn any_page(pages: Query<(), With<PageSurface>>) -> bool {
    !pages.is_empty()
}

fn end_surface(gone: On<Discard<PageSurface>>, surfaces: Query<&PageSurface>, mut commands: Commands) {
    if let Ok(surface) = surfaces.get(gone.entity) {
        commands.entity(surface.camera).try_despawn();
    }
}

/// The camera's target follows the page and `UiScale`.
fn fit_surfaces(
    ui_scale: Option<Res<UiScale>>,
    mut images: ResMut<Assets<Image>>,
    mut pages: Query<(&Page, &mut PageSurface)>,
    // cameras: all (the page's own, by entity)
    mut cameras: Query<(&mut Camera, &mut RenderTarget, &mut Projection)>,
) {
    let ui_scale = ui_scale.map_or(1.0, |s| s.0);
    for (page, mut surface) in &mut pages {
        let (px, scale_factor) = page.resolution(ui_scale);
        if px != surface.px {
            surface.image = images.add(target_image(px));
            surface.px = px;
        }
        let Ok((mut camera, mut target, mut projection)) = cameras.get_mut(surface.camera) else { continue };
        let wanted = ImageRenderTarget { handle: surface.image.clone(), scale_factor };
        if !matches!(&*target, RenderTarget::Image(now) if *now == wanted) {
            *target = RenderTarget::Image(wanted);
            // Bevy looks at a target again only when the window, the image or this changed.
            projection.set_changed();
        }
        if camera.order != page.order {
            camera.order = page.order;
        }
        if !matches!(camera.clear_color, ClearColorConfig::Custom(now) if now == page.clear) {
            camera.clear_color = ClearColorConfig::Custom(page.clear);
        }
    }
}

/// What Bevy draws a node and its text from.
type LooksChanged = Or<(
    Or<(Changed<ComputedNode>, Changed<UiGlobalTransform>, Changed<InheritedVisibility>, Changed<CalculatedClip>, Changed<ComputedStackIndex>)>,
    Or<(Changed<BackgroundColor>, Changed<BorderColor>, Changed<Outline>, Changed<BoxShadow>, Changed<BackgroundGradient>, Changed<BorderGradient>)>,
    Or<(Changed<ImageNode>, Changed<TextLayoutInfo>, Changed<TextColor>, Changed<TextShadow>, Changed<TextBackgroundColor>)>,
    Or<(Changed<Underline>, Changed<UnderlineColor>, Changed<Strikethrough>, Changed<StrikethroughColor>)>,
)>;

/// What a node may lose and stay.
#[derive(SystemParam)]
struct LooksRemoved<'w, 's> {
    clip: RemovedComponents<'w, 's, CalculatedClip>,
    outline: RemovedComponents<'w, 's, Outline>,
    shadow: RemovedComponents<'w, 's, BoxShadow>,
    background: RemovedComponents<'w, 's, BackgroundGradient>,
    border: RemovedComponents<'w, 's, BorderGradient>,
    picture: RemovedComponents<'w, 's, ImageNode>,
    text_shadow: RemovedComponents<'w, 's, TextShadow>,
    text_background: RemovedComponents<'w, 's, TextBackgroundColor>,
    underline: RemovedComponents<'w, 's, Underline>,
    strikethrough: RemovedComponents<'w, 's, Strikethrough>,
}

impl LooksRemoved<'_, '_> {
    fn read(&mut self) -> impl Iterator<Item = Entity> {
        let boxes = self.clip.read().chain(self.outline.read()).chain(self.shadow.read()).chain(self.background.read()).chain(self.border.read());
        let text = self.text_shadow.read().chain(self.text_background.read()).chain(self.underline.read()).chain(self.strikethrough.read());
        boxes.chain(self.picture.read()).chain(text)
    }
}

/// Turns each page's camera on for the frames it has something new to draw (see the module docs), and off for the rest.
#[allow(clippy::too_many_arguments)]
fn draw_on_change(
    time: Res<Time<Real>>,
    settings: Res<PageSettings>,
    mut pages: Query<(Ref<Page>, &PageSurface, &mut PageDraw)>,
    // cameras: all (the page's own, by entity)
    mut cameras: Query<&mut Camera>,
    changed: Query<&ComputedUiTargetCamera, LooksChanged>,
    nodes: Query<&ComputedUiTargetCamera>,
    mut removed: LooksRemoved,
    mut written: MessageReader<AssetEvent<Image>>,
    pictures: Query<(&ImageNode, &ComputedUiTargetCamera)>,
) {
    let mut dirty: Vec<Entity> = changed.iter().filter_map(ComputedUiTargetCamera::get).collect();
    dirty.extend(removed.read().filter_map(|node| nodes.get(node).ok()?.get()));
    for event in written.read() {
        if let AssetEvent::Added { id } | AssetEvent::Modified { id } = event {
            dirty.extend(pictures.iter().filter(|(picture, _)| picture.image.id() == *id).filter_map(|(_, camera)| camera.get()));
        }
    }
    for (page, surface, mut draw) in &mut pages {
        let count = nodes.iter().filter(|target| target.get() == Some(surface.camera)).count();
        if page.is_changed() || count != draw.nodes || dirty.contains(&surface.camera) {
            draw.nodes = count;
            draw.frames = settings.redraw_frames.max(1);
        }
        let on = draw.frames > 0 || time.elapsed() < draw.settled;
        draw.frames = draw.frames.saturating_sub(1);
        if let Ok(mut camera) = cameras.get_mut(surface.camera)
            && camera.is_active != on
        {
            camera.is_active = on;
        }
    }
}
