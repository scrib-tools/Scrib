//! `IN18d` reachability, noise to an NPC, over the real install (PROMPT step 4: before the owner
//! check IN-4 + IN-18): in Seyda Neen, the NPC nearest to a real dock crate and the NPC nearest to a
//! real swing door hear what the player does there, through the game's own wiring.
//!
//! The chain under test, each step the real one: the placement enters R0 through the game's hook
//! (the furniture hook attaches the crate's breakable def from the table `insert_records` builds; the
//! door hook indexes the door with `door_def`) → the shell makes its noise (a drop's physics contact,
//! a break from `PropDamage`, a door toggle) → `noise::report_noises` writes a perception
//! `NoiseEvent` → `sf_ai_bevy` hearing (`AiSightPlugin`, straight line: no nav graph here) puts it on
//! the listener's `AiAwareness`. The listener is an observer at the NPC reference's position.
//!
//! What a heard noise does is the AI's (`sf_ai` `AwarenessMeter::hear`): the door names and reveals
//! the player, so it makes the player's entry, but raises it only when the listener has a concern
//! about them (`MA4g`: wanted, trespassing, a watch; else the cap is `ai.awareness.unconcerned_cap`);
//! the band (Curious from 0.1) is what the game's band reactions (`AI8h2`, `mw_walkers_bevy`) turn
//! into "turn and look"; a drop or a break reveals
//! nobody, so it fills the NPC's distraction slot ("investigate the spot", ai.md "Noise"). The door
//! toggle itself (`DoorChanged`) and the contact are written here: their producers are tested in
//! `sf_interaction_bevy` (`tests_door`, `tests_impact`). Skips without an install.

use std::sync::Arc;

use bevy_app::{App, First, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use glam::{DVec3, Quat, Vec3};
use mw_game_core::player::HOST_KEY;
use mw_records::keys;
use sf_ai::{ActorKey, AwarenessBand, PerceptTarget};
use sf_ai_bevy::{AiAwareness, AiConcerning, AiObserver, AiSightPlugin, Perceivable};
use sf_controller::{GroundHit, GroundProbe, MoverParams, ProbeQuery};
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction::UserKey;
use sf_interaction_bevy::{DoorChanged, InteractionNoise, InteractionSettings, InteractionTick, NoiseSystems, PropDamage};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, PhysicsEvent, ShapeRef, SurfaceId};
use sf_physics_bevy::{Physics, PhysicsEvents, PhysicsFocus, PhysicsStreaming};
use sf_records::{RecordDb, SourceId};
use sf_world::{IndexedPlacement, Placement, PlacementClass, PlacementId};
use sf_world_bevy::{ActivateCx, PlacementSpawner};
use tes3::esp::{Cell, Door, Npc};

use crate::door::DoorHook;
use crate::index::FurnitureHook;
use crate::tests::{Nothing, app, cell, placement, tick};
use crate::tests_door::ws;

/// Seyda Neen's exterior cells (the docks and the village around them).
// tunables: const (a test fixture: the cells searched)
const SEYDA_NEEN: [(i32, i32); 9] = [(-3, -10), (-2, -10), (-1, -10), (-3, -9), (-2, -9), (-1, -9), (-3, -8), (-2, -8), (-1, -8)];
/// Interiors searched for swing doors: every cell whose name starts with this.
// tunables: const (a test fixture: the cells searched)
const INTERIORS: &str = "Seyda Neen";
/// A carried crate let go at chest height lands at about `sqrt(2 g h)`, h ~ 1 m (the noise reads the
/// speed; the impulse is set under the damage threshold so it lands whole).
// tunables: const (a test fixture: one drop's contact speed)
const DROP_SPEED_MPS: f32 = 4.4;
/// The listener's ear height above its reference (the AI's default eye height is the host's).
// tunables: const (a test fixture: an NPC's ears)
const EYE_M: f32 = 1.6;
/// The player, as the interaction names it.
const PLAYER: UserKey = UserKey::Player(HOST_KEY);

/// Nothing blocks a ray (hearing is the straight line here; sight is not under test).
#[derive(Resource, Default)]
struct OpenAir;

impl GroundProbe for OpenAir {
    fn probe(&self, _: &[ProbeQuery], out: &mut [Option<GroundHit>]) {
        out.fill(None);
    }
}

