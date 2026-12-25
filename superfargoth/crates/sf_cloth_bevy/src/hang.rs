//! Hanging: a [`Cloth`] gets its mesh, material, tag and bounds, and loses them.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use bevy_asset::{AssetId, Assets, Handle, RenderAssetUsages};
use bevy_camera::primitives::Aabb;
use bevy_camera::visibility::{NoAutoAabb, Visibility};
use bevy_color::{Color, ColorToComponents};
use bevy_ecs::prelude::*;
use bevy_image::Image;
use bevy_light::TransmittedShadowReceiver;
use bevy_log::warn;
use bevy_math::{Affine3A, Mat3A, Vec3, Vec3A};
use bevy_mesh::{Indices, Mesh, Mesh3d, MeshTag, PrimitiveTopology};
use bevy_pbr::MeshMaterial3d;
use bevy_render::storage::ShaderBuffer;
use bevy_transform::components::{GlobalTransform, Transform};
use sf_cloth::{ClothFit, ClothKind, ClothMesh};
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_wind_bevy::{WindBuffer, WindOrigin};

use crate::material::{self, ClothUniform};
use crate::near::{self, NearCloths};
use crate::{ATTRIBUTE_CLOTH, ClothLibrary, ClothMaterial, ClothSettings, ClothWind, tag};

/// Hangs a cloth here. The transform is its upper left corner seen from the front; +X runs along its width, -Y down its drop, +Z out
/// of its front.
#[derive(Component, Clone, Debug, PartialEq)]
#[require(Transform, Visibility)]
pub struct Cloth {
    /// Which kind (a record of kind [`sf_cloth::KIND`]).
    pub kind: RecordId,
    pub look: ClothLook,
    /// A piece of a model instead of a made mesh.
    pub piece: Option<ClothPiece>,
}

impl Cloth {
    /// A made mesh of `kind`, white.
    #[must_use]
    pub fn new(kind: RecordId) -> Self {
        Self { kind, look: ClothLook::default(), piece: None }
    }
}

/// How a cloth looks beside its kind.
#[derive(Clone, Debug, PartialEq)]
pub struct ClothLook {
    pub color: Color,
    /// Seen from the front, its upper left corner in the cloth's.
    pub texture: Option<Handle<Image>>,
}

impl Default for ClothLook {
    fn default() -> Self {
        Self { color: Color::WHITE, texture: None }
    }
}

/// A piece of a model, made ready by [`crate::fit_mesh`]; `mesh` is the mesh it was given, `fit` its answer.
#[derive(Clone, Debug, PartialEq)]
pub struct ClothPiece {
    pub mesh: Handle<Mesh>,
    pub fit: ClothFit,
}

/// What became of a [`Cloth`] (while `cloth.enabled` is on).
#[derive(Component, Clone, Debug)]
pub struct Hung {
    /// None: refused, and the log says why.
    shared: Option<Arc<Shared>>,
    /// The transform's scale it was hung at, none for one that stretches.
    pub(crate) scale: Option<f32>,
    /// The flat sheet's middle in the mesh's space; none for one that nothing touches.
    pub(crate) touched_at: Option<Vec3>,
}

impl Hung {
    /// It is drawn, not refused.
    #[must_use]
    pub fn drawn(&self) -> bool {
        self.shared.is_some()
    }
}

