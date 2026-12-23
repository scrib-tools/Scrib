//! OU1: the object-use table in the shell: a mod's override file changes a grip on the next rebuild, a changed
//! rebuild sends one `ObjectUseChanged`, an unchanged one none, a removed use is gone.

use bevy_app::App;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction::object_use::GripHand;
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};

use crate::{ObjectUseChanged, ObjectUseData, rebuild_object_use_data};

const BASE: &str = r#"[
    define(kind: "sf.anim.hand_pose", id: "wrap_cyl", value: (skeletons: { "humanoid": (clip: "pose.wrap") })),
    define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "opening": "top", "body": "centre" })),
    define(kind: "sf.interact.use", id: "cup.drink", value: (
        grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04)), pose: "wrap_cyl") },
        keep: [(keypoint: "opening", toward: "bone:mouth", during: "tilt")],
        clips: "use.drink.cup",
    )),
    define(kind: "sf.interact.use", id: "cup.carry", value: (grips: { "main": (at: "body") }, clips: "use.carry.cup")),
]"#;

fn db(files: &[&str]) -> RecordDb {
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let mut deps = Vec::new();
    for (i, text) in files.iter().enumerate() {
        let src = db.add_source(format!("mod{i}"), &deps);
        let outcome = apply_record_file(&mut db, src, text, RecordFormat::Ron).expect("parses");
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        deps = vec![src];
    }
    db
}

fn changes(app: &mut App) -> Vec<u64> {
    app.world_mut().resource_mut::<Messages<ObjectUseChanged>>().drain().map(|m| m.generation).collect()
}

#[test]
fn an_override_file_changes_the_grip_and_sends_one_change() {
    let mut app = App::new();
    app.add_message::<ObjectUseChanged>();
    let vocab = Vocabulary::default();
    assert!(rebuild_object_use_data(app.world_mut(), &db(&[BASE]), &vocab));
    assert_eq!(changes(&mut app), vec![1]);
    let drink = RecordId::new("cup.drink");
    let palm = |app: &App| app.world().resource::<ObjectUseData>().get(&drink).and_then(|u| u.grip(GripHand::Main)).map(|g| g.palm.translation);
    assert_eq!(palm(&app), Some(Vec3::new(0.0, 0.0, -0.04)));

    // Same records: no change, no message.
    assert!(!rebuild_object_use_data(app.world_mut(), &db(&[BASE]), &vocab));
    assert!(changes(&mut app).is_empty());

    // A mod's override moves the palm and removes the carry use.
    let over = r#"[
        patch(kind: "sf.interact.use", id: "cup.drink", set: { "grips.main.palm.t": (0.01, 0.0, -0.06) }),
        delete(kind: "sf.interact.use", id: "cup.carry"),
    ]"#;
    assert!(rebuild_object_use_data(app.world_mut(), &db(&[BASE, over]), &vocab));
    assert_eq!(changes(&mut app), vec![2]);
    assert_eq!(palm(&app), Some(Vec3::new(0.01, 0.0, -0.06)));
    let data = app.world().resource::<ObjectUseData>();
    assert!(data.get(&RecordId::new("cup.carry")).is_none());
    assert!(data.issues().is_empty(), "{:?}", data.issues());

    // A bad override is one issue with its mod; the good rows stay.
    let bad = r#"[ patch(kind: "sf.interact.use", id: "cup.drink", set: { "grips.main.pose": "claw" }) ]"#;
    rebuild_object_use_data(app.world_mut(), &db(&[BASE, bad]), &vocab);
    let data = app.world().resource::<ObjectUseData>();
    assert_eq!(data.issues().len(), 1);
    assert_eq!(data.issues()[0].source.as_deref(), Some("mod1"));
    assert!(data.get(&drink).is_some_and(|u| u.grip(GripHand::Main).unwrap().pose.is_none()));
}

// --- OU2 runtime ----------------------------------------------------------------------------------------

#[allow(clippy::cast_precision_loss)] // frame counts as seconds
mod runtime {
    use std::sync::Arc;
    use std::time::Duration;

    use bevy_app::App;
    use bevy_ecs::prelude::*;
    use bevy_time::Time;
    use glam::{EulerRot, Quat, Vec3};
    use sf_interaction::Frame;
    use sf_interaction::data::Vocabulary;
    use sf_interaction::object_use::{Bounds, Then};
    use sf_interaction::use_run::{ClipMark, UseTimeline, compose, lerp_frame};
    use sf_records::RecordId;

