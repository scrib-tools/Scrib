//! The game's overlay reset (`IN15b`; superfargoth `world-reactions.md` "Reset and persistence"): the
//! world's [`OverlayReset`] follows the game clock and the `world.reset.*` tunables (the windows and
//! the per-cell cap, `IN15c1`), and the interaction changes saved to the overlay are stamped with
//! their class: a damaged breakable's stage `Broken`, a swing door's or a light's state `State` (a
//! broken one's removal and spill are stamped where they happen, `mw_rpg_bevy::breakable`). Every
//! cell is wild until the adapter's place rule (settled towns, owned interiors, MWR1) fills
//! [`OverlayReset::place`].

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use sf_ids::GameClock;
use sf_tunables_bevy::TunablesAppExt;
use sf_world::PlaceKind;
use sf_world::reset::{CELL_CAP, WINDOWS};
use sf_world_bevy::{OverlayReset, StreamingSystems};

/// Inserts the reset (if the host has none yet), binds its windows and keeps its clock current.
pub fn add(app: &mut App) {
    app.init_resource::<OverlayReset>();
    for &(class, settled, wild) in WINDOWS {
        let _settled = app.add_tunable(settled).bind_resource(move |r: &mut OverlayReset, v| r.rules.set_hours(class, PlaceKind::Settled, v));
        let _wild = app.add_tunable(wild).bind_resource(move |r: &mut OverlayReset, v| r.rules.set_hours(class, PlaceKind::Wild, v));
    }
    let _cap = app.add_tunable(&CELL_CAP).bind_resource(|r: &mut OverlayReset, v| r.rules.cell_cap = usize::try_from(v).unwrap_or(usize::MAX));
    app.add_systems(Update, sync_clock.before(StreamingSystems::Drive));
}

/// The reset's instant is the game clock's, before streaming starts this frame's cell loads (a save
/// just loaded reconciles at its own time); stamps in the fixed step read at most a frame behind.
pub(crate) fn sync_clock(clock: Option<Res<GameClock>>, reset: Option<ResMut<OverlayReset>>) {
    let (Some(clock), Some(mut reset)) = (clock, reset) else { return };
    if reset.now_ms != clock.now.0 {
        reset.now_ms = clock.now.0;
    }
}
