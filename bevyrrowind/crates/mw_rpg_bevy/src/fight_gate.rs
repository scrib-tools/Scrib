//! Whether somebody fights the host player: no brewing and no repairing then (`OpenMW` `MWMechanics::isPlayerInCombat`).

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_game_core::player::HOST_KEY;
use mw_walkers_bevy::physics::Dead;
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiHostilities};

#[derive(SystemParam)]
pub struct FightGate<'w, 's> {
    hostilities: Option<Res<'w, AiHostilities>>,
    actors: Query<'w, 's, &'static AiActor, Without<Dead>>,
}

impl FightGate<'_, '_> {
    #[must_use]
    pub fn fighting(&self) -> bool {
        let host = PerceptTarget::Player(HOST_KEY);
        self.hostilities.as_ref().is_some_and(|h| self.actors.iter().any(|a| h.hostile(a.0, host)))
    }
}