/// The interaction noises of the last ticks (what the shell made, before the bridge).
#[derive(Resource, Default)]
struct Made(Vec<InteractionNoise>);

fn made(mut noises: MessageReader<InteractionNoise>, mut out: ResMut<Made>) {
    out.0.extend(noises.read().cloned());
}

/// The real install's merged records, or `None` (skip) without one.
fn install_db() -> Option<Arc<RecordDb>> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let mut db = mw_records::load(&vfs, &install.game_files()).expect("the records load").db;
    mw_interaction::break_class::register_kinds(&mut db).expect("kinds");
    let source = db.add_source("breakables", &[]);
    let shipped = mw_base::GAME.text("records/breakables.ron");
    sf_records::apply_record_file(&mut db, source, &shipped, sf_records::RecordFormat::Ron).expect("the breakables");
    Some(Arc::new(db))
}

/// Every placement of `cell` with its reference's travel destination flag.
fn placements(db: &RecordDb, cell: &Cell) -> Vec<(Placement, bool)> {
    let mut refs: Vec<_> = cell.references.iter().collect();
    refs.sort_unstable_by_key(|(key, _)| **key);
    refs.into_iter()
        .filter_map(|(&(source, refr), r)| {
            let file = &db.source(SourceId(source)).name;
            mw_world::source::placement(db, file, refr, r).map(|p| (p, r.destination.is_some()))
        })
        .collect()
}

fn npcs<'a>(db: &RecordDb, all: &'a [(Placement, bool)]) -> Vec<&'a Placement> {
    all.iter().map(|(p, _)| p).filter(|p| p.class == PlacementClass::Actor && db.get::<Npc>(&p.base.id).is_some()).collect()
}

fn distance(a: &Placement, b: &Placement) -> f32 {
    a.transform.pos.delta_f32(b.transform.pos).length()
}

/// The (object, NPC) pair of `objects` x `npcs` closest together.
fn closest<'a>(objects: &[&'a Placement], npcs: &[&'a Placement]) -> Option<(&'a Placement, &'a Placement, f32)> {
    objects
        .iter()
        .flat_map(|o| npcs.iter().map(move |n| (*o, *n, distance(o, n))))
        .min_by(|a, b| a.2.total_cmp(&b.2))
}

/// The game's interaction wiring (breakables table and materials from the real records), the AI's
/// perception, and an active physics world focused at `at`.
fn hearing_app(db: &RecordDb, at: WorldPos) -> App {
    let mut app = app();
    let _ = crate::breakable::insert_records(&mut app, db);
    crate::material::add(&mut app);
    app.insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(PhysicsFocus(Some(at)))
        .init_resource::<Physics>()
        .init_resource::<PhysicsEvents>()
        .init_resource::<PhysicsStreaming>()
        .init_resource::<OpenAir>()
        .init_resource::<Made>()
        .add_plugins(AiSightPlugin::<OpenAir>::default())
        .add_systems(FixedUpdate, made.after(NoiseSystems::Emit));
    app.world_mut().resource_mut::<Physics>().worlds.set_active(Some(ws()));
    // Binds the tunables and syncs the materials.
    app.update();
    app
}

fn activate(app: &mut App, hook: &dyn PlacementSpawner, p: &Placement) {
    let world = app.world_mut();
    let cell_entity = world.spawn_empty().id();
    let worldspace = ws();
    let cx = ActivateCx { worldspace: &worldspace, cell: cell(), cell_entity, discard: false };
    hook.activate(world, &cx, &IndexedPlacement { placement: p.clone(), radius: 0.5 });
    tick(app, 1);
}

/// An NPC's ears at its reference.
fn listener(app: &mut App, npc: &Placement) -> Entity {
    let mover = Mover::new(npc.transform.pos, 0.0, MoverParams::default(), WorldPos::ORIGIN);
    app.world_mut().spawn((sf_ai_bevy::AiActor(ActorKey(1)), AiObserver { eye_m: EYE_M }, mover)).id()
}

/// Two fixed ticks (the bridge reports after hearing: heard on the next perception tick); the
/// interaction noises made meanwhile.
fn settle(app: &mut App) -> Vec<InteractionNoise> {
    app.world_mut().resource_mut::<Made>().0.clear();
    tick(app, 2);
    std::mem::take(&mut app.world_mut().resource_mut::<Made>().0)
}

