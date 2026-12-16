//! The stage itself: its camera, its lights, and the images the body is drawn into.

use bevy_asset::{Assets, Handle};
use bevy_camera::visibility::Visibility;
use bevy_camera::{Camera, Camera3d, ClearColorConfig, Exposure, Hdr, PerspectiveProjection, Projection, RenderTarget, SubCameraView};
use bevy_color::{Color, LinearRgba};
use bevy_core_pipeline::tonemapping::{DebandDither, Tonemapping};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_image::{Image, ImageSampler};
use bevy_light::{AmbientLight, DirectionalLight};
use bevy_math::{Affine3A, EulerRot, Quat, UVec2, Vec2, Vec3, Vec4};
use bevy_render::render_resource::{TextureFormat, TextureUsages};
use bevy_render::view::Msaa;
use bevy_time::{Real, Time};
use bevy_transform::components::{GlobalTransform, Transform};
use bevy_ui::ComputedNode;
use bevy_ui_render::prelude::MaterialNode;
use sf_character_bevy::{OnStage, StageCopy};
use sf_picture_bevy::{DrawProbe, Lamp, LightSet};
use sf_texture_bevy::TextureStreamer;
use sf_tunables_bevy::Tunables;
use sf_view_bevy::{Offscreen, stage_layers};

use crate::look::{Look, StageMaterial};
use crate::shot::{Damped, StageLens, StageShot};
use crate::tunables::Rules;

/// After the game's cameras (`sf_diag_bevy` takes the lowest for the main view), before the picture studio's.
const ORDER: isize = 99; // tunables: const (layout: camera order)
/// Nothing of a body is nearer to a shot's eye, or further from it.
pub(crate) const NEAR: f32 = 0.05; // tunables: const (layout: the stage holds one body)
const FAR: f32 = 50.0; // tunables: const (as above)
/// The largest side of the picture: the texture size every WebGPU device has.
const MAX_SIDE: f32 = 8192.0; // tunables: const (capacity: the WebGPU texture limit)
/// Where a picture that is cut off on its right starts to fade, in widths of the node: no hard edge through a long weapon.
const EDGE: f32 = 0.85; // tunables: const (layout proportion)

/// On a UI node: shows `subject`, a character's root, on a stage of its own. One per subject.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(StagePicture)]
pub struct StageView {
    pub subject: Entity,
    pub shot: StageShot,
    /// The camera is 99 % of the way to another shot after this many seconds of real time.
    pub blend_s: f32,
    /// `yaw` 0 is ahead of the body, 90 its left side (right in the picture): the lights turn with the body and stay when
    /// the camera glides.
    pub lights: LightSet,
    /// The glow behind the body; its strength and reach are `stage.glow.*`.
    pub glow: LinearRgba,
    /// Factors on `stage.glow.strength` and `stage.glow.radius` (1 = the sliders' values). A new strength comes in over
    /// `stage.glow.ease_s`.
    pub glow_scale: Vec2,
    /// The frame the shot is composed for, in sizes of this node, from the node's top left corner. `(2, 1)`: the node shows
    /// the left half of the frame, and only that half is drawn.
    pub frame: Vec2,
}

/// The camera of a stage.
#[derive(Component, Clone, Copy, Debug)]
pub struct StageCamera;

/// A light of a stage: 0 key, 1 fill, 2 rim.
#[derive(Component, Clone, Copy, Debug)]
pub struct StageLamp(pub usize);

/// What the stage of a [`StageView`] has.
#[derive(Component, Debug, Default)]
pub struct StagePicture {
    rig: Option<Rig>,
    glide: Option<Damped<10>>,
    /// `StageView::glow_scale`'s strength, on its way.
    glow: Option<Damped<1>>,
    /// How the camera sees the body now.
    lens: Option<StageLens>,
    /// On the screen. The camera draws into it live, until other parts are to be shown.
    front: Option<Handle<Image>>,
    /// The front before this one, to draw into at the next change: a new image of this size costs milliseconds.
    spare: Option<Handle<Image>>,
    /// Being drawn to replace it.
    back: Option<Back>,
    /// What the newest image shows: these parts, at this size.
    parts: Vec<Entity>,
    size: UVec2,
    shown: f32,
}

