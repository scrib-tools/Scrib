//! Links crossed headless: a baked navmesh, a corridor on it, an action body with the framework's own
//! move rules, and the same boxes to collide with. The clips' root tracks are stand-ins.

use std::sync::Arc;
use std::time::Duration;

use bevy::MinimalPlugins;
use bevy::time::TimeUpdateStrategy;
use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_time::prelude::*;
use glam::{Affine3A, Vec2, Vec3};
use sf_action::{
    ActionState, BASE_RULES, CharacterId, CharacterParams, Command, Forced, MoveKind, MovesetKey, Origin, RootPath, RuleKey, RuleSetBuilder, SlotInfo, SlotTable, TRAVERSAL_RULES,
};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, ActionTick, Operated, PhysicsHeld, SfActionPlugin};
use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
use sf_combat_bevy::Combatant;
use sf_anim::{Contact, ContactKind, RootPose, Side};
use sf_console_bevy::ConsolePlugin;
use sf_controller::{CollisionBuilder, GroundHit, GroundProbe, Locomotion, MoverMode, MoverParams, ProbeQuery, StaticShape, StaticWorld, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::ActorKey;
use sf_nav::{AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BuildConfig, LinkRules, MAX_CLASSES, NavBackend, PolyFlags, QueryFilter, TileInput, TileKey, TraverseEnvelope, TraverseKind};
use sf_nav_bevy::{CorridorBody, NavCorridor, NavCorridorPlugin, NavCorridorSettings, NavMeshes, NavPlugin, NavQueries, NavQueryPlugin, step_corridor};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_world::{Location, WorldspaceId};

use crate::link_cross::{Crossing, LinkCrossPlugin, LinkQueue};

pub(crate) const H: AgentClassId = AgentClassId(0);
const GROUND: AreaId = AreaId(1);

#[derive(Resource)]
pub(crate) struct Boxes(StaticWorld);

impl GroundProbe for Boxes {
    fn probe(&self, queries: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        self.0.probe(queries, out);
    }
}

/// A root track: straight to a point in a time, with the hands it plants.
struct Track(Vec3, f32, Vec<Contact>);

/// The vault clip's right hand on the wall (as `sf_action_bevy`'s mantle tests have it).
fn plant() -> Contact {
    let local = Vec3::new(-0.178, 1.29, 0.504);
    Contact { kind: ContactKind::Hand, side: Side::Right, limb: "arm".into(), joint: "hand".into(), start: 0.133, end: 0.3, position: Vec3::Z * 0.626 + local, local }
}

impl RootPath for Track {
    fn duration(&self) -> f32 {
        self.1
    }
    fn root_at(&self, t: f32) -> RootPose {
        RootPose::new(self.0 * (t / self.1).clamp(0.0, 1.0), 0.0)
    }
    fn contacts(&self) -> &[Contact] {
        &self.2
    }
}

/// A reaction that takes the body over for half a second.
const HIT: &str = r#"[(id: "test.hit", kind: Forced, category: Forced, slots: ["test.hit"])]"#;

fn rules() -> ActionRules {
    let mut slots = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5))
        .with("test.hit", SlotInfo::once(0.5));
    for (slot, way, s) in [
        ("traverse.mantle.waist", Vec3::new(0.0, 1.2, 2.0), 0.667),
        ("traverse.mantle.high", Vec3::new(0.0, 2.38, 2.0), 1.3),
        ("traverse.vault", Vec3::new(0.0, 0.0, 3.45), 0.733),
    ] {
        let hands = if slot == "traverse.vault" { vec![plant()] } else { Vec::new() };
        slots = slots.with(slot, SlotInfo::once(s)).with_root(slot, Arc::new(Track(way, s, hands)));
    }
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Framework, &TRAVERSAL_RULES).add_ron(&Origin::Framework, HIT);
    ActionRules { rules: b.build().unwrap(), slots: Box::new(slots) }
}

pub(crate) type Block = (Vec3, Vec3);

pub(crate) fn block(x0: f32, z0: f32, x1: f32, z1: f32, top: f32) -> Block {
    (Vec3::new(x0, -1.0, z0), Vec3::new(x1, top, z1))
}

pub(crate) fn ws() -> WorldspaceId {
    WorldspaceId::new("yard")
}

