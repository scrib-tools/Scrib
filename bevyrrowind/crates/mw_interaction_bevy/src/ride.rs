//! The player and mounts (superfargoth `mounts.md`; the ride: `sf_mount_bevy`): who may not get on, with a reason (the words:
//! `mw_rpg_bevy` `use_outcome`), that a rider uses nothing (its use key gets it off) and sees no prompt, its own mount's
//! neither, that its weapon goes away as it gets on, and what it is told of its mount ([`RideWord`]).

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::combat::PutAway;
use mw_player_bevy::{Focus, FocusRay, FocusUpdate};
use sf_interaction::TagId;
use sf_interaction_bevy::{ActivationSystems, LadderUses, PendingUses, SeatUses};
use sf_mount_bevy::{Answer, Answered, RIDE, RideReport, RideStep, Riding};
use sf_physics_bevy::Holder;
use sf_script_bevy::PLAYER;

use crate::input::PLAYER_USER;

/// The refusals (`UseRefused::reason`, as tags): both hands are full; the player sits; is on a ladder; rides.
pub const CARRYING: &str = "ride_carrying";
pub const SEATED: &str = "ride_seated";
pub const CLIMBING: &str = "ride_climbing";
pub const RIDING: &str = "ride_riding";

/// A line for the player about its mount: a key of the texts.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RideWord(pub &'static str);

type Rider = (With<PlayerBody>, With<Riding>);

pub(crate) fn add(app: &mut App) {
    app.add_message::<PutAway>().add_message::<RideReport>().add_message::<Answer>().add_message::<RideWord>().add_systems(
        Update,
        (
            gate.in_set(ActivationSystems::Gates).run_if(crate::uses_wait),
            hands_free,
            words,
            hide_focus.in_set(FocusUpdate).after(FocusRay).before(crate::input::prompt),
        ),
    );
}

/// The player got on: the hands are for the reins.
fn hands_free(mut steps: MessageReader<RideReport>, players: Query<(), With<PlayerBody>>, mut out: MessageWriter<PutAway>) {
    if steps.read().any(|r| r.step == RideStep::On && players.contains(r.rider)) {
        out.write(PutAway);
    }
}

/// Why it stays in the saddle, or why its whistle brings nobody.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn words(mut steps: MessageReader<RideReport>, mut answers: MessageReader<Answer>, players: Query<(), With<PlayerBody>>, mut out: MessageWriter<RideWord>) {
    let stays = steps.read().filter(|r| r.step == RideStep::NoRoom && players.contains(r.rider)).map(|_| "ride-no-room");
    out.write_batch(stays.map(RideWord));
    let nobody = answers.read().filter(|a| players.contains(a.rider)).filter_map(|a| match a.answer {
        Answered::Comes => None,
        Answered::NoMount => Some("ride-no-mount"),
        Answered::TooFar => Some("ride-too-far"),
        Answered::NoWay => Some("ride-no-way"),
    });
    out.write_batch(nobody.map(RideWord));
}

fn hide_focus(riders: Query<(), Rider>, mut focus: ResMut<Focus>) {
    if !riders.is_empty() && (focus.target.is_some() || focus.hit.is_some()) {
        focus.target = None;
        focus.hit = None;
    }
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn gate(
    mut pending: ResMut<PendingUses>,
    (ladders, seats): (Res<LadderUses>, Res<SeatUses>),
    riders: Query<(), Rider>,
    holders: Query<&Holder, With<PlayerBody>>,
) {
    for u in pending.uses_mut().iter_mut().filter(|u| u.activation.actor == PLAYER) {
        let reason = if !riders.is_empty() {
            RIDING
        } else if u.verb != Some(RIDE) {
            continue;
        } else if holders.iter().any(|h| h.carrier.held().is_some()) {
            CARRYING
        } else if seats.get(PLAYER_USER).is_some() {
            SEATED
        } else if ladders.get(PLAYER_USER).is_some() {
            CLIMBING
        } else {
            continue;
        };
        u.refuse(TagId::of(reason));
    }
}
