//! Paces what streaming brings in: the byte budget of finished loads ([`ArrivalGate`], `stream.arrivals.*`) and
//! the live values of the spread reveal (`stream.reveal.*`, [`Streaming::set_reveal_spread`]). Both off by default.

use bevy_app::{App, First, Plugin};
use bevy_ecs::prelude::*;
use sf_arrivals_bevy::ArrivalGate;
use sf_diag_bevy::DiagCounters;
use sf_diag_bevy::sf_diag::unit;
use sf_tunables_bevy::TunablesAppExt;

use crate::reveal::RevealGate;
use crate::stream::Streaming;

/// `stream.arrivals.*`.
#[derive(Resource, Clone, Copy, Debug)]
pub struct ArrivalPacing {
    pub paced: bool,
    pub bytes_per_frame: u64,
}

fn mib(v: u32) -> u64 {
    u64::from(v) << 20
}

impl Default for ArrivalPacing {
    fn default() -> Self {
        Self {
            paced: sf_world::STREAM_ARRIVALS_PACED.default_value(),
            bytes_per_frame: mib(sf_world::STREAM_ARRIVALS_MIB.default_value()),
        }
    }
}

pub(crate) struct ArrivalPacingPlugin;

impl Plugin for ArrivalPacingPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ArrivalPacing>().init_resource::<ArrivalGate>().add_systems(
            First,
            // Off, one more frame runs (the change that turned it off) and lifts the budget.
            open_frame.run_if(|p: Res<ArrivalPacing>| p.paced || p.is_changed()),
        );
        let _paced = app.add_tunable(&sf_world::STREAM_ARRIVALS_PACED).bind_resource(|p: &mut ArrivalPacing, v| p.paced = v);
        let _budget = app.add_tunable(&sf_world::STREAM_ARRIVALS_MIB).bind_resource(|p: &mut ArrivalPacing, v| p.bytes_per_frame = mib(v));
        let _far = app.add_tunable(&sf_world::STREAM_BURST_FAR).bind_resource(|s: &mut Streaming, v| s.set_burst_far(v));
        let _spread = app.add_tunable(&sf_world::STREAM_REVEAL_SPREAD).bind_resource(|s: &mut Streaming, v| s.set_reveal_spread(v));
        let _batches = app
            .add_tunable(&sf_world::STREAM_REVEAL_BATCHES)
            .bind_resource(|s: &mut Streaming, v| s.set_reveal_batches_per_frame(usize::try_from(v).unwrap_or(usize::MAX)));
    }
}

/// The frame's budget: none behind a cover (a reveal held, a burst), where only the end of the load counts.
fn open_frame(
    pacing: Res<ArrivalPacing>,
    gate: Res<ArrivalGate>,
    reveal: Res<RevealGate>,
    streaming: Res<Streaming>,
    counters: Option<Res<DiagCounters>>,
) {
    let covered = reveal.is_holding() || streaming.in_burst();
    let before = gate.next_frame((pacing.paced && !covered).then_some(pacing.bytes_per_frame));
    if let Some(c) = counters {
        let s = gate.stats();
        #[expect(clippy::cast_precision_loss, reason = "gauges")]
        {
            c.0.set_named("stream/arrivals/bytes", unit::BYTES, before as f64);
            c.0.set_named("stream/arrivals/waiting", unit::COUNT, s.waiting as f64);
            c.0.set_named("stream/arrivals/waiting_bytes", unit::BYTES, s.waiting_bytes as f64);
        }
    }
}
