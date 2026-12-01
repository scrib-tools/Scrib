//! The difficulty and assist settings bridge (C28c, combat-difficulty.md "Build plan").

use bevy_app::App;
use sf_action::{ActionState, CharacterId, CharacterParams, RuleKey};
use sf_action_bevy::{ActionCharacter, PlayerControls};
use sf_combat::difficulty::{AssistTuning, Assists, DifficultyTable, buffer_early_ticks};
use sf_records::RecordDb;
use sf_ui::{SettingValue, SettingsStore, UiRegistry};
use sf_ui_bevy::{UiRegistryRes, UiSettingsStore};

use crate::CombatData;
use crate::settings::{CombatAssists, CombatSettingsPlugin, DIFFICULTY_KEY, EARLY_BUFFER_KEY, PAGE, SLOW_WINDUPS_KEY, WIDE_PARRY_KEY, registry};

/// An app with the framework's settings (no combat rows yet) and the bridge, built as `run` does.
fn app() -> App {
    let mut app = App::new();
    let (framework, _) = UiRegistry::build(&RecordDb::new());
    app.insert_resource(UiSettingsStore(SettingsStore::new(&framework))).insert_resource(UiRegistryRes(framework)).add_plugins(CombatSettingsPlugin);
    app.finish();
    app.cleanup();
    app
}

fn player(app: &mut App) -> bevy_ecs::entity::Entity {
    let character = ActionCharacter::new(CharacterId(1), ActionState::new(RuleKey::of("idle")), CharacterParams::default());
    app.world_mut().spawn((character, PlayerControls)).id()
}

fn set(app: &mut App, key: &str, value: SettingValue) {
    app.world_mut().resource_mut::<UiSettingsStore>().0.set(key, value).unwrap();
}

#[test]
fn the_rows_are_on_the_gameplay_page_with_the_table_ids() {
    let table = DifficultyTable::builtin();
    let page = registry(&table);
    let d = page.setting(DIFFICULTY_KEY).expect("difficulty row");
    assert_eq!(d.def.page.as_deref(), Some(PAGE));
    let sf_ui::records::SettingKind::Choice { default, options, .. } = &d.def.kind else { panic!("{:?}", d.def.kind) };
    assert_eq!(default, "normal");
    assert_eq!(options, &["story", "normal", "hard"]);
    for key in [SLOW_WINDUPS_KEY, WIDE_PARRY_KEY, EARLY_BUFFER_KEY] {
        let def = &page.setting(key).expect(key).def;
        assert_eq!(def.kind, sf_ui::records::SettingKind::Bool { default: false }, "{key}");
        assert_eq!(def.page.as_deref(), Some(PAGE), "{key}");
    }
    // The plugin put them in the game's registry and store.
    let app = app();
    assert!(app.world().resource::<UiRegistryRes>().0.setting(DIFFICULTY_KEY).is_some());
    assert_eq!(app.world().resource::<UiSettingsStore>().0.get(DIFFICULTY_KEY), Some(&SettingValue::Text("normal".into())));
}

