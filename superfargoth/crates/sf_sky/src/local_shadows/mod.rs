//! Local light shadows, the policy core (spec `docs/specs/local-shadows.md` v2, slice L1). Bevy-free.
//!
//! Every face of every shadowed light keeps a record of what it last drew. **One rule:** a layer
//! is redrawn when what it would draw now (its content key: light pose, caster hash, mode) differs
//! from what it last drew, or its tile size differs from the one wanted; until the new draw lands,
//! the face keeps showing its last draw. **One queue:** stale layers are drawn in order of
//! `importance × (1 + frames waited)` within one draw budget per frame, so nothing starves.
//!
//! Layers per face (§3.1): a still light has a *static* layer (static casters, Static Atlas) and,
//! while the face holds a dynamic caster, a *dynamic* layer (a copy of the static layer, then the
//! dynamic casters; Live Atlas). A moving light has one dynamic layer with every caster. When the
//! static layer is not valid yet (a light just put down, a new light), the dynamic layer draws every
//! caster instead of copying.
//!
//! Draws count once the render world confirms them (§3.3): a static draw goes into a target rect
//! and is shown only after its confirmation; a dynamic draw is shown the frame it is drawn (the
//! render contract samples the live rect it draws into, before the main pass), and is redrawn if
//! its confirmation does not come.

#[cfg(test)]
mod tests;
pub mod tunables;

use std::collections::HashMap;

use crate::shadow_atlas::{AtlasRect, BuddyAtlas};

pub use tunables::{DRAWS_PER_FRAME, TUNABLES, V2};

/// Faces of a point light.
pub const FACES: usize = 6; // tunables: const (layout: the six cube faces)
/// Frames a draw may wait for its render-world report before it counts as unconfirmed (a report
/// that never comes: the light was not extracted that frame).
const MAX_INFLIGHT_FRAMES: u64 = 8; // tunables: const (capacity: plans in flight)

/// The host's id of a light (an entity's bits in `sf_sky_bevy`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LightId(pub u64);

/// A set of casters as the core sees it: a hash of what would be drawn and how many draws it
/// costs. `count == 0`: no caster.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Casters {
    pub hash: u64,
    pub count: u32,
}

impl Casters {
    #[must_use]
    pub fn any(self) -> bool {
        self.count > 0
    }
}

/// One face of a light this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FaceInput {
    /// World geometry: batches, `NoCpuCulling`, marked static.
    pub statics: Casters,
    /// Everything else (a skinned caster folds the frame number into the hash).
    pub dynamics: Casters,
    /// A camera sees the face: an unseen face's dynamic layer waits.
    pub seen: bool,
}

/// One shadowed light this frame (a budget slot holder).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LightInput {
    pub id: LightId,
    /// Hash of the light's position (and rotation, if it matters), floating origin removed.
    pub pose: u64,
    /// Carried, or its position changed since last frame.
    pub moving: bool,
    /// The budget's importance (`ShadowSlot::importance`): queue order.
    pub importance: f32,
    /// Wanted tile side, pixels (a power of two within the atlas tiers).
    pub tile_px: u16,
    pub faces: [FaceInput; FACES],
}

/// What a face draws this frame (which caster list the host writes).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Draw {
    #[default]
    None,
    /// Static casters into `LightPlan::draw_static_rects`.
    Static,
    /// A copy of the static layer, then the dynamic casters, into `LightPlan::live_rects`.
    DynamicOverStatic,
    /// Every caster, cleared first, into `LightPlan::live_rects`.
    DynamicAll,
}

/// What the host writes for one light (the render contract `AtlasPointShadowMap`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LightPlan {
    /// Sampled Static Atlas rect per face (and the copy source).
    pub static_rects: [Option<AtlasRect>; FACES],
    /// Target of this frame's static draws.
    pub draw_static_rects: [Option<AtlasRect>; FACES],
    /// Live Atlas rect per face: sampled when set (and the target of dynamic draws).
    pub live_rects: [Option<AtlasRect>; FACES],
    pub draws: [Draw; FACES],
    /// Every face with a caster shows a drawn layer: the budget may fade the shadow in.
    pub ready: bool,
}

