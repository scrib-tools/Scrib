//! Two bodies that touch in a crowd: how hard, and what is left for the feet of each (brush.md "Design").
//!
//! Two equal weights that meet and don't bounce: the push is half a weight times the speed they met at along the line
//! between them, times what a body doesn't soften. A body's feet take what its own way toward the other leaves of it.

use glam::Vec3;
use sf_tunables::{AnyDef, Def, Net, Source, Unit, def};

// spec: superfargoth/docs/specs/brush.md
pub const ENABLED: Def<bool> = def!(bool "body.brush.enabled" = false)
    .help("People who touch give way with the shoulder, and with steps when the stumble is on; off: they only stop")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const GIVE: Def<f32> = def!(float "body.brush.give" = 0.7)
    .range(0.0, 1.0)
    .help("Share of a touch that reaches the other body; less: people soften it")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const LEAST_MPS: Def<f32> = def!(float "body.brush.least_mps" = 0.4)
    .range(0.0, 5.0)
    .help("Bodies that meet slower than this (m/s) don't notice")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const GAP_M: Def<f32> = def!(float "body.brush.gap_m" = 0.05)
    .range(0.0, 0.5)
    .unit(Unit::Meters)
    .help("How near two outlines count as touching")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const AGAIN_S: Def<f32> = def!(float "body.brush.again_s" = 0.8)
    .range(0.0, 10.0)
    .unit(Unit::Seconds)
    .help("How long two bodies are apart before they can touch anew")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const STEERED: Def<f32> = def!(float "body.brush.steered" = 0.6)
    .range(0.0, 1.0)
    .help("Share of a touch that moves the player and fighters; 0: they push and are not pushed")
    .source(Source::Guess)
    .net(Net::Gameplay);
pub const TRUNK_FULL_NS: Def<f32> = def!(float "body.brush.trunk_full_ns" = 120.0)
    .range(10.0, 1000.0)
    .help("Push (N s) that turns the trunk as far as a solid blow; more: shoulders move less")
    .source(Source::Guess)
    .net(Net::Presentation);
pub const WORD_NS: Def<f32> = def!(float "body.brush.word_ns" = 90.0)
    .range(0.0, 1000.0)
    .help("Push (N s) from which somebody the player runs into says an angry word; a walk is about 40, a sprint 180")
    .source(Source::Guess)
    .net(Net::Presentation);

/// This module's tunables (a game's catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED, &GIVE, &LEAST_MPS, &GAP_M, &AGAIN_S, &STEERED, &TRUNK_FULL_NS, &WORD_NS];

/// How bodies touch (the tunables above) and what each weighs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrushParams {
    pub give: f32,
    pub least: f32,
    pub gap: f32,
    pub again: f32,
    pub steered: f32,
    pub mass: f32,
}

impl Default for BrushParams {
    fn default() -> Self {
        Self {
            give: GIVE.default_value(),
            least: LEAST_MPS.default_value(),
            gap: GAP_M.default_value(),
            again: AGAIN_S.default_value(),
            steered: STEERED.default_value(),
            mass: crate::balance::MASS_KG.default_value(),
        }
    }
}

/// Two bodies that met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Touch {
    /// From the first to the second, level, unit.
    pub way: Vec3,
    /// How hard, N·s: on the second along `way`, on the first against it.
    pub push: f32,
    /// What the feet of the first and of the second take of it, N·s.
    pub feet: [f32; 2],
}

/// Whether two outlines are within `gap` of each other: `to` leads from the first's feet to the second's, `reach` is the sum of the radii.
#[must_use]
pub fn near(to: Vec3, reach: f32, gap: f32) -> bool {
    let far = reach + gap;
    to.y.abs() <= crate::mover::FLOOR_GAP_M && to.x * to.x + to.z * to.z <= far * far
}

/// What two bodies that are [`near`] each other do to one another, with the speeds they came at. `None`: they don't meet, or too slowly.
#[must_use]
pub fn touch(to: Vec3, came: [Vec3; 2], p: &BrushParams) -> Option<Touch> {
    let way = to.with_y(0.0).try_normalize()?;
    let toward = [came[0].dot(way), -came[1].dot(way)];
    let met = toward[0] + toward[1];
    if met < p.least || met <= 0.0 {
        return None;
    }
    let push = 0.5 * p.mass * met * p.give;
    let feet = toward.map(|own| (push - p.mass * own.max(0.0)).max(0.0));
    Some(Touch { way, push, feet })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn met(a: Vec3, b: Vec3) -> Option<Touch> {
        touch(Vec3::X * 0.6, [a, b], &BrushParams::default())
    }

    #[test]
    fn who_walks_into_somebody_pushes_them_and_is_not_pushed_back() {
        let t = met(Vec3::X * 1.4, Vec3::ZERO).expect("a touch");
        assert!(t.push > 0.0 && t.feet[0].abs() < 1e-6 && (t.feet[1] - t.push).abs() < 1e-6, "{t:?}");
        let run = met(Vec3::X * 6.0, Vec3::ZERO).expect("a touch");
        assert!(run.push > t.push * 3.0);
    }

    #[test]
    fn head_on_both_trunks_feel_it_and_nobody_steps_back() {
        let t = met(Vec3::X * 1.4, Vec3::X * -1.4).expect("a touch");
        assert!(t.push > 0.0 && t.feet.iter().all(|f| f.abs() < 1e-6), "{t:?}");
    }

    #[test]
    fn a_glance_is_less_than_a_full_hit_and_passing_by_or_away_is_none() {
        let full = met(Vec3::X * 2.0, Vec3::ZERO).expect("a touch").push;
        let glance = met(Vec3::new(1.0, 0.0, 1.7), Vec3::ZERO).expect("a touch").push;
        assert!(glance < full, "{glance} {full}");
        assert!(met(Vec3::Z * 2.0, Vec3::ZERO).is_none() && met(Vec3::X * -2.0, Vec3::ZERO).is_none());
        assert!(touch(Vec3::ZERO, [Vec3::X, Vec3::ZERO], &BrushParams::default()).is_none());
    }

    #[test]
    fn other_floors_and_far_ones_are_not_near() {
        assert!(near(Vec3::X * 0.62, 0.6, 0.05) && !near(Vec3::X * 0.7, 0.6, 0.05));
        assert!(!near(Vec3::new(0.3, 2.5, 0.0), 0.6, 0.05));
    }
}
