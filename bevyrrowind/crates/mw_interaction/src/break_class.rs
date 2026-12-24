//! Which records break, as records (`base/records/breakables.ron`, patchable by any mod):
//!
//! - [`ClassData`] (`mw.break.class`): a kind of breakable: its material, health and pieces, whether a blow on a container breaks it
//!   inside, and the [`Names`] of the records that are one.
//! - [`ObjectData`] (`mw.break.object`): one record by its own id: the class it breaks as, or none: it stays whole.
//! - [`WholeData`] (`mw.break.whole`): the [`Names`] of records no class takes (metal, architecture).
//!
//! [`BreakClasses`] asks them in this order: the record's own row, then the whole ones, then the classes by `order` and id. The script
//! and organic refusals of [`crate::breakable`] hold for every one of them.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sf_interaction::TagId;
use sf_records::{RecordDb, RecordError, RecordId};

use crate::breakable::{BreakFacts, Breakable, Eligibility, Refusal, Source};
use crate::material::Material;
use crate::tunables::{BREAK_HEALTHS, BreakParams, HealthOf};

/// Record kind of a [`ClassData`].
// content: code (the id of a record format, not of a record)
pub const CLASS_KIND: &str = "mw.break.class";
/// Record kind of an [`ObjectData`]; the record id is the object's.
// content: code (the id of a record format, not of a record)
pub const OBJECT_KIND: &str = "mw.break.object";
/// Record kind of a [`WholeData`].
// content: code (the id of a record format, not of a record)
pub const WHOLE_KIND: &str = "mw.break.whole";

/// Registers the three kinds with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ClassData>(CLASS_KIND)?;
    db.register_serde::<ObjectData>(OBJECT_KIND)?;
    db.register_serde::<WholeData>(WHOLE_KIND)
}

/// Hit points before the damage factors.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Health {
    Points(f32),
    /// The value of a health tunable, one of [`BREAK_HEALTHS`].
    Tunable(String),
}

/// What the pieces are made of: the `mw.interact.debris.*` values of that material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PieceOf {
    Wood,
    Clay,
    Glass,
    Cloth,
    Metal,
}

/// How the object's shell is cut ([`crate::debris::shell_pieces`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pieces {
    pub of: PieceOf,
    /// It has a top; else it is open.
    #[serde(default)]
    pub lid: bool,
    /// Long sides are cut into strips; `false`: every side is one piece.
    #[serde(default = "yes")]
    pub strips: bool,
    /// It is round, standing on its end; left out: it has four sides.
    #[serde(default)]
    pub round: Option<Round>,
}

/// A round thing's pieces ([`crate::round`]).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Round {
    /// Pieces around it, 3 to 32.
    pub sides: u8,
    /// Boards its bottom, and its top, fall into, 1 to 32.
    #[serde(default = "one")]
    pub ends: u8,
    #[serde(default)]
    pub hoops: Option<Hoops>,
}

/// The hoops about a [`Round`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hoops {
    /// How many, 1 to 32, at equal distances over the height.
    pub count: u8,
    pub of: PieceOf,
    /// How tall each is, m.
    pub width_m: f32,
    /// Arcs each breaks into, at most one a side.
    #[serde(default = "one")]
    pub parts: u8,
}

const fn one() -> u8 {
    1
}

/// The most sides, boards and hoops: each is a body.
const ROUND_CAP: u8 = 32; // tunables: const (capacity of a record's counts)

impl Round {
    fn is_sound(&self) -> bool {
        let counts = |n: u8, least: u8| (least..=ROUND_CAP).contains(&n);
        let hoops = |h: Hoops| counts(h.count, 1) && (1..=self.sides).contains(&h.parts) && h.width_m.is_finite() && h.width_m > 0.0;
        counts(self.sides, 3) && counts(self.ends, 1) && self.hoops.is_none_or(hoops)
    }
}

const fn yes() -> bool {
    true
}