pub(crate) fn loc(p: Vec3) -> Location {
    Location::new(ws(), WorldPos::ORIGIN.offset(p))
}

/// The corners of a block and its triangles, tops first.
fn hull((lo, hi): Block) -> ([Vec3; 8], [[u32; 3]; 12]) {
    let c = |x: bool, y: bool, z: bool| Vec3::new(if x { hi.x } else { lo.x }, if y { hi.y } else { lo.y }, if z { hi.z } else { lo.z });
    let at = [
        c(false, false, false),
        c(true, false, false),
        c(true, true, false),
        c(false, true, false),
        c(false, false, true),
        c(true, false, true),
        c(true, true, true),
        c(false, true, true),
    ];
    let tris = [
        [3, 7, 6], [3, 6, 2], [0, 2, 1], [0, 3, 2], [4, 5, 6], [4, 6, 7], [0, 1, 5], [0, 5, 4], [0, 4, 7], [0, 7, 3], [1, 2, 6], [1, 6, 5],
    ];
    (at, tris)
}

/// A yard of blocks, 24 m wide and 8 m deep, with links of `kind` alone; `floor`s are blocks too.
fn yard(blocks: &[Block], kind: TraverseKind) -> App {
    yard_with(blocks, &[], &[kind])
}

/// [`yard`] with links of all these kinds, and `unseen` blocks the navmesh knows nothing of.
pub(crate) fn yard_with(blocks: &[Block], unseen: &[Block], kinds: &[TraverseKind]) -> App {
    let only = |k: TraverseKind, band: (f32, f32)| if kinds.contains(&k) { band } else { (0.0, 0.0) };
    let envelope = TraverseEnvelope {
        mantle: only(TraverseKind::Mantle, (0.54, 2.25)),
        vault: only(TraverseKind::Vault, (0.81, 1.26)),
        vault_depth: 0.59,
        vault_room: 1.62,
        max_drop: only(TraverseKind::Drop, (0.0, 3.9)).1,
        max_jump_gap: only(TraverseKind::Jump, (0.0, 2.8)).1,
        jump_rise: 1.0,
    };
    let links = LinkRules { envelope, spacing_m: 1.0, dedupe_m: 0.5, max_per_tile: 64, area: GROUND };
    let class = AgentClass { id: H, radius: 0.3, height: 1.8, max_climb: 0.4, max_slope_deg: 45.0, can_swim: false, links };
    let cfg = BuildConfig { class, cell_size: 0.15, cell_height: 0.1, tile_cells: 160, detail_spacing: 0.9, detail_error: 0.1 };
    let areas = AreaTable::new(vec![AreaDef { id: GROUND, name: "ground".into(), cost: [1.0; MAX_CLASSES], flags: PolyFlags::WALK }]).unwrap();

    let mut statics = StaticWorld::new(WorldPos::ORIGIN);
    let mut input = TileInput { tile_x: 0, tile_z: 0, verts: Vec::new(), tris: Vec::new(), tri_areas: Vec::new(), volumes: Vec::new() };
    for (i, &b) in blocks.iter().chain(unseen).enumerate() {
        let (at, tris) = hull(b);
        let mut shape = CollisionBuilder::new(1e-3);
        shape.add(&at.map(|v| v.to_array()), tris.as_flattened(), Affine3A::IDENTITY, SurfaceId(1));
        statics.insert(&Arc::new(StaticShape::new(&shape.finish()).unwrap()), WorldTransform::from_pos(WorldPos::ORIGIN));
        if i >= blocks.len() {
            continue;
        }
        let n = u32::try_from(input.verts.len()).unwrap();
        input.verts.extend(at);
        input.tris.extend(tris.map(|t| t.map(|i| i + n)));
        input.tri_areas.extend((0..tris.len()).map(|i| if i < 2 { GROUND } else { AreaId::NULL }));
    }
    statics.rebuild();
    let mut backend = RecastBackend::new(RecastConfig::new(vec![cfg.clone()])).unwrap();
    let blob = backend.build_tile(&input, &cfg, &areas).unwrap();
    backend.add_tile(TileKey { ws: ws(), class: H, region: 0, x: 0, z: 0 }, &blob).unwrap();

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, ConsolePlugin, NavPlugin, NavQueryPlugin, NavCorridorPlugin, SfActionPlugin::<Boxes>::default(), LinkCrossPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(Boxes(statics))
        .insert_resource(rules())
        .insert_resource(NavMeshes(Box::new(backend)))
        .add_systems(FixedUpdate, follow.in_set(ActionSystems::Command));
    app.update();
    app
}

