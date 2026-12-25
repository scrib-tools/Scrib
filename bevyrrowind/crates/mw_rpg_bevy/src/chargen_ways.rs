//! The ways to a window's pick (`sf_rpg::chargen::ChargenWay`), over [`crate::chargen_windows`]: a menu, then the window's list or
//! a form whose fields open a chooser, or questions and what the answers come to. Which ways there are, their words, the form's
//! fields and the questions' results are the flow's files (`base/records/chargen.ron`, `chargen_class.ron`, `chargen_questions.ron`).
//!
//! - **Every entry to the window is the menu**, also from a review. It has a Done only while the pick is no line of the list (a class
//!   of their own): no way but making it again would keep that one ([`kept`]). Back from a way then keeps it; only OK takes another.
//! - **A form keeps what is in it** while the creation is open.
//! - **What a form makes** is a class today ([`class_of`]): the pick becomes [`DRAFT`] when one leaves the form.
//! - **A long text** is a button that opens a window with the text alone.
//! - **Questions** start at the first with nothing counted each time they are entered, their answers in another order; the last
//!   answer opens a window that says the result. Back and OK in it both take it. Over a question stands which of how many it is;
//!   Back in it opens the one before, on the answer it had, which no longer counts; in the first it leaves the questions.
//! - **From the tabs** ([`crate::chargen_screen`]) a way opens without the menu and leads back to the question: Done with what it came to,
//!   Back always without, as everywhere else on that screen.
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/`: `class.cpp`
//! (`ClassChoiceDialog`, `CreateClassDialog`, `Select*Dialog`, `DescriptionDialog`), `charactercreation.cpp` (`onClassChoice`,
//! `onCreateClassDialogDone`, `onCreateClassDialogBack`: Back takes the class too; `onClassQuestionChosen`,
//! `showClassQuestionDialog`, `onGenerateClassBack`, `onGenerateClassDone`).
//!
//! Ours, not the original's: OK without a name says what is missing (there: nothing happens), and Back without one takes no
//! class; the Back action closes the description, which keeps what was typed; a question has a Back and says its number (there: neither,
//! one answers all of them); the menu's Done over a class of their own; a result that the player's data does not have is said in the menu and not taken.

use std::collections::BTreeMap;

use bevy_log::warn;
use mw_rpg::checks::stat_name;
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{
    Asking, ChargenFlow, ChargenForm, ChargenWindow, FieldKind, FormField, FormValues, Question, QuestionSource, Questionnaire, StepKind, StepSource, WalkStep, Way, WindowText,
};
use sf_rpg::rules::splitmix64;
use sf_ui::{FluentArgs, Localizer};
use sf_ui_screens::{ChargenWindowPart, ChargenWindowsIntent, ChargenWindowsModel, ChargenWindowsPart};
use tes3::esp::Class;

use crate::chargen_made::{DRAFT, class_of};
use crate::chargen_screen::{ChargenHost, Lacking, SPECIALIZATION_NAMES};
use crate::chargen_windows::{done_word, notice, question, text, word};
use crate::stats::MwStats;

/// Where in the ways of the open window the player is, and what they filled in.
#[derive(Clone, Debug, Default)]
pub(crate) struct Ways {
    way: Option<usize>,
    /// The field of the form and its place that a chooser is open for.
    asking: Option<(usize, usize)>,
    /// The pick a way was entered with when it is in no list ([`kept`]): Back from the way has it again.
    before: Option<String>,
    /// The button the last closed window was opened with.
    from: Option<ChargenWindowsPart>,
    forms: BTreeMap<String, (ChargenForm, FormValues)>,
    /// The questions of each questionnaire that can be asked.
    questions: BTreeMap<String, (Questionnaire, Vec<Question>)>,
    /// The walk through them, while that way is open.
    quiz: Option<Asking>,
    /// What the answers came to: the pick's id and its name.
    found: Option<(String, String)>,
    /// What the last answers came to when the player's data does not have it.
    gone: String,
    /// Makes the order of the answers; another number each time the questions are entered.
    pub(crate) seed: u64,
    /// The class of their own.
    pub(crate) made: Option<Class>,
}

/// What a window with ways shows.
enum View<'a> {
    /// The window's steps, by a way or because it has none.
    Steps,
    Menu,
    Form(&'a str),
    /// A chooser or a long text: the form, the field, its place.
    Field(&'a str, usize, usize),
    /// The open question of this record.
    Question(&'a str),
    /// What the answers came to.
    Found,
}

/// What became of an ask.
pub(crate) enum Answer {
    /// It is the window's own, as without ways.
    Unasked,
    Done(Option<WalkStep>),
}

impl Ways {
    /// Fills the forms of the flow and finds its questions, and takes the ways out of it that lead nowhere, each said once.
    /// `asked`: the player's own questions. `seed`: [`Self::seed`]'s first.
    pub(crate) fn open(stats: &MwStats, l: Option<&Localizer>, flow: &mut ChargenFlow, asked: &[Question], seed: u64) -> Self {
        let (mut forms, mut questions) = (BTreeMap::new(), BTreeMap::new());
        let makes_class = |flow: &ChargenFlow, window: &ChargenWindow| {
            let step = window.steps.first().and_then(|s| flow.step(&s.id));
            matches!(step.map(|i| &flow.steps[i].source), Some(Some(StepSource::Host(h))) if h == "class")
        };
        let picks_one = |flow: &ChargenFlow, window: &ChargenWindow| window.steps.first().and_then(|s| flow.step(&s.id)).is_some_and(|i| flow.steps[i].kind == StepKind::PickOne);
        let can: Vec<(bool, bool)> = flow.windows.iter().map(|w| (makes_class(flow, w), picks_one(flow, w))).collect();
        for (window, (makes, picks)) in flow.windows.iter_mut().zip(can) {
            let id = &window.id;
            window.ways.retain(|way| {
                let ready = match (&way.way, way.way.problem(&stats.db)) {
                    (_, Some(problem)) => Err(problem),
                    (Way::Pick, None) => Ok(()),
                    (Way::Build(_), None) if !makes => Err("nothing can be made for its first step".to_owned()),
                    (Way::Build(form), None) => fill(stats, l, form).map(|filled| _ = forms.insert(form.clone(), filled)),
                    (Way::Questionnaire(_), None) if !picks => Err("its first step is no pick from a list".to_owned()),
                    (Way::Questionnaire(record), None) => ask(stats, record, asked).map(|found| _ = questions.insert(record.clone(), found)),
                };
                if let Err(problem) = &ready {
                    warn!("chargen: a way of the window {id:?} is left out: {problem}");
                }
                ready.is_ok()
            });
        }
        Self { forms, questions, seed, ..Self::default() }
    }

    /// Another window is open, or this one anew: its menu.
    pub(crate) fn leave(&mut self) {
        (self.way, self.asking, self.from) = (None, None, None);
        (self.quiz, self.found, self.before) = (None, None, None);
    }

    /// Into the way `way` of `window`; its questions from the first.
    pub(crate) fn enter(&mut self, window: &ChargenWindow, way: usize) {
        self.leave();
        self.way = Some(way);
        if let Some(Way::Questionnaire(id)) = window.ways.get(way).map(|w| &w.way)
            && let Some((record, questions)) = self.questions.get(id)
        {
            self.seed = splitmix64(self.seed);
            self.quiz = Some(Asking::new(record, questions.clone(), self.seed));
        }
    }

    fn view<'a>(&self, window: &'a ChargenWindow) -> View<'a> {
        if window.ways.is_empty() {
            return View::Steps;
        }
        match (self.way.and_then(|w| window.ways.get(w)).map(|w| &w.way), self.asking) {
            (None, _) => View::Menu,
            (Some(Way::Pick), _) => View::Steps,
            (Some(Way::Build(form)), None) => View::Form(form),
            (Some(Way::Build(form)), Some((field, place))) => View::Field(form, field, place),
            (Some(Way::Questionnaire(_)), _) if self.found.is_some() => View::Found,
            (Some(Way::Questionnaire(record)), _) => View::Question(record),
        }
    }

    /// The id of the window that is shown: the flow's, its way's, the chooser's, the question's.
    pub(crate) fn id(&self, window: &ChargenWindow) -> String {
        let way = self.way.unwrap_or_default();
        match self.view(window) {
            View::Steps if self.way.is_none() || window.ways.is_empty() => window.id.clone(),
            View::Menu => window.id.clone(),
            View::Steps | View::Form(_) => format!("{}/{way}", window.id),
            View::Field(_, field, place) => format!("{}/{way}/{field}.{place}", window.id),
            View::Question(_) | View::Found => format!("{}/{way}/{}", window.id, self.quiz.as_ref().map_or(0, Asking::at)),
        }
    }

    /// The window's steps are shown by a way: there is a menu to go back to.
    pub(crate) fn picking(&self) -> bool {
        self.way.is_some()
    }

    /// The question before the open one, the focus on the answer it had; false: there is none.
    fn question_back(&mut self) -> bool {
        let place = if self.found.is_none() { self.quiz.as_mut().and_then(Asking::back) } else { None };
        if let Some(place) = place {
            self.from = Some(ChargenWindowsPart::Item(0, place));
        }
        place.is_some()
    }

    /// Up one level: from a chooser to its form, else to the menu.
    fn close(&mut self) {
        (self.quiz, self.found) = (None, None);
        if let Some((field, place)) = self.asking.take() {
            self.from = Some(ChargenWindowsPart::Item(field, place));
        } else if let Some(way) = self.way.take() {
            self.from = Some(ChargenWindowsPart::Item(0, way));
        }
    }
}

/// The questionnaire `id` with its questions, its own or the player's (`asked`); an error: it cannot be asked.
fn ask(stats: &MwStats, id: &str, asked: &[Question]) -> Result<(Questionnaire, Vec<Question>), String> {
    let record = stats.db.get::<Questionnaire>(&RecordId::new(id)).ok_or_else(|| format!("no questionnaire {id:?}"))?;
    let questions = match &record.questions {
        QuestionSource::Asked(questions) => questions.clone(),
        QuestionSource::Host(provider) if provider == crate::chargen_questions::PROVIDER => asked.to_vec(),
        QuestionSource::Host(provider) => return Err(format!("the questionnaire {id:?}: no provider {provider:?}")),
    };
    match record.problem(&questions) {
        Some(problem) => Err(format!("the questionnaire {id:?}: {problem}")),
        None => Ok((record.clone(), questions)),
    }
}

/// The form `id` as it opens first; an error: nothing can be made of it.
fn fill(stats: &MwStats, l: Option<&Localizer>, id: &str) -> Result<(ChargenForm, FormValues), String> {
    let form = stats.db.get::<ChargenForm>(&RecordId::new(id)).ok_or_else(|| format!("no form {id:?}"))?.clone();
    let values = FormValues::first(&form, |t| text(&stats.db, l, t, ""));
    for field in &form.fields {
        let FieldKind::Pick { source, first } = &field.kind else { continue };
        let groups = groups(stats, source);
        if let Some(value) = first.iter().find(|v| place_of(&groups, v).is_none()) {
            return Err(format!("the form {id:?}: {value:?} is no pick of {:?}", field.id));
        }
    }
    class_of(&values).map_err(|e| format!("the form {id:?}: {e}"))?;
    Ok((form, values))
}

/// A list by its headings: a title (empty: none), ids and names.
type Groups = Vec<(String, Vec<(String, String)>)>;

/// What a field picks from. The skills stand under their specialization, by name.
fn groups(stats: &MwStats, source: &StepSource) -> Groups {
    let StepSource::Host(provider) = source else { return Vec::new() };
    let db = &stats.db;
    let named = |id: &str| (id.to_owned(), stat_name(db, id).unwrap_or_else(|| id.to_owned()));
    let special = |i: usize| crate::dialogue::gmst_text(db, SPECIALIZATION_NAMES[i], SPECIALIZATION_NAMES[i]);
    match provider.as_str() {
        "specialization" => vec![(String::new(), mw_stats::SPECIALIZATIONS.iter().enumerate().map(|(i, id)| ((*id).to_owned(), special(i))).collect())],
        "attribute" => vec![(String::new(), mw_stats::ATTRIBUTES.iter().map(|id| named(id)).collect())],
        "skill" => {
            let of = |s| {
                let mut skills: Vec<_> = mw_stats::SKILLS.iter().zip(&stats.table.skills).filter(|(_, info)| info.specialization == s).map(|(id, _)| named(id)).collect();
                skills.sort_by(|a, b| a.1.cmp(&b.1));
                (special(s), skills)
            };
            (0..SPECIALIZATION_NAMES.len()).map(of).filter(|g| !g.1.is_empty()).collect()
        }
        _ => Vec::new(),
    }
}

/// Group and place of the value `id`.
fn place_of(groups: &Groups, id: &str) -> Option<(usize, usize)> {
    groups.iter().enumerate().find_map(|(g, (_, items))| Some((g, items.iter().position(|(i, _)| i.eq_ignore_ascii_case(id))?)))
}

/// An ask in the open window: the menu, a form, a chooser, a question and a result are answered here, the window's own steps are not.
pub(crate) fn answer(host: &mut ChargenHost, stats: &MwStats, window: usize, intent: &ChargenWindowsIntent) -> Answer {
    use ChargenWindowsIntent::{Back, Done, Open, Text};
    let shown = host.flow.windows[window].clone();
    if *intent == Back && host.ways.question_back() {
        return Answer::Done(None);
    }
    match (host.ways.view(&shown), intent) {
        (View::Question(_) | View::Found | View::Form(_), Back) if host.is_aside() => host.come_back(false),
        (View::Steps, Back) if host.ways.picking() => to_menu(host, window),
        // A class of their own, or nothing, is no line of the list.
        (View::Steps, Done) if host.ways.picking() => {
            let unlisted = |i: &usize| host.flow.steps[*i].required && host.flow.steps[*i].kind == StepKind::PickOne && host.picked(*i).is_none();
            let Some(step) = shown.steps.iter().filter_map(|s| host.flow.step(&s.id)).find(unlisted) else { return Answer::Unasked };
            host.refused = Some(Lacking::Step(step));
        }
        (View::Steps, _) | (View::Menu, Back) => return Answer::Unasked,
        (View::Menu, Done) if kept(host, &stats.db, window).is_some() => return Answer::Done(host.onward()),
        (View::Menu, Open { link, .. }) if *link < shown.ways.len() => {
            let own = kept(host, &stats.db, window).and_then(|_| host.choices.get(&host.flow.steps[host.asked(window, 0)?].id).map(str::to_owned));
            host.ways.enter(&shown, *link);
            host.ways.before = own;
        }
        (View::Question(record), Open { link, .. }) => answered(host, stats, window, record, *link),
        (View::Found, Back | Done) => {
            if let Some((pick, _)) = host.ways.found.take()
                && let Some(step) = host.asked(window, 0)
            {
                host.choices.set(host.flow.steps[step].id.clone(), pick);
            }
            if *intent == Done {
                return Answer::Done(host.onward());
            }
            to_menu(host, window);
        }
        (View::Form(form), intent) => return Answer::Done(in_form(host, window, form, intent)),
        (View::Field(form, field, place), Open { part, link }) => {
            if let Some((form, values)) = host.ways.forms.get_mut(form)
                && let Some(FormField { id, kind: FieldKind::Pick { source, .. }, .. }) = form.fields.get(field)
                && let Some((value, _)) = groups(stats, source).get(*part).and_then(|g| g.1.get(*link))
            {
                values.set(form, id, place, value);
                host.ways.close();
            }
        }
        (View::Field(form, field, place), Text { value, .. }) => write(host, form, field, place, value),
        (View::Field(..), Back | Done) => host.ways.close(),
        (View::Question(_), Back) => to_menu(host, window),
        _ => {}
    }
    Answer::Done(None)
}

/// Back from a way to the window's menu, with the pick of one's own it was entered with.
fn to_menu(host: &mut ChargenHost, window: usize) {
    let own = host.ways.before.take();
    host.ways.close();
    if let Some((own, step)) = own.zip(host.asked(window, 0)) {
        host.choices.set(host.flow.steps[step].id.clone(), own);
    }
}

/// The name of the window's pick when it stands and is no line of its list: the class the player made here or came with.
fn kept(host: &ChargenHost, db: &RecordDb, window: usize) -> Option<String> {
    let step = host.asked(window, 0)?;
    if host.picked(step).is_some() {
        return None;
    }
    match &host.ways.made {
        Some(made) if host.choices.get(&host.flow.steps[step].id) == Some(DRAFT) => Some(made.name.clone()),
        _ => host.picked_name(db, step),
    }
}

/// The answer at `place` of the open question is taken; after the last one the result shows, or the menu says that the
/// player's data does not have it.
fn answered(host: &mut ChargenHost, stats: &MwStats, window: usize, record: &str, place: usize) {
    let ways = &mut host.ways;
    let (Some(quiz), Some((record, _))) = (ways.quiz.as_mut(), ways.questions.get(record)) else { return };
    if !quiz.answer(place) {
        return;
    }
    ways.from = None;
    let Some(pick) = quiz.finished().map(|tallies| record.result(&tallies).to_owned()) else { return };
    if let Some(name) = host.asked(window, 0).and_then(|step| host.name_of(&stats.db, step, &pick)) {
        host.ways.found = Some((pick, name));
    } else {
        warn!("chargen: the answers come to {pick:?}, which is not in the data");
        host.ways.close();
        host.come_back(false);
        host.ways.gone = pick;
        host.refused = Some(Lacking::Found);
    }
}

/// What the menu says after answers that came to something the player's data does not have.
pub(crate) fn gone(host: &ChargenHost, l: Option<&Localizer>) -> String {
    let key = "chargen-found-gone";
    let mut args = FluentArgs::new();
    args.set("pick", host.ways.gone.clone());
    l.filter(|l| l.has(key)).map_or_else(|| format!("{key} {}", host.ways.gone), |l| l.format(key, Some(&args)).into_owned())
}

/// Which question of how many is open.
fn progress(l: Option<&Localizer>, quiz: &Asking) -> String {
    let key = "chargen-question-of";
    let (at, count) = (quiz.at() + 1, quiz.count());
    let mut args = FluentArgs::new();
    args.set("at", at);
    args.set("count", count);
    l.filter(|l| l.has(key)).map_or_else(|| format!("{key} {at} {count}"), |l| l.format(key, Some(&args)).into_owned())
}

/// Puts `value` into a field of a form.
fn write(host: &mut ChargenHost, form: &str, field: usize, place: usize, value: &str) {
    if let Some((form, values)) = host.ways.forms.get_mut(form)
        && let Some(id) = form.fields.get(field).map(|f| &f.id)
    {
        values.set(form, id, place, value);
    }
}

/// An ask in the form itself; its parts are its fields.
fn in_form(host: &mut ChargenHost, window: usize, form: &str, intent: &ChargenWindowsIntent) -> Option<WalkStep> {
    let (record, values) = host.ways.forms.get(form)?;
    let missing = values.missing(record).first().and_then(|id| record.fields.iter().position(|f| f.id == *id));
    match (intent, missing) {
        (ChargenWindowsIntent::Text { part, value }, _) => write(host, form, *part, 0, value),
        (ChargenWindowsIntent::Open { part, link }, _) => (host.ways.asking, host.ways.from) = (Some((*part, *link)), None),
        (ChargenWindowsIntent::Done, Some(field)) => host.refused = Some(Lacking::Field(field)),
        (ChargenWindowsIntent::Done | ChargenWindowsIntent::Back, None) => {
            match class_of(values) {
                Ok(class) => {
                    host.ways.made = Some(class);
                    let step = host.asked(window, 0)?;
                    host.choices.set(host.flow.steps[step].id.clone(), DRAFT);
                }
                Err(e) => warn!("chargen: no class of one's own: {e}"),
            }
            if *intent == ChargenWindowsIntent::Done {
                return host.onward();
            }
            to_menu(host, window);
        }
        (ChargenWindowsIntent::Back, Some(_)) => to_menu(host, window),
        _ => {}
    }
    None
}

/// What a refused Done of a form says is missing.
pub(crate) fn missing_field(host: &ChargenHost, db: &RecordDb, l: Option<&Localizer>, window: usize, field: usize) -> Option<String> {
    let View::Form(form) = host.ways.view(&host.flow.windows[window]) else { return None };
    host.ways.forms.get(form)?.0.fields.get(field).map(|f| titled(db, l, f.title.as_ref()))
}

/// A text of a file; without one nothing, without its game setting the setting's name.
pub(crate) fn titled(db: &RecordDb, l: Option<&Localizer>, title: Option<&WindowText>) -> String {
    title.map_or_else(String::new, |t| text(db, l, t, if let WindowText::Host(setting) = t { setting } else { "" }))
}

/// The menu, form, chooser, question or result that is open; `None`: the window's own steps are.
pub(crate) fn model(host: &ChargenHost, stats: &MwStats, l: Option<&Localizer>, window: usize) -> Option<ChargenWindowsModel> {
    let db = &stats.db;
    let shown = &host.flow.windows[window];
    let back = || Some(word(db, l, &host.flow, "back", "chargen-back"));
    let buttons = |title, labels, marked, under| ChargenWindowPart::Buttons { title, labels, marked, under };
    let empty = ChargenWindowsModel { window: host.ways.id(shown), title: question(db, l, host, window), start: host.ways.from, notice: notice(db, l, host, window), ..ChargenWindowsModel::default() };
    Some(match host.ways.view(shown) {
        View::Steps => return None,
        View::Menu => {
            let labels = shown.ways.iter().map(|w| titled(db, l, Some(&w.title))).collect();
            let back = back().filter(|_| window > 0);
            let kept = kept(host, db, window);
            let done = kept.is_some().then(|| done_word(db, l, host));
            ChargenWindowsModel { detail: kept.unwrap_or_default(), parts: vec![buttons(String::new(), labels, None, false)], back, done, ..empty }
        }
        View::Question(_) => {
            let quiz = host.ways.quiz.as_ref()?;
            let answers = quiz.answers().into_iter().map(str::to_owned).collect();
            ChargenWindowsModel { progress: progress(l, quiz), detail: quiz.question()?.text.clone(), parts: vec![buttons(String::new(), answers, None, false)], back: back(), ..empty }
        }
        View::Found => {
            let said = |name, key| word(db, l, &host.flow, name, key);
            ChargenWindowsModel {
                detail: format!("{}\n\n{}", said("found", "chargen-found"), host.ways.found.as_ref()?.1),
                back: Some(said("found_back", "chargen-back")),
                done: Some(said("found_ok", "chargen-ok")),
                ..empty
            }
        }
        View::Form(form) => {
            let (form, values) = host.ways.forms.get(form)?;
            let part = |f: &FormField| {
                let title = titled(db, l, f.title.as_ref());
                match &f.kind {
                    FieldKind::Text { long: false, .. } => ChargenWindowPart::Text { title, value: values.one(&f.id).unwrap_or_default().to_owned(), suggest: None, long: false },
                    FieldKind::Text { long: true, .. } => buttons(String::new(), vec![title], None, f.under),
                    FieldKind::Pick { source, .. } => {
                        let groups = groups(stats, source);
                        let name = |id: &String| place_of(&groups, id).map_or_else(|| id.clone(), |(g, i)| groups[g].1[i].1.clone());
                        buttons(title, values.all(&f.id).iter().map(name).collect(), None, f.under)
                    }
                }
            };
            ChargenWindowsModel { parts: form.fields.iter().map(part).collect(), back: back(), done: Some(done_word(db, l, host)), ..empty }
        }
        View::Field(form, field, place) => {
            let (form, values) = host.ways.forms.get(form)?;
            let field = form.fields.get(field)?;
            let asks = titled(db, l, field.asks.as_ref().or(field.title.as_ref()));
            let value = values.all(&field.id).get(place).cloned().unwrap_or_default();
            match &field.kind {
                FieldKind::Text { long, .. } => {
                    let parts = vec![ChargenWindowPart::Text { title: String::new(), value, suggest: None, long: *long }];
                    ChargenWindowsModel { title: asks, parts, done: Some(word(db, l, &host.flow, "written", "chargen-ok")), ..empty }
                }
                FieldKind::Pick { source, .. } => {
                    let groups = groups(stats, source);
                    let now = place_of(&groups, &value);
                    let part = |(g, (title, items)): (usize, (String, Vec<(String, String)>))| {
                        buttons(title, items.into_iter().map(|i| i.1).collect(), now.filter(|n| n.0 == g).map(|n| n.1), false)
                    };
                    let cancel = Some(word(db, l, &host.flow, "cancel", "chargen-cancel"));
                    ChargenWindowsModel { title: asks, parts: groups.into_iter().enumerate().map(part).collect(), back: cancel, ..empty }
                }
            }
        }
    })
}

#[cfg(test)]
#[path = "chargen_ways_tests.rs"]
pub(crate) mod tests;
