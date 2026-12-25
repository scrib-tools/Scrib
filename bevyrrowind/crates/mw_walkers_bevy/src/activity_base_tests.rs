//! Bases of made-up names on the walker host: a base at a spot (no furniture), and a slot base this body has no clip for.

use bevy_math::Quat;
use sf_ai::slot_use::SlotPhase;
use sf_interaction_bevy::IndexChange;
use sf_interaction_bevy::sf_interaction::{Entrance, Frame, Side};

use super::super::slot_use_tests::pose_def;
use super::*;

/// A base on the body's own feet, and activities on it: `t.toast` 0.7 m before a mug found around the actor, `t.sip` from
/// where the mug's pick-up reaches it, `t.far` where the body is (the mug stays out of reach), `t.idle` with nothing at all.
const LOITER: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
    define(kind: "sf.interact.activity", id: "t.toast", value: (
        bases: ["loiter"], spot: (before: "mug", off_m: 0.7), roles: {"mug": prop(any: ["tankard"], within_m: 5.0)},
        start: {"mug": {"sips": 1.0}}, goal: ["prop.mug.sips <= 0"], moves: [(use: "drink", role: "mug")],
    )),
    define(kind: "sf.interact.activity", id: "t.sip", value: (
        bases: ["loiter"], spot: (before: "mug"), roles: {"mug": prop(any: ["tankard"], within_m: 5.0)},
        start: {"mug": {"sips": 1.0}}, goal: ["prop.mug.sips <= 0"], moves: [(use: "drink", role: "mug")],
    )),
    define(kind: "sf.interact.activity", id: "t.far", value: (
        bases: ["loiter"], roles: {"mug": prop(any: ["tankard"], within_m: 5.0)},
        start: {"mug": {"sips": 1.0}}, goal: ["prop.mug.sips <= 0"], moves: [(use: "drink", role: "mug")],
    )),
    define(kind: "sf.interact.activity", id: "t.idle", value: (bases: ["loiter"], moves: [(rest: (60.0, 60.0))])),
]"#;

fn feet(app: &App, npc: Entity) -> Vec3 {
    app.world().get::<Mover>(npc).unwrap().loco.position.to_f64().as_vec3()
}

/// Runs `id` to its end: what it did in order (no waits), and the feet, facing and cup at the end of the way in.
fn run(app: &mut App, npc: Entity, cup: Entity, id: &str) -> (Vec<String>, Option<(Vec3, f32, Vec3)>) {
    run_activity(app, NPC, id);
    let (mut asks, mut came): (Vec<String>, _) = (Vec::new(), None);
    let over = until(app, 60, |app| {
        assert!(app.world().resource::<InteractionClaims>().0.hold(UserKey::Actor(ActorKey(NPC))).is_none(), "no slot is claimed");
        if let Some(a) = doing(app, npc).filter(|a| a != "wait")
            && asks.last() != Some(&a)
        {
            if asks.len() == 1 {
                let yaw = app.world().get::<Mover>(npc).unwrap().loco.motion.yaw;
                came = Some((feet(app, npc), yaw, pose_of(app, cup).pos.to_f64().as_vec3()));
            }
            asks.push(a);
        }
        !results(app).is_empty()
    });
    assert!(over, "{id} is never over: {asks:?}");
    app.update();
    assert_eq!(left(app, npc, NPC), [""; 0]);
    (asks, came)
}