#[derive(Debug)]
struct Rig {
    subject: Entity,
    camera: Entity,
    lamps: [Entity; 3],
    material: Handle<StageMaterial>,
}

#[derive(Debug)]
struct Back {
    image: Handle<Image>,
    since: f64,
    calm: u32,
}

impl StagePicture {
    /// A whole picture of the body is on the node.
    #[must_use]
    pub fn ready(&self) -> bool {
        self.front.is_some()
    }

    /// A newer picture than the one on the node is being drawn.
    #[must_use]
    pub fn changing(&self) -> bool {
        self.back.is_some()
    }

    /// How the stage's camera sees the body now, also on its way to another shot.
    #[must_use]
    pub fn lens(&self) -> Option<StageLens> {
        self.lens
    }

    /// How far the picture has come in, 0 to 1.
    #[must_use]
    pub fn shown(&self) -> f32 {
        self.shown
    }

    /// The picture on the node, larger than the node by `stage.supersample`.
    #[must_use]
    pub fn image(&self) -> Option<&Handle<Image>> {
        self.front.as_ref()
    }
}

/// A view that goes takes its stage along.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn strike(gone: On<Remove<StageView>>, mut commands: Commands, mut pictures: Query<&mut StagePicture>, probe: Option<Res<DrawProbe>>) {
    let Ok(mut picture) = pictures.get_mut(gone.entity) else { return };
    let Some(rig) = std::mem::take(&mut *picture).rig else { return };
    if let Some(probe) = probe {
        probe.forget(rig.camera);
    }
    for entity in [rig.camera].into_iter().chain(rig.lamps) {
        commands.entity(entity).try_despawn();
    }
    commands.entity(rig.subject).try_remove::<OnStage>();
    commands.entity(gone.entity).try_remove::<(StagePicture, MaterialNode<StageMaterial>)>();
}

/// The bodies on the stages.
#[derive(SystemParam)]
pub(crate) struct Bodies<'w, 's> {
    places: Query<'w, 's, &'static GlobalTransform, Without<StageRig>>,
    children: Query<'w, 's, &'static Children>,
    copies: Query<'w, 's, &'static Visibility, With<StageCopy>>,
}

impl Bodies<'_, '_> {
    /// The copies that are to be seen, in a fixed order.
    fn parts(&self, root: Entity) -> Vec<Entity> {
        let all = self.children.iter_descendants(root);
        let mut parts: Vec<Entity> = all.filter(|&e| self.copies.get(e).is_ok_and(|v| *v != Visibility::Hidden)).collect();
        parts.sort_unstable();
        parts
    }
}

/// The stage's camera and lamps: placed here, after the world's transforms are done.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct StageRig;

