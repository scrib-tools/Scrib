//! `IN43` core: a climb along a bent chain, its ends, and the way the climber faces.

use glam::Vec3;
use smallvec::smallvec;

use crate::ladder::{LadderAt, LadderRide, facing, length, nearest_end, point_at};
use crate::{ClipFamily, Entrance, Frame, IkTargets, InteractParams, LadderDef, Occupancy, Side, SlotDef, SlotKind, TagFilter, TagId, VerbDef};

fn bent() -> LadderDef {
    LadderDef { chain: smallvec![Vec3::ZERO, Vec3::Y * 2.0, Vec3::new(0.0, 2.0, -1.0)], rung_spacing: 0.3 }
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
