//! Character creation as data (`superfargoth/docs/specs/character-creation.md`): a flow of steps (record
//! [`FLOW_RECORD`]) and the player's picks ([`ChargenChoices`]). No game, no UI, no rules: what a pick means is the
//! host's. The step defaults are the quick start.
//!
//! The same steps can be asked in two ways ([`ChargenShow`]): as tabs in any order, or as the flow's `windows`, one after
//! another ([`walk`]).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{RecordDb, RecordError, RecordId};

pub mod build;
pub mod questions;
pub mod walk;

pub use build::{ChargenForm, FORM_RECORD, FieldKind, FormField, FormValues};
pub use questions::{Asking, QUESTIONS_RECORD, Question, QuestionSource, Questionnaire};
pub use walk::{ChargenWalk, WalkStep};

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
    #[serde(default)]
    pub show: ChargenShow,
    /// The windows of [`ChargenShow::Windows`], in order; the tabs never look at them.
    #[serde(default)]
    pub windows: Vec<ChargenWindow>,
    /// The host's own words in the windows (its buttons, the headings over what a pick gives) by the host's names for them;
    /// one that is not here is the host's.
    #[serde(default)]
    pub words: BTreeMap<String, WindowText>,
}

/// How a flow is asked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChargenShow {
    /// One window with a tab per step, in any order.
    #[default]
    Tabs,
    /// One window after another ([`ChargenWalk`]).
    Windows,
}

/// One window of [`ChargenShow::Windows`]. The last window's Done ends the creation.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargenWindow {
    pub id: String,
    /// What a review step calls it.
    pub title: WindowText,
    /// The steps it asks, side by side.
    pub steps: Vec<WindowStep>,
    /// Said when Done finds a required step of it without a pick; absent: the host's own words.
    #[serde(default)]
    pub missing: Option<WindowText>,
    /// Ways to the pick of its first step, one button each in a menu that opens before anything else; none: the steps are
    /// asked at once.
    #[serde(default)]
    pub ways: Vec<ChargenWay>,
    #[serde(default)]
    pub layout: WindowLayout,
}

/// Where a window has what it shows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowLayout {
    /// Its steps side by side, what the picks give in a text beside them.
    #[default]
    Columns,
    /// A picture of the character with a slider that turns it, under them the window's steppers ([`WindowStep::stepper`]); beside
    /// it the other steps, and what the picks give under headings of their own.
    Portrait {
        /// Over the picture; absent: nothing.
        #[serde(default)]
        title: Option<WindowText>,
        /// Where the slider stands when the window opens: a place of 0 to 999, the middle is the front.
        #[serde(default = "front")]
        turned: u16,
        /// What stands under the steps, by the host's names ([`ChargenFlow::words`]); the rest is beside them.
        #[serde(default)]
        under: Vec<String>,
    },
}

fn front() -> u16 {
    500
}

/// One way to the pick of a window ([`ChargenWindow::ways`]).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChargenWay {
    /// Its button in the menu.
    pub title: WindowText,
    pub way: Way,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Way {
    /// The window's steps, as without ways.
    Pick,
    /// This form ([`FORM_RECORD`]); the host makes the pick out of what is in it.
    Build(String),
    /// The questions of this record ([`QUESTIONS_RECORD`]); what the answers come to is the pick.
    Questionnaire(String),
}

impl Way {
    /// Why nobody can go this way. The questions of a host's provider are the host's to check ([`Questionnaire::problem`]).
    #[must_use]
    pub fn problem(&self, db: &RecordDb) -> Option<String> {
        match self {
            Self::Pick => None,
            Self::Build(form) => match db.get::<ChargenForm>(&RecordId::new(form)) {
                Some(record) => record.problem().map(|p| format!("the form {form:?}: {p}")),
                None => Some(format!("no form {form:?}")),
            },
            Self::Questionnaire(id) => match db.get::<Questionnaire>(&RecordId::new(id)) {
                Some(record) => match &record.questions {
                    QuestionSource::Asked(questions) => record.problem(questions).map(|p| format!("the questionnaire {id:?}: {p}")),
                    QuestionSource::Host(_) => None,
                },
                None => Some(format!("no questionnaire {id:?}")),
            },
        }
    }
}

