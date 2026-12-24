//! A fighter goes to a target it cannot walk straight to: the yard, the bodies and the links of [`crate::link_cross_tests`],
//! this module's chase over the fight's own steer, and a stand-in brain that puts the steer on the stick.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use glam::Vec3;
use sf_action::{Command, MoveKind};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems, ActionTick, Operated};
use sf_ai::{CombatMethod, CombatTarget, PerceptTarget};
use sf_combat::npc::{MoveReach, NpcIntent, Standing};
use sf_combat_bevy::npc::{FighterIntent, NpcBrain, NpcEngage, NpcLook, NpcSteer, NpcTuning};
use sf_controller::MoverMode;
use sf_controller_bevy::ControllerSystems;
use sf_coords::WorldPos;
use sf_ids::ActorKey;
use sf_nav::{ClassTiling, QueryFilter, RegionFrame, RingLayout, TileKey, TileState, TraverseKind};
use sf_nav_bevy::{BakedNavRing, NavCorridor};
use sf_tunables_bevy::{SetBy, SetTunable};

use crate::chase::AiChase;
use crate::fighter::{arrive, engage_fighters, standoff};
use crate::link_cross::{Crossing, LinkCrossSettings};
use crate::link_cross_tests::{Block, H, ws, block, feet, kind, ledge, loc, walker, yard_with};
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
    yard_and(blocks, &[], kinds)
}

/// [`yard`] with blocks the navmesh knows nothing of.
fn yard_and(blocks: &[Block], unseen: &[Block], kinds: &[TraverseKind]) -> App {
    let mut app = yard_with(blocks, unseen, kinds);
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
    driven_in(&ledge(2.0), overrides)
}

