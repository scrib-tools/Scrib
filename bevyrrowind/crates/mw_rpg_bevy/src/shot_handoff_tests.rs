//! The arrow drawn in the air becomes the one that lies there: the bow of [`crate::shot_tests`] in the streamed place of
//! [`super`], a wall across it. One `update` is one frame and one fixed tick. What it looks like nobody has judged here.

use bevy_transform::components::Transform;
use sf_physics_bevy::ItemPivot;
use sf_shots_bevy::look::HeldLooks;
use sf_tunables_bevy::{SetBy, SetTunable};
use sf_world_bevy::big_space::prelude::CellCoord;
use sf_world_bevy::from_grid;

use super::*;
use crate::cast::bolt_look_tests::drawable;
use crate::shot_look::ArrowLook;
use crate::shot_tests::{Rig, Yard, sounds};

const WALL_M: f32 = 20.0;

/// A bow and its arrow, in the air.
struct Range {
    rig: Rig,
    open: Arc<AtomicBool>,
}

impl Drop for Range {
    fn drop(&mut self) {
        self.open.store(true, Ordering::Relaxed);
    }
}

/// What is seen after a frame.
#[derive(Debug)]
struct Frame {
    looks: Vec<(WorldPos, Vec3)>,
    items: usize,
}

impl Range {
    /// An arrow in the air towards the wall, whose model cannot be measured before `open`. `streamed`: items appear in the world.
    fn shot(streamed: bool, body: bool, set: &[(&str, &str)]) -> Self {
        let mut open = Arc::default();
        let mut rig = Rig::with(true, "blunt_twig", |app, _| {
            drawable(app, &[], &ws());
            sounds::add(app);
            if streamed {
                app.add_plugins(MeshPlugin);
                open = stream(app, body);
            } else {
                app.insert_resource(PhysicsBodySource { loader: Arc::new(|_: &str| Some(stick_shape())), items: Arc::new(Items), supports: None })
                    .insert_resource(ActiveWorldspace(Some(ws())))
                    .init_resource::<WorldOverlay>();
            }
            app.insert_resource(Yard(Some(WALL_M)));
        });
        let target = rig.target;
        rig.app.world_mut().despawn(target);
        let mut range = Self { rig, open };
        for (name, value) in set {
            range.set(name, value);
        }
        if streamed {
            range.until("the place is loaded", |r| {
                let world = r.rig.app.world_mut();
                world.query::<&Drawn>().iter(world).any(|d| d.0 == POST)
            });
        }
        sounds::save(&mut range.rig.app, &[sounds::BY_TYPE]);
        range.open.store(false, Ordering::Relaxed);
        range.rig.draw(90);
        assert_eq!((range.rig.flying(), range.frame().looks.len()), (1, 1));
        range
    }

    fn set(&mut self, name: &str, value: &str) {
        self.rig.app.world_mut().write_message(SetTunable::new(format!("combat.ranged.{name}"), value, SetBy::Console));
    }

