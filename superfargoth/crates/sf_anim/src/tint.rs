//! Physics tint, the Bevy-free part (`docs/specs/physics-tint.md`, `AN40a`): short physics-shaped motion over the
//! animation. A tint asks the game's active-ragdoll provider to follow the clip at lowered strength for 0.3-3 s while
//! the shown pose blends toward its bodies per region; the root, the graph, the ops and gameplay stay the animation's.
//!
//! - Requests ([`TintRequest`]) name a [`TintKind`] and an intensity; the curve is the kind's [`TintProfile`]
//!   (UE's named physical-animation profiles), all of them tunables (`anim.tint.<kind>.*`, [`TUNABLES`]).
//! - [`sample`]: the envelope, pure in time: the bodies' strength dips and comes back to the clip before the physics
//!   weight leaves, so the hand-back has no pop.
//! - [`gate`]: preset, provider, held, tier, distance, cooldown, cap (spec "Gate, cap, ranking").
//! - [`TintBook`]: every root's tint and cooldown and the state table (spec "States and transitions"). Roots are
//!   opaque `u64` keys (the Bevy layer uses `Entity::to_bits`); maps are ordered, so the same inputs on the same ticks
//!   give the same states on every machine.

use std::collections::BTreeMap;

use glam::Vec3;
use sf_tunables::{AnyDef, Def, Unit, def};

/// What kind of tint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TintKind {
    /// A medium or large blow: the upper body gives and comes back.
    Stagger,
    /// A leg gives way mid-stride (injury).
    Stumble,
    /// A drunk lurch.
    Sway,
    /// An exhausted sag.
    Sag,
}

impl TintKind {
    pub const ALL: [Self; 4] = [Self::Stagger, Self::Stumble, Self::Sway, Self::Sag];

    /// Lower-case name, as in the tunables (`anim.tint.<name>.*`) and the fallback slot aliases.
    pub fn name(self) -> &'static str {
        match self {
            Self::Stagger => "stagger",
            Self::Stumble => "stumble",
            Self::Sway => "sway",
            Self::Sag => "sag",
        }
    }
}

/// Body regions a tint shows (a bit set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TintRegions(pub u8);

impl TintRegions {
    pub const EMPTY: Self = Self(0);
    pub const SPINE: Self = Self(1);
    pub const NECK: Self = Self(1 << 1);
    pub const ARM_L: Self = Self(1 << 2);
    pub const ARM_R: Self = Self(1 << 3);
    pub const LEG_L: Self = Self(1 << 4);
    pub const LEG_R: Self = Self(1 << 5);
    pub const UPPER: Self = Self(Self::SPINE.0 | Self::NECK.0 | Self::ARM_L.0 | Self::ARM_R.0);
    pub const LEGS: Self = Self(Self::LEG_L.0 | Self::LEG_R.0);
    pub const WHOLE: Self = Self(Self::UPPER.0 | Self::LEGS.0);

    #[must_use]
    pub fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0 && other.0 != 0
    }

    pub fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
}

/// Request priority, ascending; takeovers rank above all, outside this enum.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TintPriority {
    #[default]
    State,
    Injury,
    Hit,
}

/// The blow a tint starts with. `point` is relative to the character's root (world axes, m): the Bevy-free layer
/// carries no world position (spec deviation recorded in "Design").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintImpulse {
    pub point: Vec3,
    /// N s, world axes.
    pub impulse: Vec3,
    /// The struck joint, when the host knows it.
    pub joint: Option<u16>,
}

/// A request for a tint on one root.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintRequest {
    pub kind: TintKind,
    /// Empty: the profile's.
    pub regions: TintRegions,
    /// 0-1; 0 asks for nothing (the A/B arm of a host's intensity tunable).
    pub intensity: f32,
    /// State kinds: how long to hold (at most `max_s`); `None`: the profile's.
    pub hold_s: Option<f32>,
    pub impulse: Option<TintImpulse>,
    /// Lean heading, or zero.
    pub direction: Vec3,
    pub priority: TintPriority,
    pub tick: u64,
    pub seed: u32,
}

