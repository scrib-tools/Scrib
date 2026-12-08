//! `FootPlacement` `hold` (a plant outlives a state switch, BG-253) and `clip_yaw` (a turn clip scaled to another angle):
//! planted feet stay where they stand, heading included.

use super::*;

const DT: f32 = 1.0 / 60.0;
const FLAT: [Option<GroundSample>; 2] = [Some(GroundSample { point: Vec3::ZERO, normal: Vec3::Y }); 2];

/// Standing still, both feet planted, the left leg out to the side by `spread` and turned by `yaw` (radians).
fn stand(s: &Skeleton, name: &str, spread: f32, yaw: f32) -> Clip {
    let src = SourceClip {
        name: name.into(),
        duration: 1.0,
        tracks: vec![rot(1.0, "thigh_l", move |_| Quat::from_rotation_z(spread) * Quat::from_rotation_y(yaw))],
        curves: ["contact.foot_l", "contact.foot_r"].map(|n| SourceCurve { name: n.into(), curve: sampled(1.0, |_| 1.0) }).into(),
        ..SourceClip::default()
    };
    cook_clip(s, &src, &rules(true, RootMotionMode::Ignore), &CookSettings::default()).unwrap()
}

/// Two stances switched by `to`, 0.15 s apart, with `guards` on the feet.
fn rig(guards: &str, spread: f32, yaw: f32) -> Rig {
    let skeleton = biped();
    let mut src = source(&skeleton);
    for c in [stand(&skeleton, "a", 0.0, 0.0), stand(&skeleton, "b", spread, yaw), stand(&skeleton, "c", 0.08, 0.0)] {
        src.clips.insert(c.name.clone(), c);
    }
    let ron = format!(
        r#"(
    params: [(name: "to", kind: Bool(false))],
    legs: [
        (name: "l", joints: [Joint("thigh_l"), Joint("shin_l"), Joint("foot_l")], contact: "contact.foot_l"),
        (name: "r", joints: [Joint("thigh_r"), Joint("shin_r"), Joint("foot_r")], contact: "contact.foot_r"),
    ],
    nodes: {{
        "sm": StateMachine(
            states: [(name: "a", node: "a"), (name: "b", node: "b")],
            transitions: [(from: "a", to: "b", when: [IsTrue("to")], blend: Inertialize(0.15)), (from: "b", to: "a", when: [IsFalse("to")], blend: Inertialize(0.15))],
        ),
        "a": Clip(clip: "a"),
        "b": Clip(clip: "b"),
        "full": Slot(slot: "full", input: "sm"),
    }},
    layers: [(node: "full")],
    slot_clips: ["c"],
    procedural: [FootPlacement(pelvis: Joint("hips"), legs: ["l", "r"], guards: ({guards}))],
)"#
    );
    let graph = compile_str("test", &ron, &skeleton, &mut src).unwrap();
    let clips = graph.clips.iter().map(|c| Arc::new(src.clips[&c.reference].clone())).collect();
    Rig { skeleton, graph, clips }
}

/// The heading of a rotation about the up axis, radians.
fn heading(q: Quat) -> f32 {
    let f = q * Vec3::Z;
    f.x.atan2(f.z)
}

/// Switches `a` to `b`: how far the left foot goes and turns, how far it ends from where `b` has it, and the unplants.
fn switch(hold_feet: bool, spread: f32, yaw: f32) -> (f32, f32, f32, u32) {
    let rig = rig("", spread, yaw);
    let b = rig.binding();
    let foot = rig.joint("foot_l");
    let (mut inst, mut out) = (GraphInstance::new(&b), GraphOutput::new(&rig.graph));
    let step = |inst: &mut GraphInstance, out: &mut GraphOutput| inst.update(&b, DT, 0, &UpdateInputs { ground: &FLAT, hold_feet, ..UpdateInputs::default() }, out);
    for _ in 0..30 {
        step(&mut inst, &mut out);
    }
    let (from, faced) = (out.model.translation(foot), heading(out.model.rotation(foot)));
    inst.params.set_bool(rig.param("to"), true);
    let (mut moved, mut turned, mut unplanted) = (0.0f32, 0.0f32, 0);
    for _ in 0..90 {
        step(&mut inst, &mut out);
        moved = moved.max((out.model.translation(foot) - from).with_y(0.0).length());
        turned = turned.max((heading(out.model.rotation(foot)) - faced).abs());
        unplanted += out.feet.unplanted;
    }
    // Where `b` itself has it: the same graph without the op's locks.
    let mut plain = GraphInstance::new(&b);
    plain.params.set_bool(rig.param("to"), true);
    let mut pout = GraphOutput::new(&rig.graph);
    for _ in 0..90 {
        plain.update(&b, DT, 0, &UpdateInputs::default(), &mut pout);
    }
    let off = (out.model.translation(foot) - pout.model.translation(foot)).with_y(0.0).length();
    (moved, turned.to_degrees(), off, unplanted)
}

#[test]
fn a_planted_foot_stays_put_through_a_switch_to_a_stance_near_it() {
    let (spread, yaw) = (0.06, 15f32.to_radians());
    let (slid, swung, ..) = switch(false, spread, yaw);
    assert!(slid > 0.03 && swung > 10.0, "without `hold_feet` the foot goes to the new stance: {slid} m, {swung} degrees");
    let (moved, turned, off, unplanted) = switch(true, spread, yaw);
    println!("hold off: {slid:.3} m, {swung:.1} deg; on: {moved:.4} m, {turned:.2} deg, {off:.3} m from the new stance");
    assert!(moved < 2e-3 && turned < 1.0, "it rests where it stood: {moved} m, {turned} degrees");
    assert!(off > 0.03 && unplanted == 0);
}