    fn until(&mut self, what: &str, done: impl Fn(&mut Self) -> bool) {
        for _ in 0..5_000 {
            if done(self) {
                return;
            }
            self.rig.ticks(1);
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("never: {what}");
    }

    /// Frames until the wall has stopped it.
    fn end(&mut self) {
        self.until("it ends", |r| r.rig.flying() == 0);
    }

    fn frame(&mut self) -> Frame {
        let world = self.rig.app.world_mut();
        let looks = world.query_filtered::<(&CellCoord, &Transform), With<ArrowLook>>();
        let looks = { looks }.iter(world).map(|(cell, t)| (from_grid(cell, t), t.rotation * Vec3::NEG_Z)).collect();
        Frame { looks, items: world.query::<&ItemPivot>().iter(world).count() }
    }

    fn waiting(&self) -> usize {
        self.rig.app.world().resource::<StoppedShots>().queue.len()
    }

    fn held(&self) -> usize {
        self.rig.app.world().resource::<HeldLooks>().len()
    }

    fn lying(&self) -> Vec<(PlacementId, WorldTransform)> {
        let overlay = self.rig.app.world().resource::<WorldOverlay>().0.read().unwrap();
        marks(&overlay).map(|(_, id)| (id, overlay.placed(id).unwrap().1.transform)).collect()
    }
}

/// It waits where it was last drawn, then lies as the item will, and goes in the frame after the item came.
#[test]
fn there_is_always_an_arrow_or_the_item() {
    for wait in [0, 30] {
        let mut range = Range::shot(true, true, &[]);
        range.open.store(wait == 0, Ordering::Relaxed);
        range.end();
        let stopped = range.frame();
        for _ in 0..wait {
            range.rig.ticks(1);
            let now = range.frame();
            assert_eq!((now.looks.len(), now.items, range.waiting(), range.held()), (1, 0, 1, 1));
            // The frame it ended in still drew the tick before.
            let moved = now.looks[0].0.delta_f32(stopped.looks[0].0).length();
            assert!(moved < 1e-3, "{now:?} after {stopped:?}");
        }
        range.open.store(true, Ordering::Relaxed);
        // The model can be measured before the tick that asked is over: then the item came in the frame the flight ended in.
        let (mut last, mut both, mut after) = (None, 0, 0);
        let mut now = stopped;
        for frame in 0..5_000 {
            assert!(now.looks.len() + now.items > 0, "a gap in frame {frame}");
            assert!(now.looks.len() <= 1 && now.items <= 1);
            both += usize::from(now.looks.len() + now.items == 2);
            last = now.looks.first().copied().or(last);
            // As long again as an item could be late.
            after += usize::from(now.looks.is_empty());
            if after > 150 {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
            range.rig.ticks(1);
            now = range.frame();
        }
        assert_eq!((range.frame().looks.len(), range.frame().items, both), (0, 1, 1), "one frame of both");
        let [(_, lies)] = range.lying()[..] else { panic!("one of it") };
        let (at, dir) = last.unwrap();
        assert!(at.delta_f32(lies.pos).length() < 1e-3, "{at:?} is not {:?}", lies.pos);
        assert!(dir.distance(lies.rotation * Vec3::NEG_Z) < 1e-3);
        assert_eq!((range.waiting(), range.held()), (0, 0));
    }
}

/// Whatever ends the wait, the look goes on that tick, and nothing is left of either.
#[test]
fn what_leaves_nothing_takes_its_look_along() {
    type Ends<'a> = (&'a str, bool, &'a dyn Fn(&mut Range));
    let ends: [Ends; 5] = [
        ("no body", false, &|r| r.open.store(true, Ordering::Relaxed)),
        ("a clear", true, &|r| _ = r.rig.app.world_mut().write_message(ClearProjectiles)),
        ("the switch", true, &|r| r.set("stick.enabled", "false")),
        ("shots off", true, &|r| r.set("enabled", "false")),
        ("none may lie", true, &|r| r.set("stick.max", "0")),
    ];
    for (what, body, end) in ends {
        let mut range = Range::shot(true, body, &[]);
        range.end();
        range.rig.ticks(5);
        assert_eq!((range.frame().looks.len(), range.waiting(), range.held()), (1, 1, 1), "{what}");
        end(&mut range);
        range.until(what, |r| {
            let (now, waiting) = (r.frame(), r.waiting());
            assert_eq!((now.looks.len(), r.held(), now.items), (waiting, waiting, 0), "{what}: with the shot, not after it");
            waiting == 0
        });
        range.open.store(true, Ordering::Relaxed);
        range.rig.ticks(20);
        assert_eq!((range.frame().items, range.lying().len()), (0, 0), "{what}");
    }
}

/// Where no item comes, the look lies there for `handoff_s` and no longer; a clear or a taken item ends it before that.
#[test]
fn a_look_whose_item_does_not_come_goes_in_time() {
    let frames = |set: &[(&str, &str)], then: &dyn Fn(&mut Range)| {
        let mut range = Range::shot(false, true, set);
        range.end();
        // The model is measured on another thread.
        range.until("it is placed", |r| r.waiting() == 0);
        let placed = range.frame().looks;
        let [(_, lies)] = range.lying()[..] else { panic!("one of it") };
        assert!(placed.iter().all(|(at, _)| at.delta_f32(lies.pos).length() < 1e-3), "{placed:?} is not {:?}", lies.pos);
        then(&mut range);
        let mut n = placed.len();
        while !range.frame().looks.is_empty() {
            range.rig.ticks(1);
            n += range.frame().looks.len();
            assert!(n < 1000);
        }
        assert_eq!((range.held(), range.frame().items), (0, 0));
        n
    };
    assert_eq!(frames(&[], &|_| {}), 120, "the declared 2 s");
    assert_eq!(frames(&[("stick.handoff_s", "0.5")], &|_| {}), 30);
    assert_eq!(frames(&[("stick.handoff_s", "0")], &|_| {}), 0);
    assert_eq!(frames(&[], &|r| _ = r.rig.app.world_mut().write_message(ClearProjectiles)), 1);
    let taken = |r: &mut Range| {
        let (id, _) = r.lying()[0];
        assert_ne!(remove_broken(r.rig.app.world_mut(), id), crate::breakable::Removal::Gone);
    };
    assert_eq!(frames(&[], &taken), 1);
}

/// Without a hand-over the look goes on the tick its flight does, however long the item takes.
#[test]
fn at_zero_the_look_goes_at_once() {
    let mut range = Range::shot(true, true, &[("stick.handoff_s", "0")]);
    range.end();
    assert_eq!((range.frame().looks.len(), range.waiting(), range.held()), (0, 1, 0));
}

/// The loop is the flight's, not the look's: it ends with the one while the other stays for the item.
#[test]
fn a_held_look_is_silent() {
    let mut range = Range::shot(true, true, &[]);
    assert_eq!(sounds::loops(&mut range.rig.app), 1);
    range.end();
    assert_eq!((range.frame().looks.len(), range.held(), sounds::loops(&mut range.rig.app)), (1, 1, 0));
}