type CameraParts = (&'static mut Camera, &'static mut RenderTarget, &'static mut Projection, &'static mut AmbientLight, &'static mut Exposure);

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments, clippy::too_many_lines, clippy::type_complexity)] // system parameters
pub(crate) fn drive(
    mut commands: Commands,
    time: Res<Time<Real>>,
    store: Option<Res<Tunables>>,
    asked: (Option<Res<DrawProbe>>, Option<Res<TextureStreamer>>),
    bodies: Bodies,
    mut views: Query<(Entity, &StageView, &mut StagePicture, &ComputedNode)>,
    mut cameras: Query<CameraParts, With<StageCamera>>,
    mut lamps: Query<(&StageLamp, &mut DirectionalLight)>,
    mut places: Query<(&mut Transform, &mut GlobalTransform), With<StageRig>>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<StageMaterial>>,
) {
    if views.is_empty() {
        return;
    }
    let (probe, textures) = asked;
    let rules = Rules::new(store.as_deref().map(|s| &s.0));
    for (node, view, mut picture, computed) in &mut views {
        let picture = &mut *picture;
        if let Some(rig) = &mut picture.rig
            && rig.subject != view.subject
        {
            commands.entity(rig.subject).try_remove::<OnStage>();
            commands.entity(view.subject).try_insert(OnStage(stage_layers()));
            rig.subject = view.subject;
        }
        let Some(rig) = &picture.rig else {
            let material = materials.add(StageMaterial::default());
            commands.entity(node).try_insert(MaterialNode(material.clone()));
            commands.entity(view.subject).try_insert(OnStage(stage_layers()));
            picture.rig = Some(build(&mut commands, view.subject, material));
            continue;
        };

        // The shot, and the lights around the body.
        let Ok(root) = bodies.places.get(view.subject).map(GlobalTransform::affine) else { continue };
        let glide = picture.glide.get_or_insert_with(|| Damped::new(view.shot.numbers()));
        glide.step(view.shot.numbers(), view.blend_s, time.delta_secs());
        let shot = StageShot::from_numbers(glide.at);
        let mut place = |entity: Entity, at: Transform| {
            if let Ok((mut local, mut global)) = places.get_mut(entity) {
                *local = at;
                *global = GlobalTransform::from(at);
            }
        };
        place(rig.camera, shot.camera(&root));
        for (entity, lamp) in rig.lamps.into_iter().zip([view.lights.key, view.lights.fill, view.lights.rim]) {
            place(entity, aim(lamp, &root));
            if let Ok((which, mut light)) = lamps.get_mut(entity) {
                light.illuminance = lamp.lux * rules.lamps[which.0];
            }
        }
        let Ok((mut camera, mut target, mut projection, mut ambient, mut exposure)) = cameras.get_mut(rig.camera) else { continue };
        ambient.brightness = view.lights.ambient_nits;
        exposure.ev100 = view.lights.ev100 - rules.exposure;
        let fov = shot.fov_deg.to_radians();
        if !matches!(&*projection, Projection::Perspective(now) if now.fov.to_bits() == fov.to_bits()) {
            *projection = Projection::Perspective(PerspectiveProjection { fov, near: NEAR, far: FAR, ..PerspectiveProjection::default() });
        }

        // Other parts, or another size: they are drawn into another image while the old one stays.
        let on_screen = computed.size();
        let frame = on_screen * view.frame;
        picture.lens = (frame.min_element() > 0.0).then(|| StageLens::new(&shot, &root, view.frame, frame.x / frame.y));
        let scale = rules.supersample.min(MAX_SIDE / on_screen.max_element().max(1.0));
        let size = whole(on_screen * scale);
        let parts = bodies.parts(view.subject);
        let now = time.elapsed_secs_f64();
        if size.min_element() > 0 && !parts.is_empty() && (parts != picture.parts || size != picture.size) {
            let unused = picture.back.take().map(|b| b.image).or_else(|| picture.spare.take());
            let image = unused.filter(|i| images.get(i).is_some_and(|i| i.size() == size)).unwrap_or_else(|| images.add(canvas(size)));
            *target = RenderTarget::Image(image.clone().into());
            camera.sub_camera_view = Some(SubCameraView { full_size: whole(frame * scale).max(size), offset: Vec2::ZERO, size });
            camera.is_active = true;
            if let Some(probe) = &probe {
                probe.ask(rig.camera, parts.clone());
            }
            (picture.parts, picture.size) = (parts, size);
            picture.back = Some(Back { image, since: now, calm: 0 });
        } else if let Some(back) = &mut picture.back {
            let drawable = probe.as_ref().is_none_or(|p| p.drawable(rig.camera));
            // Only the first picture waits for fine textures: clothes change at once and sharpen on the screen, as in the world.
            let sharp = picture.front.is_some() || textures.as_ref().is_none_or(|t| t.offscreen_waiting() == 0);
            let late = now - back.since >= rules.wait_s;
            if late && !(drawable && sharp) && back.calm == 0 {
                let left = probe.as_ref().map(|p| p.left(rig.camera)).unwrap_or_default();
                log::warn!("stage: not all of the body was drawable after {:.1} s (stage.wait_s), shown as it is: {left:?}", rules.wait_s);
            }
            let calm = (drawable && sharp) || late;
            back.calm = if calm { back.calm + 1 } else { 0 };
            if back.calm > rules.settle_frames {
                picture.spare = std::mem::replace(&mut picture.front, picture.back.take().map(|b| b.image));
                if let Some(probe) = &probe {
                    probe.forget(rig.camera);
                }
            }
        }
        if picture.front.is_some() && picture.shown < 1.0 {
            picture.shown = if rules.fade_s > 0.0 { (picture.shown + time.delta_secs() / rules.fade_s).min(1.0) } else { 1.0 };
        }

        // The node.
        let quarter = 0.25 / on_screen.max(Vec2::ONE);
        let middle = shot.shown_at(frame.x / frame.y.max(1.0)) * view.frame;
        let spread = on_screen / ((rules.glow_radius * view.glow_scale.y).max(1e-3) * frame.y.max(1.0));
        let glow = picture.glow.get_or_insert_with(|| Damped::new([view.glow_scale.x]));
        glow.step([view.glow_scale.x], rules.glow_ease_s, time.delta_secs());
        let glow = glow.at[0].max(0.0);
        let eased = picture.shown * picture.shown * (3.0 - 2.0 * picture.shown);
        let look = Look {
            picture: Vec4::new(quarter.x, quarter.y, eased, if view.frame.x > 1.0 { EDGE } else { 1.0 }),
            glow_at: Vec4::new(middle.x, middle.y, spread.x, spread.y),
            glow: Vec4::new(view.glow.red, view.glow.green, view.glow.blue, rules.glow * glow),
        };
        if materials.get(&rig.material).is_some_and(|m| m.look != look || m.picture != picture.front)
            && let Some(mut material) = materials.get_mut(&rig.material)
        {
            material.look = look;
            material.picture.clone_from(&picture.front);
        }
    }
}

