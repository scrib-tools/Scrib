//! What a flying arrow looks like (superfargoth combat-delivery.md "Ranged sheet"): the model of the ammunition's own record,
//! the one that lies in the world, along each flight of [`crate::shot`]. No light. Where it is drawn, how long and how it is
//! turned: [`sf_shots_bevy::look`].
//!
//! - Every model the importer reads faces the content's +Y (north), the engine's -Z, so ammunition and bolts fly without a turn of
//!   their own: `OpenMW` (ca5e2576) flies both along `orient * (0, 1, 0)` and hangs the model under that same `orient`
//!   (`apps/openmw/mwworld/projectilemanager.cpp:433-449` `launchProjectile`, 270-288 `createModel`).
//! - A record without a model, or a model that does not load: a thin stick.
//! - **The hand** ([`LeftHand`]): a thrown weapon is not shown in the hand from its release until the throw's move has ended; then
//!   the next piece of the stack is. The first-person arms' copy follows (`sf_character_bevy::view_arms`).

use bevy_app::prelude::*;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use bevy_camera::visibility::Visibility;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_action::RuleKey;
use sf_action_bevy::ActionCharacter;
use sf_character::{Hand, Readiness};
use sf_character_bevy::{CharacterReadiness, CharacterSystems, HeldProps};
use sf_records::RecordId;
use sf_shots_bevy::look::{Drawing, NewLooks, StandIn, Warned};

use crate::inventory::ItemRecords;
use crate::shot::ShotsInFlight;

/// The stick: as long as a war arrow, thick enough to be seen, wood.
// tunables: const (stand-in for a missing model, a fault the log names)
pub(crate) const STICK: StandIn = StandIn::Stick { length: 0.75, thick: 0.02, color: LinearRgba::rgb(0.25, 0.13, 0.05) };

/// A [`FlightLook`](sf_shots_bevy::look::FlightLook) that is an arrow's.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrowLook;

/// On a body whose weapon just left its hand: `item` is not shown there while the move `by` runs.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct LeftHand {
    pub item: RecordId,
    pub by: RuleKey,
}

/// Registers the look ([`crate::shot::add`] calls it).
pub(crate) fn add(app: &mut App) {
    sf_shots_bevy::look::add(app);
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

/// One look for each arrow in the air (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn draw_arrows(
    mut drawing: Drawing,
    shots: Res<ShotsInFlight>,
    records: Res<ItemRecords>,
    live: Option<Res<LiveRecords>>,
    mut warned: ResMut<Warned>,
) {
    for new in drawing.unseen() {
        // Not an arrow: whoever launched it draws it.
        let Some(ammo) = shots.get(new.flight.token).map(|f| &f.ammo) else { continue };
        let model = crate::item_pictures::model(live.as_ref().map_or(&*records.0, |l| &*l.0), ammo);
        if model.is_none() {
            warned.once(format!("{ammo} has no model, it flies as a stick"));
        }
        drawing.spawn(&new, format!("arrow {ammo}"), model, STICK, ArrowLook);
    }
}
