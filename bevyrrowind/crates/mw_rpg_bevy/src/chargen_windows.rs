//! The creation screen's host, as windows one after another (`sf_ui_screens::chargen_windows`): the flow's `show: windows`
//! over the same picks as the tabs ([`crate::chargen_screen`]). The flow's file says the order, what each window asks and
//! which of the player's game settings are its texts, those of the buttons and headings too ([`word`]; `base/records/chargen.ron`).
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/`: the order and what
//! Back and OK do (`charactercreation.cpp`, in [`sf_rpg::chargen::walk`]), an empty name (`textinput.cpp` `onOkClicked`),
//! what a window says about a pick (`race.cpp` `updateSkills` and `updateSpellPowers`, `class.cpp` `PickClassDialog::updateStats`,
//! `birth.cpp` `updateSpells`), the race window (`race.cpp`: the figure and where it is turned on opening, sex, face and hair by arrows,
//! another race or sex takes the first face and hair, `recountParts`), the buttons `sNext`, `sOK`, `sBack`.
//!
//! Ours, not the original's: the Back action (Escape, a pad's B) is the Back button, and on the first window it leaves the
//! creation; a name of blanks only is an empty one; the button that suggests a name (the original has none, and a pad alone
//! would not get past its first window); Done in the review with something missing leads to the window that asks for it.

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{ChargenFlow, ChargenWalk, StepKind, StepSource, WalkStep, WindowLayout, WindowText};
use sf_ui::Localizer;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::chargen_screen::ChargenFacts;
use sf_ui_screens::{ChargenFigure, ChargenLink, ChargenWindowPart, ChargenWindowsEvent, ChargenWindowsIntent, ChargenWindowsModel};
use tes3::esp::{Birthsign, Class, Race, Spell, SpellType};

use crate::chargen_screen::{
    CHARGEN, ChargenHost, Lacking, attributes_of, bonuses_of, confirm, numbers_text, preview_of, show, skills_of, specialization_of, spell_names, suggests, tr,
};
use crate::chargen_ways::{Answer, answer, gone, missing_field};
use crate::dialogue::gmst_text;
use crate::stats::MwStats;

/// The windows' asks → picks and steps, then the window that is open now.
pub(crate) fn host(world: &mut World) {
    let events: Vec<ChargenWindowsEvent> = world.resource_mut::<Messages<ChargenWindowsEvent>>().drain().collect();
    let Some(stats) = world.get_resource::<MwStats>().cloned() else { return };
    for event in events {
        let Some(mut host) = world.get::<ChargenHost>(event.screen).cloned() else { continue };
        let Some(window) = host.window() else { continue };
        if host.ways.id(&host.flow.windows[window]) != event.window {
            continue;
        }
        host.refused = None;
        if let Answer::Done(step) = answer(&mut host, &stats, window, &event.intent) {
            finish(world, &stats, event.screen, host, window, step);
            continue;
        }
        let step = match event.intent {
            ChargenWindowsIntent::Pick { part, option } => {
                let Some(step) = host.asked(window, part) else { continue };
                host.pick_anew(step, option);
                None
            }
            ChargenWindowsIntent::Text { part, value } => {
                let Some(step) = host.asked(window, part) else { continue };
                host.choices.set(host.flow.steps[step].id.clone(), value);
                None
            }
            ChargenWindowsIntent::Suggest { part } => {
                let Some(step) = host.asked(window, part) else { continue };
                host.suggest(&stats.db, step);
                None
            }
            ChargenWindowsIntent::Open { link, .. } => host.walk.as_mut().filter(|_| link < window).map(|w| w.reopen(link)),
            ChargenWindowsIntent::Back => {
                let Some(walk) = host.walk.as_mut() else { continue };
                if walk.at_start() {
                    info!("chargen: left");
                    world.resource_mut::<ScreenStackRes>().0.close(CHARGEN);
                    continue;
                }
                walk.back()
            }
            ChargenWindowsIntent::Done => match missing(&host, window) {
                Some(lacking) => refuse(&mut host, window, lacking),
                None => host.walk.as_mut().map(ChargenWalk::done),
            },
        };
        finish(world, &stats, event.screen, host, window, step);
    }
}

/// After an ask in `window`: the creation ends, or the window that is open now shows.
fn finish(world: &mut World, stats: &MwStats, screen: Entity, mut host: ChargenHost, window: usize, mut step: Option<WalkStep>) {
    // `Closed` is a walk a script leads; this one is chained.
    if step == Some(WalkStep::Finished) {
        if confirm(world, stats, &host) {
            return;
        }
        let lacking = unlisted(&host);
        step = refuse(&mut host, window, lacking);
    }
    if matches!(step, Some(WalkStep::Open(_))) {
        host.ways.leave();
    }
    show(world, stats, screen, host);
}

/// The first required step of `window` without a pick; in the last window, whose Done ends the creation, of the whole flow.
fn missing(host: &ChargenHost, window: usize) -> Option<Lacking> {
    let last = window + 1 == host.flow.windows.len();
    let own = |id: &str| host.flow.windows[window].steps.iter().any(|s| s.id == id);
    let missing = host.choices.missing(&host.flow).into_iter().find(|id| last || own(id))?;
    host.flow.step(missing).map(Lacking::Step)
}

/// Why picks that are all there are no character: a required one that is no longer in its list (a mod that went away).
fn unlisted(host: &ChargenHost) -> Lacking {
    let gone = |i: &usize| host.flow.steps[*i].required && host.flow.steps[*i].kind == StepKind::PickOne && host.picked(*i).is_none();
    (0..host.flow.steps.len()).find(gone).map_or(Lacking::Unknown, Lacking::Step)
}

/// Done in `window` is refused: the window that asks for what is missing says so, the open one if none does.
fn refuse(host: &mut ChargenHost, window: usize, lacking: Lacking) -> Option<WalkStep> {
    host.refused = Some(lacking);
    let Lacking::Step(step) = lacking else { return None };
    let asks = host.flow.window_of(&host.flow.steps[step].id).filter(|w| *w != window)?;
    host.walk.as_mut().map(|walk| walk.reopen(asks))
}

/// What the open window says about a refused Done.
pub(crate) fn notice(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, window: usize) -> String {
    match host.refused {
        None => String::new(),
        Some(Lacking::Unknown) => tr(l, "chargen-window-missing"),
        Some(Lacking::Found) => gone(host, l),
        Some(Lacking::Field(field)) => missing_field(host, db, l, window, field)
            .map_or_else(|| tr(l, "chargen-window-missing"), |title| format!("{} {title}", tr(l, "chargen-note-missing"))),
        Some(Lacking::Step(step)) => {
            let step = &host.flow.steps[step];
            let shown = &host.flow.windows[window];
            let own = shown.missing.as_ref().filter(|_| shown.steps.iter().any(|s| s.id == step.id));
            let ours = || format!("{} {}", tr(l, "chargen-note-missing"), tr(l, &step.title));
            own.map_or_else(ours, |t| text(db, l, t, &ours()))
        }
    }
}

/// A window's text: a game setting, else `fallback`; or a Fluent message.
pub(crate) fn text(db: &RecordDb, l: Option<&Localizer>, text: &WindowText, fallback: &str) -> String {
    match text {
        WindowText::Text(key) => tr(l, key),
        WindowText::Host(setting) => gmst_text(db, setting, fallback),
    }
}

/// What `window` asks, the title of its page: the question of its first step, else what a review calls it.
pub(crate) fn question(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, window: usize) -> String {
    let asked = host.asked(window, 0).map(|i| &host.flow.steps[i]);
    let named = || text(db, l, &host.flow.windows[window].title, &asked.map(|s| tr(l, &s.title)).unwrap_or_default());
    asked.and_then(|s| s.question.as_ref()).map_or_else(named, |key| tr(l, key))
}

/// The host's own word `name`: as the flow's file says, else the Fluent message `key`.
pub(crate) fn word(db: &RecordDb, l: Option<&Localizer>, flow: &ChargenFlow, name: &str, key: &str) -> String {
    flow.words.get(name).map_or_else(|| tr(l, key), |t| text(db, l, t, &tr(l, key)))
}

/// What Done says in the open window: that something follows, or not.
pub(crate) fn done_word(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost) -> String {
    let next = host.walk.as_ref().is_some_and(ChargenWalk::next);
    if next { word(db, l, &host.flow, "next", "chargen-next") } else { word(db, l, &host.flow, "ok", "chargen-ok") }
}

/// The open window for the picks so far.
pub(crate) fn model(world: &mut World, stats: &MwStats, host: &ChargenHost, window: usize) -> ChargenWindowsModel {
    let db = &stats.db;
    let shown = &host.flow.windows[window];
    let steps: Vec<usize> = shown.steps.iter().filter_map(|s| host.flow.step(&s.id)).collect();
    let reviews = steps.iter().any(|i| host.flow.steps[*i].kind == StepKind::Review);
    let sheet = if reviews { preview_of(world, stats, host) } else { None };
    let bodies = world.contains_resource::<sf_character_bevy::Characters>();
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    if let Some(model) = crate::chargen_ways::model(host, stats, l, window) {
        return model;
    }
    let called = |i: usize| {
        let title = shown.steps.iter().find(|s| s.id == host.flow.steps[i].id).and_then(|s| s.title.as_ref());
        title.map(|t| text(db, l, t, &tr(l, &host.flow.steps[i].title))).unwrap_or_default()
    };
    let offers = |i: usize| suggests(&host.flow.steps[i]) && shown.steps.iter().any(|s| s.suggest && s.id == host.flow.steps[i].id);
    let parts = steps.iter().map(|&i| match host.flow.steps[i].kind {
        StepKind::Text => ChargenWindowPart::Text {
            title: called(i),
            value: host.choices.get(&host.flow.steps[i].id).unwrap_or_default().to_owned(),
            suggest: offers(i).then(|| tr(l, "chargen-suggest")),
            long: false,
        },
        StepKind::PickOne => {
            let (title, options, picked) = (called(i), host.options[i].iter().map(|o| o.1.name.clone()).collect(), host.picked(i));
            let stepper = shown.steps.iter().any(|s| s.stepper && s.id == host.flow.steps[i].id);
            if stepper { ChargenWindowPart::Stepper { title, options, picked } } else { ChargenWindowPart::List { title, options, picked } }
        }
        // No window asks for a shape.
        StepKind::Review | StepKind::Shape => ChargenWindowPart::Links(links(db, l, host, window)),
    });
    let mut parts: Vec<ChargenWindowPart> = parts.collect();
    let mut figure = None;
    if let WindowLayout::Portrait { title, turned, under } = &shown.layout {
        figure = Some(ChargenFigure { title: title.as_ref().map(|t| text(db, l, t, "")).unwrap_or_default(), shown: bodies, turned: *turned });
        let given = steps.iter().flat_map(|&i| gives(db, l, host, i));
        let (below, beside): (Vec<_>, Vec<_>) = given.partition(|g| under.iter().any(|u| u == g.name));
        let first = below.len();
        // Those beside stand under each other in a column of their own.
        parts.extend(below.into_iter().chain(beside).enumerate().map(|(n, g)| ChargenWindowPart::Lines { title: g.title, text: joined(&g.lines), under: n != first }));
    }
    let detail = match sheet {
        Some((_, sheet, spells)) => numbers_text(l, stats, &sheet, &spells),
        None if figure.is_some() => String::new(),
        None => steps.iter().filter(|i| host.picked(**i).is_some()).map(|&i| about(db, l, host, i)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"),
    };
    ChargenWindowsModel {
        window: host.ways.id(shown),
        title: question(db, l, host, window),
        parts,
        figure,
        start: None,
        progress: String::new(),
        detail,
        notice: notice(db, l, host, window),
        back: (window > 0 || host.ways.picking()).then(|| word(db, l, &host.flow, "back", "chargen-back")),
        done: Some(done_word(db, l, host)),
    }
}

/// A review's lines: every window before it, with the pick of its first step.
fn links(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, window: usize) -> Vec<ChargenLink> {
    let line = |w: &sf_rpg::chargen::ChargenWindow| {
        let step = w.steps.first().and_then(|s| host.flow.step(&s.id));
        let fallback = step.map(|i| tr(l, &host.flow.steps[i].title)).unwrap_or_default();
        ChargenLink { label: text(db, l, &w.title, &fallback), value: step.and_then(|i| host.picked_name(db, i)).unwrap_or_default() }
    };
    host.flow.windows[..window].iter().map(line).collect()
}

/// What the pick of the step `i` gives, in one text.
fn about(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, i: usize) -> String {
    let block = |g: Gives| (!g.lines.is_empty()).then(|| format!("{}\n{}", g.title, joined(&g.lines)));
    gives(db, l, host, i).into_iter().filter_map(block).collect::<Vec<_>>().join("\n\n")
}

/// One heading over what a pick gives; `name` is the flow's file's for it.
struct Gives {
    name: &'static str,
    title: String,
    /// Words, and a value beside them (may be empty).
    lines: Vec<(String, String)>,
}

/// One line under another: `words value`.
fn joined(lines: &[(String, String)]) -> String {
    lines.iter().map(|(words, value)| format!("{words} {value}").trim_end().to_owned()).collect::<Vec<_>>().join("\n")
}

/// What the pick of the step `i` gives ([`gives_of`]).
fn gives(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, i: usize) -> Vec<Gives> {
    let step = &host.flow.steps[i];
    let (Some(StepSource::Host(provider)), Some(pick)) = (&step.source, host.choices.get(&step.id)) else { return Vec::new() };
    gives_of(db, l, &host.flow, provider, &RecordId::new(pick))
}

/// [`gives_of`] as the tabs show it: no heading without a line.
pub(crate) fn facts_of(db: &RecordDb, l: Option<&Localizer>, flow: &ChargenFlow, provider: &str, pick: &RecordId) -> Vec<ChargenFacts> {
    gives_of(db, l, flow, provider, pick).into_iter().filter(|g| !g.lines.is_empty()).map(|g| ChargenFacts { title: g.title, lines: g.lines }).collect()
}

/// What `pick` of `provider` gives, under the headings of the original's window; its description is in none of them.
fn gives_of(db: &RecordDb, l: Option<&Localizer>, flow: &ChargenFlow, provider: &str, pick: &RecordId) -> Vec<Gives> {
    let valued = |name: &'static str, key: &str, lines: Vec<(String, String)>| Gives { name, title: word(db, l, flow, name, key), lines };
    let block = |name: &'static str, key: &str, lines: Vec<String>| valued(name, key, lines.into_iter().map(|words| (words, String::new())).collect());
    let ids = |spells: &[String]| spells.iter().map(|s| RecordId::new(s)).collect::<Vec<_>>();
    let blocks = match provider {
        "race" => db.get::<Race>(pick).map(|r| {
            vec![valued("race_skills", "chargen-skills", bonuses_of(db, r)), block("race_powers", "chargen-gives", spell_names(db, ids(&r.spells).iter()))]
        }),
        "class" => db.get::<Class>(pick).map(|c| {
            let d = &c.data;
            vec![
                block("specialization", "chargen-specialization", specialization_of(db, c)),
                block("attributes", "chargen-attributes", attributes_of(db, c)),
                block("major", "chargen-major", skills_of(db, [d.major1, d.major2, d.major3, d.major4, d.major5])),
                block("minor", "chargen-minor", skills_of(db, [d.minor1, d.minor2, d.minor3, d.minor4, d.minor5])),
            ]
        }),
        "birthsign" => db.get::<Birthsign>(pick).map(|b| {
            let kinds = [(SpellType::Ability, "sign_abilities"), (SpellType::Power, "sign_powers"), (SpellType::Spell, "sign_spells")];
            let of = |kind| {
                let ids: Vec<RecordId> = ids(&b.spells).into_iter().filter(|id| db.get::<Spell>(id).is_some_and(|s| s.data.spell_type == kind)).collect();
                spell_names(db, ids.iter())
            };
            kinds.map(|(kind, name)| block(name, "chargen-gives", of(kind))).into()
        }),
        _ => None,
    };
    blocks.unwrap_or_default()
}

/// Why the flow's windows cannot be shown, said once per opening; the tabs open instead.
pub(crate) fn unshowable(flow: &ChargenFlow) -> bool {
    let problem = flow.windows_problem();
    if let Some(problem) = &problem {
        warn!("chargen: the windows are not shown, the tabs are: {problem}");
    }
    problem.is_some()
}

#[cfg(test)]
#[path = "chargen_windows_tests.rs"]
pub(crate) mod tests;
