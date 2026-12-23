//! Jobs: the engine's quests. What one asks for, stage by stage, is an `sf.quest.steps` record (`records/jobs.ron`); who gives it, what
//! moves it on and what it pays are dialogue rules (`talk.rs`): effect `Stage`, and rules under [`NEXT`], which nobody says
//! and which fire as soon as what they wait for is so. How far each job is, is the engine's `WorldRpg` in [`Story`]. The HUD's line is the engine's too.

use std::collections::BTreeMap;

use bevy::prelude::*;
use sf_combat_bevy::CombatantDied;
use sf_interaction_bevy::ActivationSystems;
use sf_records::{RecordDb, RecordId};
use sf_rpg::rules::{CmpOp, Concept, DialogueEffect, FactSpec, FactTable, QuestField, Response, Rule, Test};
use sf_rpg::tracked::{QuestNames, QuestSteps, StepText, current_step};
use sf_rpg::{EntryDraft, GameTime, Journal, RpgCommand, StageFlags};
use sf_rpg_ui::tracked_line::{FADE_S, FLASH_S, LINES, TRACKED_LINE, TrackedLine};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui::Localizer;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{QuestLine, QuestLineSettings, QuestLineView, ScreenSystems};

use crate::talk::{Host, Story};

/// The concept of the rules that wait for something instead of being said.
pub(crate) const NEXT: &str = "quest.next"; // content: code (the concept this module asks for)

/// Every job: its name and what it asks for at each stage.
#[derive(Resource, Clone, Default)]
pub struct Jobs(BTreeMap<RecordId, (String, QuestSteps)>);

impl Jobs {
    /// A job's name is the word `job-<id>`, else its id.
    ///
    /// # Errors
    /// A job without steps; the message names it.
    pub fn read(records: &RecordDb, strings: &Localizer) -> Result<Self, String> {
        let read = |(id, steps): (&RecordId, &QuestSteps)| {
            let name = strings.text(&format!("job-{id}")).unwrap_or_else(|| id.to_string());
            if steps.steps.is_empty() { Err(format!("job {id}: no steps")) } else { Ok((id.clone(), (name, steps.clone()))) }
        };
        records.iter::<QuestSteps>().map(read).collect::<Result<_, _>>().map(Self)
    }

    pub(crate) fn has(&self, job: &RecordId) -> bool {
        self.0.contains_key(job)
    }

    /// The words, or their key, for what `job` asks for at `stage`.
    pub(crate) fn step(&self, job: &RecordId, stage: i32) -> Option<&str> {
        self.0.get(job)?.1.at(stage).map(|s| s.text.as_str())
    }
}

impl QuestNames for Jobs {
    fn listed_as(&self, job: &RecordId) -> Option<&str> {
        self.0.get(job).map(|(name, _)| name.as_str())
    }
}

/// Why a rule under [`NEXT`] cannot run.
pub(crate) fn refuse(rule: &Rule, facts: &FactTable) -> Option<String> {
    if !matches!(&rule.concept, Concept::Named(n) if n.as_str() == NEXT) {
        return None;
    }
    if rule.response != Response::default() {
        return Some(format!("nobody says what is under `{NEXT}`"));
    }
    // One that still holds once it has fired would fire for ever.
    let leaves = |quest: &RecordId, to: i32| {
        rule.criteria.iter().any(|c| {
            let its_stage = matches!(facts.spec(c.key), Some(FactSpec::Quest(q)) if q.quest == *quest && q.field == QuestField::Stage);
            its_stage && matches!(c.test, Test::Cmp(CmpOp::Eq, from) if (from - f64::from(to)).abs() > 0.5)
        })
    };
    let ends = rule.effects.iter().any(|e| matches!(e, DialogueEffect::Stage { quest, stage, .. } if leaves(quest, *stage)));
    (!ends).then(|| format!("under `{NEXT}` it needs `quest.<job>.stage = <n>` and an effect that brings that job to another stage"))
}

/// The command for an effect `Stage`. `words`, what it asks for from then on, go into the journal the first time.
pub(crate) fn stage(journal: &Journal, quest: RecordId, stage: i32, finish: bool, words: Option<String>) -> RpgCommand {
    let written = journal.for_quest(&quest).any(|e| e.stage == Some(stage));
    let entry = words.filter(|_| !written).map(|text| EntryDraft { source: None, text, time: GameTime::default() });
    RpgCommand::SetStage { quest, stage, flags: StageFlags { finish, restart: false }, entry }
}

/// The next thing the line says is no news: a game just began or was loaded.
#[derive(Resource)]
struct Quiet(bool);

pub(crate) fn no_news(world: &mut World) {
    world.insert_resource(Quiet(true));
}

pub(crate) fn add(app: &mut App, jobs: Jobs) {
    app.insert_resource(jobs)
        .insert_resource(Quiet(true))
        .init_resource::<QuestLineSettings>()
        .add_systems(Update, (go_on, follow).chain().after(ActivationSystems::Default).before(ScreenSystems::Sync));
    let _ = app.add_tunable(&TRACKED_LINE).bind_resource(|s: &mut QuestLineSettings, v| s.shown = TrackedLine::from_choice(v));
    let _ = app.add_tunable(&LINES).bind_resource(|s: &mut QuestLineSettings, v| s.lines = v);
    let _ = app.add_tunable(&FLASH_S).bind_resource(|s: &mut QuestLineSettings, v| s.flash_s = v);
    let _ = app.add_tunable(&FADE_S).bind_resource(|s: &mut QuestLineSettings, v| s.fade_s = v);
}

/// Needs the engine's quest line on the HUD.
pub(crate) fn add_line(app: &mut App) {
    app.add_systems(Update, show.run_if(resource_changed::<Story>).after(follow).before(ScreenSystems::Sync));
}

/// Asked again only after a death or a change in what one has, did or was told.
fn go_on(mut host: Host, mut deaths: MessageReader<CombatantDied>) {
    if deaths.read().count() > 0 || host.changed() {
        host.go_on();
    }
}

fn follow(mut story: ResMut<Story>, jobs: Res<Jobs>) {
    if !story.is_changed() {
        return;
    }
    let mut next = story.followed.clone();
    if next.follow(&story.world, &*jobs) {
        story.followed = next;
    }
}

fn show(story: Res<Story>, jobs: Res<Jobs>, strings: Res<UiLocalizer>, mut quiet: ResMut<Quiet>, mut view: ResMut<QuestLineView>) {
    let line = story.followed.tracked().and_then(|job| {
        let (name, steps) = jobs.0.get(job)?;
        let step = match current_step(&story.world, job, Some(steps)) {
            Some(StepText::Authored(key)) => strings.0.text(key).unwrap_or_else(|| key.to_owned()),
            Some(StepText::Entry(words)) => words.to_owned(),
            None => String::new(),
        };
        Some(QuestLine { quest: name.clone(), step })
    });
    let news = !std::mem::replace(&mut quiet.0, false) && view.line != line;
    let changes = view.changes + u32::from(news);
    view.set_if_neq(QuestLineView { line, changes });
}
