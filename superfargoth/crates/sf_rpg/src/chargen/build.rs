//! Making a thing of one's own instead of picking one (record [`FORM_RECORD`]): fields filled with text or with picks from the
//! host's lists. Fields of one `set` never hold the same value twice: a value used elsewhere changes places with the old one.
//! What the values mean is the host's.
//!
//! The changing of places is ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89`, `apps/openmw/mwgui/class.cpp`
//! (`CreateClassDialog::onAttributeSelected`, `onSkillSelected`), GPL-3.0.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{StepSource, WindowText};

/// The record kind of [`ChargenForm`].
pub const FORM_RECORD: &str = "sf.chargen.form";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargenForm {
    pub fields: Vec<FormField>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FormField {
    /// The host reads the value under this name.
    pub id: String,
    #[serde(default)]
    pub title: Option<WindowText>,
    pub kind: FieldKind,
    /// Over the list a pick opens; absent: the title.
    #[serde(default)]
    pub asks: Option<WindowText>,
    /// Fields with the same word here share their values: none of them twice.
    #[serde(default)]
    pub set: Option<String>,
    /// A text that may not stay empty.
    #[serde(default)]
    pub required: bool,
    /// Shown under the field before it, not beside it.
    #[serde(default)]
    pub under: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldKind {
    /// Free text, and what stands in it at first.
    Text {
        #[serde(default)]
        first: Option<WindowText>,
        /// Room for more than a line.
        #[serde(default)]
        long: bool,
    },
    /// Picks from a list: one for each of `first`, which stand in it at the start.
    Pick { source: StepSource, first: Vec<String> },
}

impl ChargenForm {
    /// Why it cannot be filled: no fields, two of one name, or a set that starts with a value twice.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        if self.fields.is_empty() {
            return Some("no fields".into());
        }
        let (mut ids, mut used) = (BTreeSet::new(), BTreeSet::new());
        for field in &self.fields {
            if !ids.insert(&field.id) {
                return Some(format!("two fields {:?}", field.id));
            }
            let FieldKind::Pick { first, .. } = &field.kind else { continue };
            for value in first {
                if !used.insert((field.group(), value.to_lowercase())) {
                    return Some(format!("{value:?} twice at the start ({:?})", field.id));
                }
            }
        }
        None
    }

    #[must_use]
    pub fn field(&self, id: &str) -> Option<&FormField> {
        self.fields.iter().find(|f| f.id == id)
    }
}

impl FormField {
    /// What its values are distinct in: its set, or itself.
    fn group(&self) -> (bool, &str) {
        self.set.as_deref().map_or((false, self.id.as_str()), |set| (true, set))
    }
}

/// What stands in a form: field id to its values, a text as one.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormValues(pub BTreeMap<String, Vec<String>>);

impl FormValues {
    /// The form as it opens the first time; `text`: a [`WindowText`] in words.
    #[must_use]
    pub fn first(form: &ChargenForm, text: impl Fn(&WindowText) -> String) -> Self {
        let values = |field: &FormField| match &field.kind {
            FieldKind::Text { first, .. } => vec![first.as_ref().map(&text).unwrap_or_default()],
            FieldKind::Pick { first, .. } => first.clone(),
        };
        Self(form.fields.iter().map(|f| (f.id.clone(), values(f))).collect())
    }

    /// The first value of a field, or its text.
    #[must_use]
    pub fn one(&self, field: &str) -> Option<&str> {
        self.all(field).first().map(String::as_str)
    }

    #[must_use]
    pub fn all(&self, field: &str) -> &[String] {
        self.0.get(field).map_or(&[], Vec::as_slice)
    }

    /// Puts `value` into `place` of `field`. Where it stood before in the same set, the old value of the place goes. Whether
    /// the form has that place.
    pub fn set(&mut self, form: &ChargenForm, field: &str, place: usize, value: &str) -> bool {
        let Some(asked) = form.field(field) else { return false };
        let Some(old) = self.all(field).get(place).cloned() else { return false };
        if matches!(asked.kind, FieldKind::Pick { .. }) {
            for other in form.fields.iter().filter(|f| f.group() == asked.group() && matches!(f.kind, FieldKind::Pick { .. })) {
                for held in self.0.get_mut(&other.id).into_iter().flatten().filter(|v| v.eq_ignore_ascii_case(value)) {
                    held.clone_from(&old);
                }
            }
        }
        if let Some(held) = self.0.get_mut(field).and_then(|v| v.get_mut(place)) {
            value.clone_into(held);
        }
        true
    }

