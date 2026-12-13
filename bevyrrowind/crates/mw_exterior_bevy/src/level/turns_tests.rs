//! What the owner's ANIM-22 check asks is there to see (CONTRIBUTING "A check is proven reachable first"), over the real install
//! and the last bake (skips without them): the level in the game's own plugins (`live.rs`), its NPCs turning by their steps,
//! the key pressed through the kit.

use std::collections::{BTreeMap, BTreeSet};

use mw_graphs::names::{LOCOMOTION, gaits};
use sf_anim_bevy::Animator;
use sf_controller::wrap_angle;
use sf_controller_bevy::Mover;

use super::live::{HZ, LiveLevel};

const LEVEL: &str = "turns";
/// Longer than any NPC's round of steps (the longest is 12 s and the time its walker takes to settle).
const ROUND_S: u32 = 20;

/// Per NPC, the turn states its body plays in `frames` and the largest angle it was asked to turn by.
fn watch(level: &mut LiveLevel, frames: u32) -> BTreeMap<String, (BTreeSet<String>, f32)> {
    let who = level.awake();
    let mut out: BTreeMap<String, (BTreeSet<String>, f32)> = BTreeMap::new();
    for _ in 0..frames {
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

fn round(level: &mut LiveLevel) -> BTreeMap<String, (BTreeSet<String>, f32)> {
    watch(level, ROUND_S * HZ)
}

/// What one round of the scene must show: every NPC asked for its own angle and, with the clips on, playing the clips of its
/// own angles both ways (every wired clip plays); with the toggle off, turning as far and playing none.
fn assert_round(level: &mut LiveLevel, clips: bool) {
    let set = |names: &[&str]| names.iter().map(|s| (*s).to_owned()).collect::<BTreeSet<_>>();
    let (quarter, half) = (set(&["turn_left_90", "turn_right_90"]), set(&["turn_left_180", "turn_right_180"]));
    let on = [("quarter", &quarter, 90.0), ("half", &half, 175.0), ("third", &quarter, 120.0), ("wide", &half, 140.0), ("small", &quarter, 70.0)];
    let seen = round(level);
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
}

/// The key flips the clips; the toast names the arm it left.
fn press_clips(level: &mut LiveLevel, clips: bool) {
    let said = level.press("clips");
    assert!(said.contains(if clips { "ON -> OFF" } else { "OFF -> ON" }), "the toast names the arm: {said}");
}

/// Every NPC plays the clips of its own angles, both ways; every wired clip plays. (One test per arm: each opens the level and
/// lets the first steps, which start wherever the bodies came in, go by.)
#[test]
fn every_turn_clip_plays_in_the_scene() {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[]) else { return };
    round(&mut level);
    assert_round(&mut level, true);
    press_clips(&mut level, true);
}

/// With the toggle off they turn as far and none plays.
#[test]
fn no_turn_clip_plays_with_the_toggle_off() {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[]) else { return };
    round(&mut level);
    press_clips(&mut level, true);
    assert_round(&mut level, false);
    press_clips(&mut level, false);
}

/// On again they do.
#[test]
fn every_turn_clip_plays_again_with_the_toggle_back_on() {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[]) else { return };
    round(&mut level);
    press_clips(&mut level, true);
    press_clips(&mut level, false);
    assert_round(&mut level, true);
    press_clips(&mut level, true);
}

/// BG-254: the key pressed in the middle of `who`'s half turn. What is left of it plays no 90; how far a turn is when the key
/// comes depends on how long the level took to load, so the tests above met it only on a busy machine.
fn the_clips_switched_on_in_the_middle_of_a_half_turn_play_no_quarter(who: &str) {
    let Some(mut level) = LiveLevel::open(LEVEL, "row", &[]) else { return };
    round(&mut level);
    for frames in (0..24).step_by(4) {
        assert!(level.press("clips").contains("ON -> OFF"));
        let npc = level.awake()[who];
        let left = |level: &LiveLevel| {
            let motion = &level.app.world().get::<Mover>(npc).expect("a mover").loco.motion;
            wrap_angle(motion.facing_goal - motion.yaw).abs()
        };
        // To the end of a turn under way, then to the next one's first frame.
        while left(&level) > 0.01 {
            level.app.update();
        }
        let waited = (0..10 * HZ).take_while(|_| {
            level.app.update();
            left(&level) < 1.0
        });
        assert!(waited.count() < 10 * HZ as usize, "{who} turns again");
        watch(&mut level, frames);
        let said = sf_scenekit_bevy::press(level.app.world_mut(), "clips", None).expect("the toggle");
        assert!(said.contains("OFF -> ON"), "{said}");
        let (played, _) = &watch(&mut level, 2 * HZ)[who];
        assert!(played.iter().all(|s| s.ends_with("_180")), "{who}, {frames} frames into its turn: {played:?}");
    }
}

#[test]
fn the_clips_switched_on_in_the_middle_of_the_half_npcs_turn_play_no_quarter() {
    the_clips_switched_on_in_the_middle_of_a_half_turn_play_no_quarter("half");
}

#[test]
fn the_clips_switched_on_in_the_middle_of_the_wide_npcs_turn_play_no_quarter() {
    the_clips_switched_on_in_the_middle_of_a_half_turn_play_no_quarter("wide");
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