/// What cloths of one kind, scale and look have in common.
#[derive(Debug)]
struct Shared {
    /// The first of them.
    cloth: Cloth,
    scale: f32,
    mesh: Handle<Mesh>,
    material: Handle<ClothMaterial>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Key {
    kind: RecordId,
    scale: u32,
    color: [u32; 4],
    texture: Option<AssetId<Image>>,
    piece: Option<AssetId<Mesh>>,
}

/// What is drawn now. Gone with the last cloth that uses it.
#[derive(Resource, Default)]
pub(crate) struct Drawn {
    shared: HashMap<Key, Weak<Shared>>,
    /// The made mesh of each kind.
    made: HashMap<RecordId, Made>,
    still_air: Option<Handle<ShaderBuffer>>,
    /// The points of the near ones ([`crate::near`]).
    pub(crate) slots: Option<Handle<ShaderBuffer>>,
}

/// A made mesh and what it was made with.
struct Made {
    mesh: AssetId<Mesh>,
    size: (f32, f32),
    cells: [u32; 2],
}

/// What a drawn cloth has, all of it ours.
type Parts = (Hung, Mesh3d, MeshMaterial3d<ClothMaterial>, MeshTag, Aabb, NoAutoAabb, TransmittedShadowReceiver);

/// The uniform scale of a transform, rounded so that a turn's rounding errors do not make another cloth of it; none for one that
/// stretches, shears, mirrors or squashes to nothing, where no cloth hangs.
#[must_use]
pub fn uniform_scale(at: &Affine3A) -> Option<f32> {
    const OFF: f32 = 0.01; // tunables: const (a check: told from rounding errors)
    let volume = at.matrix3.determinant();
    if !(1e-9..1e18).contains(&volume) {
        return None;
    }
    let scale = volume.cbrt();
    let turn = at.matrix3 * (1.0 / scale);
    if !(turn.transpose() * turn).abs_diff_eq(Mat3A::IDENTITY, OFF) {
        return None;
    }
    // Ten bits of the mantissa: a twentieth of a percent.
    Some(f32::from_bits((scale.to_bits() + (1 << 12)) & !((1 << 13) - 1)))
}

/// From its corner's place in the world, so that it is the same each time and on each machine (to the eighth of a metre).
pub(crate) fn seed(at: WorldPos) -> u16 {
    let p = (at.to_f64() * 8.0 + 0.3).floor().as_i64vec3();
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for axis in p.to_array() {
        hash = (hash ^ axis.cast_unsigned()).wrapping_mul(0x0000_0100_0000_01b3);
        hash ^= hash >> 29;
    }
    (hash >> 48) as u16
}

/// A ball no part of it leaves, as a box in the mesh's own space.
pub(crate) fn bounds(kind: &ClothKind, fit: &ClothFit, scale: f32, settings: &ClothSettings) -> Aabb {
    let reach = sf_cloth::reach(kind, (fit.size.0 * scale, fit.size.1 * scale), &settings.bend);
    let center = fit.corner + (fit.across * reach.center_m.0 + fit.down * reach.center_m.1) / scale;
    Aabb { center: center.into(), half_extents: Vec3A::splat(reach.radius_m / scale + fit.off) }
}

fn render_mesh(made: ClothMesh) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, made.positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, made.normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, made.uvs)
        .with_inserted_attribute(ATTRIBUTE_CLOTH, made.cloth)
        .with_inserted_indices(Indices::U32(made.indices))
}

/// The sheet of `cloth`: its piece's, or the made mesh's.
pub(crate) fn sheet(cloth: &Cloth, kind: &ClothKind) -> Option<ClothFit> {
    cloth.piece.as_ref().map(|p| p.fit).or_else(|| kind.size_m.map(ClothFit::made))
}

fn material(cloth: &Cloth, kind: &ClothKind, fit: &ClothFit, scale: f32, settings: &ClothSettings, [wind, slots]: [Handle<ShaderBuffer>; 2]) -> ClothMaterial {
    ClothMaterial {
        base: material::base(cloth.look.color, cloth.look.texture.clone(), kind.light_through, settings),
        extension: ClothWind { hung: ClothUniform::new(kind, fit, scale, settings), wind, slots },
    }
}