/// The body's own driver: its corridor's way on the stick, unless something else operates it or it fights.
#[allow(clippy::needless_pass_by_value)]
fn follow(
    time: Res<Time>,
    tick: Res<ActionTick>,
    settings: Res<NavCorridorSettings>,
    meshes: Res<NavMeshes>,
    mut queries: ResMut<NavQueries>,
    mut bodies: Query<(&mut NavCorridor, &mut ActionCharacter, &ActionBody, Has<Operated>), Without<crate::AiCombat>>,
) {
    for (mut nav, mut c, body, operated) in &mut bodies {
        let b = CorridorBody { position: body.loco.position, params: &body.params, inactive: false, crosses_links: true };
        let out = step_corridor(&b, &mut nav, time.delta_secs(), &settings, &*meshes.0, &mut queries, None);
        if !operated {
            let v = out.map_or(Vec3::ZERO, |i| i.desired_velocity);
            c.command = Command::empty(tick.0);
            c.command.stick = Vec2::new(v.x, v.z).clamp_length_max(1.0) * 0.6;
        }
    }
}

pub(crate) fn walker(app: &mut App, id: u64, at: Vec3, goal: Vec3) -> Entity {
    let mut nav = NavCorridor::new(ActorKey(id.into()), H, ws(), 2.0).with_filter(QueryFilter::default().with_links());
    nav.set_goal(loc(goal));
    let c = ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(at), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((nav, c, body)).id()
}

pub(crate) fn feet(app: &App, e: Entity) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position)
}

/// The feet as they are drawn after a tick, with what is left of a correction.
fn drawn(app: &App, e: Entity) -> Vec3 {
    let body = app.world().get::<ActionBody>(e).unwrap();
    WorldPos::ORIGIN.delta_f32(body.poses().1.position) + body.correction.offset
}

pub(crate) fn kind(app: &App, e: Entity) -> MoveKind {
    let c = app.world().get::<ActionCharacter>(e).unwrap();
    app.world().resource::<ActionRules>().rules.get(c.state.mov).unwrap().rule.kind
}

/// The quickest a body is drawn moving in a tick: a fall from 2.5 m ends at 7 m/s, a vault goes
/// 3.45 m in 0.733 s.
const MOST_A_TICK_M: f32 = 0.125;

/// Runs until every body has arrived; per body the kinds of move it made, and how many crossed
/// (moved over a ledge) at the same time at most. No tick moves a body further than its move does.
fn arrive(app: &mut App, bodies: &[Entity]) -> (Vec<Vec<MoveKind>>, usize) {
    let mut seen = vec![Vec::new(); bodies.len()];
    let mut most = 0;
    let mut refused = String::new();
    let mut last: Vec<Vec3> = bodies.iter().map(|&e| drawn(app, e)).collect();
    for _ in 0..2400 {
        app.update();
        for (i, &e) in bodies.iter().enumerate() {
            let p = drawn(app, e);
            assert!((p - last[i]).length() < MOST_A_TICK_M, "jumped {} from {} to {p}", (p - last[i]).length(), last[i]);
            last[i] = p;
            let refusals = &app.world().get::<ActionCharacter>(e).unwrap().output.refusals;
            if !refusals.is_empty() {
                refused = format!("{refusals:?} at {p}");
            }
            let k = kind(app, e);
            if seen[i].last() != Some(&k) {
                seen[i].push(k);
            }
        }
        let under = |&&e: &&Entity| app.world().get::<Crossing>(e).is_some_and(Crossing::under_way);
        most = most.max(bodies.iter().filter(under).count());
        if bodies.iter().all(|&e| app.world().get::<NavCorridor>(e).unwrap().is_arrived()) {
            assert!(app.world().resource::<LinkQueue>().0.is_empty());
            assert!(bodies.iter().all(|&e| !app.world().entity(e).contains::<Operated>()));
            return (seen, most);
        }
    }
    let at: Vec<_> = bodies.iter().map(|&e| (feet(app, e), app.world().get::<NavCorridor>(e).unwrap().at_link().map(|l| l.kind))).collect();
    panic!("never arrived: {at:?}, moves {seen:?}, refused {refused}");
}

