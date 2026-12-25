//! Debris sets cut from the broken object and the pieces' look (interaction-adapter.md "Host fills"
//! 3, slice `IN1d2`). The shell spawns a break's pieces as bodies (`sf_interaction_bevy::debris`);
//! this module fills its [`DebrisSets`] and gives each piece a mesh.
//!
//! - **Capture** ([`capture`], `FixedUpdate`, after `DestroySystems::Release`, before
//!   `DebrisSystems::Spawn`): a released break whose crossed stage names its base's set
//!   (`mw_interaction::debris_set`) that [`DebrisSets`] lacks builds it once per base. Its bounds are
//!   the merged Bevy `Aabb`s of the placement's `LiveRoot` (an item's `ItemPivot`) subtree, each through its transform
//!   relative to the root (the root carries the pose, the visuals the scale), divided by the
//!   placement's scale: sets are in model space, so every client cuts the same set whatever
//!   instance broke first. The cut is `mw_interaction::shell_pieces` on those half extents
//!   ([`DebrisSettings`], live `mw.interact.debris.*` / `mw.interact.material.<m>.*`), offset by the
//!   bounds' centre. The subtree's first opaque `MeshMaterial3d<StandardMaterial>` (depth first) is
//!   the set's look. No `LiveRoot` or no `Aabb` yet: a cube whose half diagonal is the model's
//!   radius (`ResidentFurniture::extent`) on the placement origin, in the material's flat colour
//!   (`mw.interact.material.<m>.debris_rgb`). A break of a placement at scale != 1 is logged (its
//!   set is reused at every scale).
//! - **Round things** (`mw_interaction::round`, BG-526): a piece of prisms is a compound body of their hulls
//!   (`fit_authored`) and its mesh is built at the capture. A piece of another material than the class's (a barrel's
//!   hoops) takes that material's flat colour.
//! - **Mesh** ([`dress`], `Update`, `Added<DebrisPiece>`): a `Cuboid` mesh of the piece's box (one
//!   handle per `(set, piece)`), the set's look, `ChildOf` the `WorldspaceRoot` of the piece's body
//!   (`big_space` draws a `CellCoord` entity only under its grid) and that worldspace's content
//!   layer. The shell keeps the `Transform` (it sinks the piece when fading). Cosmetic, every
//!   client, never saved.
//!
//! The `mw_rpg_bevy` stage hook that despawns the `LiveRoot` runs after `DebrisSystems::Spawn`,
//! so the capture sees the visuals. Log: `interact: debris: <set> cut, N pieces (bounds|radius)`
//! once per set.

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::primitives::Aabb;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_ecs::system::RunSystemOnce;
use bevy_log::info;
use bevy_material::AlphaMode;
use bevy_shape::Cuboid;
use bevy_math::{Affine3A, Vec3, Vec3A};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial};
use bevy_transform::components::Transform;
use mw_interaction::{DebrisParams, Prism, ShellPiece, debris_set, shell_pieces};
use mw_scripts_bevy::LiveRoot;
use sf_interaction::Frame;
use sf_interaction_bevy::{DebrisPiece, DebrisPieceDef, DebrisSets, DebrisSystems, DestroySystems, Destroyed, Destructibles};
use sf_physics_bevy::{ItemPivot, PhysicsBody};
use sf_physics_bevy::sf_physics::ShapeRef;
use sf_physics_bevy::sf_physics::cook::{FitSettings, fit_authored};
use sf_records::RecordId;
use sf_world::PlacementId;
use sf_world_bevy::WorldspaceRoot;

use crate::{BreakablesTable, LightAnchors, ResidentFurniture};

/// The live debris cut values ([`DebrisParams`] bound from the tunables).
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct DebrisSettings(pub DebrisParams);

/// Each cut set's surface (captured or flat) and the pieces' meshes.
#[derive(Resource, Default)]
pub struct DebrisLooks {
    /// Set -> its pieces' material.
    surfaces: BTreeMap<RecordId, Handle<StandardMaterial>>,
    /// Flat materials by their sRGB bits (one per breakable material in practice).
    flat: BTreeMap<[u32; 3], Handle<StandardMaterial>>,
    /// `(set, piece)` -> its box mesh.
    meshes: BTreeMap<(RecordId, u16), Handle<Mesh>>,
    /// `(set, piece)` -> its own material, where it is not the set's.
    own: BTreeMap<(RecordId, u16), Handle<StandardMaterial>>,
}

