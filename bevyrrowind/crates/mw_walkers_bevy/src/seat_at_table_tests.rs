//! An NPC at a chair by a table, its mover on the physics as in the game (the other harnesses' walker walks on a bare floor,
//! through the furniture): a body is never put where it cannot stand, so it gets up, pushes the chair in and walks on.
//!
//! - **The real table:** the four chairs round the table outside Balmora's council club, where the run of 2026-12-08 left two
//!   NPCs for good: their placements, the baked collision, defs, clips and navmesh. Each stands turned to a corner or an edge
//!   of the table; the front entrance of one drawn out lies in the table. Skips without an install or a bake.
//! - **A made-up one:** a box table and two chairs turned the same way, on a floor with a plain navmesh.
#![allow(clippy::default_trait_access, reason = "empty disabled lists: this crate has no smallvec dependency")]

use std::collections::BTreeMap;

use bevy_math::Quat;
use sf_controller::{CollisionBuilder, SurfaceId};
use sf_interaction_bevy::sf_interaction::{Frame, InteractableDef};
use sf_interaction_bevy::{Furniture, IndexChange, InteractionPlugin};
use sf_nav::{GridBackend, GridCell, GridConfig, NavBackend, PolyFlags, TileKey};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_physics::{BodyDesc, BodyKind, Layer, MeshShape, ShapeRef};
use sf_physics_bevy::PhysicsPlugin;
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{Placement, PlacementClass, PlacementFlags, RecordRef, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;

use super::super::drive_tests::{HOME, app_over};
use super::*;

/// Furniture on a floor.
struct Place {
    ws: WorldspaceId,
    /// The floor under the table's middle, and where the NPC starts from there.
    table: Vec3,
    start: Vec3,
    placed: Vec<(Placement, Arc<MeshShape>)>,
    defs: BTreeMap<RecordId, Arc<InteractableDef>>,
    nav: Box<dyn NavBackend>,
    /// The chairs, by placement.
    chairs: Vec<PlacementId>,
    body: Arc<AnimAsset>,
}

/// The real table outdoors (module docs).
fn balmora() -> Option<Place> {
    /// Under the table's middle, m; the furniture this far round it.
    const TABLE_AT: Vec3 = Vec3::new(-305.6, 11.89, 236.42);
    const AROUND: f32 = 14.0;
    let body = humanoid()?;
    let (install, _) = mw_install::MorrowindInstall::detect(None).ok()?;
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).ok()?.vfs;
    let content = mw_records::load(&vfs, &install.game_files()).ok()?;
    let store = sf_bake::Store::open(mw_bake::default_cache_root()?).ok()?;
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).ok()?;
    let baked = |step: &str, subject: &str| store.get(&manifest.get(step, subject)?).ok();
    let ws = mw_world::ids::exterior();
    let source = mw_world::source::MwWorldSource::build(&content.db, &mw_world::source::SourceOptions::default());
    let near = |p: &Placement, m: f32| (p.transform.pos.to_f64().as_vec3() - TABLE_AT).with_y(0.0).length() < m;
    let shape = |p: &Placement| {
        let mesh = sf_controller::CollisionMesh::from_bytes(&baked(sf_controller::steps::COLLISION_COOK, p.model.as_ref()?.as_str())?).ok()?;
        Some(MeshShape::from_static(&sf_controller::StaticShape::new(&mesh)?))
    };
    let solid = source.all_placements(&ws).filter(|p| near(p, AROUND) && mw_bake::nav::is_solid(p));
    let placed: Vec<_> = solid.filter_map(|p| Some((p.clone(), shape(p)?))).collect();
    let chairs: Vec<_> = placed.iter().filter(|(p, _)| p.base.id.as_str().starts_with("furn_de_p_chair") && near(p, 2.0)).map(|(p, _)| p.id).collect();
    assert_eq!(chairs.len(), 4, "the table's chairs");
    let defs = mw_bake::interact::decode_interact_defs(&baked(mw_bake::interact::INTERACT_DEFS, mw_bake::interact::SUBJECT)?).ok()?;
    let defs = defs.defs.into_iter().map(|d| (d.id.clone(), Arc::new(d))).collect();
    let mut nav = RecastBackend::new(RecastConfig::new(mw_bake::nav::classes())).expect("a navmesh");
    let size = mw_bake::nav::classes()[0].tile_size();
    #[allow(clippy::cast_possible_truncation, reason = "tile numbers")]
    let (x, z) = ((TABLE_AT.x / size).floor() as i32, (TABLE_AT.z / size).floor() as i32);
    for (x, z) in (x - 1..=x + 1).flat_map(|x| (z - 1..=z + 1).map(move |z| (x, z))) {
        let key = TileKey { ws: ws.clone(), class: mw_bake::nav::HUMANOID, region: mw_bake::nav::REGION, x, z };
        let tile = baked(sf_nav_bake::TILES, &sf_nav_bake::tile_subject(&key))?;
        if let Some(t) = sf_nav::BakedTile::decode(&tile).expect("a baked tile") {
            nav.add_tile(key, &t.blob).expect("a tile");
        }
    }
    Some(Place { ws, table: TABLE_AT, start: Vec3::new(4.1, 0.0, -2.4), placed, defs, nav: Box::new(nav), chairs, body })
}

