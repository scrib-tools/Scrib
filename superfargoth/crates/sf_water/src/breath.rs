//! The breath rule (SW-7, `swimming.md` "Breath and drowning"): a body under water holds its
//! breath for a while, then takes damage every tick until it surfaces; out of the water (or
//! breathing water) the breath comes back. Pure and Bevy-free; a game system calls [`step`] each
//! fixed tick with what it knows about the body and applies the returned damage to its health.
//!
//! Industry: a breath timer then damage over time (GTA, Skyrim); `OpenMW`'s drowning
//! (`apps/openmw/mwmechanics/actors.cpp:1011-1036` @4337f4cd): the timer is clamped at 0, damage
//! every tick it is 0, a knocked-out body with its feet in water loses its breath at once. The
//! refill over [`BreathParams::refill_s`] is the modern side; `refill_s = 0` is the classic
//! instant refill.

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

use crate::query::Immersion;

/// Gameplay metadata shared by every breath tunable (host-authoritative, dev scope, live).
const fn gp(d: Def<f32>) -> Def<f32> {
    d.scope(Scope::Dev).net(Net::Gameplay).lifetime(Lifetime::Live)
}

/// `swim.breath.hold_s`: [`BreathParams::hold_s`].
pub const HOLD_S: Def<f32> = gp(def!("swim.breath.hold_s" = 20.0_f32)
    .range(1.0, 600.0)
    .unit(Unit::Seconds)
    .help("Breath: seconds a submerged body holds its breath before it starts drowning (a game adapter sets it from its own rule)")
    .source(Source::Reference("OpenMW drowning, 20 s default breath, apps/openmw/mwmechanics/actors.cpp:1022-1036")));

/// `swim.breath.refill_s`: [`BreathParams::refill_s`].
pub const REFILL_S: Def<f32> = gp(def!("swim.breath.refill_s" = 2.0_f32)
    .range(0.0, 30.0)
    .unit(Unit::Seconds)
    .help("Breath: seconds an empty breath takes to refill out of the water (0 = full at once, the classic rule)")
    .source(Source::Guess));

/// `swim.breath.damage_per_s`: [`BreathParams::damage_per_s`].
pub const DAMAGE_PER_S: Def<f32> = gp(def!("swim.breath.damage_per_s" = 3.0_f32)
    .range(0.0, 100.0)
    .unit(Unit::None)
    .help("Breath: health lost per second while drowning (out of breath under water)")
    .source(Source::Reference("OpenMW drowning damage, apps/openmw/mwmechanics/actors.cpp:1032")));

/// `swim.breath.submerged_fraction`: [`BreathParams::submerged_fraction`].
pub const SUBMERGED_FRACTION: Def<f32> = gp(def!("swim.breath.submerged_fraction" = 1.1_f32)
    .range(0.5, 1.5)
    .unit(Unit::Ratio)
    .help("Breath: a body is submerged once the surface is this share of its height above its feet")
    .source(Source::Reference("OpenMW swim height test, apps/openmw/mwworld/worldimp.cpp:2130-2157")));

/// The breath tunables (the game's tunables table registers them, as `swim::TUNABLES`).
pub const TUNABLES: &[&dyn sf_tunables::AnyDef] =
    &[&HOLD_S, &REFILL_S, &DAMAGE_PER_S, &SUBMERGED_FRACTION];

/// The breath rule's settings. Every value is a tunable (`tunables.md`): unit and range in its doc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BreathParams {
    /// `swim.breath.hold_s`: seconds of breath when full, range 1-600, default 20 (Reference:
    /// `OpenMW`'s default; a game adapter sets it from its own rule).
    pub hold_s: f32,
    /// `swim.breath.refill_s`: seconds from empty to full out of the water, range 0-30, default 2
    /// (Guess; 0 = full at once, the classic rule).
    pub refill_s: f32,
    /// `swim.breath.damage_per_s`: health lost per second while drowning, range 0-100, default 3
    /// (Reference: `OpenMW`).
    pub damage_per_s: f32,
    /// `swim.breath.submerged_fraction`: the surface this share of the body's height above its
    /// feet counts as submerged, ratio, range 0.5-1.5, default 1.1 (Reference: `OpenMW`).
    pub submerged_fraction: f32,
}

impl Default for BreathParams {
    fn default() -> Self {
        Self {
            hold_s: HOLD_S.default_value(),
            refill_s: REFILL_S.default_value(),
            damage_per_s: DAMAGE_PER_S.default_value(),
            submerged_fraction: SUBMERGED_FRACTION.default_value(),
        }
    }
}

/// A body's breath: seconds left before it drowns (full = [`BreathParams::hold_s`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breath {
    /// Seconds of breath left, 0..=`hold_s`.
    pub left_s: f32,
}

impl Breath {
    /// A full breath.
    #[must_use]
    pub fn full(p: &BreathParams) -> Self {
        Self { left_s: p.hold_s }
    }

    /// The breath is full (a game system may drop its state then).
    #[must_use]
    pub fn is_full(&self, p: &BreathParams) -> bool {
        self.left_s >= p.hold_s
    }
}

/// What the game knows about a body this tick.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BreathInput {
    /// The body is under water ([`submerged`]).
    pub submerged: bool,
    /// A water-breathing effect runs on the body (summed magnitude > 0).
    pub water_breathing: bool,
    /// The body is knocked out with its feet under the surface (`Immersion::depth > 0`).
    pub knocked_out_in_water: bool,
}

/// The body is under water: the surface is at least `submerged_fraction x height` above its
/// lowest point. A dry body (depth ≤ 0 or NaN) is never submerged.
#[must_use]
pub fn submerged(immersion: &Immersion, height: f32, p: &BreathParams) -> bool {
    immersion.depth > 0.0 && immersion.depth >= p.submerged_fraction * height
}

/// One tick of the breath rule; returns the health the body loses this tick (0 or
/// `damage_per_s x dt`).
pub fn step(b: &mut Breath, input: BreathInput, p: &BreathParams, dt: f32) -> f32 {
    let dt = dt.max(0.0);
    let hold = p.hold_s.max(0.0);
    b.left_s = b.left_s.clamp(0.0, hold);
    let drowning_damage = p.damage_per_s.max(0.0) * dt;
    if input.water_breathing {
        refill(b, hold, p.refill_s, dt);
        return 0.0;
    }
    if input.knocked_out_in_water {
        b.left_s = 0.0;
        return drowning_damage;
    }
    if input.submerged {
        b.left_s = (b.left_s - dt).max(0.0);
        return if b.left_s <= 0.0 { drowning_damage } else { 0.0 };
    }
    refill(b, hold, p.refill_s, dt);
    0.0
}

fn refill(b: &mut Breath, hold: f32, refill_s: f32, dt: f32) {
    b.left_s = if refill_s > 0.0 { (b.left_s + hold / refill_s * dt).min(hold) } else { hold };
}
