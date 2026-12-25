//! Which parts of which models are cloth: what a file says ([`ClothParts`]) and the rule for a model ([`PartsLibrary`]).

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordId};

/// Record kind of a rule that names the cloth in models.
pub const PARTS_KIND: &str = "sf.cloth.parts";

/// Models that have cloth in them (record [`PARTS_KIND`]). Of several rules for one model the lowest `order` counts, then the first id.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothParts {
    /// By the model's file name, without folder and ending.
    pub models: Names,
    /// Of several for one material the first counts. Empty: these models have no cloth, whatever a later rule says.
    pub parts: Vec<ClothPart>,
    #[serde(default)]
    pub order: i32,
}

/// One part of a model: everything drawn with one material.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClothPart {
    /// By the material's name or its colour texture's file name. Left out: every part.
    #[serde(default)]
    pub materials: Option<Names>,
    /// The kind of cloth (a record of kind [`crate::KIND`]).
    pub cloth: RecordId,
    /// Roughly where the cloth's top is, in the model's space (+Y up).
    #[serde(default = "up")]
    pub top: (f32, f32, f32),
    /// Roughly where its front looks, in the model's space. Left out: cloth held at one side has that side next to the rest of the
    /// model, any other looks where its largest triangle does.
    #[serde(default)]
    pub front: Option<(f32, f32, f32)>,
}

fn up() -> (f32, f32, f32) {
    (0.0, 1.0, 0.0)
}

/// Names a rule goes by, in any case. One that fits is enough.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// Whole words of the name, between its `_`, `-` and spaces.
    #[serde(default)]
    pub words: Vec<String>,
    /// What the name starts with.
    #[serde(default)]
    pub starts: Vec<String>,
}

/// The file name of `path` without folder and ending, in lower case.
fn stem(path: &str) -> String {
    let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
    file.rsplit_once('.').map_or(file, |(stem, _)| stem).to_lowercase()
}

impl Names {
    /// Whether the file name of `path` fits.
    #[must_use]
    pub fn fit(&self, path: &str) -> bool {
        let name = stem(path);
        name.split(['_', '-', ' ']).any(|word| self.words.iter().any(|w| w.to_lowercase() == word))
            || self.starts.iter().any(|start| name.starts_with(&start.to_lowercase()))
    }

    fn check(&self, what: &str) -> Result<(), String> {
        if self.words.is_empty() && self.starts.is_empty() {
            return Err(format!("{what}: no words and no starts, so it fits nothing"));
        }
        if self.words.iter().chain(&self.starts).any(|n| n.trim().is_empty()) {
            return Err(format!("{what}: an empty name"));
        }
        match self.words.iter().find(|w| w.contains(['_', '-', ' '])) {
            Some(word) => Err(format!("{what}: {word:?} is several words; one word each, or `starts`")),
            None => Ok(()),
        }
    }
}

impl ClothParts {
    /// Why this record can't be used, in words for its author. Whether its kinds of cloth exist is not asked.
    pub fn check(&self) -> Result<(), String> {
        self.models.check("models")?;
        for part in &self.parts {
            if let Some(names) = &part.materials {
                names.check("materials")?;
            }
            for (what, (x, y, z)) in [("top", part.top)].into_iter().chain(part.front.map(|f| ("front", f))) {
                let length = x.hypot(y).hypot(z);
                if !length.is_finite() || length < 1e-3 {
                    return Err(format!("{what} is ({x}, {y}, {z}): no direction"));
                }
            }
        }
        Ok(())
    }

    /// What the part drawn with the material `name` and the colour `texture` is; none: no cloth.
    #[must_use]
    pub fn part(&self, name: &str, texture: Option<&str>) -> Option<&ClothPart> {
        self.parts.iter().find(|p| p.materials.as_ref().is_none_or(|m| m.fit(name) || texture.is_some_and(|t| m.fit(t))))
    }
}

/// The checked rules of the records, in the order they are asked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PartsLibrary(Vec<(RecordId, Arc<ClothParts>)>);

impl PartsLibrary {
    /// Takes the rules of `db`, and says what it refused; as [`crate::Library::refill`].
    pub fn refill(&mut self, db: &RecordDb) -> Vec<String> {
        let mut refused = Vec::new();
        let mut next = Vec::new();
        for (id, rule) in db.iter::<ClothParts>() {
            let before = self.0.iter().find(|(b, _)| b == id).map(|(_, rule)| rule.clone());
            match rule.check() {
                Ok(()) => next.push((id.clone(), Arc::new(rule.clone()))),
                Err(why) => {
                    refused.push(format!("{PARTS_KIND} {}: {why}{}", id.as_str(), if before.is_some() { " (the last good one stays)" } else { "" }));
                    next.extend(before.map(|b| (id.clone(), b)));
                }
            }
        }
        next.sort_by(|(a, x), (b, y)| (x.order, a.as_str()).cmp(&(y.order, b.as_str())));
        self.0 = next;
        refused
    }

    /// The rule for the model at `path`; none: no rule, or one that says it has no cloth.
    #[must_use]
    pub fn of(&self, path: &str) -> Option<&Arc<ClothParts>> {
        self.0.iter().find(|(_, rule)| rule.models.fit(path)).map(|(_, rule)| rule).filter(|rule| !rule.parts.is_empty())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&RecordId, &Arc<ClothParts>)> {
        self.0.iter().map(|(id, rule)| (id, rule))
    }
}
