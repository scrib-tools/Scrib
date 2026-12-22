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
        .init_resource::<Followed>()
        .init_resource::<LastShown>()
        .init_resource::<QuestLineView>()
        .init_resource::<QuestLineSettings>()
        .add_systems(Update, (localize_labels.before(ScreenSystems::Spawn), (track_asked, follow, tell_hud).chain().after(ScreenSystems::Sync)));
    let _ = app.add_tunable(&TRACKED_LINE).bind_resource(|s: &mut QuestLineSettings, v| s.shown = TrackedLine::from_choice(v));
    let _ = app.add_tunable(&LINES).bind_resource(|s: &mut QuestLineSettings, v| s.lines = v);
    let _ = app.add_tunable(&FLASH_S).bind_resource(|s: &mut QuestLineSettings, v| s.flash_s = v);
    let _ = app.add_tunable(&FADE_S).bind_resource(|s: &mut QuestLineSettings, v| s.fade_s = v);
}

/// What the followed quest and its line depend on. `Rpg` itself changes with every fixed tick of the scripts.
#[derive(Clone, PartialEq)]
struct Basis {
    log: u64,
    journal: u64,
    quests: PlayerQuests,
}

impl Basis {
    fn of(rpg: &Rpg) -> Self {
        let world = &rpg.state.world;
        Self { log: world.quests.revision(), journal: world.journal.revision(), quests: rpg.quests.clone() }
    }
}

/// What [`follow`] looked at last; written each time it looks.
#[derive(Resource, Default)]
struct Followed(Option<Basis>);

/// What the HUD said last; written each time the line is made. `None`: a world just began or was loaded, or the line was
/// off, and what it says is no news.
#[derive(Resource, Default)]
struct LastShown(Option<Shown>);

struct Shown {
    of: Basis,
    /// The quest and its step as the game has them (before translation).
    said: Option<(RecordId, String)>,
}

/// A load puts back what the host player follows; the HUD shows it without a flash.
pub fn restore(world: &mut World, quests: PlayerQuests) {
    if let Some(mut rpg) = world.get_resource_mut::<Rpg>() {
        rpg.quests = quests;
    }
    world.insert_resource(LastShown::default());
}

/// The followed quest and its step for the HUD, made only when they may have changed and the line's setting is on.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell_hud(
    rpg: Res<Rpg>,
    records: Option<Res<LiveRecords>>,
    stats: Option<Res<MwStats>>,
    localizer: Option<Res<UiLocalizer>>,
    settings: Res<QuestLineSettings>,
    mut last: ResMut<LastShown>,
    mut view: ResMut<QuestLineView>,
) {
    if settings.shown == TrackedLine::Off {
        // Nothing old stands there for a frame when it comes back on.
        if last.0.is_some() {
            last.0 = None;
            view.line = None;
        }
        return;
    }
    let of = Basis::of(&rpg);
    let other_words = records.as_ref().is_some_and(DetectChanges::is_changed) || localizer.as_ref().is_some_and(DetectChanges::is_changed);
    if !other_words && last.0.as_ref().is_some_and(|l| l.of == of) {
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
    let changes = view.changes + u32::from(last.0.as_ref().is_some_and(|l| l.said != said));
    last.0 = Some(Shown { of, said });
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
fn follow(mut rpg: ResMut<Rpg>, mut last: ResMut<Followed>) {
    let mut now = Basis::of(&rpg);
    if last.0.as_ref() == Some(&now) {
        return;
    }
    if now.quests.follow(&rpg.state.world, rpg.journal_db()) {
        rpg.quests = now.quests.clone();
    }
    last.0 = Some(now);
}

#[cfg(test)]
#[path = "quest_track_tests.rs"]
mod tests;