impl DebrisLooks {
    /// `set`'s pieces' material, once it was cut.
    #[must_use]
    pub fn surface(&self, set: &RecordId) -> Option<&Handle<StandardMaterial>> {
        self.surfaces.get(set)
    }

    /// The flat material of that sRGB colour.
    fn flat(&mut self, rgb: [f32; 3], materials: &mut Assets<StandardMaterial>) -> Handle<StandardMaterial> {
        let new = || materials.add(StandardMaterial { base_color: Color::srgb(rgb[0], rgb[1], rgb[2]), ..StandardMaterial::default() });
        self.flat.entry(rgb.map(f32::to_bits)).or_insert_with(new).clone()
    }
}

/// The mesh of a piece's prisms: flat sides, every side with the whole texture, as a `Cuboid`'s.
fn prism_mesh(prisms: &[Prism]) -> Mesh {
    let (mut at, mut normals, mut uvs) = (Vec::<[f32; 3]>::new(), Vec::<[f32; 3]>::new(), Vec::<[f32; 2]>::new());
    let mut indices = Vec::<u32>::new();
    // A convex face, turned so that it looks away from the prism's middle.
    let mut face = |middle: Vec3, corners: &[(Vec3, [f32; 2])]| {
        let normal = (corners[1].0 - corners[0].0).cross(corners[2].0 - corners[0].0).normalize_or_zero();
        let outwards = normal.dot(corners[0].0 - middle) >= 0.0;
        // A few hundred corners at most.
        let first = u32::try_from(at.len()).unwrap_or(u32::MAX);
        for (p, uv) in corners {
            at.push(p.to_array());
            normals.push((if outwards { normal } else { -normal }).to_array());
            uvs.push(*uv);
        }
        for i in (1..).take(corners.len() - 2) {
            indices.extend(if outwards { [first, first + i, first + i + 1] } else { [first, first + i + 1, first + i] });
        }
    };
    for prism in prisms.iter().filter(|p| p.plan.len() > 2) {
        let n = prism.plan.len();
        let corners = prism.corners();
        let middle = corners.iter().sum::<Vec3>() / f32::from(u16::try_from(corners.len()).unwrap_or(u16::MAX));
        let (low, high) = corners.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(l, h), c| (l.min(*c), h.max(*c)));
        let size = (high - low).max(Vec3::splat(f32::EPSILON));
        for i in 0..n {
            let j = (i + 1) % n;
            face(middle, &[(corners[i], [0.0, 1.0]), (corners[j], [1.0, 1.0]), (corners[n + j], [1.0, 0.0]), (corners[n + i], [0.0, 0.0])]);
        }
        for ring in corners.chunks(n) {
            let cap: Vec<_> = ring.iter().map(|&c| (c, [(c.x - low.x) / size.x, (c.z - low.z) / size.z])).collect();
            face(middle, &cap);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
        .with_inserted_indices(Indices::U32(indices))
}

/// The body of a cut piece: its box, or the hulls of its prisms.
fn body_shape(piece: &ShellPiece) -> ShapeRef {
    let hulls: Vec<Vec<Vec3>> = piece.prisms.iter().map(Prism::corners).collect();
    fit_authored(&hulls, &FitSettings::default()).map_or(ShapeRef::Box(piece.half), |b| ShapeRef::Body(Arc::new(b)))
}

/// Where a cut set's bounds came from (the log line).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoundsFrom {
    /// The `LiveRoot` subtree's `Aabb`s.
    Bounds,
    /// The index radius (no live visuals or no `Aabb` yet).
    Radius,
}

/// A captured set's model-space box and look.
struct Capture {
    centre: Vec3,
    half: Vec3,
    surface: Option<Handle<StandardMaterial>>,
    from: BoundsFrom,
}

type FloatDef = sf_tunables_bevy::Def<f32>;
type RgbDef = sf_tunables_bevy::Def<[f32; 3]>;
/// The [`DebrisParams`] field a float tunable sets.
type FloatOf = fn(&mut DebrisParams) -> &mut f32;
/// The [`DebrisParams`] colour a float3 tunable sets.
type RgbOf = fn(&mut DebrisParams) -> &mut [f32; 3];

