//! A fighter goes to a target it cannot walk straight to: the yard, the bodies and the links of [`crate::link_cross_tests`],
//! this module's chase over the fight's own steer, and a stand-in brain that puts the steer on the stick.

use std::collections::BTreeSet;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::{Command, MoveKind};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, Operated};
use sf_ai::{CombatMethod, CombatTarget};
use sf_combat_bevy::npc::{NpcLook, NpcSteer};
use sf_controller_bevy::ControllerSystems;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{QueryFilter, TraverseKind};
use sf_nav_bevy::NavCorridor;
use sf_tunables_bevy::{SetBy, SetTunable};

use crate::chase::AiChase;
use crate::fighter::{arrive, engage_fighters, standoff};
use crate::link_cross::{Crossing, LinkCrossSettings};
use crate::link_cross_tests::{Block, block, feet, kind, ledge, loc, walker, yard_with};
use crate::sight::AiPerceptClock;
use crate::sight_tests::{CHEST, EYE, HEAD, PLAYER, Walls};
use crate::{AiActor, AiCombat, AiCombatConfig, AiConcernPlugin, AiDamaged, AiFighterConfig, AiFighterSystems, AiObserver, AiSightPlugin, Perceivable};

const RING_M: f32 = 1.5;

/// The brain's part of the seam: its steer on the stick, unless something else operates the body.
#[allow(clippy::needless_pass_by_value)]
fn obey(tick: Res<ActionTick>, mut bodies: Query<(&mut ActionCharacter, &ActionBody, &NpcSteer), Without<Operated>>) {
    for (mut c, body, steer) in &mut bodies {
        let to = body.loco.position.delta_f32(steer.to);
        c.command = Command::empty(tick.0);
        c.command.stick = glam::Vec2::new(to.x, to.z).normalize_or_zero() * steer.gait;
    }
}

fn game_order(app: &mut App) {
    app.configure_sets(FixedUpdate, (AiFighterSystems.after(ActionSystems::Move), ControllerSystems::Drive.after(ActionSystems::Move)))
        .add_systems(FixedUpdate, obey.in_set(ActionSystems::Command));
}

/// The yard with fighters that chase; their fights are the test's own ([`fighter`]).
fn yard(blocks: &[Block], kinds: &[TraverseKind]) -> App {
    let mut app = yard_with(blocks, &[], kinds);
    game_order(&mut app);
    let count = |mut clock: ResMut<AiPerceptClock>| clock.tick += 1;
    app.init_resource::<AiFighterConfig>()
        .init_resource::<AiCombatConfig>()
        .insert_resource(AiPerceptClock { tick: 0, tick_s: 1.0 / 60.0 })
        .add_systems(FixedUpdate, (count, engage_fighters).chain().in_set(AiFighterSystems));
    crate::chase::add(&mut app);
    app.world_mut().resource_mut::<LinkCrossSettings>().fighters = true;
    app
}

/// The player at `at`, who stands until its corridor gets another goal.
fn player(app: &mut App, at: Vec3) -> Entity {
    let e = walker(app, 1, at, at);
    app.world_mut().entity_mut(e).insert(Perceivable { target: PLAYER, chest_m: CHEST, head_m: HEAD });
    e
}

/// A fighter at `at` engaged with the player at `to`.
fn fighter(app: &mut App, at: Vec3, to: Vec3) -> Entity {
    let e = walker(app, 2, at, at);
    let fight = AiCombat {
        target: CombatTarget { target: PLAYER, since_tick: 0 },
        method: CombatMethod::Engage,
        goal: WorldPos::ORIGIN.offset(to),
        ring_m: RING_M,
        barked: true,
    };
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().clear_goal();
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(2)), fight));
    e
}

#[derive(Debug, Default)]
struct Went {
    met: bool,
    moves: Vec<MoveKind>,
    crossed: bool,
    /// Paths it asked.
    paths: usize,
}

/// Up to `ticks`, until the fighter stands at its ring beside the target, at its height.
fn chase(app: &mut App, who: Entity, target: Entity, ticks: u32) -> Went {
    let (mut went, mut asked) = (Went::default(), BTreeSet::new());
    for _ in 0..ticks {
        app.update();
        let w = app.world();
        let k = kind(app, who);
        if went.moves.last() != Some(&k) {
            went.moves.push(k);
        }
        went.crossed |= w.get::<Crossing>(who).is_some();
        asked.extend(w.get::<NavCorridor>(who).unwrap().pending);
        let to = feet(app, target) - feet(app, who);
        // The stick fades out toward the ring, so it comes near it, not onto it.
        if to.with_y(0.0).length() < RING_M + 0.3 && to.y.abs() < 0.3 && k == MoveKind::Locomotion {
            went.met = true;
            break;
        }
    }
    went.paths = asked.len();
    went
}

