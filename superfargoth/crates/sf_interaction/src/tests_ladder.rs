//! `IN43` core: a climb along a bent chain, its ends, and the way the climber faces.

use glam::Vec3;
use smallvec::smallvec;

use crate::ladder::{ClimbClip, LadderAt, LadderRide, climb_clip, climb_share, facing, length, nearest_end, point_at};
use crate::{ClipFamily, Entrance, Frame, IkTargets, InteractParams, LadderDef, Occupancy, Side, SlotDef, SlotKind, TagFilter, TagId, VerbDef};

fn bent() -> LadderDef {
    LadderDef { chain: smallvec![Vec3::ZERO, Vec3::Y * 2.0, Vec3::new(0.0, 2.0, -1.0)], rung_spacing: 0.3, clips: None }
}

fn slot() -> SlotDef {
    let entrance = |side, approach| Entrance { side, approach };
    SlotDef {
        kind: SlotKind::Ladder(bent()),
        local: Frame::default(),
        band: 0.0,
        verb: VerbDef { verb: TagId::of("climb"), priority: 0, requires: TagFilter::default() },
        entrances: smallvec![entrance(Side::Bottom, Vec3::new(0.0, 0.0, 0.5)), entrance(Side::Top, Vec3::new(0.0, 2.0, -1.5))],
        clips: ClipFamily::default(),
        ik: IkTargets::default(),
        reach: 0.0,
        occupancy: Occupancy::Pose,
        control: None,
        users: TagFilter::default(),
        group: None,
        queue: None,
    }
}

#[test]
fn a_climb_goes_up_at_its_speed_and_down_faster_and_ends_only_when_pushed() {
    let (ladder, p) = (bent(), InteractParams { ladder_speed_mps: 1.0, ladder_down_mul: 2.0, ..InteractParams::default() });
    let mut ride = LadderRide::at_end(&ladder, Side::Bottom);
    assert_eq!(ride.step(&ladder, 0.0, &p, 0.1), LadderAt::Between, "it stands on the first rung");
    assert_eq!(ride.step(&ladder, 1.0, &p, 0.5), LadderAt::Between);
    assert_eq!((ride.s_m, ride.speed_mps), (0.5, 1.0));
    ride.step(&ladder, -1.0, &p, 0.1);
    assert!((ride.s_m - 0.3).abs() < 1e-6 && (ride.speed_mps + 2.0).abs() < 1e-5);
    assert_eq!(ride.step(&ladder, f32::NAN, &p, 0.1), LadderAt::Between);
    assert_eq!(ride.step(&ladder, -1.0, &p, 1.0), LadderAt::End(Side::Bottom));
    assert_eq!(ride.step(&ladder, 1.0, &p, 10.0), LadderAt::End(Side::Top));
    assert!((ride.s_m - length(&ladder)).abs() < 1e-6);
    assert_eq!(ride.step(&ladder, 0.0, &p, 0.1), LadderAt::Between, "at the top it waits for a push");
    assert_eq!(LadderRide::at_end(&ladder, Side::Top).s_m.to_bits(), length(&ladder).to_bits());
}

#[test]
fn points_follow_the_bends_and_ends_are_found() {
    let (ladder, slot) = (bent(), slot());
    assert!((point_at(&ladder, 2.5) - Vec3::new(0.0, 2.0, -0.5)).length() < 1e-6);
    assert_eq!((point_at(&ladder, -1.0), point_at(&ladder, 9.0)), (Vec3::ZERO, Vec3::new(0.0, 2.0, -1.0)));
    let near = |s_m| LadderRide { s_m, speed_mps: 0.0 }.near_end(&ladder, 0.6);
    assert_eq!((near(0.5), near(1.5), near(2.6)), (Some(Side::Bottom), None, Some(Side::Top)));
    let end = |s, open: &[Side]| nearest_end(&slot, &ladder, s, |e| open.contains(&e.side)).map(|e| e.side);
    assert_eq!(end(2.0, &[Side::Bottom, Side::Top]), Some(Side::Top));
    assert_eq!(end(2.0, &[Side::Bottom]), Some(Side::Bottom), "the top is blocked");
    assert_eq!(end(2.0, &[]), None);
    assert_eq!(facing(&slot, &ladder), Vec3::NEG_Z);
    assert_eq!(facing(&SlotDef { entrances: smallvec![slot.entrances[1]], ..slot }, &ladder), Vec3::NEG_Z, "from the top end alone");
}

/// What the loop climbs.
const LOOP_M: f32 = 1.1;

#[test]
fn the_climb_loop_follows_the_metres_up_and_down_and_holds_when_still() {
    use ClimbClip::{Down, Idle, Up};
    let (ladder, p) = (bent(), InteractParams { ladder_speed_mps: 1.0, ladder_down_mul: 1.0, ..InteractParams::default() });
    let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
    let mut ride = LadderRide::at_end(&ladder, Side::Bottom);
    let mut was = Up;
    let mut step = |ride: &mut LadderRide, input: f32, s: f32| {
        ride.step(&ladder, input, &p, s);
        was = climb_clip(was, ride.s_m, ride.speed_mps, LOOP_M, 0.05);
        (was, climb_share(was, ride.s_m, LOOP_M))
    };
    assert_eq!(step(&mut ride, 0.0, 0.1), (Idle, 0.0), "at rest at the foot");
    let (clip, a) = step(&mut ride, 1.0, 0.55);
    assert!(clip == Up && near(a, 0.5), "{clip:?} {a}");
    let (clip, b) = step(&mut ride, 1.0, 0.22);
    assert!(clip == Up && near(b, 0.7), "{clip:?} {b}");
    assert_eq!(step(&mut ride, 0.0, 1.0), (Up, b), "still: the same moment of the same loop");
    let (clip, back) = step(&mut ride, -1.0, 0.22);
    assert!(clip == Down && near(back, 0.5), "back at 0.55 m, the way down is half through too: {clip:?} {back}");
    let (_, on) = step(&mut ride, -1.0, 0.11);
    assert!(near(on, 0.6), "and goes on in its own loop: {on}");
    assert_eq!(step(&mut ride, 0.0, 1.0), (Down, on));
    let (_, up) = step(&mut ride, 1.0, 1.1);
    assert!(near(up, 0.4), "one loop higher, the way up from there: {up}");
    for (s_m, loop_m) in [(-1e-9, 1.1), (1.1, 1.1), (3.3, 1.1), (1.0, 0.0), (f32::NAN, 1.1)] {
        for clip in [Up, Down, Idle] {
            assert!((0.0..1.0).contains(&climb_share(clip, s_m, loop_m)), "{clip:?} {s_m} {loop_m}");
        }
    }
}
