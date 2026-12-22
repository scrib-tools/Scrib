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
    ActionState, BASE_RULES, CharacterId, CharacterParams, Command, MoveKind, Origin, RootPath, RuleKey, RuleSetBuilder, SlotInfo, SlotTable, TRAVERSAL_RULES,
};
use sf_action_bevy::{ActionBody, ActionCharacter, ActionRules, ActionSystems, ActionTick, Operated, SfActionPlugin};
use sf_anim::{Contact, ContactKind, RootPose, Side};
use sf_console_bevy::ConsolePlugin;
use sf_controller::{CollisionBuilder, GroundHit, GroundProbe, Locomotion, MoverParams, ProbeQuery, StaticShape, StaticWorld, SurfaceId};
use sf_coords::{WorldPos, WorldTransform};
use sf_ids::ActorKey;
use sf_nav::{AgentClass, AgentClassId, AreaDef, AreaId, AreaTable, BuildConfig, LinkRules, MAX_CLASSES, NavBackend, PolyFlags, QueryFilter, TileInput, TileKey, TraverseEnvelope, TraverseKind};
use sf_nav_bevy::{CorridorBody, NavCorridor, NavCorridorPlugin, NavCorridorSettings, NavMeshes, NavPlugin, NavQueries, NavQueryPlugin, step_corridor};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_world::{Location, WorldspaceId};

use crate::link_cross::{Crossing, LinkCrossPlugin, LinkQueue};

const H: AgentClassId = AgentClassId(0);
const GROUND: AreaId = AreaId(1);

#[derive(Resource)]
struct Boxes(StaticWorld);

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

fn rules() -> ActionRules {
    let mut slots = SlotTable::new()
        .with("loco.move", SlotInfo::looping())
        .with("air.fall", SlotInfo::looping())
        .with("air.jump", SlotInfo::once(0.3))
        .with("air.land.normal", SlotInfo::once(0.25))
        .with("air.land.hard", SlotInfo::once(0.5));
    for (slot, way, s) in [
        ("traverse.mantle.waist", Vec3::new(0.0, 1.2, 2.0), 0.667),
        ("traverse.mantle.high", Vec3::new(0.0, 2.38, 2.0), 1.3),
        ("traverse.vault", Vec3::new(0.0, 0.0, 3.45), 0.733),
    ] {
        let hands = if slot == "traverse.vault" { vec![plant()] } else { Vec::new() };
        slots = slots.with(slot, SlotInfo::once(s)).with_root(slot, Arc::new(Track(way, s, hands)));
    }
    let mut b = RuleSetBuilder::new();
    b.add_ron(&Origin::Framework, &BASE_RULES).add_ron(&Origin::Framework, &TRAVERSAL_RULES);
    ActionRules { rules: b.build().unwrap(), slots: Box::new(slots) }
}

type Block = (Vec3, Vec3);

fn block(x0: f32, z0: f32, x1: f32, z1: f32, top: f32) -> Block {
    (Vec3::new(x0, -1.0, z0), Vec3::new(x1, top, z1))
}

fn ws() -> WorldspaceId {
    WorldspaceId::new("yard")
}

fn loc(p: Vec3) -> Location {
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
    let only = |k: TraverseKind, band: (f32, f32)| if k == kind { band } else { (0.0, 0.0) };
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
    let cfg = BuildConfig { class, cell_size: 0.15, cell_height: 0.1, tile_cells: 160 };
    let areas = AreaTable::new(vec![AreaDef { id: GROUND, name: "ground".into(), cost: [1.0; MAX_CLASSES], flags: PolyFlags::WALK }]).unwrap();

    let mut statics = StaticWorld::new(WorldPos::ORIGIN);
    let mut input = TileInput { tile_x: 0, tile_z: 0, verts: Vec::new(), tris: Vec::new(), tri_areas: Vec::new(), volumes: Vec::new() };
    for &b in blocks {
        let (at, tris) = hull(b);
        let mut shape = CollisionBuilder::new(1e-3);
        shape.add(&at.map(|v| v.to_array()), tris.as_flattened(), Affine3A::IDENTITY, SurfaceId(1));
        statics.insert(&Arc::new(StaticShape::new(&shape.finish()).unwrap()), WorldTransform::from_pos(WorldPos::ORIGIN));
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

/// The body's own driver: its corridor's way on the stick, unless something else operates it.
#[allow(clippy::needless_pass_by_value)]
fn follow(
    time: Res<Time>,
    tick: Res<ActionTick>,
    settings: Res<NavCorridorSettings>,
    meshes: Res<NavMeshes>,
    mut queries: ResMut<NavQueries>,
    mut bodies: Query<(&mut NavCorridor, &mut ActionCharacter, &ActionBody, Has<Operated>)>,
) {
    for (mut nav, mut c, body, operated) in &mut bodies {
        let b = CorridorBody { position: body.loco.position, params: &body.params, inactive: false };
        let out = step_corridor(&b, &mut nav, time.delta_secs(), &settings, &*meshes.0, &mut queries, None);
        if !operated {
            let v = out.map_or(Vec3::ZERO, |i| i.desired_velocity);
            c.command = Command::empty(tick.0);
            c.command.stick = Vec2::new(v.x, v.z).clamp_length_max(1.0) * 0.6;
        }
    }
}

fn walker(app: &mut App, id: u64, at: Vec3, goal: Vec3) -> Entity {
    let mut nav = NavCorridor::new(ActorKey(id.into()), H, ws(), 2.0).with_filter(QueryFilter::default().with_links());
    nav.set_goal(loc(goal));
    let c = ActionCharacter::new(CharacterId(id), ActionState::new(RuleKey::of("loco")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN.offset(at), 0.0), MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((nav, c, body)).id()
}

fn feet(app: &App, e: Entity) -> Vec3 {
    WorldPos::ORIGIN.delta_f32(app.world().get::<ActionBody>(e).unwrap().loco.position)
}

fn kind(app: &App, e: Entity) -> MoveKind {
    let c = app.world().get::<ActionCharacter>(e).unwrap();
    app.world().resource::<ActionRules>().rules.get(c.state.mov).unwrap().rule.kind
}

/// Runs until every body has arrived; per body the kinds of move it made, and how many crossed
/// (moved over a ledge) at the same time at most. No tick moves a body further than its move does.
fn arrive(app: &mut App, bodies: &[Entity]) -> (Vec<Vec<MoveKind>>, usize) {
    let mut seen = vec![Vec::new(); bodies.len()];
    let mut most = 0;
    let mut refused = String::new();
    let mut last: Vec<Vec3> = bodies.iter().map(|&e| feet(app, e)).collect();
    for _ in 0..2400 {
        app.update();
        for (i, &e) in bodies.iter().enumerate() {
            let p = feet(app, e);
            // The quickest move, the vault, goes 3.45 m in 0.733 s: 8 cm a tick, a fall a little more.
            assert!((p - last[i]).length() < 0.2, "jumped from {} to {p}", last[i]);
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
fn ledge(top: f32) -> [Block; 2] {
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
