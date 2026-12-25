//! Clips over a base at a spot, landmarks and spots a few steps off ([`sf_people_bevy::activity`], "Clips over a spot"), made-up names
//! on the real walker host.

use sf_interaction_bevy::ACTIVITY_APART_M;

use super::super::mannerism_tests::light;
use super::*;
use sf_people_bevy::standing;

/// A base with a loop of its own (`crouch`) and one without (`loiter`), clips over them, and a kind of light that is a `glow`.
const PEER: &str = r#"[
    define(kind: "sf.interact.clip_family", id: "crouch", value: (base: (at: spot, parts: (loop: [(clip: "crouch.idle")])))),
    define(kind: "sf.interact.clip_family", id: "loiter", value: (base: (at: spot))),
    define(kind: "sf.interact.landmark", id: "t_brazier", value: (is: "glow")),
    define(kind: "sf.interact.activity", id: "t.peer", value: (
        bases: ["crouch"], spot: (away_m: (2.0, 3.0)), moves: [(play: "peer.up"), (play: "peer.none"), (rest: (0.5, 0.5))],
    )),
    define(kind: "sf.interact.activity", id: "t.hum", value: (bases: ["loiter"], moves: [(play: "hum.low", length_s: 1.5)])),
    define(kind: "sf.interact.activity", id: "t.glow", value: (
        bases: ["loiter"], roles: {"it": landmark(is: "glow", within_m: 9.0)}, spot: (before: "it", off_m: 1.2),
        moves: [(play: "peer.up")],
    )),
]"#;

/// The room with [`PEER`], its clips running.
fn street() -> App {
    let (mut app, _) = room(PEER);
    app.add_plugins(SfAnimPlugin);
    app
}

fn feet(app: &App, e: Entity) -> Vec3 {
    app.world().get::<Mover>(e).unwrap().loco.position.to_f64().as_vec3()
}

fn clip(app: &App, e: Entity) -> Option<(String, bool)> {
    activity(app, e).and_then(|a| a.clip().map(|(c, once)| (c.to_owned(), once)))
}

fn animator(app: &App, e: Entity) -> &Animator {
    app.world().get(app.world().get::<Mover>(e).unwrap().animator.unwrap()).unwrap()
}

fn gaze(app: &App, e: Entity) -> Option<Part> {
    app.world().get::<WalkerBody>(e).unwrap().driver(Channel::Gaze)
}

/// The loop holds the body at a place some steps off, the clip it has plays over it again and again and has the gaze for as
/// long, the one it has not is left out; the end leaves nothing playing.
#[test]
fn a_spot_plays_its_loop_and_the_clips_over_it() {
    let mut app = street();
    let npc = spawn_npc(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0), biped_asset(&["crouch.idle", "peer.up"]));
    set_stand_ins(&mut app, false);
    app.update();
    let was = feet(&app, npc);
    let id = run_activity(&mut app, NPC, "t.peer");
    assert!(until(&mut app, 12, |app| clip(app, npc).is_some()), "{:?}", results(&app));
    let off = (feet(&app, npc) - was).with_y(0.0).length();
    assert!((1.5..=3.5).contains(&off), "{off} m off");
    let (mut loops, mut plays, mut last) = (0, 0, None);
    for _ in 0..12 * HZ {
        app.update();
        let now = clip(&app, npc);
        match &now {
            Some((c, true)) => {
                assert_eq!(c, "peer.up");
                plays += usize::from(now != last);
            }
            Some((c, false)) => {
                assert_eq!(c, "crouch.idle");
                loops += usize::from(now != last);
            }
            None => {}
        }
        last = now;
    }
    assert!(plays >= 3 && loops >= 3, "{plays} plays, {loops} times the loop between them");
    assert!(until(&mut app, 5, |app| clip(app, npc).is_some_and(|c| c.1)));
    until(&mut app, 1, |app| gaze(app, npc).is_some());
    assert_eq!(gaze(&app, npc), Some(Part::Activity), "the clip moves the head");
    assert!(until(&mut app, 5, |app| clip(app, npc).is_some_and(|c| !c.1)));
    app.update();
    assert_eq!(gaze(&app, npc), None, "the loop does not");

    cancel(&mut app, NPC, id);
    assert!(until(&mut app, 2, |app| !results(app).is_empty()));
    assert_eq!(results(&app), [Ok(Outcome::Ended)]);
    assert!(until(&mut app, 1, |app| standing::free(animator(app, npc))), "nothing plays on");
    assert_eq!(left(&app, npc, NPC), [""; 0]);
}

/// Without the clip the body stands for as long as the record says, and its label says so; with stand-ins off it fails.
#[test]
fn a_clip_a_body_has_not_is_a_stand_in() {
    for on in [true, false] {
        let mut app = street();
        let npc = sitter(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0));
        set_stand_ins(&mut app, on);
        app.update();
        run_activity(&mut app, NPC, "t.hum");
        if !on {
            assert!(until(&mut app, 3, |app| !results(app).is_empty()));
            assert!(matches!(results(&app).as_slice(), [Ok(Outcome::Failed(_))]), "{:?}", results(&app));
            continue;
        }
        let stands = |app: &App| activity(app, npc).and_then(|a| a.stand_in_clip().map(str::to_owned));
        assert!(until(&mut app, 3, |app| stands(app).as_deref() == Some("hum.low")), "{:?}", results(&app));
        let ticks = (0..5 * HZ).take_while(|_| {
            app.update();
            stands(&app).is_some()
        });
        let tenths = ticks.count() * 10 / HZ;
        assert!((13..=17).contains(&tenths), "{tenths} tenths of a second");
        assert!(results(&app).is_empty() && clip(&app, npc).is_none());
    }
}

