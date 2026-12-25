//! The talk camera: they are in the middle, the player is not in between, walls hold it closer or send it elsewhere.

use glam::Vec3;
use sf_controller::StaticWorld;
use sf_coords::{WorldPos, WorldTransform};

use crate::talk::{TalkParams, TalkPose, TalkRig, look_point};
use crate::CollisionParams;
use crate::tests::box_shape;

const DT: f32 = 1.0 / 60.0;
const EYES: Vec3 = Vec3::new(0.0, 1.6, 0.0);

fn at(v: Vec3) -> WorldPos {
    WorldPos::ORIGIN.offset(v)
}

/// A world with these boxes (min, max).
fn world(boxes: &[(Vec3, Vec3)]) -> StaticWorld {
    let mut w = StaticWorld::new(WorldPos::ORIGIN);
    for (min, max) in boxes {
        w.insert(&box_shape((*max - *min) / 2.0), WorldTransform::from_pos(at((*min + *max) / 2.0)));
    }
    w.rebuild();
    w
}

/// They stand at the origin, the player at `me` (eyes).
fn frames(rig: &mut TalkRig, world: &StaticWorld, me: Vec3, frames: usize) -> TalkPose {
    facing(rig, world, me, None, frames)
}

/// [`frames`] with somebody who cannot turn from the way they face.
fn facing(rig: &mut TalkRig, world: &StaticWorld, me: Vec3, way: Option<Vec3>, frames: usize) -> TalkPose {
    let p = TalkParams::default();
    let mut pose = None;
    for _ in 0..frames {
        pose = Some(rig.update(world, at(me), at(EYES), way, &p, &CollisionParams::default(), DT));
    }
    pose.unwrap()
}

#[test]
fn they_stand_in_the_middle_and_the_player_out_of_the_way() {
    let p = TalkParams::default();
    let open = world(&[]);
    for apart in [0.7, 1.0, 1.5, 2.0, 2.5, 5.0] {
        for turn in [0.0_f32, 1.0, 2.5, -2.0] {
            let me = EYES + Vec3::new(turn.sin(), 0.1, turn.cos()) * apart;
            let pose = frames(&mut TalkRig::default(), &open, me, 1);
            let sight = pose.rotation * Vec3::NEG_Z;
            let to = pose.eye.delta_f32(look_point(at(EYES), &p));
            assert!(sight.dot(to.normalize()) > 0.9999, "{apart} m: not in the middle");
            assert!(!pose.own_eyes);
            // The player is behind the camera, or beside its line of sight.
            let mine = pose.eye.delta_f32(at(me)) * Vec3::new(1.0, 0.0, 1.0);
            let flat = (sight * Vec3::new(1.0, 0.0, 1.0)).normalize();
            let ahead = mine.dot(flat);
            let beside = (mine - flat * ahead).length();
            assert!(ahead < -0.1 || beside > 0.3, "{apart} m: {ahead} ahead, {beside} beside");
        }
    }
}

#[test]
fn it_takes_the_side_with_room_and_holds_it() {
    // A wall close to their left or right hand, along the line between the two.
    let me = EYES + Vec3::Z * 1.2;
    for x in [0.5_f32, -0.5] {
        let wall = world(&[(Vec3::new(x.min(4.0 * x), 0.0, 0.4), Vec3::new(x.max(4.0 * x), 3.0, 6.0))]);
        let mut rig = TalkRig::default();
        let pose = frames(&mut rig, &wall, me, 1);
        let eye = at(EYES).delta_f32(pose.eye);
        assert!(eye.x * x < 0.0 && !pose.own_eyes, "wall at {x}: {eye}");
        // The wall goes: the shot stays on its side.
        let later = at(EYES).delta_f32(frames(&mut rig, &world(&[]), me, 120).eye);
        assert!(later.x * x < 0.0, "changed sides for nothing: {later}");
    }
}

