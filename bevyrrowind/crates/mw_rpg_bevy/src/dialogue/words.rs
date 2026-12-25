//! The dialogue host's player-facing words (BG-127): the option rows' words and templates
//! ([`OptionLabels`]), the Persuasion odds tag and the exchange subtitle, English fallbacks here,
//! localised from the builtin mod's Fluent file (`mw_controls_bevy/l10n/en/bevyrrowind.ftl`,
//! "Dialogue") whenever the UI strings change. Templates use the screens' `{hole}` convention
//! ([`sf_rpg_ui::fill`]).

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_calendar::CalendarView;
use sf_rpg::GameTime;
use sf_rpg_ui::{OptionLabels, fill};
use sf_ui_bevy::UiLocalizer;

use super::Rpg;

/// What [`Rpg`] writes for the player outside the stock screens' own labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogueWords {
    /// The option rows (`dialogue-odds-*`, `dialogue-check-*`, `dialogue-req-*`).
    pub options: OptionLabels,
    /// `dialogue-persuasion-odds`: the odds beside an attempt, `{percent} %`.
    pub persuasion_odds: String,
    /// `dialogue-subtitle`: an overheard exchange line, `{name}: {text}`.
    pub subtitle: String,
    /// `journal-day`: the heading of a day's journal entries, `{date} {month} (Day {day})`.
    pub journal_day: String,
    /// `mw-month-<index>`: the months' names; one without a message has the calendar record's.
    pub months: Vec<String>,
    /// `dialogue-item-*`: what a talk gave or took, for a game without its own strings.
    pub items: ItemWords,
}

/// What a talk gave or took: `{item}`, and `{count}` when it is more than one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ItemWords {
    pub added: String,
    pub added_many: String,
    pub removed: String,
    pub removed_many: String,
}

impl Default for ItemWords {
    fn default() -> Self {
        Self {
            added: "{item} has been added to your inventory.".to_owned(),
            added_many: "{count} {item} have been added to your inventory.".to_owned(),
            removed: "{item} has been removed from your inventory.".to_owned(),
            removed_many: "{count} {item} have been removed from your inventory.".to_owned(),
        }
    }
}

impl ItemWords {
    fn localized(l10n: &sf_ui::Localizer) -> Self {
        let fallback = Self::default();
        let many = ["count", "item"];
        Self {
            added: l10n.template("dialogue-item-added", &["item"]).unwrap_or(fallback.added),
            added_many: l10n.template("dialogue-item-added-many", &many).unwrap_or(fallback.added_many),
            removed: l10n.template("dialogue-item-removed", &["item"]).unwrap_or(fallback.removed),
            removed_many: l10n.template("dialogue-item-removed-many", &many).unwrap_or(fallback.removed_many),
        }
    }
}

impl Default for DialogueWords {
    fn default() -> Self {
        Self {
            options: OptionLabels::default(),
            persuasion_odds: "{percent} %".to_owned(),
            subtitle: "{name}: {text}".to_owned(),
            journal_day: "{date} {month} (Day {day})".to_owned(),
            months: Vec::new(),
            items: ItemWords::default(),
        }
    }
}

impl DialogueWords {
    /// From the UI strings; a missing message keeps its fallback.
    pub fn localized(l10n: &sf_ui::Localizer) -> Self {
        let fallback = Self::default();
        Self {
            options: OptionLabels::localized(l10n),
            persuasion_odds: l10n
                .template("dialogue-persuasion-odds", &["percent"])
                .unwrap_or(fallback.persuasion_odds),
            subtitle: l10n.template("dialogue-subtitle", &["name", "text"]).unwrap_or(fallback.subtitle),
            journal_day: l10n.template("journal-day", &["date", "month", "day"]).unwrap_or(fallback.journal_day),
            months: (0..).map_while(|i| l10n.text(&format!("mw-month-{i}"))).collect(),
            items: ItemWords::localized(l10n),
        }
    }

