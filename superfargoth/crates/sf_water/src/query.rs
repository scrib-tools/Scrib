//! The CPU water query (water.md "The water query"): bodies in a 2D BVH per worldspace, priority
//! for overlaps, the ocean's wave twin, depth from the bed. Shared by rendering, buoyancy, swimming,
//! wetness, sound and AI.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard};

use glam::{DVec2, Vec3};
use sf_coords::WorldPos;
use sf_records::RecordId;
use sf_terrain::TerrainHeights;
use sf_world::WorldspaceId;

use crate::records::{WaterBody, WaterKind, WaterShape};
use crate::twin::WaveTwin;
use crate::volume::{Placement, VOLUME_REACH_M, Volume, VolumeSet};

/// The query result.
#[derive(Clone, Debug, PartialEq)]
pub struct WaterSample {
    pub body: RecordId,
    pub kind: WaterKind,
    /// Displaced surface at this XZ, world Y.
    pub height: f64,
    pub normal: Vec3,
    /// Flow + wave orbital velocity, m/s.
    pub velocity: Vec3,
    /// Surface − bed, metres; infinite where the bed is unknown (no resident terrain, interiors).
    pub depth: f32,
}

/// What a [`SimSurface`] reports at a world XZ: the simulated water surface replacing the bodies there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimSample {
    /// World Y of the surface, m.
    pub height: f64,
    /// Water column (surface − bed), m; 0 or less is dry.
    pub depth: f32,
    /// Unit normal, +Y up.
    pub normal: Vec3,
    /// Flow velocity at the surface, world XZ, m/s (B1: the simulated flow read back beside the surface; zero when
    /// the source carries none).
    pub velocity: Vec3,
}

/// A simulated water surface over its own cut (`shore-sim.md` S3c): where it covers a point [`WaterQuery`] answers
/// from it first, before the networks and the bodies. E.g. a live shore square's GPU readback
/// (`sf_shore::ShoreSurface`).
pub trait SimSurface: Send + Sync {
    /// The simulated surface at world XZ `p`; `None` outside its cut.
    fn sample(&self, p: DVec2) -> Option<SimSample>;
    /// How much the surface owns `p`, 0..1: inside the map's own blend mask (Swash's `domain_mask`, the last 3 m of
    /// the square) and the window's fade, the query blends the surface with the water outside it (the rest bodies,
    /// the bodies, the sea) by this weight, the same blend the clipmap's `surface_at` makes with the map's weight.
    /// 1 (the default) everywhere inside its cut for a surface without a fade; 0 releases the point to the outside.
    fn weight(&self, _p: DVec2) -> f32 {
        1.0
    }
}

/// Closed spaces that hold no water (`water-volumes.md` V1: a ship's hold, a pipe). Inside one the query has no
/// water whatever lies around it: asked first, ahead of the window's readback, the rest bodies, the bodies and the
/// sea (`water-seams.md` "5. Query"). The concrete storage is V1's; the order is here.
pub trait DrySpaces: Send + Sync {
    /// Whether the world point `at` lies inside a dry space.
    fn is_dry(&self, at: WorldPos) -> bool;
}

/// A vertical-ish capsule (actors).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    /// Segment end points (centres of the end spheres).
    pub a: WorldPos,
    pub b: WorldPos,
    pub radius: f32,
}

/// How deep a capsule is in water.
#[derive(Clone, Debug, PartialEq)]
pub struct Immersion {
    /// Surface height above the capsule's lowest point, metres (≤ 0: dry).
    pub depth: f32,
    /// Submerged fraction of the capsule's height, 0..1.
    pub fraction: f32,
    /// The water at the capsule's axis, when there is any.
    pub sample: Option<WaterSample>,
}

/// Bed heights under the water (terrain), world Y.
pub trait BedHeights: Send + Sync {
    fn bed_height(&self, at: WorldPos) -> Option<f32>;
}

impl BedHeights for TerrainHeights {
    fn bed_height(&self, at: WorldPos) -> Option<f32> {
        self.height(at)
    }
}

