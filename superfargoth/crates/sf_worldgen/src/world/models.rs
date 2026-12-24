//! **A game's own models for a world's scatter** (`docs/specs/worldgen-scatter.md` "As built", world part): which model
//! stands for a plant species and which rock models lie among a rock class's. Chosen at load, so the baked product is
//! the same with and without them.
//!
//! **Plant.** The variant is drawn by weight from the plant's own hash. Its scale is uniform: the size mark (height
//! above the ground) over the height the model stands at scale 1, held inside the model's scale range; a mark outside
//! the range gives a plant smaller or larger than its mark, never a stretched one. **Rock.** A class's models join it
//! in every list of the rock units as pack-model entries ([`RockEntry::Model`]), picked by the rules of
//! [`crate::scatter_rocks::pick`]: a size no model covers stays with the library.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::scatter::WorldScatter;
use crate::scatter::unit;
use crate::scatter_species::{EntryPlace, RockEntry, SpeciesFile};
use crate::{Error, Result};

/// One row: a model by the game's own name for it.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelRow {
    pub model: String,
    /// Against the other rows of its list.
    #[serde(default = "one")]
    pub weight: f64,
}

fn one() -> f64 {
    1.0
}

/// The models of one world.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelTable {
    /// The scale range of a model whose own use tells none (at least 0, ordered).
    pub scale: [f64; 2],
    /// Species name -> its models.
    #[serde(default)]
    pub species: BTreeMap<String, Vec<ModelRow>>,
    /// Rock class -> the models that lie among its rocks.
    #[serde(default)]
    pub rocks: BTreeMap<String, Vec<ModelRow>>,
}

impl ModelTable {
    /// # Errors
    /// A species or rock class `file` does not have, an empty or repeated name, a weight or range that does not hold.
    pub fn check(&self, file: &SpeciesFile) -> Result<()> {
        let bad = |m: String| Err(Error::Invalid(format!("scatter models: {m}")));
        if !(self.scale[0] > 0.0 && self.scale[0] <= self.scale[1] && self.scale[1].is_finite()) {
            return bad(format!("scale {:?} is not positive and ordered", self.scale));
        }
        if let Some(n) = self.species.keys().find(|n| !file.species.iter().any(|s| s.name == **n)) {
            return bad(format!("the world has no species {n:?}"));
        }
        let has = |class: &str| lists(file).flatten().any(|e| matches!(e, RockEntry::Class { class: c, .. } if c == class));
        if let Some(n) = self.rocks.keys().find(|n| !has(n)) {
            return bad(format!("no rock unit of the world has the class {n:?}"));
        }
        for (n, rows) in self.species.iter().chain(&self.rocks) {
            for (i, r) in rows.iter().enumerate() {
                if r.model.is_empty() || !(r.weight.is_finite() && r.weight > 0.0) || rows[..i].iter().any(|p| p.model == r.model) {
                    return bad(format!("{n:?} model {:?}: a name once, with a weight above 0", r.model));
                }
            }
        }
        Ok(())
    }

    /// Every model named, once.
    #[must_use]
    pub fn names(&self) -> std::collections::BTreeSet<&str> {
        self.species.values().chain(self.rocks.values()).flatten().map(|r| r.model.as_str()).collect()
    }
}

/// Every entry list of the rock units, the regimes' own included.
fn lists(file: &SpeciesFile) -> impl Iterator<Item = &Vec<RockEntry>> {
    file.rock_units.values().flat_map(|u| u.entries.values().chain(u.regimes.values().flat_map(|r| r.entries.values())))
}

/// What the scatter needs of a model, m at scale 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ModelFacts {
    /// Lowest and highest point over the model's origin.
    pub foot_m: f64,
    pub top_m: f64,
    /// Farthest a side of its bounds lies from the origin's vertical.
    pub reach_m: f64,
    /// Longest edge of its bounds.
    pub axis_m: f64,
    /// Origin over the ground; `None`: the lowest point stands on the ground (a rock: sunk as a library rock is).
    pub lift_m: Option<f64>,
    /// The scales it may take; `None`: the table's.
    pub scale: Option<[f64; 2]>,
}

impl ModelFacts {
    fn lift(&self) -> f64 {
        self.lift_m.unwrap_or(-self.foot_m)
    }
    /// How high it stands over the ground.
    fn stands_m(&self) -> f64 {
        self.top_m + self.lift()
    }
    fn holds(&self) -> bool {
        let up = |v: f64| v.is_finite() && v > 0.0;
        up(self.stands_m()) && up(self.axis_m) && self.reach_m.is_finite() && self.scale.is_none_or(|[a, b]| up(a) && up(b) && a <= b)
    }
}

/// A model a plant or a rock is.
#[derive(Debug, Clone, PartialEq)]
pub struct WorldModel {
    pub name: String,
    pub facts: ModelFacts,
    pub scale: [f64; 2],
}

