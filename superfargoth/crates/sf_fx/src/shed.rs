//! What comes loose from a tree's crown: record kind [`SHED_KIND`], one per kind of tree (`docs/specs/fall-leaves.md`). The rule is
//! [`Shed::births_per_s`]; how a leaf looks, falls and lies is its effect's file.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

use crate::{EffectDef, Spawn};

/// Record kind of what a tree sheds.
pub const SHED_KIND: &str = "sf.fx.shed";
/// The crown `per_s` is said for, m² seen from above.
const CROWN_M2: f32 = 100.0; // tunables: const (format: the unit of `per_s`)

/// What one kind of tree sheds (record [`SHED_KIND`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shed {
    /// The id of a `sf.fx.effect` record whose emitters are streams (`Rate`): their rates say only how the leaves are shared out.
    pub effect: RecordId,
    /// Leaves a second from a crown of 100 m² seen from above, where `gust` says 1.
    pub per_s: f32,
    /// (wind at the crown in m/s, times), rising, mixed between; before the first and after the last it stays. Empty: 1.
    #[serde(default)]
    pub gust: Vec<(f32, f32)>,
    /// (season of the calendar, times); one that is not named: 1.
    #[serde(default)]
    pub seasons: Vec<(String, f32)>,
    /// Times in the heaviest rain, less in lighter rain.
    #[serde(default = "one")]
    pub rain: f32,
    /// Times the effect's colours.
    #[serde(default = "white")]
    pub tint: [f32; 3],
}

fn one() -> f32 {
    1.0
}

fn white() -> [f32; 3] {
    [1.0; 3]
}

impl Shed {
    /// Leaves a second from a crown of `crown_m2` seen from above, in a wind of `wind_mps` there, in `season` (none: none counts) and
    /// under rain of 0 to 1.
    #[must_use]
    pub fn births_per_s(&self, crown_m2: f32, wind_mps: f32, season: Option<&str>, rain: f32) -> f32 {
        let season = season.and_then(|now| self.seasons.iter().find(|(name, _)| name == now)).map_or(1.0, |(_, times)| *times);
        let rain = 1.0 + (self.rain - 1.0) * rain.clamp(0.0, 1.0);
        self.per_s * crown_m2.max(0.0) / CROWN_M2 * self.gust_at(wind_mps) * season * rain
    }

    fn gust_at(&self, wind_mps: f32) -> f32 {
        let Some(after) = self.gust.iter().position(|(at, _)| *at > wind_mps) else { return self.gust.last().map_or(1.0, |(_, times)| *times) };
        let (to, high) = self.gust[after];
        let Some((from, low)) = after.checked_sub(1).map(|i| self.gust[i]) else { return high };
        low + (high - low) * (wind_mps - from) / (to - from)
    }

    /// Why it can not be used, with the effect it names.
    fn wrong(&self, effect: Option<&EffectDef>) -> Vec<String> {
        let usable = |v: f32| v.is_finite() && v >= 0.0;
        let mut wrong = Vec::new();
        let numbers = [self.per_s, self.rain].into_iter().chain(self.tint).chain(self.gust.iter().flat_map(|(at, times)| [*at, *times])).chain(self.seasons.iter().map(|(_, times)| *times));
        if !numbers.into_iter().all(usable) {
            wrong.push("every number must be 0 or more".to_owned());
        }
        if !self.gust.is_sorted_by(|a, b| a.0 < b.0) {
            wrong.push("gust must rise from step to step".to_owned());
        }
        match effect {
            None => wrong.push(format!("there is no effect {}", self.effect.as_str())),
            Some(effect) if rate(effect) <= 0.0 => wrong.push(format!("the effect {} has no stream (spawn: Rate)", self.effect.as_str())),
            Some(_) => {}
        }
        wrong
    }
}

/// Particles a second its streams give birth to.
fn rate(effect: &EffectDef) -> f32 {
    effect.emitters.iter().map(|e| if let Spawn::Rate(per_s) = e.spawn { per_s } else { 0.0 }).sum()
}

/// A checked [`Shed`] with what its effect says.
#[derive(Clone, Debug, PartialEq)]
pub struct ShedKind {
    pub shed: Shed,
    /// Particles a second the effect's own file gives birth to.
    pub rate_per_s: f32,
    /// How long one is there at most, the time it lies with it, seconds.
    pub longest_s: f32,
}

/// The checked [`Shed`] records, by id.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct Sheds(HashMap<RecordId, Arc<ShedKind>>);

impl Sheds {
    /// Takes those of `db`, and says what it refused. A refused one that was good before stays as it was.
    pub fn refill(&mut self, db: &RecordDb) -> Vec<String> {
        let mut refused = Vec::new();
        let mut next = HashMap::new();
        for (id, shed) in db.iter::<Shed>() {
            let effect = db.get::<EffectDef>(&shed.effect);
            let wrong = shed.wrong(effect);
            if let Some(effect) = effect.filter(|_| wrong.is_empty()) {
                let longest_s = effect.emitters.iter().map(crate::EmitterDef::longest_s).fold(0.0, f32::max);
                next.insert(id.clone(), Arc::new(ShedKind { shed: shed.clone(), rate_per_s: rate(effect), longest_s }));
            } else {
                refused.push(format!("{SHED_KIND} {}: {}", id.as_str(), wrong.join("; ")));
                next.extend(self.0.get(id).map(|before| (id.clone(), before.clone())));
            }
        }
        self.0 = next;
        refused
    }

    #[must_use]
    pub fn get(&self, id: &RecordId) -> Option<&Arc<ShedKind>> {
        self.0.get(id)
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &Arc<ShedKind>)> {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::float_cmp)]
    use super::*;

    fn shed() -> Shed {
        Shed {
            effect: RecordId::new("flake"),
            per_s: 2.0,
            gust: vec![(2.0, 1.0), (6.0, 5.0), (10.0, 9.0)],
            seasons: vec![("dry".to_owned(), 3.0), ("frost".to_owned(), 0.0)],
            rain: 0.5,
            tint: [1.0; 3],
        }
    }

    #[test]
    fn wind_season_rain_and_the_crown_decide() {
        let still = |wind| shed().births_per_s(100.0, wind, None, 0.0);
        assert_eq!([still(0.0), still(2.0), still(4.0), still(10.0), still(30.0)], [2.0, 2.0, 6.0, 18.0, 18.0]);
        let at = |m2, season, rain| shed().births_per_s(m2, 0.0, season, rain);
        assert_eq!(at(50.0, None, 0.0), 1.0, "half the crown, half the leaves");
        assert_eq!([at(100.0, Some("dry"), 0.0), at(100.0, Some("frost"), 0.0), at(100.0, Some("other"), 0.0)], [6.0, 0.0, 2.0]);
        assert_eq!([at(100.0, None, 1.0), at(100.0, None, 0.5)], [1.0, 1.5]);
        assert_eq!(Shed { gust: Vec::new(), ..shed() }.births_per_s(100.0, 9.0, None, 0.0), 2.0);
    }

    #[test]
    fn a_wrong_file_is_refused_and_says_why() {
        assert_eq!(shed().wrong(None), ["there is no effect flake"]);
        let wrong = Shed { gust: vec![(4.0, 1.0), (4.0, 2.0)], per_s: -1.0, ..shed() }.wrong(None);
        assert_eq!(wrong.len(), 3, "{wrong:?}");
    }
}
