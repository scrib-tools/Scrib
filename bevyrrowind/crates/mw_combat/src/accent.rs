//! Attack accents (`AN34b`; `docs/specs/combat-clips.md` "Per-phase rate and accents"): two one-frame additive key
//! poses per Morrowind melee section, laid over the swing to push its extremes. `antic` is the section's `Max Attack`
//! pose over its `Start` pose: it rises to [`ACCENT_ANTIC`] by `Max Attack` (held there while a charge holds the
//! playhead) and falls to 0 at `Hit`. `over` is the `Hit` pose over the `Max Attack` pose: it rises from `Max Attack`
//! to [`ACCENT_OVER`] at `Hit` and falls to 0 over [`ACCENT_OVER_S`] of clip time after it. Presentation only: the
//! weights are graph parameters (`mw_graphs::build::accent_param`) and never feed gameplay.
//!
//! Times are clip seconds from the section's `Start` (the strike slot's clock, carried on through the follow slot).

use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};

/// Peak weight of the anticipation accent (`Max Attack` over `Start`).
pub const ACCENT_ANTIC: Def<f32> = def!(float "mw.combat.clips.accent.antic" = 0.25)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: weight of the wind-up accent (the Max Attack pose pushed further) at Max Attack")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// Peak weight of the overshoot accent (`Hit` over `Max Attack`), at `Hit`.
pub const ACCENT_OVER: Def<f32> = def!(float "mw.combat.clips.accent.over" = 0.2)
    .range(0.0, 1.0)
    .unit(Unit::Ratio)
    .help("Morrowind attack clips: weight of the strike overshoot accent (the Hit pose pushed further) at Hit")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// How long the overshoot accent takes to fall back to 0 after `Hit`, clip seconds.
pub const ACCENT_OVER_S: Def<f32> = def!(float "mw.combat.clips.accent.over_s" = 0.12)
    .range(0.0, 1.0)
    .unit(Unit::Seconds)
    .help("Morrowind attack clips: the strike overshoot accent fades out over this long after Hit")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// The tunables of this module, for registration.
pub const TUNABLES: [&Def<f32>; 3] = [&ACCENT_ANTIC, &ACCENT_OVER, &ACCENT_OVER_S];

/// The accent tunables' values ([`Default`]: the declared defaults).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccentParams {
    pub antic: f32,
    pub over: f32,
    pub over_s: f32,
}

impl Default for AccentParams {
    fn default() -> Self {
        Self::from_values(Def::default_value)
    }
}

impl AccentParams {
    /// The params with each of [`TUNABLES`] read by `read` (live values: the tunables store).
    pub fn from_values(read: impl Fn(&Def<f32>) -> f32) -> Self {
        Self { antic: read(&ACCENT_ANTIC), over: read(&ACCENT_OVER), over_s: read(&ACCENT_OVER_S) }
    }
}

/// A section's accent keys, clip seconds from its `Start`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AccentKeys {
    pub max_attack: f32,
    pub hit: f32,
}

/// Below this many seconds a ramp is a step (a section whose `Max Attack` sits on its `Start` or `Hit`).
// tunables: const (float slack on key times, not a feel knob)
const STEP_S: f32 = 1e-4;

/// `0..1` eased (smoothstep) as `x` goes from `a` to `b`; a step at `a` when the span is empty.
fn ease(x: f32, a: f32, b: f32) -> f32 {
    if b - a <= STEP_S {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let u = ((x - a) / (b - a)).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

/// The `(antic, over)` weights at clip time `t` (seconds from the section's `Start`). Always finite and in
/// `0..=` the tunable peaks; keys out of order (`hit` before `max_attack`) give 0.
pub fn accent_weights(keys: AccentKeys, t: f32, p: AccentParams) -> (f32, f32) {
    let AccentKeys { max_attack: m, hit: h } = keys;
    if !(t.is_finite() && m.is_finite() && h.is_finite()) || h < m || m < 0.0 {
        return (0.0, 0.0);
    }
    let antic = if t < h { p.antic * ease(t, 0.0, m) * (1.0 - ease(t, m, h)) } else { 0.0 };
    let over = if t <= h { p.over * ease(t, m, h) } else { p.over * (1.0 - ease(t, h, h + p.over_s.max(0.0))) };
    // A step span reads as "already past" at its key: Max Attack on Start holds antic from 0.
    let antic = if m <= STEP_S && t < h { p.antic * (1.0 - ease(t, m, h)) } else { antic };
    (antic, over)
}

#[cfg(test)]
#[allow(clippy::float_cmp)] // exact by design: the weights hit their keys bit for bit
mod tests {
    use super::*;

    /// `WeaponOneHand` slash (male, `AN32a` digest): `Max Attack` 0.333 s, `Hit` 0.6 s after `Start`.
    const SLASH: AccentKeys = AccentKeys { max_attack: 0.333, hit: 0.6 };
    const P: AccentParams = AccentParams { antic: 0.25, over: 0.2, over_s: 0.12 };

    #[test]
    fn weights_at_the_keys() {
        assert_eq!(accent_weights(SLASH, 0.0, P), (0.0, 0.0));
        assert_eq!(accent_weights(SLASH, 0.333, P), (0.25, 0.0));
        assert_eq!(accent_weights(SLASH, 0.6, P), (0.0, 0.2));
        assert_eq!(accent_weights(SLASH, 0.73, P), (0.0, 0.0));
        assert_eq!(accent_weights(SLASH, 2.0, P), (0.0, 0.0));
        // Halfway through the strike both are half way (smoothstep is symmetric).
        let (a, o) = accent_weights(SLASH, f32::midpoint(0.333, 0.6), P);
        assert!((a - 0.125).abs() < 1e-6 && (o - 0.1).abs() < 1e-6, "{a} {o}");
    }

    #[test]
    fn a_held_charge_holds_the_wind_up() {
        // C3b holds the playhead at Max Attack: the accent stays at its peak.
        for _ in 0..10 {
            assert_eq!(accent_weights(SLASH, SLASH.max_attack, P).0, 0.25);
        }
    }

    #[test]
    fn zero_weights_and_bad_keys_are_quiet() {
        let off = AccentParams { antic: 0.0, over: 0.0, over_s: 0.12 };
        for i in 0..=100 {
            #[allow(clippy::cast_precision_loss)]
            let t = i as f32 * 0.01;
            assert_eq!(accent_weights(SLASH, t, off), (0.0, 0.0));
            let (a, o) = accent_weights(SLASH, t, P);
            assert!((0.0..=0.25).contains(&a) && (0.0..=0.2).contains(&o), "t {t}: {a} {o}");
        }
        assert_eq!(accent_weights(AccentKeys { max_attack: 0.5, hit: 0.4 }, 0.45, P), (0.0, 0.0));
        assert_eq!(accent_weights(SLASH, f32::NAN, P), (0.0, 0.0));
        // Degenerate spans: Max Attack on Start, Hit on Max Attack, no fade out.
        let (a, o) = accent_weights(AccentKeys { max_attack: 0.0, hit: 0.3 }, 0.0, P);
        assert!(a == 0.25 && o == 0.0, "{a} {o}");
        assert_eq!(accent_weights(AccentKeys { max_attack: 0.3, hit: 0.3 }, 0.3, P), (0.0, 0.2));
        assert_eq!(accent_weights(SLASH, 0.6001, AccentParams { over_s: 0.0, ..P }), (0.0, 0.0));
    }
}