    use super::db;
    use crate::object_use::{LEFT, RIGHT};
    use crate::{
        ActiveUse, HolderBones, InteractionSettings, InterruptCause, InterruptUse, ObjectUser, PropPlacement, StartUse,
        UseClock, UseEnded, UseHands, UseNext, UseOutcome, UseProblem, UseProp, UseWarning, rebuild_object_use_data,
    };

    pub(super) const USES: &str = r#"[
        define(kind: "sf.anim.hand_pose", id: "wrap_cyl", value: (skeletons: { "humanoid": (clip: "pose.wrap") })),
        define(kind: "sf.anim.hand_pose", id: "hook_handle", value: (skeletons: { "humanoid": (clip: "pose.hook") })),
        define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r",
            left: (t: (0.0, 0.08, 0.0)), right: (t: (0.0, 0.08, 0.0)), points: { "mouth": (bone: "head", t: (0.0, 0.0, 0.1)) })),
        define(kind: "sf.interact.prop_class", id: "cup", value: (keypoints: { "opening": "top", "body": "centre" })),
        define(kind: "sf.interact.prop_class", id: "chair", value: (keypoints: { "back_top": "top-0.02" })),
        define(kind: "sf.interact.use", id: "cup.carry", value: (
            grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04), r: (0.0, 90.0, 0.0)), pose: "wrap_cyl", curl: 0.9) },
            keep: [(axis: "up", toward: "world_up", within: 15.0)],
            clips: "use.carry.cup",
        )),
        define(kind: "sf.interact.use", id: "cup.loose", value: (
            grips: { "main": (at: "body", palm: (t: (0.0, 0.0, -0.04), r: (0.0, 90.0, 0.0))) },
            clips: "use.carry.cup",
        )),
        define(kind: "sf.interact.use", id: "chair.pull_out", value: (
            hands: both,
            grips: {
                "left": (at: "back_top", palm: (t: (-0.18, 0.0, 0.0), r: (0.0, 0.0, -90.0)), pose: "hook_handle", curl: 0.8),
                "right": (at: "back_top", palm: (t: (0.18, 0.0, 0.0), r: (0.0, 0.0, 90.0)), pose: "hook_handle", curl: 0.8),
            },
            prop_motion: slide(axis: "-z", distance: 0.4),
            then: "slot:sit",
            clips: "use.pull_out.chair",
        )),
    ]"#;

    const DT: f32 = 1.0 / 60.0;
    const CUP: Bounds = Bounds { min: Vec3::new(-0.04, 0.0, -0.04), max: Vec3::new(0.04, 0.1, 0.04) };
    const CHAIR: Bounds = Bounds { min: Vec3::new(-0.22, 0.0, -0.22), max: Vec3::new(0.22, 1.0, 0.22) };

    fn timeline(marks: &[(&str, f32, Option<f32>)], duration: f32) -> Arc<UseTimeline> {
        let marks = marks.iter().map(|(n, t, e)| ClipMark { name: (*n).into(), time: *t, end: *e }).collect();
        Arc::new(UseTimeline { duration, marks })
    }

    fn app(records: &[&str]) -> App {
        let mut app = App::new();
        app.init_resource::<InteractionSettings>().init_resource::<Time>().add_message::<crate::ObjectUseChanged>();
        crate::object_use::plugin(&mut app);
        assert!(rebuild_object_use_data(app.world_mut(), &db(records), &Vocabulary::default()));
        app
    }

    fn holder(app: &mut App, hand: Frame, clock: Option<Arc<UseTimeline>>) -> Entity {
        let bones = [("hand_r".to_owned(), hand), ("hand_l".to_owned(), hand), ("head".to_owned(), at(0.0, 1.6, 0.0))].into();
        let user = ObjectUser { skeleton: "humanoid".into(), right_handed: true, tags: smallvec::SmallVec::default() };
        app.world_mut().spawn((user, HolderBones(bones, None), UseClock { timeline: clock, ..UseClock::default() })).id()
    }

    fn at(x: f32, y: f32, z: f32) -> Frame {
        Frame { translation: Vec3::new(x, y, z), rotation: Quat::IDENTITY }
    }

    fn start(app: &mut App, holder: Entity, id: &str, prop_world: Frame, bounds: Bounds) -> Entity {
        start_placed(app, holder, id, prop_world, bounds, None)
    }

    fn start_placed(app: &mut App, holder: Entity, id: &str, prop_world: Frame, bounds: Bounds, place: Option<Frame>) -> Entity {
        let prop = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(StartUse { holder, prop, use_id: RecordId::new(id), prop_world, bounds, place, travel: None });
        prop
    }

    fn gap(a: &Frame, b: &Frame) -> f32 {
        a.translation.distance(b.translation)
    }

    /// The hand an IK of `weight` toward `target` draws from the animated `hand` (what the host's solver does when
    /// the arm reaches).
    fn solved(hand: Frame, ik: Option<(Frame, f32)>) -> Frame {
        ik.map_or(hand, |(t, w)| lerp_frame(&hand, &t, w))
    }

    /// One frame at playhead `now` with the hand at `hand`.
    fn frame(app: &mut App, holder: Entity, now: f32, hand: Option<Frame>) {
        let world = app.world_mut();
        world.resource_mut::<Time>().advance_by(Duration::from_secs_f32(DT));
        let mut e = world.entity_mut(holder);
        e.get_mut::<UseClock>().unwrap().now = now;
        if let Some(hand) = hand {
            let mut bones = e.get_mut::<HolderBones>().unwrap();
            bones.0.insert("hand_r".into(), hand);
            bones.0.insert("hand_l".into(), hand);
        }
        app.update();
    }

    fn drain<M: Message>(app: &mut App) -> Vec<M> {
        app.world_mut().resource_mut::<Messages<M>>().drain().collect()
    }

    fn up_error_deg(f: &Frame) -> f32 {
        (f.rotation * Vec3::Y).angle_between(Vec3::Y).to_degrees()
    }

    /// The walk's hand: swinging forward and rolling, up to 40 degrees off upright.
    fn walk_hand(i: usize) -> Frame {
        let phase = i as f32 * DT * std::f32::consts::TAU;
        let rotation = Quat::from_euler(EulerRot::XYZ, 40f32.to_radians() * phase.sin(), 0.0, 35f32.to_radians() * phase.cos());
        Frame { translation: Vec3::new(0.25, 0.9 + 0.03 * phase.sin(), 0.1 * phase.cos()), rotation }
    }

    #[test]
    fn a_carried_cup_stays_upright_through_a_walk_cycle_and_rests_until_attach() {
        let clip = timeline(&[("attach", 0.1, None)], 1.0);
        for (id, keep) in [("cup.carry", true), ("cup.loose", false)] {
            let mut app = app(&[USES]);
            let h = holder(&mut app, walk_hand(0), Some(clip.clone()));
            let rest = at(0.4, 0.8, 0.3);
            let prop = start(&mut app, h, id, rest, CUP);
            frame(&mut app, h, 0.0, Some(walk_hand(0)));
            let p = *app.world().get::<UseProp>(prop).unwrap();
            assert_eq!((p.world, p.placement), (rest, PropPlacement::Rest), "rests before attach");
            let mut worst: f32 = 0.0;
            for i in 1..=120 {
                frame(&mut app, h, (i as f32 * DT) % 1.0 + 0.1, Some(walk_hand(i)));
                let p = *app.world().get::<UseProp>(prop).expect("held");
                assert!(p.world.translation.is_finite() && p.world.rotation.is_finite(), "no NaN");
                assert!(matches!(p.placement, PropPlacement::InHand { side: RIGHT, .. }));
                worst = worst.max(up_error_deg(&p.world));
            }
            println!("{id}: worst tilt {worst:.1} deg");
            if keep {
                assert!(worst <= 15.01, "the keep rule holds the cup within 15 degrees: {worst}");
                let hands = app.world().get::<UseHands>(h).unwrap();
                assert!(hands.ik[RIGHT].is_some(), "the carrying hand is turned by IK");
                assert_eq!(hands.pose[RIGHT].as_ref().map(|(n, w)| (n.as_str(), (*w - 0.9).abs() < 1e-4)), Some(("wrap_cyl", true)));
            } else {
                assert!(worst > 30.0, "without the rule the walk tilts the cup: {worst}");
            }
            assert!(drain::<UseWarning>(&mut app).is_empty());
        }
    }

    #[test]
    fn a_pulled_chair_slides_its_distance_with_both_hands_on_it_then_asks_for_the_seat() {
        let clip = timeline(&[("attach", 0.0, None), ("contact.left", 0.2, None), ("contact.right", 0.2, None), ("release", 1.0, None)], 1.2);
        let mut app = app(&[USES]);
        let h = holder(&mut app, at(0.0, 1.0, 0.6), Some(clip));
        let yaw = Quat::from_rotation_y(90f32.to_radians());
        let start_world = Frame { translation: Vec3::new(2.0, 0.0, 1.0), rotation: yaw };
        let prop = start(&mut app, h, "chair.pull_out", start_world, CHAIR);
        // Reach and place: both hands reach the resting backrest by the first contact (0.2) and are pinned on it,
        // weight 1, fixed in the world, from the moment the chair moves.
        let mut t = 0.0;
        while t < 0.99 {
            frame(&mut app, h, t, None);
            let hands = app.world().get::<UseHands>(h).unwrap();
            let w = |side: usize| hands.ik[side].map_or(0.0, |(_, w)| w);
            if t >= 0.2 {
                assert!(w(LEFT) >= 1.0 && w(RIGHT) >= 1.0 && hands.fixed == [true, true], "both hands pinned on the backrest at {t}: {hands:?}");
            } else {
                let moved = gap(&app.world().get::<UseProp>(prop).unwrap().world, &start_world);
                assert!(moved < 1e-6, "the chair waits for the hands: {moved} m at {t}");
            }
            t += DT;
        }
        let p = *app.world().get::<UseProp>(prop).unwrap();
        assert_eq!(p.placement, PropPlacement::Track);
        frame(&mut app, h, 1.0, None);
        let ended = drain::<UseEnded>(&mut app);
        assert_eq!(ended.len(), 1);
        assert_eq!(ended[0].outcome, UseOutcome::Released);
        let moved = ended[0].prop_world.translation - start_world.translation;
        assert!((moved - yaw * Vec3::new(0.0, 0.0, -0.4)).length() < 1e-4, "slid 0.4 m along its -z: {moved}");
        let next = drain::<UseNext>(&mut app);
        assert_eq!(next.iter().map(|n| n.then.clone()).collect::<Vec<_>>(), vec![Then::Slot("sit".into())]);
        assert!(app.world().get::<ActiveUse>(h).is_none() && app.world().get::<UseProp>(prop).is_none());
    }

    #[test]
    fn an_interrupt_drops_the_prop_with_the_hand_velocity_times_the_tunable() {
        let mut app = app(&[USES]);
        app.world_mut().resource_mut::<InteractionSettings>().0.use_drop_velocity_mul = 0.5;
        let h = holder(&mut app, at(0.0, 1.0, 0.0), Some(timeline(&[("attach", 0.0, None)], 2.0)));
        let prop = start(&mut app, h, "cup.loose", at(0.0, 1.0, 0.3), CUP);
        for i in 0..10 {
            frame(&mut app, h, i as f32 * DT, Some(at(i as f32 * DT * 2.0, 1.0, 0.0)));
        }
        app.world_mut().write_message(InterruptUse { holder: h, cause: InterruptCause::Stagger });
        frame(&mut app, h, 0.2, None);
        let ended = drain::<UseEnded>(&mut app);
        let [e] = ended.as_slice() else { panic!("one end: {ended:?}") };
        let UseOutcome::Dropped { velocity } = e.outcome else { panic!("{:?}", e.outcome) };
        assert!((velocity - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-3, "2 m/s hand x 0.5: {velocity}");
        assert_eq!(e.prop, prop);
        assert!(app.world().get::<ActiveUse>(h).is_none());
    }

    #[test]
    fn an_edited_grip_moves_the_running_prop_on_the_next_frame_and_a_removed_use_ends_it() {
        let mut app = app(&[USES]);
        // The in-hand offset is the grip's at once (no move from where the prop was taken).
        app.world_mut().resource_mut::<InteractionSettings>().0.use_grip_blend_s = 0.0;
        let hand = at(0.0, 1.0, 0.0);
        let h = holder(&mut app, hand, Some(timeline(&[("attach", 0.0, None)], 2.0)));
        let prop = start(&mut app, h, "cup.loose", at(0.0, 1.0, 0.3), CUP);
        frame(&mut app, h, 0.0, None);
        frame(&mut app, h, DT, None);
        let before = app.world().get::<UseProp>(prop).unwrap().world;
        let edit = r#"[ patch(kind: "sf.interact.use", id: "cup.loose", set: { "grips.main.palm.t": (0.0, 0.0, -0.10) }) ]"#;
        assert!(rebuild_object_use_data(app.world_mut(), &db(&[USES, edit]), &Vocabulary::default()));
        frame(&mut app, h, 2.0 * DT, None);
        let after = app.world().get::<UseProp>(prop).unwrap().world;
        // The palm is 6 cm further out along the object's -z: the prop sits 6 cm further from the palm.
        let shift = after.translation - before.translation;
        assert!((shift.length() - 0.06).abs() < 1e-4, "moved by the edit: {shift}");
        assert!(app.world().get::<ActiveUse>(h).is_some(), "the use kept running");

        let gone = r#"[ delete(kind: "sf.interact.use", id: "cup.loose") ]"#;
        rebuild_object_use_data(app.world_mut(), &db(&[USES, gone]), &Vocabulary::default());
        frame(&mut app, h, 3.0 * DT, None);
        let ended = drain::<UseEnded>(&mut app);
        assert!(matches!(ended.as_slice(), [e] if matches!(e.outcome, UseOutcome::Dropped { .. })), "{ended:?}");
        let warned: Vec<UseProblem> = drain::<UseWarning>(&mut app).into_iter().map(|w| w.problem).collect();
        assert_eq!(warned, vec![UseProblem::UnknownUse]);
    }

    #[test]
    fn a_missing_clip_is_warned_once_and_the_prop_attaches_at_once() {
        let mut app = app(&[USES]);
        let h = holder(&mut app, at(0.0, 1.0, 0.0), None);
        let prop = start(&mut app, h, "cup.carry", at(0.0, 1.0, 0.3), CUP);
        let mut warned: Vec<UseProblem> = Vec::new();
        for i in 0..3 {
            frame(&mut app, h, i as f32 * DT, None);
            warned.extend(drain::<UseWarning>(&mut app).into_iter().map(|w| w.problem));
        }
        assert_eq!(warned, vec![UseProblem::NoClip("use.carry.cup".into())]);
        assert!(matches!(app.world().get::<UseProp>(prop).unwrap().placement, PropPlacement::InHand { .. }));
        // One thing held: a second use is refused.
        start(&mut app, h, "cup.loose", at(0.0, 1.0, 0.3), CUP);
        frame(&mut app, h, 0.1, None);
        let warned: Vec<UseProblem> = drain::<UseWarning>(&mut app).into_iter().map(|w| w.problem).collect();
        assert_eq!(warned, vec![UseProblem::Busy]);
    }

    /// Reach and place, pick-up: the carrying hand's IK target is its grip on the resting cup, fixed in the world,
    /// its weight rising to 1 at the clip's `attach`; a hand the IK puts on the grip takes the cup with no move at
    /// all, and a hand that stays 5 cm short (out of reach) takes it from where it rests too, then the cup moves onto
    /// the grip over `interact.use.grip_blend_s`.
    #[test]
    fn a_pick_up_reaches_the_resting_cup_and_takes_it_without_a_jump() {
        let clip = timeline(&[("attach", 0.9, None)], 2.0);
        for short in [0.0, 0.05] {
            let mut app = app(&[USES]);
            let animated = at(0.25, 1.0, 0.1);
            let h = holder(&mut app, animated, Some(clip.clone()));
            let rest = at(0.4, 0.8, 0.45);
            let prop = start(&mut app, h, "cup.loose", rest, CUP);
            let (mut t, mut last_w) = (0.0, 0.0);
            let mut hand = animated;
            while t < 0.9 - 1e-4 {
                frame(&mut app, h, t, Some(hand));
                let hands = app.world().get::<UseHands>(h).unwrap().clone();
                let w = hands.ik[RIGHT].map_or(0.0, |(_, w)| w);
                assert!(w >= last_w, "the reach weight only rises: {w} after {last_w} at {t}");
                assert!(hands.ik[RIGHT].is_none() || hands.fixed[RIGHT], "a grip on a resting prop is fixed in the world");
                assert_eq!(app.world().get::<UseProp>(prop).unwrap().world, rest, "rests until attach");
                last_w = w;
                hand = solved(animated, hands.ik[RIGHT]);
                t += DT;
            }
            assert!(last_w > 0.95, "nearly on the grip the frame before attach: {last_w}");
            // The attach frame: the drawn hand is the IK's at weight 1 (or 5 cm short of it).
            let (target, _) = app.world().get::<UseHands>(h).unwrap().ik[RIGHT].unwrap();
            let on = Frame { translation: target.translation + Vec3::new(0.0, short, 0.0), ..target };
            frame(&mut app, h, 0.9, Some(on));
            let p = *app.world().get::<UseProp>(prop).unwrap();
            assert!(matches!(p.placement, PropPlacement::InHand { side: RIGHT, .. }));
            assert!(gap(&p.world, &rest) < 1e-4, "no move across attach ({short} m short): {} m", gap(&p.world, &rest));
            let (_, w) = app.world().get::<UseHands>(h).unwrap().ik[RIGHT].unwrap();
            assert!(w >= 1.0, "the hand is held on the grip at attach: {w}");
            for i in 1..=20 {
                frame(&mut app, h, 0.9 + i as f32 * DT, Some(on));
            }
            let moved = gap(&app.world().get::<UseProp>(prop).unwrap().world, &rest);
            assert!((moved - short).abs() < 1e-3, "then onto the grip: {moved} m ({short} short)");
            assert!(drain::<UseWarning>(&mut app).is_empty());
        }
    }

    /// `interact.use.reach_s` is read live, overridden through the `Tunables` store (the game's binding,
    /// `InteractionPlugin`): 0.45 s before attach the hand is a smoothstep of its reach in, at the default and overridden.
    #[test]
    fn the_reach_time_is_the_tunable() {
        use sf_tunables_bevy::sf_tunables::Value;
        use sf_tunables_bevy::{Tunables, TunablesPlugin};
        for reach_s in [None, Some(0.6_f32), Some(0.3)] {
            let total = reach_s.unwrap_or_else(|| crate::USE_REACH_S.default_value());
            let k = ((total - 0.45) / total).max(0.0);
            let want = k * k * (3.0 - 2.0 * k);
            let mut app = App::new();
            app.add_plugins((TunablesPlugin, crate::InteractionPlugin)).init_resource::<Time>().insert_resource(Time::<bevy_time::Fixed>::from_hz(60.0));
            assert!(rebuild_object_use_data(app.world_mut(), &db(&[USES]), &Vocabulary::default()));
            if let Some(v) = reach_s {
                let mut t = app.world_mut().resource_mut::<Tunables>();
                let id = t.0.id_of(&crate::USE_REACH_S).expect("registered").untyped();
                t.0.set(id, Value::Float(f64::from(v))).expect("in range");
            }
            app.update();
            let h = holder(&mut app, at(0.25, 1.0, 0.1), Some(timeline(&[("attach", 0.9, None)], 2.0)));
            start(&mut app, h, "cup.loose", at(0.4, 0.8, 0.45), CUP);
            frame(&mut app, h, 0.0, None);
            frame(&mut app, h, 0.45, None);
            let w = app.world().get::<UseHands>(h).unwrap().ik[RIGHT].map_or(0.0, |(_, w)| w);
            assert!((w - want).abs() < 1e-4, "reach_s {reach_s:?}: weight {w}, want {want}");
        }
    }

    /// Reach and place, put-down: the hand carries the cup to the destination by the clip's `release` (its target
    /// the hand that holds the cup there, weight 1 at `release`) and the use ends `Placed` exactly on it; started with
    /// no destination it lets go where the hand left it and warns `NoPlace` once.
    #[test]
    fn a_put_down_carries_the_cup_onto_its_destination_by_release() {
        let clip = timeline(&[("attach", 0.0, None), ("release", 1.0, None)], 1.2);
        let place = at(0.4, 0.85, 0.5);
        for dest in [Some(place), None] {
            let mut app = app(&[USES]);
            let animated = at(0.25, 1.05, 0.25);
            let h = holder(&mut app, animated, Some(clip.clone()));
            let held = compose(&animated, &at(0.0, 0.0, 0.05));
            let prop = start_placed(&mut app, h, "cup.loose", held, CUP, dest);
            let (mut t, mut hand) = (0.0, animated);
            let mut before = None;
            // Messages last two updates: the warnings are read every frame.
            let mut warned: Vec<UseProblem> = Vec::new();
            while t < 1.0 - 1e-4 {
                frame(&mut app, h, t, Some(hand));
                warned.extend(drain::<UseWarning>(&mut app).into_iter().map(|w| w.problem));
                hand = solved(animated, app.world().get::<UseHands>(h).unwrap().ik[RIGHT]);
                before = app.world().get::<UseProp>(prop).map(|p| p.world);
                t += DT;
            }
            frame(&mut app, h, 1.0, Some(hand));
            let ended = drain::<UseEnded>(&mut app);
            let [e] = ended.as_slice() else { panic!("one end: {ended:?}") };
            warned.extend(drain::<UseWarning>(&mut app).into_iter().map(|w| w.problem));
            if let Some(place) = dest {
                assert_eq!((e.outcome, e.prop_world), (UseOutcome::Placed, place), "set exactly on the destination");
                let last = gap(&before.unwrap(), &place);
                // The hand here is solved from the previous frame's target (the host's one-frame sample lag).
                assert!(last < 0.02, "the hand had carried it there: {last} m the frame before release");
                assert!(warned.is_empty(), "{warned:?}");
            } else {
                assert_eq!(e.outcome, UseOutcome::Released);
                assert_eq!(warned, vec![UseProblem::NoPlace]);
            }
        }
    }

    /// IN35: `StopUse` ends a run as `Stopped` (the host keeps the prop), with no `then` and no `on_interrupt`.
    #[test]
    fn a_stopped_use_ends_without_its_rules() {
        let mut app = app(&[USES]);
        let h = holder(&mut app, at(0.0, 1.0, 0.0), Some(timeline(&[("attach", 0.0, None)], 2.0)));
        let prop = start(&mut app, h, "chair.pull_out", at(0.0, 0.0, 0.5), CHAIR);
        frame(&mut app, h, 0.1, None);
        app.world_mut().write_message(crate::StopUse { holder: h });
        frame(&mut app, h, 0.2, None);
        let ended = drain::<UseEnded>(&mut app);
        assert!(matches!(ended.as_slice(), [e] if e.outcome == UseOutcome::Stopped && e.prop == prop), "{ended:?}");
        assert!(drain::<UseNext>(&mut app).is_empty());
        assert!(app.world().get::<ActiveUse>(h).is_none() && app.world().get::<UseProp>(prop).is_none());
    }

    /// A made-up flat board held up before the body: no clip, both hands on its short edges, its face kept toward the mouth.
    const BOARD: &str = r#"[
        define(kind: "sf.interact.prop_class", id: "board", value: (keypoints: { "edge_left": "max_x", "edge_right": "min_x" })),
        define(kind: "sf.interact.use", id: "board.show", value: (
            hands: both,
            grips: { "left": (at: "edge_left", palm: (t: (0.0, -0.01, 0.0))), "right": (at: "edge_right", palm: (t: (0.0, -0.01, 0.0))) },
            prop_motion: before_body(point: "mouth", at: (t: (0.0, -0.4, 0.4), r: (-20.0, 0.0, 0.0))),
            keep: [(axis: "up", toward: "bone:mouth", within: 5.0)],
            clips: "use.show.board",
            on_interrupt: stow,
        )),
    ]"#;
    const SHEET: Bounds = Bounds { min: Vec3::new(-0.3, 0.0, -0.2), max: Vec3::new(0.3, 0.004, 0.2) };

    #[test]
    fn a_board_before_the_body_has_both_palms_on_its_edges_faces_the_mouth_and_leaves_nothing() {
        let mut app = app(&[USES, BOARD]);
        // A body half the size again, turned to face +X.
        let (facing, scale) = (Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), 1.5);
        let h = holder(&mut app, at(0.0, 0.9, 0.0), None);
        app.world_mut().get_mut::<HolderBones>(h).unwrap().1 = Some(crate::HolderBody { rotation: facing, scale: Vec3::splat(scale) });
        let rest = at(1.0, 0.8, 0.0);
        let prop = start(&mut app, h, "board.show", rest, SHEET);
        frame(&mut app, h, 0.0, None);
        let first = app.world().get::<UseHands>(h).unwrap().clone();
        assert!(first.ik.iter().flatten().all(|(_, w)| *w < 0.05), "the hands rise, they do not jump: {:?}", first.ik);
        assert!(gap(&app.world().get::<UseProp>(prop).unwrap().world, &rest) < 0.05, "taken from where it lies");
        for _ in 0..90 {
            frame(&mut app, h, 0.0, None);
        }
        let held = *app.world().get::<UseProp>(prop).unwrap();
        assert_eq!(held.placement, PropPlacement::OnBody);
        let centre = compose(&held.world, &Frame { translation: SHEET.centre(), rotation: Quat::IDENTITY }).translation;
        let mouth = Vec3::new(0.0, 1.6, 0.1);
        let wanted = mouth + facing * (Vec3::new(0.0, -0.4, 0.4) * scale);
        assert!(centre.distance(wanted) < 1e-4, "{centre} for {wanted}");
        assert!((facing.inverse() * centre).z > 0.0, "ahead of the body");
        let off = (held.world.rotation * Vec3::Y).angle_between(mouth - centre).to_degrees();
        assert!(off <= 5.01, "the face is {off} deg off the mouth");
        // Each palm (the bone 8 cm behind it) on its own edge, 1 cm behind the board; the left hand to the body's left.
        let hands = app.world().get::<UseHands>(h).unwrap().clone();
        assert_eq!(hands.fixed, [false; 2], "the targets go with the body");
        for (side, x) in [(LEFT, 0.3), (RIGHT, -0.3)] {
            let (target, weight) = hands.ik[side].unwrap();
            assert!((weight - 1.0).abs() < 1e-6 && target.translation.is_finite());
            let palm = compose(&target, &at(0.0, 0.08, 0.0)).translation;
            let edge = compose(&held.world, &at(x, 0.002 - 0.01, 0.0)).translation;
            assert!(palm.distance(edge) < 1e-4, "side {side}: {palm} for {edge}");
            assert!((facing.inverse() * (palm - centre)).x * x > 0.0, "side {side} on its own side");
        }
        // Put away: nothing dropped, no hand target left.
        app.world_mut().write_message(InterruptUse { holder: h, cause: InterruptCause::Stagger });
        frame(&mut app, h, 0.0, None);
        let ended: Vec<UseEnded> = app.world_mut().resource_mut::<Messages<UseEnded>>().drain().collect();
        assert!(matches!(ended.as_slice(), [e] if e.outcome == UseOutcome::Stowed), "{ended:?}");
        assert!(app.world().get::<UseHands>(h).is_none() && app.world().get::<ActiveUse>(h).is_none() && app.world().get::<UseProp>(prop).is_none());
    }

    #[test]
    fn a_board_held_at_an_unknown_body_point_is_one_issue_and_no_use() {
        let mut app = App::new();
        app.add_message::<crate::ObjectUseChanged>();
        rebuild_object_use_data(app.world_mut(), &db(&[USES, &BOARD.replace("point: \"mouth\"", "point: \"tail\"")]), &Vocabulary::default());
        let data = app.world().resource::<crate::ObjectUseData>();
        assert_eq!(data.issues().len(), 1, "{:?}", data.issues());
        assert!(data.get(&RecordId::new("board.show")).is_none());
    }
}