fn driven_in(blocks: &[Block], overrides: &[(&str, &str)]) -> (App, Entity, Entity) {
    let mut app = yard_with(blocks, &[], &[TraverseKind::Mantle]);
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

/// How far a fighter backs off in these tests: the yard is 24 m long.
const BACK_M: f32 = 6.0;

fn backs_off_by(app: &mut App, back_m: f32) {
    app.world_mut().resource_mut::<AiCombatConfig>().0.unreachable_back_m = back_m;
}

fn off(app: &App, a: Entity, b: Entity) -> f32 {
    (feet(app, a) - feet(app, b)).with_y(0.0).length()
}

/// `ticks` of standing still facing whom it fights, off by `back_m` at least; the paths asked meanwhile.
fn stands_off(app: &mut App, e: Entity, target: Entity, back_m: f32, ticks: usize) -> usize {
    let (at, mut asked) = (feet(app, e), BTreeSet::new());
    for tick in 0..ticks {
        app.update();
        let gone = (feet(app, e) - at).length();
        assert!(gone < 0.3 && off(app, e, target) >= back_m - 0.3, "tick {tick}: moved {gone}, {} off", off(app, e, target));
        let w = app.world();
        // No look of its own: the fight turns it to whom it is engaged with.
        assert!(w.get::<NpcLook>(e).is_none() && w.get::<NpcSteer>(e).is_some_and(|s| s.gait == 0.0));
        assert!(w.get::<NpcEngage>(e).is_some_and(|g| g.target.is_some()));
        asked.extend(w.get::<NavCorridor>(e).unwrap().pending);
    }
    asked.len()
}

/// Runs until the fighter stands off, `back_m` away.
fn backs_off(app: &mut App, e: Entity, target: Entity, back_m: f32) {
    let done = (0..600).any(|_| {
        app.update();
        off(app, e, target) >= back_m - 0.1 && app.world().get::<NpcSteer>(e).is_some_and(|s| s.gait == 0.0)
    });
    assert!(done, "{} off at {}", off(app, e, target), feet(app, e));
    for _ in 0..30 {
        app.update();
    }
}

/// It goes back and waits, asking again now and then, and is there at once when its target comes down.
#[test]
fn a_fighter_with_no_way_up_backs_off_and_waits_until_its_target_comes_down() {
    let mut app = yard(&ledge(3.5), &[TraverseKind::Mantle]);
    backs_off_by(&mut app, BACK_M);
    let target = player(&mut app, Vec3::new(9.0, 3.5, 4.0));
    let e = fighter(&mut app, Vec3::new(6.0, 0.0, 4.0), Vec3::new(9.0, 3.5, 4.0));
    backs_off(&mut app, e, target, BACK_M);
    let asked = stands_off(&mut app, e, target, BACK_M, 420);
    assert!((2..=3).contains(&asked), "{asked} paths in 7 s, one per ai.combat.reposition_wait_s");

    let down = WorldPos::ORIGIN.offset(Vec3::new(6.5, 0.0, 4.0));
    app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(down, 0.0);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    let went = chase(&mut app, e, target, 360);
    assert!(went.met, "{} off", off(&app, e, target));
}

/// Nearer than it wants when there is no more room.
#[test]
fn a_fighter_backs_off_no_farther_than_the_ground_goes() {
    let mut app = yard(&ledge(3.5), &[]);
    let target = player(&mut app, Vec3::new(9.0, 3.5, 4.0));
    let e = fighter(&mut app, Vec3::new(6.0, 0.0, 4.0), Vec3::new(9.0, 3.5, 4.0));
    // 8 m of ground below the ledge, 12 m wanted.
    for _ in 0..360 {
        app.update();
    }
    let far = off(&app, e, target);
    assert!(far > 4.0, "{far}");
    let _ = stands_off(&mut app, e, target, far, 420);
}

/// The path to a target on a rock without a navmesh is a whole one, to the ground beside it.
#[test]
fn a_target_on_a_rock_the_navmesh_does_not_know_is_out_of_reach() {
    let mut app = yard_and(&[block(0.0, 0.0, 24.0, 8.0, 0.0)], &[block(11.0, 3.0, 13.0, 5.0, 2.0)], &[]);
    backs_off_by(&mut app, BACK_M);
    let up = Vec3::new(12.0, 2.0, 4.0);
    let target = player(&mut app, up);
    let e = fighter(&mut app, Vec3::new(9.0, 0.0, 4.0), up);
    backs_off(&mut app, e, target, BACK_M);
    let _ = stands_off(&mut app, e, target, BACK_M, 300);
}

/// Off to the side of the mesh, at the same height, but farther than the ring from any place it can stand.
#[test]
fn a_target_past_the_edge_of_the_navmesh_is_out_of_reach() {
    let mut app = yard_and(&[block(0.0, 0.0, 14.0, 8.0, 0.0)], &[block(14.0, 0.0, 24.0, 8.0, 0.0)], &[]);
    backs_off_by(&mut app, BACK_M);
    let there = Vec3::new(15.4, 0.0, 4.0);
    let target = player(&mut app, there);
    let e = fighter(&mut app, Vec3::new(12.0, 0.0, 4.0), there);
    app.world_mut().get_mut::<AiCombat>(e).unwrap().ring_m = 1.0;
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    backs_off(&mut app, e, target, BACK_M);
}

/// The table of the yard's navmesh tile, `(0, 0)`, and of the next one along X, which is `next`.
fn tiles(app: &mut App, next: TileState) {
    if !app.world().contains_resource::<BakedNavRing>() {
        let dir = tempfile::tempdir().unwrap();
        let layout = RingLayout {
            classes: vec![ClassTiling { class: H, tile_size: 24.0 }],
            regions: BTreeMap::new(),
            default_regions: vec![RegionFrame { region: 0, origin: WorldPos::ORIGIN }],
        };
        let store = sf_bake::Store::open(dir.path()).unwrap();
        app.insert_resource(BakedNavRing::new(store, Arc::default(), layout, None));
    }
    let mut ring = app.world_mut().resource_mut::<BakedNavRing>();
    for (x, state) in [(0, TileState::Resident), (1, next)] {
        ring.ring_mut().settle(TileKey { ws: ws(), class: H, region: 0, x, z: 0 }, state);
    }
}

/// Its way ends where the next tile of navmesh is still being built: it stands there, and has no way only once that tile
/// can't come.
#[test]
fn a_fighter_waits_at_a_tile_being_built_and_has_no_way_when_the_build_fails() {
    let mut app = yard_and(&[block(0.0, 0.0, 24.0, 8.0, 0.0)], &[block(24.0, 0.0, 40.0, 8.0, 0.0)], &[]);
    tiles(&mut app, TileState::Building);
    let there = Vec3::new(32.0, 0.0, 4.0);
    let target = player(&mut app, there);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    let e = fighter(&mut app, Vec3::new(14.0, 0.0, 4.0), there);
    let refused = |app: &App| {
        let now = app.world().resource::<AiPerceptClock>().tick;
        app.world().get::<AiChase>(e).unwrap().found_no_way(PLAYER, WorldPos::ORIGIN.offset(there), now, 1.0)
    };
    for tick in 0..600 {
        app.update();
        assert!(!refused(&app), "tick {tick}");
    }
    let at = feet(&app, e);
    assert!((19.0..26.0).contains(&at.x), "{at}: it stands where its way ends");
    tiles(&mut app, TileState::Failed);
    assert!((0..120).any(|_| {
        app.update();
        refused(&app)
    }));
}

/// Jumps on the flat, over and over: another height is not another place.
#[test]
fn a_jumping_target_never_makes_a_fighter_back_off() {
    let mut app = yard(&[block(0.0, 0.0, 24.0, 8.0, 0.0)], &[]);
    let at = Vec3::new(12.0, 0.0, 4.0);
    let target = player(&mut app, at);
    let e = fighter(&mut app, Vec3::new(4.0, 0.0, 4.0), at);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    for _ in 0..5 {
        app.update();
    }
    for tick in 0..480 {
        let up = (f32::from(u16::try_from(tick % 60).unwrap()) / 60.0 * std::f32::consts::PI).sin() * 2.0;
        let mut body = app.world_mut().get_mut::<ActionBody>(target).unwrap();
        body.loco.position = WorldPos::ORIGIN.offset(at + Vec3::Y * up);
        if up > 0.01 {
            body.loco.grounded = None;
        }
        app.update();
        let w = app.world();
        let seen = w.get::<ActionBody>(target).unwrap().loco.position;
        assert!(!w.get::<AiChase>(e).is_some_and(|c| c.found_no_way(PLAYER, seen, 0, 1.0)), "tick {tick}");
        assert!(tick < 360 || off(&app, e, target) < RING_M + 0.3, "tick {tick}: {} off", off(&app, e, target));
    }
}

/// While others have their turn it waits round the corner instead of walking up to its target.
#[test]
fn a_waiting_fighter_without_a_clear_view_holds_its_ring() {
    const WAIT_M: f32 = 4.0;
    for holds in [true, false] {
        // A wall across the yard with a gap at its side.
        let wall = [block(0.0, 0.0, 24.0, 8.0, 0.0), block(10.0, 0.0, 10.6, 6.5, 3.0)];
        let mut app = yard(&wall, &[]);
        let at = Vec3::new(12.0, 0.0, 4.0);
        let target = player(&mut app, at);
        let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), at);
        let intent = if holds { NpcIntent::Wait { ring_m: WAIT_M } } else { NpcIntent::Close { to_m: RING_M } };
        app.world_mut().entity_mut(e).insert(FighterIntent(Some(intent)));
        let mut nearest = f32::INFINITY;
        for _ in 0..600 {
            app.update();
            nearest = nearest.min(off(&app, e, target));
        }
        assert_eq!(nearest > WAIT_M - 0.8, holds, "{nearest}");
        assert!(nearest < WAIT_M + 0.1, "{nearest}");
    }
}