/// The query contract.
pub trait WaterQuery {
    /// The water column at `at`'s XZ, in the state of the last step. Its Y tells the volumes and dry spaces over each other
    /// apart (`water-volumes.md`): pass the point that is asked about, not the ground or 0.
    fn sample(&self, ws: &WorldspaceId, at: WorldPos) -> Option<WaterSample>;
    /// `sample` for many points (buoyancy pontoons).
    fn sample_many(&self, ws: &WorldspaceId, at: &[WorldPos], out: &mut [Option<WaterSample>]) {
        for (p, o) in at.iter().zip(out.iter_mut()) {
            *o = self.sample(ws, *p);
        }
    }
    /// The water round a hull, as if the dry spaces that move were not there: they are the hull's own rooms, and what it
    /// pushes away is what carries it.
    fn sample_round_hull(&self, ws: &WorldspaceId, at: WorldPos) -> Option<WaterSample> {
        self.sample(ws, at)
    }
    fn immersion(&self, ws: &WorldspaceId, capsule: Capsule) -> Immersion {
        let (lo, hi) = if capsule.a.delta(capsule.b).y >= 0.0 {
            (capsule.a, capsule.b)
        } else {
            (capsule.b, capsule.a)
        };
        let bottom = lo.to_f64().y - f64::from(capsule.radius);
        let top = hi.to_f64().y + f64::from(capsule.radius);
        let sample = self.sample(ws, lo);
        let Some(s) = &sample else {
            return Immersion {
                depth: 0.0,
                fraction: 0.0,
                sample,
            };
        };
        #[allow(clippy::cast_possible_truncation)]
        let depth = (s.height - bottom) as f32;
        #[allow(clippy::cast_possible_truncation)]
        let fraction = ((s.height - bottom) / (top - bottom).max(1e-6)).clamp(0.0, 1.0) as f32;
        Immersion {
            depth,
            fraction,
            sample,
        }
    }
}

/// Axis-aligned XZ box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Aabb2 {
    pub(crate) min: DVec2,
    pub(crate) max: DVec2,
}

impl Aabb2 {
    fn contains(&self, p: DVec2) -> bool {
        p.cmpge(self.min).all() && p.cmple(self.max).all()
    }

    fn union(self, o: Self) -> Self {
        Self {
            min: self.min.min(o.min),
            max: self.max.max(o.max),
        }
    }
}

enum Node {
    Leaf {
        bounds: Aabb2,
        items: Vec<u32>,
    },
    Inner {
        bounds: Aabb2,
        left: u32,
        right: u32,
    },
}

/// A 2D bounding volume hierarchy over the finite bodies (median split on the longer axis).
#[derive(Default)]
pub(crate) struct Bvh {
    nodes: Vec<Node>,
}

impl Bvh {
    const LEAF: usize = 4;

    pub(crate) fn build(items: &[(u32, Aabb2)]) -> Self {
        let mut bvh = Self::default();
        if !items.is_empty() {
            let mut v = items.to_vec();
            bvh.split(&mut v);
        }
        bvh
    }

    fn split(&mut self, items: &mut [(u32, Aabb2)]) -> u32 {
        let bounds = items
            .iter()
            .map(|i| i.1)
            .reduce(Aabb2::union)
            .expect("non-empty");
        let at = u32::try_from(self.nodes.len()).expect("node count");
        if items.len() <= Self::LEAF {
            self.nodes.push(Node::Leaf {
                bounds,
                items: items.iter().map(|i| i.0).collect(),
            });
            return at;
        }
        let ext = bounds.max - bounds.min;
        let axis = usize::from(ext.y > ext.x);
        items.sort_by(|a, b| (a.1.min + a.1.max)[axis].total_cmp(&(b.1.min + b.1.max)[axis]));
        self.nodes.push(Node::Leaf {
            bounds,
            items: Vec::new(),
        }); // placeholder
        let mid = items.len() / 2;
        let (l, r) = items.split_at_mut(mid);
        let left = self.split(l);
        let right = self.split(r);
        self.nodes[at as usize] = Node::Inner {
            bounds,
            left,
            right,
        };
        at
    }

    pub(crate) fn query(&self, p: DVec2, out: &mut impl FnMut(u32)) {
        if self.nodes.is_empty() {
            return;
        }
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            match &self.nodes[stack[top] as usize] {
                Node::Leaf { bounds, items } => {
                    if bounds.contains(p) {
                        items.iter().copied().for_each(&mut *out);
                    }
                }
                Node::Inner {
                    bounds,
                    left,
                    right,
                } => {
                    if bounds.contains(p) {
                        stack[top] = *left;
                        stack[top + 1] = *right;
                        top += 2;
                    }
                }
            }
        }
    }
}

/// A wave twin worked out when it is first asked after a step, not in the step.
struct DueWaves {
    twin: RwLock<WaveTwin>,
    /// The time of the last step; `None` before the first (the twin answers as it was given).
    due: Option<f64>,
    /// The twin is not at `due` yet.
    stale: AtomicBool,
    worked: AtomicU64,
}

impl DueWaves {
    fn new(twin: WaveTwin) -> Self {
        Self { twin: RwLock::new(twin), due: None, stale: AtomicBool::new(false), worked: AtomicU64::new(0) }
    }

    fn step(&mut self, t: f64) {
        self.due = Some(t);
        *self.stale.get_mut() = true;
    }

    fn twin_mut(&mut self) -> &mut WaveTwin {
        self.twin.get_mut().unwrap_or_else(PoisonError::into_inner)
    }

