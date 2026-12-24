//! Walkers cross a navmesh ledge in a borrowed body: the game's loan, corridor, mover, action rules and crossing over a baked
//! ledge. The mantle's root tracks are stand-ins; the wander and `walkers::attach` do not run here.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_math::{Vec2, Vec3};
use sf_action::{RootPath, SlotInfo, SlotTable};
use sf_action_bevy::ActionRules;
use sf_action_bevy::{ActionSystems, Operated};
use sf_ai_bevy::chase::chase_targets;
use sf_ai_bevy::fighter::engage_fighters;
use sf_ai_bevy::link_cross::{LINK_FIGHTERS, LINK_LOAN_S, LINK_WALKERS, LinkQueue};
use sf_ai::{CombatMethod, CombatTarget, PerceptTarget};
use sf_ai_bevy::{AiCombat, AiCombatConfig, AiFighterConfig, AiFighterSystems, AiPerceptClock, Perceivable};
use sf_anim::RootPose;
use sf_combat::tokens::TokenKind;
use sf_combat_bevy::npc::TokenLedger;
use sf_controller_bevy::{ControllerSystems, MoveIntent, MoverMode, MoverParams, SfControllerPlugin};
use sf_coords::WorldPos;
use sf_stats_bevy::sf_stats::{ActorKey, PlayerKey};
use sf_nav::{AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BuildConfig, LinkRules, MAX_CLASSES, NavBackend, QueryFilter, TileInput, TileKey, TraverseEnvelope};
use sf_nav_bevy::{NavCorridorPlugin, NavMeshes, NavPlugin, NavQueryPlugin, NavSystems};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_console_bevy::sf_tunables_bevy::{Tunables, sf_tunables::{Def, SetBy}};
use sf_world::{Location, WorldspaceId};

use super::*;
use crate::tests_npc::{Log, NPC_POOLS, armed_on, frames, land_shot, tap_f, walker};
use crate::vitals::testing::{HEALTH, pool_of};

const LEVEL: &str = r#"(name: "yard", description: "a ledge", cameras: [(name: "a", eye: (0.0, 5.0, 9.0), target: (0.0, 0.0, 0.0))],
    spawns: [(name: "start", at: (20.0, 0.0, 22.0))],
    objects: [(name: "floor", shape: Ground(size: (80.0, 80.0))), (name: "ledge", shape: Box(size: (8.0, 1.0, 8.0)), at: (12.0, 0.0, 12.0))])"#;
/// The way up without moves: a ramp to the ledge's far side.
const RAMP: &str = r#", (name: "ramp", shape: Ramp(width: 3.0, rise: 1.0, angle: 25.0), at: (14.0, 0.0, 17.0723))"#;
const GROUND: AreaId = AreaId(1);
const TOP: Vec3 = Vec3::new(12.0, 1.0, 12.0);

struct Track(Vec3, f32);

impl RootPath for Track {
    fn duration(&self) -> f32 {
        self.1
    }
    fn root_at(&self, t: f32) -> RootPose {
        RootPose::new(self.0 * (t / self.1).clamp(0.0, 1.0), 0.0)
    }
}

