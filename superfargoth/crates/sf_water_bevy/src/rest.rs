//! Rest bodies as an input of the water level map (`water-seams.md` J4): solved networks ([`NetworkRest`])
//! and guide bodies ([`ShapeRest`]) written into the map's texels as rest water (level, ground, weight 1,
//! mesh share, flow, sea share 0) with one texel of dilation past their shore. The main world fills
//! [`RestBodies`] (the game's `WaterNetworks` puts each solved network there); the render world extracts the
//! snapshot, packs it into storage buffers once per revision and registers the `"rest"` input of the map
//! (priority 10: after the sea default, below the shore window's 100). The shader is `shaders/rest_level_map.wesl`.
//! A body may also carry its sloping water's [`RestLevels`] for the SSPR mirror plane (J5), which do not enter
//! the raster. A body drawn by its own mesh ([`RestBody::drawn`], `water-seams.md` J5 amended) is in the map all the
//! same: its texels carry mesh share 1 in channel A's fourth value, which the clipmap and the body's mesh both read
//! (`water_common.wesl` `map_owner`) to give each pixel one owner.

use std::sync::{Arc, Mutex};

use bevy_app::App;
use bevy_asset::load_embedded_asset;
use bevy_ecs::prelude::*;
use bevy_math::{Vec3, Vec4};
use bevy_render::render_resource::binding_types::{sampler, storage_buffer_read_only_sized, texture_2d, texture_storage_2d_array, uniform_buffer};
use bevy_render::render_resource::encase::UniformBuffer;
use bevy_render::render_resource::{
    BindGroupLayoutDescriptor, BindGroupLayoutEntries, BindingResource, BufferInitDescriptor, BufferUsages, SamplerBindingType, ShaderStages, ShaderType,
    StorageTextureAccess, TextureFormat, TextureSampleType,
};
use bevy_render::{Extract, ExtractSchedule, RenderApp};
use sf_water::level_map::{Axis, Strip};
use sf_water::{NetworkRest, ShapeKind, ShapeRest, WaterLevels};
use wgpu::util::DeviceExt as _;

use crate::level_map::{add_level_map_input, LevelMapFrame, LevelMapInput, LevelMapPrepare, LevelMapRefresh, LevelMapStrip, LevelMapUniform, LevelMapWork, strip_dispatch};
use crate::WaterParams;

/// The source of a rest body's water (`water-seams.md` J4).
#[derive(Clone, Debug)]
pub enum RestBodySource {
    /// A solved network (`sf_water::Network`) flattened: exact `Network::sample` on the GPU.
    Network(NetworkRest),
    /// A guide body's polygon or ribbon (`sf_water::ShapeRest`).
    Shape(ShapeRest),
}

/// A rest body's sloping water for the SSPR mirror plane (`water-river-flow.md` RF-6 "Tiles and the
/// mirror", `water-seams.md` J5): its levels around `origin`, a world position (XZ the mesh origin,
/// Y 0; the levels carry absolute world Y). `drive` shifts the origin into render space under the
/// floating origin and hands the levels to `sf_water::mirror_plane`, as it does for shown sloping meshes.
#[derive(Clone, Debug)]
pub struct RestLevels {
    pub levels: Arc<WaterLevels>,
    pub origin: Vec3,
}

/// One rest body of a worldspace: its map tile slot id, priority and source.
#[derive(Clone, Debug)]
pub struct RestBody {
    pub id: String,
    pub priority: i32,
    pub source: RestBodySource,
    /// Sloping water's levels for the mirror plane (`None`: level water). Not part of the map raster.
    pub levels: Option<RestLevels>,
    /// Drawn by its own mesh (`water.network.draw` = `mesh`): its texels carry mesh share 1, so the clipmap leaves
    /// them to the mesh and the mesh keeps them (`map_owner`). `false`: the clipmap draws it from the map.
    pub drawn: bool,
}

impl RestBody {
    /// Networks answer before guide bodies in the CPU query (`WorldspaceWater::sample`), so they raster first.
    #[must_use]
    pub fn is_network(&self) -> bool {
        matches!(self.source, RestBodySource::Network(_))
    }
}

/// The rest bodies in render order: networks first, then priority (high first), then id.
#[derive(Clone, Debug, Default)]
pub struct RestSnapshot {
    pub bodies: Vec<RestBody>,
}

