//! What the owner's ANIM-24 check asks is there to see (CONTRIBUTING "A check is proven reachable first"). The files alone: the
//! people's ways, stops and speeds, and the panel's rows. Over the real install and the last bake (skips without them): every
//! NPC settles by steps, and by none with the switch off.

use std::collections::BTreeMap;

use sf_anim_bevy::Animator;
use sf_controller_bevy::Mover;
use sf_level::Step;
use sf_scenekit_bevy::sf_scenekit::Row;

use super::live::{HZ, LiveLevel};

const LEVEL: &str = "steps";

#[test]
fn four_people_walk_and_stop_by_the_file() {
    let (_, level) = crate::level::find(LEVEL).expect("the level");
    assert_eq!(level.actors.len(), 4);
    let mut speeds = Vec::new();
    for a in &level.actors {
        let mut at = &a.spawn;
        let steps = a.steps.as_deref().expect("steps");
        assert!(steps.len() >= 2, "{} goes there and back", a.spawn);
        for s in steps {
            let Step::Walk { to, speed, wait, .. } = s else { panic!("{}: {s:?}", a.spawn) };
            let place = |n: &str| level.spawns.iter().find(|p| p.name == n).unwrap_or_else(|| panic!("no spawn {n}")).at;
            let way = place(at).distance(place(to));
            // Far enough to be at speed, and a stop long enough for both feet's steps.
            assert!(way > 1.2 && *wait > 1.5, "{} to {to}: {way} m, {wait} s", a.spawn);
            speeds.push(*speed);
            at = to;
        }
        assert_eq!(at, &a.spawn, "a round ends where it began");
    }
    speeds.sort_by(f32::total_cmp);
    speeds.dedup();
    assert_eq!(speeds.len(), 4, "{speeds:?}");
}

#[test]
fn the_panel_has_the_switch_and_its_sliders_and_no_key() {
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the level has a kit");
    let rows: Vec<&str> = kit.rows().map(Row::id).collect();
    assert_eq!(rows, ["steps", "time", "height", "near", "start", "parts", "fit"]);
    assert!(kit.quick_keys().is_empty());
}

/// Per NPC the settle steps begun in one round of everybody's ways.
fn round(level: &mut LiveLevel) -> BTreeMap<String, u32> {
    let who = level.awake();
    let mut out = BTreeMap::new();
    for _ in 0..20 * HZ {
        level.app.update();
        for (name, e) in &who {
            let world = level.app.world();
            let body = world.get::<Mover>(*e).expect("a mover").animator.expect("a body");
            let a = world.get::<Animator>(body).expect("a dressed body");
            *out.entry(name.clone()).or_default() += if a.posed() { a.output.feet.stepped } else { 0 };
        }
    }
    out
}

#[test]
fn everybody_settles_by_steps_and_by_none_with_the_switch_off() {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[("anim.steps.on", "true")]) else { return };
    let on = round(&mut level);
    println!("steps begun: {on:?}");
    assert!(on.len() == 4 && on.values().all(|&n| n >= 2), "{on:?}");
    let said = level.press("steps");
    assert!(said.contains("ON -> OFF"), "{said}");
    round(&mut level);
    let off = round(&mut level);
    assert!(off.values().all(|&n| n == 0), "{off:?}");
}