fn build(commands: &mut Commands, subject: Entity, material: Handle<StageMaterial>) -> Rig {
    let own = || (Offscreen, stage_layers(), StageRig);
    let camera = commands
        .spawn((
            own(),
            StageCamera,
            Camera3d::default(),
            // It draws nothing before it has an image.
            Camera { order: ORDER, clear_color: ClearColorConfig::Custom(Color::NONE), is_active: false, ..Camera::default() },
            // Never the window, not even for the frames before its first image: Bevy draws the UI on the window's camera of
            // the highest order, active or not, so the whole UI would go over to this one and be gone (BG-312).
            RenderTarget::None { size: UVec2::ONE },
            Projection::Perspective(PerspectiveProjection::default()),
            // As the game's camera, so its compiled pipelines serve here too.
            (Hdr, Msaa::Off),
            (Tonemapping::KhronosPbrNeutral, DebandDither::Disabled, Exposure::default()),
            AmbientLight::default(),
        ))
        .id();
    let lamps = std::array::from_fn(|i| {
        let light = DirectionalLight { shadow_maps_enabled: false, ..DirectionalLight::default() };
        commands.spawn((own(), StageLamp(i), light, Transform::default())).id()
    });
    Rig { subject, camera, lamps, material }
}

/// A lamp's direction on a body that stands at `root`.
fn aim(lamp: Lamp, root: &Affine3A) -> Transform {
    let from = Quat::from_euler(EulerRot::YXZ, lamp.yaw_deg.to_radians(), -lamp.pitch_deg.to_radians(), 0.0) * Vec3::Z;
    Transform::default().looking_to(root.transform_vector3(-from), root.transform_vector3(Vec3::Y))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a size on a screen
fn whole(size: Vec2) -> UVec2 {
    size.round().max(Vec2::ZERO).as_uvec2()
}

fn canvas(size: UVec2) -> Image {
    let mut image = Image::new_target_texture(size.x, size.y, TextureFormat::Rgba8UnormSrgb, None);
    // Tests and measurements read it back.
    image.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    image.sampler = ImageSampler::linear();
    image
}