    fn time(&self) -> f64 {
        self.due.unwrap_or_else(|| self.read().time())
    }

    fn read(&self) -> RwLockReadGuard<'_, WaveTwin> {
        self.twin.read().unwrap_or_else(PoisonError::into_inner)
    }

    fn sample(&self, at: WorldPos) -> crate::WaveSample {
        if self.stale.load(Ordering::Acquire) {
            let mut twin = self.twin.write().unwrap_or_else(PoisonError::into_inner);
            // Another thread may have been first.
            if self.stale.load(Ordering::Relaxed)
                && let Some(t) = self.due
            {
                twin.evaluate(t);
                self.worked.fetch_add(1, Ordering::Relaxed);
                self.stale.store(false, Ordering::Release);
            }
        }
        self.read().sample(at)
    }
}

/// Water of one worldspace.
#[derive(Default)]
pub struct WorldspaceWater {
    bodies: Arc<Vec<WaterBody>>,
    /// Bodies everywhere (Infinite, Bounds), by priority, highest first.
    unbounded: Vec<u32>,
    bvh: Arc<Bvh>,
    bed: Option<Arc<dyn BedHeights>>,
    solids: Option<Arc<crate::solids::SolidTiles>>,
    waves: Option<DueWaves>,
    shore: Option<Arc<crate::ShoreField>>,
    shore_waves: Option<crate::ShoreWaves>,
    /// Closed dry spaces (`water-volumes.md` V1): inside one the query has no water, before anything else.
    dry_spaces: Option<Arc<dyn DrySpaces>>,
    /// The same for spaces that move (a ship's hold), from another owner.
    moving_dry: Option<Arc<dyn DrySpaces>>,
    /// The simulated surface (S3c): inside its cut it answers before the networks and the bodies.
    sim_surface: Option<Arc<dyn SimSurface>>,
    /// The local swell around a shore square (S3b): within its ramp it takes the ocean's FFT swell's place.
    local_swell: Option<Arc<crate::LocalSwell>>,
    /// The solved current of a river body, and which of the field's points its spline starts on.
    flows: HashMap<u32, (Arc<crate::FlowField>, usize)>,
    /// The simulated networks (RF-6) and the body each answers as, in the order they answer: priority, then id.
    networks: Arc<Vec<(WaterBody, Arc<crate::Network>)>>,
    /// Over the networks' own boxes.
    network_bvh: Arc<Bvh>,
    /// Water in closed shapes at any height (`water-volumes.md` V1), each with the current in its own axes, m/s.
    volumes: VolumeSet<(WaterBody, Vec3)>,
    /// `water.volume.reach`; `None` = its default.
    volume_reach: Option<f32>,
    /// Counts the changes of the water at rest and of its bed ([`Self::revision`]).
    revision: u64,
}

impl WorldspaceWater {
    pub fn new(bodies: Vec<WaterBody>) -> Self {
        let mut unbounded = Vec::new();
        let mut boxed = Vec::new();
        for (i, b) in bodies.iter().enumerate() {
            let i = u32::try_from(i).expect("body count");
            match shape_bounds(&b.shape) {
                Some(bounds) => boxed.push((i, bounds)),
                None => unbounded.push(i),
            }
        }
        unbounded.sort_by_key(|i| std::cmp::Reverse(bodies[*i as usize].priority));
        Self {
            bvh: Arc::new(Bvh::build(&boxed)),
            bodies: Arc::new(bodies),
            unbounded,
            bed: None,
            solids: None,
            waves: None,
            shore: None,
            shore_waves: None,
            dry_spaces: None,
            moving_dry: None,
            sim_surface: None,
            local_swell: None,
            flows: HashMap::new(),
            networks: Arc::default(),
            network_bvh: Arc::default(),
            volumes: VolumeSet::default(),
            volume_reach: None,
            revision: 0,
        }
    }

    /// Another number whenever the water at rest or its bed changed (not the waves).
    #[must_use]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The water at rest as it is now, to read on another thread (cheap: the bodies are shared).
    #[must_use]
    pub fn cover(&self) -> crate::Cover {
        crate::Cover(Arc::new(Self {
            bodies: self.bodies.clone(),
            unbounded: self.unbounded.clone(),
            bvh: self.bvh.clone(),
            bed: self.bed.clone(),
            solids: self.solids.clone(),
            flows: self.flows.clone(),
            networks: self.networks.clone(),
            network_bvh: self.network_bvh.clone(),
            revision: self.revision,
            ..Self::default()
        }))
    }