impl LightPlan {
    /// Faces drawn this frame.
    #[must_use]
    pub fn draw_mask(&self) -> u8 {
        mask(|f| self.draws[f] != Draw::None)
    }
    /// Faces drawn into the Live Atlas.
    #[must_use]
    pub fn live_draw_mask(&self) -> u8 {
        mask(|f| matches!(self.draws[f], Draw::DynamicOverStatic | Draw::DynamicAll))
    }
    /// Faces whose live draw starts from a copy of the static layer.
    #[must_use]
    pub fn copy_mask(&self) -> u8 {
        mask(|f| self.draws[f] == Draw::DynamicOverStatic)
    }
    /// Faces with a Live Atlas tile.
    #[must_use]
    pub fn live_mask(&self) -> u8 {
        mask(|f| self.live_rects[f].is_some())
    }
}

fn mask(pred: impl Fn(usize) -> bool) -> u8 {
    (0..FACES).filter(|&f| pred(f)).fold(0, |m, f| m | (1 << f))
}

/// What the policy did this frame (gauges).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    pub lights: u32,
    pub ready_lights: u32,
    pub static_draws: u32,
    pub dynamic_draws: u32,
    /// Casters drawn (the budget's unit).
    pub cost: u32,
    /// Stale layers left waiting.
    pub queued: u32,
    /// Longest wait of a stale layer, frames.
    pub oldest_wait: u32,
    /// Draws whose report came back unconfirmed (or never came).
    pub unconfirmed: u32,
    /// Draws that got a smaller tile than wanted.
    pub downsized: u32,
    /// Stale layers that found no tile at all.
    pub no_tile: u32,
    pub static_fill: f32,
    pub live_fill: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Inflight {
    plan: u64,
    content: u64,
    rect: AtlasRect,
}

#[derive(Clone, Copy, Debug, Default)]
struct Layer {
    /// The rect holding the last confirmed draw (static) or the last draw (dynamic).
    shown: Option<AtlasRect>,
    /// Static only: the rect the next draw goes into (the light's tile set, §3.5).
    target: Option<AtlasRect>,
    /// Content key of the last confirmed draw.
    drawn: Option<u64>,
    inflight: Option<Inflight>,
    waited: u32,
}

impl Layer {
    /// Its content is `content`, confirmed or on its way.
    fn has(&self, content: u64) -> bool {
        self.drawn == Some(content) || self.inflight.is_some_and(|i| i.content == content)
    }

    /// Every rect it holds, once each.
    fn rects(&self) -> impl Iterator<Item = AtlasRect> {
        let shown = self.shown;
        let target = self.target.filter(|t| Some(*t) != shown);
        let inflight = self.inflight.map(|i| i.rect).filter(|r| Some(*r) != shown && Some(*r) != target);
        shown.into_iter().chain(target).chain(inflight)
    }

    fn free(&mut self, atlas: &mut BuddyAtlas) {
        for r in self.rects() {
            atlas.free(r);
        }
        *self = Self::default();
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Face {
    stat: Layer,
    dyn_: Layer,
}

#[derive(Clone, Debug, Default)]
struct Light {
    faces: [Face; FACES],
    /// Side of its static tile set (0: none).
    tile_px: u16,
    /// The wanted side the set was made for: a new wanted side allocates again.
    made_for: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Static,
    Dynamic,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    light: LightId,
    face: usize,
    which: Which,
    draw: Draw,
    content: u64,
    cost: u32,
    priority: f32,
}

/// Atlas sizes and the tile range (from the `shadow.lamp.atlas.*` tunables).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AtlasSizes {
    pub static_px: u16,
    pub live_px: u16,
    pub min_tile: u16,
    pub max_tile: u16,
}

/// The policy: per-face records, the queue, the two atlases.
#[derive(Debug)]
pub struct LocalShadows {
    sizes: AtlasSizes,
    static_atlas: BuddyAtlas,
    live_atlas: BuddyAtlas,
    lights: HashMap<LightId, Light>,
    frame: u64,
    stats: FrameStats,
}

impl LocalShadows {
    #[must_use]
    pub fn new(sizes: AtlasSizes) -> Self {
        Self {
            sizes,
            static_atlas: BuddyAtlas::new(sizes.static_px, sizes.min_tile, sizes.max_tile),
            live_atlas: BuddyAtlas::new(sizes.live_px, sizes.min_tile, sizes.max_tile),
            lights: HashMap::new(),
            frame: 0,
            stats: FrameStats::default(),
        }
    }

