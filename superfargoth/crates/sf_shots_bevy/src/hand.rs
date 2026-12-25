//! What is seen of a shot in the air and in the hand it left.
//!
//! - **In the air** ([`draw_arrows`]): the model the game names for it along its flight, facing as every flight's does
//!   ([`crate::look::face`]). No light. None, or one that does not load: what the game says stands in for it, else a thin stick.
//! - **The hand** ([`LeftHand`]): a thrown weapon is not shown in the hand from its release until the throw's move has ended; then
//!   the next piece of the stack is. The first-person arms' copy follows (`sf_character_bevy::view_arms`).

use bevy_app::prelude::*;
use bevy_camera::visibility::Visibility;
use bevy_ecs::prelude::*;
use sf_action::RuleKey;
use sf_action_bevy::ActionCharacter;
use sf_character::{Hand, Readiness};
use sf_character_bevy::{CharacterReadiness, CharacterSystems, HeldProps};
use sf_records::RecordId;

use crate::body::STICK;
use crate::flight::ShotsInFlight;
use crate::look::{Drawing, NewLooks, Warned};

/// A [`FlightLook`](crate::look::FlightLook) that is a shot's.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrowLook;

/// On a body whose weapon just left its hand: `item` is not shown there while the move `by` runs.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct LeftHand {
    pub item: RecordId,
    pub by: RuleKey,
}

/// Registers the look ([`crate::SfShotsPlugin`] calls it).
pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, draw_arrows.in_set(NewLooks)).add_systems(Update, empty_hands.after(CharacterSystems));
}

/// Hides what left the hand and shows it again (module docs, "The hand"). Put away meanwhile, its mount's own rule stands.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn empty_hands(
    mut commands: Commands,
    bodies: Query<(Entity, &LeftHand, &ActionCharacter, Option<&Children>)>,
    held: Query<(&HeldProps, Option<&CharacterReadiness>)>,
    mut shown: Query<&mut Visibility>,
) {
    for (body, left, character, children) in &bodies {
        let over = character.state.mov != left.by;
        if over {
            commands.entity(body).remove::<LeftHand>();
        }
        let to = if over { Visibility::Inherited } else { Visibility::Hidden };
        for (props, readiness) in std::iter::once(body).chain(children.into_iter().flatten().copied()).filter_map(|e| held.get(e).ok()) {
            if over && readiness.is_none_or(|r| r.0 != Readiness::Drawn) {
                continue;
            }
            for prop in props.props.iter().filter(|p| p.item.hand == Hand::Main && p.item.item == left.item) {
                if let Ok(mut v) = shown.get_mut(prop.entity) {
                    v.set_if_neq(to);
                }
            }
        }
    }
}

/// One look for each shot in the air (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn draw_arrows(mut drawing: Drawing, shots: Res<ShotsInFlight>, mut warned: ResMut<Warned>) {
    for new in drawing.unseen() {
        // Not a shot: whoever launched it draws it.
        let Some(flying) = shots.get(new.flight.token) else { continue };
        let ammo = &flying.ammo;
        let stand_in = shots.stand_ins.get(&new.flight.token).cloned().unwrap_or(STICK);
        if flying.model.is_none() && stand_in == STICK {
            warned.once(format!("{ammo} has no model, it flies as a stick"));
        }
        drawing.spawn(&new, format!("arrow {ammo}"), flying.model.clone(), stand_in, ArrowLook);
    }
}
