//! Local light shadows, the policy core (spec `docs/specs/local-shadows.md` v2, slice L1). Bevy-free.
//!
//! Every face of every shadowed light keeps a record of what it last drew. **One rule:** a layer
//! is redrawn when what it would draw now (its content key: light pose, caster hash, mode) differs
//! from what it last drew, or its tile size differs from the one wanted; until the new draw lands,
//! the face keeps showing its last draw. **One queue:** stale layers are drawn in order of
//! `importance × (1 + frames waited)`, static layers within a draw budget per frame, so nothing
//! starves; a dynamic layer never waits for the budget (it is drawn the frame its casters change,
//! BG-116). **One draw per face per frame:** a stale static layer takes its face for one frame, the
//! dynamic layer is drawn the next (BG-235).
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

pub use tunables::{DRAWS_PER_FRAME, FIT_FILL, FIT_HYSTERESIS, MOVER_REDRAW, QUEUE_FLOOR, STATIC_FACES_PER_FRAME, TUNABLES, V2};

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
    /// Casters drawn, static and dynamic layers (the budget limits the static ones).
    pub cost: u32,
    /// Stale layers left waiting.
    pub queued: u32,
    /// Longest wait of a stale layer, frames.
    pub oldest_wait: u32,
    /// Draws whose report came back unconfirmed (or never came), since the start.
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
    /// Static tile side granted by the fit (0: none).
    tile_px: u16,
    /// Live tile side granted by the fit (0: none).
    live_px: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Which {
    Static,
    Dynamic,
}

/// Who draws first when both layers of a face are stale: a face draws one layer a frame (§3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Turn {
    /// A dynamic layer that shows nothing yet, or gave its last frame to the static layer.
    OwedDynamic,
    Static,
    /// Any other dynamic layer: its last draw stays shown if the static layer takes the face.
    Dynamic,
}

#[derive(Clone, Copy, Debug)]
struct Candidate {
    light: LightId,
    face: usize,
    which: Which,
    turn: Turn,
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

/// How tile sides are fitted into the atlases and how the queue ages (`shadow.lamp.atlas.fit_*`,
/// `shadow.lamp.queue_floor`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    /// Share of each atlas the granted sides may fill.
    pub fill: f32,
    /// Incumbent bonus in the upgrade order, and the room margin before every side grows back.
    pub hysteresis: f32,
    /// Least share of the frame's top importance a stale layer queues with.
    pub queue_floor: f32,
}

impl Default for Fit {
    fn default() -> Self {
        Self {
            fill: FIT_FILL.default_value(),
            hysteresis: FIT_HYSTERESIS.default_value(),
            queue_floor: QUEUE_FLOOR.default_value(),
        }
    }
}

/// What the static layers may draw in one frame. The first stale one always draws. A face costs the
/// render thread its views, bind groups and passes whatever it holds, so casters alone do not bound a
/// frame: outdoors, where a face holds a few batches, a resize of every lamp drew some 30 faces at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DrawBudget {
    /// `shadow.lamp.draws_per_frame`.
    pub casters: u32,
    /// `shadow.lamp.static_faces_per_frame`.
    pub faces: u32,
}

/// The policy: per-face records, the queue, the two atlases.
#[derive(Debug)]
pub struct LocalShadows {
    sizes: AtlasSizes,
    fit: Fit,
    hold_movers: bool,
    static_atlas: BuddyAtlas,
    live_atlas: BuddyAtlas,
    lights: HashMap<LightId, Light>,
    /// Octaves every wanted side is halved by to fit (§3.5), per atlas.
    static_level: u32,
    live_level: u32,
    frame: u64,
    stats: FrameStats,
}

impl LocalShadows {
    #[must_use]
    pub fn new(sizes: AtlasSizes) -> Self {
        Self {
            sizes,
            fit: Fit::default(),
            hold_movers: false,
            static_atlas: BuddyAtlas::new(sizes.static_px, sizes.min_tile, sizes.max_tile).with_reserve_texels(reserve(sizes)),
            live_atlas: BuddyAtlas::new(sizes.live_px, sizes.min_tile, sizes.max_tile).with_reserve_texels(reserve(sizes)),
            lights: HashMap::new(),
            static_level: 0,
            live_level: 0,
            frame: 0,
            stats: FrameStats::default(),
        }
    }