impl TintRequest {
    /// A request with the profile's regions and hold, no impulse, no lean.
    pub fn new(kind: TintKind, intensity: f32, priority: TintPriority, tick: u64) -> Self {
        Self {
            kind,
            regions: TintRegions::EMPTY,
            intensity,
            hold_s: None,
            impulse: None,
            direction: Vec3::ZERO,
            priority,
            tick,
            seed: 0,
        }
    }
}

/// A kind's curve (s, and 0-1 shares).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintEnvelope {
    pub attack_s: f32,
    pub hold_s: f32,
    /// The last part of the hold over which the strength comes back to 1.
    pub recover_s: f32,
    pub release_s: f32,
    /// Physics share at full intensity.
    pub weight: f32,
    /// Body strength at full intensity (1 = on the clip).
    pub dip: f32,
}

impl TintEnvelope {
    /// Seconds from the start to the weight back at 0 on the natural curve.
    pub fn length(&self) -> f32 {
        self.attack_s + self.hold_s + self.release_s
    }
}

/// What a refused tint plays instead.
#[derive(Clone, Debug, PartialEq)]
pub enum TintFallback {
    /// An additive layer slot alias (content, `tint.fallback.<kind>`); an unmapped alias plays the `HitReact` kick.
    Additive { slot: String },
    /// The graph's `HitReact` kick at this gain.
    HitReact { gain: f32 },
    None,
}

/// A kind's profile.
#[derive(Clone, Debug, PartialEq)]
pub struct TintProfile {
    pub envelope: TintEnvelope,
    pub regions: TintRegions,
    /// The legs' share of the weight.
    pub legs_weight: f32,
    /// Multiplies the request's impulse on the bodies.
    pub impulse_gain: f32,
    pub fallback: TintFallback,
}

/// The four profiles (tunables `anim.tint.<kind>.*`).
#[derive(Clone, Debug, PartialEq)]
pub struct TintSet {
    pub stagger: TintProfile,
    pub stumble: TintProfile,
    pub sway: TintProfile,
    pub sag: TintProfile,
}

impl TintSet {
    pub fn get(&self, kind: TintKind) -> &TintProfile {
        match kind {
            TintKind::Stagger => &self.stagger,
            TintKind::Stumble => &self.stumble,
            TintKind::Sway => &self.sway,
            TintKind::Sag => &self.sag,
        }
    }

    pub fn get_mut(&mut self, kind: TintKind) -> &mut TintProfile {
        match kind {
            TintKind::Stagger => &mut self.stagger,
            TintKind::Stumble => &mut self.stumble,
            TintKind::Sway => &mut self.sway,
            TintKind::Sag => &mut self.sag,
        }
    }
}

impl Default for TintSet {
    fn default() -> Self {
        let kinds = KIND_DEFS.map(|k| k.profile());
        let [stagger, stumble, sway, sag] = kinds;
        Self { stagger, stumble, sway, sag }
    }
}

/// The envelope at one time: the physics share of the shown pose and the bodies' strength.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintSample {
    pub weight: f32,
    /// 1 = on the clip.
    pub strength: f32,
}

impl TintSample {
    /// Nothing: weight 0, strength 1.
    pub const REST: Self = Self { weight: 0.0, strength: 1.0 };

    fn lerp(self, to: Self, k: f32) -> Self {
        let k = k.clamp(0.0, 1.0);
        Self { weight: self.weight + (to.weight - self.weight) * k, strength: self.strength + (to.strength - self.strength) * k }
    }
}

fn ramp(t: f32, over: f32) -> f32 {
    if over <= 0.0 { 1.0 } else { (t / over).clamp(0.0, 1.0) }
}

