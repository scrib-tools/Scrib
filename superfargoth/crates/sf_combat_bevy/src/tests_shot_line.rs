//! A shooter and what is between it and its target (combat-delivery.md "Ranged fighters (C8e)", "Line"), headless: the shooting
//! harness ([`crate::tests_npc_shot`]) with a wall that can be taken away and somebody who steps in.

use bevy_app::App;
use bevy_ecs::prelude::*;
use bevy_math::Vec3;
use sf_action::{CharacterId, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::lead::LOST_HOLD_S;
use sf_combat::sf_tunables::Def;
use sf_controller::{GroundHit, GroundProbe, ProbeQuery, SurfaceId};
use sf_coords::WorldPos;
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use crate::npc::NpcTuning;
use crate::projectile::SfProjectilePlugin;
use crate::shot_line::ShotLine;
use crate::tests::spawn;
use crate::tests_npc_shot::{DRAW, TABLE, archer, off, playing, range_with, shots};

/// A wall across Z, if any. The target stands at 0, the archer at 15 m.
#[derive(Resource)]
struct Wall(Option<f32>);

impl GroundProbe for Wall {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        for (q, o) in queries.iter().zip(out) {
            let from = WorldPos::ORIGIN.delta_f32(q.origin).z;
            let far = self.0.map(|z| (z - from) / q.dir.z).filter(|d| (0.0..=q.max).contains(d));
            *o = far.map(|d| GroundHit::new(q.origin.offset(q.dir * d), Vec3::Z, d, SurfaceId::default()));
        }
    }
}

fn range(wall: Option<f32>) -> (App, Entity) {
    let mut app = range_with(DRAW, TABLE);
    app.insert_resource(Wall(wall)).add_plugins(SfProjectilePlugin::<Wall>::default());
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    (app, e)
}

/// Ticks until `done`, `n` at most; whether it was.
fn until(app: &mut App, n: usize, done: impl Fn(&App) -> bool) -> bool {
    (0..n).any(|_| {
        app.update();
        done(app)
    })
}

/// Somebody else between the two, `x` m beside the line.
fn friend(app: &mut App, x: f32) -> Entity {
    spawn(app, CharacterId(9), Vec3::new(x, 0.0, 4.0), 0.0)
}

fn step_to(app: &mut App, who: Entity, x: f32) {
    app.world_mut().get_mut::<ActionBody>(who).unwrap().loco.position = WorldPos::ORIGIN.offset(Vec3::new(x, 0.0, 4.0));
}

#[test]
fn behind_a_wall_it_comes_closer_and_draws_once_the_wall_is_gone() {
    let (mut app, e) = range(Some(3.0));
    assert!(!until(&mut app, 400, |a| playing(a, e, "draw")), "no draw into the wall");
    assert!(app.world().get::<ShotLine>(e).is_some_and(|l| l.world && !l.ally));
    assert!(off(&app, e) < 14.0, "it comes closer: {} m", off(&app, e));
    app.world_mut().resource_mut::<Wall>().0 = None;
    assert!(until(&mut app, 60, |a| playing(a, e, "draw")));
    assert!(until(&mut app, 120, |a| shots(a).len() == 1));
}

#[test]
fn a_wall_that_comes_up_in_the_draw_is_waited_for_and_then_shot_at() {
    let (mut app, e) = range(None);
    assert!(until(&mut app, 30, |a| playing(a, e, "draw")));
    app.world_mut().resource_mut::<Wall>().0 = Some(3.0);
    // The wait of a second is over before the draw's 75 ticks are, so only those count.
    assert!(until(&mut app, 120, |a| shots(a).len() == 1), "it shoots where it last saw it");

    // Lost late in the draw: the whole wait is seen.
    let (mut app, e) = range(None);
    assert!(until(&mut app, 30, |a| playing(a, e, "draw")));
    assert!(!until(&mut app, 66, |a| !playing(a, e, "draw")));
    app.world_mut().resource_mut::<Wall>().0 = Some(3.0);
    assert!(!until(&mut app, 58, |a| !shots(a).is_empty()), "it waits");
    assert!(until(&mut app, 30, |a| shots(a).len() == 1), "a second at most");
}