/// The body walks to its spot, faces the thing, its moves run there, and it leaves: no furniture, nothing claimed.
#[test]
fn a_base_at_a_spot_stands_before_its_thing_while_its_moves_run() {
    for id in ["t.toast", "t.sip"] {
        let Some((mut app, _, npc, cup)) = tavern(LOITER) else { return };
        let was = pose_of(&app, cup);
        let (asks, came) = run(&mut app, npc, cup, id);
        assert_eq!(results(&app), [Ok(Outcome::Done)], "{id}: {asks:?}");
        assert_eq!(asks, ["enter loiter", "take mug", "use mug drink", "put back mug", "leave loiter"], "{id}");
        let (at, yaw, mug) = came.expect("it came to its spot");
        let off = (mug - at).with_y(0.0);
        let turn = sf_people_bevy::lead_in::wrap(off.x.atan2(off.z) - yaw).abs().to_degrees();
        println!("measurement: {id}: {:.2} m from the mug, {turn:.0} degrees off facing it", off.length());
        if id == "t.toast" {
            let (arrive, deg) = (sf_ai::ExecConfig::default().arrive_dist_m, app.world().resource::<InteractionSettings>().0.use_stand_turn_deg);
            assert!((off.length() - 0.7).abs() <= 2.0 * arrive, "{} m from the mug", off.length());
            assert!(turn <= deg + 30.0, "it faces the mug: {turn} degrees off");
        }
        assert!(pose_of(&app, cup).pos.delta_f32(was.pos).length() < 0.05, "the mug is back");
    }
}

/// With no `spot` the base is where the body is: it stays there, and a thing out of its reach from there is not fetched.
#[test]
fn a_base_at_no_spot_holds_the_body_where_it_is() {
    let Some((mut app, _, npc, cup)) = tavern(LOITER) else { return };
    let was = feet(&app, npc);
    let (asks, _) = run(&mut app, npc, cup, "t.far");
    assert_eq!(asks, ["enter loiter", "take mug", "leave loiter"]);
    assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
    assert!((feet(&app, npc) - was).length() < 0.5, "it went nowhere");
}

/// Nothing but the base: it needs no slot, no thing and no clip; its directive's end is its way out.
#[test]
fn a_base_at_a_spot_needs_nothing_around_it() {
    let (mut app, _) = room(LOITER);
    let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
    let id = run_activity(&mut app, NPC, "t.idle");
    assert!(until(&mut app, 2, |app| doing(app, npc).as_deref() == Some("wait")), "{:?}", results(&app));
    let was = feet(&app, npc);
    until(&mut app, 3, |_| false);
    assert!((feet(&app, npc) - was).length() < 0.3, "the routine's wander has no body meanwhile");
    cancel(&mut app, NPC, id);
    assert!(until(&mut app, 2, |app| !results(app).is_empty()));
    assert_eq!(results(&app), [Ok(Outcome::Ended)]);
    app.update();
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// A kind of slot no body has a clip for (`blend` s in and out), the mug within reach of it.
fn roost(blend: f32) -> String {
    format!(
        r#"[define(kind: "sf.interact.clip_family", id: "roost", value: (base: (at: slot, blend_s: {blend:.1}, parts: (loop: [(clip: "{{slot}}")])))),
        define(kind: "sf.interact.activity", id: "t.roost", value: (
            bases: ["roost"], roles: {{"ledge": slot(all: ["roost"]), "mug": prop(any: ["tankard"], near: "ledge", within_m: 1.5)}},
            start: {{"mug": {{"sips": 1.0}}}}, goal: ["prop.mug.sips <= 0"], moves: [(use: "drink", role: "mug")],
        )),
        define(kind: "sf.interact.activity", id: "t.perch", value: (
            bases: ["roost", "seat"], roles: {{"ledge": slot(all: ["roost"])}}, moves: [(rest: (60.0, 60.0))],
        ))]"#
    )
}

/// Puts a `roost` slot playing `clips` at `at` (from home), facing `yaw`, entered from behind.
#[allow(clippy::default_trait_access, reason = "the message's own list type")]
fn put_roost(app: &mut App, placement: u128, clips: &str, at: Vec3, yaw: f32) -> SlotRef {
    let entrance = Entrance { side: Side::Back, approach: Vec3::new(0.0, 0.0, -0.6) };
    let def = pose_def("test_roost", "roost", "roost", clips, 0.0, entrance);
    let owner = app.world_mut().spawn_empty().id();
    let object = Frame { translation: home().offset(at).to_f64().as_vec3(), rotation: Quat::from_rotation_y(yaw) };
    app.world_mut().write_message(IndexChange::Insert { placement: PlacementId(placement), def, object, owner, disabled: Default::default() });
    app.update();
    SlotRef { placement: PlacementId(placement), slot: 0 }
}

