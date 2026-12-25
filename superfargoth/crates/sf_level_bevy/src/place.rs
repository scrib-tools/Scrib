//! A level in the world: each object's mesh (a metre grid in its colour), its collider, a door's leaf, a dynamic prop's
//! body, and its land with its rocks, all under the root of the level's worldspace. [`LevelHost`] builds them and says what
//! each object became ([`PlacedObject`]); what a host's own records or crates ask of an object it adds from that list.
//!
//! Drawing needs the mesh, material and image assets; without one of them (a run without a window) the objects stand there
//! undrawn. Without physics nothing has a body, and a prop stands still.
//!
//! The entities go with the worldspace's root. The bodies of what does not move stand in no cell, so [`take_down`] removes them.

use bevy_app::App;
use bevy_asset::{Assets, Handle, RenderAssetUsages};
use bevy_camera::visibility::RenderLayers;
use bevy_color::Color;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_image::{Image, ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy_mesh::{Indices, Mesh, Mesh3d, PrimitiveTopology};
use bevy_pbr::{MeshMaterial3d, StandardMaterial, SurfaceGrowthReceiver};
use bevy_render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use glam::{Quat, Vec3};
use sf_controller::{CollisionMesh, SurfaceId, SurfaceNames};
use sf_controller_bevy::Surfaces;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::{DoorBodies, DoorBody, DoorPivot, InteractionData, Mover, Movers, Resolved};
use sf_level::{Land, LandDraw, Level, Material, MeshData, Object, Shape};
use sf_physics::{BodyDesc, BodyId, BodyKind, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::{Physics, PhysicsBody, PhysicsStreaming};
use sf_world::{PlacementId, WorldspaceId};
use sf_world_bevy::{WorldspaceRegistry, to_grid};

use crate::points::{Point, points};

/// Labels a level primitive.
#[derive(Component)]
pub struct LevelObject;

/// A level prop (a dynamic body). `interact`: the def the object names; the index reads it from the level ([`crate::points`]),
/// not from here.
#[derive(Component)]
pub struct LevelProp {
    pub interact: Option<String>,
}

/// Which of the level's objects this entity is, and its body: for whoever changes a standing level.
#[derive(Component, Clone, Debug)]
pub struct LevelPart {
    pub index: usize,
    pub worldspace: WorldspaceId,
    pub body: Option<BodyId>,
}

/// The bodies that stand in no cell, so nothing else takes them out: each object that is not a prop, and the land.
#[derive(Resource, Debug, Default)]
pub struct FixedBodies(Vec<(WorldspaceId, BodyId)>);

/// What an object became.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlacedAs {
    /// It stays where it is.
    Still,
    /// A dynamic body.
    Prop,
    /// It turns with its door.
    Door,
    /// Its def may move it.
    Mover,
}

/// One object of the level in the world.
#[derive(Clone, Debug)]
pub struct PlacedObject {
    /// Which of the level's objects.
    pub index: usize,
    pub entity: Entity,
    pub name: String,
    pub kind: PlacedAs,
    pub triangles: usize,
    /// The def it names, as the interaction index has it.
    pub point: Option<Point>,
    pub body: Option<BodyId>,
}

/// Builds levels in their worldspaces (module docs).
#[derive(SystemParam)]
pub struct LevelHost<'w, 's> {
    pub commands: Commands<'w, 's>,
    pub registry: ResMut<'w, WorldspaceRegistry>,
    meshes: Option<ResMut<'w, Assets<Mesh>>>,
    materials: Option<ResMut<'w, Assets<StandardMaterial>>>,
    images: Option<ResMut<'w, Assets<Image>>>,
    physics: Option<ResMut<'w, Physics>>,
    surfaces: Option<ResMut<'w, Surfaces>>,
    interaction: Option<ResMut<'w, InteractionData>>,
    doors: Option<ResMut<'w, DoorBodies>>,
    movers: Option<ResMut<'w, Movers>>,
    streamed: Option<ResMut<'w, PhysicsStreaming>>,
}

/// Which placement the loose object `index` of the level in `ws` is, when no hook says so: what sticks in it rides that.
#[must_use]
pub fn prop_id(ws: &WorldspaceId, index: usize) -> PlacementId {
    PlacementId::from_key("level", format!("{ws}/prop/{index}").as_bytes())
}

/// What drawing takes: the assets, the grid and one material for each colour.
struct Paint<'a> {
    meshes: &'a mut Assets<Mesh>,
    materials: &'a mut Assets<StandardMaterial>,
    grid: Handle<Image>,
    palette: Vec<(Material, Handle<StandardMaterial>)>,
}