    /// New sizes drop every tile and record (the render side recreates its textures).
    pub fn configure(&mut self, sizes: AtlasSizes) {
        if sizes != self.sizes {
            *self = Self { frame: self.frame, ..Self::new(sizes) };
        }
    }

    /// The atlas textures were recreated: every draw is lost, every layer stale.
    pub fn lost(&mut self) {
        for light in self.lights.values_mut() {
            for face in &mut light.faces {
                for layer in [&mut face.stat, &mut face.dyn_] {
                    layer.drawn = None;
                    layer.inflight = None;
                }
            }
        }
    }

    #[must_use]
    pub fn stats(&self) -> FrameStats {
        self.stats
    }

    /// The plan number of the last [`Self::plan`] (echoed by the render world's reports).
    #[must_use]
    pub fn frame(&self) -> u64 {
        self.frame
    }

    /// A render-world report for `plan`: the faces whose static / dynamic draw of that plan came
    /// out complete. Draws of that plan not in the masks are unconfirmed and drawn again.
    pub fn report(&mut self, id: LightId, plan: u64, static_ok: u8, dynamic_ok: u8) {
        let Some(light) = self.lights.get_mut(&id) else { return };
        for (f, face) in light.faces.iter_mut().enumerate() {
            let bit = 1 << f;
            settle(&mut face.stat, plan, static_ok & bit != 0, &mut self.static_atlas, true, &mut self.stats);
            settle(&mut face.dyn_, plan, dynamic_ok & bit != 0, &mut self.live_atlas, false, &mut self.stats);
        }
    }

    /// One frame: forget lights not in `lights`, give tile sets in importance order, find stale
    /// layers, draw them in queue order within `budget` casters (`None`: unlimited, a door fade at
    /// black), and return each light's plan.
    pub fn plan(&mut self, lights: &[LightInput], budget: Option<u32>) -> Vec<(LightId, LightPlan)> {
        self.frame += 1;
        let frame = self.frame;
        let mut stats = FrameStats { unconfirmed: self.stats.unconfirmed, ..FrameStats::default() };
        self.stats.unconfirmed = 0;

        // Lights that left the budget free their tiles.
        let gone: Vec<LightId> = self.lights.keys().filter(|id| !lights.iter().any(|l| l.id == **id)).copied().collect();
        for id in gone {
            if let Some(mut light) = self.lights.remove(&id) {
                for face in &mut light.faces {
                    face.stat.free(&mut self.static_atlas);
                    face.dyn_.free(&mut self.live_atlas);
                }
            }
        }

        // Layers no longer wanted give their tiles back; then tile sets, most important first.
        for input in lights {
            let light = self.lights.entry(input.id).or_default();
            for (f, fi) in input.faces.iter().enumerate() {
                let face = &mut light.faces[f];
                expire(&mut face.stat, frame, &mut self.static_atlas, true, &mut stats);
                expire(&mut face.dyn_, frame, &mut self.live_atlas, false, &mut stats);
                let want = wants(input, fi, face);
                if !want.stat {
                    face.stat.free(&mut self.static_atlas);
                }
                if !want.keep_dyn {
                    face.dyn_.free(&mut self.live_atlas);
                }
            }
        }
        let mut order: Vec<&LightInput> = lights.iter().collect();
        order.sort_by(|a, b| b.importance.total_cmp(&a.importance).then(a.id.cmp(&b.id)));
        for input in &order {
            let light = self.lights.get_mut(&input.id).expect("light entered above");
            let needed = mask(|f| !input.moving && input.faces[f].statics.any());
            allocate(light, needed, input.tile_px, self.sizes.min_tile, &mut self.static_atlas, &mut stats);
        }

        let candidates = self.candidates(lights);
        let plans = self.draw(candidates, lights, budget, frame, &mut stats);
        self.finish(lights, plans, stats)
    }