/// With the ramp, paths keep a hand off the walls: a body that turns at the ledge's corner touching it sticks there.
fn ledge(ramp: bool) -> RecastBackend {
    let envelope = TraverseEnvelope { mantle: (0.54, 2.25), vault: (0.0, 0.0), vault_depth: 0.0, vault_room: 0.0, max_drop: 0.0, max_jump_gap: 0.0, jump_rise: 0.0 };
    let links = LinkRules { envelope, spacing_m: 1.0, dedupe_m: 0.5, max_per_tile: 64, area: GROUND };
    let class = AgentClass { id: AgentClassId(0), radius: if ramp { 0.45 } else { 0.3 }, height: 1.8, max_climb: 0.4, max_slope_deg: 45.0, can_swim: false, links };
    let cfg = BuildConfig { class, cell_size: 0.15, cell_height: 0.1, tile_cells: 160, detail_spacing: 0.9, detail_error: 0.1 };
    let areas = AreaTable::new(vec![AreaDef { id: GROUND, name: "ground".into(), cost: [1.0; MAX_CLASSES], flags: PolyFlags::WALK }]).unwrap();
    let mut input = TileInput { tile_x: 0, tile_z: 0, verts: Vec::new(), tris: Vec::new(), tri_areas: Vec::new(), volumes: Vec::new() };
    let mut quad = |c: [Vec3; 4], area| {
        let n = u32::try_from(input.verts.len()).unwrap();
        input.verts.extend(c);
        input.tris.extend([[n, n + 1, n + 2], [n, n + 2, n + 3]]);
        input.tri_areas.extend([area; 2]);
    };
    let flat = |lo: f32, hi: f32, y: f32| [Vec3::new(lo, y, lo), Vec3::new(lo, y, hi), Vec3::new(hi, y, hi), Vec3::new(hi, y, lo)];
    let (low, high) = (flat(8.0, 16.0, 0.0), flat(8.0, 16.0, 1.0));
    quad(flat(0.0, 24.0, 0.0), GROUND);
    quad(high, GROUND);
    for i in 0..4 {
        quad([low[i], high[i], high[(i + 1) % 4], low[(i + 1) % 4]], AreaId::NULL);
    }
    if ramp {
        let (near, far) = (16.0, 18.1445);
        quad([Vec3::new(12.5, 1.0, near), Vec3::new(12.5, 0.0, far), Vec3::new(15.5, 0.0, far), Vec3::new(15.5, 1.0, near)], GROUND);
    }
    let mut nav = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let blob = nav.build_tile(&input, &cfg, &areas).unwrap();
    nav.add_tile(TileKey { ws: WorldspaceId::new("test"), class: AgentClassId(0), region: 0, x: 0, z: 0 }, &blob).unwrap();
    nav
}

fn yard(on: bool) -> (App, Entity) {
    yard_with(on, false)
}

fn yard_with(on: bool, ramp: bool) -> (App, Entity) {
    let level = if ramp { format!("{}{RAMP}])", LEVEL.strip_suffix("])").unwrap()) } else { LEVEL.to_owned() };
    let (mut app, player) = armed_on(&level, |app| {
        app.add_plugins((sf_anim_bevy::SfAnimPlugin, SfControllerPlugin::<crate::tests::Statics>::default(), NavPlugin, NavQueryPlugin, NavCorridorPlugin))
            .insert_resource(NavMeshes(Box::new(ledge(ramp))));
    });
    let sheet = app.world().resource::<PlayerCombat>().sheet.clone().unwrap();
    let mut slots = SlotTable::new().with("loco.move", SlotInfo::looping()).with("air.fall", SlotInfo::looping()).with("air.jump", SlotInfo::once(0.3)).with("air.land.normal", SlotInfo::once(0.25)).with("air.land.hard", SlotInfo::once(0.5));
    slots = sheet.fill(slots);
    for (slot, up, s) in [("traverse.mantle.waist", 1.2, 0.667), ("traverse.mantle.high", 2.38, 1.3)] {
        slots = slots.with(slot, SlotInfo::once(s)).with_root(slot, Arc::new(Track(Vec3::new(0.0, up, 2.0), s)));
    }
    app.world_mut().resource_mut::<ActionRules>().slots = Box::new(slots);
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.0.id_of(&LINK_WALKERS).unwrap();
    t.0.write(id, on, SetBy::Console).unwrap();
    (app, player)
}

fn climber(app: &mut App, player: Entity, z: f32, limits: LinkLimits) -> Entity {
    let e = walker(app, player, 1.0);
    let key = ActorKey(u128::from(e.to_bits()));
    let ws = WorldspaceId::new("test");
    let mut filter = QueryFilter::default();
    filter.links.limits = Some(limits);
    let mut nav = NavCorridor::new(key, AgentClassId(0), ws.clone(), 1.5).with_filter(filter);
    nav.set_goal(Location::new(ws, WorldPos::ORIGIN.offset(TOP.with_z(z))));
    let mut m = app.world_mut().get_mut::<Mover>(e).unwrap();
    m.loco.position = WorldPos::ORIGIN.offset(Vec3::new(5.0, 0.0, z));
    m.snap();
    app.world_mut().entity_mut(e).insert((nav, MoveIntent::default()));
    e
}