/// Records by their names, any case. A record matches when one of the lists has it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Names {
    /// The record types it speaks of.
    pub of: Vec<Source>,
    /// Whole words of the id, between its `_`.
    #[serde(default)]
    pub words: Vec<String>,
    /// What the id starts with.
    #[serde(default)]
    pub id: Vec<String>,
    /// What the file name of the model starts with, no folder.
    #[serde(default)]
    pub model: Vec<String>,
}

impl Names {
    fn matches(&self, source: Source, id: &str, stem: &str) -> bool {
        let starts = |list: &[String], name: &str| list.iter().any(|p| !p.is_empty() && name.starts_with(p.as_str()));
        self.of.contains(&source)
            && (id.split('_').any(|w| self.words.iter().any(|t| t == w)) || starts(&self.id, id) || starts(&self.model, stem))
    }

    fn lower(&self) -> Self {
        let lower = |l: &[String]| l.iter().map(|s| s.to_ascii_lowercase()).collect();
        Self { of: self.of.clone(), words: lower(&self.words), id: lower(&self.id), model: lower(&self.model) }
    }
}

/// A `mw.break.class` record (module docs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClassData {
    /// The name of a [`Material`]: what each kind of damage does to it, how it sounds.
    pub material: String,
    pub health: Health,
    pub pieces: Pieces,
    /// A loose one inside a container may break when the container is struck.
    #[serde(default)]
    pub fragile: bool,
    /// Lower is asked first where the names of two classes meet; equal ones by id.
    #[serde(default)]
    pub order: i32,
    #[serde(default)]
    pub names: Vec<Names>,
}

/// A `mw.break.object` record (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectData {
    /// The `mw.break.class` it breaks as; left out: it stays whole.
    #[serde(default)]
    pub class: Option<String>,
}

/// A `mw.break.whole` record (module docs).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WholeData {
    pub names: Vec<Names>,
}

/// A breakable's class, checked.
#[derive(Clone, Debug, PartialEq)]
pub struct BreakClass {
    pub id: RecordId,
    pub material: TagId,
    pub health: Health,
    pub pieces: Pieces,
    pub fragile: bool,
}

impl BreakClass {
    /// Its health with the live tunables.
    #[must_use]
    pub fn hit_points(&self, p: &BreakParams) -> f32 {
        match &self.health {
            Health::Points(v) => *v,
            Health::Tunable(name) => tunable(name).map_or(0.0, |of| of(p)),
        }
    }
}

fn tunable(name: &str) -> Option<HealthOf> {
    BREAK_HEALTHS.iter().find(|(def, _)| def.name() == name).map(|(_, of)| *of)
}

/// Every class and rule of the content (module docs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BreakClasses {
    /// In the order they are asked.
    classes: Vec<(Arc<BreakClass>, Vec<Names>)>,
    whole: Vec<Names>,
    objects: BTreeMap<RecordId, Option<Arc<BreakClass>>>,
}