/// Main-world resource: the rest bodies the water level map's `"rest"` input rasters (J4). Cheap to extract
/// (one `Arc` clone); a change bumps the revision, which refreshes the map whole so a removed body leaves
/// no texels behind.
#[derive(Resource, Clone, Default)]
pub struct RestBodies {
    snapshot: Arc<RestSnapshot>,
    revision: u64,
}

impl RestBodies {
    /// Adds or replaces the body `id`.
    pub fn set(&mut self, id: &str, priority: i32, source: RestBodySource) {
        let mut bodies = self.snapshot.bodies.clone();
        let mut body = RestBody { id: id.to_string(), priority, source, levels: None, drawn: false };
        if let Some(slot) = bodies.iter_mut().find(|b| b.id == id) {
            body.drawn = slot.drawn;
            *slot = body;
        } else {
            bodies.push(body);
        }
        bodies.sort_by(|a, b| {
            (!a.is_network(), std::cmp::Reverse(a.priority), a.id.as_str())
                .cmp(&(!b.is_network(), std::cmp::Reverse(b.priority), b.id.as_str()))
        });
        self.snapshot = Arc::new(RestSnapshot { bodies });
        self.revision += 1;
    }

    /// Sets (or clears) the sloping-water levels of the body `id` for the mirror plane. The map's raster
    /// reads only the source, so the revision does not move; a body that is not there is ignored.
    pub fn set_levels(&mut self, id: &str, levels: Option<RestLevels>) {
        if !self.snapshot.bodies.iter().any(|b| b.id == id) {
            return;
        }
        let bodies = self
            .snapshot
            .bodies
            .iter()
            .cloned()
            .map(|mut b| {
                if b.id == id {
                    b.levels.clone_from(&levels);
                }
                b
            })
            .collect();
        self.snapshot = Arc::new(RestSnapshot { bodies });
    }

    /// Sets who draws the body `id`: its own mesh (`true`) or the clipmap from the map. The raster writes the
    /// mesh share, so a change moves the revision; a body that is not there is ignored.
    pub fn set_drawn(&mut self, id: &str, drawn: bool) {
        if !self.snapshot.bodies.iter().any(|b| b.id == id && b.drawn != drawn) {
            return;
        }
        let bodies = self.snapshot.bodies.iter().cloned().map(|mut b| {
            if b.id == id {
                b.drawn = drawn;
            }
            b
        });
        self.snapshot = Arc::new(RestSnapshot { bodies: bodies.collect() });
        self.revision += 1;
    }

    /// Removes the body `id` if it is there.
    pub fn remove(&mut self, id: &str) {
        if !self.snapshot.bodies.iter().any(|b| b.id == id) {
            return;
        }
        let bodies = self.snapshot.bodies.iter().filter(|b| b.id != id).cloned().collect();
        self.snapshot = Arc::new(RestSnapshot { bodies });
        self.revision += 1;
    }

    /// Removes every body.
    pub fn clear(&mut self) {
        if self.snapshot.bodies.is_empty() {
            return;
        }
        self.snapshot = Arc::new(RestSnapshot::default());
        self.revision += 1;
    }

    /// The bodies in render order.
    #[must_use]
    pub fn bodies(&self) -> &[RestBody] {
        &self.snapshot.bodies
    }

    /// The snapshot (cheap to clone).
    #[must_use]
    pub fn snapshot(&self) -> Arc<RestSnapshot> {
        self.snapshot.clone()
    }