fn person() -> LinkLimits {
    LinkLimits { mantle_m: 2.3, ..LinkLimits::NONE }
}

fn feet(app: &App, e: Entity) -> Vec3 {
    let w = app.world();
    let at = w.get::<Mover>(e).map(|m| m.loco.position).or_else(|| w.get::<ActionBody>(e).map(|b| b.loco.position));
    WorldPos::ORIGIN.delta_f32(at.expect("a body"))
}

#[test]
fn two_walkers_mantle_a_ledge_in_turn_and_walk_on_as_themselves() {
    let (mut app, player) = yard(true);
    let who = [11.8, 12.2].map(|z| climber(&mut app, player, z, person()));
    let goals = who.map(|e| app.world().get::<NavCorridor>(e).unwrap().goal.clone());
    let mut lent = [false; 2];
    for _ in 0..60 * 30 {
        app.update();
        let w = app.world();
        for (i, &e) in who.iter().enumerate() {
            lent[i] |= w.get::<LentBody>(e).is_some();
            assert!(w.get::<NpcEngage>(e).is_none() && w.get::<Combatant>(e).is_none_or(|c| !c.fighter.hostile), "a peaceful climber");
        }
        assert!(who.iter().filter(|&&e| w.get::<Crossing>(e).is_some_and(Crossing::under_way)).count() <= 1, "one at a time");
        if who.iter().all(|&e| w.get::<NavCorridor>(e).unwrap().is_arrived()) {
            break;
        }
    }
    let w = app.world();
    for (i, &e) in who.iter().enumerate() {
        let nav = w.get::<NavCorridor>(e).unwrap();
        assert!(lent[i] && nav.is_arrived() && nav.goal == goals[i], "{:?} lent {}", feet(&app, e), lent[i]);
        assert!((feet(&app, e).y - 1.0).abs() < 0.1, "{:?}", feet(&app, e));
        assert!(w.get::<Mover>(e).is_some() && w.get::<ActionBody>(e).is_none() && w.get::<NpcFighter>(e).is_none() && w.get::<LentBody>(e).is_none(), "handed back");
    }
    assert!(w.resource::<LinkQueue>().0.is_empty());
}

#[test]
fn without_the_switch_or_without_moves_a_walker_stays_below() {
    for (on, limits) in [(false, person()), (true, LinkLimits::NONE)] {
        let (mut app, player) = yard(on);
        let e = climber(&mut app, player, 12.0, limits);
        for _ in 0..60 * 10 {
            app.update();
            assert!(app.world().get::<ActionBody>(e).is_none());
        }
        let nav = app.world().get::<NavCorridor>(e).unwrap();
        assert!(nav.falls_short().is_some() && nav.at_link().is_none() && feet(&app, e).y < 0.1, "{:?}", feet(&app, e));
    }
}

#[test]
fn a_fight_that_starts_on_the_ledge_keeps_the_body() {
    let (mut app, player) = yard(true);
    let e = climber(&mut app, player, 12.0, person());
    assert!((0..60 * 15).any(|_| {
        app.update();
        app.world().get::<Crossing>(e).is_some_and(Crossing::under_way)
    }));
    let near = WorldPos::ORIGIN.offset(Vec3::new(5.0, 0.0, 12.0));
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(near, 0.0);
    tap_f(&mut app);
    frames(&mut app, 120);
    let w = app.world();
    assert!(w.get::<NpcFighter>(e).is_some() && w.get::<LentBody>(e).is_none() && w.get::<Crossing>(e).is_none());
    assert!(w.resource::<LinkQueue>().0.is_empty());
    let y = feet(&app, e).y;
    assert!(y.abs() < 0.1 || (y - 1.0).abs() < 0.1, "{y}");
}

/// Whether `p` stands clear on the ledge, or on the ground clear of its walls.
fn stands_clear(p: Vec3) -> bool {
    let beyond = Vec2::new((8.0 - p.x).max(p.x - 16.0), (8.0 - p.z).max(p.z - 16.0)).max_element();
    let body = MoverParams::default().radius - 0.03;
    (p.y - 1.0).abs() < 0.1 && beyond < body || p.y.abs() < 0.1 && beyond > body
}