#[test]
fn with_no_room_it_looks_out_of_the_players_eyes_until_there_is() {
    let me = EYES + Vec3::Z * 1.2;
    // Walls all round them but for a slit to the player.
    let tight = world(&[
        (Vec3::new(0.35, 0.0, 0.3), Vec3::new(4.0, 3.0, 3.0)),
        (Vec3::new(-4.0, 0.0, 0.3), Vec3::new(-0.35, 3.0, 3.0)),
    ]);
    let mut rig = TalkRig::default();
    let pose = frames(&mut rig, &tight, me, 1);
    assert!(pose.own_eyes && at(me).delta_f32(pose.eye).length() < 1e-4);
    // Room again, for a moment and then for good.
    let open = world(&[]);
    // Half a second at 60 frames, the grace's default.
    let grace = 30;
    assert!((TalkParams::default().grace_s - 30.0 * DT).abs() < 1e-3);
    assert!(frames(&mut rig, &open, me, grace / 2).own_eyes, "not at once");
    assert!(frames(&mut rig, &tight, me, 1).own_eyes);
    assert!(!frames(&mut rig, &open, me, grace + 2).own_eyes, "still in the eyes with room outside");
}

#[test]
fn eyes_on_one_spot_are_no_fault_and_far_ones_no_shot() {
    let pose = frames(&mut TalkRig::default(), &world(&[]), EYES, 3);
    assert!(pose.rotation.is_finite() && pose.own_eyes);
    let p = TalkParams::default();
    assert!(p.frames(at(EYES), at(EYES + Vec3::X * 7.9)) && !p.frames(at(EYES), at(EYES + Vec3::X * 8.1)));
    assert!(!TalkParams { on: false, ..p }.frames(at(EYES), at(EYES + Vec3::X)));
}

/// How far off the way they face (+Z) the camera stands, degrees; and how far the player is from its line of sight, if they are nearer than the other.
fn off_face(pose: &TalkPose, me: Vec3) -> (f32, f32) {
    let eye = at(EYES).delta_f32(pose.eye);
    let sight = (-eye * Vec3::new(1.0, 0.0, 1.0)).normalize();
    let mine = pose.eye.delta_f32(at(me)) * Vec3::new(1.0, 0.0, 1.0);
    let ahead = mine.dot(sight);
    (eye.x.atan2(eye.z).to_degrees(), if (0.0..(eye * Vec3::new(1.0, 0.0, 1.0)).length()).contains(&ahead) { (mine - sight * ahead).length() } else { f32::INFINITY })
}

#[test]
fn the_face_of_someone_who_cannot_turn_is_seen_from_wherever_the_player_stands() {
    let (p, open) = (TalkParams::default(), world(&[]));
    for apart in [0.8, 1.2, 2.0, 4.0] {
        for degrees in (-12..12_i16).map(|n| f32::from(n) * 15.0) {
            let turn = degrees.to_radians();
            let me = EYES + Vec3::new(turn.sin(), 0.0, turn.cos()) * apart;
            let pose = facing(&mut TalkRig::default(), &open, me, Some(Vec3::Z), 1);
            let (off, beside) = off_face(&pose, me);
            // Within the limit, or beside a player who is within it.
            let most = p.face.to_degrees() + if turn.abs() > p.face { 0.1 } else { 45.0 };
            assert!(off.abs() <= most && !pose.own_eyes, "player at {degrees} deg, {apart} m: the camera at {off}");
            assert!(beside > 0.3, "player at {degrees} deg, {apart} m: {beside} m beside the line of sight");
        }
    }
    // From behind, without the word that they cannot turn: they are about to.
    let me = EYES - Vec3::Z * 1.5;
    assert!(off_face(&frames(&mut TalkRig::default(), &open, me, 1), me).0.abs() > 120.0);
}

#[test]
fn before_a_face_it_takes_the_side_with_room() {
    let me = EYES - Vec3::Z * 1.5;
    for x in [0.5_f32, -0.5] {
        let wall = world(&[(Vec3::new(x.min(4.0 * x), 0.0, 0.0), Vec3::new(x.max(4.0 * x), 3.0, 6.0))]);
        let (off, _) = off_face(&facing(&mut TalkRig::default(), &wall, me, Some(Vec3::Z), 1), me);
        assert!(off * x < 0.0, "wall at {x}: the camera at {off}");
    }
}

#[test]
fn it_waits_before_it_follows_someone_who_can_turn_again() {
    let (open, me) = (world(&[]), EYES - Vec3::Z * 1.5);
    let mut rig = TalkRig::default();
    let sat = facing(&mut rig, &open, me, Some(Vec3::Z), 60);
    let up = facing(&mut rig, &open, me, None, 15);
    assert!(sat.eye.delta_f32(up.eye).length() < 1e-4, "gone at once");
    let turned = facing(&mut rig, &open, me, None, 30);
    assert!(off_face(&turned, me).0.abs() > 120.0, "the player's side again");
    assert_eq!(turned, facing(&mut rig, &open, me, None, 60), "and stays");
}
