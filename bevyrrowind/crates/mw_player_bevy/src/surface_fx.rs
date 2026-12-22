//! What a swing that meets a wall, a tree or a rock shows (superfargoth `docs/specs/particles.md` "Who asks"): one effect per swing, at
//! the contact, out of the surface. Which one: the surface's `sf.fx.surface` record (`base/records/surface_fx.ron`), read from the
//! live records at every blow. Presentation only, and nobody looks for a wall while `fx.enabled` is off.
//!
//! Only test levels name their surfaces so far; every other static and the terrain are `default`.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;
use sf_combat_bevy::swing_world::{SwingMetWorld, SwingWorldPlugin, SwingWorldSystems};
use sf_console_bevy::sf_tunables_bevy::Tunables;
use sf_controller::GroundProbe;
use sf_controller_bevy::Surfaces;
use sf_fx::{FX_ENABLED, FxPlace, FxRequest, PlayFx, SurfaceFx};
use sf_records::RecordDb;

/// The records the game was started with; [`LiveRecords`] go before them.
#[derive(Resource)]
struct Loaded(Arc<RecordDb>);

/// Effects of swings against the ground `G`.
pub(crate) fn add<G: GroundProbe + Resource>(app: &mut App, db: Option<Arc<RecordDb>>) {
    let Some(db) = db else { return };
    app.add_plugins(SwingWorldPlugin::<G>::default())
        .insert_resource(Loaded(db))
        .init_resource::<Surfaces>()
        .add_message::<FxRequest>()
        .configure_sets(FixedUpdate, SwingWorldSystems.run_if(drawn))
        .add_systems(FixedUpdate, show.after(SwingWorldSystems));
}

/// `fx.enabled`, which who draws the effects registers: without that nobody would answer.
fn drawn(tunables: Option<Res<Tunables>>) -> bool {
    tunables.is_some_and(|t| t.id_of(&FX_ENABLED).is_ok_and(|id| t.read(id)))
}

#[allow(clippy::needless_pass_by_value)] // system parameters
fn show(mut met: MessageReader<SwingMetWorld>, loaded: Res<Loaded>, live: Option<Res<LiveRecords>>, surfaces: Res<Surfaces>, mut out: MessageWriter<FxRequest>) {
    let db = live.as_ref().map_or(&loaded.0, |l| &l.0);
    for m in met.read() {
        let Some(effect) = SurfaceFx::hit(db, surfaces.0.name(m.surface)) else { continue };
        out.write(PlayFx { dir: m.normal, ..PlayFx::new(effect.clone(), FxPlace::World(m.point)) }.into());
    }
}
