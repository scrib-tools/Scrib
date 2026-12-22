//! What a flying arrow looks like (superfargoth combat-delivery.md "Ranged sheet"): the model of the ammunition's own record,
//! the one that lies in the world, along each flight of [`crate::shot`]. No light. Where it is drawn, how long and how it is
//! turned: [`crate::flight_look`].
//!
//! - A record without a model, or a model that does not load: a thin stick.

use bevy_app::prelude::*;
use bevy_color::LinearRgba;
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;

use crate::flight_look::{Drawing, NewLooks, StandIn, Warned};
use crate::inventory::ItemRecords;
use crate::shot::ShotsInFlight;

/// The stick: as long as a war arrow, thick enough to be seen, wood.
// tunables: const (stand-in for a missing model, a fault the log names)
const STICK: StandIn = StandIn::Stick { length: 0.75, thick: 0.02, color: LinearRgba::rgb(0.25, 0.13, 0.05) };

/// A [`FlightLook`](crate::flight_look::FlightLook) that is an arrow's.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrowLook;

/// Registers the look ([`crate::shot::add`] calls it).
pub(crate) fn add(app: &mut App) {
    crate::flight_look::add(app);
    app.add_systems(FixedUpdate, draw_arrows.in_set(NewLooks));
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