    /// Stale layers this frame.
    fn candidates(&self, lights: &[LightInput]) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        for input in lights {
            let light = &self.lights[&input.id];
            for (f, fi) in input.faces.iter().enumerate() {
                let face = &light.faces[f];
                let want = wants(input, fi, face);
                if want.stat && face.stat.target.is_some() {
                    let content = static_content(input, fi);
                    let current = face.stat.has(content) && face.stat.shown == face.stat.target
                        || face.stat.inflight.is_some_and(|i| i.content == content && Some(i.rect) == face.stat.target);
                    if !current {
                        candidates.push(Candidate {
                            light: input.id,
                            face: f,
                            which: Which::Static,
                            draw: Draw::Static,
                            content,
                            cost: fi.statics.count,
                            priority: priority(input.importance, face.stat.waited),
                        });
                    }
                }
                if let Some((draw, content, cost)) = want.dyn_ {
                    let size_ok = face.dyn_.shown.is_some_and(|r| r.size == light_tile(light, input));
                    if !(face.dyn_.has(content) && size_ok) && fi.seen {
                        candidates.push(Candidate {
                            light: input.id,
                            face: f,
                            which: Which::Dynamic,
                            draw,
                            content,
                            cost,
                            priority: priority(input.importance, face.dyn_.waited),
                        });
                    }
                }
            }
        }

        candidates
    }

    /// Draws `candidates` in queue order within `budget`: this frame's plans.
    fn draw(
        &mut self,
        mut candidates: Vec<Candidate>,
        lights: &[LightInput],
        budget: Option<u32>,
        frame: u64,
        stats: &mut FrameStats,
    ) -> HashMap<LightId, LightPlan> {
        candidates.sort_by(|a, b| b.priority.total_cmp(&a.priority).then(a.light.cmp(&b.light)).then(a.face.cmp(&b.face)));
        let wanted: HashMap<LightId, &LightInput> = lights.iter().map(|l| (l.id, l)).collect();
        let mut plans: HashMap<LightId, LightPlan> = HashMap::new();
        let mut spent = 0u32;
        for c in candidates {
            let light = self.lights.get_mut(&c.light).expect("candidate light");
            let tile = light_tile(light, wanted[&c.light]);
            let face = &mut light.faces[c.face];
            let fits = budget.is_none_or(|b| spent == 0 || spent.saturating_add(c.cost) <= b);
            let (layer, atlas) = match c.which {
                Which::Static => (&mut face.stat, &mut self.static_atlas),
                Which::Dynamic => (&mut face.dyn_, &mut self.live_atlas),
            };
            if !fits {
                layer.waited = layer.waited.saturating_add(1);
                stats.queued += 1;
                stats.oldest_wait = stats.oldest_wait.max(layer.waited);
                continue;
            }
            let rect = match c.which {
                Which::Static => layer.target,
                Which::Dynamic => live_rect(layer, tile, self.sizes.min_tile, atlas),
            };
            let Some(rect) = rect else {
                stats.no_tile += 1;
                layer.waited = layer.waited.saturating_add(1);
                continue;
            };
            // Same content already in this rect (stale only by size, and no other tile free).
            if layer.has(c.content) && layer.shown == Some(rect) {
                continue;
            }
            spent = spent.saturating_add(c.cost);
            stats.cost = spent;
            layer.waited = 0;
            // A replaced unconfirmed dynamic rect goes back, unless it is the one drawn into.
            if let Some(old) = layer.inflight.take()
                && old.rect != rect
                && Some(old.rect) != layer.shown
                && Some(old.rect) != layer.target
            {
                atlas.free(old.rect);
            }
            layer.inflight = Some(Inflight { plan: frame, content: c.content, rect });
            let plan = plans.entry(c.light).or_default();
            match c.which {
                Which::Static => {
                    stats.static_draws += 1;
                    plan.draw_static_rects[c.face] = Some(rect);
                }
                Which::Dynamic => {
                    stats.dynamic_draws += 1;
                    if rect.size < tile {
                        stats.downsized += 1;
                    }
                    // The live rect is sampled the frame it is drawn: the old one goes back now.
                    if let Some(old) = layer.shown.filter(|old| *old != rect) {
                        atlas.free(old);
                    }
                    layer.shown = Some(rect);
                }
            }
            plan.draws[c.face] = c.draw;
        }

        plans
    }