impl<'a> Paint<'a> {
    fn new(meshes: Option<&'a mut Assets<Mesh>>, materials: Option<&'a mut Assets<StandardMaterial>>, images: Option<&'a mut Assets<Image>>) -> Option<Self> {
        let (meshes, materials, images) = (meshes?, materials?, images?);
        Some(Self { meshes, materials, grid: images.add(grid_image()), palette: Vec::new() })
    }

    fn draw(&mut self, data: &MeshData, colour: Material) -> (Mesh3d, MeshMaterial3d<StandardMaterial>) {
        (Mesh3d(self.meshes.add(render_mesh(data))), MeshMaterial3d(paint(&mut self.palette, colour, &self.grid, self.materials)))
    }
}

/// Moves a mesh's points down, so it sits about its body's center.
fn lower(positions: &mut [[f32; 3]], by_m: f32) {
    for p in positions {
        p[1] -= by_m;
    }
}

impl LevelHost<'_, '_> {
    /// Every object of `level`, in the worldspace `ws`; in the level's order.
    pub fn place(&mut self, level: &Level, ws: &WorldspaceId) -> Vec<PlacedObject> {
        let mut hooks = points(level).into_iter().peekable();
        self.stand(level.objects.iter().enumerate().map(|(index, object)| (index, object, hooks.next_if(|p| p.index == index))), ws)
    }

    /// Object number `index` of a level that stands in `ws`, alone: a new one, or one changed whose old entity and body are
    /// gone. None for an object that names an interaction def: its point is indexed with the whole level.
    pub fn place_one(&mut self, index: usize, object: &Object, ws: &WorldspaceId) -> Option<PlacedObject> {
        if object.interact.is_some() {
            return None;
        }
        self.stand(std::iter::once((index, object, None)), ws).pop()
    }

