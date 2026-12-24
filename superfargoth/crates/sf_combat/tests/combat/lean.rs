//! Blows that go where the target is, or where the fighter looks (`sf_combat::lean`; BG-456, BG-434), on the made-up
//! sword: its blade crosses level at [`BLADE_Y`], from 0.3 to 1.3 m ahead.

use super::*;
use sf_combat::{LeanDef, LeanRules};

const DEF: LeanDef = LeanDef { pivot: 0.68, down: 55.0, up: 25.0, sink: 0.1, seek: 2.4, cone: 50.0 };
/// `combat.lean.rate_deg_s`, rad/s.
const RATE: f32 = 240.0 / 180.0 * std::f32::consts::PI;

/// A fighter that leans, and somebody `dist` m ahead whose feet are `up` m over its own.
fn pair(up: f32, dist: f32) -> World {
    pair_with(&sheet(), up, dist)
}

fn pair_with(sheet: &CompiledSheet, up: f32, dist: f32) -> World {
    let mut sheet = sheet.clone();
    sheet.lean = Some(DEF);
    let mut w = World::with_sheet(Box::new(StandardRules::default()), &sheet);
    w.spawn(Vec3::ZERO, 0.0);
    w.spawn(Vec3::new(0.0, up, dist), std::f32::consts::PI);
    w.settle();
    w.lean = LeanRules { rate: RATE, to_target: true, by_view: false };
    w
}

/// One light blow; `each` gets the world, the ticks since the press and the commands of both before every tick.
fn blow(w: &mut World, mut each: impl FnMut(&mut World, u32, &mut [Command; 2])) -> bool {
    for t in 0..70 {
        let mut cmds = [if t == 0 { press(ActionClass::Light) } else { Command::default() }, Command::default()];
        each(w, t, &mut cmds);
        w.run(&cmds);
    }
    !w.landings().is_empty()
}

/// The first tick of `light1`'s hit window (0.18 s).
const OPENS: u32 = 10;

/// Two bodies as wide as [`World::spawn`]'s movers do not go into each other: the second stops at the first.
fn stop_at_touch(w: &mut World) {
    let (a, b) = (w.actors[0].body.pos, w.actors[1].body.pos);
    let to = (b - a).with_y(0.0);
    if to.length() < 0.8 {
        w.actors[1].body.pos = a + to.normalize_or(Vec3::Z) * 0.8 + Vec3::Y * (b.y - a.y);
    }
}

/// A foe of the same size who runs in on level ground, from any side of ahead and at any moment of the swing, is met upright:
/// it comes as near as the two bodies let it, never into the one who strikes.
#[test]
fn a_runner_on_level_ground_causes_no_lean() {
    for dist in [0.8, 1.0, 1.5, 2.0, 2.5, 3.0] {
        for side in [-0.4_f32, 0.0, 0.4] {
            for from in [0, 4, 8] {
                let mut w = pair(0.0, dist);
                w.actors[1].body = Body::at(Quat::from_rotation_y(side) * Vec3::Z * dist, side + std::f32::consts::PI);
                w.settle();
                let mut most = 0.0_f32;
                let toward = Quat::from_rotation_y(side) * Vec3::NEG_Z;
                blow(&mut w, |w, t, cmds| {
                    stop_at_touch(w);
                    // The stick's up is +Z (`runs in` below).
                    cmds[1].stick = if t >= from { Vec2::new(toward.x, toward.z) } else { Vec2::ZERO };
                    most = most.max(w.actors[0].fight.lean.want.abs());
                });
                let near = (w.actors[1].body.pos - w.actors[0].body.pos).length();
                assert!(near < 0.9, "it ran in: {near} m, from {dist} m, {side} rad beside");
                assert!(most.to_degrees() < 0.1, "{dist} m away, {side} rad beside, from tick {from}: {} degrees", most.to_degrees());
            }
        }
    }
}

/// A body `top` m high, a bare capsule.
fn low(top: f32) -> HurtShape {
    HurtShape { head: Vec3::Y * 0.2, head_radius: 0.05, ..HurtShape::from_capsule(0.25, top) }
}

/// A blade that only just touches upright is no sure hit: the swing leans into the body, so that a head 3 cm lower as the
/// window opens is still struck.
#[test]
fn a_graze_is_not_taken_for_a_hit() {
    let under = BLADE_Y - sheet().weapon.radius;
    let mut w = pair(0.0, 0.9);
    w.actors[1].fighter.hurt = low(under + 0.005);
    let hit = blow(&mut w, |w, t, _| {
        if t == OPENS {
            w.actors[1].fighter.hurt = low(under - 0.025);
        }
    });
    assert!(hit, "{:?}", w.whiffs);
    // The same upright.
    let mut w = pair(0.0, 0.9);
    w.lean.to_target = false;
    w.actors[1].fighter.hurt = low(under + 0.005);
    assert!(blow(&mut w, |_, _, _| ()), "the graze lands on a body that stands still");
}

/// Somebody lower who runs in, walks off or past as the blow comes is struck where they are by then.
#[test]
fn a_low_target_that_moves_is_struck_where_it_will_be() {
    let mut missed = Vec::new();
    for up in [-0.4, -0.6, -0.75, -0.9, -1.1] {
        for dist in [0.8, 1.0, 1.2, 1.4] {
            // Off is as far as the blade reaches: at a walk, from near.
            for (stick, how) in [(Vec2::ZERO, "stands"), (-Vec2::Y, "runs in"), (Vec2::Y * 0.3, "walks off"), (Vec2::X, "runs past")] {
                if how != "stands" && how != "runs in" && dist > 1.0 {
                    continue;
                }
                let mut w = pair(up, dist);
                let hit = blow(&mut w, |w, t, cmds| {
                    stop_at_touch(w);
                    cmds[1].stick = if t >= 4 { stick } else { Vec2::ZERO };
                });
                if !hit {
                    missed.push(format!("{how}, {up} m up, {dist} m away: {:?}", w.whiffs));
                }
            }
        }
    }
    assert!(missed.is_empty(), "{} missed: {missed:#?}", missed.len());
}