/// How far a fighter goes from a target out of reach.
fn backed_m(overrides: &[(&str, &str)]) -> f32 {
    let (mut app, e, target) = driven_in(&ledge(3.5), overrides);
    app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::new(9.0, 3.5, 4.0)), 0.0);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    for _ in 0..300 {
        app.update();
    }
    off(&app, e, target)
}

#[test]
fn how_far_it_backs_off_binds_from_the_store() {
    const ON: (&str, &str) = ("ai.nav.link.fighters", "true");
    let near = backed_m(&[ON, ("ai.combat.unreachable_back_m", "4")]);
    let far = backed_m(&[ON, ("ai.combat.unreachable_back_m", "7")]);
    assert!((3.7..5.5).contains(&near) && far > 6.7, "{near}, {far}");
}

/// Two it is hostile to: it leaves the near one it has no way to for the other, and only with the switch.
#[test]
fn a_fighter_turns_from_a_target_it_cannot_reach_to_one_it_can() {
    for on in ["true", "false"] {
        let (mut app, e, _) = driven_in(&ledge(3.5), &[("ai.nav.link.fighters", on)]);
        let other = PerceptTarget::Actor(ActorKey(3));
        let to = Vec3::new(1.0, 0.0, 6.5);
        let third = walker(&mut app, 3, to, to);
        app.world_mut().entity_mut(third).insert((AiActor(ActorKey(3)), Perceivable { target: other, chest_m: CHEST, head_m: HEAD }));
        let target = {
            let w = app.world_mut();
            w.query_filtered::<Entity, With<Perceivable>>().iter(w).find(|&p| w.get::<Perceivable>(p).unwrap().target == PLAYER).unwrap()
        };
        app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::new(9.0, 3.5, 4.0)), 0.0);
        app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
        let at = app.world().get::<ActionBody>(e).unwrap().loco.position;
        app.world_mut().write_message(AiDamaged { victim: e, by: Some(third), at, harm: 0.2 });
        let turned = (0..180).any(|_| {
            app.update();
            app.world().get::<AiCombat>(e).is_some_and(|f| f.target.target == other)
        });
        assert_eq!(turned, on == "true");
    }
}