impl Drawn {
    /// The mesh and material for `cloth` at `scale`, those of its like if there are any.
    #[allow(clippy::too_many_arguments)] // what drawing takes
    fn share(
        &mut self,
        cloth: &Cloth,
        kind: &ClothKind,
        fit: &ClothFit,
        scale: f32,
        settings: &ClothSettings,
        buffers: &[Handle<ShaderBuffer>; 2],
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<ClothMaterial>,
    ) -> Option<Arc<Shared>> {
        let key = Key {
            kind: cloth.kind.clone(),
            scale: scale.to_bits(),
            color: cloth.look.color.to_linear().to_f32_array().map(f32::to_bits),
            texture: cloth.look.texture.as_ref().map(Handle::id),
            piece: cloth.piece.as_ref().map(|p| p.mesh.id()),
        };
        if let Some(shared) = self.shared.get(&key).and_then(Weak::upgrade) {
            return Some(shared);
        }
        let mesh = if let Some(piece) = &cloth.piece {
            piece.mesh.clone()
        } else if let Some(mesh) = self.made.get(&cloth.kind).and_then(|made| meshes.get_strong_handle(made.mesh)) {
            mesh
        } else {
            let made = ClothMesh::new(kind, &settings.bend)?;
            let cells = made.cells;
            let mesh = meshes.add(render_mesh(made));
            self.made.insert(cloth.kind.clone(), Made { mesh: mesh.id(), size: fit.size, cells });
            mesh
        };
        let material = materials.add(material(cloth, kind, fit, scale, settings, buffers.clone()));
        let shared = Arc::new(Shared { cloth: cloth.clone(), scale, mesh, material });
        self.shared.retain(|_, s| s.strong_count() > 0);
        self.shared.insert(key, Arc::downgrade(&shared));
        Some(shared)
    }
}

/// Hangs what is new, what was changed and what got another scale. One that only moved costs a comparison.
#[allow(clippy::too_many_arguments, clippy::type_complexity)] // system parameters
pub(crate) fn hang(
    mut commands: Commands,
    library: Res<ClothLibrary>,
    settings: Res<ClothSettings>,
    mut drawn: ResMut<Drawn>,
    wind: Option<Res<WindBuffer>>,
    origin: Option<Res<WindOrigin>>,
    buffers: Option<ResMut<Assets<ShaderBuffer>>>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: ResMut<Assets<ClothMaterial>>,
    cloths: Query<(Entity, Ref<Cloth>, &GlobalTransform, Option<&Hung>), Or<(Without<Hung>, Changed<Cloth>, Changed<GlobalTransform>)>>,
) {
    let Some(mut meshes) = meshes.filter(|_| !cloths.is_empty()) else { return };
    let mut buffers = buffers;
    for (entity, cloth, at, hung) in &cloths {
        let scale = uniform_scale(&at.affine());
        if !cloth.is_changed() && hung.is_some_and(|h| h.scale == scale) {
            continue;
        }
        let drawn = &mut *drawn;
        let wind = match (&wind, &mut buffers) {
            (Some(wind), _) => wind.0.clone(),
            (None, Some(buffers)) => drawn
                .still_air
                .get_or_insert_with(|| {
                    let mut still = ShaderBuffer::new(vec![[0.0_f32; 4]; sf_wind_bevy::DATA_VEC4S], RenderAssetUsages::default());
                    still.label = "sf_cloth still air".into();
                    buffers.add(still)
                })
                .clone(),
            (None, None) => Handle::default(),
        };
        let slots = match &mut buffers {
            Some(buffers) => drawn.slots.get_or_insert_with(|| buffers.add(near::buffer())).clone(),
            None => Handle::default(),
        };
        let bound = [wind, slots];
        let mut hang = || {
            let kind = library.0.get(&cloth.kind).ok_or("no such kind of cloth")?;
            let fit = sheet(&cloth, kind).ok_or("its kind has no size_m, so it needs a piece of a model")?;
            let scale = scale.ok_or("its transform stretches or mirrors it; only a uniform scale will do")?;
            if cloth.piece.as_ref().and_then(|p| meshes.get(&p.mesh)).is_some_and(|m| !m.contains_attribute(ATTRIBUTE_CLOTH)) {
                return Err("its piece of a model did not go through fit_mesh");
            }
            let shared = drawn.share(&cloth, kind, &fit, scale, &settings, &bound, &mut meshes, &mut materials);
            // Two flags of one model stand at one place, but not their corners.
            let seed = seed(origin.as_ref().map(|o| o.0).unwrap_or_default().offset(at.transform_point(fit.corner)));
            Ok((shared.ok_or("no mesh")?, bounds(kind, &fit, scale, &settings), near::touched_at(kind, &fit), seed))
        };
        let mut entity = commands.entity(entity);
        match hang() {
            Ok((shared, bounds, touched_at, seed)) => {
                entity.try_insert((
                    Mesh3d(shared.mesh.clone()),
                    MeshMaterial3d(shared.material.clone()),
                    MeshTag::new(tag(seed, 0)),
                    bounds,
                    NoAutoAabb,
                    TransmittedShadowReceiver,
                    Hung { shared: Some(shared), scale, touched_at },
                ));
            }
            Err(why) => {
                warn!("cloth {} at {:.1} does not hang: {why}", cloth.kind.as_str(), at.translation());
                entity.try_remove::<Parts>().try_insert(Hung { shared: None, scale, touched_at: None });
            }
        }
    }
}

