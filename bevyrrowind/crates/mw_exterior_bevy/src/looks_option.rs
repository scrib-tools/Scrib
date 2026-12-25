//! The options row "Skin" (`character.looks.style`, `base/ui/options.ron`) is there while skin, eyes and hair answer to light
//! (superfargoth `docs/specs/skin-eyes-hair.md`): without that it would do nothing.

use bevy::prelude::*;
use sf_skin_bevy::BodySettings;
use sf_ui::SettingsStore;
use sf_ui_bevy::UiSettingsStore;

/// What the row's `visible_if` asks for.
const TRAIT: &str = "looks";

/// Until [`offer`] says otherwise.
pub(crate) fn not_offered(store: &mut SettingsStore) {
    store.set_trait(TRAIT, false);
}

/// After the skin plugin.
pub(crate) fn add(app: &mut App) {
    app.add_systems(Update, offer.run_if(resource_exists_and_changed::<BodySettings>.or_else(resource_added::<UiSettingsStore>)));
}

fn offer(settings: Res<BodySettings>, store: Option<ResMut<UiSettingsStore>>) {
    if let Some(mut store) = store
        && store.0.traits().get(TRAIT) != Some(&settings.enabled)
    {
        store.0.set_trait(TRAIT, settings.enabled);
    }
}

#[cfg(test)]
mod tests {
    use mw_rpg_bevy::player_options::registry;
    use sf_ui::records::SettingKind;

    use super::*;

    #[test]
    fn the_row_shows_with_the_switch_and_every_choice_is_a_style_with_words() {
        let registry = registry();
        let row = registry.settings().find(|d| d.id.as_str() == sf_skin_bevy::STYLE.name()).expect("the row");
        let SettingKind::Choice { default, options, .. } = &row.def.kind else { panic!("no choice: {:?}", row.def.kind) };
        assert_eq!(default, sf_skin_bevy::STYLE.default_value());
        let (styles, words) = (sf_skin_bevy::Styles::framework().expect("the styles load"), mw_base::GAME.text("l10n/en/bevyrrowind.ftl"));
        for option in options {
            assert!(styles.0.contains_key(option.as_str()) && words.contains(&format!("\n{}-{option} = ", row.def.label)), "{option}");
        }
        assert_eq!(options.len(), styles.0.len());

        let mut app = App::new();
        app.init_resource::<BodySettings>().insert_resource(crate::pause_menu::settings_store(&registry, None));
        add(&mut app);
        let mut shown = |enabled: bool| {
            app.world_mut().resource_mut::<BodySettings>().enabled = enabled;
            app.update();
            app.world().resource::<UiSettingsStore>().0.traits()[TRAIT]
        };
        assert!(!shown(false) && shown(true) && !shown(false));
    }
}