/// Floor, and a ledge of height `top` over `x > 8`.
pub(crate) fn ledge(top: f32) -> [Block; 2] {
    [block(0.0, 0.0, 24.0, 8.0, 0.0), block(8.0, 0.0, 24.0, 8.0, top)]
}

#[test]
fn a_body_mantles_a_ledge_with_its_own_move() {
    for top in [1.0, 2.0] {
        let mut app = yard(&ledge(top), TraverseKind::Mantle);
        let e = walker(&mut app, 1, Vec3::new(3.0, 0.0, 4.0), Vec3::new(14.0, top, 4.0));
        let (seen, _) = arrive(&mut app, &[e]);
        assert!(seen[0].contains(&MoveKind::Traversal), "{seen:?}");
        assert!((feet(&app, e) - Vec3::new(14.0, top, 4.0)).length() < 0.6, "{}", feet(&app, e));
    }
}

#[test]
fn a_body_vaults_a_wall() {
    let mut app = yard(&[block(0.0, 0.0, 24.0, 8.0, 0.0), block(8.0, 0.0, 8.4, 8.0, 1.0)], TraverseKind::Vault);
    let e = walker(&mut app, 1, Vec3::new(3.0, 0.0, 4.0), Vec3::new(14.0, 0.0, 4.0));
    let (seen, _) = arrive(&mut app, &[e]);
    assert!(seen[0].contains(&MoveKind::Traversal), "{seen:?}");
}

#[test]
fn a_body_drops_off_a_ledge() {
    let mut app = yard(&ledge(2.5), TraverseKind::Drop);
    let e = walker(&mut app, 1, Vec3::new(14.0, 2.5, 4.0), Vec3::new(3.0, 0.0, 4.0));
    let (seen, _) = arrive(&mut app, &[e]);
    assert!(seen[0].contains(&MoveKind::Air) && !seen[0].contains(&MoveKind::Traversal), "{seen:?}");
}

#[test]
fn a_body_jumps_a_gap_near_its_limit() {
    let mut app = yard(&[block(0.0, 0.0, 8.0, 8.0, 0.0), block(10.7, 0.0, 24.0, 8.0, 0.0)], TraverseKind::Jump);
    let e = walker(&mut app, 1, Vec3::new(3.0, 0.0, 4.0), Vec3::new(14.0, 0.0, 4.0));
    let (seen, _) = arrive(&mut app, &[e]);
    assert!(seen[0].contains(&MoveKind::Air), "{seen:?}");
}

#[test]
fn two_bodies_take_turns_at_one_ledge() {
    let mut app = yard(&[block(0.0, 3.0, 24.0, 5.0, 0.0), block(8.0, 3.0, 24.0, 5.0, 1.0)], TraverseKind::Mantle);
    let to = |z| Vec3::new(14.0, 1.0, z);
    let a = walker(&mut app, 1, Vec3::new(4.0, 0.0, 3.6), to(3.6));
    let b = walker(&mut app, 2, Vec3::new(4.0, 0.0, 4.4), to(4.4));
    let (seen, most) = arrive(&mut app, &[a, b]);
    assert!(seen.iter().all(|s| s.contains(&MoveKind::Traversal)), "{seen:?}");
    assert_eq!(most, 1, "one at a time");
}

#[test]
fn two_bodies_cross_one_ledge_in_opposite_directions() {
    let way = [block(0.0, 3.0, 24.0, 5.0, 0.0), block(8.0, 3.0, 24.0, 5.0, 1.0)];
    let mut app = yard_with(&way, &[], &[TraverseKind::Mantle, TraverseKind::Drop]);
    let up = walker(&mut app, 1, Vec3::new(4.0, 0.0, 3.8), Vec3::new(14.0, 1.0, 3.8));
    let down = walker(&mut app, 2, Vec3::new(12.0, 1.0, 4.2), Vec3::new(3.0, 0.0, 4.2));
    let (seen, most) = arrive(&mut app, &[up, down]);
    assert!(seen[0].contains(&MoveKind::Traversal) && seen[1].contains(&MoveKind::Air), "{seen:?}");
    assert_eq!(most, 1, "one at a time");
}