#[test]
fn a_stance_too_far_or_too_turned_takes_the_foot() {
    for (name, spread, yaw) in [("far", 0.3, 0.0f32), ("turned", 0.0, 50f32.to_radians())] {
        let (moved, turned, off, unplanted) = switch(true, spread, yaw);
        assert!(moved.max(turned.to_radians()) > 0.15 && off < 5e-3, "{name}: it goes there: {moved} m, {turned} degrees, {off} m off");
        assert_eq!(unplanted, 0, "{name}: let go at the switch, not dragged to the limit");
    }
}

/// The body turns 60 degrees along a clip of 46: the feet hold their spot and pivot by the clip's 46. The same turn without
/// a clip lets them go past the unplant angle.
#[test]
fn a_stretched_turn_clip_keeps_the_planted_feet() {
    let rig = rig("unplant_angle: 0.349", 0.0, 0.0);
    let b = rig.binding();
    let foot = rig.joint("foot_l");
    let turn = |stretch: Option<f32>| {
        let (mut inst, mut out) = (GraphInstance::new(&b), GraphOutput::new(&rig.graph));
        let step = 1f32.to_radians();
        let (mut yaw, mut from, mut slid, mut unplanted) = (0.0f32, None, 0.0f32, 0);
        let mut faced = 0.0;
        for k in 0..80 {
            let by = if (10..70).contains(&k) { step } else { 0.0 };
            yaw += by;
            let inputs = UpdateInputs { ground: &FLAT, moved: RootDelta::new(Vec3::ZERO, by), clip_yaw: stretch.map_or(0.0, |s| by / s), ..UpdateInputs::default() };
            inst.update(&b, DT, 0, &inputs, &mut out);
            let world = Quat::from_rotation_y(yaw);
            let at = world * out.model.translation(foot);
            slid = slid.max((at - *from.get_or_insert(at)).with_y(0.0).length());
            faced = heading(world * out.model.rotation(foot)).to_degrees();
            unplanted += out.feet.unplanted;
        }
        (slid, faced, unplanted)
    };
    let (slid, faced, unplanted) = turn(Some(1.3));
    assert!(slid < 2e-3 && unplanted == 0, "{slid} m, {unplanted} let go");
    assert!((faced - 60.0 / 1.3).abs() < 0.5, "it pivots as the clip does: {faced}");
    assert!(turn(None).2 > 0, "a turn no clip has lets go");
}

/// A foot held through a turn's join stands off the stance until its next step: a gesture keeps it there, a montage of its own
/// footwork (a seat, an attack) and a turn given up let it go, and so does `anim.graph.foot.hold` at 0.
#[test]
fn a_held_foot_outlives_gestures_only() {
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Then {
        Nothing,
        Gesture,
        Seat,
        GivenUp,
        Untuned,
    }
    let rig = rig("", 0.06, 15f32.to_radians());
    let b = rig.binding();
    let foot = rig.joint("foot_l");
    let montage = |inst: &mut GraphInstance, keep_feet| {
        let clip = MontageClip::Bound(rig.graph.slot_clip("c").unwrap());
        inst.play_slot(&b, rig.graph.slot("full").unwrap(), SlotRequest { keep_feet, ..SlotRequest::new(clip) }).unwrap();
    };
    for then in [Then::Nothing, Then::Gesture, Then::Seat, Then::GivenUp, Then::Untuned] {
        let mut inputs = UpdateInputs { ground: &FLAT, hold_feet: true, ..UpdateInputs::default() };
        if then == Then::Untuned {
            inputs.foot.hold = Some(0.0);
        }
        // `plain`: the same clips with no ground to plant on.
        let (mut inst, mut plain) = (GraphInstance::new(&b), GraphInstance::new(&b));
        let (mut out, mut pout) = (GraphOutput::new(&rig.graph), GraphOutput::new(&rig.graph));
        let mut step = |inst: &mut GraphInstance, plain: &mut GraphInstance, inputs: &UpdateInputs, frames: usize| {
            for _ in 0..frames {
                inst.update(&b, DT, 0, inputs, &mut out);
                plain.update(&b, DT, 0, &UpdateInputs::default(), &mut pout);
            }
            let (at, free) = (out.model.translation(foot), pout.model.translation(foot));
            (at, (at - free).with_y(0.0).length())
        };
        let (from, _) = step(&mut inst, &mut plain, &inputs, 30);
        for i in [&mut inst, &mut plain] {
            i.params.set_bool(rig.param("to"), true);
        }
        // A turn given up tells the feet in the update its clip ends.
        step(&mut inst, &mut plain, &UpdateInputs { release_feet: then == Then::GivenUp, ..inputs }, 1);
        inputs.hold_feet = false;
        let (_, off) = step(&mut inst, &mut plain, &inputs, 40);
        assert_eq!(off > 0.03, !matches!(then, Then::Untuned | Then::GivenUp), "{then:?}: {off} m off the stance after the join");
        match then {
            Then::Gesture | Then::Seat => {
                for i in [&mut inst, &mut plain] {
                    montage(i, then == Then::Gesture);
                }
            }
            Then::Nothing | Then::GivenUp | Then::Untuned => {}
        }
        let (at, off) = step(&mut inst, &mut plain, &inputs, 45);
        let moved = (at - from).with_y(0.0).length();
        println!("{then:?}: {moved:.4} m from where it stood, {off:.4} m from the clip's");
        if matches!(then, Then::Nothing | Then::Gesture) {
            assert!(moved < 2e-3, "{then:?}: it rests where it stood: {moved} m");
        } else {
            assert!(off < 5e-3, "{then:?}: it stands where the clip has it: {off} m off");
        }
    }
}