/// A step in a window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowStep {
    /// The id of one of the flow's steps.
    pub id: String,
    /// Over its field or list; absent: nothing.
    #[serde(default)]
    pub title: Option<WindowText>,
    /// A new character starts without the step's default.
    #[serde(default)]
    pub blank: bool,
    /// A text step: beside its field a button puts a text of the host's in, if the host has any (a pad alone types nothing).
    #[serde(default)]
    pub suggest: bool,
    /// A step with a list: one line with the pick and an arrow either side, that goes round; not the whole list.
    #[serde(default)]
    pub stepper: bool,
}

/// A text of a window.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowText {
    /// This Fluent message.
    Text(String),
    /// The game's own text of this name.
    Host(String),
}

impl ChargenFlow {
    /// The place in `steps` of the step `id`.
    #[must_use]
    pub fn step(&self, id: &str) -> Option<usize> {
        self.steps.iter().position(|s| s.id == id)
    }

    /// The place in `windows` of the first one that asks the step `id`.
    #[must_use]
    pub fn window_of(&self, id: &str) -> Option<usize> {
        self.windows.iter().position(|w| w.steps.iter().any(|s| s.id == id))
    }

    /// Why the windows cannot make a character: none, a step that is not there, or a required one nobody asks for.
    #[must_use]
    pub fn windows_problem(&self) -> Option<String> {
        if self.windows.is_empty() {
            return Some("no windows".into());
        }
        let asked = || self.windows.iter().flat_map(|w| &w.steps);
        if let Some(step) = asked().find(|s| self.step(&s.id).is_none()) {
            return Some(format!("a window asks for {:?}, which is no step", step.id));
        }
        if let Some(empty) = self.windows.iter().find(|w| !w.ways.is_empty() && w.steps.is_empty()) {
            return Some(format!("the window {:?} has ways to nothing", empty.id));
        }
        let lists = |s: &WindowStep| self.step(&s.id).is_some_and(|i| self.steps[i].kind == StepKind::PickOne);
        if let Some(step) = asked().find(|s| s.stepper && !lists(s)) {
            return Some(format!("{:?} has no list to step through", step.id));
        }
        if let Some(wide) = self.windows.iter().find(|w| matches!(w.layout, WindowLayout::Portrait { turned: 1000.., .. })) {
            return Some(format!("the picture of the window {:?} opens past the slider's end", wide.id));
        }
        let unasked = self.steps.iter().find(|s| s.required && s.kind.is_answered() && s.default.is_none() && !asked().any(|a| a.id == s.id));
        unasked.map(|s| format!("no window asks for {:?}, which is required and has no default", s.id))
    }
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
    /// Fluent id of what the screen asks while the step is open; absent: its title.
    #[serde(default)]
    pub question: Option<String>,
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
    /// The files an option's picture may be in, tried in order: the first that is there. `{id}` stands for the option's id, other names in
    /// braces for what the host knows of it ([`Self::picture_files`]).
    #[serde(default)]
    pub pictures: Vec<String>,
    /// What a [`StepKind::Shape`] offers.
    #[serde(default)]
    pub shape: Option<ShapeStep>,
}

/// The sliders and parts of a [`StepKind::Shape`], by the names the host's people have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShapeStep {
    /// The sliders in front, in order.
    pub front: Vec<String>,
    /// The parts whose sliders open one at a time: a slider's page and the Fluent id of its title.
    pub pages: Vec<(String, String)>,
    /// The pages a second person moves.
    #[serde(default)]
    pub mixes: Vec<String>,
    /// How much of a second person there is once one is chosen, percent.
    #[serde(default = "first_mix")]
    pub first_mix: u8,
    /// The host's model of the person on the screen; its stand-in without one.
    #[serde(default)]
    pub model: Option<String>,
    /// What the person on the screen wears, by the names the host has for that model.
    #[serde(default)]
    pub worn: Vec<String>,
}

fn first_mix() -> u8 {
    40
}

impl ChargenStep {
    /// [`Self::pictures`] with the names in braces replaced by `words`; a file with a name nobody knows is left out.
    pub fn picture_files<'a>(&'a self, words: &'a [(&'a str, &'a str)]) -> impl Iterator<Item = String> + 'a {
        self.pictures.iter().filter_map(move |file| {
            let mut out = String::new();
            let mut rest = file.as_str();
            while let Some((before, after)) = rest.split_once('{') {
                let (name, after) = after.split_once('}')?;
                out.push_str(before);
                out.push_str(words.iter().find(|(n, w)| *n == name && !w.is_empty())?.1);
                rest = after;
            }
            out.push_str(rest);
            Some(out)
        })
    }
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
    /// The shape of the character's body and face ([`ChargenStep::shape`]). The host keeps it: it is no pick of [`ChargenChoices`].
    Shape,
}

