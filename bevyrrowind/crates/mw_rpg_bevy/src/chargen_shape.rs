//! The creation's step of shaping a person (`superfargoth/docs/specs/human-creator.md`, "Design (way C)"): its rows on
//! `sf_ui_screens`' [`ChargenBody::Rows`], and what the player's asks do to the [`Shaping`] behind them.
//!
//! - **In front**: whom to start from, whom to be a little like and how much, the sliders the step's record names, a button to the rest.
//!   With the game's own look only the first row stands, and "how much" only while there is a second person.
//! - **A part**: a row to choose it, its sliders, a button back.
//! - What the row of an index means is always read from [`ShapeHost::rows`], which the screen's rows are made of too.
//! - The people, the sliders and the parts are records; their words are Fluent ids made from the record's id ([`word`]).

use std::sync::Arc;

use bevy_app::App;
use bevy_ecs::prelude::Resource;
use bevy_log::warn;
use sf_human_bevy::sf_human::HumanShape;
use sf_human_bevy::sf_human::measures::{Book, Shaping, Start};
use sf_records::RecordDb;
use sf_rpg::chargen::ShapeStep;
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Net, Scope, Source, Unit, def};
use sf_ui::{FluentArgs, Localizer};
use sf_ui_screens::{ChargenBody, ChargenIntent, ChargenRow, ChargenRowKind};

use crate::chargen_screen::tr;

/// `ui.chargen.slider_step`: how far one press moves a slider of the person.
pub const SLIDER_STEP: Def<f32> = def!(float "ui.chargen.slider_step" = 0.05)
    .range(0.005, 0.25)
    .unit(Unit::Ratio)
    .help("One press left or right moves a slider of the person by this share of its whole length; a dragged one stops at the same places")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation);

/// Every tunable of the step.
pub const TUNABLES: &[&dyn AnyDef] = &[&SLIDER_STEP];

/// The live [`SLIDER_STEP`].
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub(crate) struct SliderShare(pub f32);

impl Default for SliderShare {
    fn default() -> Self {
        Self(SLIDER_STEP.default_value())
    }
}

pub(crate) fn tune(app: &mut App) {
    app.register_tunables(TUNABLES).init_resource::<SliderShare>();
    let _ = app.add_tunable(&SLIDER_STEP).bind_resource(|s: &mut SliderShare, v| s.0 = v);
}

/// What a row of the step is about.
#[derive(Clone, Debug, PartialEq)]
enum Row {
    From,
    Like,
    HowMuch,
    /// The slider of this name.
    Slider(String),
    Further,
    Part,
    Back,
}

/// The person being shaped, and whom one can choose from.
#[derive(Clone, Debug, Default)]
pub(crate) struct ShapeHost {
    shaping: Shaping,
    book: Arc<Book>,
    /// Whom to start from, with their names, in order.
    starts: Vec<(Start, String)>,
    /// Whom to be a little like: nobody first.
    seconds: Vec<(Option<String>, String)>,
    /// The part whose sliders are open.
    part: Option<String>,
}

impl ShapeHost {
    /// No step asks: the character keeps the shape they have.
    pub(crate) fn kept(shape: &HumanShape) -> Self {
        Self { shaping: Shaping::new(start_of(shape), Vec::new(), 0.0), ..Self::default() }
    }

    /// The step `step` asks, over the people and sliders of `db`; it starts on the `shape` there is, or on the game's own look.
    pub(crate) fn asked(db: &RecordDb, l: Option<&Localizer>, step: &ShapeStep, shape: &HumanShape) -> Self {
        let book = Book::from_records(db);
        for slider in step.front.iter().filter(|s| !book.sliders.contains_key(*s)) {
            warn!("chargen: no slider {slider:?}");
        }
        let mut people: Vec<(String, String)> = book.presets.keys().map(|id| (id.clone(), word(l, "person", id))).collect();
        people.sort_by(|a, b| a.1.cmp(&b.1));
        let start = start_of(shape);
        let mut starts = vec![(Start::Own, tr(l, "chargen-shape-own"))];
        if start != Start::Own {
            starts.push((start.clone(), tr(l, "chargen-shape-now")));
        }
        starts.extend(people.iter().map(|(id, name)| (Start::Preset(id.clone()), name.clone())));
        let nobody = (None, tr(l, "chargen-shape-nobody"));
        let seconds = std::iter::once(nobody).chain(people.into_iter().map(|(id, name)| (Some(id), name))).collect();
        let shaping = Shaping::new(start, step.mixes.clone(), f32::from(step.first_mix) / 100.0);
        Self { shaping, book: Arc::new(book), starts, seconds, part: None }
    }