/// Beside the cup of the standing layout, facing it.
const ROOST_AT: Vec3 = Vec3::new(CUP_AT.x - 0.5, 0.0, CUP_AT.z);

/// A slot whose family has a base record and no clip on this body: a stand-in holds the body on the slot's frame while its
/// moves run over it, and the way in and out take the record's time.
#[test]
fn a_base_with_no_clip_is_held_by_a_stand_in() {
    for blend in [0.4, 1.6] {
        let Some((mut app, _, npc, cup)) = tavern(&roost(blend)) else { return };
        let ledge = put_roost(&mut app, 3, "roost.ledge", ROOST_AT, std::f32::consts::FRAC_PI_2);
        let (was, frame) = (pose_of(&app, cup), home().offset(ROOST_AT).to_f64().as_vec3());
        run_activity(&mut app, NPC, "t.roost");
        let (mut asks, mut entering, mut leaving, mut off): (Vec<String>, _, _, _) = (Vec::new(), 0_usize, 0_usize, 0.0_f32);
        let over = until(&mut app, 60, |app| {
            if let Some(a) = doing(app, npc).filter(|a| a != "wait")
                && asks.last() != Some(&a)
            {
                asks.push(a);
            }
            if let Some(u) = app.world().get::<WalkerSlotUse>(npc)
                && let Some(base) = u.stand_in()
            {
                assert_eq!(base.as_str(), "roost");
                match u.phase() {
                    SlotPhase::Using(slot) => {
                        assert_eq!(slot, ledge);
                        off = off.max((feet(app, npc) - frame).with_y(0.0).length());
                    }
                    SlotPhase::Entering(_) => entering += 1,
                    SlotPhase::Exiting { .. } => leaving += 1,
                    _ => {}
                }
            }
            !results(app).is_empty()
        });
        assert!(over, "never over: {asks:?}");
        assert_eq!(results(&app), [Ok(Outcome::Done)], "{asks:?}");
        assert_eq!(asks, ["enter ledge", "take mug", "use mug drink", "put back mug", "leave ledge"]);
        assert!(off < 0.05, "it stands on the slot's frame: {off} m off");
        #[expect(clippy::cast_precision_loss, reason = "frames of a short test")]
        let (way_in, way_out) = (entering as f32 / HZ as f32, leaving as f32 / HZ as f32);
        println!("measurement: blend {blend} s: in {way_in:.2} s, out {way_out:.2} s, {off:.3} m off the frame");
        assert!((way_in - blend).abs() < 0.1 && (way_out - blend).abs() < 0.1, "in {way_in} s, out {way_out} s, the record says {blend}");
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0]);
        assert!(pose_of(&app, cup).pos.delta_f32(was.pos).length() < 0.05, "the mug is back");
    }
}