#[test]
fn a_store_change_sets_the_row_and_the_players_assists_the_same_frame() {
    let mut app = app();
    let p = player(&mut app);
    let npc = app.world_mut().spawn(ActionCharacter::new(CharacterId(2), ActionState::new(RuleKey::of("idle")), CharacterParams::default())).id();
    app.update();
    let table = DifficultyTable::builtin();
    assert_eq!(app.world().resource::<CombatData>().difficulty.as_ref(), Some(table.row("normal")), "the default row from the start");
    assert_eq!(app.world().get::<CombatAssists>(p), Some(&CombatAssists(Assists::default())));
    assert!(app.world().get::<CombatAssists>(npc).is_none(), "only players get assists");

    set(&mut app, DIFFICULTY_KEY, SettingValue::Text("story".into()));
    set(&mut app, EARLY_BUFFER_KEY, SettingValue::Bool(true));
    set(&mut app, WIDE_PARRY_KEY, SettingValue::Bool(true));
    app.update();
    let row = app.world().resource::<CombatData>().difficulty.clone().unwrap();
    assert_eq!(row.id, "story");
    assert_eq!(app.world().get::<CombatAssists>(p).unwrap().0, Assists { wide_parry: true, early_buffer: true, ..Assists::default() });
    let early = buffer_early_ticks(Assists { early_buffer: true, ..Assists::default() }, &AssistTuning::default());
    assert_eq!(early, 9);
    assert_eq!(app.world().get::<ActionCharacter>(p).unwrap().params.accept_early_ticks, early);
    assert_eq!(app.world().get::<ActionCharacter>(npc).unwrap().params.accept_early_ticks, 0, "NPCs keep the plain buffer");

    // Back off: the buffer returns to 0; the row is set again from the store.
    set(&mut app, EARLY_BUFFER_KEY, SettingValue::Bool(false));
    app.world_mut().resource_mut::<CombatData>().difficulty = None;
    app.update();
    assert_eq!(app.world().get::<ActionCharacter>(p).unwrap().params.accept_early_ticks, 0);
    assert_eq!(app.world().resource::<CombatData>().difficulty.as_ref().map(|r| r.id.as_str()), Some("story"));

    // A player spawned later gets the current assists on its first frame.
    let late = player(&mut app);
    app.update();
    assert_eq!(app.world().get::<CombatAssists>(late).unwrap().0, Assists { wide_parry: true, ..Assists::default() });
}

#[test]
fn saved_values_apply_on_the_first_frame() {
    let mut app = App::new();
    let (framework, _) = UiRegistry::build(&RecordDb::new());
    let mut store = SettingsStore::new(&framework);
    // A profile read before the combat rows existed: kept aside, picked up by `add_settings`.
    let profile: std::collections::BTreeMap<String, toml::Table> = toml::from_str("[sf]\ncombat_difficulty = \"hard\"\ncombat_assist_slow_windups = true\n").unwrap();
    let _ = store.load_profile(&profile);
    app.insert_resource(UiSettingsStore(store)).insert_resource(UiRegistryRes(framework)).add_plugins(CombatSettingsPlugin);
    app.finish();
    app.cleanup();
    let p = player(&mut app);
    app.update();
    assert_eq!(app.world().resource::<CombatData>().difficulty.as_ref().map(|r| r.id.as_str()), Some("hard"));
    assert!(app.world().get::<CombatAssists>(p).unwrap().0.slow_windups);
}

#[test]
fn the_enemy_bar_rows_default_on_and_off_and_a_change_reaches_the_bars_the_same_frame() {
    use crate::bars::{CombatHudSettings, EnemyBars, EnemyBarsPlugin};
    use crate::settings::{ENEMY_BARS_KEY, POISE_KEY};
    let page = registry(&DifficultyTable::builtin());
    for (key, default) in [(ENEMY_BARS_KEY, true), (POISE_KEY, false)] {
        let def = &page.setting(key).expect(key).def;
        assert_eq!(def.kind, sf_ui::records::SettingKind::Bool { default }, "{key}");
        assert_eq!((def.page.as_deref(), def.group.as_deref()), (Some(PAGE), Some("hud")), "{key}");
    }
    let mut app = App::new();
    let (framework, _) = UiRegistry::build(&RecordDb::new());
    app.insert_resource(UiSettingsStore(SettingsStore::new(&framework)))
        .insert_resource(UiRegistryRes(framework))
        .add_message::<crate::HitLanded>()
        .init_resource::<sf_action_bevy::ActionTick>()
        .add_plugins((CombatSettingsPlugin, EnemyBarsPlugin));
    app.finish();
    app.cleanup();
    app.update();
    assert_eq!(*app.world().resource::<CombatHudSettings>(), CombatHudSettings { enemy_bars: true, poise: false });
    set(&mut app, ENEMY_BARS_KEY, SettingValue::Bool(false));
    set(&mut app, POISE_KEY, SettingValue::Bool(true));
    app.update();
    assert_eq!(*app.world().resource::<CombatHudSettings>(), CombatHudSettings { enemy_bars: false, poise: true });
    assert_eq!(*app.world().resource::<EnemyBars>(), EnemyBars::default());
}
