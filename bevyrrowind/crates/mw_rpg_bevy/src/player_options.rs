//! The game's own rows of the options screen, from `base/ui/options.ron`: `ui.setting` records whose id is a tunable's
//! name. The player's value is kept in the profile by the settings store and written to the tunable at `User`, live.

use bevy_app::{App, Plugin};
use sf_records::{RecordDb, RecordFormat};
use sf_ui::UiRegistry;
use sf_ui_bevy::TunableRowsPlugin;

/// Benchmarks and screenshots insert it: the kept values stay off at start.
pub use sf_ui_bevy::IgnoreKeptOptions;

/// The tunables of the menu's background, for the game catalog.
pub use sf_ui::BACKDROP_TUNABLES;
/// The tunables of the main menu, for the game catalog.
pub use sf_ui::MAIN_MENU_TUNABLES;
/// The tunables of the first start's bar and time left, for the game catalog.
pub use sf_ui::progress::PROGRESS_TUNABLES;
/// The switch of the start page, for the game catalog.
pub use mw_boot_bevy::first_start::TUNABLES as SETUP_TUNABLES;
/// The tunables of the start page, for the game catalog.
pub use sf_ui_screens::START_TUNABLES;
/// The tunables of the theme, for the game catalog.
pub use sf_ui::{SIZE_TUNABLES, THEME_TUNABLES};

/// The rows' file in the game's base.
const FILE: &str = "ui/options.ron";

/// The rows as a registry.
///
/// # Panics
/// If the shipped file doesn't parse (its test reads it).
#[must_use]
pub fn registry() -> UiRegistry {
    let mut db = RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, &mw_base::GAME.text(FILE), RecordFormat::Ron).expect("option rows");
    assert!(outcome.errors.is_empty(), "option rows: {:?}", outcome.errors);
    let (registry, conflicts) = UiRegistry::build(&db);
    assert!(conflicts.is_empty(), "option rows: {conflicts:?}");
    registry
}

/// Adds the game's rows to the options screen and keeps their tunables at the player's values (`sf_ui_bevy::tunable_rows`).
pub struct PlayerOptionsPlugin;

impl Plugin for PlayerOptionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(TunableRowsPlugin { rows: |_| registry() });
    }
}

#[cfg(test)]
mod tests {
    use sf_tunables_bevy::{Tunables, TunablesAppExt, Value};
    use sf_ui::{SettingValue, SettingsStore};
    use sf_ui_bevy::{UiRegistryRes, UiSettingsStore};
    use sf_ui_screens::InventoryGridStyle;

    use super::*;