    /// New sizes drop every tile and record (the render side recreates its textures).
    pub fn configure(&mut self, sizes: AtlasSizes) {
        if sizes != self.sizes {
            *self = Self { frame: self.frame, fit: self.fit, hold_movers: self.hold_movers, ..Self::new(sizes) };
        }
    }

    /// The fit and queue tunables (live).
    pub fn set_fit(&mut self, fit: Fit) {
        self.fit = fit;
    }

    /// `shadow.lamp.mover_redraw.enabled` off (live): a still light's dynamic layer keeps its last draw while its casters move.
    /// It is drawn once more when the hold begins, when the first caster comes and when what lies under it changes. A moving
    /// light still draws every frame: its layer holds the world around it too.
    pub fn set_hold_movers(&mut self, hold: bool) {
        self.hold_movers = hold;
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
    /// layers, draw them in queue order, static ones within `budget` (`None`: unlimited, a door
    /// fade at black), and return each light's plan.
    pub fn plan(&mut self, lights: &[LightInput], budget: Option<DrawBudget>) -> Vec<(LightId, LightPlan)> {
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

        // Layers no longer wanted give their tiles back.
        let min = self.sizes.min_tile.max(1);
        let mut live_faces = Vec::with_capacity(lights.len());
        for input in lights {
            let light = self.lights.entry(input.id).or_default();
            let mut keep_live = 0u32;
            for (f, fi) in input.faces.iter().enumerate() {
                let face = &mut light.faces[f];
                expire(&mut face.stat, frame, &mut self.static_atlas, true, &mut stats);
                expire(&mut face.dyn_, frame, &mut self.live_atlas, false, &mut stats);
                let want = wants(input, fi, face, self.hold_movers);
                if !want.stat {
                    face.stat.free(&mut self.static_atlas);
                }
                if want.keep_dyn {
                    keep_live += 1;
                } else {
                    face.dyn_.free(&mut self.live_atlas);
                }
            }
            live_faces.push(keep_live);
        }

        // Sides that fit both atlases (§3.5), then the tile sets, most important first.
        let needed: Vec<u8> = lights.iter().map(needed_static).collect();
        let static_demand: Vec<Demand> = lights
            .iter()
            .zip(&needed)
            .map(|(l, n)| Demand {
                importance: l.importance,
                want: l.tile_px.max(min),
                faces: n.count_ones(),
                current: self.lights[&l.id].tile_px,
            })
            .collect();
        let static_cap = capacity(&self.static_atlas, self.fit.fill);
        let (static_sides, level) = fit(&static_demand, static_cap, min, self.fit.hysteresis, self.static_level);
        self.static_level = level;
        let live_demand: Vec<Demand> = lights
            .iter()
            .zip(&static_sides)
            .zip(&live_faces)
            .map(|((l, &side), &faces)| Demand {
                importance: l.importance,
                // A still light's live tile starts as a copy of its static tile: never larger.
                want: if side > 0 && !l.moving { side } else { l.tile_px.max(min) },
                faces,
                current: self.lights[&l.id].live_px,
            })
            .collect();
        let live_cap = capacity(&self.live_atlas, self.fit.fill);
        let (live_sides, level) = fit(&live_demand, live_cap, min, self.fit.hysteresis, self.live_level);
        self.live_level = level;
        let mut order: Vec<usize> = (0..lights.len()).collect();
        order.sort_by(|&a, &b| lights[b].importance.total_cmp(&lights[a].importance).then(lights[a].id.cmp(&lights[b].id)));
        // Faces with no tile first (a face without one shows no shadow), then resizes.
        for resize in [false, true] {
            for &i in &order {
                let light = self.lights.get_mut(&lights[i].id).expect("light entered above");
                allocate(light, needed[i], static_sides[i], min, resize, &mut self.static_atlas, &mut stats);
            }
        }
        for i in order {
            let light = self.lights.get_mut(&lights[i].id).expect("light entered above");
            light.live_px = live_sides[i];
            if static_sides[i] < static_demand[i].want && needed[i] != 0 || live_sides[i] < live_demand[i].want && live_faces[i] > 0 {
                stats.downsized += 1;
            }
        }

        let candidates = self.candidates(lights);
        let plans = self.draw(candidates, budget, frame, &mut stats);
        self.finish(lights, plans, stats)
    }

    /// Stale layers this frame.
    fn candidates(&self, lights: &[LightInput]) -> Vec<Candidate> {
        let mut candidates = Vec::new();
        let top = lights.iter().map(|l| l.importance).fold(0.0_f32, f32::max);
        for input in lights {
            let light = &self.lights[&input.id];
            // Importance as a share of the frame's top, floored: every layer's wait is bounded.
            let share = if top > 0.0 { input.importance / top } else { 1.0 };
            let rank = share.max(self.fit.queue_floor).min(1.0);
            for (f, fi) in input.faces.iter().enumerate() {
                let face = &light.faces[f];
                let want = wants(input, fi, face, self.hold_movers);
                if want.stat && face.stat.target.is_some() {
                    let content = static_content(input, fi);
                    let current = face.stat.has(content) && face.stat.shown == face.stat.target
                        || face.stat.inflight.is_some_and(|i| i.content == content && Some(i.rect) == face.stat.target);
                    if !current {
                        candidates.push(Candidate {
                            light: input.id,
                            face: f,
                            which: Which::Static,
                            turn: Turn::Static,
                            draw: Draw::Static,
                            content,
                            cost: fi.statics.count,
                            priority: priority(rank, face.stat.waited),
                        });
                    }
                }
                if let Some((draw, content, cost)) = want.dyn_ {
                    let size_ok = face.dyn_.shown.is_some_and(|r| r.size == light.live_px);
                    // A still light whose static layer is on its way: the face keeps its last
                    // dynamic draw until it can draw over the static copy, instead of drawing every
                    // caster (all its statics) each frame an animated caster moves.
                    let await_static = draw == Draw::DynamicAll && !input.moving && want.stat && face.stat.target.is_some() && face.dyn_.shown.is_some();
                    if !(face.dyn_.has(content) && size_ok) && fi.seen && !await_static {
                        candidates.push(Candidate {
                            light: input.id,
                            face: f,
                            which: Which::Dynamic,
                            turn: if face.dyn_.shown.is_none() || face.dyn_.waited > 0 { Turn::OwedDynamic } else { Turn::Dynamic },
                            draw,
                            content,
                            cost,
                            priority: priority(rank, face.dyn_.waited),
                        });
                    }
                }
            }
        }

        candidates
    }

    /// Draws `candidates` in queue order, static layers within `budget`: this frame's plans. A
    /// face draws one layer a frame (the plan and the render view hold one, §3.4): when both are
    /// stale the static one takes the face and the dynamic one is drawn the next frame ([`Turn`]).
    fn draw(
        &mut self,
        mut candidates: Vec<Candidate>,
        budget: Option<DrawBudget>,
        frame: u64,
        stats: &mut FrameStats,
    ) -> HashMap<LightId, LightPlan> {
        candidates.sort_by(|a, b| {
            a.turn.cmp(&b.turn).then(b.priority.total_cmp(&a.priority)).then(a.light.cmp(&b.light)).then(a.face.cmp(&b.face))
        });
        let mut plans: HashMap<LightId, LightPlan> = HashMap::new();
        let (mut spent, mut static_spent) = (0u32, 0u32);
        for c in candidates {
            let light = self.lights.get_mut(&c.light).expect("candidate light");
            let tile = light.live_px;
            let face = &mut light.faces[c.face];
            let taken = plans.get(&c.light).is_some_and(|p| p.draws[c.face] != Draw::None);
            // A dynamic layer is drawn the frame its casters change: only static layers wait (BG-116:
            // a carried item or a walking NPC whose face waited moved in steps). HDRP's mixed cached
            // shadows render dynamic casters each frame over the cached static map; S&box's moved
            // lights bypass its update budget. The budget is the static layers' own (BG-235: movers
            // alone cost ten budgets in a busy room, which left one static layer a frame), and the
            // first one always draws, so nothing starves.
            let fits = c.which == Which::Dynamic
                || budget.is_none_or(|b| {
                    stats.static_draws == 0 || stats.static_draws < b.faces && static_spent.saturating_add(c.cost) <= b.casters
                });
            let (layer, atlas) = match c.which {
                Which::Static => (&mut face.stat, &mut self.static_atlas),
                Which::Dynamic => (&mut face.dyn_, &mut self.live_atlas),
            };
            if taken || !fits {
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
            if c.which == Which::Static {
                static_spent = static_spent.saturating_add(c.cost);
            }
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

/// Faces of a still light that need a static tile.
fn needed_static(input: &LightInput) -> u8 {
    mask(|f| !input.moving && input.faces[f].statics.any())
}

/// One light's demand on one atlas (§3.5).
#[derive(Clone, Copy, Debug)]
struct Demand {
    importance: f32,
    /// Wanted side, a power of two at least the smallest tile.
    want: u16,
    /// Faces that need a tile of that side.
    faces: u32,
    /// Side granted last frame (0: none).
    current: u16,
}

/// Room only a shrinking tile may take (one largest tile): a face that shrinks needs its new tile
/// while its old one is still shown, so without it a full atlas could never shrink (census
/// 2026-11-30: grants made while few faces had statics filled the atlas, then nothing moved).
fn reserve(sizes: AtlasSizes) -> u64 {
    u64::from(sizes.max_tile).pow(2)
}

/// The texels the granted sides of an atlas may fill (`shadow.lamp.atlas.fit_fill`), never the
/// shrink reserve.
fn capacity(atlas: &BuddyAtlas, fill: f32) -> u64 {
    #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cap = (atlas.total_texels() as f64 * f64::from(fill.clamp(0.0, 1.0))) as u64;
    cap.min(atlas.total_texels().saturating_sub(atlas.reserved_texels()))
}

fn texels(side: u16, faces: u32) -> u64 {
    u64::from(side).pow(2) * u64::from(faces)
}

/// The side each light gets in one atlas (§3.5), and the level it fitted at. The URP rule
/// (`AdditionalLightsShadowAtlasLayout`): every wanted side is halved, all together, until the sum
/// of texels fits; below the smallest tile the least important lights hold none. Then the room
/// left upgrades lights one octave at a time, most important first, up to their wanted side.
/// Hysteresis (Godot keeps a slot's size until the change persists): the level drops (every side
/// grows) only once the larger sides fit `hysteresis` times over, and a light holding an upgraded
/// side ranks `hysteresis` times its importance, so sides do not flip as importance shifts.
fn fit(demands: &[Demand], cap: u64, min: u16, hysteresis: f32, level: u32) -> (Vec<u16>, u32) {
    let hysteresis = hysteresis.max(1.0);
    let base = |d: &Demand, k: u32| (d.want >> k.min(15)).max(min).min(d.want.max(min));
    let total = |k: u32| demands.iter().map(|d| texels(base(d, k), d.faces)).sum::<u64>();
    let top = demands.iter().map(|d| d.want).max().unwrap_or(min).max(min);
    let max_level = (top / min).max(1).ilog2();
    let mut k = level.min(max_level);
    while k < max_level && total(k) > cap {
        k += 1;
    }
    #[allow(clippy::cast_precision_loss)]
    let roomy = |k: u32| total(k) as f64 * f64::from(hysteresis) <= cap as f64;
    while k > 0 && roomy(k - 1) {
        k -= 1;
    }
    let mut sides: Vec<u16> = demands.iter().map(|d| base(d, k)).collect();
    let mut used = total(k);
    // Ranking with the incumbent's bonus: a light holding `side` (or more) counts more.
    let rank = |i: usize, side: u16| demands[i].importance * if demands[i].current >= side { hysteresis } else { 1.0 };
    if used > cap {
        // Even the smallest tiles do not fit: the least important hold none.
        let mut order: Vec<usize> = (0..demands.len()).filter(|&i| demands[i].faces > 0).collect();
        order.sort_by(|&a, &b| rank(a, min).total_cmp(&rank(b, min)).then(b.cmp(&a)));
        for i in order {
            if used <= cap {
                break;
            }
            used -= texels(sides[i], demands[i].faces);
            sides[i] = 0;
        }
        return (sides, k);
    }
    loop {
        let mut order: Vec<usize> = (0..demands.len()).filter(|&i| sides[i] > 0 && sides[i] < demands[i].want).collect();
        order.sort_by(|&a, &b| rank(b, sides[b] * 2).total_cmp(&rank(a, sides[a] * 2)).then(a.cmp(&b)));
        let mut grew = false;
        for i in order {
            let up = sides[i] * 2;
            let extra = texels(up, demands[i].faces) - texels(sides[i], demands[i].faces);
            if used + extra <= cap {
                sides[i] = up;
                used += extra;
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    (sides, k)
}

/// Gives each `needed` face of `light` a static target of `side` (§3.5). A face whose target has
/// another side gets a new one when the atlas has room and keeps showing its last draw until the
/// new target is drawn; without room it keeps its target and tries again next frame. A face with
/// no target at all takes the largest smaller tile free, so a new light is shadowed at once.
/// `side` 0 (no room even for the smallest tiles): the light holds none.
/// `resize`: this pass serves faces that have a target of another side, else faces without one.
fn allocate(light: &mut Light, needed: u8, side: u16, min: u16, resize: bool, atlas: &mut BuddyAtlas, stats: &mut FrameStats) {
    light.tile_px = side;
    for f in (0..FACES).filter(|f| needed & (1 << f) != 0) {
        let layer = &mut light.faces[f].stat;
        if layer.target.is_some() != resize {
            continue;
        }
        if side == 0 {
            layer.free(atlas);
            stats.no_tile += 1;
            continue;
        }
        if layer.target.is_some_and(|t| t.size == side) {
            continue;
        }
        // A shrinking face may take the reserve: it frees more than it takes once drawn.
        let shrinks = layer.target.is_some_and(|t| t.size > side);
        let fresh = if shrinks { atlas.alloc_handover(side) } else { atlas.alloc(side) }.or_else(|| {
            if layer.target.is_some() {
                return None;
            }
            let mut smaller = side / 2;
            while smaller >= min {
                if let Some(r) = atlas.alloc(smaller) {
                    return Some(r);
                }
                smaller /= 2;
            }
            None
        });
        match fresh {
            Some(r) => {
                // An old target never shown and not in flight goes back.
                if let Some(old) = layer.target.filter(|t| Some(*t) != layer.shown && layer.inflight.is_none_or(|i| i.rect != *t)) {
                    atlas.free(old);
                }
                layer.target = Some(r);
            }
            None if layer.target.is_none() => stats.no_tile += 1,
            None => {}
        }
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

fn wants(input: &LightInput, fi: &FaceInput, face: &Face, hold_movers: bool) -> Wants {
    // Held: the layer's content says that there are movers, not where they are.
    let dynamics = if hold_movers && !input.moving { Casters { hash: 0, ..fi.dynamics } } else { fi.dynamics };
    let stat = !input.moving && fi.statics.any();
    let all = Casters { hash: mix(fi.statics.hash, dynamics.hash), count: fi.statics.count + fi.dynamics.count };
    let static_valid = stat && face.stat.drawn == Some(static_content(input, fi));
    let dyn_ = if input.moving {
        all.any().then(|| (Draw::DynamicAll, dynamic_content(input.pose, Draw::DynamicAll, all.hash, 0), all.count))
    } else if fi.dynamics.any() {
        Some(if static_valid {
            let base = face.stat.drawn.unwrap_or(0);
            (Draw::DynamicOverStatic, dynamic_content(input.pose, Draw::DynamicOverStatic, dynamics.hash, base), fi.dynamics.count + 1)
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
        // A shrinking tile may take the reserve (its old one goes back as it is drawn).
        let shrinks = layer.shown.is_some_and(|r| r.size > size);
        if let Some(r) = if shrinks { atlas.alloc_handover(size) } else { atlas.alloc(size) } {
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
