//! The quest the host player follows (superfargoth quests.md "Tracked quest"): [`Rpg::quests`] kept with the world, and
//! its line on the HUD.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_ui::book::{BookOptions, parse_with};
use sf_records::RecordId;
use sf_rpg::tracked::{PlayerQuests, QuestSteps, StepText, TrackCommand, current_step};
use sf_rpg_ui::JournalLabels;
use sf_rpg_ui::tracked_line::{FADE_S, FLASH_S, LINES, TRACKED_LINE, TrackedLine};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{QuestLine, QuestLineSettings, QuestLineView, ScreenLabels, ScreenSystems, TrackAsked};

use crate::dialogue::Rpg;
use crate::stats::MwStats;

/// `Update`: an open journal pauses virtual time, and the quest is chosen there.
pub(crate) fn add(app: &mut App) {
    app.add_message::<TrackAsked>()
        .init_resource::<LastShown>()
        .init_resource::<QuestLineView>()
        .init_resource::<QuestLineSettings>()
        .add_systems(Update, (localize_labels.before(ScreenSystems::Spawn), (track_asked, follow, tell_hud).chain().after(ScreenSystems::Sync)));
    let _ = app.add_tunable(&TRACKED_LINE).bind_resource(|s: &mut QuestLineSettings, v| s.shown = TrackedLine::from_choice(v));
    let _ = app.add_tunable(&LINES).bind_resource(|s: &mut QuestLineSettings, v| s.lines = v);
    let _ = app.add_tunable(&FLASH_S).bind_resource(|s: &mut QuestLineSettings, v| s.flash_s = v);
    let _ = app.add_tunable(&FADE_S).bind_resource(|s: &mut QuestLineSettings, v| s.fade_s = v);
}

/// The quest and the step the HUD said last, as the game has them (before translation).
#[derive(Resource, Default, PartialEq)]
enum LastShown {
    /// A world just began or was loaded: what it says is no news.
    #[default]
    Unknown,
    Said(Option<(RecordId, String)>),
}

/// A load puts back what the host player follows; the HUD shows it without a flash.
pub fn restore(world: &mut World, quests: PlayerQuests) {
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.quests = quests;
    }
    world.insert_resource(LastShown::Unknown);
}

/// The followed quest and its step for the HUD, written only when they changed.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_hud(
    rpg: Res<Rpg>,
    records: Option<Res<LiveRecords>>,
    stats: Option<Res<MwStats>>,
    localizer: Option<Res<UiLocalizer>>,
    mut last: ResMut<LastShown>,
    mut view: ResMut<QuestLineView>,
) {
    let news = rpg.is_changed() || last.is_changed();
    if !news && !records.as_ref().is_some_and(DetectChanges::is_changed) && !localizer.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    let db = records.as_ref().map(|l| &*l.0).or_else(|| stats.as_ref().map(|s| &*s.db));
    let (mut said, mut line) = (None, None);
    if let Some(quest) = rpg.quests.tracked() {
        let authored = db.and_then(|db| db.get::<QuestSteps>(quest));
        let (raw, step) = match current_step(&rpg.state.world, quest, authored) {
            Some(StepText::Authored(text)) => (text, localizer.as_ref().map_or_else(|| text.to_owned(), |l| l.0.format(text, None).into_owned())),
            Some(StepText::Entry(text)) => (text, one_line(text)),
            None => ("", String::new()),
        };
        said = Some((quest.clone(), raw.to_owned()));
        line = Some(QuestLine { quest: rpg.quest_name(quest).unwrap_or_default(), step });
    }
    let said = LastShown::Said(said);
    let changes = view.changes + u32::from(*last != LastShown::Unknown && *last != said);
    last.set_if_neq(said);
    view.set_if_neq(QuestLineView { line, changes });
}

/// A journal entry without its markup and line breaks.
fn one_line(entry: &str) -> String {
    let (doc, _) = parse_with(entry, BookOptions { trim_after_last_break: false });
    doc.plain_text().split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The journal's track button.
fn track_asked(mut asked: MessageReader<TrackAsked>, mut rpg: ResMut<Rpg>) {
    for TrackAsked(command) in asked.read() {
        rpg.track(command.clone());
    }
}

/// The button's words (English fallbacks in `ScreenLabels::default`).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn localize_labels(localizer: Option<Res<UiLocalizer>>, labels: Option<ResMut<ScreenLabels>>) {
    let (Some(localizer), Some(mut labels)) = (localizer.filter(DetectChanges::is_changed), labels) else { return };
    let labels = &mut *labels;
    for (field, key, args) in [
        (&mut labels.track, "journal-track", &[] as &[&str]),
        (&mut labels.untrack, "journal-untrack", &[]),
        (&mut labels.tracked, "journal-tracked", &["quest"]),
    ] {
        if let Some(words) = localizer.0.template(key, args) {
            *field = words;
        }
    }
}

impl Rpg {
    /// Applies the player's command; `false`: it changed nothing.
    pub fn track(&mut self, command: TrackCommand) -> bool {
        let mut next = self.quests.clone();
        let changed = next.apply(command, &self.state.world, self.journal_db());
        self.quests = next;
        changed
    }
}

/// After the world changed. Writes only what changed: a changed [`Rpg`] lays an open journal out again.
fn follow(mut rpg: ResMut<Rpg>) {
    if !rpg.is_changed() {
        return;
    }
    let mut next = rpg.quests.clone();
    if next.follow(&rpg.state.world, rpg.journal_db()) {
        rpg.quests = next;
    }
}

#[cfg(test)]
#[path = "quest_track_tests.rs"]
mod tests;
