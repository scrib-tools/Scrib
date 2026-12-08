//! Bases of made-up names on the walker host: a base at a spot (no furniture), and a slot base this body has no clip for.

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
        let turn = crate::lead_in::wrap(off.x.atan2(off.z) - yaw).abs().to_degrees();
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
