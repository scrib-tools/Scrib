//! Blows that go where the target is, or where the fighter looks (`sf_combat::lean`; BG-456, BG-434), on the made-up
//! sword: its blade crosses level at [`BLADE_Y`], from 0.3 to 1.3 m ahead.

use super::*;
use sf_combat::LeanDef;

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
    w.lean_rate = RATE;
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
    w.lean_rate = 0.0;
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
                if !blow(&mut w, |_, t, cmds| cmds[1].stick = if t >= 4 { stick } else { Vec2::ZERO }) {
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