/// The envelope `e` at `t_s` seconds since the tint's bodies were ready, at `intensity` (0-1). `end`: the time the
/// release began (`None`: at the hold's end). Strength falls from 1 to `1 - intensity·(1 - dip)` over the attack,
/// holds, and comes back to 1 over the last `recover_s` of the hold; the weight rises to `intensity·weight` over the
/// attack, holds and falls to 0 over `release_s`.
pub fn sample(e: &TintEnvelope, intensity: f32, t_s: f32, end: Option<f32>) -> TintSample {
    let i = intensity.clamp(0.0, 1.0);
    let peak = TintSample { weight: i * e.weight, strength: 1.0 - i * (1.0 - e.dip) };
    let release_at = end.unwrap_or(e.attack_s + e.hold_s).max(0.0);
    if t_s >= release_at {
        return held(e, peak, release_at).lerp(TintSample::REST, ramp(t_s - release_at, e.release_s));
    }
    held(e, peak, t_s)
}

/// The curve before any release: attack, hold, strength recovery over the hold's last `recover_s`.
fn held(e: &TintEnvelope, peak: TintSample, t_s: f32) -> TintSample {
    if t_s < e.attack_s {
        return TintSample::REST.lerp(peak, ramp(t_s, e.attack_s));
    }
    let hold_end = e.attack_s + e.hold_s;
    let recover = e.recover_s.min(e.hold_s);
    let k = if recover > 0.0 { ramp(t_s - (hold_end - recover), recover) } else { f32::from(u8::from(t_s >= hold_end)) };
    TintSample { weight: peak.weight, strength: peak.strength + (1.0 - peak.strength) * k }
}

/// Why a tint ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TintEnd {
    Time,
    Recovered,
    Promoted,
    Preempted,
    OffScreen,
    Unloaded,
    Failed,
}

/// Why a request was refused (the fallback plays on the same tick).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    Preset,
    Unsupported,
    Held,
    Tier,
    Distance,
    Cooldown,
    Cap,
    /// A running tint of another kind at a higher or equal priority (spec addition: the state table leaves the case
    /// open).
    Busy,
}

/// A root's tint state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TintState {
    Requested,
    Active,
    Ending { from: f32, release_s: f32 },
    Done(TintEnd),
    Refused(Refusal),
}

/// What the host knows about the root at a request.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateInput {
    /// A provider can tint this character.
    pub capable: bool,
    /// Physics holds the body (a takeover or a ragdoll).
    pub held: bool,
    /// Animation LOD tier, 0 = A0.
    pub tier: u8,
    /// Camera distance, m.
    pub distance_m: f32,
    /// Ranking among tints: `pixels·significance` (higher stays longer).
    pub score: f32,
    /// Live takeovers (counted against the cap).
    pub takeovers: usize,
}

impl Default for GateInput {
    fn default() -> Self {
        // tunables: const (a neutral input for hosts and tests: capable, unheld, at the camera; not a feel or cost knob)
        Self { capable: true, held: false, tier: 0, distance_m: 0.0, score: 1.0, takeovers: 0 }
    }
}

/// The scheduling tunables (`anim.tint.*`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintSettings {
    pub enabled: bool,
    /// Tints plus live takeovers; also the provider's agent pool size.
    pub cap: u32,
    pub max_tier: u32,
    pub max_distance_m: f32,
    pub distance_hysteresis_m: f32,
    pub cooldown_s: f32,
    pub preempt_release_s: f32,
    pub abort_blend_s: f32,
    pub max_s: f32,
    pub step_divisor: u32,
    pub band_min_ns: f32,
    pub band_max_ns: f32,
}

impl Default for TintSettings {
    fn default() -> Self {
        Self {
            enabled: ENABLED.default_value(),
            cap: CAP.default_value(),
            max_tier: MAX_TIER.default_value(),
            max_distance_m: MAX_DISTANCE_M.default_value(),
            distance_hysteresis_m: DISTANCE_HYSTERESIS_M.default_value(),
            cooldown_s: COOLDOWN_S.default_value(),
            preempt_release_s: PREEMPT_RELEASE_S.default_value(),
            abort_blend_s: ABORT_BLEND_S.default_value(),
            max_s: MAX_S.default_value(),
            step_divisor: STEP_DIVISOR.default_value(),
            band_min_ns: BAND_MIN_NS.default_value(),
            band_max_ns: BAND_MAX_NS.default_value(),
        }
    }
}

