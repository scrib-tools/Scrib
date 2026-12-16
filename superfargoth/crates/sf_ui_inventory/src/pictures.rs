//! Which picture an item gets: `inv.icon_rule` and `inv.light_set` records.
//!
//! Every rule that matches an item applies, lowest `order` first; each sets what it names and leaves the rest to the
//! ones before it. So a general row ("weapons lie along the diagonal") comes first and a special one ("but not bows") after.

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, glob};
use sf_rpg::RecordId;

use crate::ItemInfo;
use crate::records::ordered;

/// What the rules match on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PictureSubject {
    pub category: RecordId,
    pub keywords: Vec<RecordId>,
    /// The model's VFS path, in the VFS's spelling (lower case, `/`).
    pub model: Option<String>,
}

impl PictureSubject {
    #[must_use]
    pub fn of(info: &ItemInfo) -> Self {
        Self { category: info.category.clone(), keywords: info.keywords.clone(), model: info.model.clone() }
    }
}

/// `inv.icon_rule`: the picture of the items it matches. It matches when each list it gives has a hit; a rule with no
/// list matches every item.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct IconRule {
    /// Lower first; a later rule overrides an earlier one, value by value.
    pub order: i32,
    /// Item categories, one of which it has.
    pub categories: Vec<RecordId>,
    /// Words the game gives its items, one of which it has.
    pub keywords: Vec<RecordId>,
    /// Model paths, one of which is its own ([`glob`]: `*` stands for any text, `?` for one character).
    pub models: Vec<String>,

    /// The content's own icon is shown when its shorter side has at least this many pixels, else the model is drawn. 0:
    /// always the icon.
    pub min_px: Option<u32>,
    /// The model's turn about its up axis, degrees, counter-clockwise seen from above.
    pub yaw: Option<f32>,
    /// How far it is seen from above, degrees.
    pub pitch: Option<f32>,
    /// Its turn in the picture's plane, degrees, counter-clockwise: lays a long thing along the diagonal.
    pub roll: Option<f32>,
    /// Share of the picture left free at each edge.
    pub margin: Option<f32>,
    /// The `inv.light_set` it is lit with.
    pub lights: Option<RecordId>,
}

impl IconRule {
    fn matches(&self, item: &PictureSubject) -> bool {
        let any = |list: &[RecordId], has: &dyn Fn(&RecordId) -> bool| list.is_empty() || list.iter().any(has);
        any(&self.categories, &|c| *c == item.category)
            && any(&self.keywords, &|k| item.keywords.contains(k))
            && (self.models.is_empty() || item.model.as_deref().is_some_and(|m| self.models.iter().any(|p| glob(p, m))))
    }
}

/// A light of a [`LightSetDef`]; what it leaves out is the studio's own.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LampDef {
    /// 0 = at the camera, 90 = right of the model, 180 = behind it.
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub lux: Option<f32>,
}

/// `inv.light_set`: the lights of a picture; what it leaves out is the studio's own (`picture.light.*`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LightSetDef {
    pub key: LampDef,
    pub fill: LampDef,
    pub rim: LampDef,
    pub ambient_nits: Option<f32>,
    pub ev100: Option<f32>,
}

/// What the rules say about one item.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PictureChoice {
    pub min_px: Option<u32>,
    pub yaw: Option<f32>,
    pub pitch: Option<f32>,
    pub roll: Option<f32>,
    pub margin: Option<f32>,
    pub lights: Option<LightSetDef>,
}

impl PictureChoice {
    /// Whether an icon whose shorter side is `px` is good enough to show.
    #[must_use]
    pub fn takes_icon(&self, px: u32) -> bool {
        px >= self.min_px.unwrap_or(u32::MAX)
    }
}

/// The rules of a record set, in their order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PictureRules {
    rules: Vec<IconRule>,
    lights: Vec<(RecordId, LightSetDef)>,
}

