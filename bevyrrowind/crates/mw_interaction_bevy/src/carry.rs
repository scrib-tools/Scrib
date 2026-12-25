//! The player's carry keys (IN-CARRY-KEYS; superfargoth `interaction-carry.md` "Keys"): a loose
//! item (a def-less target whose class verb is `take` or `read`) offers **Carry** as its second
//! verb ([`class_second`]: Q, or E while its Take is held to commit on an owned item), which grabs
//! it into the body's hands instead of activating it ([`grab`]: no script, no row). While the
//! body holds something the focus is hidden and the HUD prompts the carried keys
//! ([`hide_focus`]); interact puts it down ([`put_down`]); attack throws and guard puts down from
//! the tick command (`mw_walkers_bevy` `carry_commands`).

use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_game_core::player::{PlayerBody, PlayerMode};
use mw_interaction::activation::verb;
use mw_player_bevy::Focus;
use sf_interaction::TagId;
use sf_coords::WorldPos;
use sf_physics_bevy::sf_physics::BodyId;
use sf_physics_bevy::{CarryInput, Holder, Physics, PhysicsStreaming};
use sf_world::PlacementId;

use sf_player_bevy::InteractLatch;

/// The second class verb of a def-less target whose class verb is `class`: `carry` for a loose
/// item (`take`, a book's `read`), else none.
#[must_use]
pub fn class_second(class: Option<TagId>) -> Option<TagId> {
    class.filter(|c| [verb::TAKE, verb::READ].iter().any(|v| TagId::of(v) == *c)).map(|_| TagId::of(verb::CARRY))
}

/// The local player's body when its holder holds something.
fn carrying_body(mode: Option<&PlayerMode>, holders: &Query<&Holder, With<PlayerBody>>) -> Option<Entity> {
    let body = mode?.body?;
    holders.get(body).ok().filter(|h| h.carrier.held().is_some()).map(|_| body)
}

/// While the player carries, [`Focus`] has no target nor hit (nothing to take, open or talk to
/// through the carried object) and says `carrying` for the HUD.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn hide_focus(mode: Option<Res<PlayerMode>>, holders: Query<&Holder, With<PlayerBody>>, mut focus: ResMut<Focus>) {
    let carrying = carrying_body(mode.as_deref(), &holders).is_some();
    if focus.carrying != carrying {
        focus.carrying = carrying;
    }
    if carrying && (focus.target.is_some() || focus.hit.is_some()) {
        focus.target = None;
        focus.hit = None;
    }
}

/// While the player carries, an interact press puts the object down (Dragon's Dogma 2: "Release"
/// at your feet) and is taken from the latch, so the shell sees no key.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn put_down(
    mode: Option<Res<PlayerMode>>,
    holders: Query<&Holder, With<PlayerBody>>,
    mut latch: ResMut<InteractLatch>,
    mut out: MessageWriter<CarryInput>,
) {
    let Some(body) = carrying_body(mode.as_deref(), &holders) else { return };
    let keys = &mut latch.0;
    if keys.use_btn.pressed {
        out.write(CarryInput::PutDown(body));
    }
    keys.use_btn.pressed = false;
    keys.use_btn.released = false;
    keys.secondary_btn.pressed = false;
    keys.secondary_btn.released = false;
}

/// The physics body of what the player looks at, and where.
#[derive(SystemParam)]
pub(crate) struct Aimed<'w> {
    focus: Res<'w, Focus>,
    physics: Option<Res<'w, Physics>>,
    streaming: Option<Res<'w, PhysicsStreaming>>,
}

impl Aimed<'_> {
    /// The body of `target` in the active world and the point to grab it at: where the focus ray met it, else its origin.
    fn body(&self, target: PlacementId) -> Option<(BodyId, WorldPos)> {
        let worlds = &self.physics.as_deref()?.worlds;
        let body = self.streaming.as_deref()?.body(worlds.active()?, target)?;
        let origin = worlds.active_world()?.pose(body)?.pos;
        let met = self.focus.at.filter(|_| self.focus.hit.is_some_and(|h| h.handle.0 == target.0));
        Some((body, met.unwrap_or(origin)))
    }
}

/// A Carry command on `target` grabs it into the player's body's hands instead of activating; `true` when `verb` was
/// Carry. The body is the prompt's own target: the camera's ray found it, and in third person the ray from the
/// body's eyes runs beside that one and passes a small thing by (BG-525). A target without a body: the carrier's ray.
pub(crate) fn grab(verb: Option<TagId>, target: PlacementId, mode: Option<&PlayerMode>, aimed: &Aimed, out: &mut MessageWriter<CarryInput>) -> bool {
    if verb != Some(TagId::of(verb::CARRY)) {
        return false;
    }
    if let Some(holder) = mode.and_then(|m| m.body) {
        out.write(match aimed.body(target) {
            Some((body, at)) => CarryInput::GrabAt { holder, body, at },
            None => CarryInput::Grab(holder),
        });
    }
    true
}
