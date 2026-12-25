//! The death screen's life: `sf_ui_screens` draws [`DeathScreen`], this opens it from the cycle, keeps its model in step and
//! closes it once the player is back. Whatever cleared it while the player lies there (a load that then failed), it opens again.
//!
//! A game writes one system around [`DeathWindow::keep`] and hands in what differs: the entries it offers besides the last
//! save, and that save's words. It runs after [`crate::DeathSystems`], behind [`death_screen_waits`]. [`load_chosen`] carries
//! out the first entry; what the others do (choose a save, the main menu, back at the start) is the game's: it reads
//! [`DeathScreenEvent`]. The record `death` ([`DEATH_SCREEN`]) and the messages of `sf_ui_screens` are the game's to register.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use sf_save::SaveMeta;
use sf_ui_bevy::{ScreenStackRes, UiRegistryRes, UiScreenRoot};
use sf_ui_screens::{DeathChoice, DeathScreen, DeathScreenEvent, DeathScreenModel};

use crate::{DeathPhase, DeathTiming, LoadMostRecent, PlayerDeath};

/// The death screen's record.
pub const DEATH_SCREEN: &str = "death"; // content: code (the screen this module opens and closes)

/// Run condition: the screen's systems have something to do: the player is dead, or was when last asked (the end of it is
/// theirs too), the screen is open, or it was answered. The answers are read always, so none left over wakes them later.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn death_screen_waits(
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
    dead || was_dead || chosen || !screens.is_empty() || stack.is_none_or(|s| s.0.is_open(DEATH_SCREEN))
}

/// The death screen, from the cycle.
#[derive(SystemParam)]
pub struct DeathWindow<'w, 's> {
    commands: Commands<'w, 's>,
    death: Res<'w, PlayerDeath>,
    timing: Res<'w, DeathTiming>,
    registry: Res<'w, UiRegistryRes>,
    stack: ResMut<'w, ScreenStackRes>,
    windows: Query<'w, 's, &'static mut DeathScreen>,
}

impl DeathWindow<'_, '_> {
    /// One frame of the screen: open from the start of the fade until the player lives, but not while a load asked for by the
    /// dead is on its way, nor while the game has something else over the view (`covered`: a load's own fade). A window that
    /// something closed is gone first, then it opens again. `offers`: the entries that need no save. `words`: the last save's line.
    pub fn keep(&mut self, covered: bool, offers: &[DeathChoice], words: impl FnOnce(&SaveMeta) -> String) {
        let due = matches!(self.death.phase(), DeathPhase::Fade | DeathPhase::Screen);
        let open = self.stack.0.is_open(DEATH_SCREEN);
        if open && !due {
            self.stack.0.close(DEATH_SCREEN);
        }
        let stands = !self.windows.is_empty();
        let opens = due && !open && !stands && !covered && !self.death.loading();
        if !opens && !stands {
            return;
        }
        let model = DeathScreenModel { recent: self.death.recent().map(words), fade: self.death.fade(&self.timing), offers: offers.to_vec() };
        for mut window in &mut self.windows {
            if window.model != model {
                window.model = model.clone();
            }
        }
        if opens {
            match self.stack.0.push(&self.registry.0, DEATH_SCREEN) {
                Ok(_) => _ = self.commands.spawn((UiScreenRoot(DEATH_SCREEN.into()), DeathScreen::new(model))),
                Err(e) => log::error!("no death screen: {e}"),
            }
        }
    }
}

/// [`DeathChoice::LoadRecent`] → [`LoadMostRecent`]. Before [`crate::DeathSystems`] the load is asked for in the same frame.
pub fn load_chosen(mut choices: MessageReader<DeathScreenEvent>, mut load: MessageWriter<LoadMostRecent>) {
    if choices.read().any(|e| e.choice == DeathChoice::LoadRecent) {
        load.write(LoadMostRecent);
    }
}