    /// The person all of it comes to; empty for the game's own look.
    pub(crate) fn shape(&self) -> HumanShape {
        self.shaping.shape(&self.book)
    }

    /// The answer of the step: the first person's name.
    pub(crate) fn answer(&self) -> String {
        self.starts.get(self.start()).map(|s| s.1.clone()).unwrap_or_default()
    }

    /// The part whose sliders are open.
    pub(crate) fn part(&self) -> Option<&str> {
        self.part.as_deref()
    }

    fn start(&self) -> usize {
        self.starts.iter().position(|s| s.0 == *self.shaping.start()).unwrap_or_default()
    }

    fn second(&self) -> usize {
        self.seconds.iter().position(|s| s.0.as_deref() == self.shaping.second()).unwrap_or_default()
    }

    fn sliders<'a>(&'a self, part: &'a str) -> impl Iterator<Item = &'a String> {
        self.book.sliders.iter().filter(move |(_, s)| s.page == part).map(|(id, _)| id)
    }

    /// The step's parts that have a slider: the slider's page, and the Fluent id of its title.
    fn parts<'a>(&self, step: &'a ShapeStep) -> Vec<&'a (String, String)> {
        step.pages.iter().filter(|(page, _)| self.sliders(page).next().is_some()).collect()
    }

    /// The place of the open part in [`Self::parts`].
    fn open(&self, step: &ShapeStep) -> Option<usize> {
        let part = self.part.as_ref()?;
        self.parts(step).iter().position(|(page, _)| page == part)
    }

    /// The rows that stand now, in order.
    fn rows(&self, step: &ShapeStep) -> Vec<Row> {
        let slider = |id: &String| Row::Slider(id.clone());
        let parts = self.parts(step);
        if let Some(open) = self.open(step) {
            return std::iter::once(Row::Part).chain(self.sliders(&parts[open].0).map(slider)).chain([Row::Back]).collect();
        }
        let mut rows = vec![Row::From];
        if *self.shaping.start() != Start::Own {
            rows.push(Row::Like);
            rows.extend(self.shaping.second().map(|_| Row::HowMuch));
            rows.extend(step.front.iter().filter(|s| self.book.sliders.contains_key(*s)).map(slider));
            rows.extend((!parts.is_empty()).then_some(Row::Further));
        }
        rows
    }

    /// The rows as the screen shows them; `share`: [`SLIDER_STEP`].
    pub(crate) fn body(&self, l: Option<&Localizer>, step: &ShapeStep, share: f32) -> ChargenBody {
        let choice = |key: &str, value: String| ChargenRow { label: tr(l, key), value, kind: ChargenRowKind::Choice };
        let button = |key: &str| ChargenRow { label: tr(l, key), value: String::new(), kind: ChargenRowKind::Button };
        let slider = |label: String, value: String, at: f32, range: (f32, f32)| {
            let kind = ChargenRowKind::Slider { at, range, step: (range.1 - range.0) * share };
            ChargenRow { label, value, kind }
        };
        let row = |row: Row| match row {
            Row::From => choice("chargen-shape-from", self.answer()),
            Row::Like => choice("chargen-shape-like", self.seconds[self.second()].1.clone()),
            Row::HowMuch => {
                let at = self.shaping.how_much();
                slider(tr(l, "chargen-shape-how-much"), percent(l, at), at, (0.0, 1.0))
            }
            Row::Slider(id) => {
                let at = self.shaping.value(&self.book, &id);
                slider(word(l, "slider", &id), signed(at), at, self.book.sliders[&id].range)
            }
            Row::Further => button("chargen-shape-further"),
            Row::Part => {
                let title = self.open(step).map(|i| tr(l, &self.parts(step)[i].1));
                choice("chargen-shape-part", title.unwrap_or_default())
            }
            Row::Back => button("chargen-back"),
        };
        // The front is page 0.
        ChargenBody::Rows { page: self.open(step).map_or(0, |i| i + 1), rows: self.rows(step).into_iter().map(row).collect() }
    }

    /// What the player asked of a row. `false`: no row of now answers to it.
    pub(crate) fn ask(&mut self, step: &ShapeStep, intent: &ChargenIntent) -> bool {
        let (ChargenIntent::Step { row, .. } | ChargenIntent::Slide { row, .. } | ChargenIntent::Press { row, .. }) = intent else { return false };
        let Some(row) = self.rows(step).into_iter().nth(*row) else { return false };
        let parts = self.parts(step);
        match (row, intent) {
            (Row::From, ChargenIntent::Step { by, .. }) => self.shaping.choose(self.starts[turned(self.start(), *by, self.starts.len())].0.clone()),
            (Row::Like, ChargenIntent::Step { by, .. }) => self.shaping.liken(self.seconds[turned(self.second(), *by, self.seconds.len())].0.clone()),
            (Row::Part, ChargenIntent::Step { by, .. }) => {
                let at = turned(self.open(step).unwrap_or_default(), *by, parts.len());
                self.part = Some(parts[at].0.clone());
            }
            (Row::HowMuch, ChargenIntent::Slide { to, .. }) => self.shaping.mix(*to),
            (Row::Slider(id), ChargenIntent::Slide { to, .. }) => self.shaping.slide(&self.book, &id, *to),
            (Row::Further, ChargenIntent::Press { .. }) => self.part = parts.first().map(|p| p.0.clone()),
            (Row::Back, ChargenIntent::Press { .. }) => self.part = None,
            _ => return false,
        }
        true
    }
}

