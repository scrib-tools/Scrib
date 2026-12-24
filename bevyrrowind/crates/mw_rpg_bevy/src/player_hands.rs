//! The host player's own hands for a page to read (`sf_held_page_bevy`): the journal, a book or note of the world.

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_game_core::player::{PlayerBody, PlayerMode};
use sf_camera_bevy::PlayerCamera;
use sf_held_page_bevy::HeldPages;
use sf_records::RecordId;
use sf_ui_bevy::page::PageSurface;

#[derive(SystemParam)]
pub(crate) struct PlayerHands<'w, 's> {
    pages: HeldPages<'w, 's>,
    mode: Option<Res<'w, PlayerMode>>,
    bodies: Query<'w, 's, Entity, With<PlayerBody>>,
    cameras: Query<'w, 's, (Entity, &'static PlayerCamera)>,
}

impl PlayerHands<'_, '_> {
    /// The page of record `page` in the hands, for `screen` to be drawn on. `None`: no hands for it now, nothing was done.
    pub fn take(&mut self, page: &str, screen: &str) -> Option<PageSurface> {
        // The free camera is nobody's eyes.
        if self.mode.as_ref().is_some_and(|m| !m.on) {
            return None;
        }
        let (body, eye) = self.cameras.iter().find_map(|(eye, c)| self.bodies.get(c.follow).ok().map(|body| (body, eye)))?;
        self.pages.take(body, eye, &RecordId::new(page), screen)
    }
}