    /// Builds `objects`, each with its number and its interaction point.
    fn stand<'o>(&mut self, objects: impl Iterator<Item = (usize, &'o Object, Option<Point>)>, ws: &WorldspaceId) -> Vec<PlacedObject> {
        let entry = self.registry.ensure(&mut self.commands, ws);
        let mut brush = Paint::new(self.meshes.as_deref_mut(), self.materials.as_deref_mut(), self.images.as_deref_mut());
        let mut unnamed = Surfaces::default();
        let names = &mut self.surfaces.as_deref_mut().unwrap_or(&mut unnamed).0;
        let (mut placed, mut fixed) = (Vec::with_capacity(objects.size_hint().0), Vec::new());
        for (index, object, point) in objects {
            let mut data = object.mesh();
            let triangles = data.indices.len() / 3;
            let at = WorldPos::from_f64(object.at.as_dvec3());
            let (cell, mut transform) = to_grid(at);
            transform.rotation = object.rotation();
            let name = object.name.clone().unwrap_or_else(|| format!("level object {index}"));
            // A prop: a dynamic box body about its center (the mesh shifts down
            // to match); `PhysicsBody` writes its pose back to the entity.
            if let (Some(mass), Shape::Box { size }, Some(physics)) = (object.dynamic, &object.shape, self.physics.as_deref_mut()) {
                let center = at.offset(Vec3::Y * 0.5 * size.y);
                lower(&mut data.positions, 0.5 * size.y);
                let pose = WorldTransform { pos: center, rotation: object.rotation(), scale: Vec3::ONE };
                let desc = BodyDesc::new(BodyKind::Dynamic { asleep: false }, pose, ShapeRef::Box(*size * 0.5), Layer::PROP);
                let id = physics.insert(ws, &BodyDesc { mass: Some(mass), ..desc }.with_surface(surface_of(object, names)));
                if let Some(streamed) = self.streamed.as_deref_mut() {
                    streamed.insert_placed(ws, point.as_ref().map_or_else(|| prop_id(ws, index), |p| p.placement), id);
                }
                let (cell, mut transform) = to_grid(center);
                transform.rotation = object.rotation();
                let mut spawned = self.commands.spawn((
                    Name::new(name.clone()),
                    LevelObject,
                    LevelProp { interact: object.interact.clone() },
                    cell,
                    transform,
                    RenderLayers::layer(entry.layer),
                    ChildOf(entry.root),
                    PhysicsBody { worldspace: ws.clone(), id },
                    LevelPart { index, worldspace: ws.clone(), body: Some(id) },
                ));
                if let Some(brush) = &mut brush {
                    spawned.insert(brush.draw(&data, object.material));
                }
                placed.push(PlacedObject { index, entity: spawned.id(), name, kind: PlacedAs::Prop, triangles, point, body: Some(id) });
                continue;
            }
            let pose = WorldTransform { pos: at, rotation: object.rotation(), scale: Vec3::ONE };
            // One whose def is a door's: its body and its mesh follow the leaf (`sf_interaction_bevy::door_body`).
            let swings = point.as_ref().filter(|p| self.interaction.as_deref_mut().is_some_and(|data| is_door(data, p)));
            let mut body = None;
            let mut leaf = swings.map(|_| DoorBody::streamed(ws.clone(), pose));
            if object.collide
                && let Some(physics) = self.physics.as_deref_mut()
            {
                let mesh = collision(object, &data, names);
                if let Some(shape) = MeshShape::new(&mesh) {
                    let kind = if leaf.is_some() { BodyKind::Kinematic } else { BodyKind::Fixed };
                    let id = physics.insert(ws, &BodyDesc::new(kind, pose, ShapeRef::Mesh(shape), Layer::STATIC));
                    if let Some(leaf) = &mut leaf {
                        *leaf = DoorBody::owned(ws.clone(), pose, id);
                    }
                    if let (Some(point), Some(streamed)) = (&point, self.streamed.as_deref_mut()) {
                        streamed.insert_placed(ws, point.placement, id);
                    }
                    body = Some(id);
                    fixed.push((ws.clone(), id));
                }
            }
            let part = LevelPart { index, worldspace: ws.clone(), body };
            let mut spawned = self.commands.spawn((Name::new(name.clone()), LevelObject, part, cell, transform, RenderLayers::layer(entry.layer), ChildOf(entry.root)));
            if let Some(brush) = &mut brush {
                spawned.insert(brush.draw(&data, object.material));
            }
            let kind = if let (Some(p), Some(leaf), Some(doors)) = (swings, leaf, self.doors.as_deref_mut()) {
                doors.insert(p.placement, leaf);
                let origin = at.offset(-transform.translation);
                spawned.insert(DoorPivot { worldspace: ws.clone(), id: p.placement, origin, doorway: middle(&data) });
                PlacedAs::Door
            } else if let (Some(p), Some(movers)) = (&point, self.movers.as_deref_mut()) {
                // One with a def: it moves as its record says (`sf_interaction_bevy::motion`), now or after a live reload.
                let mover = Mover::new(spawned.id(), transform);
                movers.insert(p.placement, if let Some(id) = body { mover.with_body(ws.clone(), pose, id) } else { mover });
                PlacedAs::Mover
            } else {
                spawned.insert(SurfaceGrowthReceiver);
                PlacedAs::Still
            };
            placed.push(PlacedObject { index, entity: spawned.id(), name, kind, triangles, point, body });
        }
        self.keep(fixed);
        placed
    }

    /// The greybox ground and rocks of `level`'s land, in the worldspace `ws`, with their colliders; an entity for each of its
    /// [`pieces`]. None for a level without a land, or one whose land is terrain (`LandDraw::Terrain`): that is its host's.
    pub fn place_land(&mut self, level: &Level, ws: &WorldspaceId) -> Vec<Entity> {
        let Some(land) = level.land.as_ref().filter(|_| level.land_draw == LandDraw::Mesh) else { return Vec::new() };
        let entry = self.registry.ensure(&mut self.commands, ws);
        let mut brush = Paint::new(self.meshes.as_deref_mut(), self.materials.as_deref_mut(), self.images.as_deref_mut());
        let (cell, transform) = to_grid(WorldPos::ORIGIN);
        let (mut entities, mut fixed) = (Vec::with_capacity(land.rocks.len() + 1), Vec::new());
        for (name, colour, data) in pieces(land) {
            if let Some(physics) = self.physics.as_deref_mut() {
                let mesh = CollisionMesh { positions: data.positions.clone(), triangles: data.triangles(), surfaces: vec![SurfaceId::DEFAULT; data.indices.len() / 3] };
                if let Some(shape) = MeshShape::new(&mesh) {
                    let pose = WorldTransform { pos: WorldPos::ORIGIN, rotation: Quat::IDENTITY, scale: Vec3::ONE };
                    fixed.push((ws.clone(), physics.insert(ws, &BodyDesc::fixed(pose, ShapeRef::Mesh(shape), Layer::STATIC))));
                }
            }
            let mut spawned = self.commands.spawn((Name::new(name), LevelObject, cell, transform, RenderLayers::layer(entry.layer), ChildOf(entry.root)));
            if let Some(brush) = &mut brush {
                spawned.insert((brush.draw(&data, colour), SurfaceGrowthReceiver));
            }
            entities.push(spawned.id());
        }
        self.keep(fixed);
        entities
    }

    /// Lists `bodies` for [`take_down`].
    fn keep(&mut self, bodies: Vec<(WorldspaceId, BodyId)>) {
        self.commands.queue(move |world: &mut World| world.get_resource_or_init::<FixedBodies>().0.extend(bodies));
    }
}