/// Steps up to a ledge at one side of the yard, and past them a barrier on the ledge that the
/// navmesh does not know of.
#[test]
fn a_body_whose_move_is_blocked_goes_round_by_the_steps() {
    let blocks = [
        block(0.0, 0.0, 24.0, 8.0, 0.0),
        block(12.0, 0.0, 24.0, 8.0, 1.0),
        block(9.0, 0.0, 12.0, 2.0, 0.33),
        block(10.0, 0.0, 12.0, 2.0, 0.66),
    ];
    let barrier = (Vec3::new(12.0, 1.0, 2.1), Vec3::new(12.3, 3.0, 8.0));
    let mut app = yard_with(&blocks, &[barrier], &[TraverseKind::Mantle]);
    let e = walker(&mut app, 1, Vec3::new(8.0, 0.0, 6.0), Vec3::new(16.0, 1.0, 6.0));
    let tried = (0..600).any(|_| {
        app.update();
        app.world().get::<Crossing>(e).is_some_and(|x| x.link().to.pos.to_f64().x > 12.0)
    });
    assert!(tried, "the straight way is the first it tries");
    arrive(&mut app, &[e]);
}

#[test]
fn a_body_that_did_not_opt_in_stays_on_its_level() {
    let mut app = yard(&ledge(1.0), TraverseKind::Mantle);
    let e = walker(&mut app, 1, Vec3::new(3.0, 0.0, 4.0), Vec3::new(14.0, 1.0, 4.0));
    app.world_mut().get_mut::<NavCorridor>(e).unwrap().filter = QueryFilter::default();
    for _ in 0..900 {
        app.update();
        assert!(!app.world().entity(e).contains::<Crossing>());
        assert_ne!(kind(&app, e), MoveKind::Traversal);
    }
    assert!(feet(&app, e).y < 0.05);
}

#[derive(Clone, Copy, Debug)]
enum Taken {
    Hit,
    /// Knocked down: a physics layer holds the body, then gives it back.
    Down,
    Killed,
}