/// The gate for a new tint, in order (spec "Gate order"). `cooling`: the root's cooldown runs; `active`: tints not
/// done.
///
/// # Errors
/// The first check that fails.
pub fn gate(g: &GateInput, s: &TintSettings, cooling: bool, active: usize) -> Result<(), Refusal> {
    if !s.enabled {
        return Err(Refusal::Preset);
    }
    if !g.capable {
        return Err(Refusal::Unsupported);
    }
    if g.held {
        return Err(Refusal::Held);
    }
    if u32::from(g.tier) > s.max_tier {
        return Err(Refusal::Tier);
    }
    if g.distance_m > s.max_distance_m {
        return Err(Refusal::Distance);
    }
    if cooling {
        return Err(Refusal::Cooldown);
    }
    if active + g.takeovers >= s.cap as usize {
        return Err(Refusal::Cap);
    }
    Ok(())
}

/// How a request was taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admitted {
    /// A new tint (Active; its clock waits for the provider's ready).
    New,
    /// The same kind again: intensity the higher of the two, hold extended, impulse re-applied.
    Refreshed,
    /// Another kind at a higher priority (or a request on an ending tint): the new profile, the envelope restarted
    /// from the current sample.
    Switched,
}

#[derive(Clone, Debug)]
struct Run {
    kind: TintKind,
    regions: TintRegions,
    intensity: f32,
    priority: TintPriority,
    score: f32,
    envelope: TintEnvelope,
    /// Seconds since ready (the clock waits until then).
    t: f32,
    ready: bool,
    /// The sample a switch restarted from (the attack starts there instead of at rest).
    from: Option<TintSample>,
    /// The release: the sample it starts from, seconds since, its length and why.
    ending: Option<(TintSample, f32, f32, TintEnd)>,
}

impl Run {
    fn new(kind: TintKind, req: &TintRequest, profile: &TintProfile, score: f32, s: &TintSettings) -> Self {
        let mut envelope = profile.envelope;
        if let Some(h) = req.hold_s {
            envelope.hold_s = h.max(0.0);
        }
        envelope.hold_s = envelope.hold_s.min((s.max_s - envelope.attack_s - envelope.release_s).max(0.0));
        let regions = if req.regions.is_empty() { profile.regions } else { req.regions };
        Self {
            kind,
            regions,
            intensity: req.intensity.clamp(0.0, 1.0),
            priority: req.priority,
            score,
            envelope,
            t: 0.0,
            ready: false,
            from: None,
            ending: None,
        }
    }

    fn sample(&self) -> TintSample {
        if let Some((from, t, over, _)) = self.ending {
            return from.lerp(TintSample::REST, ramp(t, over));
        }
        let natural = sample(&self.envelope, self.intensity, self.t, None);
        match self.from {
            Some(from) if self.t < self.envelope.attack_s => {
                let peak = sample(&self.envelope, self.intensity, self.envelope.attack_s, None);
                from.lerp(peak, ramp(self.t, self.envelope.attack_s))
            }
            _ => natural,
        }
    }

    fn start_release(&mut self, over: f32, why: TintEnd) {
        if self.ending.is_none() {
            self.ending = Some((self.sample(), 0.0, over, why));
        }
    }
}

/// One root's tint as the host sees it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TintView {
    pub kind: TintKind,
    pub regions: TintRegions,
    pub intensity: f32,
    pub sample: TintSample,
    pub ready: bool,
    pub ending: bool,
}

/// Every root's tint and cooldown (module docs).
#[derive(Clone, Debug, Default)]
pub struct TintBook {
    runs: BTreeMap<u64, Run>,
    /// Seconds of cooldown left per root.
    cooldown: BTreeMap<u64, f32>,
}

impl TintBook {
    /// Tints not done (ending ones count: their bodies still step).
    pub fn active(&self) -> usize {
        self.runs.len()
    }

    pub fn view(&self, root: u64) -> Option<TintView> {
        self.runs.get(&root).map(|r| TintView {
            kind: r.kind,
            regions: r.regions,
            intensity: r.intensity,
            sample: r.sample(),
            ready: r.ready,
            ending: r.ending.is_some(),
        })
    }

