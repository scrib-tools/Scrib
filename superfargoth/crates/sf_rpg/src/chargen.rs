//! Character creation as data (`superfargoth/docs/specs/character-creation.md`): a flow of steps (record
//! [`FLOW_RECORD`]) and the player's picks ([`ChargenChoices`]). No game, no UI, no rules: what a pick means is the
//! host's. The step defaults are the quick start.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError};

/// The record kind of [`ChargenFlow`].
pub const FLOW_RECORD: &str = "sf.chargen.flow";

/// The steps of a new character, in tab order.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargenFlow {
    pub steps: Vec<ChargenStep>,
    /// A new game takes the defaults without asking.
    #[serde(default)]
    pub skip: bool,
    /// What the finished character starts with, whoever they are.
    #[serde(default)]
    pub grants: Vec<Grant>,
}

/// Something a new character is given.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grant {
    /// `count` of the item record `id`; `wear`: equipped, the host's rules choosing the slot.
    Item {
        id: String,
        #[serde(default = "one")]
        count: u32,
        #[serde(default)]
        wear: bool,
    },
    /// The grants of the entry whose stat the character is best at (a tie: the first one listed).
    BestOf(Vec<(String, Vec<Grant>)>),
}

fn one() -> u32 {
    1
}

/// One item of a new character's grants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemGrant {
    pub id: String,
    pub count: u32,
    pub wear: bool,
}

/// The items `grants` come to for a character whose stat `key` is `value(key)` (`None`: no such stat, its entry
/// is never the best).
#[must_use]
pub fn item_grants(grants: &[Grant], value: &dyn Fn(&str) -> Option<f32>) -> Vec<ItemGrant> {
    let mut out = Vec::new();
    for grant in grants {
        match grant {
            Grant::Item { id, count, wear } => out.push(ItemGrant { id: id.clone(), count: *count, wear: *wear }),
            Grant::BestOf(entries) => {
                let mut best: Option<(f32, &[Grant])> = None;
                for (stat, grants) in entries {
                    if let Some(v) = value(stat)
                        && best.is_none_or(|(b, _)| v > b)
                    {
                        best = Some((v, grants));
                    }
                }
                if let Some((_, grants)) = best {
                    out.extend(item_grants(grants, value));
                }
            }
        }
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargenStep {
    pub id: String,
    /// Fluent id of the tab's title.
    pub title: String,
    pub kind: StepKind,
    /// Where the step's options come from; `None` for a step without any.
    #[serde(default)]
    pub source: Option<StepSource>,
    /// The quick start's pick.
    #[serde(default)]
    pub default: Option<String>,
    /// The character can't be confirmed without a pick.
    #[serde(default)]
    pub required: bool,
}

/// What a step does (the verbs).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Free text.
    Text,
    /// One of a list.
    PickOne,
    /// Shows what was picked; takes no pick.
    Review,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepSource {
    /// Option records of this group.
    Options(String),
    /// The game's provider of this name.
    Host(String),
}

/// The picks: step id to option id (or text).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChargenChoices(pub BTreeMap<String, String>);

impl ChargenChoices {
    /// The flow's defaults as choices.
    #[must_use]
    pub fn defaults(flow: &ChargenFlow) -> Self {
        Self(flow.steps.iter().filter_map(|s| Some((s.id.clone(), s.default.clone()?))).collect())
    }

    #[must_use]
    pub fn get(&self, step: &str) -> Option<&str> {
        self.0.get(step).map(String::as_str)
    }

    pub fn set(&mut self, step: impl Into<String>, pick: impl Into<String>) {
        self.0.insert(step.into(), pick.into());
    }

    /// The required steps without a pick (blank text is none), in flow order.
    #[must_use]
    pub fn missing<'a>(&self, flow: &'a ChargenFlow) -> Vec<&'a str> {
        flow.steps
            .iter()
            .filter(|s| s.required && s.kind != StepKind::Review && self.get(&s.id).is_none_or(|v| v.trim().is_empty()))
            .map(|s| s.id.as_str())
            .collect()
    }

    /// The pick of the first step that asks the host's provider `name`.
    #[must_use]
    pub fn of_host<'a>(&'a self, flow: &ChargenFlow, name: &str) -> Option<&'a str> {
        let step = flow.steps.iter().find(|s| matches!(&s.source, Some(StepSource::Host(h)) if h == name))?;
        self.get(&step.id)
    }
}

/// Registers [`FLOW_RECORD`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ChargenFlow>(FLOW_RECORD)
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, RecordId, apply_record_file};

    use super::*;

    const FILE: &str = r#"[
        define(kind: "sf.chargen.flow", id: "made_up", value: (steps: [
            (id: "moniker", title: "t-moniker", kind: text, source: Some(Host("nom")), required: true),
            (id: "keepsake", title: "t-keep", kind: pick_one, source: Some(Options("keepsakes")), default: Some("locket"), required: true),
            (id: "hat", title: "t-hat", kind: pick_one),
            (id: "summary", title: "t-sum", kind: review, required: true),
        ], grants: [
            item(id: "crumb", count: 3),
            best_of([
                ("whistling", [item(id: "flute", wear: true)]),
                ("juggling", [item(id: "ball", count: 2), item(id: "cap", wear: true)]),
                ("unheard of", [item(id: "nothing")]),
            ]),
        ])),
    ]"#;

    fn flow() -> ChargenFlow {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
        let outcome = apply_record_file(&mut db, source, FILE, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        db.get::<ChargenFlow>(&RecordId::new("made_up")).unwrap().clone()
    }

    #[test]
    fn a_flow_parses_and_its_defaults_leave_what_is_missing() {
        let flow = flow();
        assert_eq!(flow.steps.len(), 4);
        assert_eq!(flow.steps[1].source, Some(StepSource::Options("keepsakes".into())));
        let mut choices = ChargenChoices::defaults(&flow);
        assert_eq!(choices.get("keepsake"), Some("locket"));
        assert_eq!(choices.missing(&flow), ["moniker"], "optional and review steps are never missing");
        choices.set("moniker", "  ");
        assert_eq!(choices.missing(&flow), ["moniker"], "blank text is no pick");
        choices.set("moniker", "Ash");
        assert!(choices.missing(&flow).is_empty());
        assert_eq!(choices.of_host(&flow, "nom"), Some("Ash"));
        assert_eq!(choices.of_host(&flow, "other"), None);
    }

    #[test]
    fn the_best_stat_picks_its_grants_and_a_tie_the_first() {
        let grants = flow().grants;
        let ids = |whistling: f32, juggling: f32| -> Vec<(String, u32, bool)> {
            let value = |key: &str| match key {
                "whistling" => Some(whistling),
                "juggling" => Some(juggling),
                _ => None,
            };
            item_grants(&grants, &value).into_iter().map(|g| (g.id, g.count, g.wear)).collect()
        };
        assert_eq!(ids(1.0, 2.0), [("crumb".into(), 3, false), ("ball".into(), 2, false), ("cap".into(), 1, true)]);
        assert_eq!(ids(2.0, 2.0), [("crumb".into(), 3, false), ("flute".into(), 1, true)]);
        assert_eq!(item_grants(&grants, &|_| None).len(), 1, "no known stat: no best");
    }
}
