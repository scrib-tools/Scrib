//! The creation screen's host, as windows one after another (`sf_ui_screens::chargen_windows`): the flow's `show: windows`
//! over the same picks as the tabs ([`crate::chargen_screen`]). The flow's file says the order, what each window asks and
//! which of the player's game settings are its texts (`base/records/chargen.ron`).
//!
//! Ported from `OpenMW` @ `00c983a732bc910914db6693f82f9d4a0664ba89` (GPL-3.0), `apps/openmw/mwgui/`: the order and what
//! Back and OK do (`charactercreation.cpp`, in [`sf_rpg::chargen::walk`]), an empty name (`textinput.cpp` `onOkClicked`),
//! what a window says about a pick (`race.cpp` `updateSkills` and `updateSpellPowers`, `class.cpp` `PickClassDialog::updateStats`,
//! `birth.cpp` `updateSpells`), the buttons `sNext`, `sOK`, `sBack`.
//!
//! Ours, not the original's: the Back action (Escape, a pad's B) is the Back button, and on the first window it leaves the
//! creation; a name of blanks only is an empty one.

use bevy_ecs::prelude::*;
use bevy_log::{info, warn};
use sf_records::{RecordDb, RecordId};
use sf_rpg::chargen::{StepKind, StepSource, WalkStep, WindowText};
use sf_ui::Localizer;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::{ChargenLink, ChargenWindowPart, ChargenWindowsEvent, ChargenWindowsIntent, ChargenWindowsModel};
use tes3::esp::{Birthsign, Class, Race, Spell, SpellType};

use crate::chargen_screen::{CHARGEN, ChargenHost, attributes_of, bonuses_of, confirm, numbers_text, preview_of, show, skills_of, specialization_of, spell_names, tr};
use crate::dialogue::gmst_text;
use crate::stats::MwStats;