/// Where somebody of this shape starts from: as they are, or on the game's own look without one.
fn start_of(shape: &HumanShape) -> Start {
    let shape = shape.finite();
    if shape.0.is_empty() { Start::Own } else { Start::Now(shape) }
}

/// `by` places on in a list of `len`, round its ends.
fn turned(at: usize, by: i32, len: usize) -> usize {
    let len = len.max(1);
    let by = by.unsigned_abs() as usize % len * if by < 0 { len - 1 } else { 1 };
    (at + by) % len
}

/// The word for the record `id`: Fluent `chargen-<what>-<id>`, a dash for whatever is no letter or digit. Without one the id itself.
fn word(l: Option<&Localizer>, what: &str, id: &str) -> String {
    let key = word_key(what, id);
    l.filter(|l| l.has(&key)).map_or_else(|| id.to_owned(), |l| l.format(&key, None).into_owned())
}

fn word_key(what: &str, id: &str) -> String {
    format!("chargen-{what}-{}", id.replace(|c: char| !c.is_ascii_alphanumeric(), "-"))
}

/// A share in words.
fn percent(l: Option<&Localizer>, share: f32) -> String {
    let (key, n) = ("chargen-shape-percent", (share * 100.0).round());
    let mut args = FluentArgs::new();
    args.set("n", n);
    l.filter(|l| l.has(key)).map_or_else(|| format!("{n} %"), |l| l.format(key, Some(&args)).into_owned())
}

/// Where a slider stands, to a tenth; the average is plain 0.
fn signed(at: f32) -> String {
    let text = format!("{at:+.1}");
    if text.ends_with("0.0") && text.len() == "+0.0".len() { "0".to_owned() } else { text }
}

#[cfg(test)]
#[path = "chargen_shape_tests.rs"]
mod tests;
