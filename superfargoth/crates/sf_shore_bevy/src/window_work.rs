//! The CPU work of a moving shore window (`shore-sim.md` "The window", D3), done off the frame: the host's setup when the
//! window engages, and per grid move the entering strips, the shifted bed, the rim and the sound's shore map. A job is
//! started on Bevy's async compute pool and taken when it is done; until then the window stays as it is (an engaging one is not
//! seen yet, a moving one keeps its old grid, which still lies around the eye). `shore.window.background` off does the
//! work inside the frame, for the A/B (BG-334).

use std::sync::Arc;
use std::time::Instant;

use bevy_tasks::{AsyncComputeTaskPool, Task, TaskPool, futures::check_ready};
use glam::IVec2;
use sf_audio::surf::ShoreMap;
use sf_shore::window::ShoreHost;
use sf_shore::{RimTargets, Shift, ShoreFrame, ShoreSettings, ShoreSetup, StripFill};

use crate::audio::shore_map_from_bed;
use crate::render::{ShoreHeldWater, grid_rim};

/// One piece of work, for the grid at `frame`.
pub(crate) struct Order {
    pub host: Arc<dyn ShoreHost>,
    pub frame: ShoreFrame,
    pub cells: u32,
    pub settings: ShoreSettings,
    pub held: Option<ShoreHeldWater>,
    /// The grid's bed now and how far it moves, in water cells; `None`: the window engages.
    pub from: Option<(Arc<Vec<f32>>, IVec2)>,
}

/// What the grid at `frame` carries.
pub(crate) struct Grid {
    pub frame: ShoreFrame,
    pub bed: Arc<Vec<f32>>,
    pub rim: Option<Arc<RimTargets>>,
    pub heard: ShoreMap,
    pub what: Built,
    /// The work's own time, ms.
    pub ms: f32,
}

pub(crate) enum Built {
    Engaged(Arc<ShoreSetup>),
    Moved(IVec2, Arc<StripFill>),
}

impl Order {
    /// `None`: the host has nothing for this grid.
    fn build(self) -> Option<Grid> {
        let began = Instant::now();
        let Self { host, frame, cells, settings, held, from } = self;
        let (what, bed, rim) = match from {
            None => {
                let setup = host.setup(&frame, cells)?;
                let bed = Arc::new(setup.bed.clone());
                // With held water the engaged grid's rim takes it in at once; else the setup's bed rim.
                let rim = held.as_ref().map(|h| grid_rim(&bed, &frame, cells, frame.size, &settings, Some(h)));
                (Built::Engaged(Arc::new(setup)), bed, rim)
            }
            Some((old, by)) => {
                let shift = Shift::new(by.x, by.y);
                let strip = host.strips(&frame, cells, shift)?;
                let bed = Arc::new(shift_bed(&old, cells, shift, &strip));
                // The rim follows the grid: rebuilt from the shifted bed (sea where it lies under the still sea).
                let rim = grid_rim(&bed, &frame, cells, frame.size, &settings, held.as_ref());
                (Built::Moved(by, Arc::new(strip)), bed, Some(rim))
            }
        };
        let heard = shore_map_from_bed(&bed, cells, &frame, frame.size / cells as f32);
        Some(Grid { frame, bed, rim: rim.map(Arc::new), heard, what, ms: began.elapsed().as_secs_f32() * 1000.0 })
    }
}

/// The work under way, one piece at a time. Dropped with its window: an unfinished task is cancelled.
#[derive(Default)]
pub(crate) struct WindowWork(Option<Job>);

struct Job {
    host: Arc<dyn ShoreHost>,
    task: Task<Option<Grid>>,
}

impl WindowWork {
    pub fn busy(&self) -> bool {
        self.0.is_some()
    }

    pub fn drop_it(&mut self) {
        self.0 = None;
    }

    /// Starts `order`; the grid comes at once when the work is not to run in the background.
    pub fn start(&mut self, order: Order) -> Option<Grid> {
        if !order.settings.window.background {
            self.0 = None;
            return order.build();
        }
        let host = Arc::clone(&order.host);
        let task = AsyncComputeTaskPool::get_or_init(TaskPool::default).spawn(async move { order.build() });
        self.0 = Some(Job { host, task });
        None
    }

    /// The finished work, once. Work for another host than `host` (another level) is thrown away.
    pub fn take(&mut self, host: &Arc<dyn ShoreHost>) -> Option<Grid> {
        let job = self.0.as_mut()?;
        if !Arc::ptr_eq(&job.host, host) {
            self.0 = None;
            return None;
        }
        let done = check_ready(&mut job.task)?;
        self.0 = None;
        done
    }
}

/// The CPU twin of the bed after a grid move (`D2`/`D3`): carried cells shift by `shift`, then the entering strips take
/// the strip fill's bed.
fn shift_bed(old: &[f32], cells: u32, shift: Shift, strip: &StripFill) -> Vec<f32> {
    let n = cells as i32;
    let mut out = vec![0.0f32; (cells * cells) as usize];
    for j in 0..n {
        for i in 0..n {
            let (si, sj) = (i + shift.x, j + shift.y);
            if si >= 0 && sj >= 0 && si < n && sj < n {
                out[(j * n + i) as usize] = old[(sj * n + si) as usize];
            }
        }
    }
    for (rect, vals) in &strip.bed {
        let (w, h) = (rect[2] - rect[0], rect[3] - rect[1]);
        if vals.len() as u32 != w * h {
            continue;
        }
        for rj in 0..h {
            for ri in 0..w {
                out[((rect[1] + rj) * cells + rect[0] + ri) as usize] = vals[(rj * w + ri) as usize];
            }
        }
    }
    out
}