    pub fn roots(&self) -> impl Iterator<Item = u64> + '_ {
        self.runs.keys().copied()
    }

    pub fn cooling(&self, root: u64) -> bool {
        self.cooldown.contains_key(&root)
    }

    fn cool(&mut self, root: u64, s: &TintSettings) {
        if s.cooldown_s > 0.0 {
            self.cooldown.insert(root, s.cooldown_s);
        }
    }

    /// A request (spec state table). A refusal starts the cooldown (not on `Cooldown` itself).
    ///
    /// # Errors
    /// The refusal; the host plays the kind's fallback on the same tick.
    pub fn request(&mut self, root: u64, req: &TintRequest, profile: &TintProfile, g: &GateInput, s: &TintSettings) -> Result<Admitted, Refusal> {
        if !s.enabled {
            return Err(Refusal::Preset);
        }
        if let Some(run) = self.runs.get_mut(&root) {
            if run.ending.is_none() && run.kind == req.kind {
                run.intensity = run.intensity.max(req.intensity.clamp(0.0, 1.0));
                let most = (s.max_s - run.envelope.attack_s - run.envelope.release_s).max(0.0);
                let wanted = (run.t - run.envelope.attack_s).max(0.0) + req.hold_s.unwrap_or(profile.envelope.hold_s);
                run.envelope.hold_s = run.envelope.hold_s.max(wanted).min(most);
                run.priority = run.priority.max(req.priority);
                return Ok(Admitted::Refreshed);
            }
            if run.ending.is_none() && req.priority <= run.priority {
                return Err(Refusal::Busy);
            }
            let from = run.sample();
            let ready = run.ready;
            let mut next = Run::new(req.kind, req, profile, g.score, s);
            (next.from, next.ready) = (Some(from), ready);
            *run = next;
            return Ok(Admitted::Switched);
        }
        let refused = gate(g, s, self.cooling(root), self.runs.len());
        if let Err(r) = refused {
            if r != Refusal::Cooldown {
                self.cool(root, s);
            }
            return Err(r);
        }
        self.runs.insert(root, Run::new(req.kind, req, profile, g.score, s));
        Ok(Admitted::New)
    }

    /// The provider readied the root's bodies: its envelope clock starts.
    pub fn ready(&mut self, root: u64) {
        if let Some(r) = self.runs.get_mut(&root) {
            r.ready = true;
        }
    }

    /// A takeover claims a root (`root`: its own tint is promoted at once) and the live takeovers now number
    /// `takeovers`: over the cap, the lowest-ranked tints release over `preempt_release_s` (never refused, a
    /// takeover preempts). Returns the roots whose state changed.
    pub fn takeover_started(&mut self, root: u64, takeovers: usize, s: &TintSettings) -> Vec<(u64, TintState)> {
        let mut out = Vec::new();
        if self.runs.remove(&root).is_some() {
            self.cool(root, s);
            out.push((root, TintState::Done(TintEnd::Promoted)));
        }
        loop {
            let live = self.runs.values().filter(|r| r.ending.is_none()).count();
            if live + takeovers <= s.cap as usize {
                break;
            }
            let lowest = self
                .runs
                .iter()
                .filter(|(_, r)| r.ending.is_none())
                .min_by(|a, b| a.1.priority.cmp(&b.1.priority).then(a.1.score.total_cmp(&b.1.score)).then(b.0.cmp(a.0)))
                .map(|(k, _)| *k);
            let Some(k) = lowest else { break };
            let r = self.runs.get_mut(&k).expect("listed");
            r.start_release(s.preempt_release_s, TintEnd::Preempted);
            out.push((k, TintState::Ending { from: r.sample().weight, release_s: s.preempt_release_s }));
        }
        out
    }

    /// Ends a root's tint: `Time`, `Recovered` and `Preempted` release from the current weight (the kind's
    /// `release_s`; `Preempted`: `preempt_release_s`), every other reason is done at once (bodies dropped this tick).
    pub fn end(&mut self, root: u64, why: TintEnd, s: &TintSettings) -> Option<TintState> {
        let run = self.runs.get_mut(&root)?;
        match why {
            TintEnd::Time | TintEnd::Recovered | TintEnd::Preempted => {
                let over = if why == TintEnd::Preempted { s.preempt_release_s } else { run.envelope.release_s };
                run.start_release(over, why);
                Some(TintState::Ending { from: run.sample().weight, release_s: over })
            }
            _ => {
                self.runs.remove(&root);
                self.cool(root, s);
                Some(TintState::Done(why))
            }
        }
    }

    /// One fixed step of `dt` s: clocks of ready tints, holds over, releases done, cooldowns. Returns the roots whose
    /// state changed (`Ending`, `Done`), in root order.
    pub fn advance(&mut self, dt: f32, s: &TintSettings) -> Vec<(u64, TintState)> {
        self.cooldown.retain(|_, left| {
            *left -= dt;
            *left > 1e-6
        });
        let mut out = Vec::new();
        let mut done = Vec::new();
        for (&root, run) in &mut self.runs {
            if !run.ready {
                continue;
            }
            run.t += dt;
            if let Some((_, t, over, why)) = &mut run.ending {
                *t += dt;
                if *t >= *over - 1e-6 {
                    done.push((root, *why));
                }
                continue;
            }
            if run.t >= run.envelope.attack_s + run.envelope.hold_s - 1e-6 {
                run.start_release(run.envelope.release_s, TintEnd::Time);
                out.push((root, TintState::Ending { from: run.sample().weight, release_s: run.envelope.release_s }));
                if run.envelope.release_s <= 0.0 {
                    done.push((root, TintEnd::Time));
                }
            }
        }
        for (root, why) in done {
            self.runs.remove(&root);
            self.cool(root, s);
            out.push((root, TintState::Done(why)));
        }
        out
    }
}