    /// Bumped on every change.
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// The input's uniform (`RestUniform` in `rest_level_map.wesl`; 32 B).
#[derive(Clone, Copy, Debug, PartialEq, ShaderType)]
pub(crate) struct RestUniform {
    /// World offset of render space: `(origin_cell.x, origin_cell.y, origin_cell.z) * GRID_CELL`, 0.
    pub origin: Vec4,
    /// Bodies this dispatch rasters.
    pub count: u32,
    pub pad0: u32,
    pub pad1: u32,
    pub pad2: u32,
}

/// The rest bodies packed into storage buffers (`RestBody` 96 B per body, 32 B per network cell, 16 B per slot).
pub(crate) struct RestGpu {
    pub(crate) revision: u64,
    pub(crate) count: u32,
    /// Each body's world XZ box (min x, min z, max x, max z), for skipping strips no body touches.
    pub(crate) boxes: Vec<[f64; 4]>,
    pub(crate) bodies: wgpu::Buffer,
    pub(crate) cells: wgpu::Buffer,
    pub(crate) slots: wgpu::Buffer,
    pub(crate) cuts: wgpu::Buffer,
    pub(crate) shape: wgpu::Buffer,
    pub(crate) rings: wgpu::Buffer,
}

fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_i32(out: &mut Vec<u8>, v: i32) {
    out.extend_from_slice(&v.to_le_bytes());
}

#[allow(clippy::too_many_lines, clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub(crate) fn build_gpu(device: &wgpu::Device, bodies: &[RestBody], revision: u64) -> Option<RestGpu> {
    let (mut body_bytes, mut cells, mut slots, mut cuts, mut shape, mut rings) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut count = 0_u32;
    let mut boxes = Vec::new();
    for body in bodies {
        let Some((lo, hi)) = (match &body.source {
            RestBodySource::Network(n) => n.bounds,
            RestBodySource::Shape(s) => s.bounds,
        }) else {
            continue;
        };
        #[allow(clippy::cast_precision_loss)]
        let index = count as f32;
        count += 1;
        let grid: [f32; 4];
        let mut info = [0.0_f32; 4];
        info[2] = index;
        // The mesh share of the body's texels (`rest_level_map.wesl` `rest_write`, `water_common.wesl` `map_owner`).
        info[3] = f32::from(u8::from(body.drawn));
        let mut ranges = [0_u32; 4];
        let cut_range: [u32; 4];
        let mut ring_range = [0_u32; 4];
        match &body.source {
            RestBodySource::Network(n) => {
                let slots_base = (slots.len() / 16) as u32;
                for s in &n.slots {
                    for &v in s {
                        push_u32(&mut slots, v);
                    }
                }
                let cells_base = (cells.len() / 32) as u32;
                for c in &n.cells {
                    for &v in c {
                        push_f32(&mut cells, v);
                    }
                }
                let cuts_base = (cuts.len() / 16) as u32;
                for c in &n.cuts {
                    for &v in c {
                        push_i32(&mut cuts, v);
                    }
                }
                #[allow(clippy::cast_precision_loss)]
                {
                    grid = [n.cell, n.levels as f32, n.film, 0.0];
                }
                ranges = [slots_base, n.slot_mask, cells_base, n.cells.len() as u32];
                cut_range = [cuts_base, n.cuts.len() as u32, 0, 0];
            }
            RestBodySource::Shape(s) => {
                let shape_base = (shape.len() / 16) as u32;
                let mut shape_count = 0_u32;
                match s.kind {
                    ShapeKind::Polygon => {
                        grid = [0.0, 0.0, 0.0, 1.0];
                        info[0] = s.level;
                        let rings_base = (rings.len() / 16) as u32;
                        for ring in &s.rings {
                            let first = shape_count;
                            for v in ring {
                                push_f32(&mut shape, v[0]);
                                push_f32(&mut shape, v[1]);
                                push_f32(&mut shape, 0.0);
                                push_f32(&mut shape, 0.0);
                                shape_count += 1;
                            }
                            push_u32(&mut rings, first);
                            push_u32(&mut rings, ring.len() as u32);
                            push_u32(&mut rings, 0);
                            push_u32(&mut rings, 0);
                        }
                        ring_range = [rings_base, s.rings.len() as u32, 0, 0];
                    }
                    ShapeKind::Ribbon => {
                        grid = [0.0, 0.0, 0.0, 2.0];
                        for p in &s.points {
                            push_f32(&mut shape, p.center.x as f32);
                            push_f32(&mut shape, p.center.y as f32);
                            push_f32(&mut shape, p.width);
                            #[allow(clippy::cast_possible_truncation)]
                            push_f32(&mut shape, p.height as f32);
                            push_f32(&mut shape, p.flow_speed);
                            push_f32(&mut shape, 0.0);
                            push_f32(&mut shape, 0.0);
                            push_f32(&mut shape, 0.0);
                            shape_count += 2;
                        }
                    }
                }
                cut_range = [0, 0, shape_base, shape_count];
            }
        }
        boxes.push([lo[0], lo[1], hi[0], hi[1]].map(f64::from));
        // RestBody: bounds, grid, info, ranges, cuts, shape (96 B).
        for v in [lo[0], lo[1], hi[0], hi[1]] {
            push_f32(&mut body_bytes, v);
        }
        for v in grid {
            push_f32(&mut body_bytes, v);
        }
        for v in info {
            push_f32(&mut body_bytes, v);
        }
        for v in [ranges, cut_range, ring_range].into_iter().flatten() {
            push_u32(&mut body_bytes, v);
        }
    }
    if count == 0 {
        return None;
    }
    let buffer = |label: &str, bytes: &[u8]| {
        // An empty array still needs one element's bytes: RestCell is the largest (32 B).
        let data = if bytes.is_empty() { &[0_u8; 32][..] } else { bytes };
        device.create_buffer_init(&BufferInitDescriptor { label: Some(label), contents: data, usage: BufferUsages::STORAGE })
    };
    Some(RestGpu {
        revision,
        count,
        boxes,
        bodies: buffer("rest_bodies", &body_bytes),
        cells: buffer("rest_cells", &cells),
        slots: buffer("rest_slots", &slots),
        cuts: buffer("rest_cuts", &cuts),
        shape: buffer("rest_shape", &shape),
        rings: buffer("rest_rings", &rings),
    })
}