/// New numbers for what hangs, in place. What was refused, or has lost its kind, is hung again by [`hang`] or refused.
#[allow(clippy::too_many_arguments)] // system parameters
pub(crate) fn refresh(
    mut commands: Commands,
    library: Res<ClothLibrary>,
    settings: Res<ClothSettings>,
    mut drawn: ResMut<Drawn>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    mut materials: ResMut<Assets<ClothMaterial>>,
    mut hung: Query<(Entity, &mut Hung, Option<&mut Aabb>)>,
) {
    let Some(mut meshes) = meshes else { return };
    drawn.made.retain(|_, old| meshes.contains(old.mesh));
    for (id, old) in &mut drawn.made {
        let Some((size, made)) = library.0.get(id).and_then(|kind| Some((kind.size_m?, ClothMesh::new(kind, &settings.bend)?))) else { continue };
        if (size, made.cells) != (old.size, old.cells) {
            (old.size, old.cells) = (size, made.cells);
            if let Err(why) = meshes.insert(old.mesh, render_mesh(made)) {
                warn!("cloth {}: {why}", id.as_str());
            }
        }
    }
    for shared in drawn.shared.values().filter_map(Weak::upgrade) {
        let Some((kind, fit)) = library.0.get(&shared.cloth.kind).and_then(|kind| Some((kind, sheet(&shared.cloth, kind)?))) else { continue };
        if let Some(mut old) = materials.get_mut(&shared.material) {
            let bound = [old.extension.wind.clone(), old.extension.slots.clone()];
            *old = material(&shared.cloth, kind, &fit, shared.scale, &settings, bound);
        }
    }
    for (entity, mut hung, aabb) in &mut hung {
        let now = hung.shared.as_ref().and_then(|shared| {
            let kind = library.0.get(&shared.cloth.kind)?;
            let fit = sheet(&shared.cloth, kind)?;
            Some((bounds(kind, &fit, shared.scale, &settings), near::touched_at(kind, &fit)))
        });
        match (now, aabb) {
            (Some((now, touched_at)), Some(mut aabb)) => {
                aabb.set_if_neq(now);
                hung.touched_at = touched_at;
            }
            _ => {
                commands.entity(entity).try_remove::<Hung>();
            }
        }
    }
}

/// `cloth.enabled` went off: nothing is left of any cloth but the wish to hang.
pub(crate) fn take_down(mut commands: Commands, mut drawn: ResMut<Drawn>, mut near: ResMut<NearCloths>, hung: Query<Entity, With<Hung>>) {
    for entity in &hung {
        commands.entity(entity).try_remove::<Parts>();
    }
    *drawn = Drawn::default();
    *near = NearCloths::default();
}

/// The component was taken away.
pub(crate) fn unhang(gone: On<Remove<Cloth>>, mut commands: Commands) {
    commands.entity(gone.entity).try_remove::<Parts>();
}
