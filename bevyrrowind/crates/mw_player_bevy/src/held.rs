//! The player body as a host of the object-use runtime (superfargoth `interaction-object-use.md` "Runtime"): the
//! host systems (bones and clock in, clip, prop placement, fingers) are `mw_walkers_bevy::held_host`, shared with
//! NPCs; this module writes the player body's [`HeldDrawn`] (its avatar's animator, the drawn feet and yaw, the
//! animator's scale) whenever a use runs on it. The player's carry is the physics spring in both views and runs
//! no use (owner 2026-12-03; the link is `mw_interaction_bevy::held`): the uses the body hosts are its seat
//! lead-ins below. Hand IK targets go through [`crate::grip`].
//!
//! **Seat lead-ins** (`IN9b` player side, superfargoth `interaction-carry.md` "As built (IN9b)"): the player's sit
//! waits on the chair's pull-out and its exit on the push back (`sf_interaction_bevy::SeatLead`); the body runs
//! them through the same host as the walkers (`mw_walkers_bevy::lead_in::seat_leads`, its avatar's animator): no
//! clip of the use's family on the avatar's graph warns and sits on the unmoved chair.

use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use bevy_transform::prelude::*;
use sf_action_bevy::ActionBody;
use sf_controller::CharacterFrame;
use sf_controller_bevy::Mover;

use mw_game_core::player::PlayerBody;
use mw_walkers_bevy::held_host::{HeldDrawn, HeldHost, HeldHostSystems};
use mw_walkers_bevy::lead_in::{LeadBody, seat_leads};

use crate::avatar::PlayerFeed;

pub use mw_walkers_bevy::held_host::{HeldPresent, held_prop};

/// Registers the player's drawn-body writer and the shared host systems.
pub(crate) fn add(app: &mut bevy_app::App) {
    mw_walkers_bevy::held_host::add(app);
    app.add_systems(bevy_app::PostUpdate, drawn.in_set(HeldHostSystems::Drawn)).add_systems(
        bevy_app::FixedUpdate,
        seat_leads::<PlayerFeed>
            .run_if(resource_exists::<sf_interaction_bevy::InteractionFrames>)
            .after(sf_interaction_bevy::SeatSystems::Events),
    );
}

impl LeadBody for PlayerFeed {
    fn animator(&self) -> Option<Entity> {
        self.animator
    }
}

/// The player body's drawn frame and scale, on a body a use runs on (a seat lead-in gave it a [`HeldHost`]).
#[allow(clippy::type_complexity)]
fn drawn(
    mut commands: Commands,
    mut bodies: Query<(Entity, &ActionBody, &Transform, &PlayerFeed, Option<&mut HeldDrawn>), (With<PlayerBody>, With<HeldHost>)>,
    animators: Query<&Transform>,
) {
    for (e, body, t, feed, held) in &mut bodies {
        let Some(animator) = feed.animator else { continue };
        let scale = animators.get(animator).map_or(Vec3::ONE, |t| t.scale);
        let frame = CharacterFrame::new(body.frame_origin.offset(t.translation), Mover::yaw_of(t.rotation));
        let now = HeldDrawn { animator, frame, scale };
        match held {
            Some(mut d) => {
                d.set_if_neq(now);
            }
            None => {
                commands.entity(e).insert(now);
            }
        }
    }
}