    /// Every row but an action names a tunable within its range, has its words, and the player's choice reaches the inventory's cells.
    #[test]
    fn the_item_size_option_reaches_the_grid() {
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin);
        crate::inventory_ui::bind_camera_settings(&mut app);
        crate::feel::add(&mut app);
        // The player crate registers these in the game.
        app.register_tunables(sf_camera::edges::TUNABLES).register_tunables(sf_camera::player::TUNABLES).register_tunables(sf_camera::feel::TUNABLES).register_tunables(sf_combat::ALL_TUNABLES).register_tunables(sf_save_bevy::TUNABLES)
            .register_tunables(BACKDROP_TUNABLES)
            .register_tunables(MAIN_MENU_TUNABLES)
            .register_tunables(THEME_TUNABLES)
            .register_tunables(SIZE_TUNABLES)
            .register_tunables(mw_player_bevy::combat::MW_COMBAT_TUNABLES)
            .register_tunables(&[&sf_rpg_ui::LAYOUT])
            .register_tunables(sf_ui::typing::TYPING_TUNABLES)
            .register_tunables(sf_skin_bevy::TUNABLES)
            .register_tunables(sf_sky_bevy::sf_sky::glare::TUNABLES)
            .register_tunables(sf_ui::HUD_TUNABLES);
        let empty = UiRegistry::build(&RecordDb::new()).0;
        app.insert_resource(UiSettingsStore(SettingsStore::new(&empty))).insert_resource(UiRegistryRes(empty));
        app.add_plugins(PlayerOptionsPlugin);
        app.finish();
        app.cleanup();
        app.update();
        let words = mw_base::GAME.text("l10n/en/bevyrrowind.ftl");
        for d in registry().settings().filter(|d| d.source.is_some()) {
            let tunable = app.world().resource::<Tunables>().id(d.id.as_str()).is_some();
            assert_eq!(tunable, d.def.kind != sf_ui::records::SettingKind::Action, "{}", d.id.as_str());
            for key in [Some(&d.def.label), d.def.description.as_ref()].into_iter().flatten() {
                assert!(words.contains(&format!("\n{key} = ")), "{key}");
            }
        }
        // A choice reaches its tunable as its id.
        for (key, pick) in [("ui.main_menu.look", "classic"), ("ui.backdrop.mode", "original"), ("ui.theme.active", "of_some_mod"), ("ui.hud.layout", "quiet_harbour"), ("ui.typing.keys", "azerty")] {
            app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, SettingValue::Text(pick.into())).unwrap();
            app.update();
            let tunables = app.world().resource::<Tunables>();
            assert_eq!(tunables.get(tunables.id(key).unwrap()), &Value::Str(pick.into()));
        }
        // Every step of the text size and the interface size is one the tunable takes.
        for (key, percent) in ["ui.size.text", "ui.size.interface"].into_iter().flat_map(|key| [75, 125, 150, 100].map(|percent| (key, percent))) {
            let size = f64::from(percent) / 100.0;
            app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, SettingValue::Float(size)).unwrap();
            app.update();
            let tunables = app.world().resource::<Tunables>();
            assert_eq!(tunables.get(tunables.id(key).unwrap()), &Value::Float(size));
        }
        let cell = |app: &App| app.world().resource::<InventoryGridStyle>().quiet_cell;
        assert!((cell(&app) - 84.0).abs() < 1e-6);
        for (size, want) in [(56, 56.0), (120, 120.0), (84, 84.0)] {
            app.world_mut().resource_mut::<UiSettingsStore>().0.set("ui.inventory.cell_px", SettingValue::Int(size)).unwrap();
            app.update();
            app.update();
            assert!((cell(&app) - want).abs() < 1e-6, "{} not {want}", cell(&app));
        }
    }

    /// A field of view kept in the profile applies at start, except in a benchmark or a screenshot run; there a change
    /// in the menu still does.
    #[test]
    fn a_measured_run_ignores_the_kept_options() {
        let fov = |measured: bool, picked: Option<f64>| {
            let name = sf_camera::player::FOV_DEG.name();
            let mut app = App::new();
            app.add_plugins(sf_tunables_bevy::TunablesPlugin).register_tunables(sf_camera::player::TUNABLES);
            let mut store = SettingsStore::new(&registry());
            store.set(name, SettingValue::Float(100.0)).unwrap();
            app.insert_resource(UiSettingsStore(store)).insert_resource(UiRegistryRes(UiRegistry::build(&RecordDb::new()).0));
            app.add_plugins(PlayerOptionsPlugin);
            if measured {
                app.insert_resource(IgnoreKeptOptions);
            }
            app.finish();
            app.cleanup();
            app.update();
            if let Some(v) = picked {
                app.world_mut().resource_mut::<UiSettingsStore>().0.set(name, SettingValue::Float(v)).unwrap();
                app.update();
            }
            app.update();
            let t = app.world().resource::<Tunables>();
            t.read(t.id_of(&sf_camera::player::FOV_DEG).unwrap())
        };
        let default = sf_camera::player::FOV_DEG.default_value();
        assert!((fov(false, None) - 100.0).abs() < 1e-6);
        assert!((fov(true, None) - default).abs() < 1e-6);
        assert!((fov(true, Some(60.0)) - 60.0).abs() < 1e-6);
    }

    /// The automatic saves' rows show their tunables' defaults, and the player's choice reaches the save plugin.
    #[test]
    fn the_autosave_options_reach_the_save_plugin() {
        use std::time::Duration;

        use sf_save_bevy::{Autosave, INTERVAL_MIN, ON_EXIT, ON_REST, ON_TRAVEL, SaveOnExit, SfSavePlugin};
        let mut app = App::new();
        app.add_plugins((sf_tunables_bevy::TunablesPlugin, SfSavePlugin::default()));
        let empty = UiRegistry::build(&RecordDb::new()).0;
        app.insert_resource(UiSettingsStore(SettingsStore::new(&empty))).insert_resource(UiRegistryRes(empty));
        app.add_plugins(PlayerOptionsPlugin);
        app.finish();
        app.cleanup();
        app.update();
        let state = |app: &App| {
            let auto = app.world().resource::<Autosave>();
            (auto.interval, auto.on_travel, auto.on_rest, app.world().resource::<SaveOnExit>().on)
        };
        assert_eq!(state(&app), (Some(Duration::from_secs(600)), true, true, true));
        let int = |v: u32| SettingValue::Int(v.into());
        let rows = [
            (INTERVAL_MIN.name(), int(INTERVAL_MIN.default_value()), int(0)),
            (ON_TRAVEL.name(), SettingValue::Bool(ON_TRAVEL.default_value()), SettingValue::Bool(false)),
            (ON_REST.name(), SettingValue::Bool(ON_REST.default_value()), SettingValue::Bool(false)),
            (ON_EXIT.name(), SettingValue::Bool(ON_EXIT.default_value()), SettingValue::Bool(false)),
        ];
        for (name, default, off) in rows {
            let mut store = app.world_mut().resource_mut::<UiSettingsStore>();
            assert_eq!(store.0.get(name), Some(&default), "{name}");
            store.0.set(name, off).unwrap();
        }
        app.update();
        app.update();
        assert_eq!(state(&app), (None, false, false, false));
    }

    /// "Combat rules" and Morrowind's slider: their rows show the tunables' defaults, and a change is in the rules at the next frame, whoever fights.
    #[test]
    fn the_combat_options_reach_the_rules() {
        use mw_combat::modern::RuleSet;
        use mw_player_bevy::combat::{CombatTuning, ModernRules, read_tunables};
        const RULES: &str = mw_combat::modern::RULES.name();
        const SLIDER: &str = mw_combat::classic::DIFFICULTY.name();
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin).register_tunables(sf_combat::ALL_TUNABLES).register_tunables(mw_player_bevy::combat::MW_COMBAT_TUNABLES);
        app.init_resource::<CombatTuning>().init_resource::<ModernRules>().add_systems(bevy_app::Update, read_tunables);
        let empty = UiRegistry::build(&RecordDb::new()).0;
        app.insert_resource(UiSettingsStore(SettingsStore::new(&empty))).insert_resource(UiRegistryRes(empty));
        app.add_plugins(PlayerOptionsPlugin);
        app.finish();
        app.cleanup();
        app.update();
        let rules = |app: &App| (app.world().resource::<ModernRules>().0.set, app.world().resource::<ModernRules>().0.difficulty);
        let rows = registry();
        let slider = rows.settings().find(|d| d.id.as_str() == SLIDER).expect("its row");
        let shown = |app: &App| {
            let store = &app.world().resource::<UiSettingsStore>().0;
            sf_ui::evaluate(&slider.def.visible_if, &|key: &str| store.get(key).cloned(), &|_: &str| true, "")
        };
        assert_eq!((rules(&app), shown(&app)), ((RuleSet::Morrowind, 0.0), true));
        let store = &app.world().resource::<UiSettingsStore>().0;
        assert_eq!((store.get(RULES), store.get(SLIDER)), (Some(&SettingValue::Text("morrowind".into())), Some(&SettingValue::Int(0))));
        for (key, value, want, seen) in [
            (SLIDER, SettingValue::Int(-40), (RuleSet::Morrowind, -40.0), true),
            (RULES, SettingValue::Text("modern".into()), (RuleSet::Modern, -40.0), false),
            (RULES, SettingValue::Text("morrowind".into()), (RuleSet::Morrowind, -40.0), true),
        ] {
            app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, value).unwrap();
            app.update();
            app.update();
            assert_eq!((rules(&app), shown(&app)), (want, seen), "{key}");
        }
    }

    /// "Sun glare": both rows start at the tunables' defaults, today's look; the slider is there while the switch is on, and both reach the tunables.
    #[test]
    fn the_sun_glare_options_reach_the_glow() {
        use sf_sky_bevy::sf_sky::glare::{GLOW_ENABLED, GLOW_STRENGTH, TUNABLES};
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin).register_tunables(TUNABLES);
        let empty = UiRegistry::build(&RecordDb::new()).0;
        app.insert_resource(UiSettingsStore(SettingsStore::new(&empty))).insert_resource(UiRegistryRes(empty));
        app.add_plugins(PlayerOptionsPlugin);
        app.finish();
        app.cleanup();
        app.update();
        let rows = registry();
        let slider = rows.settings().find(|d| d.id.as_str() == GLOW_STRENGTH.name()).expect("its row");
        let state = |app: &App| {
            let (store, t) = (&app.world().resource::<UiSettingsStore>().0, app.world().resource::<Tunables>());
            let shown = sf_ui::evaluate(&slider.def.visible_if, &|key: &str| store.get(key).cloned(), &|_: &str| true, "");
            (t.read(t.id_of(&GLOW_ENABLED).unwrap()), t.read(t.id_of(&GLOW_STRENGTH).unwrap()), shown)
        };
        assert_eq!(state(&app), (true, 1.0, true));
        let store = &app.world().resource::<UiSettingsStore>().0;
        assert_eq!((store.get(GLOW_ENABLED.name()), store.get(GLOW_STRENGTH.name())), (Some(&SettingValue::Bool(true)), Some(&SettingValue::Float(1.0))));
        for (key, value, want) in [
            (GLOW_STRENGTH.name(), SettingValue::Float(2.0), (true, 2.0, true)),
            (GLOW_ENABLED.name(), SettingValue::Bool(false), (false, 2.0, false)),
        ] {
            app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, value).unwrap();
            app.update();
            app.update();
            assert_eq!(state(&app), want, "{key}");
        }
    }

    /// The edge rows' defaults are their tunables', and 0 from the menu is 0 for the pass.
    #[test]
    fn the_edge_options_reach_their_strengths() {
        let mut app = App::new();
        app.add_plugins(sf_tunables_bevy::TunablesPlugin).register_tunables(sf_camera::edges::TUNABLES);
        let empty = UiRegistry::build(&RecordDb::new()).0;
        app.insert_resource(UiSettingsStore(SettingsStore::new(&empty))).insert_resource(UiRegistryRes(empty));
        app.add_plugins(PlayerOptionsPlugin);
        app.finish();
        app.cleanup();
        for def in [&sf_camera::edges::SPRINT, &sf_camera::edges::HURT, &sf_camera::edges::HIDDEN] {
            let read = |app: &App| {
                let t = app.world().resource::<Tunables>();
                t.read(t.id_of(def).unwrap())
            };
            let shown = app.world().resource::<UiSettingsStore>().0.get(def.name()).cloned();
            assert_eq!(shown, Some(SettingValue::Float(f64::from(def.default_value()))), "{}", def.name());
            app.world_mut().resource_mut::<UiSettingsStore>().0.set(def.name(), SettingValue::Float(0.0)).unwrap();
            app.update();
            app.update();
            assert!(read(&app).abs() < 1e-6, "{}", def.name());
        }
    }
}