/// Down again while it still walks away: it turns round at the next look, not at the end of its way.
#[test]
fn a_fighter_backing_off_turns_round_when_its_target_comes_down() {
    let mut app = yard(&ledge(3.5), &[]);
    let target = player(&mut app, Vec3::new(9.0, 3.5, 4.0));
    let e = fighter(&mut app, Vec3::new(7.0, 0.0, 4.0), Vec3::new(9.0, 3.5, 4.0));
    let heads = |app: &App| app.world().get::<NpcSteer>(e).map_or(0.0, |s| WorldPos::ORIGIN.delta_f32(s.to).x - feet(app, e).x);
    for _ in 0..30 {
        app.update();
    }
    assert!(heads(&app) < -0.5, "away");
    app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(WorldPos::ORIGIN.offset(Vec3::new(7.5, 0.0, 4.0)), 0.0);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    for _ in 0..20 {
        app.update();
    }
    assert!(heads(&app) > 0.0, "back");
}

/// A ledge at `x` = 12 with the target `back_m` behind its edge, and a fighter below that hits from [`REACH_M`].
fn below_a_ledge(height_m: f32, back_m: f32, kinds: &[TraverseKind]) -> (App, Entity, Entity) {
    let mut app = yard(&[block(0.0, 0.0, 24.0, 8.0, 0.0), block(12.0, 0.0, 24.0, 8.0, height_m)], kinds);
    backs_off_by(&mut app, BACK_M);
    let up = Vec3::new(12.0 + back_m, height_m, 4.0);
    let target = player(&mut app, up);
    app.world_mut().get_mut::<NavCorridor>(target).unwrap().clear_goal();
    let e = fighter(&mut app, Vec3::new(8.0, 0.0, 4.0), up);
    let standing = vec![Standing { far_m: REACH_M, shoots: false, reach: MoveReach { rise_m: RISE_M, ..MoveReach::default() } }];
    app.world_mut().entity_mut(e).insert(NpcBrain { standing, ..NpcBrain::default() });
    (app, e, target)
}

/// A sword's reach, and how high it goes.
const REACH_M: f32 = 1.5;
const RISE_M: f32 = 1.7;

/// Runs until the fighter stands, and a second more: how far off its target it is.
fn stands_at(app: &mut App, e: Entity, target: Entity) -> f32 {
    for _ in 0..420 {
        app.update();
    }
    assert!(app.world().get::<NpcSteer>(e).is_some_and(|s| s.gait == 0.0) && feet(app, e).y < 0.05);
    off(app, e, target)
}

/// Without moves of its own it stays below only where it can hit: a target a step back from the edge is out of reach, and so
/// is one that takes that step while it is being fought.
#[test]
fn a_fighter_below_a_ledge_fights_whom_it_reaches_and_backs_off_from_one_farther_in() {
    let (mut app, e, target) = below_a_ledge(1.5, 2.0, &[]);
    backs_off(&mut app, e, target, BACK_M);
    let _ = stands_off(&mut app, e, target, BACK_M, 300);

    let (mut app, e, target) = below_a_ledge(1.5, 0.1, &[]);
    let near = stands_at(&mut app, e, target);
    assert!(near <= REACH_M, "{near}: below its target, in reach");
    let back = WorldPos::ORIGIN.offset(Vec3::new(12.9, 1.5, 4.0));
    app.world_mut().get_mut::<ActionBody>(target).unwrap().teleport(back, 0.0);
    backs_off(&mut app, e, target, BACK_M);

    // Too high for its blade, or for the tunable: no fight from below.
    let (mut app, e, target) = below_a_ledge(2.5, 0.1, &[]);
    backs_off(&mut app, e, target, BACK_M);
    let (mut app, e, target) = below_a_ledge(2.5, 0.1, &[]);
    app.init_resource::<NpcTuning>();
    app.world_mut().resource_mut::<NpcTuning>().pick.height_reach_m = 2.6;
    let near = stands_at(&mut app, e, target);
    assert!(near <= REACH_M, "{near}: the height is the picker's own");
}

