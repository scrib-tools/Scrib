//! The death screen's host (`superfargoth/docs/specs/player-death.md`): `sf_death_bevy` runs the cycle and the screen's life
//! (`DeathWindow`: open from the fade, again after a failed load, closed once alive), `sf_ui_screens::death_screen` draws it.
//! This hands in the game's part:
//!
//! - **Close the rest**: the death closes every Menu screen (a talk, a container) as a load does; each one's owner
//!   settles it as a closed one.
//! - **Not under a load's fade**: while a [`FadeTransition`] runs the screen stays shut.
//! - **Entries**: the newest save's line (its place and in-game date), Choose a save (the save/load screen in Load mode on
//!   top) and Main menu, which is the app's (`mw_exterior_bevy`, it owns the app phases).

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use sf_calendar::CalendarView;
use sf_death_bevy::{DeathSystems, DeathWindow, LoadMostRecent, PlayerDeath, death_screen_waits, load_chosen};
use sf_ui::Layer;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::{DeathChoice, DeathScreenEvent, SaveLoadMode, ScreenSystems};
use sf_world_bevy::FadeTransition;

use crate::menu::{OpenSaveLoad, default_calendar, short_line};

/// The death screen's id.
pub use sf_death_bevy::DEATH_SCREEN as DEATH;

/// After `menu::add` (the UI registry).
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.add_message::<LoadMostRecent>();
    app.add_message::<OpenSaveLoad>();
    app.add_message::<DeathScreenEvent>();
    app.add_systems(Update, (close_menus, show, load_chosen, choose_save).chain().after(ScreenSystems::Input).after(DeathSystems).run_if(death_screen_waits));
}

/// The death closes what was open, once: a menu opened later (load a save) stays.
fn close_menus(death: Res<PlayerDeath>, mut stack: ResMut<ScreenStackRes>, mut was_dead: Local<bool>) {
    if death.is_dead() && !*was_dead {
        stack.0.clear(Layer::Menu);
    }
    *was_dead = death.is_dead();
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn show(mut window: DeathWindow, fade: Option<Res<FadeTransition>>, localizer: Option<Res<UiLocalizer>>, calendar: Option<Res<CalendarView>>) {
    let covered = fade.is_some_and(|f| f.is_active());
    window.keep(covered, &[DeathChoice::ChooseSave, DeathChoice::MainMenu], |meta| {
        short_line(localizer.as_deref().map(|l| &l.0), calendar.as_deref().unwrap_or_else(|| default_calendar()), meta)
    });
}

fn choose_save(mut choices: MessageReader<DeathScreenEvent>, mut open: MessageWriter<OpenSaveLoad>) {
    for _ in choices.read().filter(|e| e.choice == DeathChoice::ChooseSave) {
        open.write(OpenSaveLoad(SaveLoadMode::Load));
    }
}

/// The systems [`death_screen_waits`] stands before, for the tests that count their runs.
#[cfg(test)]
pub(crate) fn resting() -> Vec<bevy_ecs::schedule::InternedSystemSet> {
    use crate::counts::of;
    vec![of(close_menus), of(show), of(load_chosen), of(choose_save)]
}