    /// The heading of the entries written `day` days after the calendar's first; the count alone without a calendar.
    pub fn day_heading(&self, calendar: Option<&CalendarView>, day: u32) -> String {
        let passed = (u64::from(day) + 1).to_string();
        let Some(calendar) = calendar else { return format!("Day {passed}") };
        let date = calendar.date(GameTime { day, minute: 0 }.instant());
        let month = usize::try_from(date.month).ok().and_then(|m| self.months.get(m)).map(String::as_str);
        let month = month.or_else(|| calendar.month_name(date.month)).unwrap_or_default();
        fill(&self.journal_day, &[("date", &date.day.to_string()), ("month", month), ("day", &passed)])
    }
}

pub(super) fn add(app: &mut App) {
    app.add_systems(Update, localize);
}

/// Re-reads the words when the UI strings or the host change.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn localize(localizer: Option<Res<UiLocalizer>>, rpg: Option<ResMut<Rpg>>) {
    let (Some(localizer), Some(mut rpg)) = (localizer, rpg) else { return };
    if !(localizer.is_changed() || rpg.is_added()) {
        return;
    }
    let words = DialogueWords::localized(&localizer.0);
    if rpg.words != words {
        rpg.words = words;
        rpg.labels_version += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::DialogueWords;

    /// The builtin strings say what the fallbacks say (so the owner's checks read the same), and
    /// every quick-reply key has its keybinds label.
    #[test]
    fn builtin_strings_match_the_fallbacks_and_label_the_reply_keys() {
        let strings = mw_controls_bevy::strings();
        let words = DialogueWords::localized(&strings.0);
        assert_eq!(words.months.len(), 12);
        assert_eq!(DialogueWords { months: Vec::new(), ..words }, DialogueWords::default());
        let screens = sf_ui_screens::ScreenLabels::default();
        assert_eq!(strings.0.template("dialogue-interjection", &["skill", "text"]), Some(screens.interjection));
        // Morrowind's own word for it.
        assert_eq!(strings.0.template("dialogue-standing", &["value", "highest"]), Some(format!("Disposition {}", screens.standing)));
        for action in sf_rpg_ui::REPLY_ACTIONS {
            let label = format!("keybind-{}-{action}", super::super::replies::CONTEXT);
            assert!(strings.0.has(&label), "no string for {label}");
        }
    }

    /// BG-127: every dialogue tunable is registered by the host, and `mw.persuasion.show_odds`
    /// reaches [`Rpg::show_persuasion_odds`] through the store (on by default).
    #[test]
    fn dialogue_tunables_register_and_show_odds_binds() {
        use sf_tunables_bevy::{SetBy, Tunables, Value};

        use super::super::{Rpg, TUNABLES, register_tunables};
        let mut db = sf_records::RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        let mut app = bevy_app::App::new();
        app.insert_resource(Rpg::new(std::sync::Arc::new(db)).unwrap());
        register_tunables(&mut app);
        app.update();
        assert!(app.world().resource::<Rpg>().show_persuasion_odds);
        assert!(!app.world().resource::<Rpg>().show_standing, "off until the owner has seen it");
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            for def in sf_rpg::TUNABLES.iter().chain(sf_rpg_ui::TUNABLES).chain(TUNABLES) {
                assert!(t.id(def.name()).is_some(), "{} registered", def.name());
            }
            let show = t.id("mw.persuasion.show_odds").unwrap();
            t.set_by(show, Value::Bool(false), SetBy::Console).unwrap();
            let standing = t.id(sf_rpg_ui::SHOW_STANDING.name()).unwrap();
            t.set_by(standing, Value::Bool(true), SetBy::Console).unwrap();
        }
        app.update();
        assert!(!app.world().resource::<Rpg>().show_persuasion_odds, "the classic menu");
        assert!(app.world().resource::<Rpg>().show_standing);
    }
}