/// A walker `after` ticks into its mantle on a lent body, and one behind it that waits for the ledge.
fn mid_mantle(after: usize) -> (App, Entity, [Entity; 2]) {
    let (mut app, player) = yard(true);
    let who = [11.8, 12.2].map(|z| climber(&mut app, player, z, person()));
    let first = |app: &App| who.iter().position(|&e| app.world().get::<ActionCharacter>(e).is_some_and(|c| c.output.warp.is_some()));
    let i = (0..60 * 15).find_map(|_| {
        app.update();
        first(&app)
    });
    let i = i.expect("one mantles");
    frames(&mut app, after);
    let w = app.world();
    assert!(w.get::<LentBody>(who[i]).is_some() && w.get::<ActionCharacter>(who[i]).unwrap().output.warp.is_some(), "{after}: still in its mantle");
    (app, player, [who[i], who[1 - i]])
}

fn arrives(app: &mut App, e: Entity) {
    let there = (0..60 * 30).any(|_| {
        app.update();
        let w = app.world();
        w.get::<NavCorridor>(e).unwrap().is_arrived() && w.get::<Mover>(e).is_some()
    });
    assert!(there && (feet(app, e).y - 1.0).abs() < 0.1, "{:?}", feet(app, e));
}

#[test]
fn a_walker_struck_in_its_mantle_is_handed_back_in_the_clear_and_climbs_again() {
    for after in [1, 10, 20, 30] {
        let (mut app, player, [e, other]) = mid_mantle(after);
        land_shot(&mut app, player, e, 9.0);
        frames(&mut app, 3);
        let w = app.world();
        assert!(w.resource::<Log>().hits.iter().any(|(_, h)| h.defender == e), "{after}: struck");
        assert!(w.get::<LentBody>(e).is_some() && w.get::<ActionCharacter>(e).unwrap().output.warp.is_none(), "{after}: the blow ends the mantle");
        let back = (0..60 * 5).any(|_| {
            app.update();
            app.world().get::<LentBody>(e).is_none()
        });
        let w = app.world();
        assert!(back && w.get::<Mover>(e).is_some() && w.get::<ActionBody>(e).is_none() && w.get::<NpcFighter>(e).is_none(), "{after}: a walker again");
        assert!(w.get::<Crossing>(e).is_none() && !w.resource::<LinkQueue>().0.holds(e), "{after}: its claim is gone");
        assert!(stands_clear(feet(&app, e)), "{after}: {:?}", feet(&app, e));
        assert!(pool_of(&app, e, HEALTH).0 < NPC_POOLS[0], "{after}: still hurt");
        arrives(&mut app, e);
        arrives(&mut app, other);
        assert!(app.world().resource::<LinkQueue>().0.is_empty());
    }
}

#[test]
fn a_walker_killed_in_its_mantle_is_a_corpse_and_the_ledge_is_free() {
    for after in [1, 10, 20, 30] {
        let (mut app, player, [e, other]) = mid_mantle(after);
        land_shot(&mut app, player, e, 99.0);
        assert!((0..60).any(|_| {
            app.update();
            app.world().get::<Dead>(e).is_some()
        }));
        frames(&mut app, 3);
        let w = app.world();
        assert!(w.get::<Mover>(e).is_none() && w.get::<ActionBody>(e).is_none() && w.get::<NpcFighter>(e).is_none(), "{after}: a corpse");
        assert!(w.get::<LentBody>(e).is_none() && w.get::<Crossing>(e).is_none() && !w.resource::<LinkQueue>().0.holds(e), "{after}: nothing of the loan");
        let lies = WorldPos::ORIGIN.delta_f32(w.get::<crate::CorpseShape>(e).unwrap().feet);
        assert!(stands_clear(lies), "{after}: {lies:?}");
        arrives(&mut app, other);
        let w = app.world();
        assert!(w.resource::<LinkQueue>().0.is_empty() && w.get::<Mover>(e).is_none() && w.get::<Dead>(e).is_some());
    }
}