/// A box from the floor up, `half` its half extents.
fn box_mesh(half: Vec3) -> Arc<MeshShape> {
    let at = |i: u32| Vec3::new(if i & 1 == 0 { -half.x } else { half.x }, if i & 2 == 0 { 0.0 } else { 2.0 * half.y }, if i & 4 == 0 { -half.z } else { half.z }).to_array();
    let positions: Vec<[f32; 3]> = (0..8).map(at).collect();
    let sides: [[u32; 4]; 6] = [[0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4], [2, 6, 7, 3], [0, 2, 3, 1], [4, 5, 7, 6]];
    let indices: Vec<u32> = sides.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    let mut mesh = CollisionBuilder::new(1e-4);
    mesh.add(&positions, &indices, bevy_math::Affine3A::IDENTITY, SurfaceId::DEFAULT);
    MeshShape::new(&mesh.finish()).expect("a box")
}

/// The made-up table, 1.6 m square, with a chair 0.9 m from its middle at two corners, as the real ones stand.
fn made_up() -> Place {
    let ws = nav_ws();
    let table = home().to_f64().as_vec3();
    let put = |id: u128, record: &str, at: Vec3, yaw: f32, half: Vec3| {
        let transform = WorldTransform { pos: WorldPos::from_f64((table + at).as_dvec3()), rotation: Quat::from_rotation_y(yaw), ..WorldTransform::IDENTITY };
        let p = Placement { id: PlacementId(id), base: RecordRef::new("STAT", record), model: None, transform, class: PlacementClass::Static, flags: PlacementFlags::empty() };
        (p, box_mesh(half))
    };
    let seat = Vec3::new(0.25, 0.5, 0.25);
    let mut chair = InteractableDef::clone(&super::super::slot_use_tests::chair());
    chair.id = RecordId::new("t_chair");
    // As the bake measures a chair: 0.45 m ahead of its front edge.
    chair.slots[0].entrances[0].approach = Vec3::new(0.0, 0.0, 0.7);
    // As a bake leaves it: no floor within a body of the table (the chairs stand at it) or under it.
    let mut nav = GridBackend::new(GridConfig { cell_size: 0.25, tile_cells: 160 }).expect("a grid");
    let off = |i: u16, home: f64| (0.25 * (f64::from(i) + 0.5) - home).abs();
    let cell = |x: u16, z: u16| if off(x, HOME[0]) < 1.3 && off(z, HOME[2]) < 1.3 { '#' } else { '.' };
    let rows: Vec<String> = (0..160).map(|z| (0..160).map(|x| cell(x, z)).collect()).collect();
    let rows: Vec<&str> = rows.iter().map(String::as_str).collect();
    nav.insert_rows(&ws, mw_bake::nav::HUMANOID, 0.5, &rows, |c| (c == '.').then_some(GridCell::new(0.0, mw_bake::nav::GROUND, PolyFlags::WALK))).expect("the floor");
    Place {
        ws,
        table,
        start: Vec3::new(4.1, 0.0, -2.4),
        placed: vec![
            put(10, "t_table", Vec3::ZERO, 0.0, Vec3::new(0.8, 0.4, 0.8)),
            put(1, "t_chair", Vec3::new(0.7, 0.0, -0.56), -0.5, seat),
            put(2, "t_chair", Vec3::new(-0.7, 0.0, 0.56), -0.5 + std::f32::consts::PI, seat),
        ],
        defs: BTreeMap::from([(chair.id.clone(), Arc::new(chair))]),
        nav: Box::new(nav),
        chairs: vec![PlacementId(1), PlacementId(2)],
        body: biped_asset(&[PULL, PUSH]),
    }
}

/// `place` in the game's walker app, and the NPC in it.
struct Scene {
    app: App,
    npc: Entity,
    ws: WorldspaceId,
    floor: f32,
    defs: BTreeMap<PlacementId, (Arc<InteractableDef>, Frame)>,
    chairs: Vec<PlacementId>,
}