impl StepKind {
    /// Its answer is a pick of [`ChargenChoices`], so it can be missing.
    #[must_use]
    pub fn is_answered(self) -> bool {
        !matches!(self, Self::Review | Self::Shape)
    }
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

    /// What the windows start from: the defaults, without those of the steps that start `blank`.
    #[must_use]
    pub fn for_windows(flow: &ChargenFlow) -> Self {
        let mut choices = Self::defaults(flow);
        for step in flow.windows.iter().flat_map(|w| &w.steps).filter(|s| s.blank) {
            choices.0.remove(&step.id);
        }
        choices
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
            .filter(|s| s.required && s.kind.is_answered() && self.get(&s.id).is_none_or(|v| v.trim().is_empty()))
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

/// Registers [`FLOW_RECORD`], [`FORM_RECORD`] and [`QUESTIONS_RECORD`] with `db`.
pub fn register_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ChargenFlow>(FLOW_RECORD)?;
    db.register_serde::<ChargenForm>(FORM_RECORD)?;
    db.register_serde::<Questionnaire>(QUESTIONS_RECORD)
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
        parse(FILE)
    }

    fn parse(text: &str) -> ChargenFlow {
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        let source = db.add_source("test", &[]);
        let outcome = apply_record_file(&mut db, source, text, RecordFormat::Ron).unwrap();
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
    fn a_chargen_step_that_shapes_is_never_missing_and_the_windows_leave_it_out() {
        let step = r#"(id: "frame", title: "t-frame", kind: shape, required: true, shape: Some((front: ["reach"], pages: [("mask", "t-mask")], mixes: ["mask"]))),"#;
        let windows = r#"], windows: [(id: "all", title: Text("t"), steps: [(id: "moniker"), (id: "keepsake")])], grants: ["#;
        let flow = parse(&FILE.replace("(id: \"summary\"", &format!("{step} (id: \"summary\"")).replace("], grants: [", windows));
        let shape = ShapeStep { front: vec!["reach".into()], pages: vec![("mask".into(), "t-mask".into())], mixes: vec!["mask".into()], first_mix: 40, model: None, worn: Vec::new() };
        assert_eq!((flow.steps[3].kind, flow.steps[3].shape.as_ref()), (StepKind::Shape, Some(&shape)));
        assert_eq!(ChargenChoices::defaults(&flow).missing(&flow), ["moniker"]);
        assert_eq!(flow.windows_problem(), None);
    }

    #[test]
    fn a_flow_without_a_word_on_it_shows_tabs_and_windows_are_in_the_files_order() {
        assert_eq!(flow().show, ChargenShow::Tabs);
        assert!(flow().windows_problem().is_some(), "no windows to show");
        let rows = [
            r#"(id: "who", title: Host("Called"), steps: [(id: "moniker", title: Some(Text("t-moniker")), blank: true, suggest: true)], missing: Some(Host("NoName"))),"#,
            r#"(id: "keep", title: Text("t-keep"), steps: [(id: "keepsake", blank: true), (id: "hat")]),"#,
            r#"(id: "end", title: Text("t-sum"), steps: [(id: "summary")]),"#,
        ];
        let with = |order: [usize; 3]| parse(&FILE.replace("], grants: [", &format!("], show: windows, words: {{\"onward\": Host(\"Go\")}}, windows: [{}], grants: [", order.map(|i| rows[i]).concat())));
        let flow = with([0, 1, 2]);
        assert_eq!((flow.show, flow.windows_problem()), (ChargenShow::Windows, None));
        let ids = |f: &ChargenFlow| f.windows.iter().map(|w| w.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&flow), ["who", "keep", "end"]);
        assert_eq!(ids(&with([1, 0, 2])), ["keep", "who", "end"], "one line moved");
        assert_eq!((flow.window_of("hat"), flow.window_of("shoe")), (Some(1), None));
        assert!(flow.windows[0].steps[0].suggest && !flow.windows[1].steps[0].suggest, "only where the file says so");
        assert_eq!(flow.words.get("onward"), Some(&WindowText::Host("Go".into())));
        assert_eq!(ChargenChoices::defaults(&flow).get("keepsake"), Some("locket"));
        assert_eq!(ChargenChoices::for_windows(&flow).get("keepsake"), None, "it starts blank");

        let mut nothing = flow.clone();
        nothing.windows[2] = ChargenWindow { steps: Vec::new(), ways: vec![ChargenWay { title: WindowText::Text("t".into()), way: Way::Pick }], ..nothing.windows[2].clone() };
        assert!(nothing.windows_problem().unwrap().contains("end"));
        let mut unasked = flow.clone();
        unasked.windows.remove(0);
        assert!(unasked.windows_problem().unwrap().contains("moniker"), "nobody could finish");
        let mut unknown = flow;
        unknown.windows[1].steps[1].id = "shoe".into();
        assert!(unknown.windows_problem().unwrap().contains("shoe"));
    }

