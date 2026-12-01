//! The dialogue host's player-facing words (BG-127): the option rows' words and templates
//! ([`OptionLabels`]), the Persuasion odds tag and the exchange subtitle, English fallbacks here,
//! localised from the builtin mod's Fluent file (`mw_controls_bevy/l10n/en/bevyrrowind.ftl`,
//! "Dialogue") whenever the UI strings change. Templates use the screens' `{hole}` convention
//! ([`sf_rpg_ui::fill`]).

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_rpg_ui::OptionLabels;
use sf_ui_bevy::UiLocalizer;

use super::Rpg;

/// What [`Rpg`] writes for the player outside the stock screens' own labels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DialogueWords {
    /// The option rows (`dialogue-odds-*`, `dialogue-check-*`, `dialogue-req-*`).
    pub options: OptionLabels,
    /// `dialogue-persuasion-odds`: an attempt with its odds shown, `[{percent}%] {label}`.
    pub persuasion_odds: String,
    /// `dialogue-subtitle`: an overheard exchange line, `{name}: {text}`.
    pub subtitle: String,
}

impl Default for DialogueWords {
    fn default() -> Self {
        Self {
            options: OptionLabels::default(),
            persuasion_odds: "[{percent}%] {label}".to_owned(),
            subtitle: "{name}: {text}".to_owned(),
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
                .template("dialogue-persuasion-odds", &["percent", "label"])
                .unwrap_or(fallback.persuasion_odds),
            subtitle: l10n.template("dialogue-subtitle", &["name", "text"]).unwrap_or(fallback.subtitle),
        }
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
        assert_eq!(DialogueWords::localized(&strings.0), DialogueWords::default());
        let screens = sf_ui_screens::ScreenLabels::default();
        assert_eq!(strings.0.template("dialogue-interjection", &["skill", "text"]), Some(screens.interjection));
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
        {
            let mut t = app.world_mut().resource_mut::<Tunables>();
            for def in sf_rpg::TUNABLES.iter().chain(sf_rpg_ui::TUNABLES).chain(TUNABLES) {
                assert!(t.id(def.name()).is_some(), "{} registered", def.name());
            }
            let show = t.id("mw.persuasion.show_odds").unwrap();
            t.set_by(show, Value::Bool(false), SetBy::Console).unwrap();
        }
        app.update();
        assert!(!app.world().resource::<Rpg>().show_persuasion_odds, "the classic menu");
    }
}