#[test]
fn a_fighter_climbs_to_a_target_on_a_ledge() {
    let mut app = yard(&ledge(2.0), &[TraverseKind::Mantle]);
    let up = Vec3::new(13.0, 2.0, 4.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), up);
    let went = chase(&mut app, e, target, 1200);
    assert!(went.met && went.moves.contains(&MoveKind::Traversal), "{went:?} at {}", feet(&app, e));
}

#[test]
fn a_fighter_drops_to_a_target_below() {
    let mut app = yard(&ledge(2.5), &[TraverseKind::Drop]);
    let down = Vec3::new(3.0, 0.0, 4.0);
    let target = player(&mut app, down);
    let e = fighter(&mut app, Vec3::new(14.0, 2.5, 4.0), down);
    let went = chase(&mut app, e, target, 1200);
    assert!(went.met && went.crossed && went.moves.contains(&MoveKind::Air) && !went.moves.contains(&MoveKind::Traversal), "{went:?} at {}", feet(&app, e));
}

/// One without moves of its own takes the steps at the side, and looks where it goes on the way.
#[test]
fn a_fighter_that_may_use_no_link_goes_round_by_the_steps() {
    let blocks = [
        block(0.0, 0.0, 24.0, 8.0, 0.0),
        block(12.0, 0.0, 24.0, 8.0, 1.0),
        block(9.0, 0.0, 12.0, 2.0, 0.33),
        block(10.0, 0.0, 12.0, 2.0, 0.66),
    ];
    let mut app = yard(&blocks, &[TraverseKind::Mantle]);
    let up = Vec3::new(16.0, 1.0, 6.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(8.0, 0.0, 6.0), up);
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().filter = QueryFilter::default();
    let looks = (0..60).any(|_| {
        app.update();
        let at = feet(&app, e);
        app.world().get::<NpcLook>(e).is_some_and(|l| (WorldPos::ORIGIN.delta_f32(l.0) - at).z < -0.5)
    });
    assert!(looks, "it looks toward the steps, not at its target");
    let went = chase(&mut app, e, target, 1200);
    assert!(went.met && !went.crossed, "{went:?} at {}", feet(&app, e));
    for _ in 0..60 {
        app.update();
    }
    let w = app.world();
    assert!(w.get::<NpcLook>(e).is_none() && w.get::<NavCorridor>(e).unwrap().goal.is_none(), "straight again beside its target");
}

/// The mesh goes on under a bridge as far as the target on it, but not to its height.
#[test]
fn the_ground_under_a_bridge_is_no_straight_way_to_a_target_on_it() {
    let bridge = (Vec3::new(4.0, 2.2, 0.0), Vec3::new(8.0, 2.5, 8.0));
    let mut app = yard(&[block(0.0, 0.0, 24.0, 8.0, 0.0), block(8.0, 0.0, 24.0, 8.0, 2.5), bridge], &[]);
    let up = Vec3::new(6.0, 2.5, 4.0);
    player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(2.0, 0.0, 4.0), up);
    for _ in 0..5 {
        app.update();
    }
    assert!(app.world().get::<NavCorridor>(e).unwrap().goal.is_some());
}

#[test]
fn on_clear_ground_a_fighter_keeps_to_its_fights_own_steer() {
    let mut app = yard(&[block(0.0, 0.0, 24.0, 8.0, 0.0)], &[]);
    let to = Vec3::new(16.0, 0.0, 5.0);
    let target = player(&mut app, to);
    let e = fighter(&mut app, Vec3::new(4.0, 0.0, 3.0), to);
    for _ in 0..360 {
        app.update();
        let w = app.world();
        let at = |e| w.get::<ActionBody>(e).unwrap().loco.position;
        let own = arrive(at(e), standoff(at(e), at(target), RING_M), AiFighterConfig::default().arrive_m);
        assert_eq!(w.get::<NpcSteer>(e), Some(&own));
        assert!(w.get::<NavCorridor>(e).unwrap().goal.is_none() && w.get::<NpcLook>(e).is_none());
    }
    let off = (feet(&app, e) - feet(&app, target)).length();
    assert!(off < RING_M + 0.3, "{off}");
}

#[test]
fn a_fighter_follows_a_target_that_runs_on_and_asks_few_paths() {
    let mut app = yard(&ledge(2.0), &[TraverseKind::Mantle]);
    let up = Vec3::new(12.0, 2.0, 4.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), up);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().set_goal(loc(up + Vec3::X * 6.0));
    let went = chase(&mut app, e, target, 1500);
    let moved = (feet(&app, target) - up).length();
    assert!(went.met && moved > 5.0, "{went:?}, the target moved {moved}");
    #[allow(clippy::cast_precision_loss)]
    let paths = went.paths as f32;
    assert!(paths <= moved + 2.0, "{paths} paths for {moved} m");
}