impl Scene {
    fn new(place: Place) -> Self {
        bevy_log::tracing_subscriber::fmt().with_test_writer().with_env_filter("mw_walkers_bevy=info").try_init().ok();
        let Place { ws, table, start, placed, defs, nav, chairs, body } = place;
        let mut app = app_over::<Physics>(nav, true, |app| {
            app.add_plugins(InteractionPlugin).insert_resource(GameClock::new(GameInstant::from_minutes(10 * 60), 1.0));
            if !app.is_plugin_added::<TunablesPlugin>() {
                app.add_plugins(TunablesPlugin);
            }
            app.add_plugins(PhysicsPlugin::default()).insert_resource(ActiveWorldspace(Some(ws.clone())));
            crate::walkers::add_held(app);
        });
        app.add_plugins((AiSightPlugin::<Physics>::default(), SfAnimPlugin)).init_resource::<Over>().add_systems(Update, gather);
        load(&mut app, &sit("t.sit", 2.0));
        let at = |p: Vec3| WorldTransform { pos: WorldPos::from_f64(p.as_dvec3()), ..WorldTransform::IDENTITY };
        let floor = BodyDesc::new(BodyKind::Fixed, at(table - Vec3::Y * 0.5), ShapeRef::Box(Vec3::new(30.0, 0.5, 30.0)), Layer::STATIC);
        app.world_mut().resource_mut::<Physics>().insert(&ws, &floor);
        let mut seats = BTreeMap::new();
        for (p, shape) in placed {
            let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &BodyDesc::new(BodyKind::Fixed, p.transform, ShapeRef::Mesh(shape), Layer::STATIC));
            app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, p.id, body);
            if chairs.contains(&p.id) {
                let object = Frame { translation: p.transform.pos.to_f64().as_vec3(), rotation: p.transform.rotation };
                seats.insert(p.id, (defs[&p.base.id].clone(), object));
                app.world_mut().resource_mut::<Furniture>().list(&ws, bevy_math::IVec3::ZERO, p, RecordId::new("chair"));
            }
        }
        let home = WorldPos::from_f64((table + start).as_dvec3());
        let npc = spawn_wanderer(&mut app, &ws, home, NPC, 8);
        let drawn = app.world_mut().spawn((Transform::default(), Animator::new(body), AnimLod::forced(AnimTier::A0))).id();
        let cell = app.world_mut().spawn((CellCoord::default(), Transform::default())).id();
        app.world_mut().get_mut::<Mover>(npc).unwrap().animator = Some(drawn);
        let mut stack = DirectiveStack::new(ActorKey(NPC), now(&app));
        let stay = DirectiveKind::StayNear { home: Location::new(ws.clone(), home), radius: 3.0 };
        stack.push(DirectiveSpec::new(stay, DirectiveSource::Record).repeating(), now(&app), &MorrowindPolicy, &mut Vec::new());
        app.world_mut().resource_mut::<AiDirectives>().insert(stack);
        let ai = (AiActor(ActorKey(NPC)), DirectiveDrive::default(), AiAwareness::default(), Reaction::new(1.4));
        app.world_mut().entity_mut(npc).insert((Transform::default(), ChildOf(cell), ai));
        app.update();
        Self { app, npc, ws, floor: table.y, defs: seats, chairs }
    }

    fn feet(&self) -> Vec3 {
        self.app.world().get::<Mover>(self.npc).unwrap().loco.position.to_f64().as_vec3()
    }

    /// Where `chair` is now.
    fn chair(&self, chair: PlacementId) -> Frame {
        let w = self.app.world();
        let body = w.resource::<PhysicsStreaming>().body(&self.ws, chair).expect("a body");
        let at = w.resource::<Physics>().world(&self.ws).and_then(|p| p.pose(body)).expect("a pose");
        Frame { translation: at.pos.to_f64().as_vec3(), rotation: at.rotation }
    }

    /// How far `chair` is from where it was placed, m.
    fn moved(&self, chair: PlacementId) -> f32 {
        self.chair(chair).translation.distance(self.defs[&chair].1.translation)
    }

    /// Whether a body can stand at `feet`.
    fn free(&self, feet: Vec3) -> bool {
        let m = self.app.world().get::<Mover>(self.npc).unwrap();
        crate::npc_hold::stands_free(self.app.world().resource::<Physics>().world(&self.ws).unwrap(), feet, &m.params, None)
    }

    /// Whether there is room to push `chair` in from where its use says.
    fn room_behind(&self, chair: PlacementId) -> bool {
        let data = self.app.world().resource::<ObjectUseData>();
        let stand = data.table().get(&RecordId::new("chair.push_in")).and_then(|u| u.approach).expect("a stand spot");
        let seat = sf_interaction_bevy::sf_interaction::compose(&self.chair(chair), &self.defs[&chair].0.slots[0].local);
        self.free(stand.in_frame(&seat).0)
    }

    /// Whether the body stands on the floor, in nothing.
    fn stands(&self) -> bool {
        (self.feet().y - self.floor).abs() < 0.1 && self.free(self.feet())
    }

    /// Goes to `chair` and sits: whether it got there.
    fn sit(&mut self, chair: PlacementId) -> Option<DirectiveId> {
        let (def, object) = (self.defs[&chair].0.clone(), self.chair(chair));
        let owner = self.app.world_mut().spawn_empty().id();
        self.app.world_mut().write_message(IndexChange::Insert { placement: chair, def, object, owner, disabled: Default::default() });
        self.app.update();
        self.app.world_mut().resource_mut::<Over>().0.clear();
        let (id, npc) = (run_activity(&mut self.app, NPC, "t.sit"), self.npc);
        until(&mut self.app, 60, |app| doing(app, npc).as_deref() == Some("wait") || !results(app).is_empty());
        (doing(&self.app, npc).as_deref() == Some("wait")).then_some(id)
    }

    /// Gets up, and the chair is no longer offered: whether the activity ended.
    fn get_up(&mut self, id: DirectiveId, chair: PlacementId) -> bool {
        cancel(&mut self.app, NPC, id);
        let over = until(&mut self.app, 30, |app| !results(app).is_empty());
        self.app.world_mut().write_message(IndexChange::unload(chair));
        self.app.update();
        over
    }
}