/// The input's bind group layout (`group(0)`, bindings 0-14).
pub(crate) fn rest_level_map_layout() -> BindGroupLayoutDescriptor {
    let filtered = TextureSampleType::Float { filterable: true };
    BindGroupLayoutDescriptor::new(
        "rest_level_map",
        &BindGroupLayoutEntries::sequential(
            ShaderStages::COMPUTE,
            (
                uniform_buffer::<LevelMapUniform>(false),
                uniform_buffer::<RestUniform>(false),
                uniform_buffer::<WaterParams>(false),
                texture_2d(filtered),
                sampler(SamplerBindingType::Filtering),
                texture_2d(filtered),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                storage_buffer_read_only_sized(false, None),
                texture_storage_2d_array(TextureFormat::Rgba32Float, StorageTextureAccess::WriteOnly),
                texture_storage_2d_array(TextureFormat::Rgba16Float, StorageTextureAccess::WriteOnly),
                uniform_buffer::<LevelMapStrip>(false),
            ),
        ),
    )
}

/// What `extract` hands the input's prepare closure (render world).
#[derive(Default)]
pub(crate) struct RestMapShared {
    pub(crate) snapshot: Arc<RestSnapshot>,
    pub(crate) revision: u64,
    pub(crate) gpu: Option<RestGpu>,
}

/// Render-world resource holding the shared state the input's closure reads.
#[derive(Resource)]
pub(crate) struct RestMapState(pub(crate) Arc<Mutex<RestMapShared>>);

impl RestMapState {
    pub(crate) fn revision(&self) -> u64 {
        self.0.lock().map_or(0, |s| s.revision)
    }
}

/// The world offset of render space for a frame: `origin_cell * GRID_CELL` on each axis.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
fn world_origin(frame: &LevelMapFrame) -> [f32; 3] {
    let o = frame.origin_cell;
    let cell = sf_coords::GRID_CELL;
    [o.x as f32 * cell, o.y as f32 * cell, o.z as f32 * cell]
}

/// Whether a strip of the map, grown by the one texel of dilation, touches any of the boxes (world XZ min, max).
fn strip_touches(strip: &Strip, frame: &LevelMapFrame, boxes: &[[f64; 4]]) -> bool {
    let layout = &frame.layout;
    let t = layout.texel_size(strip.level);
    let low = layout.low_corner(strip.level, frame.eye);
    let (from, to) = (f64::from(strip.start) * t, f64::from(strip.start + strip.count) * t);
    let side = layout.side(strip.level);
    let (x, z) = match strip.axis {
        Axis::X => ((from, to), (0.0, side)),
        Axis::Z => ((0.0, side), (from, to)),
    };
    let (x0, x1, z0, z1) = (low.x + x.0 - t, low.x + x.1 + t, low.y + z.0 - t, low.y + z.1 + t);
    boxes.iter().any(|b| b[0] <= x1 && b[2] >= x0 && b[1] <= z1 && b[3] >= z0)
}

