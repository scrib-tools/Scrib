//! Settle time ("camera stop → no promotion requested, queued or in flight") and the bench line.
//!
//! Ported from `ByroRedux` `byroredux/src/texture_streamer.rs` `SettleClock`, `SettleReading` and
//! `tex_stream_bench_line` (MIT, commit `f7da2b3d6bdee6e9ba92615e474e1bbd3f8fbec2`; design
//! `docs/engine/texture-streaming.md` §9). Time is seconds the caller passes (Bevy-free); their
//! tolerances are ours in metres (1 world unit there; a pose wobble far below a level's change).

use super::registry::StreamCounters;

/// Camera position, forward and vertical field of view: what the wanted pass reads, so a change
/// of any of them restarts the settle clock.
pub type StreamPose = ([f32; 3], [f32; 3], f32);

/// A camera within this distance of the pose its clock started at has not moved (`ByroRedux`
/// `SETTLE_MOVE_UNITS`). A telemetry tolerance, not a quality knob.
const SETTLE_MOVE_M: f32 = 1.0; // tunables: const (telemetry tolerance)
/// cos 0.1°: a forward vector turned less than this has not turned (`ByroRedux` `SETTLE_TURN_COS`).
const SETTLE_TURN_COS: f32 = 0.999_998_5; // tunables: const (telemetry tolerance)

/// The settle clock. It starts when the camera moves or turns past the tolerances, its field of
/// view changes, or a load's textures land, and stops on the first frame with no promotion
/// requested, queued or being read.
#[derive(Debug, Default, Clone)]
pub struct SettleClock {
    pose: Option<StreamPose>,
    loads_seen: u64,
    since: Option<f64>,
    last: Option<f64>,
    /// Times the clock restarted: a reading is only meaningful when the camera stopped.
    restarts: u64,
}

/// Whether the clock is stopped, and its last reading (or, while it runs, the time so far).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SettleReading {
    pub settled: bool,
    pub ms: f64,
    pub restarts: u64,
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

impl SettleClock {
    /// One frame: `loads` is a count of loads whose textures landed, `idle` the registry's
    /// [`super::StreamRegistry::promotions_idle`] (and no read in flight), `now_s` seconds.
    pub fn observe(&mut self, pose: StreamPose, loads: u64, idle: bool, now_s: f64) {
        #[allow(clippy::float_cmp)]
        let moved = self.pose.is_none_or(|start| {
            dist(start.0, pose.0) > SETTLE_MOVE_M || dot(start.1, pose.1) < SETTLE_TURN_COS || start.2 != pose.2
        });
        if moved || self.loads_seen != loads {
            self.pose = Some(pose);
            self.loads_seen = loads;
            self.since = Some(now_s);
            self.restarts += 1;
        }
        if idle && let Some(since) = self.since.take() {
            self.last = Some((now_s - since).max(0.0));
        }
    }

    pub fn reading(&self, now_s: f64) -> SettleReading {
        match self.since {
            Some(since) => SettleReading { settled: false, ms: (now_s - since).max(0.0) * 1000.0, restarts: self.restarts },
            None => SettleReading { settled: true, ms: self.last.unwrap_or(0.0) * 1000.0, restarts: self.restarts },
        }
    }
}

/// The figures of one `texture.stream:` line (`ByroRedux` `tex-stream:` bench line).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct StreamLine {
    pub streamed: usize,
    pub resident_bytes: u64,
    pub peak_bytes: u64,
    pub floor_bytes: u64,
    pub whole_bytes: u64,
    pub budget_bytes: u64,
    pub deficits: u32,
    pub hysteresis_frames: u64,
    pub counters: StreamCounters,
}

/// `texture.stream: ...` with the TXS-TEL-002 fields (ours: `key=value`, one line).
pub fn bench_line(l: &StreamLine, settle: SettleReading) -> String {
    let c = l.counters;
    format!(
        "texture.stream: streamed={} resident_bytes={} peak_bytes={} floor_bytes={} whole_bytes={} budget_bytes={} \
         promotions={} demotions={} evictions={} declines={} churn={} uploaded_bytes={} hysteresis_frames={} \
         deficits={} settled={} settle_ms={:.2} settle_restarts={}",
        l.streamed,
        l.resident_bytes,
        l.peak_bytes,
        l.floor_bytes,
        l.whole_bytes,
        l.budget_bytes,
        c.promotions,
        c.demotions,
        c.evictions,
        c.declines,
        c.churn,
        c.uploaded_bytes,
        l.hysteresis_frames,
        l.deficits,
        u8::from(settle.settled),
        settle.ms,
        settle.restarts,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const POSE: StreamPose = ([0.0, 1.0, 2.0], [0.0, 0.0, 1.0], 1.2);

    /// `ByroRedux` `settle_clock_restarts_on_a_pose_change_or_a_cell_load`.
    #[test]
    fn settle_clock_restarts_on_a_pose_change_or_a_load() {
        let mut clock = SettleClock::default();
        clock.observe(POSE, 0, false, 0.0);
        assert!(!clock.reading(0.1).settled);
        clock.observe(POSE, 0, true, 0.25);
        let r = clock.reading(0.3);
        assert!(r.settled);
        assert!((r.ms - 250.0).abs() < 1e-6);
        assert_eq!(r.restarts, 1);
        // A wobble inside the tolerance is no move.
        let wobble = ([0.0, 1.0016, 2.0], POSE.1, POSE.2);
        clock.observe(wobble, 0, true, 0.4);
        assert_eq!(clock.reading(0.4).restarts, 1);
        // A move, a turn, a fov change or a load restarts it.
        clock.observe(([5.0, 1.0, 2.0], POSE.1, POSE.2), 0, false, 1.0);
        assert!(!clock.reading(1.0).settled);
        clock.observe(([5.0, 1.0, 2.0], [1.0, 0.0, 0.0], POSE.2), 0, false, 1.1);
        clock.observe(([5.0, 1.0, 2.0], [1.0, 0.0, 0.0], 0.9), 0, false, 1.2);
        clock.observe(([5.0, 1.0, 2.0], [1.0, 0.0, 0.0], 0.9), 1, false, 1.3);
        assert_eq!(clock.reading(1.3).restarts, 5);
    }

    #[test]
    fn bench_line_carries_the_tel_002_fields() {
        let line = bench_line(
            &StreamLine { streamed: 3, resident_bytes: 10, budget_bytes: 99, ..StreamLine::default() },
            SettleReading { settled: true, ms: 1.5, restarts: 2 },
        );
        for field in [
            "streamed=3", "resident_bytes=10", "peak_bytes=0", "floor_bytes=", "budget_bytes=99", "promotions=", "demotions=",
            "evictions=", "declines=", "churn=", "hysteresis_frames=", "deficits=", "settled=1", "settle_ms=1.50",
            "settle_restarts=2",
        ] {
            assert!(line.contains(field), "{field} missing: {line}");
        }
        assert!(line.starts_with("texture.stream: "));
    }
}