    /// What lies over `p` at rest, seen from above: a simulated network first, then the body of the highest priority, the
    /// order of [`Self::sample`] (what a swimmer is in is what is drawn and foams). The sea also answers under land
    /// (`depth` below 0).
    #[allow(clippy::cast_possible_truncation)]
    pub(crate) fn cover_at(&self, p: DVec2) -> Option<crate::CoverSample> {
        if let Some(s) = self.network_over(p).map(|(_, s)| s) {
            return Some(crate::CoverSample { level: s.level, depth: s.depth as f32, current: s.current.as_vec2(), agitation: s.agitation as f32, sea: false });
        }
        let (i, level, flow) = self.body_at(p)?;
        let body = &self.bodies[i as usize];
        let depth = self.bed_at(p).map_or(crate::cover::UNKNOWN_DEPTH_M, |bed| (level - bed) as f32);
        let current = glam::Vec2::new(flow.x, flow.z);
        // Nothing simulated this water: the same measure (`NetworkSample::agitation`) from what it loses running down its slope.
        let mut agitation = 0.0;
        let speed = current.length();
        if speed > 0.0 {
            let step = current.as_dvec2() / f64::from(speed);
            let solved = self.flows.get(&i);
            let at = |q: DVec2| contains(body, q, solved).map_or(level, |(l, _)| l);
            let slope = (at(p - step) - at(p + step)).max(0.0) * 0.5;
            agitation = (9.81 * slope as f32 * speed * depth.clamp(0.0, 10.0)).cbrt();
        }
        Some(crate::CoverSample { level, depth, current, agitation, sea: matches!(body.shape, WaterShape::Infinite) })
    }

    /// The ground at `p`, world Y.
    pub(crate) fn bed_at(&self, p: DVec2) -> Option<f64> {
        self.bed.as_ref()?.bed_height(WorldPos::from_f64(glam::DVec3::new(p.x, 0.0, p.y))).map(f64::from)
    }

    pub fn bodies(&self) -> &[WaterBody] {
        &self.bodies
    }

    /// River body `id` runs at the current of `field` (RF-1) instead of its points' own speed all across; its
    /// spline starts at the field's input point `first` (a long river is several bodies). Unknown ids do nothing.
    pub fn set_flow(&mut self, id: &RecordId, field: Arc<crate::FlowField>, first: usize) {
        if let Some(i) = self.bodies.iter().position(|b| b.id == *id) {
            self.flows.insert(u32::try_from(i).expect("body count"), (field, first));
            self.revision += 1;
        }
    }

    /// Every river runs at its points' own speed again.
    pub fn clear_flows(&mut self) {
        self.flows.clear();
        self.revision += 1;
    }

