//! A page held up to be read (`docs/specs/map-in-hand.md`): the sheet, the use that holds it and how UI is laid out on it, as
//! a record (`sf.interact.page`). What is drawn on it is the host's: a record names no screen. The runtime is
//! `sf_held_page_bevy`.
//!
//! **The sheet's own frame** is the one its use's `prop_motion` and grips are written in: +X towards the holder's left hand,
//! +Y out of the page to the reader, +Z the page's top edge; the origin is the middle of its back.

use std::collections::BTreeMap;

use glam::Vec2;
use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

use crate::data::{DataIssue, Problem, last_source};
use crate::object_use::ObjectUseTable;

/// Record kind of a held page ([`HeldPage`]).
pub const HELD_PAGE_KIND: &str = "sf.interact.page";

/// How far the shapes of the sheet and of the UI on it may differ before the record is refused: a share of the shape.
const SHAPE_TOLERANCE: f32 = 0.01; // tunables: const (what counts as the same shape)

/// Registers the kind (called by [`crate::data::register_kinds`]).
///
/// # Errors
/// The kind name is already registered with another type.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<HeldPage>(HELD_PAGE_KIND)
}

/// One page to hold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HeldPage {
    /// The `sf.interact.use` that holds it, a use without an end of its own.
    #[serde(rename = "use")]
    pub use_id: RecordId,
    /// Width and height of the sheet, metres.
    pub size: Vec2,
    /// Width and height of the UI on it, UI pixels. The same shape as `size`.
    pub logical: Vec2,
    /// Metres.
    #[serde(default)]
    pub thickness: f32,
    /// The colour of the paper, sRGB: the sheet's back and edges, and the page where no UI covers it.
    #[serde(default = "white")]
    pub paper: [f32; 3],
    /// Perceptual roughness of the paper, 0 to 1.
    #[serde(default = "one")]
    pub roughness: f32,
    /// How much of the view's height the page fills while it is read (of its width, where it is too wide for that).
    pub fill: f32,
    /// With a gamepad the left stick moves a pointer over the page. Off: the screen on it reads the gamepad itself.
    #[serde(default)]
    pub stick_pointer: bool,
    /// The sound when it is taken out, and put away.
    #[serde(default)]
    pub open_cue: Option<RecordId>,
    #[serde(default)]
    pub close_cue: Option<RecordId>,
}

fn white() -> [f32; 3] {
    [1.0; 3]
}

fn one() -> f32 {
    1.0
}

impl HeldPage {
    /// What is wrong with it: the field and why.
    fn problem(&self, uses: &ObjectUseTable) -> Option<(&'static str, Problem, String)> {
        let positive = |v: Vec2| v.is_finite() && v.min_element() > 0.0;
        if uses.get(&self.use_id).is_none() {
            return Some(("use", Problem::UnknownUse, format!("no use `{}`", self.use_id.as_str())));
        }
        if !positive(self.size) || !positive(self.logical) {
            return Some(("size", Problem::BadValue, "a page has a size, in metres and in UI pixels".to_owned()));
        }
        let (sheet, page) = (self.size.x / self.size.y, self.logical.x / self.logical.y);
        if (page / sheet - 1.0).abs() > SHAPE_TOLERANCE {
            return Some(("logical", Problem::BadValue, format!("the UI's shape ({page:.3}) is not the sheet's ({sheet:.3})")));
        }
        let share = |v: f32| v > 0.0 && v <= 1.0;
        let fits = share(self.fill) && (0.0..=1.0).contains(&self.roughness) && self.thickness.is_finite() && self.thickness >= 0.0;
        if !fits {
            return Some(("fill", Problem::BadValue, "`fill` is above 0 and at most 1, `roughness` 0 to 1, `thickness` not negative".to_owned()));
        }
        None
    }
}

/// The valid pages of `db`, whose uses are in `uses`, and what was wrong with the others.
#[must_use]
pub fn from_db(db: &RecordDb, uses: &ObjectUseTable) -> (BTreeMap<RecordId, HeldPage>, Vec<DataIssue>) {
    let (mut pages, mut issues) = (BTreeMap::new(), Vec::new());
    for (id, page) in db.iter::<HeldPage>() {
        if let Some((field, kind, message)) = page.problem(uses) {
            let source = last_source::<HeldPage>(db, id);
            issues.push(DataIssue { kind, record_kind: HELD_PAGE_KIND, record: id.clone(), source, field: field.to_owned(), message });
        } else {
            pages.insert(id.clone(), page.clone());
        }
    }
    (pages, issues)
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordFormat, apply_record_file};

    use super::*;
    use crate::data::Vocabulary;

    #[test]
    fn a_page_needs_its_use_and_the_shape_of_its_sheet() {
        let mut db = RecordDb::new();
        crate::data::register_kinds(&mut db).unwrap();
        let src = db.add_source("made-up", &[]);
        let page = |id: &str, held_by: &str, logical: &str| {
            format!(r#"define(kind: "sf.interact.page", id: "{id}", value: (use: "{held_by}", size: (0.6, 0.4), logical: {logical}, fill: 0.8)),"#)
        };
        let text = format!(
            r#"[define(kind: "sf.anim.hand_frame", id: "thing", value: (left_bone: "l", right_bone: "r", points: {{ "chest": (bone: "c") }})), define(kind: "sf.interact.prop_class", id: "slate", value: ()), define(kind: "sf.interact.use", id: "slate.read", value: (grips: {{ "main": (at: (0.0, 0.0, 0.0)) }}, prop_motion: before_body(point: "chest", at: (t: (0.0, 0.0, 0.4))), held: true, length_s: 5.0, clips: "use.read.slate")), {} {} {}]"#,
            page("slate", "slate.read", "(600.0, 400.0)"),
            page("nobody", "nothing", "(600.0, 400.0)"),
            page("stretched", "slate.read", "(600.0, 600.0)"),
        );
        let done = apply_record_file(&mut db, src, &text, RecordFormat::Ron).unwrap();
        assert!(done.errors.is_empty(), "{:?}", done.errors);
        let (uses, wrong) = ObjectUseTable::from_db(&db, &Vocabulary::default());
        assert!(wrong.is_empty() && uses.get(&RecordId::new("slate.read")).is_some(), "{wrong:?}");
        let (pages, issues) = from_db(&db, &uses);
        assert_eq!(pages.keys().map(RecordId::as_str).collect::<Vec<_>>(), ["slate"]);
        let said: Vec<_> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str(), i.source.as_deref())).collect();
        assert_eq!(said, [("nobody", "use", Some("made-up")), ("stretched", "logical", Some("made-up"))]);
    }
}