/// What a part of every body asks for, after the hands' own look.
#[derive(Resource)]
struct Asks(Part, Option<BodyAsk>);

/// Somebody who greets has the body: the clip ends and no other starts till they are done. A light in the hand: none plays.
/// A death leaves none playing.
#[test]
fn a_greeting_a_light_and_a_death_end_the_clip() {
    let mut app = street();
    let npc = spawn_npc(&mut app, NPC, Vec3::new(1.0, 0.0, 1.0), biped_asset(&["crouch.idle", "peer.up"]));
    mortal(&mut app, npc);
    let asks = |asks: Option<Res<Asks>>, mut bodies: Query<&mut WalkerBody>| {
        for mut b in &mut bodies {
            if let Some(a) = &asks {
                b.set(a.0, a.1);
            }
        }
    };
    app.add_systems(FixedUpdate, asks.after(crate::performer::ask_hands).after(sf_people_bevy::directive_drive::DirectiveSystems).before(sf_people_bevy::performer::HostSystems::Activity));
    run_activity(&mut app, NPC, "t.peer");
    assert!(until(&mut app, 15, |app| clip(app, npc).is_some_and(|c| c.1)), "{:?}", results(&app));
    let greet = BodyAsk { strength: Strength::Borrow, needs: Channels::POSE, keeps: Channels::NONE };
    let torch = BodyAsk { strength: Strength::Displace, needs: Channels::NONE, keeps: Channels::HAND_L };
    for (part, ask) in [(Part::Greeting, greet), (Part::Light, torch)] {
        app.insert_resource(Asks(part, Some(ask)));
        until(&mut app, 3, |_| false);
        assert!(clip(&app, npc).is_none() && standing::free(animator(&app, npc)), "{part:?}: {:?} {:?}", clip(&app, npc), app.world().get::<WalkerBody>(npc));
        assert!(activity(&app, npc).is_some());
        app.insert_resource(Asks(part, None));
        assert!(until(&mut app, 8, |app| clip(app, npc).is_some_and(|c| c.1)), "{part:?}: then it goes on: {:?}", results(&app));
    }
    slay(&mut app, npc);
    for _ in 0..HZ {
        app.update();
    }
    assert!(activity(&app, npc).is_none() && standing::free(animator(&app, npc)), "a dead body plays nothing");
}

/// At a landmark: its record says what it is, the bodies stand round it as far off as the activity says, apart from each
/// other by the tunable, and face it. With none about the activity does not start.
#[test]
fn a_landmark_says_where_and_several_have_it() {
    for apart in [None, Some(0.0)] {
        let mut app = street();
        if let Some(m) = apart {
            tune(&mut app, &ACTIVITY_APART_M, m);
        }
        tune(&mut app, &ACTIVITY_FIND_WAIT_S, 0.0);
        let start = Vec3::new(0.0, 0.0, 6.0);
        let npcs = [1, 2, 3].map(|key| spawn_npc(&mut app, key, start, biped_asset(&["peer.up"])));
        app.update();
        light(&mut app, "t_candle", 900, Vec3::new(0.0, 0.0, 3.0));
        app.update();
        run_activity(&mut app, 1, "t.glow");
        assert!(until(&mut app, 2, |app| !results(app).is_empty()));
        assert!(matches!(results(&app).as_slice(), [Err(why)] if why.contains("glow")), "a candle is none: {:?}", results(&app));
        let brazier = Vec3::new(-1.0, 0.0, 6.0) - Vec3::Z * 3.0;
        light(&mut app, "t_brazier", 901, brazier);
        app.update();
        for key in [1, 2, 3] {
            run_activity(&mut app, key, "t.glow");
        }
        // Where each is and faces when its clip begins (the test's clip is a walk: it moves the body).
        let mut began: [Option<(Vec3, f32, Vec3)>; 3] = [None; 3];
        until(&mut app, 20, |app| {
            for (e, b) in npcs.iter().zip(&mut began) {
                if b.is_none() && clip(app, *e).is_some_and(|c| c.1) {
                    *b = Some((feet(app, *e), app.world().get::<Mover>(*e).unwrap().loco.motion.yaw, activity(app, *e).unwrap().stands().unwrap()));
                }
            }
            began.iter().all(Option::is_some)
        });
        let began: Vec<_> = began.into_iter().flatten().collect();
        let near = began.iter().enumerate().any(|(i, a)| began[..i].iter().any(|b| a.2.distance(b.2) < 0.9));
        assert_eq!((began.len() >= 2, near), (true, apart.is_some()), "{began:?} {:?}", results(&app));
        if apart.is_some() {
            continue;
        }
        assert_eq!(began.len(), 3, "{:?}", results(&app));
        let at = home().offset(brazier).to_f64().as_vec3();
        for (feet, yaw, _) in began {
            let to = (at - feet).with_y(0.0);
            let turn = sf_people_bevy::lead_in::wrap(to.x.atan2(to.z) - yaw).abs().to_degrees();
            println!("measurement: {:.2} m from it, {turn:.0} degrees off facing it", to.length());
            assert!((0.8..=1.6).contains(&to.length()) && turn < 45.0, "{} m from it, {turn} degrees off facing it", to.length());
        }
        assert_eq!(seats(&app, npcs[0]), Some(vec![Filled::Landmark(PlacementId(901))]));
    }
}
