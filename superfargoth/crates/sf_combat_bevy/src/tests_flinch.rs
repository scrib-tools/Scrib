//! BG-195: a light hit that poise holds against flinches whoever is struck and changes nothing of the fight.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{ActionClass, CharacterId, TagId};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_camera_bevy::PlayerCamera;
use sf_combat::{Dealt, FlinchTuning, GuardResult, Pool, Side, Tier};

use crate::tests::{app, spawn};
use crate::{CombatSystems, Combatant, FlinchFeel, Flinching, HitLanded};

#[derive(Resource, Default)]
struct Hits(Vec<HitLanded>);

/// Two face to face (`swing`: swinging at each other from the start), both with a pool no light hit breaks; the camera follows the second.
fn duel(on: bool, swing: bool) -> (App, [Entity; 2]) {
    let mut app = app();
    app.insert_resource(FlinchFeel(FlinchTuning { on, ..FlinchTuning::default() })).init_resource::<Hits>();
    let both_swing = |mut chars: Query<&mut ActionCharacter>| {
        for mut c in &mut chars {
            c.command.buttons.pressed.insert(ActionClass::Light);
            c.command.buttons.held.insert(ActionClass::Light);
            c.command.view.yaw = if c.id.0 == 1 { 0.0 } else { std::f32::consts::PI };
        }
    };
    if swing {
        app.add_systems(FixedUpdate, both_swing.after(ActionSystems::Command).before(CombatSystems::Gate));
    }
    app.add_systems(FixedUpdate, (|mut m: MessageReader<HitLanded>, mut out: ResMut<Hits>| out.0.extend(m.read())).after(CombatSystems::Apply));
    let who = [(1, 0.0, 0.0), (2, 1.0, std::f32::consts::PI)].map(|(id, z, yaw)| {
        let e = spawn(&mut app, CharacterId(id), Vec3::new(0.0, 0.0, z), yaw);
        app.world_mut().get_mut::<Combatant>(e).unwrap().fighter.vitals.poise = Some(Pool::full(10_000.0));
        e
    });
    app.world_mut().spawn(PlayerCamera::new(who[1]));
    (app, who)
}

#[test]
fn a_flinch_shows_on_both_and_changes_no_swing_no_step_and_no_aim() {
    let run = |on: bool| {
        let (mut app, who) = duel(on, true);
        let (mut trace, mut top) = (Vec::new(), [0.0_f32; 2]);
        for _ in 0..300 {
            app.update();
            for (i, e) in who.into_iter().enumerate() {
                let w = app.world();
                let (c, a, b) = (w.get::<Combatant>(e).unwrap(), w.get::<ActionCharacter>(e).unwrap(), w.get::<ActionBody>(e).unwrap());
                // The swing's move, clock and landed windows; the root's place; the command with its view.
                trace.push(format!("{:?} {:?} {:?} {:?} {:?} {}", c.fight, c.fighter.vitals, a.state, a.command, b.loco.position, b.loco.motion.yaw));
                if let Some(f) = w.get::<Flinching>(e) {
                    top[i] = f.0.weights().into_iter().fold(top[i], f32::max);
                }
            }
        }
        let hits = std::mem::take(&mut app.world_mut().resource_mut::<Hits>().0);
        (trace, top, hits, app.world_mut().query::<&Flinching>().iter(app.world()).count())
    };
    let (fight, top, hits, _) = run(true);
    let (same, none, ..) = run(false);
    assert!(who_was_struck(&hits), "both struck, poise held: {hits:?}");
    assert!(top.iter().all(|t| *t > 0.2), "both flinch: {top:?}");
    assert!(none.iter().all(|t| *t <= 0.0), "off: nobody");
    assert!(fight == same, "the fight with and without flinches is the same to the bit");
}

fn who_was_struck(hits: &[HitLanded]) -> bool {
    let light = |h: &&HitLanded| h.tier == Tier::Additive && h.guard == GuardResult::Unguarded;
    hits.iter().filter(light).any(|h| hits.iter().filter(light).any(|o| o.defender != h.defender))
}

/// A held guard has its own answer: no flinch. An unguarded one ends, and its marker goes.
#[test]
fn a_guarded_hit_does_not_flinch_and_a_flinch_ends() {
    let (mut app, [attacker, defender]) = duel(true, false);
    let mut blow = |guard, frames| {
        app.world_mut().write_message(HitLanded {
            attacker, defender, guard, hit: 0, point: sf_coords::WorldPos::ORIGIN, kind: TagId::of("zorp"), tier: Tier::Additive, side: Side::Left, feel: TagId::of("zorp"),
            credit: None, damage: Dealt::default(), buildup: Dealt::default(), push: 0.0, note: None, token: None, raw: 0.0, absorbed: 0.0,
        });
        (0..frames).for_each(|_| app.update());
        app.world().get::<Flinching>(defender).is_some()
    };
    assert!(!blow(GuardResult::Held, 3) && !blow(GuardResult::Broken, 3));
    assert!(blow(GuardResult::Unguarded, 3));
    assert!(!blow(GuardResult::Held, 60), "it ended");
}