    /// Each light's plan from its records, and the frame's gauges.
    fn finish(
        &mut self,
        lights: &[LightInput],
        mut plans: HashMap<LightId, LightPlan>,
        mut stats: FrameStats,
    ) -> Vec<(LightId, LightPlan)> {
        let mut out = Vec::with_capacity(lights.len());
        for input in lights {
            let light = &self.lights[&input.id];
            let mut plan = plans.remove(&input.id).unwrap_or_default();
            let mut ready = true;
            for (f, fi) in input.faces.iter().enumerate() {
                let face = &light.faces[f];
                plan.static_rects[f] = face.stat.shown;
                plan.live_rects[f] = face.dyn_.shown;
                // A face counts once it shows a drawn layer; an unseen face with only dynamic
                // casters (its layer waits) does not hold the fade back.
                let has_casters = fi.statics.any() || fi.dynamics.any();
                let needed = has_casters && (fi.seen || (!input.moving && fi.statics.any()));
                if needed && face.stat.drawn.is_none() && face.dyn_.shown.is_none() {
                    ready = false;
                }
            }
            if light.tile_px > 0 && light.tile_px < input.tile_px {
                stats.downsized += 1;
            }
            plan.ready = ready;
            stats.lights += 1;
            stats.ready_lights += u32::from(ready);
            out.push((input.id, plan));
        }
        stats.static_fill = self.static_atlas.occupancy();
        stats.live_fill = self.live_atlas.occupancy();
        self.stats = stats;
        out
    }
}

/// The tile side a light's layers use: its static set's, else the wanted one.
fn light_tile(light: &Light, input: &LightInput) -> u16 {
    if light.tile_px > 0 { light.tile_px } else { input.tile_px }
}

/// Gives `light` one static tile per `needed` face, all of one side (§3.5): the wanted side, else
/// the next smaller ones; a light that fits nowhere keeps the set it has (or none: unshadowed).
/// A set already covering the faces at the side made for `want` is kept as is.
fn allocate(light: &mut Light, needed: u8, want: u16, min: u16, atlas: &mut BuddyAtlas, stats: &mut FrameStats) {
    let covered = (0..FACES).all(|f| needed & (1 << f) == 0 || light.faces[f].stat.target.is_some());
    if needed == 0 || (covered && light.made_for == want) {
        return;
    }
    let mut size = want;
    while size >= min.max(1) {
        // Faces whose target already has this side keep it; the others get a new tile.
        let mut fresh: Vec<(usize, AtlasRect)> = Vec::new();
        let mut ok = true;
        for f in (0..FACES).filter(|f| needed & (1 << f) != 0) {
            if light.faces[f].stat.target.is_some_and(|t| t.size == size) {
                continue;
            }
            let Some(r) = atlas.alloc(size) else {
                ok = false;
                break;
            };
            fresh.push((f, r));
        }
        if ok {
            for (f, r) in fresh {
                let layer = &mut light.faces[f].stat;
                // An old target never shown and not in flight goes back.
                if let Some(old) = layer.target.filter(|t| Some(*t) != layer.shown && layer.inflight.is_none_or(|i| i.rect != *t)) {
                    atlas.free(old);
                }
                layer.target = Some(r);
            }
            light.tile_px = size;
            light.made_for = want;
            return;
        }
        for (_, r) in fresh {
            atlas.free(r);
        }
        size /= 2;
    }
    // Fits nowhere: keep what it has, try again when the wanted side changes.
    light.made_for = want;
    if !covered {
        stats.no_tile += 1;
    }
}

/// What a face wants this frame.
struct Wants {
    stat: bool,
    /// Keep the dynamic layer's tile (drawn or only shown while the static layer catches up).
    keep_dyn: bool,
    /// The dynamic layer to draw: mode, content, cost.
    dyn_: Option<(Draw, u64, u32)>,
}