#[test]
fn it_never_shoots_past_a_friend() {
    let (mut app, e) = range(None);
    friend(&mut app, 0.0);
    assert!(!until(&mut app, 900, |a| playing(a, e, "draw") || !shots(a).is_empty()));
    assert!(app.world().get::<ShotLine>(e).is_some_and(|l| l.ally && !l.world));

    // Clear of the line by more than the margin and its own width.
    let (mut app, _) = range(None);
    friend(&mut app, 1.5);
    assert!(until(&mut app, 200, |a| shots(a).len() == 1));
}

#[test]
fn a_friend_who_steps_in_during_the_draw_ends_it_without_a_shot() {
    let (mut app, e) = range(None);
    let friend = friend(&mut app, 3.0);
    assert!(until(&mut app, 30, |a| playing(a, e, "draw")));
    step_to(&mut app, friend, 0.0);
    assert!(!until(&mut app, 58, |a| !playing(a, e, "draw")), "it holds on for a second");
    let rolls = |a: &App| !playing(a, e, "draw") && a.world().get::<ActionCharacter>(e).unwrap().state.mov != RuleKey::of("loco");
    assert!(until(&mut app, 20, rolls), "then it dodges out of it");
    assert!(!playing(&app, e, "loose") && shots(&app).is_empty(), "the arrow stays");
}

/// [`range`] with `tunable` set to `value` through the store, as the console does.
fn range_set(wall: Option<f32>, tunable: &str, value: impl ToString) -> (App, Entity) {
    let mut app = range_with(DRAW, TABLE);
    app.add_plugins(TunablesPlugin).insert_resource(Wall(wall)).add_plugins(SfProjectilePlugin::<Wall>::default());
    app.world_mut().write_message(SetTunable::new(tunable.to_owned(), value.to_string(), SetBy::Console));
    app.update();
    let e = archer(&mut app, 3, Vec3::Z * 15.0);
    (app, e)
}

#[test]
fn an_override_changes_how_often_it_looks_for_what_is_in_the_way() {
    for every in [1, 6, 25] {
        let (mut app, e) = range_set(Some(3.0), "combat.delivery.ranged.los_every_ticks", every);
        let mut sees = |wall: Option<f32>| {
            app.world_mut().resource_mut::<Wall>().0 = wall;
            (1..100).find(|_| {
                app.update();
                app.world().get::<ShotLine>(e).is_some_and(|l| l.world == wall.is_some())
            })
        };
        sees(Some(3.0));
        sees(None);
        assert_eq!(sees(Some(3.0)), Some(every), "from one look to the next");
    }
}

#[test]
fn an_override_changes_how_wide_a_berth_it_gives_a_friend() {
    for (clear_m, shoots) in [(0.4, true), (2.0, false)] {
        let (mut app, _) = range_set(None, "combat.delivery.ranged.ally_clear_m", clear_m);
        friend(&mut app, 1.5);
        assert_eq!(until(&mut app, 200, |a| shots(a).len() == 1), shoots, "{clear_m} m");
    }
}

#[test]
fn an_override_changes_how_long_it_holds_on_for_a_lost_target() {
    for (hold_s, shoots) in [(1.0, false), (0.2, true)] {
        let (mut app, e) = range(None);
        // The host rebuilds this one from its store.
        let read = |d: &Def<f32>| if d.name() == LOST_HOLD_S.name() { hold_s } else { d.default_value() };
        app.insert_resource(NpcTuning::from_values(read, |d: &Def<u32>| d.default_value()));
        assert!(until(&mut app, 60, |a| playing(a, e, "draw")));
        assert!(!until(&mut app, 66, |a| !playing(a, e, "draw")));
        app.world_mut().resource_mut::<Wall>().0 = Some(3.0);
        assert_eq!(until(&mut app, 45, |a| shots(a).len() == 1), shoots, "{hold_s} s");
    }
}