fn awareness(app: &App, e: Entity) -> &sf_ai::AwarenessMeter {
    &app.world().get::<AiAwareness>(e).expect("an observer has a meter").0
}

#[test]
fn a_dropped_or_broken_dock_crate_and_a_slammed_door_reach_the_nearest_seyda_neen_npc() {
    let Some(db) = install_db() else { return };

    // The exterior: dock crates and barrels the breakables table lists, and the NPCs around them.
    let outside: Vec<(Placement, bool)> = SEYDA_NEEN
        .iter()
        .filter_map(|&grid| db.get::<Cell>(&keys::exterior(grid)))
        .flat_map(|c| placements(&db, c))
        .collect();
    let mut probe = App::new();
    let _ = crate::breakable::insert_records(&mut probe, &db);
    let table = probe.world().resource::<crate::BreakablesTable>().clone();
    let crates: Vec<&Placement> = outside.iter().map(|(p, _)| p).filter(|p| table.get(&p.base.id).is_some()).collect();
    let people = npcs(&db, &outside);
    eprintln!("Seyda Neen exterior: {} breakables, {} NPCs", crates.len(), people.len());
    let (object, npc, d) = closest(&crates, &people).expect("a breakable and an NPC in Seyda Neen");
    eprintln!("closest: {} -> {} at {d:.1} m", object.base.id.as_str(), npc.base.id.as_str());

    // A drop: the crate's body lands; one unrevealed noise; the NPC's distraction is the spot.
    let mut app = hearing_app(&db, object.transform.pos);
    activate(&mut app, &FurnitureHook(Arc::new(Nothing)), object);
    let body = {
        let desc = BodyDesc {
            mass: Some(10.0),
            ..BodyDesc::new(BodyKind::Dynamic { asleep: false }, object.transform, ShapeRef::Box(Vec3::splat(0.4)), Layer::PROP)
        };
        app.world_mut().resource_mut::<Physics>().insert(&ws(), &desc)
    };
    let below = WorldTransform { pos: object.transform.pos.offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY };
    let ground = app.world_mut().resource_mut::<Physics>().insert(&ws(), &BodyDesc::fixed(below, ShapeRef::Box(Vec3::splat(0.5)), Layer::STATIC));
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws(), object.id, body);
    let ears = listener(&mut app, npc);
    tick(&mut app, 1);
    let unbroken = 0.5 * app.world().resource::<InteractionSettings>().0.impact_impulse_min_ns;
    app.world_mut().resource_mut::<PhysicsEvents>().0 = vec![PhysicsEvent::Contact {
        a: body,
        b: ground,
        // Under the damage threshold: it lands whole (the break is the next case).
        impulse: unbroken,
        speed: DROP_SPEED_MPS,
        slide: 0.0,
        point: object.transform.pos,
        normal: Vec3::Y,
        surfaces: [SurfaceId::DEFAULT; 2],
    }];
    app.world_mut().run_schedule(First);
    let drop = settle(&mut app);
    eprintln!("drop: {:?}", drop.iter().map(|n| (n.case, n.loudness_m)).collect::<Vec<_>>());
    assert_eq!(drop.len(), 1, "one noise for the landing: {drop:?}");
    assert_eq!(drop[0].case, sf_interaction::NoiseCase::Impact, "it landed whole");
    assert!(drop[0].loudness_m >= d, "the drop ({} m) reaches {} m away", drop[0].loudness_m, d);
    let heard = awareness(&app, ears).distraction().copied().expect("the NPC heard the drop");
    assert!(heard.at.delta_f32(object.transform.pos).length() < 0.01, "the distraction is the crate's spot");
    assert!(awareness(&app, ears).entries().is_empty(), "a drop names nobody");

    // A break by the player: one unrevealed noise, louder; the distraction moves to it.
    app.world_mut().write_message(PropDamage {
        placement: object.id,
        amount: 1.0e4,
        kind: mw_interaction::breakable::kind::BLUNT,
        point: Vec3::ZERO,
        dir: Vec3::NEG_Y,
        culprit: Some(PLAYER),
    });
    let broke = settle(&mut app);
    eprintln!("break: {:?}", broke.iter().map(|n| (n.case, n.loudness_m)).collect::<Vec<_>>());
    let brk = broke.iter().find(|n| n.case == sf_interaction::NoiseCase::Break).expect("the crate broke with a noise");
    assert!(brk.loudness_m >= d, "the break ({} m) reaches {} m away", brk.loudness_m, d);
    let heard_break = awareness(&app, ears).distraction().copied().expect("the NPC heard the break");
    assert!(heard_break.tick > heard.tick && heard_break.loudness_m >= heard.loudness_m, "{heard_break:?} after {heard:?}");
    assert!(awareness(&app, ears).entries().is_empty(), "a break names nobody");

    // A slammed door: the swing door (no destination) with an NPC closest to it, inside or out.
    let mut rooms: Vec<Vec<(Placement, bool)>> = vec![outside.clone()];
    for (_, c) in db.iter::<Cell>() {
        if c.is_interior() && c.name.starts_with(INTERIORS) {
            rooms.push(placements(&db, c));
        }
    }
    let pick = rooms
        .iter()
        .filter_map(|all| {
            let doors: Vec<&Placement> =
                all.iter().filter(|(p, travel)| !travel && p.class == PlacementClass::Door && db.get::<Door>(&p.base.id).is_some()).map(|(p, _)| p).collect();
            closest(&doors, &npcs(&db, all))
        })
        .min_by(|a, b| a.2.total_cmp(&b.2));
    let (door, npc, d) = pick.expect("a swing door with an NPC in Seyda Neen");
    eprintln!("door: {} -> {} at {d:.1} m", door.base.id.as_str(), npc.base.id.as_str());
    let slam = |concerning: bool| {
        let mut app = hearing_app(&db, door.transform.pos);
        slam_beside(&mut app, door, npc, concerning)
    };
    assert_eq!(slam(false), AwarenessBand::Unaware, "a door is no reason to watch an innocent player");
    assert!(slam(true) >= AwarenessBand::Curious, "a wanted player's door is");
}

