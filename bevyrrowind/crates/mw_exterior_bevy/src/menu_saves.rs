//! What the main menu says about the saves: whether Continue and Load are there, and which save Continue opens (its place,
//! date, time played and picture).
//!
//! - **The classic look** names no save: Continue and Load are there when the folder has a save file, by the names alone,
//!   known at once when the menu opens and when the save/load screen closes. The rest here is the modern look's
//!   (`ui.main_menu.look`); Continue's own check when it is chosen is the same in both.
//! - **The answer is Continue's own**: `VerifyRequest(CONTINUE_FROM)`, the check Continue makes when it is chosen (read,
//!   verified, migrated, decoded, off the frame), so a damaged or foreign newest save is passed over here as there. Asked
//!   when the menu opens and when the save/load screen closes; the last answer stands until the next one.
//! - **Until the first answer** no entry shows, at most `ui.main_menu.wait_s`: the menu comes up whole instead of moving a
//!   frame later. Past it New game, Options and Quit show, and Continue and Load join them; the screen gives Continue the
//!   focus only if the player has not moved or chosen (`MainMenuScreen`).
//! - **Picture**: read once for the save the line names, on the IO pool, with `save.thumbnail.on`.
//!
//! What it cannot know: a file that changes after the answer. Continue checks again and says so if it opens another one.

use std::path::PathBuf;
use std::task::Poll;
use std::time::Duration;

use bevy::prelude::*;
use mw_saves_bevy::{PictureRead, SAVELOAD};
use sf_save_bevy::sf_save::SaveMeta;
use sf_save_bevy::{LoadError, SaveConfig, SavePictures, SaveStorage, VerifyDone, VerifyRequest};
use sf_tunables_bevy::TunablesAppExt;
use sf_ui_bevy::{ScreenStackRes, UiLocalizer};
use sf_ui_screens::MainMenuScreen;

use sf_ui::MainMenuLook;

use crate::main_menu::{CONTINUE_FROM, MenuArt, model};

/// `ui.main_menu.wait_s`, real time.
#[derive(Resource, Clone, Copy, Debug)]
pub(crate) struct Wait(Duration);

impl Default for Wait {
    fn default() -> Self {
        Self(Duration::from_secs_f32(sf_ui::MAIN_MENU_WAIT_S.default_value()))
    }
}

/// With the main menu (`main_menu::add`).
pub(crate) fn add(app: &mut App) {
    app.init_resource::<Wait>();
    let _ = app.add_tunable(&sf_ui::MAIN_MENU_WAIT_S).bind_resource(|w: &mut Wait, v| w.0 = Duration::from_secs_f32(v.max(0.0)));
}

/// What the entries say of the saves.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Offer {
    /// Not known yet, and worth a short wait: no entries.
    #[default]
    Waiting,
    /// No save, or not known in time.
    None,
    /// Continue and Load, Continue with its line (empty: there are saves, none of them known to load) and picture.
    Saves { line: String, picture: Option<Handle<Image>> },
}

enum Known {
    NoSave,
    /// There are save files, and none loads or none was looked at.
    Unnamed,
    Newest { path: PathBuf, meta: Box<SaveMeta> },
}

#[derive(Default)]
enum Shot {
    #[default]
    Unread,
    Coming(PictureRead),
    Here(Option<Handle<Image>>),
}

/// On the menu's root.
#[derive(Component, Default)]
pub(crate) struct MenuSaves {
    /// The last answer.
    known: Option<Known>,
    /// Continue's check was asked for since the save folder last changed here.
    asked: bool,
    /// When the wait began, real time.
    since: Option<Duration>,
    /// It is over, answer or not.
    waited: bool,
    /// `save.thumbnail.on` as last seen.
    pictures: bool,
    shot: Shot,
}

impl MenuSaves {
    /// The classic look goes by the save folder's file names at once; the modern one waits for Continue's check. Without a save
    /// folder there is nothing to wait for.
    pub(crate) fn new(look: MainMenuLook, storage: Option<&SaveStorage>, config: Option<&SaveConfig>) -> Self {
        let known = match (storage, config) {
            (Some(_), Some(_)) if look == MainMenuLook::Modern => None,
            (Some(storage), Some(config)) => Some(listed(storage, config)),
            _ => Some(Known::NoSave),
        };
        Self { known, ..Self::default() }
    }

    fn answer(&mut self, done: &VerifyDone) {
        let known = match &done.result {
            Ok(found) => Known::Newest { path: found.path.clone(), meta: Box::new(found.meta.clone()) },
            Err(LoadError::NotFound) => Known::NoSave,
            Err(_) => Known::Unnamed,
        };
        let save = |k: &Known| match k {
            Known::Newest { path, meta } => Some((path.clone(), meta.save_id)),
            _ => None,
        };
        if self.known.as_ref().and_then(save) != save(&known) {
            self.shot = Shot::Unread;
        }
        self.known = Some(known);
    }