/// The input's prepare closure, once per strip the map rewrites: packs the snapshot into storage buffers when its
/// revision changed, then binds them with the map uniform, the strip and the default's ground inputs. `None` with no
/// drawable body in the strip.
fn prepare_rest_input(shared: &Mutex<RestMapShared>, ctx: &LevelMapPrepare<'_>) -> Option<LevelMapWork> {
    let mut shared = shared.lock().ok()?;
    let current = shared.snapshot.clone();
    if shared.gpu.as_ref().is_none_or(|g| g.revision != shared.revision) {
        let device = ctx.device.wgpu_device();
        shared.gpu = build_gpu(device, &current.bodies, shared.revision);
    }
    let gpu = shared.gpu.as_ref()?;
    let (strip, strip_binding) = ctx.strip.clone()?;
    if !strip_touches(&strip, ctx.frame, &gpu.boxes) {
        return None;
    }
    let origin = world_origin(ctx.frame);
    let uniform = RestUniform { origin: Vec4::new(origin[0], origin[1], origin[2], 0.0), count: gpu.count, pad0: 0, pad1: 0, pad2: 0 };
    let mut bytes = UniformBuffer::new(Vec::<u8>::new());
    bytes.write(&uniform).ok()?;
    let bytes = bytes.into_inner();
    let device = ctx.device.wgpu_device();
    let buf = ctx.device.create_buffer_with_data(&BufferInitDescriptor { label: Some("rest_level_map_uniform"), contents: &bytes, usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST });
    let layout = ctx.cache.get_bind_group_layout(&rest_level_map_layout());
    let map_a: &wgpu::TextureView = ctx.map_a;
    let map_b: &wgpu::TextureView = ctx.map_b;
    let zero = gpu;
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("rest_level_map"),
        layout: &layout,
        entries: &[
            wgpu::BindGroupEntry { binding: 0, resource: ctx.map_binding.clone() },
            wgpu::BindGroupEntry { binding: 1, resource: buf.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 2, resource: ctx.water_binding.clone() },
            wgpu::BindGroupEntry { binding: 3, resource: BindingResource::TextureView(ctx.shore) },
            wgpu::BindGroupEntry { binding: 4, resource: BindingResource::Sampler(ctx.shore_sampler) },
            wgpu::BindGroupEntry { binding: 5, resource: BindingResource::TextureView(ctx.bed) },
            wgpu::BindGroupEntry { binding: 6, resource: zero.bodies.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 7, resource: zero.cells.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 8, resource: zero.slots.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 9, resource: zero.cuts.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 10, resource: zero.shape.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 11, resource: zero.rings.as_entire_binding() },
            wgpu::BindGroupEntry { binding: 12, resource: BindingResource::TextureView(map_a) },
            wgpu::BindGroupEntry { binding: 13, resource: BindingResource::TextureView(map_b) },
            wgpu::BindGroupEntry { binding: 14, resource: strip_binding },
        ],
    });
    let dispatch = strip_dispatch(&strip, ctx.frame.layout.texels);
    Some(LevelMapWork { bind_group: bevy_render::render_resource::BindGroup::from(group), dispatch, covers: Vec::new() })
}

/// Copies the main world's rest bodies into the shared state each frame (render world extract).
fn extract_rest(bodies: Extract<Res<RestBodies>>, state: Res<RestMapState>) {
    let Ok(mut shared) = state.0.lock() else { return };
    shared.snapshot = bodies.snapshot();
    shared.revision = bodies.revision;
}

/// Registers the `"rest"` input of the water level map (`WaterPlugin`; the render world must exist).
pub(crate) fn build(app: &mut App) {
    app.init_resource::<RestBodies>();
    let shader = load_embedded_asset!(app, "shaders/rest_level_map.wesl");
    let Some(render_app) = app.get_sub_app_mut(RenderApp) else { return };
    let shared = Arc::new(Mutex::new(RestMapShared::default()));
    render_app.insert_resource(RestMapState(shared.clone()));
    render_app.add_systems(ExtractSchedule, extract_rest);
    add_level_map_input(
        app,
        LevelMapInput {
            name: "rest".to_string(),
            // Rest inputs after the sea default and below the live shore window (100).
            priority: 10,
            // Still water: written where the map's strips are, not every frame (BG-355).
            refresh: LevelMapRefresh::Strips,
            shader,
            entry_point: "compose_rest".to_string(),
            layout: rest_level_map_layout(),
            prepare: Box::new(move |ctx| prepare_rest_input(&shared, ctx)),
        },
    );
}