    #[test]
    fn a_window_has_the_layout_the_file_gives_it() {
        let with = |layout: &str, step: &str| {
            let window = format!("], windows: [(id: \"keep\", title: Text(\"t-keep\"), steps: [(id: \"{step}\", stepper: true)]{layout})], grants: [");
            parse(&FILE.replace("], grants: [", &window))
        };
        let flow = with("", "keepsake");
        assert!(flow.windows[0].steps[0].stepper && flow.windows[0].layout == WindowLayout::Columns);
        let flow = with(", layout: portrait(title: Some(Host(\"Looks\")), turned: 600, under: [\"tunes\"])", "keepsake");
        let own = WindowLayout::Portrait { title: Some(WindowText::Host("Looks".into())), turned: 600, under: vec!["tunes".into()] };
        assert_eq!(flow.windows[0].layout, own);
        assert!(!flow.windows_problem().unwrap_or_default().contains("list"));
        let plain = with(", layout: portrait()", "keepsake").windows.remove(0).layout;
        assert_eq!(plain, WindowLayout::Portrait { title: None, turned: 500, under: Vec::new() }, "the front");
        assert!(with("", "moniker").windows_problem().unwrap().contains("moniker"), "a text has no list");
        assert!(with(", layout: portrait(turned: 1000)", "keepsake").windows_problem().unwrap().contains("keep"));
    }

    #[test]
    fn a_window_has_the_ways_the_file_gives_it_and_one_without_its_form_is_told() {
        let window = r#"], windows: [(id: "keep", title: Text("t-keep"), steps: [(id: "keepsake")], ways: [
            (title: Host("Choose"), way: pick), (title: Text("t-carve"), way: build("carving")),
            (title: Text("t-ask"), way: questionnaire("riddles")),
        ])], grants: ["#;
        let flow = parse(&FILE.replace("], grants: [", window));
        let ways: Vec<&Way> = flow.windows[0].ways.iter().map(|w| &w.way).collect();
        assert_eq!(ways, [&Way::Pick, &Way::Build("carving".into()), &Way::Questionnaire("riddles".into())]);
        let mut db = RecordDb::new();
        register_kinds(&mut db).unwrap();
        assert_eq!(ways[0].problem(&db), None);
        assert!(ways[1].problem(&db).unwrap().contains("carving"));
        assert!(ways[2].problem(&db).unwrap().contains("riddles"));
        let source = db.add_source("test", &[]);
        db.define(source, RecordId::new("carving"), ChargenForm::default()).unwrap();
        assert!(ways[1].problem(&db).unwrap().contains("no fields"));
        let mut riddles = Questionnaire { questions: QuestionSource::Asked(Vec::new()), leanings: vec!["wit".into()], shuffled: false, results: Vec::new(), otherwise: "locket".into() };
        db.define(source, RecordId::new("riddles"), riddles.clone()).unwrap();
        assert!(ways[2].problem(&db).unwrap().contains("no questions"));
        riddles.questions = QuestionSource::Host("elder".into());
        db.define(source, RecordId::new("riddles"), riddles).unwrap();
        assert_eq!(ways[2].problem(&db), None, "the host's questions are the host's to check");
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

    #[test]
    fn a_chargen_step_names_its_picture_files_in_order_and_leaves_out_what_nobody_knows() {
        let pictures = ["hats/{id}.png", "{shelf}/{id}.png", "hats/{odd.png", "{lost}.png", "plain.png"].map(str::to_owned).into();
        let step = ChargenStep { id: "hat".into(), title: "t-hat".into(), question: None, kind: StepKind::PickOne, source: None, default: None, required: false, pictures, shape: None };
        let files: Vec<String> = step.picture_files(&[("id", "bowler"), ("shelf", "top"), ("lost", "")]).collect();
        assert_eq!(files, ["hats/bowler.png", "top/bowler.png", "plain.png"]);
    }
}