// --- Tunables --------------------------------------------------------------------------------------------------

pub const ENABLED: Def<bool> = def!(bool "anim.tint.enabled" = true)
    .help("Physics tints on (Classic preset: off, every request plays its fallback)")
    .source(sf_tunables::Source::Owner("2026-11-26 decision 10"));
pub const CAP: Def<u32> = def!(count "anim.tint.cap" = 5)
    .range(0, 16)
    .unit(Unit::Count)
    .help("Tinted bodies plus live physics takeovers at once; also the provider's pre-built agent pool")
    .source(sf_tunables::Source::Measured("physics 2026-12-01 AN40b count test"));
pub const MAX_TIER: Def<u32> = def!(count "anim.tint.max_tier" = 1)
    .range(0, 1)
    .help("Highest animation LOD tier that gets a tint (0 = A0, 1 = A1)")
    .source(sf_tunables::Source::Owner("2026-11-26 decision 10"));
pub const MAX_DISTANCE_M: Def<f32> = def!(float "anim.tint.gate.max_distance_m" = 15.0)
    .range(0.0, 40.0)
    .unit(Unit::Meters)
    .help("Camera distance beyond which a tint is refused (its fallback plays)");
pub const DISTANCE_HYSTERESIS_M: Def<f32> = def!(float "anim.tint.gate.distance_hysteresis_m" = 3.0)
    .range(0.0, 10.0)
    .unit(Unit::Meters)
    .help("A running tint continues this much past the distance gate");
pub const COOLDOWN_S: Def<f32> = def!(float "anim.tint.cooldown_s" = 1.0)
    .range(0.0, 5.0)
    .unit(Unit::Seconds)
    .help("After a tint ends or is refused, the root takes no new tint for this long (no flicker)");
pub const PREEMPT_RELEASE_S: Def<f32> = def!(float "anim.tint.preempt_release_s" = 0.15)
    .range(0.05, 0.5)
    .unit(Unit::Seconds)
    .help("Release of a tint a takeover over the cap preempts");
pub const ABORT_BLEND_S: Def<f32> = def!(float "anim.tint.abort_blend_s" = 0.3)
    .range(0.1, 0.5)
    .unit(Unit::Seconds)
    .help("Inertialization out of a failed tint's shown pose")
    .source(sf_tunables::Source::Reference("mw_delirium_bevy HAND_BACK_BLEND"));