    /// A network's water (RF-6): level, depth and current at every place are the simulation's. `body` names it and gives its
    /// optics; its shape is not read. It answers before the other bodies, where it has water; where two networks lie over each other
    /// the higher `priority` answers, then the lower id, whichever came first. The same id again replaces the water.
    pub fn add_network(&mut self, body: WaterBody, network: Arc<crate::Network>) {
        let mut networks: Vec<_> = self.networks.iter().filter(|(b, _)| b.id != body.id).cloned().collect();
        networks.push((body, network));
        networks.sort_by(|(a, _), (b, _)| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        let boxed: Vec<(u32, Aabb2)> =
            networks.iter().enumerate().filter_map(|(i, (_, n))| n.bounds().map(|(min, max)| (u32::try_from(i).expect("network count"), Aabb2 { min, max }))).collect();
        self.network_bvh = Arc::new(Bvh::build(&boxed));
        self.networks = Arc::new(networks);
        self.revision += 1;
    }

    /// The simulated network's water at `p`, ignoring the shore square's cut and the bodies: the rest level, depth,
    /// current and agitation the network holds there (`water-seams.md` J2, the rim targets' held water).
    #[must_use]
    pub fn network_sample(&self, p: DVec2) -> Option<crate::NetworkSample> {
        self.network_over(p).map(|(_, s)| s)
    }

    /// The first network with water at `p`.
    fn network_over(&self, p: DVec2) -> Option<(&WaterBody, crate::NetworkSample)> {
        let mut best: Option<(u32, crate::NetworkSample)> = None;
        self.network_bvh.query(p, &mut |i| {
            if best.is_none_or(|(b, _)| i < b)
                && let Some(s) = self.networks[i as usize].1.sample(p).filter(|s| s.depth > 0.0)
            {
                best = Some((i, s));
            }
        });
        best.map(|(i, s)| (&self.networks[i as usize].0, s))
    }

    /// The simulated water at `p`.
    #[allow(clippy::cast_possible_truncation)]
    fn network_at(&self, p: DVec2) -> Option<WaterSample> {
        self.network_over(p).map(|(body, s)| {
            let current = s.current.as_vec2();
            WaterSample { body: body.id.clone(), kind: body.kind, height: s.level, normal: Vec3::Y, velocity: Vec3::new(current.x, 0.0, current.y), depth: s.depth as f32 }
        })
    }

    /// Water in a closed shape at any height and tilt (`water-volumes.md` V1). `body` names it and gives its optics; its shape,
    /// level and waves are not read. `current`: its flow in the shape's own axes, m/s. The same id again replaces it.
    /// [`Self::cover`] leaves volumes out: it is what the map of the water seen from above is made of.
    pub fn add_volume(&mut self, body: WaterBody, volume: Volume, current: Vec3) {
        self.volumes.put(body.id.clone(), volume, (body, current));
    }

    /// The thing volume `id` belongs to moved; `false` if there is none.
    pub fn place_volume(&mut self, id: &RecordId, placement: Placement) -> bool {
        self.volumes.place(id, placement)
    }

    pub fn remove_volume(&mut self, id: &RecordId) -> bool {
        self.volumes.remove(id)
    }

    /// `water.volume.reach`: how far over a volume a point still gets its surface, m.
    pub fn set_volume_reach(&mut self, reach: f32) {
        self.volume_reach = Some(reach);
    }

    /// The highest surface among the volumes that hold `p` or lie within reach under it, and its body's priority.
    #[allow(clippy::cast_possible_truncation)]
    fn volume_at(&self, p: glam::DVec3) -> Option<(WaterSample, i32)> {
        let reach = self.volume_reach.unwrap_or(VOLUME_REACH_M.default_value());
        let mut best = None;
        self.volumes.over(DVec2::new(p.x, p.z), &mut |v, with| {
            if let Some(c) = v.column(p, reach)
                && best.as_ref().is_none_or(|(b, ..): &(crate::volume::Column, _, _)| c.surface > b.surface)
            {
                best = Some((c, v.placement().rotation, with));
            }
        });
        best.map(|(c, turn, (body, current))| {
            let sample = WaterSample { body: body.id.clone(), kind: body.kind, height: c.surface, normal: c.normal, velocity: turn * *current, depth: (c.surface - c.floor) as f32 };
            (sample, body.priority)
        })
    }

    /// The record of the water a sample names.
    #[must_use]
    pub fn body(&self, id: &RecordId) -> Option<&WaterBody> {
        self.bodies.iter().chain(self.networks.iter().map(|(b, _)| b)).find(|b| b.id == *id).or_else(|| self.volumes.get(id).map(|(b, _)| b))
    }

    pub fn set_bed(&mut self, bed: Option<Arc<dyn BedHeights>>) {
        self.bed = bed;
        self.revision += 1;
    }

    /// What stands in the water (posts, quays, walls): the water foams against it (`Cover::map`).
    pub fn set_solids(&mut self, solids: Option<Arc<crate::solids::SolidTiles>>) {
        self.solids = solids;
        self.revision += 1;
    }

    pub fn solids(&self) -> Option<&Arc<crate::solids::SolidTiles>> {
        self.solids.as_ref()
    }

    /// The ocean wave twin (sampled by bodies whose `waves.first_cascade` is 0).
    pub fn set_waves(&mut self, waves: Option<WaveTwin>) {
        self.waves = waves.map(DueWaves::new);
    }

    /// The wave twin, e.g. to set a transition's weight (`WaveTwin::set_mix`, W-WIND).
    pub fn waves_mut(&mut self) -> Option<&mut WaveTwin> {
        self.waves.as_mut().map(DueWaves::twin_mut)
    }

    /// The ocean's shore product (`water.shore`): attenuates the twin's swell as the GPU does.
    pub fn set_shore(&mut self, shore: Option<Arc<crate::ShoreField>>) {
        self.shore = shore;
    }

    pub fn shore(&self) -> Option<&crate::ShoreField> {
        self.shore.as_deref()
    }

    /// Closed dry spaces (`water-volumes.md` V1): inside one [`Self::sample`] has no water, before the window's
    /// readback, the rest bodies, the bodies and the sea (`water-seams.md` "5. Query").
    pub fn set_dry_spaces(&mut self, dry: Option<Arc<dyn DrySpaces>>) {
        self.dry_spaces = dry;
    }

    /// Dry spaces that move ([`Self::set_dry_spaces`] are those that stand still); whoever moves them hands them over again.
    pub fn set_moving_dry(&mut self, dry: Option<Arc<dyn DrySpaces>>) {
        self.moving_dry = dry;
    }

    /// A simulated surface (`shore-sim.md` S3c): inside its cut [`Self::sample`] answers with its height, depth and
    /// normal before the networks and the bodies (velocity zero); outside, or with `None`, the bodies answer as before.
    pub fn set_sim_surface(&mut self, surface: Option<Arc<dyn SimSurface>>) {
        self.sim_surface = surface;
    }

    /// The local swell around a shore square (`shore-sim.md` S3b; water-look doc 2.5): on the ocean nearer the square than
    /// its 150 m ramp, `sea_at` takes the FFT swell's and the shore trains' place, weighted as their complement (the GPU
    /// clipmap does the same); `None` restores the old sea. Ignored by every body but the sea.
    pub fn set_local_swell(&mut self, swell: Option<Arc<crate::LocalSwell>>) {
        self.local_swell = swell;
    }

    /// The analytic shore waves (W-GERSTNER) on the shore product, as the GPU draws them: with
    /// [`Self::set_shore`] and the twin's clock they lift the query's surface and normal too.
    pub fn set_shore_waves(&mut self, waves: Option<crate::ShoreWaves>) {
        self.shore_waves = waves;
    }

    /// The shore waves at world XZ `p` at twin time `t` (Eulerian: two fixed-point steps undo
    /// their horizontal displacement), or `None` without a shore product or shore waves.
    #[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
    fn shore_wave_at(&self, p: DVec2, t: f64) -> Option<crate::ShoreWave> {
        let (f, w) = (self.shore.as_ref()?, self.shore_waves.as_ref()?);
        let t = t.rem_euclid(crate::REPEAT_PERIOD) as f32;
        let mut x0 = p;
        let mut g = crate::ShoreWave::default();
        for _ in 0..3 {
            let (d, o) = f.sample(x0.x, x0.y);
            if !w.reaches(d) {
                g = crate::ShoreWave::default();
                if x0 == p {
                    // Nothing moves the point: every further step would ask the same place again.
                    break;
                }
                x0 = p;
                continue;
            }
            g = w.eval_on(d, o, f.sample_slope(x0.x, x0.y), f.sample_direction(x0.x, x0.y), crate::ShoreWaves::noise_coords(x0), t);
            x0 = p - DVec2::new(f64::from(g.offset.x), f64::from(g.offset.z));
        }
        Some(g)
    }

    /// How many steps had their waves worked out: only those in which somebody asked about water that has waves.
    #[must_use]
    pub fn wave_steps(&self) -> u64 {
        self.waves.as_ref().map_or(0, |w| w.worked.load(Ordering::Relaxed))
    }

    /// The body that owns `p` (highest priority containing it), with its rest height and flow there.
    fn body_at(&self, p: DVec2) -> Option<(u32, f64, Vec3)> {
        let mut best: Option<(u32, f64, Vec3)> = None;
        let mut consider = |i: u32| {
            let b = &self.bodies[i as usize];
            if best.is_some_and(|(j, ..)| self.bodies[j as usize].priority >= b.priority) {
                return;
            }
            if let Some((level, flow)) = contains(b, p, self.flows.get(&i)) {
                best = Some((i, level, flow));
            }
        };
        self.bvh.query(p, &mut consider);
        // Unbounded bodies, highest priority first: the first one beats any lower-priority box.
        if let Some(&i) = self.unbounded.first() {
            consider(i);
        }
        best
    }

    /// The water at `at`, in the order of `water-seams.md` "5. Query" (the same order as the water level map's
    /// raster): dry spaces (no water), then a volume that holds the point and lies higher than the rest (or has the higher
    /// priority), then the window's readback, then the rest bodies (the simulated networks,
    /// priority then id), then the bodies by priority (the sea last), then the sea's own waves. Inside the window's
    /// blend mask (its last 3 m) the readback is mixed with the water outside by its weight, as the clipmap mixes
    /// the map with the sea (`surface_at`).
    #[must_use]
    pub fn sample(&self, at: WorldPos) -> Option<WaterSample> {
        if self.moving_dry.as_ref().is_some_and(|d| d.is_dry(at)) {
            return None;
        }
        self.sample_round_hull(at)
    }

    /// [`WaterQuery::sample_round_hull`].
    #[must_use]
    pub fn sample_round_hull(&self, at: WorldPos) -> Option<WaterSample> {
        if self.dry_spaces.as_ref().is_some_and(|d| d.is_dry(at)) {
            return None;
        }
        let p = at.to_f64();
        let below = self.map_sample(at, p);
        let Some((volume, priority)) = self.volume_at(p) else { return below };
        // A pool on a hill inside the shore square, or on a deck at sea: the higher water is the one a body is in.
        match below {
            Some(b) if b.height >= volume.height && self.body(&b.body).is_none_or(|o| o.priority >= priority) => Some(b),
            _ => Some(volume),
        }
    }

    /// The water that is seen from above: the window's readback, the rest bodies, the bodies, the sea.
    #[allow(clippy::many_single_char_names)]
    fn map_sample(&self, at: WorldPos, p: glam::DVec3) -> Option<WaterSample> {
        let xz = DVec2::new(p.x, p.z);
        if let Some(sim) = &self.sim_surface
            && let Some(s) = sim.sample(xz)
        {
            // The square owns the place inside its cut (water-seams.md §5): dry there is no water.
            if s.depth <= 0.0 {
                return None;
            }
            let w = sim.weight(xz).clamp(0.0, 1.0);
            let outside = if w < 1.0 { self.body_sample(at, p) } else { None };
            if w <= 0.0 {
                return outside;
            }
            let (body, kind) = if let Some((b, _)) = self.network_over(xz) {
                (b.id.clone(), b.kind)
            } else if let Some((i, _, _)) = self.body_at(xz) {
                let b = &self.bodies[i as usize];
                (b.id.clone(), b.kind)
            } else {
                let o = outside.as_ref()?;
                (o.body.clone(), o.kind)
            };
            if let Some(o) = outside {
                let f = f64::from(w);
                #[allow(clippy::cast_possible_truncation)]
                let depth = (f * f64::from(s.depth) + (1.0 - f) * f64::from(o.depth)) as f32;
                return Some(WaterSample {
                    body,
                    kind,
                    height: f * s.height + (1.0 - f) * o.height,
                    normal: o.normal.lerp(s.normal, w).normalize_or(Vec3::Y),
                    velocity: s.velocity * w + o.velocity * (1.0 - w),
                    depth,
                });
            }
            return Some(WaterSample { body, kind, height: s.height, normal: s.normal, velocity: s.velocity, depth: s.depth });
        }
        self.body_sample(at, p)
    }

    /// The water from the rest bodies and the bodies (the query without the window's readback and dry spaces):
    /// a simulated network where one has water, else the body of the highest priority (the sea last) with the
    /// ocean's waves and the local swell.
    #[allow(clippy::many_single_char_names)]
    fn body_sample(&self, at: WorldPos, p: glam::DVec3) -> Option<WaterSample> {
        if let Some(simulated) = self.network_at(DVec2::new(p.x, p.z)) {
            return Some(simulated);
        }
        let (i, level, flow) = self.body_at(DVec2::new(p.x, p.z))?;
        let body = &self.bodies[i as usize];
        let (mut height, mut normal, mut velocity) = (level, Vec3::Y, flow);
        if body.waves.first_cascade == 0 && matches!(body.shape, WaterShape::Infinite) {
            let xz = DVec2::new(p.x, p.z);
            // S3b: the local swell around a shore square takes the FFT swell's and the shore trains' place as their
            // complement, keeping the last `1 - weight` of both (the clipmap's `local_swell_at`, `shore_scales`).
            let local = self.local_swell.as_deref();
            let [wl, keep] = local.map_or([0.0, 1.0], |l| l.shares(xz));
            if body.waves.amplitude > 0.0
                && let Some(w) = &self.waves
            {
                // The twin is cascade 0 (swell): the shore's swell scale, as on the GPU.
                let shore = self.shore.as_ref().map_or(1.0, |f| {
                    let (d, o) = f.sample(p.x, p.z);
                    f.swell_scale(d, o)
                });
                // On land and in still corners the swell has faded to nothing: the twin is not asked (nor worked out).
                if shore * keep != 0.0 {
                    let s = w.sample(at);
                    let scale = body.waves.amplitude * shore * keep;
                    height += f64::from(s.height * scale);
                    normal = Vec3::Y.lerp(s.normal, shore * keep).normalize_or(Vec3::Y);
                    velocity += s.velocity * scale;
                }
                // The shore waves where the swell fades (W-GERSTNER), as `water_common.wesl` draws them.
                if let Some(g) = self.shore_wave_at(xz, w.time())
                    && let Some(before) = self.shore_wave_at(xz, w.time() - 1.0 / 60.0)
                {
                    let a = body.waves.amplitude * keep;
                    height += f64::from(g.offset.y * a);
                    let ny = normal.y.max(1e-3);
                    let sx = -normal.x / ny + g.slope.x * a / (1.0 + g.slope.z * a).max(0.2);
                    let sz = -normal.z / ny + g.slope.y * a / (1.0 + g.slope.w * a).max(0.2);
                    normal = Vec3::new(-sx, 1.0, -sz).normalize_or(Vec3::Y);
                    velocity += (g.offset - before.offset) * 60.0 * a;
                }
            }
            if wl > 0.0 && let Some(local) = local {
                let sea = local.sea_at(xz, 0.0);
                height += f64::from(sea.height * wl);
                velocity += Vec3::new(sea.velocity[0], 0.0, sea.velocity[1]) * wl;
                let ny = normal.y.max(1e-3);
                let sx = -normal.x / ny + sea.slope[0] * wl;
                let sz = -normal.z / ny + sea.slope[1] * wl;
                normal = Vec3::new(-sx, 1.0, -sz).normalize_or(Vec3::Y);
            }
        }
        let depth = match &self.bed {
            Some(bed) => match bed.bed_height(at) {
                #[allow(clippy::cast_possible_truncation)]
                Some(b) => (height - f64::from(b)) as f32,
                None => f32::INFINITY,
            },
            None => f32::INFINITY,
        };
        // The ocean is "below the level and not cut by land": dry where the bed is above the surface.
        if depth <= 0.0 && matches!(body.shape, WaterShape::Infinite) {
            return None;
        }
        Some(WaterSample {
            body: body.id.clone(),
            kind: body.kind,
            height,
            normal,
            velocity,
            depth,
        })
    }
}

fn shape_bounds(shape: &WaterShape) -> Option<Aabb2> {
    let pts: Box<dyn Iterator<Item = (DVec2, f64)>> = match shape {
        WaterShape::Infinite | WaterShape::Bounds => return None,
        WaterShape::Polygon { outline, .. } => Box::new(outline.iter().map(|p| (*p, 0.0))),
        WaterShape::Ribbon { spline } => {
            Box::new(spline.iter().map(|p| (p.center, f64::from(p.width) * 0.5)))
        }
    };
    pts.map(|(p, r)| Aabb2 {
        min: p - r,
        max: p + r,
    })
    .reduce(Aabb2::union)
}

/// Even-odd point in polygon.
pub(crate) fn in_ring(ring: &[DVec2], p: DVec2) -> bool {
    let mut inside = false;
    let mut j = ring.len().wrapping_sub(1);
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Rest height and flow velocity of body `b` at `p`, if `p` is in it.
#[allow(clippy::cast_possible_truncation, clippy::many_single_char_names)]
fn contains(b: &WaterBody, p: DVec2, solved: Option<&(Arc<crate::FlowField>, usize)>) -> Option<(f64, Vec3)> {
    match &b.shape {
        WaterShape::Infinite | WaterShape::Bounds => Some((b.level, Vec3::ZERO)),
        WaterShape::Polygon { outline, holes } => (in_ring(outline, p)
            && !holes.iter().any(|h| in_ring(h, p)))
        .then_some((b.level, Vec3::ZERO)),
        WaterShape::Ribbon { spline } => {
            let mut best: Option<(f64, f64, Vec3)> = None; // distance², height, flow
            for (k, w) in spline.windows(2).enumerate() {
                let (a, c) = (w[0], w[1]);
                let d = c.center - a.center;
                let t = ((p - a.center).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
                let q = a.center + d * t;
                let dist2 = (p - q).length_squared();
                let half = f64::from(a.width + (c.width - a.width) * t as f32) * 0.5;
                if dist2 <= half * half && best.is_none_or(|bb| dist2 < bb.0) {
                    let dir = d.normalize_or_zero().as_vec2();
                    let speed = a.flow_speed + (c.flow_speed - a.flow_speed) * t as f32;
                    let h = a.height + (c.height - a.height) * t;
                    let flow = solved.map_or(dir * speed, |(field, first)| {
                        let offset = d.normalize_or_zero().perp().dot(p - q);
                        field.at_point(first + k, t, offset).as_vec2()
                    });
                    best = Some((dist2, h, Vec3::new(flow.x, 0.0, flow.y)));
                }
            }
            best.map(|(_, h, f)| (h, f))
        }
    }
}

/// Every worldspace's water: the query the game shares.
#[derive(Default)]
pub struct WaterWorld {
    worldspaces: HashMap<WorldspaceId, WorldspaceWater>,
}

impl WaterWorld {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, ws: WorldspaceId, water: WorldspaceWater) {
        self.worldspaces.insert(ws, water);
    }

    pub fn remove(&mut self, ws: &WorldspaceId) -> Option<WorldspaceWater> {
        self.worldspaces.remove(ws)
    }

    pub fn get(&self, ws: &WorldspaceId) -> Option<&WorldspaceWater> {
        self.worldspaces.get(ws)
    }

    pub fn get_mut(&mut self, ws: &WorldspaceId) -> Option<&mut WorldspaceWater> {
        self.worldspaces.get_mut(ws)
    }

    /// Moves every wave twin to time `t` seconds (the physics fixed step). The waves are worked out by the first
    /// [`WaterQuery::sample`] that needs them, so a step in which nobody is near open water costs nothing.
    pub fn step(&mut self, t: f64) {
        for w in self.worldspaces.values_mut() {
            if let Some(waves) = &mut w.waves {
                waves.step(t);
            }
        }
    }
}

impl WaterQuery for WaterWorld {
    fn sample(&self, ws: &WorldspaceId, at: WorldPos) -> Option<WaterSample> {
        self.worldspaces.get(ws)?.sample(at)
    }

    fn sample_round_hull(&self, ws: &WorldspaceId, at: WorldPos) -> Option<WaterSample> {
        self.worldspaces.get(ws)?.sample_round_hull(at)
    }
}