#[test]
fn a_walker_without_moves_goes_round_by_the_ramp_and_a_person_takes_the_ledge() {
    let (mut app, player) = yard_with(true, true);
    let [climbs, walks] = [(9.6, person()), (10.4, LinkLimits::NONE)].map(|(z, limits)| climber(&mut app, player, z, limits));
    let (mut lent, mut on_ramp) = ([false; 2], [false; 2]);
    let there = (0..60 * 40).any(|_| {
        app.update();
        let w = app.world();
        for (i, e) in [climbs, walks].into_iter().enumerate() {
            let p = feet(&app, e);
            lent[i] |= w.get::<LentBody>(e).is_some();
            on_ramp[i] |= p.z > 16.2 && (0.2..0.9).contains(&p.y);
        }
        [climbs, walks].iter().all(|&e| w.get::<NavCorridor>(e).unwrap().is_arrived() && w.get::<Mover>(e).is_some())
    });
    let at = [climbs, walks].map(|e| feet(&app, e));
    assert!(there && at.iter().all(|p| (p.y - 1.0).abs() < 0.1), "{at:?}");
    assert_eq!((lent, on_ramp), ([true, false], [false, true]));
}

/// Nothing of the loan is left, and its goal is what it was.
fn is_a_walker_again(app: &App, e: Entity, goal: Option<&Location>) {
    let w = app.world();
    assert!(w.get::<Mover>(e).is_some() && w.get::<ActionBody>(e).is_none() && w.get::<NpcFighter>(e).is_none());
    assert!(w.get::<LentBody>(e).is_none() && w.get::<Crossing>(e).is_none() && !w.resource::<LinkQueue>().0.holds(e));
    assert_eq!(w.get::<NavCorridor>(e).unwrap().goal.as_ref(), goal);
}

fn goal(app: &App, e: Entity) -> Option<Location> {
    app.world().get::<NavCorridor>(e).unwrap().goal.clone()
}

/// The player leaves the space in the middle of the mantle: the walkers' processing range marks the body `Dormant` (its own
/// test, `processing_range_parks_a_lent_body_whose_space_is_not_the_active_one`), and there is no ground under it any more.
#[test]
fn a_walker_put_to_sleep_in_its_mantle_sleeps_at_the_links_start_and_climbs_when_it_wakes() {
    for after in [1, 10, 20, 30] {
        let (mut app, _, [e, _]) = mid_mantle(after);
        let (goal, start) = (goal(&app, e), app.world().get::<LentBody>(e).unwrap().0.loco.position);
        let ground = std::mem::replace(&mut *app.world_mut().resource_mut::<crate::tests::Statics>(), crate::tests::Statics::empty());
        app.world_mut().entity_mut(e).insert(Dormant);
        frames(&mut app, 120);
        is_a_walker_again(&app, e, goal.as_ref());
        assert!(app.world().get::<Dormant>(e).is_some(), "{after}: asleep");
        assert!(app.world().get::<Mover>(e).unwrap().loco.position == start && stands_clear(feet(&app, e)), "{after}: {:?}", feet(&app, e));
        app.insert_resource(ground);
        app.world_mut().entity_mut(e).remove::<Dormant>();
        arrives(&mut app, e);
    }
}

/// A stand-in for the game's water: every lent body, and the walkers who get theirs back, swim.
#[allow(clippy::type_complexity)]
fn deep_water(mut bodies: Query<(Option<&mut ActionBody>, Option<&mut Mover>), With<NavCorridor>>) {
    for (body, mover) in &mut bodies {
        if let Some(loco) = body.map(|b| &mut b.into_inner().loco).or(mover.map(|m| &mut m.into_inner().loco)) {
            loco.mode = MoverMode::Swim { surface: 3.0 - WorldPos::ORIGIN.delta_f32(loco.position).y };
        }
    }
}

