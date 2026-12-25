//! Dying and coming back. The engine runs the cycle and the screen's life (`sf_death_bevy`: a dead player's keys do nothing, a
//! moment, a fade, the screen; its first entry loads the last save, `save.rs`) and draws it (`sf_ui_screens::DeathScreen`);
//! here are that save's words and the other choice, back at the start. The living creatures start anew with them; the dead,
//! the items and what people remember stay as they are.

use bevy::prelude::*;
use sf_death_bevy::{DeathSystems, DeathWindow, PlayerDeath, death_screen_waits, load_chosen};
use sf_ui_bevy::UiLocalizer;
use sf_ui_screens::{DeathChoice, DeathScreenEvent, ScreenSystems};

use crate::{fight, player};

pub(crate) fn add_screen(app: &mut App) {
    // The engine's cycle ends once it sees the dead body gone.
    app.add_systems(Update, (player::enter, fight::place).chain().run_if(chosen).before(DeathSystems))
        .add_systems(Update, load_chosen.before(DeathSystems))
        .add_systems(Update, show.after(DeathSystems).before(ScreenSystems::Spawn).run_if(death_screen_waits));
}

/// Whether the player lives: the dead open no list and talk to nobody.
pub(crate) fn alive(death: Res<PlayerDeath>) -> bool {
    !death.is_dead()
}

fn chosen(mut choices: MessageReader<DeathScreenEvent>) -> bool {
    choices.read().any(|e| e.choice == DeathChoice::Respawn)
}

fn show(mut window: DeathWindow, strings: Res<UiLocalizer>) {
    window.keep(false, &[DeathChoice::Respawn], |m| format!("{} {}", strings.0.text("death-played").unwrap_or_default(), m.play_time_ms / 60_000));
}
