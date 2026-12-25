//! The interface's feel in the game (superfargoth `inventory.md` "Feel"): the `ui.feel` rows and their tunables go into
//! [`UiFeel`], and its cues ([`UiCue`], sound record ids) to the audio. A cue without a sound is silent, with one log line.

use std::collections::HashSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_audio_bevy::{AudioCues, AudioSystems, PlaySound, PlaySoundScaled, SoundAt};
use sf_records::RecordId;
use sf_tunables_bevy::{Tunables, TunablesAppExt, Value};
use sf_ui::motion::{self, FeelTable};
use sf_ui_screens::ChargenTurnPace;
use sf_ui_bevy::{UiScrollSpeed, UiSettings};
use sf_ui_bevy::motion::{UiCue, UiFeel, UiMotionSystems};

use crate::inventory::ItemRecords;

/// The motion verbs' tunables, for the game catalog.
pub use sf_ui::motion::MOTION_TUNABLES;
/// How pages in the world are drawn and pointed at, for the game catalog (`sf_ui_bevy::UiPagePlugin` registers them).
pub use sf_ui::page::PAGE_TUNABLES;
/// How menus scroll by stick, for the game catalog.
pub use sf_ui::scroll::SCROLL_TUNABLES;
/// How the picture of a creation window turns, for the game catalog.
pub use sf_ui::turn::TURN_TUNABLES;
/// The button legend of the menus, for the game catalog.
pub use sf_ui::legend::LEGEND_TUNABLES;
/// The keyboard on the screen, for the game catalog (`sf_ui_screens::SfScreensPlugin` registers and wires them).
pub use sf_ui::typing::TYPING_TUNABLES;

pub(crate) fn add(app: &mut App) {
    app.register_tunables(MOTION_TUNABLES);
    app.register_tunables(SCROLL_TUNABLES).init_resource::<UiScrollSpeed>();
    let _ = app.add_tunable(&sf_ui::scroll::STICK_SPEED).bind_resource(|s: &mut UiScrollSpeed, v| s.0 = v);
    app.register_tunables(TURN_TUNABLES).init_resource::<ChargenTurnPace>();
    let _ = app.add_tunable(&sf_ui::turn::PAGE).bind_resource(|s: &mut ChargenTurnPace, v| s.page = v);
    let _ = app.add_tunable(&sf_ui::turn::STICK).bind_resource(|s: &mut ChargenTurnPace, v| s.stick = v);
    app.register_tunables(LEGEND_TUNABLES).init_resource::<sf_ui_screens::LegendShown>();
    let _ = app.add_tunable(&sf_ui::legend::ENABLED).bind_resource(|s: &mut sf_ui_screens::LegendShown, v| s.0 = v);
    app.init_resource::<UiFeel>().init_resource::<UiSettings>().add_message::<UiCue>().add_message::<PlaySoundScaled>();
    let _ = app.add_tunable(&motion::OVERSHOOT).bind_resource(|f: &mut UiFeel, v| f.style.overshoot = v);
    let _ = app.add_tunable(&motion::POP).bind_resource(|f: &mut UiFeel, v| f.style.pop = v);
    let _ = app.add_tunable(&motion::SHAKE_PX).bind_resource(|f: &mut UiFeel, v| f.style.shake_px = v);
    let _ = app.add_tunable(&motion::FALL_PX).bind_resource(|f: &mut UiFeel, v| f.style.fall_px = v);
    let _ = app.add_tunable(&motion::REDUCED_FADE_S).bind_resource(|f: &mut UiFeel, v| f.style.reduced_fade_s = v);
    let _ = app.add_tunable(&motion::OPEN_PX).bind_resource(|f: &mut UiFeel, v| f.style.open_px = v);
    let _ = app.add_tunable(&motion::REDUCE).bind_resource(|f: &mut UiFeel, v| f.style.reduce = v);
    let _ = app.add_tunable(&motion::REDUCE).bind_resource(|s: &mut UiSettings, v| s.reduce_motion = v);
    app.add_systems(Update, (load_feel.before(UiMotionSystems), play_cues.after(UiMotionSystems).before(AudioSystems)));
}