/// With `perform.stand_ins` off such a slot is not offered: the activity does not start and says why.
#[test]
fn a_base_with_no_clip_is_not_offered_with_stand_ins_off() {
    let (mut app, _) = room(&roost(0.4));
    put_roost(&mut app, 3, "roost.ledge", ROOST_AT, 0.0);
    let npc = sitter(&mut app, NPC, Vec3::new(0.0, 0.0, 1.0));
    set_stand_ins(&mut app, false);
    tune(&mut app, &ACTIVITY_FIND_WAIT_S, 0.0);
    app.update();
    let id = run_activity(&mut app, NPC, "t.perch");
    assert!(until(&mut app, 2, |app| !results(app).is_empty()));
    assert!(matches!(results(&app).as_slice(), [Err(why)] if why.contains("roost.ledge") && why.contains("perform.stand_ins")), "{:?}", results(&app));
    app.update();
    assert!(!on_stack(&app, NPC, id));
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// A slot the body has the clips for comes before a nearer one a stand-in would hold it in.
#[test]
fn a_slot_with_clips_comes_before_a_stand_in() {
    let (mut app, _) = room(&roost(0.4));
    put_roost(&mut app, 3, "roost.ledge", Vec3::new(0.0, 0.0, 2.0), 0.0);
    let clips = put_roost(&mut app, 4, "seat.chair", Vec3::new(-3.0, 0.0, 3.0), 0.0);
    let npc = sitter(&mut app, NPC, Vec3::new(0.0, 0.0, 1.0));
    run_activity(&mut app, NPC, "t.perch");
    app.update();
    app.update();
    assert_eq!(seats(&app, npc), Some(vec![Filled::Slot(clips)]));
}

/// A base at a spot that names clips of its own: a stand-in holds it; off, it fails and the body has nothing left of it.
#[test]
fn a_spot_base_with_clips_is_a_stand_in() {
    const SQUAT: &str = r#"[
        define(kind: "sf.interact.clip_family", id: "squat", value: (base: (at: spot, parts: (loop: [(clip: "squat.hold")])))),
        define(kind: "sf.interact.activity", id: "t.squat", value: (bases: ["squat"], moves: [(rest: (60.0, 60.0))])),
    ]"#;
    for on in [true, false] {
        let (mut app, _) = room(SQUAT);
        let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
        set_stand_ins(&mut app, on);
        app.update();
        let id = run_activity(&mut app, NPC, "t.squat");
        if on {
            let held = |app: &App| activity(app, npc).and_then(WalkerActivity::stand_in).map(|b| b.as_str().to_owned());
            assert!(until(&mut app, 2, |app| held(app).as_deref() == Some("squat")), "{:?}", results(&app));
            cancel(&mut app, NPC, id);
        }
        assert!(until(&mut app, 2, |app| !results(app).is_empty()));
        let ended = matches!(results(&app).as_slice(), [Ok(Outcome::Ended)]);
        let failed = matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]);
        assert!(if on { ended } else { failed }, "on {on}: {:?}", results(&app));
        app.update();
        assert_eq!(left(&app, npc, NPC), [""; 0]);
    }
}

/// The shipped standing round: its slot role only says where the table is (never claimed), the base is the body's own feet
/// where the drink's pick-up reaches it from, and the take and the put-back play their standing clips.
#[test]
fn the_shipped_standing_round_stands_at_its_spot() {
    let Some((mut app, chair, npc, cup)) = tavern("") else { return };
    let (was, chair_was) = (pose_of(&app, cup), chair_at(&app, chair));
    let (mut asks, _) = run(&mut app, npc, cup, "tavern.drink_standing");
    assert_eq!(results(&app), [Ok(Outcome::Done)], "{asks:?}");
    asks.dedup();
    assert_eq!(asks, ["enter stand", "take drink", "use drink drink", "put back drink", "leave stand"]);
    assert!(pose_of(&app, cup).pos.delta_f32(was.pos).length() < 0.05, "the drink is back");
    assert!(chair_at(&app, chair).pos.delta_f32(chair_was.pos).length() < 1e-3, "the chair is not touched");
}

/// A body lent for a navmesh link leaves the activity as it is; a fight that keeps the lent body ends it.
#[test]
fn an_activity_survives_a_loan_and_ends_when_a_fight_keeps_the_body() {
    let (mut app, _, npc, _) = tavern_with(LOITER, super::super::slot_use_tests::asset("other"), Vec3::new(-0.5, 0.0, 1.5));
    let id = run_activity(&mut app, NPC, "t.idle");
    let rests = |app: &App| doing(app, npc).is_some_and(|d| !d.starts_with("enter"));
    assert!(until(&mut app, 30, rests), "{:?}", doing(&app, npc));
    let was = doing(&app, npc);
    lend(&mut app, npc);
    until(&mut app, 2, |_| false);
    assert_eq!((doing(&app, npc), results(&app)), (was.clone(), vec![]), "on a lent body");
    give_back(&mut app, npc);
    until(&mut app, 2, |_| false);
    assert_eq!((doing(&app, npc), results(&app)), (was, vec![]), "itself again");

    lend(&mut app, npc);
    app.world_mut().entity_mut(npc).remove::<LentBody>();
    until(&mut app, 1, |_| false);
    assert_eq!((results(&app), on_stack(&app, NPC, id)), (vec![Ok(Outcome::Preempted)], true));
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}