/// Binds the debris tunables into [`DebrisSettings`] and adds [`capture`] and [`dress`] (module
/// docs). `crate::add_with_defs` calls it.
pub fn add(app: &mut App) {
    use mw_interaction::tunables as t;
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<DebrisSettings>().init_resource::<DebrisLooks>();
    let _ = app.add_tunable(&t::DEBRIS_PIECES_MAX).bind_resource(|s: &mut DebrisSettings, v| s.0.pieces_max = v);
    let floats: [(&FloatDef, FloatOf); 12] = [
        (&t::DEBRIS_PIECE_M, |p| &mut p.piece_m),
        (&t::DEBRIS_GAP_M, |p| &mut p.gap_m),
        (&t::MATERIAL_WOOD_WALL_M, |p| &mut p.wood.wall_m),
        (&t::MATERIAL_CLAY_WALL_M, |p| &mut p.clay.wall_m),
        (&t::MATERIAL_GLASS_WALL_M, |p| &mut p.glass.wall_m),
        (&t::MATERIAL_CLOTH_WALL_M, |p| &mut p.cloth.wall_m),
        (&t::MATERIAL_METAL_WALL_M, |p| &mut p.metal.wall_m),
        (&t::MATERIAL_WOOD_DENSITY, |p| &mut p.wood.density_kg_m3),
        (&t::MATERIAL_CLAY_DENSITY, |p| &mut p.clay.density_kg_m3),
        (&t::MATERIAL_GLASS_DENSITY, |p| &mut p.glass.density_kg_m3),
        (&t::MATERIAL_CLOTH_DENSITY, |p| &mut p.cloth.density_kg_m3),
        (&t::MATERIAL_METAL_DENSITY, |p| &mut p.metal.density_kg_m3),
    ];
    for (def, field) in floats {
        let _ = app.add_tunable(def).bind_resource(move |s: &mut DebrisSettings, v| *field(&mut s.0) = v);
    }
    let colours: [(&RgbDef, RgbOf); 5] = [
        (&t::MATERIAL_WOOD_DEBRIS_RGB, |p| &mut p.wood.rgb),
        (&t::MATERIAL_CLAY_DEBRIS_RGB, |p| &mut p.clay.rgb),
        (&t::MATERIAL_GLASS_DEBRIS_RGB, |p| &mut p.glass.rgb),
        (&t::MATERIAL_CLOTH_DEBRIS_RGB, |p| &mut p.cloth.rgb),
        (&t::MATERIAL_METAL_DEBRIS_RGB, |p| &mut p.metal.rgb),
    ];
    for (def, field) in colours {
        let _ = app.add_tunable(def).bind_resource(move |s: &mut DebrisSettings, v| *field(&mut s.0) = v);
    }
    app.add_systems(FixedUpdate, capture.after(DestroySystems::Release).before(DebrisSystems::Spawn))
        .add_systems(Update, dress);
}

/// The 8 corners of `aabb` through `to_root`, folded into `(min, max)`.
fn fold_corners(aabb: &Aabb, to_root: Affine3A, bounds: &mut Option<(Vec3A, Vec3A)>) {
    for i in 0..8u8 {
        let sign = Vec3A::new(
            if i & 1 == 0 { -1.0 } else { 1.0 },
            if i & 2 == 0 { -1.0 } else { 1.0 },
            if i & 4 == 0 { -1.0 } else { 1.0 },
        );
        let p = to_root.transform_point3a(aabb.center + aabb.half_extents * sign);
        *bounds = Some(bounds.map_or((p, p), |(lo, hi)| (lo.min(p), hi.max(p))));
    }
}

type Visual<'a> = (
    &'a Transform,
    Option<&'a Aabb>,
    Option<&'a MeshMaterial3d<StandardMaterial>>,
    Option<&'a Children>,
);

/// What a placement's visuals hang under: a container's or a static's [`LiveRoot`], an item's [`ItemPivot`] (a pot, a cup:
/// without it they left no pieces, BG-527). Both carry the pose, the visuals below them the scale.
type Roots<'w, 's> = Query<'w, 's, (Entity, Option<&'static LiveRoot>, Option<&'static ItemPivot>), Or<(With<LiveRoot>, With<ItemPivot>)>>;