/// The model of one plant.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlantModel {
    /// Index in [`Models::all`].
    pub index: u32,
    pub scale: f64,
    /// Origin over the ground, m.
    pub lift_m: f64,
    /// Its reach at that scale, m.
    pub reach_m: f64,
}

/// The models a loaded world uses.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Models {
    pub all: Vec<WorldModel>,
    /// Per species of the file: (index in `all`, weight).
    species: Vec<Vec<(u32, f64)>>,
}

impl Models {
    /// The model of a plant of `species`, `size_m` high, with the hash `variant`; `None`: its stand-in.
    #[must_use]
    pub fn plant(&self, species: u32, size_m: f64, variant: u64) -> Option<PlantModel> {
        let rows = self.species.get(species as usize)?;
        let mut left = unit(variant) * rows.iter().map(|r| r.1).sum::<f64>();
        let row = rows.iter().find(|r| {
            left -= r.1;
            left < 0.0
        });
        let index = row.or(rows.last())?.0;
        let m = &self.all[index as usize];
        let scale = (size_m / m.facts.stands_m()).clamp(m.scale[0], m.scale[1]);
        Some(PlantModel { index, scale, lift_m: m.facts.lift() * scale, reach_m: m.facts.reach_m * scale })
    }

    /// The model of this name.
    #[must_use]
    pub fn named(&self, name: &str) -> Option<&WorldModel> {
        self.all.iter().find(|m| m.name == name)
    }
}

impl WorldScatter {
    /// The world with the models of `table` (and those its own species file names); `facts` knows the game's. Returns
    /// the names it does not know too: their plants stay stand-ins, their rocks the library's.
    ///
    /// # Errors
    /// As [`ModelTable::check`].
    pub fn with_models(mut self, table: &ModelTable, facts: &dyn Fn(&str) -> Option<ModelFacts>) -> Result<(Self, Vec<String>)> {
        table.check(self.file())?;
        let (mut out, mut missing) = (Models::default(), Vec::new());
        let mut find = |name: &str| -> Option<u32> {
            if let Some(i) = out.all.iter().position(|m| m.name == name) {
                return u32::try_from(i).ok();
            }
            let Some(f) = facts(name).filter(ModelFacts::holds) else {
                if !missing.iter().any(|m| m == name) {
                    missing.push(name.to_owned());
                }
                return None;
            };
            out.all.push(WorldModel { name: name.to_owned(), facts: f, scale: f.scale.unwrap_or(table.scale) });
            u32::try_from(out.all.len() - 1).ok()
        };
        let mut species = Vec::new();
        for s in &self.file().species {
            let own = s.model.iter().map(|m| ModelRow { model: m.clone(), weight: 1.0 }).collect();
            let rows = table.species.get(&s.name).cloned().unwrap_or(own);
            species.push(rows.iter().filter_map(|r| Some((find(&r.model)?, r.weight))).collect());
        }
        let mut rocks: BTreeMap<&str, Vec<(u32, f64)>> = BTreeMap::new();
        for (class, rows) in &table.rocks {
            rocks.insert(class, rows.iter().filter_map(|r| Some((find(&r.model)?, r.weight))).collect());
        }
        let own: Vec<String> = lists(self.file())
            .flatten()
            .filter_map(|e| if let RockEntry::Model { model, .. } = e { Some(model.clone()) } else { None })
            .collect();
        let known: Vec<String> = own.into_iter().filter(|m| find(m).is_some()).collect();
        out.species = species;
        for u in self.file_mut().rock_units.values_mut() {
            let all = u.entries.values_mut().chain(u.regimes.values_mut().flat_map(|r| r.entries.values_mut()));
            for list in all {
                list.retain(|e| !matches!(e, RockEntry::Model { model, .. } if !known.contains(model)));
                // A class's models go where the class goes.
                let mut add: Vec<(u32, EntryPlace, f64)> = Vec::new();
                for e in &*list {
                    let RockEntry::Class { class, weight, place } = e else { continue };
                    for (i, w) in rocks.get(class.as_str()).into_iter().flatten() {
                        match add.iter_mut().find(|a| a.0 == *i && a.1 == *place) {
                            Some(a) => a.2 += w * weight,
                            None => add.push((*i, *place, w * weight)),
                        }
                    }
                }
                add.sort_by_key(|a| a.0);
                for (i, place, weight) in add {
                    let m = &out.all[i as usize];
                    if !list.iter().any(|e| matches!(e, RockEntry::Model { model, place: p, .. } if *model == m.name && *p == place)) {
                        list.push(RockEntry::Model { model: m.name.clone(), axis_m: m.facts.axis_m, scale_min: m.scale[0], scale_max: m.scale[1], weight, place });
                    }
                }
            }
        }
        *self.models_mut() = out;
        Ok((self, missing))
    }
}