pub const MAX_S: Def<f32> = def!(float "anim.tint.max_s" = 3.0)
    .range(0.5, 6.0)
    .unit(Unit::Seconds)
    .help("Longest tint, attack to released (refreshes and state holds are clamped to it)");
pub const STEP_DIVISOR: Def<u32> = def!(count "anim.tint.step_divisor" = 1)
    .range(1, 4)
    .unit(Unit::Count)
    .help("Fixed ticks per provider step (raise if the tint cost is over budget)");
pub const BAND_MIN_NS: Def<f32> = def!(float "anim.tint.band.min_ns" = 10.0)
    .range(1.0, 30.0)
    .help("Physics impulse (N s) from which a hit on a capable character asks for a Stagger instead of the HitReact kick")
    .source(sf_tunables::Source::Measured("mw_delirium_bevy HitRules::takeover"));
pub const BAND_MAX_NS: Def<f32> = def!(float "anim.tint.band.max_ns" = 25.0)
    .range(10.0, 100.0)
    .help("Physics impulse (N s) from which the hit goes to the game's takeover instead of a Stagger (10 = today's behaviour, the A/B arm)");

/// One kind's eight profile tunables.
pub struct KindDefs {
    pub kind: TintKind,
    pub attack_s: Def<f32>,
    pub hold_s: Def<f32>,
    pub recover_s: Def<f32>,
    pub release_s: Def<f32>,
    pub weight: Def<f32>,
    pub dip: Def<f32>,
    pub legs_weight: Def<f32>,
    pub impulse_gain: Def<f32>,
    /// The profile's regions (not a tunable: a choice per kind, spec "Types").
    pub regions: TintRegions,
}

impl KindDefs {
    /// The profile at the defaults.
    pub fn profile(&self) -> TintProfile {
        TintProfile {
            envelope: TintEnvelope {
                attack_s: self.attack_s.default_value(),
                hold_s: self.hold_s.default_value(),
                recover_s: self.recover_s.default_value(),
                release_s: self.release_s.default_value(),
                weight: self.weight.default_value(),
                dip: self.dip.default_value(),
            },
            regions: self.regions,
            legs_weight: self.legs_weight.default_value(),
            impulse_gain: self.impulse_gain.default_value(),
            fallback: TintFallback::Additive { slot: format!("tint.fallback.{}", self.kind.name()) },
        }
    }
}

macro_rules! kind_defs {
    ($kind:ident, $name:literal, $regions:expr, $a:expr, $h:expr, $rc:expr, $rl:expr, $w:expr, $d:expr, $l:expr, $g:expr) => {
        KindDefs {
            kind: TintKind::$kind,
            attack_s: Def::<f32>::new(concat!("anim.tint.", $name, ".attack_s"), $a)
                .at(file!(), line!())
                .range(0.0, 3.0)
                .unit(Unit::Seconds)
                .help("Seconds the tint takes to reach its weight and dip"),
            hold_s: Def::<f32>::new(concat!("anim.tint.", $name, ".hold_s"), $h)
                .at(file!(), line!())
                .range(0.0, 3.0)
                .unit(Unit::Seconds)
                .help("Seconds the tint holds after the attack (the strength recovers over its last part)"),
            recover_s: Def::<f32>::new(concat!("anim.tint.", $name, ".recover_s"), $rc)
                .at(file!(), line!())
                .range(0.0, 3.0)
                .unit(Unit::Seconds)
                .help("Last seconds of the hold over which the bodies come back to full strength (on the clip)"),
            release_s: Def::<f32>::new(concat!("anim.tint.", $name, ".release_s"), $rl)
                .at(file!(), line!())
                .range(0.0, 3.0)
                .unit(Unit::Seconds)
                .help("Seconds the physics weight takes to fall back to 0"),
            weight: Def::<f32>::new(concat!("anim.tint.", $name, ".weight"), $w)
                .at(file!(), line!())
                .range(0.0, 1.0)
                .unit(Unit::Ratio)
                .help("Physics share of the shown pose at full intensity"),
            dip: Def::<f32>::new(concat!("anim.tint.", $name, ".dip"), $d)
                .at(file!(), line!())
                .range(0.0, 1.0)
                .unit(Unit::Ratio)
                .help("Body strength at full intensity (1 = stays on the clip)"),
            legs_weight: Def::<f32>::new(concat!("anim.tint.", $name, ".legs_weight"), $l)
                .at(file!(), line!())
                .range(0.0, 1.0)
                .unit(Unit::Ratio)
                .help("The legs' share of the physics weight (0 keeps foot plants exact)"),
            impulse_gain: Def::<f32>::new(concat!("anim.tint.", $name, ".impulse_gain"), $g)
                .at(file!(), line!())
                .range(0.0, 2.0)
                .unit(Unit::Ratio)
                .help("Multiplies the request's impulse on the bodies"),
            regions: $regions,
        }
    };
}