#[test]
fn a_walker_that_ends_its_mantle_in_deep_water_is_given_back_where_it_swims() {
    let (mut app, _, [e, _]) = mid_mantle(10);
    let goal = goal(&app, e);
    let start = app.world().get::<LentBody>(e).unwrap().0.loco.position;
    app.add_systems(FixedUpdate, deep_water.before(ActionSystems::Step));
    // Well before the time limit.
    let back = (0..60 * 3).any(|_| {
        app.update();
        app.world().get::<LentBody>(e).is_none()
    });
    assert!(back, "it treads water on the lent body");
    app.update();
    is_a_walker_again(&app, e, goal.as_ref());
    let m = app.world().get::<Mover>(e).unwrap();
    assert!(matches!(m.loco.mode, MoverMode::Swim { .. }) && start.delta_f32(m.loco.position).length() > 0.5, "{:?}", feet(&app, e));
}

/// A body that finds no ground (here it hangs in the air) is taken back after `ai.nav.link.loan_s`, at the link's start.
#[test]
fn a_walker_whose_lent_body_never_stands_is_put_back_at_the_links_start_in_time() {
    for limit in [1.0_f32, 2.0] {
        let (mut app, player, [e, _]) = mid_mantle(10);
        let goal = goal(&app, e);
        let start = app.world().get::<LentBody>(e).unwrap().0.loco.position;
        let mut t = app.world_mut().resource_mut::<Tunables>();
        let id = t.0.id_of(&LINK_LOAN_S).unwrap();
        t.0.write(id, limit, SetBy::Console).unwrap();
        land_shot(&mut app, player, e, 1.0);
        frames(&mut app, 3);
        let mut body = app.world_mut().get_mut::<ActionBody>(e).unwrap();
        body.teleport(start.offset(Vec3::Y * 6.0), 0.0);
        body.loco.mode = MoverMode::Fly { hover: None };
        let back = (0..60 * 6).find(|_| {
            app.update();
            app.world().get::<LentBody>(e).is_none()
        });
        #[allow(clippy::cast_precision_loss)]
        let s = back.expect("given back") as f32 / 60.0;
        // The time in the mantle before the blow counts too.
        assert!((limit - 0.5..limit + 0.2).contains(&s), "{limit} s: after {s} s");
        assert!(start.delta_f32(app.world().get::<Mover>(e).unwrap().loco.position).length() < 0.05 && stands_clear(feet(&app, e)), "{:?}", feet(&app, e));
        app.update();
        is_a_walker_again(&app, e, goal.as_ref());
        arrives(&mut app, e);
    }
}

/// Somebody who stands without a goal, limited to `limits`.
fn stander(app: &mut App, e: Entity, limits: LinkLimits) -> Entity {
    let mut filter = QueryFilter::default();
    filter.links.limits = Some(limits);
    let nav = NavCorridor::new(ActorKey(u128::from(e.to_bits())), AgentClassId(0), WorldspaceId::new("test"), 1.5).with_filter(filter);
    app.world_mut().entity_mut(e).insert(nav);
    e
}

fn over_links(app: &App, e: Entity) -> bool {
    app.world().get::<NavCorridor>(e).expect("a corridor").filter.uses_links()
}

fn set_health(app: &mut App, e: Entity, health: f32) {
    let stats = crate::vitals::testing::sheet(app, sf_stats_bevy::sf_stats::StatOwner::Actor(ActorKey(u128::from(e.to_bits()))), [health, 50.0, 200.0]);
    app.world_mut().entity_mut(e).insert(stats);
}

fn switch(app: &mut App, on: bool) {
    switch_of(app, &LINK_WALKERS, on);
}

fn switch_of(app: &mut App, def: &'static Def<bool>, on: bool) {
    let mut t = app.world_mut().resource_mut::<Tunables>();
    let id = t.0.id_of(def).unwrap();
    t.0.write(id, on, SetBy::Console).unwrap();
}

/// The health reads of `n` updates and how many ticks they were.
fn health_reads(app: &mut App, n: usize) -> (usize, usize) {
    app.insert_resource(HealthReads::default());
    let tick = |app: &App| app.world().resource::<sf_action_bevy::ActionTick>().0.0;
    let t0 = tick(app);
    frames(app, n);
    (app.world().resource::<HealthReads>().0, usize::try_from(tick(app) - t0).unwrap())
}