/// The door toggled by the player with `npc`'s ears beside it: the band the NPC ends in. `concerning`: the player
/// carries [`AiConcerning`] (wanted, trespassing), which a revealing noise needs to raise anyone (`MA4g`,
/// `ai.awareness.unconcerned_cap`).
fn slam_beside(app: &mut App, door: &Placement, npc: &Placement, concerning: bool) -> AwarenessBand {
    let player = PerceptTarget::Player(HOST_KEY);
    activate(app, &DoorHook(Arc::new(Nothing)), door);
    let ears = listener(app, npc);
    if concerning {
        // tunables: const (a test fixture: a standing player's chest and head)
        app.world_mut().spawn((Perceivable { target: player, chest_m: 1.2, head_m: 1.6 }, AiConcerning));
    }
    tick(app, 1);
    let now = app.world().resource::<InteractionTick>().0;
    app.world_mut().write_message(DoorChanged(sf_interaction::DoorChanged { placement: door.id, open: true, user: Some(PLAYER), tick: now }));
    let slam = settle(app);
    assert_eq!(slam.len(), 1, "one noise for the toggle: {slam:?}");
    assert!(slam[0].reveals_maker);
    let meter = awareness(app, ears);
    let entry = meter.get(player).expect("the noise reached the listener and named the player");
    eprintln!("door ({} m) heard, concerning {concerning}: level {}", slam[0].loudness_m, entry.level);
    meter.band(player)
}

/// The door block of the test above over a made-up room, so CI runs it without an install (BG-400).
#[test]
fn a_slammed_door_alarms_only_who_has_a_reason_to_watch() {
    let door = crate::tests_door::door().placement;
    // tunables: const (a test fixture: a listener 2 m from the door, inside a door's 8 m reach)
    let mut beside = placement(PlacementId(41), "made_up_listener", DVec3::ZERO, Quat::IDENTITY).placement;
    beside.transform.pos = door.transform.pos.offset(Vec3::new(2.0, 0.0, 0.0));
    let db = RecordDb::default();
    let slam = |concerning: bool| slam_beside(&mut hearing_app(&db, door.transform.pos), &door, &beside, concerning);
    assert_eq!(slam(false), AwarenessBand::Unaware, "an innocent player's door raises nobody");
    assert!(slam(true) >= AwarenessBand::Curious, "a wanted player's door does");
}