/// Every chair of `place` after the other: it sits, gets up, pushes the chair back (one with no room behind it stays out),
/// and walks to the next; then once more to the ones that stayed out. How many did.
fn a_round_of_the_table(place: Place) -> usize {
    let mut s = Scene::new(place);
    let (mut go, mut out): (Vec<(PlacementId, bool)>, usize) = (s.chairs.iter().map(|c| (*c, false)).collect(), 0);
    while !go.is_empty() {
        let (chair, again) = go.remove(0);
        let id = s.sit(chair).unwrap_or_else(|| panic!("{chair:?} (again {again}): never sat, at {:.2}: {:?}", s.feet(), results(&s.app)));
        until(&mut s.app, 3, |_| false);
        let over = s.get_up(id, chair);
        println!("{chair:?}: up at {:.2}, the chair {:.3} m off its place", s.feet(), s.moved(chair));
        assert!(over && results(&s.app) == [Ok(Outcome::Ended)], "{chair:?}: {:?}", results(&s.app));
        assert!(s.stands(), "{chair:?}: left in the furniture at {:.2}", s.feet());
        assert_eq!(left(&s.app, s.npc, NPC), [""; 0], "{chair:?}");
        if s.moved(chair) > 0.05 {
            assert!(!s.room_behind(chair), "{chair:?}: not pushed back, {:.2} m off", s.moved(chair));
            if !again {
                out += 1;
                go.push((chair, true));
            }
        }
    }
    out
}

#[test]
fn it_sits_at_every_chair_of_a_real_table_in_turn() {
    let Some(place) = balmora() else { return };
    assert_eq!(a_round_of_the_table(place), 1, "the one with its back to the wall");
}

#[test]
fn it_sits_at_every_chair_of_a_made_up_table_in_turn() {
    assert_eq!(a_round_of_the_table(made_up()), 0);
}

/// A reaction gets it up at once, the chair drawn up to the table (no way out in front of it): it stands beside the chair,
/// which stays; the next time it sits there again.
fn up_at_once(place: Place) {
    let mut s = Scene::new(place);
    for chair in s.chairs.clone() {
        let id = s.sit(chair).unwrap_or_else(|| panic!("{chair:?}: never sat, at {:.2}: {:?}", s.feet(), results(&s.app)));
        raise(&mut s.app, s.npc, AwarenessBand::Suspicious);
        let npc = s.npc;
        assert!(until(&mut s.app, 2, |app| app.world().get::<WalkerSlotUse>(npc).is_none()), "{chair:?}: still in the chair");
        println!("{chair:?}: up at once at {:.2}, the chair {:.3} m off its place", s.feet(), s.moved(chair));
        assert!(s.stands(), "{chair:?}: put into the furniture at {:.2}", s.feet());
        s.app.world_mut().entity_mut(npc).insert((AiAwareness::default(), Reaction::new(1.4)));
        if on_stack(&s.app, NPC, id) {
            cancel(&mut s.app, NPC, id);
        }
        until(&mut s.app, 2, |_| false);
        s.app.world_mut().write_message(IndexChange::unload(chair));
        s.app.update();
    }
}

#[test]
fn up_at_once_it_stands_beside_the_chair_at_a_real_table() {
    let Some(place) = balmora() else { return };
    up_at_once(place);
}

#[test]
fn up_at_once_it_stands_beside_the_chair_at_a_made_up_table() {
    up_at_once(made_up());
}