/// 500 walkers: who may not cross for a reason that needs no sheet has it never opened; the others' health is one read a
/// tick.
#[test]
fn a_walker_that_may_not_cross_has_no_sheet_opened() {
    let (mut app, player) = yard(true);
    let mut able = Vec::new();
    for i in 0..500 {
        let e = walker(&mut app, player, 12.0);
        // A creature without a rig has no sheet of moves; then those without reach.
        if i % 5 < 2 {
            app.world_mut().entity_mut(e).insert(Character::record(CREATURE_KIND, sf_records::RecordId::new("test_beast")));
        }
        stander(&mut app, e, if i % 5 == 2 || i % 5 == 3 { LinkLimits::NONE } else { person() });
        if i % 5 == 4 {
            able.push(e);
        }
    }
    frames(&mut app, 3);
    let (reads, ticks) = health_reads(&mut app, 100);
    assert!(ticks >= 90, "{ticks}");
    assert_eq!(reads, able.len() * ticks, "400 of 500 sheets stay closed");
    assert!(able.iter().all(|&e| over_links(&app, e)));
    switch(&mut app, false);
    frames(&mut app, 1);
    assert!(!able.iter().any(|&e| over_links(&app, e)), "off for all in the same tick");
    assert_eq!(health_reads(&mut app, 100).0, 0, "off: nobody's");
}

/// After a long rest every reason counts in the tick it comes.
#[test]
fn who_may_cross_changes_in_the_same_tick() {
    let (mut app, player) = yard(true);
    let e = walker(&mut app, player, 12.0);
    let e = stander(&mut app, e, person());
    let step = |app: &mut App, want: bool, why: &str| {
        frames(app, 1);
        assert_eq!(over_links(app, e), want, "{why}");
        frames(app, 100);
        assert_eq!(over_links(app, e), want, "{why}, and it stays");
    };
    step(&mut app, true, "a person");
    set_health(&mut app, e, 0.5);
    step(&mut app, false, "less than one point of health is none");
    set_health(&mut app, e, 60.0);
    step(&mut app, true, "well again");
    let limits = |app: &mut App, to: LinkLimits| {
        let mut nav = app.world_mut().get_mut::<NavCorridor>(e).unwrap();
        let mut filter = nav.filter.clone();
        filter.links.limits = Some(to);
        nav.set_filter(filter);
    };
    limits(&mut app, LinkLimits::NONE);
    step(&mut app, false, "no reach");
    limits(&mut app, person());
    step(&mut app, true, "reach again");
    let threat = WorldPos::ORIGIN;
    app.world_mut().entity_mut(e).insert(AiFlight::begin(PerceptTarget::Player(PlayerKey(1)), threat, (threat, 0.0), 0));
    step(&mut app, false, "it runs away");
    app.world_mut().get_mut::<AiFlight>(e).unwrap().over = true;
    step(&mut app, true, "it walks home");
    app.world_mut().entity_mut(e).remove::<AiFlight>();
    step(&mut app, true, "home");
    let combat = app.world().resource::<PlayerCombat>().clone();
    app.world_mut().resource_mut::<PlayerCombat>().sheet = None;
    step(&mut app, false, "no moves");
    app.insert_resource(combat);
    step(&mut app, true, "moves again");
    switch(&mut app, false);
    step(&mut app, false, "off");
}