/// The rows (again after a saved file) and the seconds of the tunables they name.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn load_feel(records: Option<Res<ItemRecords>>, live: Option<Res<LiveRecords>>, tunables: Res<Tunables>, mut feel: ResMut<UiFeel>) {
    let new_rows = feel.is_added() || live.as_ref().is_some_and(DetectChanges::is_changed);
    if !new_rows && !tunables.is_changed() {
        return;
    }
    if new_rows && let Some(db) = live.as_ref().map(|l| &*l.0).or(records.as_ref().map(|r| &*r.0)) {
        feel.table = FeelTable::from_db(db);
    }
    let names: HashSet<String> = feel.table.0.iter().filter_map(|(_, r)| r.time.clone()).collect();
    for name in names {
        match tunables.id(&name).map(|id| tunables.get(id)) {
            #[allow(clippy::cast_possible_truncation)] // seconds
            Some(Value::Float(v)) => _ = feel.times.insert(name, *v as f32),
            _ if new_rows => warn!("ui.feel: {name} is no tunable in seconds, its motion doesn't play"),
            _ => {}
        }
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn play_cues(
    mut cues: MessageReader<UiCue>,
    sounds: Option<Res<AudioCues>>,
    mut out: MessageWriter<PlaySoundScaled>,
    mut silent: Local<HashSet<RecordId>>,
) {
    for UiCue { cue, volume } in cues.read() {
        if sounds.as_ref().is_some_and(|s| !s.0.groups.contains_key(cue)) && silent.insert(cue.clone()) {
            warn!("ui.feel: no sound for the cue {cue}");
        }
        out.write(PlaySoundScaled { play: PlaySound { cue: cue.clone(), at: SoundAt::Listener }, volume: *volume });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sf_tunables_bevy::{SetBy, TunablesPlugin};
    use sf_ui_screens::InventoryGridStyle;

    use super::*;

    /// An override of a time, a strength, the repeat or reduced motion reaches what plays, over the framework's own rows.
    #[test]
    fn the_feel_tunables_reach_the_motions() {
        let mut db = sf_records::RecordDb::new();
        sf_ui_inventory::register_kinds(&mut db).unwrap();
        let base = db.add_source("framework", &[]);
        let text = include_str!("../../../../superfargoth/base/framework/records/inventory.ron");
        let out = sf_records::apply_record_file(&mut db, base, text, sf_records::RecordFormat::Ron).unwrap();
        assert!(out.errors.is_empty(), "{:?}", out.errors);
        let mut app = App::new();
        app.add_plugins(TunablesPlugin).insert_resource(ItemRecords(Arc::new(db)));
        crate::inventory_ui::bind_camera_settings(&mut app);
        add(&mut app);
        app.update();
        app.update();
        let defaults = app.world().resource::<UiFeel>().clone();
        for (id, row) in &defaults.table.0 {
            assert!(row.time.as_ref().is_none_or(|t| defaults.times.contains_key(t)), "{id}: {:?}", row.time);
        }
        assert!((defaults.times["ui.inventory.focus_s"] - 0.09).abs() < 1e-6);

        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        for (name, value) in [("ui.inventory.focus_s", 0.4), ("ui.motion.overshoot", 0.3), ("ui.inventory.repeat_delay_s", 1.5),
            ("ui.inventory.view_switch_s", 0.7), ("ui.inventory.slot_hover_s", 0.3)] {
            let id = tunables.id(name).unwrap();
            tunables.set_noted(id, Value::Float(value), SetBy::Console, None).unwrap();
        }
        let id = tunables.id("ui.motion.reduce").unwrap();
        tunables.set_noted(id, Value::Bool(true), SetBy::User, None).unwrap();
        app.update();
        app.update();
        let feel = app.world().resource::<UiFeel>();
        assert!((feel.times["ui.inventory.focus_s"] - 0.4).abs() < 1e-6 && (feel.style.overshoot - 0.3).abs() < 1e-6);
        assert!(feel.style.reduce && app.world().resource::<UiSettings>().reduce_motion);
        assert!((app.world().resource::<InventoryGridStyle>().repeat[0] - 1.5).abs() < 1e-6);
        assert!((defaults.times["ui.inventory.view_switch_s"] - 0.2).abs() < 1e-6);
        assert!((feel.times["ui.inventory.view_switch_s"] - 0.7).abs() < 1e-6, "the switch's row plays in the new time");
        assert!((app.world().resource::<InventoryGridStyle>().slot_hover - 0.3).abs() < 1e-6);
    }

    /// `ui.scroll.stick_speed` is the speed the menus scroll at.
    #[test]
    fn a_changed_stick_speed_reaches_the_menus() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        add(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<UiScrollSpeed>(), UiScrollSpeed::default());
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.scroll.stick_speed").unwrap();
        tunables.set_noted(id, Value::Float(3.0), SetBy::Console, None).unwrap();
        app.update();
        assert!((app.world().resource::<UiScrollSpeed>().0 - 3.0).abs() < 1e-6);
    }

    /// `ui.turn.page` and `ui.turn.stick` are how far the creation's picture turns.
    #[test]
    fn a_changed_pace_reaches_the_turning_picture() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        add(&mut app);
        app.update();
        assert_eq!(*app.world().resource::<ChargenTurnPace>(), ChargenTurnPace::default());
        for (name, value) in [("ui.turn.page", 20.0), ("ui.turn.stick", 1.0)] {
            let mut tunables = app.world_mut().resource_mut::<Tunables>();
            let id = tunables.id(name).unwrap();
            tunables.set_noted(id, Value::Float(value), SetBy::Console, None).unwrap();
        }
        app.update();
        assert_eq!(*app.world().resource::<ChargenTurnPace>(), ChargenTurnPace { page: 20.0, stick: 1.0 });
    }

    /// `ui.legend.enabled` switches the menus' line of keys; on by default.
    #[test]
    fn an_override_turns_the_legend_off() {
        let mut app = App::new();
        app.add_plugins(TunablesPlugin);
        add(&mut app);
        app.update();
        assert!(app.world().resource::<sf_ui_screens::LegendShown>().0);
        let mut tunables = app.world_mut().resource_mut::<Tunables>();
        let id = tunables.id("ui.legend.enabled").unwrap();
        tunables.set_noted(id, Value::Bool(false), SetBy::Console, None).unwrap();
        app.update();
        assert!(!app.world().resource::<sf_ui_screens::LegendShown>().0);
    }
}
