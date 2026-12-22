//! Dying and coming back. The engine runs the cycle (`sf_death_bevy`: a dead player's keys do nothing, a moment, a fade) and draws
//! the screen (`sf_ui_screens::DeathScreen`); here the screen opens with its choices: the last save (`save.rs`), or back at
//! the start. The living creatures start anew with them; the dead, the items and what people remember stay as they are.

use bevy::prelude::*;
use sf_death_bevy::{DeathPhase, DeathSystems, DeathTiming, LoadMostRecent, PlayerDeath};
use sf_ui_bevy::{UiCommands, UiLocalizer, UiScreenRoot};
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent, DeathScreenModel, ScreenLabels, ScreenSystems};

use crate::{fight, player};

/// The death screen's record.
const DEATH: &str = "death"; // content: code (the screen this module fills)

pub(crate) fn add_screen(app: &mut App) {
    app.add_systems(Startup, words)
        // The engine's cycle ends once it sees the dead body gone.
        .add_systems(Update, (player::enter, fight::place).chain().run_if(chosen).before(DeathSystems))
        .add_systems(Update, load.before(DeathSystems))
        .add_systems(Update, show.after(DeathSystems).before(ScreenSystems::Spawn));
}

/// Whether the player lives: the dead open no list and talk to nobody.
pub(crate) fn alive(death: Res<PlayerDeath>) -> bool {
    !death.is_dead()
}

fn words(strings: Res<UiLocalizer>, mut labels: ResMut<ScreenLabels>) {
    let labels = &mut *labels;
    for (label, key) in [(&mut labels.death_title, "death-title"), (&mut labels.death_respawn, "death-respawn"), (&mut labels.death_load_recent, "death-load")] {
        if let Some(words) = strings.0.text(key) {
            *label = words;
        }
    }
}

fn load(mut choices: MessageReader<DeathScreenEvent>, mut out: MessageWriter<LoadMostRecent>) {
    if choices.read().any(|e| e.choice == DeathChoice::LoadRecent) {
        out.write(LoadMostRecent);
    }
}

fn chosen(mut choices: MessageReader<DeathScreenEvent>) -> bool {
    choices.read().any(|e| e.choice == DeathChoice::Respawn)
}

/// The screen is there from the fade until the player is back.
fn show(
    mut commands: Commands,
    death: Res<PlayerDeath>,
    timing: Res<DeathTiming>,
    strings: Res<UiLocalizer>,
    mut shown: Query<&mut DeathScreen>,
    mut screens: UiCommands,
) {
    if !matches!(death.phase(), DeathPhase::Fade | DeathPhase::Screen) {
        if !shown.is_empty() {
            screens.close(DEATH);
        }
        return;
    }
    let fade = death.fade(&timing);
    if shown.is_empty() {
        match screens.push(DEATH) {
            Ok(_) => _ = commands.spawn((UiScreenRoot(DEATH.into()), DeathScreen::new(DeathScreenModel { fade, offers: vec![DeathChoice::Respawn], ..default() }))),
            Err(e) => error!("no death screen: {e}"),
        }
    }
    let recent = death.recent().map(|m| format!("{} {}", strings.0.text("death-played").unwrap_or_default(), m.play_time_ms / 60_000));
    for mut screen in shown.iter_mut().filter(|s| s.model.fade.to_bits() != fade.to_bits() || s.model.recent != recent) {
        (screen.model.fade, screen.model.recent) = (fade, recent.clone());
    }
}