/// The visuals of each of `ids` as a box: what they hang under, its middle and half size in that one's space. A light's hang under its
/// [`LightAnchor`]. `None`: nothing spawned, or not measured yet.
#[must_use]
pub fn live_boxes(world: &mut World, ids: &[PlacementId]) -> Vec<Option<(Entity, Vec3, Vec3)>> {
    let read = |In(ids): In<Vec<PlacementId>>, roots: Roots, anchors: Res<LightAnchors>, visuals: Query<Visual<'_>>| -> Vec<_> {
        let of = |id: &PlacementId| {
            let root = roots.iter().find(|(_, live, item)| live.is_some_and(|r| r.0 == *id) || item.is_some_and(|i| i.id == *id)).map(|(e, ..)| e);
            let root = root.or_else(|| anchors.get(*id))?;
            let (lo, hi) = bounds_under(root, &visuals)?;
            Some((root, Vec3::from(lo + hi) * 0.5, Vec3::from(hi - lo) * 0.5))
        };
        ids.iter().map(of).collect()
    };
    world.run_system_once_with(read, ids.to_vec()).unwrap_or_else(|_| vec![None; ids.len()])
}

/// The bounds of what hangs under `root`, in its frame.
fn bounds_under(root: Entity, visuals: &Query<Visual<'_>>) -> Option<(Vec3A, Vec3A)> {
    let below = |e: Entity| visuals.get(e).ok().and_then(|v| v.3).map(|c| c.iter().collect::<Vec<Entity>>()).unwrap_or_default();
    let mut bounds = None;
    let mut stack: Vec<(Entity, Affine3A)> = below(root).into_iter().map(|e| (e, Affine3A::IDENTITY)).collect();
    while let Some((e, parent)) = stack.pop() {
        let Ok((t, aabb, ..)) = visuals.get(e) else { continue };
        let to_root = parent * t.compute_affine();
        if let Some(aabb) = aabb {
            fold_corners(aabb, to_root, &mut bounds);
        }
        stack.extend(below(e).into_iter().map(|c| (c, to_root)));
    }
    bounds
}

/// The bounds (in the root's frame) and first opaque surface of every root of `placement`.
fn live_bounds(
    placement: PlacementId,
    roots: &Roots,
    visuals: &Query<Visual<'_>>,
    materials: Option<&Assets<StandardMaterial>>,
) -> (Option<(Vec3A, Vec3A)>, Option<Handle<StandardMaterial>>) {
    let mut bounds = None;
    let mut surface = None;
    let opaque = |h: &MeshMaterial3d<StandardMaterial>| {
        materials.and_then(|m| m.get(&h.0)).is_some_and(|m| matches!(m.alpha_mode, AlphaMode::Opaque))
    };
    for (root, ..) in roots.iter().filter(|(_, live, item)| live.is_some_and(|r| r.0 == placement) || item.is_some_and(|i| i.id == placement)) {
        // Depth first from the root's children, each with its transform relative to the root.
        let mut stack: Vec<(Entity, Affine3A)> = Vec::new();
        let push_children = |stack: &mut Vec<(Entity, Affine3A)>, children: Option<&Children>, to_root: Affine3A| {
            // Reversed, so the first child pops first.
            for &c in children.map(|c| &**c).unwrap_or_default().iter().rev() {
                stack.push((c, to_root));
            }
        };
        push_children(&mut stack, visuals.get(root).ok().and_then(|v| v.3), Affine3A::IDENTITY);
        while let Some((e, parent)) = stack.pop() {
            let Ok((t, aabb, material, children)) = visuals.get(e) else { continue };
            let to_root = parent * t.compute_affine();
            if let Some(aabb) = aabb {
                fold_corners(aabb, to_root, &mut bounds);
            }
            if surface.is_none() && material.is_some_and(opaque) {
                surface = material.map(|m| m.0.clone());
            }
            push_children(&mut stack, children, to_root);
        }
    }
    (bounds, surface)
}