/// Per kind, spec "Tunables" table (all Guess until `ANIM-14` and `AN38`).
pub const KIND_DEFS: [KindDefs; 4] = [
    kind_defs!(Stagger, "stagger", TintRegions::UPPER, 0.05, 0.35, 0.25, 0.3, 0.8, 0.3, 0.0, 0.5),
    kind_defs!(Stumble, "stumble", TintRegions::WHOLE, 0.1, 0.6, 0.3, 0.4, 0.7, 0.4, 0.3, 0.3),
    kind_defs!(Sway, "sway", TintRegions::UPPER, 0.3, 1.0, 0.4, 0.6, 0.6, 0.5, 0.0, 0.0),
    kind_defs!(Sag, "sag", TintRegions::WHOLE, 0.4, 1.5, 0.4, 0.6, 0.7, 0.35, 0.25, 0.0),
];

macro_rules! kind_list {
    ($($i:literal),*) => {
        [$(
            &KIND_DEFS[$i].attack_s as &dyn AnyDef, &KIND_DEFS[$i].hold_s, &KIND_DEFS[$i].recover_s, &KIND_DEFS[$i].release_s,
            &KIND_DEFS[$i].weight, &KIND_DEFS[$i].dip, &KIND_DEFS[$i].legs_weight, &KIND_DEFS[$i].impulse_gain,
        )*]
    };
}

const KIND_TUNABLES: [&dyn AnyDef; 32] = kind_list!(0, 1, 2, 3);

/// The scheduling tunables, then every kind's (44).
pub const TUNABLES: &[&dyn AnyDef] = &[
    &ENABLED,
    &CAP,
    &MAX_TIER,
    &MAX_DISTANCE_M,
    &DISTANCE_HYSTERESIS_M,
    &COOLDOWN_S,
    &PREEMPT_RELEASE_S,
    &ABORT_BLEND_S,
    &MAX_S,
    &STEP_DIVISOR,
    &BAND_MIN_NS,
    &BAND_MAX_NS,
    KIND_TUNABLES[0], KIND_TUNABLES[1], KIND_TUNABLES[2], KIND_TUNABLES[3], KIND_TUNABLES[4], KIND_TUNABLES[5], KIND_TUNABLES[6], KIND_TUNABLES[7],
    KIND_TUNABLES[8], KIND_TUNABLES[9], KIND_TUNABLES[10], KIND_TUNABLES[11], KIND_TUNABLES[12], KIND_TUNABLES[13], KIND_TUNABLES[14], KIND_TUNABLES[15],
    KIND_TUNABLES[16], KIND_TUNABLES[17], KIND_TUNABLES[18], KIND_TUNABLES[19], KIND_TUNABLES[20], KIND_TUNABLES[21], KIND_TUNABLES[22], KIND_TUNABLES[23],
    KIND_TUNABLES[24], KIND_TUNABLES[25], KIND_TUNABLES[26], KIND_TUNABLES[27], KIND_TUNABLES[28], KIND_TUNABLES[29], KIND_TUNABLES[30], KIND_TUNABLES[31],
];