/// Nobody chosen: the swing leans to the one it is fought by, not to the bystander who stands nearer.
#[test]
fn a_swing_leans_to_a_foe_before_a_nearer_bystander() {
    let mut w = pair(-0.75, 1.1);
    let by = w.spawn(Vec3::new(-0.45, 0.75, 0.6), 0.0);
    w.actors[by].fighter.hostile = false;
    let foe = w.actors[1].fighter.id;
    blow(&mut w, |_, _, _| ());
    assert!(w.landings().iter().any(|l| l.2 == foe), "{:?} {:?}", w.log, w.whiffs);
}

/// The step-in runs on through the window: where the fighter stands by then counts, not where its blade just reaches.
#[test]
fn a_low_target_is_struck_out_of_the_step_in() {
    for up in [-0.5, -0.75, -0.9, 0.5] {
        for dist in [1.0, 1.2, 1.4, 1.5, 1.6, 1.7, 1.8] {
            let text = SHEET.replacen("NoTurn(0.15, 0.32)", "NoTurn(0.15, 0.32), Step(0.4, 1.2, 45.0, 0.08, 0.32)", 1);
            let sheet = load(&text, &clip_len).expect("loads");
            let mut w = pair_with(&sheet, up, dist);
            w.actors[0].soft_aim = true;
            let hit = blow(&mut w, |_, _, _| ());
            assert!(hit, "{up} m up, {dist} m away: {:?}", w.whiffs);
        }
    }
}

/// A pair whose attacker's swings go where the command points them, with the solver for the rest off.
fn pointing(up: f32, dist: f32) -> World {
    let mut w = pair(up, dist);
    w.lean = LeanRules { rate: RATE, to_target: false, by_view: true };
    w
}

fn pointed(up: f32, pitch: Option<f32>) -> bool {
    let mut w = pointing(up, 0.9);
    blow(&mut w, |_, _, cmds| cmds[0].swing_pitch = pitch.map(f32::to_radians))
}

/// A blow goes up and down with the look, on whoever stands there, and nowhere else.
#[test]
fn a_blow_goes_where_its_command_points() {
    let short = |w: &mut World| w.actors[1].fighter.hurt = low(0.5);
    assert_eq!([Some(-40.0), Some(-20.0), Some(0.0), Some(20.0), None].map(|p| pointed(-0.75, p)), [true, true, false, false, false], "0.75 m lower");
    assert_eq!([-45.0, 0.0].map(|p: f32| {
        let mut w = pointing(0.0, 0.9);
        short(&mut w);
        blow(&mut w, |_, _, cmds| cmds[0].swing_pitch = Some(p.to_radians()))
    }), [true, false], "something small on the ground");
    // Feet above the level blade.
    assert_eq!([Some(20.0), Some(0.0), Some(-20.0)].map(|p| pointed(1.35, p)), [true, false, false], "1.35 m higher");
    // The same size on level ground: looked at anywhere from the head to the knees.
    for pitch in [15.0, 0.0, -23.0, -45.0] {
        assert!(pointed(0.0, Some(pitch)), "level, {pitch} degrees");
    }
}

/// The pitch is read as the blow goes, not held from the window's start: looked down only after it opened, it still goes down.
#[test]
fn a_blow_follows_the_look_through_its_window() {
    // The thrust's window is half a second long.
    let mut w = pointing(-0.75, 0.9);
    let hit = blow(&mut w, |_, t, cmds| {
        cmds[0].buttons = if t == 0 { press(ActionClass::Heavy).buttons } else { Command::default().buttons };
        cmds[0].swing_pitch = Some(if t < 14 { 0.0 } else { -0.6 });
    });
    assert!(hit, "{:?}", w.whiffs);
    assert!(w.landings()[0].0.0 > 14, "after the look went down");
}

/// Whoever the command does not point fights as before, whatever it says about facing the view: nobody's blow differs by
/// how it is looked at.
#[test]
fn without_a_pitch_nothing_changes() {
    let run = |by_view: bool, face_view: bool, pitch: f32| {
        let mut w = pair(-0.75, 1.0);
        w.lean.by_view = by_view;
        blow(&mut w, |_, _, cmds| {
            cmds[0].face_view = face_view;
            cmds[0].view.pitch = pitch;
        });
        (w.landings(), w.actors[0].fight.clone(), w.actors[0].body)
    };
    let plain = run(false, false, 0.0);
    assert_eq!(plain.0.len(), 1);
    for other in [run(true, false, 0.0), run(true, true, 0.0), run(true, true, -0.7)] {
        assert_eq!(other, plain);
    }
}

/// The switch off: the pitch in the command is not read; the swing finds its target if it may, else goes level.
#[test]
fn a_pitch_counts_only_with_its_switch() {
    let run = |to_target: bool| {
        let mut w = pair(-0.75, 0.9);
        w.lean = LeanRules { rate: RATE, to_target, by_view: false };
        blow(&mut w, |_, _, cmds| cmds[0].swing_pitch = Some(0.3))
    };
    assert_eq!((run(true), run(false)), (true, false));
}
