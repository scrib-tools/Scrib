//! What the owner's ANIM-22 check asks is there to see (CONTRIBUTING "A check is proven reachable first"), over the real install
//! and the last bake (skips without them): the level in the game's own plugins (`live.rs`), its NPCs turning by their steps,
//! the key pressed through the kit.

use std::collections::{BTreeMap, BTreeSet};

use mw_graphs::build::{LOCOMOTION, gaits};
use sf_anim_bevy::Animator;
use sf_controller::wrap_angle;
use sf_controller_bevy::Mover;

use super::live::{HZ, LiveLevel};

const LEVEL: &str = "turns";
/// Longer than any NPC's round of steps (the longest is 12 s and the time its walker takes to settle).
const ROUND_S: u32 = 20;

/// Per NPC, the turn states its body plays in a round and the largest angle it was asked to turn by.
fn round(level: &mut LiveLevel) -> BTreeMap<String, (BTreeSet<String>, f32)> {
    let who = level.awake();
    let mut out: BTreeMap<String, (BTreeSet<String>, f32)> = BTreeMap::new();
    for _ in 0..ROUND_S * HZ {
        level.app.update();
        for (name, e) in &who {
            let world = level.app.world();
            let mover = world.get::<Mover>(*e).expect("a mover");
            let a = world.get::<Animator>(mover.animator.expect("a body")).expect("a dressed body");
            let node = a.asset.graph.node(LOCOMOTION).expect("the machine");
            let state = a.asset.graph.state_names(node)[a.instance.current_state(node).expect("a state")];
            let seen = out.entry(name.clone()).or_default();
            if gaits::TURNS.iter().any(|(t, _)| *t == state) {
                seen.0.insert(state.to_owned());
            }
            seen.1 = seen.1.max(wrap_angle(mover.loco.motion.facing_goal - mover.loco.motion.yaw).abs().to_degrees());
        }
    }
    out
}

/// Every NPC plays the clips of its own angles, both ways; every wired clip plays; with the toggle off they turn as far and
/// none plays; on again they do.
#[test]
fn every_turn_clip_plays_in_the_scene_and_none_with_the_toggle_off() {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[]) else { return };
    let set = |names: &[&str]| names.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>();
    let (quarter, half) = (set(&["turn_left_90", "turn_right_90"]), set(&["turn_left_180", "turn_right_180"]));
    let on = [("quarter", &quarter, 90.0), ("half", &half, 175.0), ("third", &quarter, 120.0), ("wide", &half, 140.0), ("small", &quarter, 70.0)];
    // The first steps start wherever the bodies came in.
    round(&mut level);
    for clips in [true, false, true] {
        let seen = round(&mut level);
        println!("turn clips {clips}: {seen:?}");
        for (who, expect, deg) in on {
            let (played, asked) = &seen[who];
            assert!((asked - deg).abs() < 12.0, "{who} is asked for {deg} degrees: {asked}");
            if clips {
                assert_eq!(played, expect, "{who}");
            } else {
                assert!(played.is_empty(), "{who} plays {played:?} with the clips off");
            }
        }
        let said = level.press("clips");
        assert!(said.contains(if clips { "ON -> OFF" } else { "OFF -> ON" }), "the toast names the arm: {said}");
    }
}

/// One control, on Alt+5: the clips' own switch.
#[test]
fn the_kit_is_the_one_toggle() {
    use sf_scenekit_bevy::sf_scenekit::Row;
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the level has a kit");
    let rows: Vec<&Row> = kit.rows().collect();
    assert!(matches!(rows[..], [Row::Toggle { .. }]), "{rows:?}");
    assert_eq!(kit.quick_keys().iter().map(|(k, r)| (k.digit(), r.id())).collect::<Vec<_>>(), [(5, "clips")]);
}
