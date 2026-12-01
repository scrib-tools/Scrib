//! The tint provider's step on Bevy's real `ComputeTaskPool` (`physics-tint.md` "Performance", `AN40b`): pooled
//! partial-ragdoll agents (`mw_delirium::tint`) stepped one task each (one agent inline), as `tint::provide` does.
//! Skips (passes) without a Morrowind install. The cap's count test is a measurement:
//! `cargo test -p mw_delirium_bevy --release --test tint_pool -- --ignored --nocapture`.

#![allow(clippy::cast_precision_loss)]

use std::sync::OnceLock;
use std::time::Instant;

use bevy_tasks::{ComputeTaskPool, TaskPool};
use mw_delirium::delirium::prelude::*;
use mw_delirium::sim::{DT, SpawnPose, Spawned, spawn};
use mw_delirium::tint::{TintAgent, TintStep};
use mw_delirium::{Body, Options, character_from_skeleton};
use mw_install::MorrowindInstall;
use sf_vfs::{Vfs, VfsPath};

const HEAD: usize = 12;
const CHEST: usize = 10;
const WARM_UP: usize = 60;
const TIMED: usize = 600;

fn fixture() -> Option<&'static (Body, Spawned)> {
    static F: OnceLock<Option<(Body, Spawned)>> = OnceLock::new();
    F.get_or_init(|| {
        let Ok((install, _)) = MorrowindInstall::detect(None) else {
            eprintln!("no Morrowind install detected; skipping");
            return None;
        };
        let vfs: Vfs = mw_vfs::mount_install(&install, Vfs::builder()).unwrap().vfs;
        let bytes = vfs.read(&VfsPath::new("meshes/base_anim.nif").unwrap()).unwrap();
        let skeleton = mw_anim::rig::skeleton(&mw_nif::load(&bytes).unwrap()).unwrap();
        let body = character_from_skeleton(&skeleton, &Options::default()).unwrap();
        let bind = spawn(&body, SpawnPose::Bind, None);
        Some((body, bind))
    })
    .as_ref()
}

fn pool() -> &'static ComputeTaskPool {
    ComputeTaskPool::get_or_init(TaskPool::new)
}

/// One provider tick: every agent follows `target` at `strength` and steps, one task each (one agent inline).
fn tick(agents: &mut [TintAgent], target: &[Transform], strength: f32, inline_one: bool) -> Vec<Option<TintStep>> {
    for a in agents.iter_mut() {
        a.follow(target);
        a.set_strength(strength);
    }
    if agents.len() == 1 && inline_one {
        return vec![agents[0].step(DT)];
    }
    pool().scope(|s| {
        for a in agents.iter_mut() {
            s.spawn(async move { a.step(DT) });
        }
    })
}

#[test]
fn four_tints_as_tasks_on_the_real_pool() {
    let Some((body, bind)) = fixture() else { return };
    let mut agents: Vec<TintAgent> = (0..4).map(|i| TintAgent::new(body, 0.1 * i as f32)).collect();
    for (i, a) in agents.iter_mut().enumerate() {
        a.start(&bind.frames, None, false);
        let at = a.frames()[CHEST].translation;
        assert_eq!(a.hit(CHEST, at, Vec3::Y * (10.0 + 6.0 * i as f32)), None);
    }
    for t in 0..150 {
        let strength = if t < 30 { 0.4 } else { 1.0 };
        assert!(tick(&mut agents, &bind.frames, strength, true).iter().all(Option::is_none), "tick {t}");
    }
    for a in &agents {
        let f = a.frames();
        assert!(f.iter().all(|p| p.translation.is_finite() && p.translation.z > -0.1), "no NaN, nothing through the floor");
        assert!((f[0].translation.z - bind.frames[0].translation.z).abs() < 0.02, "pelvis at standing height");
        assert!(f[HEAD].translation.z > 0.9 * bind.frames[HEAD].translation.z, "stands again after the blow");
    }
}

#[test]
#[ignore = "measurement: the cap's count test, provider step ms per tick at N = 1-8 on Bevy's ComputeTaskPool"]
fn tint_cap_count() {
    let Some((body, bind)) = fixture() else { return };
    println!("tint pool: {} compute threads, {WARM_UP} warm-up + {TIMED} timed ticks, strength 0.5, a 20 N s chest blow at tick 10", pool().thread_num());
    for n in 1..=8usize {
        let modes: &[bool] = if n == 1 { &[true, false] } else { &[false] };
        for &inline_one in modes {
            let mut agents: Vec<TintAgent> = (0..n).map(|i| TintAgent::new(body, 0.1 * i as f32)).collect();
            for a in &mut agents {
                a.start(&bind.frames, None, false);
            }
            let mut ms = Vec::with_capacity(TIMED);
            let mut failed = 0;
            for t in 0..(WARM_UP + TIMED) {
                if t == 10 {
                    for a in &mut agents {
                        let at = a.frames()[CHEST].translation;
                        let _ = a.hit(CHEST, at, Vec3::Y * 20.0);
                    }
                }
                let t0 = Instant::now();
                failed += tick(&mut agents, &bind.frames, 0.5, inline_one).iter().filter(|e| e.is_some()).count();
                if t >= WARM_UP {
                    ms.push(t0.elapsed().as_secs_f64() * 1e3);
                }
            }
            ms.sort_by(f64::total_cmp);
            let (med, p99) = (ms[ms.len() / 2], ms[ms.len() * 99 / 100]);
            let how = if n == 1 && inline_one { "inline" } else { "tasks" };
            let verdict = if med <= 2.0 && p99 <= 2.7 { "inside 2.0 / 2.7" } else { "OVER 2.0 / 2.7" };
            println!("tint cap count N = {n} ({how}): {med:.3} ms median, {p99:.3} p99, events {failed} ({verdict})");
        }
    }
}