    /// The wait for the first answer ends now.
    fn wait_over(&mut self, now: Duration, wait: Duration) -> bool {
        if self.known.is_some() || self.waited || now.saturating_sub(*self.since.get_or_insert(now)) < wait {
            return false;
        }
        self.waited = true;
        true
    }

    /// Reads the save's picture and takes it when it comes; whether what shows changed.
    fn follow_picture(&mut self, on: bool, storage: &SaveStorage, config: &SaveConfig, images: &mut Assets<Image>) -> bool {
        let switched = self.pictures != on;
        self.pictures = on;
        if on
            && let (Shot::Unread, Some(Known::Newest { path, .. })) = (&self.shot, &self.known)
        {
            self.shot = Shot::Coming(PictureRead::start(storage, config, path.clone()));
        }
        if let Shot::Coming(coming) = &mut self.shot
            && let Poll::Ready(picture) = coming.poll(images)
        {
            self.shot = Shot::Here(picture);
            return true;
        }
        switched
    }

    pub(crate) fn offer(&self, localizer: Option<&UiLocalizer>, calendar: Option<&sf_calendar::CalendarView>) -> Offer {
        match &self.known {
            None if self.waited => Offer::None,
            None => Offer::Waiting,
            Some(Known::NoSave) => Offer::None,
            Some(Known::Unnamed) => Offer::Saves { line: String::new(), picture: None },
            Some(Known::Newest { path, meta }) => Offer::Saves {
                line: mw_saves_bevy::menu::continue_line(localizer.map(|l| &l.0), calendar, path, meta),
                picture: match &self.shot {
                    Shot::Here(picture) if self.pictures => picture.clone(),
                    _ => None,
                },
            },
        }
    }
}

/// Whether there is a save file, readable or not; none is opened.
fn listed(storage: &SaveStorage, config: &SaveConfig) -> Known {
    if mw_saves_bevy::any_save(storage, config) { Known::Unnamed } else { Known::NoSave }
}

/// What a save's files, answers and pictures come through.
type Files<'w> = (Option<Res<'w, SaveStorage>>, Option<Res<'w, SaveConfig>>, Option<Res<'w, SavePictures>>, Option<ResMut<'w, Assets<Image>>>);

/// The entries follow the answers, and a closed save/load screen (a save deleted there may have been the newest) asks again:
/// Continue's check in the modern look, the folder's file names in the classic one.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn follow_saves(
    stack: Res<ScreenStackRes>,
    (time, wait): (Res<Time<Real>>, Res<Wait>),
    (localizer, calendar): (Option<Res<UiLocalizer>>, Option<Res<sf_calendar::CalendarView>>),
    (storage, config, pictures, images): Files,
    mut done: MessageReader<VerifyDone>,
    mut verify: MessageWriter<VerifyRequest>,
    mut menus: Query<(&mut MainMenuScreen, &MenuArt, &mut MenuSaves)>,
    mut was_open: Local<bool>,
) {
    let open = stack.0.is_open(SAVELOAD);
    let closed = std::mem::replace(&mut *was_open, open) && !open;
    let answer = done.read().filter(|d| d.source == CONTINUE_FROM).last();
    let (Some(storage), Some(config)) = (storage, config) else { return };
    let mut images = images;
    for (mut menu, art, mut saves) in &mut menus {
        let modern = menu.look() == MainMenuLook::Modern;
        let mut changed = answer.is_some();
        if let Some(answer) = answer {
            saves.answer(answer);
        }
        saves.asked &= !closed;
        if modern && !saves.asked {
            verify.write(VerifyRequest(CONTINUE_FROM));
            saves.asked = true;
        } else if !modern && (closed || saves.known.is_none()) {
            saves.known = Some(listed(&storage, &config));
            changed = true;
        }
        changed |= saves.wait_over(time.elapsed(), wait.0);
        if let Some(images) = images.as_deref_mut() {
            changed |= saves.follow_picture(modern && pictures.as_ref().is_some_and(|p| p.on), &storage, &config, images);
        }
        if !changed {
            continue;
        }
        let next = model(menu.look(), localizer.as_deref(), &saves.offer(localizer.as_deref(), calendar.as_deref()), art);
        if menu.model != next {
            menu.model = next;
        }
    }
}

#[cfg(test)]
#[path = "menu_saves_tests.rs"]
mod tests;