/// Fills the missing set of each released break (module docs, "Capture").
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn capture(
    mut breaks: MessageReader<Destroyed>,
    registry: Res<Destructibles>,
    table: Option<Res<BreakablesTable>>,
    resident: Option<Res<ResidentFurniture>>,
    settings: Res<DebrisSettings>,
    mut sets: ResMut<DebrisSets>,
    mut looks: ResMut<DebrisLooks>,
    mut materials: Option<ResMut<Assets<StandardMaterial>>>,
    mut meshes: Option<ResMut<Assets<Mesh>>>,
    roots: Roots,
    visuals: Query<Visual<'_>>,
) {
    for Destroyed(b) in breaks.read() {
        let Some(d) = registry.get(b.placement) else { continue };
        let base = d.def.id.clone();
        let set = debris_set(&base);
        let names = d.destructible().and_then(|def| def.stages.get(usize::from(b.stage))).is_some_and(|s| s.debris.contains(&set));
        if !names || sets.get(&set).is_some() {
            continue;
        }
        let Some(cut) = table.as_ref().and_then(|t| t.get(&base)).map(|b| b.class.pieces) else { continue };
        let extent = resident.as_ref().and_then(|r| r.extent(b.placement));
        let scale = extent.map_or(1.0, |e| e.scale);
        let (bounds, surface) = live_bounds(b.placement, &roots, &visuals, materials.as_deref());
        let capture = if let Some((lo, hi)) = bounds.filter(|_| scale > 0.0) {
            let (lo, hi) = (Vec3::from(lo) / scale, Vec3::from(hi) / scale);
            Capture { centre: (lo + hi) * 0.5, half: (hi - lo) * 0.5, surface, from: BoundsFrom::Bounds }
        } else {
            let Some(radius) = extent.map(|e| e.radius_m).filter(|r| *r > 0.0) else {
                info!("interact: debris: {} not cut: no visuals and no size known", set.as_str());
                continue;
            };
            Capture { centre: Vec3::ZERO, half: Vec3::splat(radius / 3f32.sqrt()), surface: None, from: BoundsFrom::Radius }
        };
        if (scale - 1.0).abs() > f32::EPSILON {
            info!("interact: debris: {} cut from a placement at scale {scale} (the set is reused at every scale)", set.as_str());
        }
        let cut_pieces = shell_pieces(capture.half, cut, &settings.0);
        for (n, piece) in (0u16..).zip(&cut_pieces) {
            if let Some(meshes) = meshes.as_deref_mut().filter(|_| !piece.prisms.is_empty()) {
                looks.meshes.insert((set.clone(), n), meshes.add(prism_mesh(&piece.prisms)));
            }
            if let Some(materials) = materials.as_deref_mut().filter(|_| piece.of != cut.of) {
                let flat = looks.flat(settings.0.material(piece.of).rgb, materials);
                looks.own.insert((set.clone(), n), flat);
            }
        }
        let pieces: Vec<DebrisPieceDef> = cut_pieces
            .into_iter()
            .map(|p| DebrisPieceDef {
                shape: body_shape(&p),
                local: Frame { translation: capture.centre + p.local, ..Frame::default() },
                mass: p.mass,
            })
            .collect();
        info!("interact: debris: {} cut, {} pieces ({:?})", set.as_str(), pieces.len(), capture.from);
        let surface = capture.surface.or_else(|| {
            let rgb = settings.0.material(cut.of).rgb;
            Some(looks.flat(rgb, materials.as_deref_mut()?))
        });
        if let Some(surface) = surface {
            looks.surfaces.insert(set.clone(), surface);
        }
        sets.insert(set, pieces);
    }
}

/// Gives each new piece its mesh, look, worldspace parent and layer (module docs, "Mesh").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn dress(
    mut commands: Commands,
    sets: Res<DebrisSets>,
    mut looks: ResMut<DebrisLooks>,
    meshes: Option<ResMut<Assets<Mesh>>>,
    roots: Query<(Entity, &WorldspaceRoot)>,
    new: Query<(Entity, &DebrisPiece, &PhysicsBody), Added<DebrisPiece>>,
) {
    let Some(mut meshes) = meshes else { return };
    for (e, piece, body) in &new {
        let key = (piece.set.clone(), piece.piece);
        let Some(surface) = looks.own.get(&key).or_else(|| looks.surfaces.get(&piece.set)).cloned() else { continue };
        let mesh = match (looks.meshes.get(&key), sets.get(&piece.set).and_then(|s| s.get(usize::from(piece.piece))).map(|d| &d.shape)) {
            (Some(mesh), _) => mesh.clone(),
            (None, Some(ShapeRef::Box(half))) => {
                let mesh = meshes.add(Cuboid::from_size(*half * 2.0));
                looks.meshes.insert(key, mesh.clone());
                mesh
            }
            _ => continue,
        };
        let mut piece_entity = commands.entity(e);
        piece_entity.insert((Mesh3d(mesh), MeshMaterial3d(surface)));
        if let Some((root, ws)) = roots.iter().find(|(_, r)| r.id == body.worldspace) {
            piece_entity.insert((ChildOf(root), ws.layers().content()));
        }
    }
}