/// The land's pieces: the ground, then each rock, in world metres.
pub fn pieces(land: &Land) -> impl Iterator<Item = (String, Material, MeshData)> + '_ {
    std::iter::once(("land".to_owned(), land.material, land.mesh())).chain(land.rocks.iter().enumerate().map(|(i, r)| (format!("rock {i}"), land.rock_material, land.rock_mesh(r))))
}

/// Takes `body` of a standing level out of its worldspace, and off the list of [`take_down`].
pub fn remove_body(world: &mut World, ws: &WorldspaceId, body: BodyId) {
    if let Some(mut fixed) = world.get_resource_mut::<FixedBodies>() {
        fixed.0.retain(|(of, id)| (of, id) != (ws, &body));
    }
    if let Some(bodies) = world.get_resource_mut::<Physics>().as_mut().and_then(|p| p.world_mut(ws)) {
        bodies.remove(body);
    }
}

/// What [`LevelHost`] cannot do without.
pub fn add(app: &mut App) {
    app.init_resource::<WorldspaceRegistry>().init_resource::<Surfaces>();
}

/// The world is left: a level built again must not stand in its old bodies, which a player's ray would meet first.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn take_down(fixed: Option<ResMut<FixedBodies>>, physics: Option<ResMut<Physics>>) {
    let (Some(mut fixed), Some(mut physics)) = (fixed, physics) else { return };
    for (ws, id) in fixed.0.drain(..) {
        if let Some(world) = physics.world_mut(&ws) {
            world.remove(id);
        }
    }
}

