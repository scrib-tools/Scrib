//! The moving window's CPU work beside the frame (BG-334): a made-up host that takes as long as the test says never holds a frame,
//! the grid carries the same as when the work is done inside the frame, and work nobody needs any more changes nothing.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use bevy::prelude::*;
use sf_level::Level;
use sf_shore::window::{CoastProbe, ShoreHost};
use sf_shore::{LevelCoast, Shift, ShoreFrame, ShoreSetup, StripFill};
use sf_tunables::SetBy;
use sf_tunables_bevy::Tunables;

use crate::render::{ShoreFrameOut, ShoreRuntime};
use crate::render_tests::{COAST_LEVEL, moving_window_app, tick};
use crate::{ShoreCoast, ShoreMeasured};

/// A level's coast whose work waits while the test holds `gate`.
struct Slow {
    level: LevelCoast,
    gate: Arc<Mutex<()>>,
    asked: Arc<AtomicU32>,
}

impl ShoreHost for Slow {
    fn coast(&self) -> &dyn CoastProbe {
        self.level.coast()
    }

    fn setup(&self, frame: &ShoreFrame, cells: u32) -> Option<ShoreSetup> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        drop(self.gate.lock().unwrap());
        self.level.setup(frame, cells)
    }

    fn strips(&self, frame: &ShoreFrame, cells: u32, shift: Shift) -> Option<StripFill> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        drop(self.gate.lock().unwrap());
        self.level.strips(frame, cells, shift)
    }
}

struct Walk {
    app: App,
    cam: Entity,
    asked: Arc<AtomicU32>,
}

impl Walk {
    fn new(gate: &Arc<Mutex<()>>, background: bool) -> Self {
        let (mut app, cam) = moving_window_app();
        let level = LevelCoast::from_level(&Level::parse(COAST_LEVEL).unwrap()).unwrap();
        let asked = Arc::new(AtomicU32::new(0));
        app.insert_resource(ShoreCoast::new(Slow { level, gate: Arc::clone(gate), asked: Arc::clone(&asked) }))
            .insert_resource(ShoreMeasured { measured: 2.0, fastest: 0.0, reads: 1 });
        let mut store = app.world_mut().resource_mut::<Tunables>();
        let id = store.id_of(&sf_shore::tunables::WINDOW_BACKGROUND).unwrap();
        store.write(id, background, SetBy::User).unwrap();
        Self { app, cam, asked }
    }

    fn go(&mut self, x: f32, z: f32) {
        self.app.world_mut().entity_mut(self.cam).insert(GlobalTransform::from_translation(Vec3::new(x, 1.7, z)));
    }

    fn out(&self) -> &ShoreFrameOut {
        self.app.world().resource()
    }

    fn runtime(&self) -> Option<&ShoreRuntime> {
        self.app.world().get_resource()
    }

    /// Frames until `done`.
    fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) {
        let began = Instant::now();
        while !done(self) {
            assert!(began.elapsed() < Duration::from_secs(120), "{what}: never");
            tick(&mut self.app, 0.016);
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// Frames while the host is held at its `n`th piece of work.
    fn frames_while_held(&mut self, _held: &MutexGuard<'_, ()>, n: u32) {
        self.until("the host is asked", |w| w.asked.load(Ordering::SeqCst) == n);
        for _ in 0..20 {
            tick(&mut self.app, 0.016);
        }
        assert_eq!(self.asked.load(Ordering::SeqCst), n, "one piece of work at a time");
    }

    fn live(&mut self) {
        self.until("live", |w| w.out().weight >= 1.0);
    }
}

#[test]
fn the_frames_go_on_while_the_host_works() {
    let gate = Arc::new(Mutex::new(()));
    let mut walk = Walk::new(&gate, true);
    let held = gate.lock().unwrap();
    walk.frames_while_held(&held, 1);
    assert!(walk.runtime().is_none() && walk.out().setup.is_none() && walk.out().weight == 0.0, "nothing to see yet");
    drop(held);
    // Held back until the setup was there: the whole warm-up is still simulated.
    walk.until("engaged", |w| w.runtime().is_some());
    assert_eq!(walk.out().weight, 0.0);
    walk.live();

    let before = walk.out().grid_frame.unwrap();
    let held = gate.lock().unwrap();
    walk.go(0.0, -12.0);
    walk.frames_while_held(&held, 2);
    let out = walk.out();
    assert!(out.shift.is_none() && out.grid_frame == Some(before) && out.plan.is_some() && out.weight == 1.0, "the old grid runs on");
    drop(held);
    walk.until("moved", |w| w.out().shift.is_some());

    // The same as with the work inside the frame.
    let mut beside = Walk::new(&gate, false);
    beside.live();
    beside.go(0.0, -12.0);
    tick(&mut beside.app, 0.016);
    let (a, b) = (walk.out(), beside.out());
    assert_eq!((a.shift.map(|s| (s.x, s.y)), a.grid_frame, a.grid_gen), (b.shift.map(|s| (s.x, s.y)), b.grid_frame, b.grid_gen));
    assert_eq!((&a.strip, &a.rim), (&b.strip, &b.rim));
    assert!(a.strip.is_some() && walk.runtime().unwrap().grid_bed == beside.runtime().unwrap().grid_bed);
    tick(&mut walk.app, 0.016);
    assert!(walk.out().shift.is_none(), "handed over once");
}

#[test]
fn work_for_a_window_that_is_gone_changes_nothing() {
    let gate = Arc::new(Mutex::new(()));
    let mut walk = Walk::new(&gate, true);
    walk.live();
    let held = gate.lock().unwrap();
    walk.go(0.0, -12.0);
    walk.frames_while_held(&held, 2);
    // Far from the coast before the move is ready: the window fades out and frees itself.
    walk.go(500.0, 500.0);
    walk.until("released", |w| w.runtime().is_none());
    drop(held);
    for _ in 0..50 {
        tick(&mut walk.app, 0.016);
        std::thread::sleep(Duration::from_millis(1));
        assert!(walk.runtime().is_none() && walk.out().shift.is_none() && walk.out().setup.is_none());
    }
    // Back at the coast it engages anew, on its own grid.
    walk.go(0.0, 0.0);
    walk.live();
    assert_eq!(walk.runtime().unwrap().grid_gen, 1);
}
