//! A sweep (frame-budget spec §5): one live setting stepped through several values, each held for
//! one phase of `phase_s` seconds, in the order given. Every phase drops its first `settle_s`
//! seconds (the flip's compiles and uploads); each kept phase gives frame median, p99 and the
//! main / render / GPU medians, and every value is compared with the first. Beside the A/B
//! ([`crate::flip_ab`]), whose [`Columns`] it reads.
//!
//! Pure: the schedule ([`SweepSchedule::slot`]), the per-value stats ([`value_stats`]) and the
//! comparison ([`ValueDelta`]). The app sets the value ([`SweepSchedule::index_at`]).

use crate::ab::median;
use crate::flip_ab::Columns;
use crate::stats::Stats;

/// A resolved sweep: every value text (in the setting's own syntax), the phase length and settle.
#[derive(Clone, Debug, PartialEq)]
pub struct SweepSchedule {
    pub tunable: String,
    pub values: Vec<String>,
    /// Seconds per value.
    pub phase_s: f64,
    /// Seconds left out at the start of every phase.
    pub settle_s: f64,
    /// A |Δ| under this (ms) is noise.
    pub noise_ms: f64,
}

/// What a frame that starts at measured time `t` counts for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SweepSlot {
    /// In the settle of value `index`: left out.
    Settle { index: usize },
    /// Kept for value `index`.
    Keep { index: usize },
    /// Past the last phase.
    After,
}

impl SweepSchedule {
    /// Refuses fewer than two values, a repeated value, a bad phase length or settle.
    pub fn new(tunable: &str, values: &[String], phase_s: f64, settle_s: f64, noise_ms: f64) -> Result<Self, String> {
        if tunable.trim().is_empty() {
            return Err("sweep: no tunable name".to_owned());
        }
        if values.len() < 2 {
            return Err(format!("sweep {tunable}: needs at least two values"));
        }
        if let Some(i) = (1..values.len()).find(|&i| values[..i].contains(&values[i])) {
            return Err(format!("sweep {tunable}: the value {:?} is given twice", values[i]));
        }
        if !(phase_s.is_finite() && phase_s > 0.0) {
            return Err(format!("sweep {tunable}: phase_s must be > 0, got {phase_s}"));
        }
        if !(settle_s.is_finite() && settle_s >= 0.0 && settle_s < phase_s) {
            return Err(format!("sweep {tunable}: settle_s must be in [0, phase_s = {phase_s}), got {settle_s}"));
        }
        Ok(Self { tunable: tunable.to_owned(), values: values.to_vec(), phase_s, settle_s, noise_ms })
    }

    /// Measured seconds the whole sweep takes.
    #[allow(clippy::cast_precision_loss, reason = "a handful of values")]
    pub fn total_s(&self) -> f64 {
        self.phase_s * self.values.len() as f64
    }

    /// The value index active at measured time `t` (clamped to the first and last).
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "t > 0, clamped to the value count")]
    pub fn index_at(&self, t: f64) -> usize {
        if t.is_nan() || t <= 0.0 {
            return 0;
        }
        ((t / self.phase_s).floor() as usize).min(self.values.len() - 1)
    }

    /// What a frame that starts at `t` counts for.
    #[allow(clippy::cast_precision_loss, reason = "a handful of values")]
    pub fn slot(&self, t: f64) -> SweepSlot {
        if t >= self.total_s() {
            return SweepSlot::After;
        }
        let index = self.index_at(t);
        if t - index as f64 * self.phase_s < self.settle_s { SweepSlot::Settle { index } } else { SweepSlot::Keep { index } }
    }
}

/// One kept phase.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueStats {
    pub index: usize,
    pub frames: usize,
    pub median_ms: f64,
    pub p99_ms: f64,
    pub main_ms: Option<f64>,
    pub render_ms: Option<f64>,
    pub gpu_ms: Option<f64>,
}

/// Stats of every value that kept frames, in value order. A frame belongs to the phase of its start
/// time (the sum of the frames before it).
pub fn value_stats(schedule: &SweepSchedule, cols: Columns<'_>) -> Vec<ValueStats> {
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); schedule.values.len()];
    let mut t = 0.0;
    for (i, &ms) in cols.frame_ms.iter().enumerate() {
        if let SweepSlot::Keep { index } = schedule.slot(t) {
            rows[index].push(i);
        }
        t += ms / 1000.0;
    }
    let pick = |col: Option<&[f64]>, idx: &[usize]| -> Option<f64> {
        let values: Vec<f64> = idx.iter().filter_map(|&i| col?.get(i).copied()).filter(|v| v.is_finite()).collect();
        median(&values)
    };
    rows.iter()
        .enumerate()
        .filter(|(_, idx)| !idx.is_empty())
        .filter_map(|(index, idx)| {
            let frames: Vec<f64> = idx.iter().map(|&i| cols.frame_ms[i]).collect();
            let stats = Stats::from_samples(&frames)?;
            Some(ValueStats {
                index,
                frames: idx.len(),
                median_ms: stats.median,
                p99_ms: stats.p99,
                main_ms: pick(cols.main_ms, idx),
                render_ms: pick(cols.render_ms, idx),
                gpu_ms: pick(cols.gpu_ms, idx),
            })
        })
        .collect()
}

/// A value against the first one (Δ = this − first).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ValueDelta {
    pub index: usize,
    pub frame_ms: f64,
    pub main_ms: Option<f64>,
    pub render_ms: Option<f64>,
    pub gpu_ms: Option<f64>,
}

impl ValueDelta {
    /// `noise`, `slower` or `faster` than the first value, on the frame median.
    pub fn verdict(&self, noise_ms: f64) -> &'static str {
        if self.frame_ms.abs() < noise_ms {
            "noise"
        } else if self.frame_ms > 0.0 {
            "slower"
        } else {
            "faster"
        }
    }
}

/// Every kept value after the first against the first (none when the first kept no frames).
pub fn deltas_vs_first(stats: &[ValueStats]) -> Vec<ValueDelta> {
    let Some(base) = stats.iter().find(|s| s.index == 0) else { return Vec::new() };
    let sub = |a: Option<f64>, b: Option<f64>| Some(a? - b?);
    stats
        .iter()
        .filter(|s| s.index != 0)
        .map(|s| ValueDelta {
            index: s.index,
            frame_ms: s.median_ms - base.median_ms,
            main_ms: sub(s.main_ms, base.main_ms),
            render_ms: sub(s.render_ms, base.render_ms),
            gpu_ms: sub(s.gpu_ms, base.gpu_ms),
        })
        .collect()
}

#[cfg(test)]
#[path = "sweep_tests.rs"]
mod tests;