impl PictureRules {
    #[must_use]
    pub fn from_db(db: &RecordDb) -> Self {
        Self {
            rules: ordered::<IconRule>(db, |r| r.order).into_iter().map(|(_, r)| r).collect(),
            lights: ordered::<LightSetDef>(db, |_| 0),
        }
    }

    /// The light sets rules name that no record defines.
    pub fn missing_lights(&self) -> impl Iterator<Item = &RecordId> {
        self.rules.iter().filter_map(|r| r.lights.as_ref()).filter(|id| !self.lights.iter().any(|(k, _)| k == *id))
    }

    /// The light set with this id (a view's own, such as the stage's), if a record defines it.
    #[must_use]
    pub fn light_set(&self, id: &str) -> Option<LightSetDef> {
        self.lights.iter().find(|(k, _)| k.as_str() == id).map(|(_, l)| *l)
    }

    #[must_use]
    pub fn choose(&self, item: &PictureSubject) -> PictureChoice {
        let mut choice = PictureChoice::default();
        for rule in self.rules.iter().filter(|r| r.matches(item)) {
            choice.min_px = rule.min_px.or(choice.min_px);
            choice.yaw = rule.yaw.or(choice.yaw);
            choice.pitch = rule.pitch.or(choice.pitch);
            choice.roll = rule.roll.or(choice.roll);
            choice.margin = rule.margin.or(choice.margin);
            if let Some(id) = &rule.lights {
                choice.lights = self.lights.iter().find(|(k, _)| k == id).map(|(_, l)| *l);
            }
        }
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(rows: &str) -> PictureRules {
        let mut db = RecordDb::new();
        crate::register_kinds(&mut db).unwrap();
        let source = db.add_source("made-up", &[]);
        let outcome = sf_records::apply_record_file(&mut db, source, rows, sf_records::RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        PictureRules::from_db(&db)
    }

    fn item(category: &str, keyword: &str, model: &str) -> PictureSubject {
        PictureSubject { category: category.into(), keywords: vec![keyword.into()], model: Some(model.into()) }
    }

    /// One more kind of item needs a row in a file, nothing else.
    #[test]
    fn a_row_for_a_made_up_thing_decides_its_picture() {
        let rules = rules(
            r#"[
  define(kind: "inv.light_set", id: "moonlit", value: (key: (lux: Some(9000.0)), ambient_nits: Some(80.0))),
  define(kind: "inv.icon_rule", id: "zz-any", value: (order: 0, min_px: Some(128), yaw: Some(30.0), pitch: Some(25.0))),
  define(kind: "inv.icon_rule", id: "kite", value: (order: 10, categories: ["toy"], keywords: ["kite"], roll: Some(45.0), pitch: Some(0.0))),
  define(kind: "inv.icon_rule", id: "black-kite", value: (order: 20, models: ["toys/*_black.?dl"], lights: Some("moonlit"), min_px: Some(0))),
]"#,
        );
        let black = rules.choose(&item("toy", "kite", "toys/kite_black.mdl"));
        assert_eq!((black.yaw, black.pitch, black.roll), (Some(30.0), Some(0.0), Some(45.0)), "later rows override only what they name");
        assert_eq!(black.lights.and_then(|l| l.key.lux), Some(9000.0));
        assert!(black.takes_icon(1), "its row always takes the icon");

        let red = rules.choose(&item("toy", "kite", "toys/kite_red.mdl"));
        assert_eq!((red.roll, red.lights), (Some(45.0), None));
        assert!(!red.takes_icon(32) && red.takes_icon(128), "a small icon loses to the model");

        // Both lists it gives must have a hit.
        assert_eq!(rules.choose(&item("food", "kite", "food/kite.mdl")).roll, None);
        assert_eq!(rules.choose(&item("toy", "ball", "toys/ball.mdl")).roll, None);
        assert_eq!(rules.missing_lights().count(), 0);
        assert!(!PictureChoice::default().takes_icon(4096), "no row: the model is drawn");
    }
}