pub(crate) fn dead() -> Fighter {
    Fighter {
        id: CharacterId(1),
        moveset: MovesetKey::of("test"),
        vitals: Vitals { health: Pool { cur: 0.0, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    }
}

/// Whether the capsule above the step height is in one of the blocks, less a little.
fn inside(p: Vec3, blocks: &[Block]) -> bool {
    let m = MoverParams::default();
    blocks.iter().any(|&(lo, hi)| {
        let out = Vec2::new((lo.x - p.x).max(p.x - hi.x).max(0.0), (lo.z - p.z).max(p.z - hi.z).max(0.0)).length();
        p.y + m.step_up + m.radius < hi.y && out < m.radius - 0.03
    })
}

/// A body is taken `after` ticks into its crossing while another waits behind it: both corridors go
/// on, and nobody ends in a block. Whether it was still crossing then.
fn taken_on_a_link(blocks: &[Block], kinds: &[TraverseKind], ends: (Vec3, Vec3), after: u32, how: Taken) -> bool {
    let mut app = yard_with(blocks, &[], kinds);
    let back = (ends.0 - ends.1).normalize() * 1.2;
    let first = walker(&mut app, 1, ends.0, ends.1);
    let second = walker(&mut app, 2, ends.0 + Vec3::new(back.x, 0.0, 0.3), ends.1 + Vec3::new(0.0, 0.0, 0.9));
    let under = |app: &App| app.world().get::<Crossing>(first).is_some_and(Crossing::under_way);
    for _ in 0..600 {
        app.update();
        if under(&app) {
            break;
        }
    }
    assert!(under(&app), "it began");
    for _ in 0..after {
        app.update();
    }
    if !under(&app) {
        return false;
    }
    let react = |app: &mut App| app.world_mut().get_mut::<ActionCharacter>(first).unwrap().state.forced = Some(Forced { rule: RuleKey::of("test.hit"), side: 0 });
    react(&mut app);
    match how {
        Taken::Hit => {}
        Taken::Down => {
            app.world_mut().entity_mut(first).insert(PhysicsHeld);
            for _ in 0..40 {
                app.update();
            }
            app.world_mut().entity_mut(first).remove::<PhysicsHeld>();
        }
        Taken::Killed => {
            let fighter = dead();
            assert!(fighter.dead());
            app.world_mut().entity_mut(first).insert(Combatant::new(fighter));
        }
    }
    for _ in 0..120 {
        app.update();
        // Its next try may be under way already.
        if app.world().get::<ActionCharacter>(first).unwrap().output.warp.is_none() {
            assert!(!inside(feet(&app, first), blocks), "{how:?} after {after}: inside at {}", feet(&app, first));
        }
    }
    if matches!(how, Taken::Killed) {
        assert!(app.world().get::<ActionBody>(first).unwrap().loco.grounded.is_some(), "it lies on the ground");
        // The host's burial.
        app.world_mut().entity_mut(first).remove::<(ActionBody, ActionCharacter, NavCorridor)>();
        app.update();
        assert!(!app.world().entity(first).contains::<Crossing>());
        arrive(&mut app, &[second]);
    } else {
        arrive(&mut app, &[first, second]);
    }
    true
}

fn taken_everywhere(blocks: &[Block], kinds: &[TraverseKind], ends: (Vec3, Vec3)) {
    for how in [Taken::Hit, Taken::Down, Taken::Killed] {
        let times = (0..80).step_by(8).take_while(|&after| taken_on_a_link(blocks, kinds, ends, after, how)).count();
        assert!(times > 2, "{how:?}: {times}");
    }
}

#[test]
fn a_body_taken_on_a_mantle_ends_clear_and_the_ledge_is_free() {
    for top in [1.0, 2.0] {
        taken_everywhere(&ledge(top), &[TraverseKind::Mantle], (Vec3::new(6.0, 0.0, 4.0), Vec3::new(14.0, top, 4.0)));
    }
}

#[test]
fn a_body_taken_on_a_vault_ends_clear_and_the_wall_is_free() {
    let wall = [block(0.0, 0.0, 24.0, 8.0, 0.0), block(8.0, 0.0, 8.4, 8.0, 1.0)];
    taken_everywhere(&wall, &[TraverseKind::Vault], (Vec3::new(6.0, 0.0, 4.0), Vec3::new(14.0, 0.0, 4.0)));
}

#[test]
fn a_body_taken_on_a_drop_ends_clear_and_the_edge_is_free() {
    taken_everywhere(&ledge(2.5), &[TraverseKind::Drop], (Vec3::new(10.0, 2.5, 4.0), Vec3::new(3.0, 0.0, 4.0)));
}

#[test]
fn a_body_taken_on_a_jump_ends_clear_and_the_edge_is_free() {
    // Who falls into the pit climbs out of it.
    let gap = [block(0.0, 0.0, 8.0, 8.0, 1.0), block(8.0, 0.0, 10.5, 8.0, 0.0), block(10.5, 0.0, 24.0, 8.0, 1.0)];
    taken_everywhere(&gap, &[TraverseKind::Jump, TraverseKind::Mantle], (Vec3::new(4.0, 1.0, 4.0), Vec3::new(14.0, 1.0, 4.0)));
}

/// A pool under the edge that the navmesh does not know of: a body that swims never stands, and its crossing ends all the same.
#[test]
fn a_body_that_drops_into_deep_water_ends_its_crossing_and_frees_the_edge() {
    let mut app = yard(&ledge(2.5), TraverseKind::Drop);
    app.add_systems(
        FixedUpdate,
        (|mut bodies: Query<&mut ActionBody>| {
            for mut b in &mut bodies {
                let depth = 2.0 - WorldPos::ORIGIN.delta_f32(b.loco.position).y;
                b.loco.mode = if depth > 1.0 { MoverMode::Swim { surface: depth } } else { MoverMode::Ground };
            }
        })
        .before(ActionSystems::Step),
    );
    let e = walker(&mut app, 1, Vec3::new(10.0, 2.5, 4.0), Vec3::new(3.0, 0.0, 4.0));
    let under = |app: &App| app.world().get::<Crossing>(e).is_some_and(Crossing::under_way);
    assert!((0..600).any(|_| {
        app.update();
        under(&app)
    }));
    for _ in 0..180 {
        app.update();
    }
    assert!(app.world().get::<ActionBody>(e).unwrap().loco.grounded.is_none(), "it swims");
    assert!(!app.world().entity(e).contains::<Crossing>() && app.world().resource::<LinkQueue>().0.is_empty(), "at {}", feet(&app, e));
}
