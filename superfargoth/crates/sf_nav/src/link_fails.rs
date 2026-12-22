//! The links one actor failed at lately (nav.md "Links"): each costs its queries more for a while,
//! and one it keeps failing at is barred until the failures are forgotten. Another actor's queries
//! never see them, so a weak mover never bars a strong one.

use crate::{LinkCosts, NavLinkId};

/// How failures count (bound from `ai.nav.link.*` tunables in `sf_nav_bevy`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinkFailRules {
    /// Extra walk meters a failed link costs, per failure.
    pub cost_m: f32,
    /// Seconds after the last failure until a link's failures are forgotten.
    pub decay_s: f32,
    /// Failures that bar the link until then.
    pub max_fails: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Fail {
    link: NavLinkId,
    fails: u32,
    left_s: f32,
}

/// One actor's failed links. Derived state: never saved or sent.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LinkFails(Vec<Fail>);

impl LinkFails {
    pub fn fail(&mut self, link: NavLinkId, rules: &LinkFailRules) {
        if let Some(f) = self.0.iter_mut().find(|f| f.link == link) {
            f.fails += 1;
            f.left_s = rules.decay_s;
        } else {
            self.0.push(Fail { link, fails: 1, left_s: rules.decay_s });
        }
    }

    pub fn tick(&mut self, dt: f32) {
        self.0.retain_mut(|f| {
            f.left_s -= dt;
            f.left_s > 0.0
        });
    }

    /// Adds the failures to a query's costs.
    pub fn add_to(&self, costs: &mut LinkCosts, rules: &LinkFailRules) {
        #[allow(clippy::cast_precision_loss, reason = "a handful of failures")]
        costs.links.extend(self.0.iter().map(|f| {
            let barred = f.fails >= rules.max_fails;
            (f.link, if barred { f32::INFINITY } else { rules.cost_m * f.fails as f32 })
        }));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
