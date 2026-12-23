//! The player's theme: `ui.theme.active` names a `ui.theme` record, drawn at once ([`UiSettings::theme`], which the sheet
//! composer of `sf_ui_css` follows), and the options screen gets every theme of the registry as a choice ([`THEMES`]).
//!
//! An id no record has (its mod is gone) shows the theme the game itself set, below the player's layer; the player's choice
//! stays stored and in the list, marked, so the theme is back when the mod is.

use bevy_app::{App, Plugin, Update};
use bevy_ecs::prelude::*;
use bevy_log::warn;
use sf_tunables_bevy::{SetBy, Tunables, TunablesAppExt};
use sf_ui::{FluentArgs, Localizer, SettingOption, SettingValue, THEME_ACTIVE, THEME_TUNABLES, THEMES, ThemeId, UiRegistry};
use sf_ui_bevy::{UiLocalizer, UiRegistryRes, UiSettings, UiSettingsStore, UiStyleRoot};
use sf_ui_css::UiCssSystems;

use crate::loading::LoadingScreen;
use crate::options::readable;
use crate::{ScreenColors, ScreenSystems};

/// Keeps the theme in force at `ui.theme.active` and offers the themes to the options screen. Apart from
/// [`crate::SfScreensPlugin`]: an app that sets `UiSettings::theme` itself leaves it out.
pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.register_tunables(THEME_TUNABLES)
            .init_resource::<UiSettings>()
            .init_resource::<UiRegistryRes>()
            .init_resource::<ScreenColors>()
            .add_systems(Update, ((follow_theme, style_loading).chain().before(UiCssSystems), offer_themes.before(ScreenSystems::Spawn)));
    }
}

fn follow_theme(
    tunables: Res<Tunables>,
    registry: Res<UiRegistryRes>,
    mut settings: ResMut<UiSettings>,
    mut colors: ResMut<ScreenColors>,
    mut missed: Local<String>,
) {
    if !tunables.is_changed() && !registry.is_changed() {
        return;
    }
    let Some(id) = tunables.id(THEME_ACTIVE.name()) else { return };
    let theme = tunables.text(id);
    if registry.0.theme(theme).is_some() {
        return apply(&registry.0, theme, &mut settings, &mut colors);
    }
    // What the framework, the game and its mods set: every layer below the player's.
    let own = tunables.var(id).layers().take_while(|(layer, _)| *layer < SetBy::User).last();
    let own = own.map_or_else(String::new, |(_, value)| value.to_string());
    if *missed != theme && own != theme {
        warn!("no theme `{theme}` in the loaded mods: `{own}` shows, the choice is kept");
        theme.clone_into(&mut missed);
    }
    apply(&registry.0, &own, &mut settings, &mut colors);
}

fn apply(registry: &UiRegistry, theme: &str, settings: &mut ResMut<UiSettings>, colors: &mut ResMut<ScreenColors>) {
    if settings.theme.as_str() != theme {
        settings.theme = ThemeId::from(theme);
    }
    let shows_focus = registry.theme_shows_focus(theme);
    if colors.theme_shows_focus != shows_focus {
        colors.theme_shows_focus = shows_focus;
    }
}

/// The loading screen takes the sheet only of a theme that says it draws it ([`sf_ui::ThemeDef::styles_loading`]).
fn style_loading(
    mut commands: Commands,
    registry: Res<UiRegistryRes>,
    settings: Res<UiSettings>,
    plain: Query<Entity, (With<LoadingScreen>, Without<UiStyleRoot>)>,
) {
    if plain.is_empty() || !registry.0.theme_styles_loading(settings.theme.as_str()) {
        return;
    }
    for screen in &plain {
        commands.entity(screen).insert(UiStyleRoot);
    }
}

/// The registry's themes as the choices of [`THEMES`], by their names; a stored id that is none of them stays one, last.
fn offer_themes(registry: Res<UiRegistryRes>, localizer: Option<Res<UiLocalizer>>, store: Option<ResMut<UiSettingsStore>>) {
    let Some(mut store) = store else { return };
    if !registry.is_changed() && !store.is_changed() && !localizer.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    let words = localizer.as_ref().map(|l| &l.0);
    let mut themes: Vec<_> = registry.0.themes().map(|t| SettingOption { id: t.id.0.clone(), label: name(&t.def.name, words) }).collect();
    if let Some(SettingValue::Text(stored)) = store.0.get(THEME_ACTIVE.name())
        && !themes.is_empty()
        && registry.0.theme(stored).is_none()
    {
        themes.push(SettingOption { id: stored.clone(), label: missing(stored, "theme-not-installed", words) });
    }
    if store.0.offered(THEMES).unwrap_or_default() != themes {
        for issue in store.0.offer_options(THEMES, themes) {
            warn!("themes: {issue}");
        }
    }
}

/// A record's name for the player: its string, else what the record says, a key made readable.
pub(crate) fn name(key: &str, words: Option<&Localizer>) -> String {
    match words {
        Some(l) if l.has(key) => l.format(key, None).into_owned(),
        _ if key.contains(char::is_whitespace) => key.to_owned(),
        _ => readable(key),
    }
}

/// The name of a stored id no record has, by the string `key`.
pub(crate) fn missing(id: &str, key: &str, words: Option<&Localizer>) -> String {
    let Some(l) = words.filter(|l| l.has(key)) else { return format!("{id} (not installed)") };
    let mut args = FluentArgs::new();
    args.set("name", id.to_owned());
    l.format(key, Some(&args)).into_owned()
}