/// The grid material of `colour`, one per colour of the level (`palette`).
fn paint(
    palette: &mut Vec<(Material, Handle<StandardMaterial>)>,
    colour: Material,
    grid: &Handle<Image>,
    materials: &mut Assets<StandardMaterial>,
) -> Handle<StandardMaterial> {
    if let Some((_, h)) = palette.iter().find(|(m, _)| *m == colour) {
        return h.clone();
    }
    let [r, g, b] = colour.srgb();
    let h = materials.add(StandardMaterial {
        base_color: Color::srgb(r, g, b),
        base_color_texture: (!colour.is_metal()).then(|| grid.clone()),
        perceptual_roughness: colour.roughness(),
        metallic: if colour.is_metal() { 1.0 } else { 0.0 },
        ..StandardMaterial::default()
    });
    palette.push((colour, h.clone()));
    h
}

/// Whether the def that hook object `p` names is a swing door's. Asked once, as the level is built: a def that becomes
/// one in a live reload swings after the next start.
fn is_door(data: &mut InteractionData, p: &Point) -> bool {
    matches!(data.resolve(&p.facts(), None), Resolved::Data(d) if d.def.door().is_some())
}

/// The middle of a mesh's bounds.
fn middle(data: &MeshData) -> Vec3 {
    let (low, high) = data.positions.iter().map(|p| Vec3::from(*p)).fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), p| (a.min(p), b.max(p)));
    if low.is_finite() { (low + high) * 0.5 } else { Vec3::ZERO }
}

/// The id of what `object` is made of.
fn surface_of(object: &Object, names: &mut SurfaceNames) -> SurfaceId {
    object.surface.as_deref().map_or(SurfaceId::DEFAULT, |name| names.id(name))
}

/// A static object's collision: its triangles, all of its `surface`.
pub fn collision(object: &Object, data: &MeshData, names: &mut SurfaceNames) -> CollisionMesh {
    let surface = surface_of(object, names);
    CollisionMesh { positions: data.positions.clone(), triangles: data.triangles(), surfaces: vec![surface; data.indices.len() / 3] }
}

/// `data` as a drawn mesh.
#[must_use]
pub fn render_mesh(data: &MeshData) -> Mesh {
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, data.positions.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, data.normals.clone())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, data.uvs.clone())
        .with_inserted_indices(Indices::U32(data.indices.clone()))
}

/// The prototype grid: one tile per meter (UVs are meters), a dark line on
/// the meter, a faint one on the half meter; white, so the material's colour
/// tints it. Full mip chain, so it doesn't shimmer at grazing angles.
#[must_use]
pub fn grid_image() -> Image {
    const SIZE: u32 = 128; // tunables: const (the capacity of a drawn picture, its lines are in its pixels)
    let shade = |x: u32, y: u32| -> u8 {
        let edge = |v: u32| !(2..SIZE - 2).contains(&v);
        let half = |v: u32| v.abs_diff(SIZE / 2) < 1;
        if edge(x) || edge(y) {
            150
        } else if half(x) || half(y) {
            215
        } else {
            245
        }
    };
    let mut level: Vec<u8> = (0..SIZE * SIZE).map(|i| shade(i % SIZE, i / SIZE)).collect();
    let mut data = Vec::new();
    let mut size = SIZE;
    let mut mips = 0;
    loop {
        data.extend(level.iter().flat_map(|&v| [v, v, v, 255]));
        mips += 1;
        if size == 1 {
            break;
        }
        let next = size / 2;
        level = (0..next * next)
            .map(|i| {
                let (x, y) = ((i % next) * 2, (i / next) * 2);
                let at = |dx: u32, dy: u32| u32::from(level[((y + dy) * size + x + dx) as usize]);
                u8::try_from((at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1)) / 4).unwrap_or(u8::MAX)
            })
            .collect();
        size = next;
    }
    // `Image::new` asserts one level's worth of data: fill the chain after.
    let mut image = Image::new_uninit(
        Extent3d { width: SIZE, height: SIZE, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = mips;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..ImageSamplerDescriptor::default()
    });
    image
}

#[cfg(test)]
#[path = "place_tests.rs"]
mod tests;