    /// The required texts that are empty, in the form's order.
    #[must_use]
    pub fn missing<'a>(&self, form: &'a ChargenForm) -> Vec<&'a str> {
        let empty = |f: &&FormField| f.required && self.one(&f.id).is_none_or(|v| v.trim().is_empty());
        form.fields.iter().filter(empty).map(|f| f.id.as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

    use super::*;

    const FILE: &str = r#"[
        define(kind: "sf.chargen.form", id: "band", value: (fields: [
            (id: "called", kind: text(first: Some(Host("NewBand"))), required: true),
            (id: "mood", title: Some(Text("t-mood")), kind: pick(source: Host("moods"), first: ["merry"])),
            (id: "lead", kind: pick(source: Host("tunes"), first: ["drum", "horn"]), set: Some("tunes")),
            (id: "back", kind: pick(source: Host("tunes"), first: ["harp", "bell"]), set: Some("tunes"), under: true),
            (id: "about", kind: text(long: true)),
        ])),
    ]"#;

    fn form(file: &str) -> ChargenForm {
        let mut db = RecordDb::new();
        crate::chargen::register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
        let outcome = apply_record_file(&mut db, source, file, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        db.get::<ChargenForm>(&RecordId::new("band")).unwrap().clone()
    }

    fn opened(form: &ChargenForm) -> FormValues {
        FormValues::first(form, |t| if *t == WindowText::Host("NewBand".into()) { "A band".into() } else { String::new() })
    }

    #[test]
    fn a_form_opens_with_the_files_values_and_an_empty_required_text_is_missing() {
        let form = form(FILE);
        assert_eq!(form.problem(), None);
        let mut values = opened(&form);
        assert_eq!((values.one("called"), values.one("mood"), values.one("about")), (Some("A band"), Some("merry"), Some("")));
        assert_eq!(values.all("lead"), ["drum", "horn"]);
        assert!(values.missing(&form).is_empty(), "the empty one is not required");
        assert!(values.set(&form, "called", 0, " "));
        assert_eq!(values.missing(&form), ["called"]);
    }

    #[test]
    fn a_value_used_elsewhere_in_the_set_changes_places() {
        let form = form(FILE);
        let mut values = opened(&form);
        assert!(values.set(&form, "lead", 0, "flute"));
        assert_eq!((values.all("lead"), values.all("back")), (&["flute".into(), "horn".into()][..], &["harp".into(), "bell".into()][..]), "unused: only its place");
        assert!(values.set(&form, "lead", 0, "horn"));
        assert_eq!(values.all("lead"), ["horn", "flute"], "inside the field");
        assert!(values.set(&form, "back", 1, "Horn"));
        assert_eq!((values.all("lead"), values.all("back")), (&["bell".into(), "flute".into()][..], &["harp".into(), "Horn".into()][..]), "across the fields of the set");
        let before = values.clone();
        assert!(values.set(&form, "back", 0, "harp"));
        assert_eq!(values, before, "its own value stays");
        assert!(!values.set(&form, "back", 2, "gong") && !values.set(&form, "stage", 0, "gong"), "no such place");
        assert_eq!(values, before);
    }

    #[test]
    fn a_field_more_is_a_line_more_and_a_form_with_a_value_twice_is_told() {
        let more = FILE.replace(r#"(id: "about""#, r#"(id: "guest", kind: pick(source: Host("tunes"), first: ["lute"]), set: Some("tunes")), (id: "about""#);
        let form_more = form(&more);
        let mut values = opened(&form_more);
        assert!(values.set(&form_more, "guest", 0, "drum"));
        assert_eq!((values.one("guest"), values.one("lead")), (Some("drum"), Some("lute")));
        let twice = form(&FILE.replace(r#"["harp", "bell"]"#, r#"["harp", "drum"]"#));
        assert!(twice.problem().unwrap().contains("drum"));
        assert!(ChargenForm::default().problem().is_some());
    }
}