#[test]
fn without_the_switch_a_fighter_stays_below() {
    let mut app = yard(&ledge(2.0), &[TraverseKind::Mantle]);
    app.world_mut().resource_mut::<LinkCrossSettings>().fighters = false;
    let up = Vec3::new(13.0, 2.0, 4.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), up);
    let went = chase(&mut app, e, target, 900);
    assert!(!went.met && !went.crossed && went.paths == 0 && feet(&app, e).y < 0.05, "{went:?}");
    assert!(app.world().get::<AiChase>(e).is_none());
}

/// A fight that ends leaves the corridor empty and nothing of the chase on the body, and a goal another owner gave it alone.
#[test]
fn a_chase_that_ends_takes_only_its_own_goal() {
    for other in [false, true] {
        let mut app = yard(&ledge(2.0), &[TraverseKind::Mantle]);
        let up = Vec3::new(13.0, 2.0, 4.0);
        player(&mut app, up);
        let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), up);
        for _ in 0..30 {
            app.update();
        }
        assert!(app.world().get::<NavCorridor>(e).unwrap().goal.is_some() && app.world().get::<NpcLook>(e).is_some());
        let home = loc(Vec3::new(2.0, 0.0, 2.0));
        if other {
            app.world_mut().get_mut::<NavCorridor>(e).unwrap().set_goal(home.clone());
        }
        app.world_mut().entity_mut(e).remove::<AiCombat>();
        app.update();
        let w = app.world();
        assert_eq!(w.get::<NavCorridor>(e).unwrap().goal, other.then_some(home));
        assert!(w.get::<AiChase>(e).is_none() && w.get::<NpcLook>(e).is_none() && w.get::<NpcSteer>(e).is_none());
    }
}

/// The path leads to where the target last stood, not to where it is in a jump.
#[test]
fn a_target_in_the_air_is_chased_to_where_it_stood() {
    let mut app = yard(&ledge(2.0), &[TraverseKind::Mantle]);
    let up = Vec3::new(13.0, 2.0, 4.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), up);
    let asked = |app: &App| app.world().get::<NavCorridor>(e).unwrap().goal.clone().map(|g| WorldPos::ORIGIN.delta_f32(g.pos));
    for _ in 0..5 {
        app.update();
    }
    let first = asked(&app).expect("a path");
    for _ in 0..40 {
        let mut body = app.world_mut().get_mut::<ActionBody>(target).unwrap();
        body.loco.position = WorldPos::ORIGIN.offset(up + Vec3::new(0.0, 3.5, 2.0));
        body.loco.grounded = None;
        app.update();
        assert_eq!(asked(&app), Some(first));
    }
}

/// The whole drive over the yard: a hit fighter decides for itself, and both tunables come from the store.
fn driven(overrides: &[(&str, &str)]) -> (App, Entity, Entity) {
    let mut app = yard_with(&ledge(2.0), &[], &[TraverseKind::Mantle]);
    game_order(&mut app);
    app.init_resource::<Walls>().add_plugins((AiSightPlugin::<Walls>::default(), AiConcernPlugin::<Walls>::default()));
    app.update();
    for (name, value) in overrides {
        app.world_mut().write_message(SetTunable::new(*name, *value, SetBy::Console));
    }
    app.update();
    let target = player(&mut app, Vec3::new(6.0, 0.0, 4.0));
    let from = Vec3::new(3.0, 0.0, 4.0);
    let e = walker(&mut app, 2, from, from);
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().clear_goal();
    app.world_mut().entity_mut(e).insert((AiActor(ActorKey(2)), AiObserver { eye_m: EYE }));
    app.update();
    app.world_mut().write_message(AiDamaged { victim: e, by: Some(target), at: WorldPos::ORIGIN.offset(from), harm: 0.2 });
    for _ in 0..60 {
        app.update();
    }
    assert!(app.world().get::<AiCombat>(e).is_some_and(|f| f.method == CombatMethod::Engage));
    (app, e, target)
}

/// Ticks until the chase follows a path, once the target is on the ledge.
fn ticks_to_a_path(overrides: &[(&str, &str)]) -> Option<usize> {
    let (mut app, e, target) = driven(overrides);
    let up = WorldPos::ORIGIN.offset(Vec3::new(12.0, 2.0, 4.0));
    app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(up, 0.0);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    (0..240).position(|_| {
        app.update();
        app.world().get::<NavCorridor>(e).unwrap().goal.is_some()
    })
}

#[test]
fn the_switch_and_the_time_between_looks_bind_from_the_store() {
    const ON: (&str, &str) = ("ai.nav.link.fighters", "true");
    assert_eq!(ticks_to_a_path(&[]), None, "off by default");
    let soon = ticks_to_a_path(&[ON]).expect("a look a quarter second later at most");
    assert!(soon <= 16, "{soon}");
    // Looks at 0, 2 s and 4 s after the fight began: the target went up 1 s into it.
    let late = ticks_to_a_path(&[ON, ("ai.combat.chase_look_s", "2")]).expect("the next look");
    assert!((40..=130).contains(&late), "{late}");
}