fn wants(input: &LightInput, fi: &FaceInput, face: &Face) -> Wants {
    let stat = !input.moving && fi.statics.any();
    let all = Casters { hash: mix(fi.statics.hash, fi.dynamics.hash), count: fi.statics.count + fi.dynamics.count };
    let static_valid = stat && face.stat.drawn == Some(static_content(input, fi));
    let dyn_ = if input.moving {
        all.any().then(|| (Draw::DynamicAll, dynamic_content(input.pose, Draw::DynamicAll, all.hash, 0), all.count))
    } else if fi.dynamics.any() {
        Some(if static_valid {
            let base = face.stat.drawn.unwrap_or(0);
            (Draw::DynamicOverStatic, dynamic_content(input.pose, Draw::DynamicOverStatic, fi.dynamics.hash, base), fi.dynamics.count + 1)
        } else {
            (Draw::DynamicAll, dynamic_content(input.pose, Draw::DynamicAll, all.hash, 0), all.count)
        })
    } else {
        None
    };
    // A light put down keeps showing its moving-path depth until its static layer is valid.
    let handing_over = !input.moving && face.dyn_.shown.is_some() && stat && !static_valid;
    Wants { stat, keep_dyn: dyn_.is_some() || handing_over, dyn_ }
}

fn static_content(input: &LightInput, fi: &FaceInput) -> u64 {
    mix(mix(input.pose, fi.statics.hash), 0x5354)
}

fn dynamic_content(pose: u64, draw: Draw, casters: u64, base: u64) -> u64 {
    mix(mix(mix(pose, casters), base), draw as u64)
}

fn priority(importance: f32, waited: u32) -> f32 {
    #[allow(clippy::cast_precision_loss)]
    let wait = waited as f32;
    importance.max(f32::MIN_POSITIVE) * (1.0 + wait)
}

/// The Live Atlas rect a dynamic draw goes into: its rect if it has the wanted side, else a new
/// tile of that side or the next smaller ones, else its rect (nothing else free).
fn live_rect(layer: &Layer, want: u16, min: u16, atlas: &mut BuddyAtlas) -> Option<AtlasRect> {
    let mut size = want;
    while size >= min.max(1) {
        if layer.shown.is_some_and(|r| r.size == size) {
            return layer.shown;
        }
        if let Some(r) = atlas.alloc(size) {
            return Some(r);
        }
        size /= 2;
    }
    layer.shown
}

/// Applies a report to a layer's inflight draw of `plan`.
fn settle(layer: &mut Layer, plan: u64, ok: bool, atlas: &mut BuddyAtlas, is_static: bool, stats: &mut FrameStats) {
    let Some(i) = layer.inflight.filter(|i| i.plan == plan) else { return };
    layer.inflight = None;
    if !ok {
        // A static target replaced while this draw was in flight goes back.
        if is_static && Some(i.rect) != layer.target && Some(i.rect) != layer.shown {
            atlas.free(i.rect);
        }
        stats.unconfirmed += 1;
        return;
    }
    if is_static {
        // The drawn rect is shown now; the one it replaces goes back unless it is the target.
        if let Some(old) = layer.shown.filter(|old| *old != i.rect && Some(*old) != layer.target) {
            atlas.free(old);
        }
        layer.shown = Some(i.rect);
    }
    layer.drawn = Some(i.content);
}

/// A draw whose report never came counts as unconfirmed.
fn expire(layer: &mut Layer, frame: u64, atlas: &mut BuddyAtlas, is_static: bool, stats: &mut FrameStats) {
    if let Some(i) = layer.inflight
        && frame.saturating_sub(i.plan) > MAX_INFLIGHT_FRAMES
    {
        settle(layer, i.plan, false, atlas, is_static, stats);
    }
}

/// Order-dependent 64-bit mix (splitmix64 finaliser over `a ^ rotated b`).
#[must_use]
pub fn mix(a: u64, b: u64) -> u64 {
    let mut z = a ^ b.rotate_left(29).wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