/// The windows' asks → picks and steps, then the window that is open now.
pub(crate) fn host(world: &mut World) {
    let events: Vec<ChargenWindowsEvent> = world.resource_mut::<Messages<ChargenWindowsEvent>>().drain().collect();
    let Some(stats) = world.get_resource::<MwStats>().cloned() else { return };
    for event in events {
        let Some(mut host) = world.get::<ChargenHost>(event.screen).cloned() else { continue };
        let Some(window) = host.window() else { continue };
        host.refused = false;
        let step = match event.intent {
            ChargenWindowsIntent::Pick { part, option } => {
                let Some(step) = host.asked(window, part) else { continue };
                host.pick(step, option);
                None
            }
            ChargenWindowsIntent::Text { part, value } => {
                let Some(step) = host.asked(window, part) else { continue };
                host.choices.set(host.flow.steps[step].id.clone(), value);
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
            ChargenWindowsIntent::Done if missing(&host, window) => {
                host.refused = true;
                None
            }
            ChargenWindowsIntent::Done => host.walk.as_mut().map(sf_rpg::chargen::ChargenWalk::done),
        };
        // `Closed` is a walk a script leads; this one is chained.
        if step == Some(WalkStep::Finished) && confirm(world, &stats, &host) {
            continue;
        }
        show(world, &stats, event.screen, host);
    }
}

/// A required step of `window` has no pick.
fn missing(host: &ChargenHost, window: usize) -> bool {
    let missing = host.choices.missing(&host.flow);
    host.flow.windows[window].steps.iter().any(|s| missing.contains(&s.id.as_str()))
}

/// A window's text: a game setting, else `fallback`; or a Fluent message.
fn text(db: &RecordDb, l: Option<&Localizer>, text: &WindowText, fallback: &str) -> String {
    match text {
        WindowText::Text(key) => tr(l, key),
        WindowText::Host(setting) => gmst_text(db, setting, fallback),
    }
}

/// The open window for the picks so far.
pub(crate) fn model(world: &mut World, stats: &MwStats, host: &ChargenHost, window: usize) -> ChargenWindowsModel {
    let db = &stats.db;
    let shown = &host.flow.windows[window];
    let steps: Vec<usize> = shown.steps.iter().filter_map(|s| host.flow.step(&s.id)).collect();
    let reviews = steps.iter().any(|i| host.flow.steps[*i].kind == StepKind::Review);
    let sheet = if reviews { preview_of(world, host) } else { None };
    let l = world.get_resource::<UiLocalizer>().map(|l| &l.0);
    let called = |i: usize| {
        let title = shown.steps.iter().find(|s| s.id == host.flow.steps[i].id).and_then(|s| s.title.as_ref());
        title.map(|t| text(db, l, t, &tr(l, &host.flow.steps[i].title))).unwrap_or_default()
    };
    let parts = steps.iter().map(|&i| match host.flow.steps[i].kind {
        StepKind::Text => ChargenWindowPart::Text { title: called(i), value: host.choices.get(&host.flow.steps[i].id).unwrap_or_default().to_owned() },
        StepKind::PickOne => ChargenWindowPart::List { title: called(i), options: host.options[i].iter().map(|o| o.1.name.clone()).collect(), picked: host.picked(i) },
        StepKind::Review => ChargenWindowPart::Links(links(db, l, host, window)),
    });
    let parts = parts.collect();
    let detail = match sheet {
        Some((_, sheet, spells)) => numbers_text(l, stats, &sheet, &spells),
        None => steps.iter().map(|&i| about(db, l, host, i)).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n"),
    };
    let next = host.walk.as_ref().is_some_and(sf_rpg::chargen::ChargenWalk::next);
    ChargenWindowsModel {
        window: shown.id.clone(),
        size: shown.size.map(|(w, h)| [w, h]),
        parts,
        detail,
        notice: shown.missing.as_ref().filter(|_| host.refused).map(|t| text(db, l, t, &tr(l, "chargen-window-missing"))).unwrap_or_default(),
        back: (window > 0).then(|| gmst_text(db, "sBack", &tr(l, "chargen-back"))),
        done: if next { gmst_text(db, "sNext", &tr(l, "chargen-next")) } else { gmst_text(db, "sOK", &tr(l, "chargen-ok")) },
    }
}

/// A review's lines: every window before it, with the pick of its first step.
fn links(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, window: usize) -> Vec<ChargenLink> {
    let line = |w: &sf_rpg::chargen::ChargenWindow| {
        let step = w.steps.first().and_then(|s| host.flow.step(&s.id));
        let fallback = step.map(|i| tr(l, &host.flow.steps[i].title)).unwrap_or_default();
        ChargenLink { label: text(db, l, &w.title, &fallback), value: step.and_then(|i| host.picked_name(i)).unwrap_or_default() }
    };
    host.flow.windows[..window].iter().map(line).collect()
}

/// What the pick of the step `i` gives, under the headings of the original's window; its description is in none of them.
fn about(db: &RecordDb, l: Option<&Localizer>, host: &ChargenHost, i: usize) -> String {
    let step = &host.flow.steps[i];
    let (Some(StepSource::Host(provider)), Some(pick)) = (&step.source, host.choices.get(&step.id)) else { return String::new() };
    let pick = RecordId::new(pick);
    let block = |setting: &str, key: &str, lines: Vec<String>| {
        (!lines.is_empty()).then(|| format!("{}\n{}", gmst_text(db, setting, &tr(l, key)), lines.join("\n")))
    };
    let ids = |spells: &[String]| spells.iter().map(|s| RecordId::new(s)).collect::<Vec<_>>();
    let blocks = match provider.as_str() {
        "race" => db.get::<Race>(&pick).map(|r| {
            vec![block("sBonusSkillTitle", "chargen-skills", bonuses_of(db, r)), block("sRaceMenu7", "chargen-gives", spell_names(db, ids(&r.spells).iter()))]
        }),
        "class" => db.get::<Class>(&pick).map(|c| {
            let d = &c.data;
            vec![
                block("sChooseClassMenu1", "chargen-specialization", specialization_of(db, c)),
                block("sChooseClassMenu2", "chargen-attributes", attributes_of(db, c)),
                block("sChooseClassMenu3", "chargen-major", skills_of(db, [d.major1, d.major2, d.major3, d.major4, d.major5])),
                block("sChooseClassMenu4", "chargen-minor", skills_of(db, [d.minor1, d.minor2, d.minor3, d.minor4, d.minor5])),
            ]
        }),
        "birthsign" => db.get::<Birthsign>(&pick).map(|b| {
            let kinds = [(SpellType::Ability, "sBirthsignmenu1"), (SpellType::Power, "sPowers"), (SpellType::Spell, "sBirthsignmenu2")];
            let of = |kind| {
                let ids: Vec<RecordId> = ids(&b.spells).into_iter().filter(|id| db.get::<Spell>(id).is_some_and(|s| s.data.spell_type == kind)).collect();
                spell_names(db, ids.iter())
            };
            kinds.map(|(kind, setting)| block(setting, "chargen-gives", of(kind))).to_vec()
        }),
        _ => None,
    };
    blocks.unwrap_or_default().into_iter().flatten().collect::<Vec<_>>().join("\n\n")
}

/// Why the flow's windows cannot be shown, said once per opening; the tabs open instead.
pub(crate) fn unshowable(flow: &sf_rpg::chargen::ChargenFlow) -> bool {
    let problem = flow.windows_problem();
    if let Some(problem) = &problem {
        warn!("chargen: the windows are not shown, the tabs are: {problem}");
    }
    problem.is_some()
}

#[cfg(test)]
#[path = "chargen_windows_tests.rs"]
mod tests;