/// The yard with the fight's steer and its chase as the game orders them, and a walker below that fights the player on the
/// ledge: it is near enough at once to be given a fighter's body.
fn hunted(fighters: bool) -> (App, Entity, Entity) {
    let (mut app, player) = yard(true);
    app.init_resource::<AiFighterConfig>().init_resource::<AiCombatConfig>().insert_resource(AiPerceptClock { tick: 0, tick_s: 1.0 / 60.0 });
    let count = |mut clock: ResMut<AiPerceptClock>| clock.tick += 1;
    app.configure_sets(FixedUpdate, (AiFighterSystems.after(ActionSystems::Move), ControllerSystems::Drive.after(ActionSystems::Move)))
        .add_systems(FixedUpdate, (count, engage_fighters).chain().in_set(AiFighterSystems))
        .add_systems(FixedUpdate, chase_targets.in_set(NavSystems::Corridor).after(AiFighterSystems));
    switch_of(&mut app, &LINK_FIGHTERS, fighters);
    let up = WorldPos::ORIGIN.offset(TOP);
    app.world_mut().get_mut::<ActionBody>(player).unwrap().teleport(up, 0.0);
    let target = PerceptTarget::Player(PlayerKey(1));
    app.world_mut().entity_mut(player).insert(Perceivable { target, chest_m: 1.2, head_m: 1.7 });
    let e = climber(&mut app, player, 12.0, person());
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().clear_goal();
    let fight = AiCombat { target: CombatTarget { target, since_tick: 0 }, method: CombatMethod::Engage, goal: up, ring_m: 9.0, barked: true };
    app.world_mut().entity_mut(e).insert(fight);
    (app, player, e)
}

/// A fighter's own switch decides for it, in the same tick, and its sheet is opened only while that one is on.
#[test]
fn a_fighter_follows_its_own_switch_alone() {
    let (mut app, _, e) = hunted(true);
    assert!((0..60).any(|_| {
        app.update();
        app.world().get::<NpcFighter>(e).is_some()
    }));
    switch(&mut app, false);
    frames(&mut app, 1);
    assert!(over_links(&app, e), "the walkers' switch is not its own");
    let (reads, ticks) = health_reads(&mut app, 5);
    assert!(ticks > 0 && reads == ticks, "one read a tick: {reads} in {ticks}");
    switch_of(&mut app, &LINK_FIGHTERS, false);
    frames(&mut app, 1);
    assert!(!over_links(&app, e), "off in the same tick");
    assert_eq!(health_reads(&mut app, 5).0, 0, "off: not opened");
}

#[test]
fn a_fighter_climbs_to_the_player_and_holds_no_token_on_the_way() {
    for on in [true, false] {
        let (mut app, player, e) = hunted(on);
        let who = app.world().get::<ActionCharacter>(player).unwrap().id;
        let (mut crossed, mut there) = (false, false);
        for _ in 0..60 * 15 {
            app.update();
            let w = app.world();
            assert!(w.get::<LentBody>(e).is_none(), "its own body");
            if w.get::<Crossing>(e).is_some() {
                crossed = true;
                let me = w.get::<ActionCharacter>(e).unwrap().id;
                let book = &w.resource::<TokenLedger>().book;
                assert!([TokenKind::Melee, TokenKind::Ranged, TokenKind::Charged].iter().all(|&k| !book.holds(me, who, k)));
            }
            let off = feet(&app, player) - feet(&app, e);
            if off.y.abs() < 0.2 && off.with_y(0.0).length() < 2.0 && w.get::<Crossing>(e).is_none() {
                there = true;
                break;
            }
        }
        let w = app.world();
        assert!(w.get::<NpcFighter>(e).is_some(), "it was given a fighter's body");
        assert_eq!((crossed, there), (on, on), "at {:?}", feet(&app, e));
        assert!(w.resource::<LinkQueue>().0.is_empty());
    }
}

#[test]
fn a_fight_that_ends_at_the_ledge_gives_the_fighter_its_body_back() {
    let (mut app, _, e) = hunted(true);
    assert!((0..60 * 15).any(|_| {
        app.update();
        app.world().get::<Crossing>(e).is_some_and(|x| !x.under_way())
    }));
    frames(&mut app, 1);
    assert!(app.world().get::<Operated>(e).is_some(), "it lines up as long as the fight lasts");
    app.world_mut().entity_mut(e).remove::<AiCombat>();
    // The chase goes in the first tick, the wait in the second, the crossing in the same one or the next.
    frames(&mut app, 3);
    let w = app.world();
    assert!(w.get::<Operated>(e).is_none() && w.get::<Crossing>(e).is_none(), "{:?}", w.get::<Crossing>(e));
    assert!(w.resource::<LinkQueue>().0.is_empty());
    assert!(w.get::<NavCorridor>(e).unwrap().goal.is_none() && feet(&app, e).y < 0.1);
}