/// IN35: a clip's events become the use timeline; a hand pose becomes local joint targets (rest × delta), the
/// left hand on the mirrored joints; a clip pose and a missing joint are reported.
#[test]
fn clip_marks_and_hand_poses_resolve_on_a_skeleton() {
    use glam::Quat;
    use sf_anim::{Event, Skeleton, SourceJoint, Trs};

    use crate::object_use::{LEFT, RIGHT};
    use crate::{HandPoseMiss, hand_pose_rotations, use_timeline};

    let events = vec![Event::point(0.2, "attach"), Event { time: 0.5, end: Some(0.9), name: "tilt".into(), payload: String::new() }];
    let t = use_timeline(1.5, &events);
    assert_eq!((t.duration, t.time_of("attach")), (1.5, Some(0.2)));
    assert!(t.in_window("tilt", 0.7) && !t.in_window("tilt", 1.0));

    let rest = Quat::from_rotation_z(0.3);
    let joint = |name: &str, parent: Option<usize>| SourceJoint { name: name.into(), parent, rest: Trs { rotation: rest, ..Trs::IDENTITY } };
    let (skeleton, _) = Skeleton::new(&[joint("hand_r", None), joint("f_r", Some(0)), joint("hand_l", None), joint("f_l", Some(2))]).unwrap();
    let poses = r#"[
        define(kind: "sf.anim.hand_pose", id: "curl", value: (skeletons: { "humanoid": (joints: { "f_r": (0.0, 90.0, 0.0) }) })),
        define(kind: "sf.anim.hand_pose", id: "clip_pose", value: (skeletons: { "humanoid": (clip: "pose.x") })),
        define(kind: "sf.anim.hand_pose", id: "odd", value: (skeletons: { "humanoid": (joints: { "f_x": (0.0, 1.0, 0.0) }) })),
        define(kind: "sf.anim.hand_frame", id: "humanoid", value: (left_bone: "hand_l", right_bone: "hand_r", mirror: { "f_r": "f_l" })),
    ]"#;
    let (table, issues) = sf_interaction::object_use::ObjectUseTable::from_db(&db(&[poses]), &Vocabulary::default());
    assert!(issues.is_empty(), "{issues:?}");
    let want = (rest * Quat::from_rotation_y(90f32.to_radians())).normalize();
    let right = hand_pose_rotations(&table, "humanoid", "curl", RIGHT, &skeleton).unwrap();
    let left = hand_pose_rotations(&table, "humanoid", "curl", LEFT, &skeleton).unwrap();
    assert!(matches!(right.as_slice(), [(1, q)] if q.angle_between(want) < 1e-5), "{right:?}");
    assert!(matches!(left.as_slice(), [(3, q)] if q.angle_between(want) < 1e-5), "{left:?}");
    assert_eq!(hand_pose_rotations(&table, "humanoid", "clip_pose", RIGHT, &skeleton), Err(HandPoseMiss::ClipSource("pose.x".into())));
    assert_eq!(hand_pose_rotations(&table, "humanoid", "odd", RIGHT, &skeleton), Err(HandPoseMiss::NoJoint("f_x".into())));
    assert_eq!(hand_pose_rotations(&table, "dragon", "curl", RIGHT, &skeleton), Err(HandPoseMiss::UnknownPose));
}