/// The shader handle's module path for tests.
#[cfg(test)]
pub(crate) const REST_SHADER: &str = "sf_water_bevy::shaders::rest_level_map";

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_math::IVec3;
    use sf_water::{LevelPoint, ShapeKind, ShapeRest};

    #[test]
    fn levels_attach_to_a_body_without_moving_the_map_revision() {
        let mut bodies = RestBodies::default();
        assert_eq!(bodies.revision(), 0);
        let empty = ShapeRest { kind: ShapeKind::Polygon, bounds: None, level: 0.0, rings: Vec::new(), points: Vec::new() };
        bodies.set("lake", 0, RestBodySource::Shape(empty));
        let revision = bodies.revision();
        assert!(bodies.bodies()[0].levels.is_none());
        let levels = Arc::new(WaterLevels::gather([LevelPoint { at: Vec3::new(0.0, 5.0, 0.0), area: 4.0 }], 4.0));
        bodies.set_levels("lake", Some(RestLevels { levels: levels.clone(), origin: Vec3::new(10.0, 0.0, 20.0) }));
        assert_eq!(bodies.revision(), revision, "levels do not touch the raster");
        let body = &bodies.bodies()[0];
        let rest = body.levels.as_ref().expect("levels attached");
        assert!(Arc::ptr_eq(&rest.levels, &levels) && rest.origin == Vec3::new(10.0, 0.0, 20.0));
        bodies.set_levels("missing", Some(RestLevels { levels, origin: Vec3::ZERO }));
        assert!(bodies.bodies()[0].levels.is_some(), "another id leaves the body alone");
        bodies.set_levels("lake", None);
        assert!(bodies.bodies()[0].levels.is_none());
        assert_eq!(bodies.revision(), revision);
    }

    /// J5: the map's sloping rest bodies reach the SSPR mirror candidate list, shifted into render space
    /// under the floating origin, and the same `Arc` as a shown sloping mesh is merged (not counted twice).
    #[test]
    fn rest_bodies_supply_the_sloping_mirror_plane_in_render_space() {
        let mut bodies = RestBodies::default();
        let empty = ShapeRest { kind: ShapeKind::Polygon, bounds: None, level: 0.0, rings: Vec::new(), points: Vec::new() };
        bodies.set("river", 0, RestBodySource::Shape(empty));
        let levels = Arc::new(WaterLevels::gather([LevelPoint { at: Vec3::new(0.0, 5.0, 0.0), area: 4.0 }], 4.0));
        bodies.set_levels("river", Some(RestLevels { levels: levels.clone(), origin: Vec3::new(100.0, 0.0, 200.0) }));
        let mut list: Vec<crate::Sloping> = Vec::new();
        crate::add_rest_sloping(&mut list, &bodies, IVec3::ZERO);
        assert_eq!(list.len(), 1, "one sloping water");
        assert_eq!(list[0].at, Vec3::new(100.0, 0.0, 200.0), "world origin under the zero origin cell");
        assert!(Arc::ptr_eq(&list[0].levels, &levels));
        let [lo, hi] = levels.bounds().expect("bounds");
        assert_eq!((list[0].lo, list[0].hi), (lo + list[0].at, hi + list[0].at), "the box follows the origin");
        // A floating origin one cell east (100 m) shifts the water in render space, not its level.
        let g = sf_coords::GRID_CELL;
        let mut moved = Vec::new();
        crate::add_rest_sloping(&mut moved, &bodies, IVec3::new(1, 0, 0));
        assert_eq!(moved.len(), 1);
        assert_eq!(moved[0].at, Vec3::new(100.0 - g, 0.0, 200.0));
        assert_eq!((moved[0].lo, moved[0].hi), (lo + moved[0].at, hi + moved[0].at));
        // A body without levels contributes nothing.
        bodies.set_levels("river", None);
        let mut empty_list = Vec::new();
        crate::add_rest_sloping(&mut empty_list, &bodies, IVec3::ZERO);
        assert!(empty_list.is_empty());
    }
}