impl BreakClasses {
    /// The records of `db`, and what is wrong with those left out, a line each.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut issues = Vec::new();
        let mut classes = Vec::new();
        for (id, c) in db.iter::<ClassData>() {
            let health = match &c.health {
                Health::Points(v) => v.is_finite() && *v > 0.0,
                Health::Tunable(name) => tunable(name).is_some(),
            };
            if c.pieces.round.is_some_and(|r| !r.is_sound()) {
                issues.push(format!("{CLASS_KIND} `{}`: no such round pieces {:?}", id.as_str(), c.pieces.round));
                continue;
            }
            match Material::ALL.into_iter().find(|m| m.name() == c.material) {
                Some(m) if health => {
                    let class = BreakClass { id: id.clone(), material: m.tag(), health: c.health.clone(), pieces: c.pieces, fragile: c.fragile };
                    classes.push((c.order, Arc::new(class), c.names.iter().map(Names::lower).collect()));
                }
                Some(_) => issues.push(format!("{CLASS_KIND} `{}`: no such health {:?}", id.as_str(), c.health)),
                None => issues.push(format!("{CLASS_KIND} `{}`: no material `{}`", id.as_str(), c.material)),
            }
        }
        classes.sort_by(|a, b| (a.0, &a.1.id).cmp(&(b.0, &b.1.id)));
        let classes: Vec<_> = classes.into_iter().map(|(_, class, names)| (class, names)).collect();
        let mut out = Self { classes, ..Self::default() };
        for (id, o) in db.iter::<ObjectData>() {
            let class = o.class.as_ref().map(|name| out.get(name).cloned().ok_or(name));
            match class.transpose() {
                Ok(class) => _ = out.objects.insert(id.clone(), class),
                Err(name) => issues.push(format!("{OBJECT_KIND} `{}`: no class `{name}`", id.as_str())),
            }
        }
        out.whole = db.iter::<WholeData>().flat_map(|(_, w)| &w.names).map(Names::lower).collect();
        (out, issues)
    }

    /// The classes of record files alone, one after the other as mods load, and everything wrong with them (tests, tools).
    #[must_use]
    pub fn from_files(files: &[&str]) -> (Self, Vec<String>) {
        let mut db = RecordDb::new();
        let mut issues: Vec<String> = register_kinds(&mut db).err().iter().map(ToString::to_string).collect();
        for (n, text) in files.iter().enumerate() {
            let source = db.add_source(n.to_string(), &[]);
            match sf_records::apply_record_file(&mut db, source, text, sf_records::RecordFormat::Ron) {
                Ok(outcome) => issues.extend(outcome.errors.iter().map(|e| format!("{e:?}"))),
                Err(e) => issues.push(format!("{e:?}")),
            }
        }
        let (classes, more) = Self::from_db(&db);
        issues.extend(more);
        (classes, issues)
    }

    /// The class of that name.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&Arc<BreakClass>> {
        let id = RecordId::new(id);
        self.classes.iter().map(|(class, _)| class).find(|c| c.id == id)
    }

    /// The class of a record (module docs), before the refusals.
    #[must_use]
    pub fn class_of(&self, source: Source, id: &str, model: &str) -> Option<&Arc<BreakClass>> {
        if let Some(own) = self.objects.get(&RecordId::new(id)) {
            return own.as_ref();
        }
        let (id, stem) = (id.to_ascii_lowercase(), model_stem(model));
        let any = |names: &[Names]| names.iter().any(|n| n.matches(source, &id, &stem));
        if any(&self.whole) {
            return None;
        }
        self.classes.iter().find(|(_, names)| any(names)).map(|(class, _)| class)
    }

    /// The adapter's verdict on `facts` ([`crate::breakable`], "Set" and "Refused"); the switch does not change it (the cook's
    /// counts stay the same in Classic), [`crate::destructible_def`] does.
    #[must_use]
    pub fn classify(&self, facts: &BreakFacts) -> Eligibility {
        let Some(class) = self.class_of(facts.source, facts.id, facts.model).cloned() else {
            return Eligibility::Not;
        };
        let refusal = if facts.organic && facts.source == Source::Container {
            Refusal::Organic
        } else if facts.activate_script {
            Refusal::ActivateScript
        } else if facts.named_by_script {
            Refusal::NamedByScript
        } else {
            return Eligibility::Breakable(Breakable { class, spills: facts.source == Source::Container });
        };
        Eligibility::Refused(class, refusal)
    }
}

/// The lowercase file stem of a model path (`o\Contain_crate_01.NIF` -> `contain_crate_01`).
fn model_stem(model: &str) -> String {
    let file = model.rsplit(['\\', '/']).next().unwrap_or(model);
    let stem = file.rsplit_once('.').map_or(file, |(s, _)| s);
    stem.to_ascii_lowercase()
}

#[cfg(test)]
#[path = "tests_break_class.rs"]
pub(crate) mod tests;
