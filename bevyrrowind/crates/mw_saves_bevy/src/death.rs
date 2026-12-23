//! The death screen's host (`superfargoth/docs/specs/player-death.md`): `sf_death_bevy` runs the
//! cycle, `sf_ui_screens::death_screen` draws it; this wires the two to the save folder.
//!
//! - **Close the rest**: the death closes every Menu screen (a talk, a container) as a load does; each one's owner
//!   settles it as a closed one.
//! - **Open**: while the cycle is fading or on the screen, and no load runs, the screen
//!   ("death", Menu layer, does not pause: the body is still falling behind it) is open; a load
//!   clears the Menu layer, so a failed one finds it reopened. The cycle back to alive closes it.
//! - **Model**: `fade` and the newest save's line (place and the usual save subtitle) every frame.
//! - **Choices**: Load most recent save → [`LoadMostRecent`]; Choose a save → the save/load screen
//!   in Load mode on top. Main menu is the app's (`mw_exterior_bevy`, it owns the app phases).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_calendar::CalendarView;
use sf_death_bevy::{DeathPhase, DeathSystems, DeathTiming, LoadMostRecent, PlayerDeath};
use sf_ui::{Layer, UiRegistry};
use sf_ui_bevy::{ScreenStackRes, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent, DeathScreenModel, SaveLoadMode, ScreenSystems};
use sf_world_bevy::FadeTransition;

use crate::menu::{OpenSaveLoad, default_calendar, subtitle, tr};

/// The death screen's id.
pub const DEATH: &str = "death";

const SCREENS: &str = r#"
[[define]]
kind = "ui.screen"
id = "death"
value = { layer = "Menu", implementation = { Template = "death" } }
"#;

/// After `menu::add` (the UI registry).
pub fn add(app: &mut App) {
    if let Some(mut registry) = app.world_mut().get_resource_mut::<UiRegistryRes>() {
        registry.0.extend_screens(&screens());
    }
    app.add_message::<LoadMostRecent>();
    app.add_message::<OpenSaveLoad>();
    app.add_message::<DeathScreenEvent>();
    app.add_systems(Update, (close_menus, open, sync, host).chain().after(ScreenSystems::Input).after(DeathSystems).run_if(death_waits));
}

/// The death screen's systems have something to do: the player is dead, or was when last asked (the end of it is theirs too),
/// the screen is open, or it was answered. The answers are read always, so none left over wakes them later.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn death_waits(
    registry: Option<Res<UiRegistryRes>>,
    death: Option<Res<PlayerDeath>>,
    stack: Option<Res<ScreenStackRes>>,
    screens: Query<(), With<DeathScreen>>,
    mut choices: MessageReader<DeathScreenEvent>,
    mut was_dead: Local<bool>,
) -> bool {
    let (Some(_), Some(death)) = (registry, death) else { return false };
    let (dead, chosen) = (death.is_dead(), choices.read().count() > 0);
    let was_dead = std::mem::replace(&mut *was_dead, dead);
    dead || was_dead || chosen || !screens.is_empty() || stack.is_none_or(|s| s.0.is_open(DEATH))
}

fn screens() -> UiRegistry {
    let mut db = sf_records::RecordDb::new();
    sf_ui::register_kinds(&mut db).expect("UI record kinds register");
    let base = db.add_source("bevyrrowind", &[]);
    let outcome = sf_records::apply_record_file(&mut db, base, SCREENS, sf_records::RecordFormat::Toml).expect("death screen");
    assert!(outcome.errors.is_empty(), "death screen: {:?}", outcome.errors);
    UiRegistry::build(&db).0
}

fn model(
    death: &PlayerDeath,
    timing: DeathTiming,
    localizer: Option<&UiLocalizer>,
    calendar: Option<&CalendarView>,
) -> DeathScreenModel {
    let l = localizer.map(|l| &l.0);
    let cal = calendar.unwrap_or_else(|| default_calendar());
    let recent = death.recent().map(|meta| {
        let place = if meta.location_label.is_empty() { tr(l, "saves-untitled", &[("n", 0.into())]) } else { meta.location_label.clone() };
        format!("{place} · {}", subtitle(l, cal, meta))
    });
    DeathScreenModel { recent, fade: death.fade(&timing), ..DeathScreenModel::default() }
}

/// The death closes what was open, once: a menu opened later (load a save) stays.
fn close_menus(death: Res<PlayerDeath>, mut stack: ResMut<ScreenStackRes>, mut was_dead: Local<bool>) {
    if death.is_dead() && !*was_dead {
        stack.0.clear(Layer::Menu);
    }
    *was_dead = death.is_dead();
}

/// Opens the screen when the fade starts, and again after a failed load cleared it.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn open(
    mut commands: Commands,
    death: Res<PlayerDeath>,
    timing: Res<DeathTiming>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
    fade: Option<Res<FadeTransition>>,
    localizer: Option<Res<UiLocalizer>>,
    calendar: Option<Res<CalendarView>>,
) {
    let on = matches!(death.phase(), DeathPhase::Fade | DeathPhase::Screen);
    if !on {
        if death.phase() == DeathPhase::Alive {
            stack.0.close(DEATH);
        }
        return;
    }
    if stack.0.is_open(DEATH) || death.loading() || fade.is_some_and(|f| f.is_active()) {
        return;
    }
    let model = model(&death, *timing, localizer.as_deref(), calendar.as_deref());
    commands.spawn((UiScreenRoot(DEATH.into()), DeathScreen::new(model)));
    if let Err(e) = stack.0.push(&registry.0, DEATH) {
        bevy_log::warn!("death screen: {e:?}");
    }
}

/// The cycle → the open screen's model.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn sync(
    death: Res<PlayerDeath>,
    timing: Res<DeathTiming>,
    localizer: Option<Res<UiLocalizer>>,
    calendar: Option<Res<CalendarView>>,
    mut screens: Query<&mut DeathScreen>,
) {
    for mut screen in &mut screens {
        let next = model(&death, *timing, localizer.as_deref(), calendar.as_deref());
        if screen.model != next {
            screen.model = next;
        }
    }
}

fn host(mut choices: MessageReader<DeathScreenEvent>, mut load: MessageWriter<LoadMostRecent>, mut open: MessageWriter<OpenSaveLoad>) {
    for event in choices.read() {
        match event.choice {
            DeathChoice::LoadRecent => {
                load.write(LoadMostRecent);
            }
            DeathChoice::ChooseSave => {
                open.write(OpenSaveLoad(SaveLoadMode::Load));
            }
            // The app's: it owns the phases. A return without a save is not offered.
            DeathChoice::MainMenu | DeathChoice::Respawn => {}
        }
    }
}

/// The systems [`death_waits`] stands before, for the tests that count their runs.
#[cfg(test)]
pub(crate) fn resting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    use crate::counts::of;
    vec![of(close_menus), of(open), of(sync), of(host)]
}