/// Below one it has no way to it holds its distance while it can shoot, and comes to the end of its way, not back, when it cannot.
#[test]
fn a_shooter_with_no_way_keeps_its_fights_own_steer_and_backs_off_from_nobody() {
    for shoots in [true, false] {
        let (mut app, e, target) = below_a_ledge(3.5, 2.0, &[]);
        let intent = if shoots { NpcIntent::Wait { ring_m: 6.0 } } else { NpcIntent::Close { to_m: 4.0 } };
        let standing = vec![Standing { far_m: 20.0, shoots: true, reach: MoveReach::default() }];
        app.world_mut().entity_mut(e).insert((FighterIntent(Some(intent)), NpcBrain { standing, ..NpcBrain::default() }));
        for tick in 0..420 {
            app.update();
            let seen = app.world().get::<ActionBody>(target).unwrap().loco.position;
            assert!(!app.world().get::<AiChase>(e).is_some_and(|c| c.found_no_way(PLAYER, seen, 0, 1.0)), "tick {tick}");
            assert!(!shoots || app.world().get::<NavCorridor>(e).unwrap().goal.is_none(), "tick {tick}: no way asked for");
        }
        let far = off(&app, e, target);
        assert!(if shoots { (far - 6.0).abs() < 0.3 } else { far < 4.0 }, "shoots: {shoots}, {far} off");
    }
}

#[test]
fn a_fighter_with_moves_climbs_to_a_target_farther_in() {
    let (mut app, e, target) = below_a_ledge(1.5, 2.0, &[TraverseKind::Mantle]);
    let went = chase(&mut app, e, target, 1200);
    assert!(went.met && went.moves.contains(&MoveKind::Traversal), "{went:?} at {}", feet(&app, e));
}

/// One that hovers comes to the end of its way and to its target like one on foot: round a wall it holds its ring, and below
/// a ledge it cannot reach over it backs off no farther than the ground goes, and stands.
#[test]
fn a_hovering_fighter_is_on_the_level_of_the_ground_below_it() {
    const HOVER_M: f32 = 1.5;
    let hovers = |app: &mut App, e: Entity| {
        let mut body = app.world_mut().get_mut::<ActionBody>(e).unwrap();
        body.params.height = 1.2;
        body.loco.position = body.loco.position.offset(Vec3::Y * HOVER_M);
        body.loco.mode = MoverMode::Fly { hover: Some(HOVER_M) };
    };
    let wall = [block(0.0, 0.0, 24.0, 8.0, 0.0), block(10.0, 0.0, 10.6, 6.5, 6.0)];
    let mut app = yard(&wall, &[]);
    let at = Vec3::new(12.0, 0.0, 4.0);
    let target = player(&mut app, at);
    let e = fighter(&mut app, Vec3::new(3.0, 0.0, 4.0), at);
    hovers(&mut app, e);
    app.world_mut().entity_mut(e).insert(FighterIntent(Some(NpcIntent::Wait { ring_m: 4.0 })));
    let mut nearest = f32::INFINITY;
    for _ in 0..600 {
        app.update();
        nearest = nearest.min(off(&app, e, target));
    }
    assert!((3.2..4.1).contains(&nearest), "{nearest}");

    let (mut app, e, target) = below_a_ledge(6.0, 0.1, &[]);
    hovers(&mut app, e);
    app.world_mut().resource_mut::<AiCombatConfig>().0.unreachable_back_m = 20.0;
    for _ in 0..420 {
        app.update();
    }
    let far = off(&app, e, target);
    assert!(far > 8.0, "{far}");
    let _ = stands_off(&mut app, e, target, far, 240);
}
