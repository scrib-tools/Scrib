//! `OU5`: the object-use lab's kit, round and reachability (CONTRIBUTING "A check is proven reachable first"), what the
//! owner's IN-OU check asks:
//! - the kit loads, its rows are the lab's actions on Alt+5 and Alt+6 (free in the game's bindings), each press answers;
//! - the round: the driver's steps in order over a scripted run, its timings the lab's tunables (an override changes it);
//! - over the real install, the base mod's `object_use.ron` and the last bake: the cup binds to `cup`, its four uses
//!   play clips of the humanoid graph with the marks they need (`attach`, the put-down's `release`), the table top is
//!   at the clips' 0.80 m, the cup stands on it; the chair is a `chair` that leads in through `chair.pull_out` from its
//!   stand spot, its seat faces the table, it stands on the floor;
//! - on the level's own navmesh: the NPC's walks (approach, cup spot, the chair's stand spot and back) are walkable.
//!
//! The uses on a drawn body (the cup on the hand grip through pick-up, carry, drink and put-down; the chair pulled out,
//! sat on, pushed back in on the baked clips) are `mw_walkers_bevy`'s tests on the game's schedule:
//! `held_real_tests::an_npc_picks_up_carries_drinks_and_puts_down_a_cup_on_the_baked_clips` and
//! `lead_in_tests::on_the_baked_clips_an_npc_pulls_out_sits_stands_and_pushes_in`.

use mw_interaction_bevy::PackVocabulary;
use mw_interaction_bevy::data::rebuild;
use sf_interaction_bevy::sf_interaction::TagId;
use sf_interaction_bevy::sf_interaction::data::{ObjectFacts, register_kinds};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{InteractionData, InteractionDataChanged, ObjectUseData};
use sf_nav::{Goal, NavBackend, PathQuery, PathStatus, QueryFilter};
use sf_nav_recast::{RecastBackend, RecastConfig};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_scenekit_bevy::{ActiveKit, ScenekitPlugin, press};
use sf_tunables_bevy::TunablesPlugin;
use sf_tunables_bevy::sf_tunables::Value;
use sf_world::WorldspaceId;

use super::*;

const OBJECT_USE: &str = include_str!("../../../mw_mods/data/records/object_use.ron");
/// The stock third-person skeleton the humanoid graph is baked on.
const SKELETON: &str = "meshes/base_anim.nif";

/// How far behind the seat `chair.pull_out` starts (`object_use.ron` `approach`; the chair test checks it on the data,
/// the navmesh test walks to it).
const STAND_BEHIND_M: f32 = 0.95;

fn level() -> Level {
    crate::level::find(LEVEL).expect("the object-use level").1
}

fn spawn(level: &Level, name: &str) -> Vec3 {
    level.spawns.iter().find(|s| s.name == name).unwrap_or_else(|| panic!("spawn {name}")).at
}

fn placed<'a>(level: &'a Level, name: &str) -> &'a sf_level::Placed {
    level.placed.iter().find(|p| p.name.as_deref() == Some(name)).unwrap_or_else(|| panic!("{name} placed"))
}

/// The kit's rows are the lab's actions on Alt+5 and Alt+6; without the NPC `restart` says so, `reload` answers what
/// the table holds.
#[test]
fn the_object_use_lab_kit_answers_each_press() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin)).init_resource::<ButtonInput<KeyCode>>();
    let kit = crate::level::kit::find(LEVEL).expect("parses").expect("the lab has a kit");
    app.insert_resource(ActiveKit { scene: "level-object-use".into(), kit });
    app.add_plugins(ScenekitPlugin);
    add(&mut app, &level(), None);
    app.update();
    let kit = app.world().resource::<ActiveKit>().kit.clone();
    let actions = app.world().resource::<sf_scenekit_bevy::KitActions>();
    kit.check_bindings(|_| false, |a| actions.has(a)).expect("every row is an action");
    for id in ACTIONS {
        assert!(actions.has(id), "{id}");
    }
    let keys: Vec<u8> = kit.quick_keys().iter().map(|(k, _)| k.digit()).collect();
    assert_eq!(keys, [5, 6]);
    assert_eq!(press(app.world_mut(), "restart", None), Ok("no lab NPC".to_owned()));
    assert_eq!(press(app.world_mut(), "reload", None), Ok("object_use.ron: not loaded".to_owned()));
}

/// One scripted round: every step in order with its ask, then the round again; a step that never ends starts over.
#[test]
fn the_round_runs_every_step_in_order_and_starts_over() {
    let pace = Pace::default();
    let mut s = Seen { chair_free: true, ..Seen::default() };
    let mut step = Step::Start;
    let mut asks = Vec::new();
    let mut go = |step: &mut Step, t: f32, s: &Seen| {
        if let Some((to, ask)) = next(*step, t, s, &pace) {
            *step = to;
            asks.extend(ask);
        }
    };
    go(&mut step, 0.0, &s);
    s.walk_done = true;
    go(&mut step, 0.0, &s);
    go(&mut step, 0.0, &s);
    assert_eq!(step, Step::PickUp);
    s.running = Some(PICK_UP.into());
    s.holds = true;
    go(&mut step, 1.0, &s);
    assert_eq!(step, Step::PickUp, "the pick-up runs");
    s.running = Some(CARRY.into());
    go(&mut step, 0.0, &s);
    go(&mut step, pace.carry_s * 0.5, &s);
    assert_eq!(step, Step::Carry, "carries {} s first", pace.carry_s);
    go(&mut step, pace.carry_s, &s);
    go(&mut step, 0.1, &s);
    assert_eq!(step, Step::Drink, "the carry is still running: the drink has not started");
    s.running = Some(DRINK.into());
    go(&mut step, 0.0, &s);
    s.running = Some(CARRY.into());
    go(&mut step, 0.0, &s);
    go(&mut step, pace.carry_s, &s);
    assert_eq!(step, Step::PutDown);
    s.running = Some(PUT_DOWN.into());
    go(&mut step, 0.5, &s);
    s.running = None;
    s.holds = false;
    go(&mut step, 0.0, &s);
    go(&mut step, pace.settle_s, &s);
    assert_eq!(step, Step::Sit);
    s.chair_free = false;
    s.seated = true;
    go(&mut step, 3.0, &s);
    go(&mut step, pace.sit_s, &s);
    assert_eq!(step, Step::Leave);
    s.seated = false;
    go(&mut step, 1.0, &s);
    assert_eq!(step, Step::Leave, "waits for the push-in");
    s.chair_free = true;
    go(&mut step, 0.0, &s);
    assert_eq!(step, Step::Start);
    assert_eq!(
        asks,
        [Ask::GoTo(APPROACH), Ask::GoTo(SPOT), Ask::Hold, Ask::Use(DRINK), Ask::Use(PUT_DOWN), Ask::Sit, Ask::Stand]
    );
    // Stuck: a walk that never ends starts over after the timeout.
    let stuck = Seen::default();
    assert_eq!(next(Step::ToSpot, pace.step_timeout_s - 0.1, &stuck, &pace), None);
    assert_eq!(next(Step::ToSpot, pace.step_timeout_s + 0.1, &stuck, &pace), Some((Step::Start, Some(Ask::Restart))));
}

/// The round's timings are the lab's tunables, registered by its `add`: an override of the carry time moves the drink.
#[test]
fn an_override_of_the_carry_time_changes_when_the_npc_drinks() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, TunablesPlugin));
    add(&mut app, &level(), None);
    let seen = Seen { running: Some(CARRY.into()), holds: true, ..Seen::default() };
    let t = CARRY_S.default_value() + 0.5;
    assert!(next(Step::Carry, t, &seen, &Pace::read(app.world())).is_some(), "drinks after the default carry");
    {
        let mut tunables = app.world_mut().resource_mut::<sf_tunables_bevy::Tunables>();
        let id = tunables.0.id_of(&CARRY_S).expect("registered").untyped();
        tunables.0.set(id, Value::Float(f64::from(t) + 1.0)).expect("in range");
    }
    assert_eq!(next(Step::Carry, t, &seen, &Pace::read(app.world())), None, "carries longer after the override");
}

/// The real install's records and the last bake (skips without either; run `bevyrrowind bake`).
fn real() -> Option<(RecordDb, sf_bake::Store, sf_bake::Manifest)> {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return None;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let db = mw_records::load(&vfs, &install.game_files()).unwrap().db;
    let store = mw_bake::default_cache_root().and_then(|root| sf_bake::Store::open(root).ok())?;
    let Ok(manifest) = store.load_manifest(&mw_bake::profile_name(&install)) else {
        eprintln!("no bake for this install (run `bevyrrowind bake`); skipping");
        return None;
    };
    Some((db, store, manifest))
}

/// `OU5` reachability over the real install and the last bake (module docs).
#[test]
fn the_lab_cup_and_chair_resolve_their_uses_clips_and_marks_on_the_real_content() {
    let level = level();
    let Some((mut db, store, manifest)) = real() else { return };
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw-object-use", &[]);
    assert!(apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).unwrap().errors.is_empty());
    let mut app = App::new();
    app.add_message::<InteractionDataChanged>().add_message::<ObjectUseChanged>();
    app.insert_resource(PackVocabulary(mw_interaction::data::vocabulary()));
    rebuild(app.world_mut(), &db);
    let (defs, uses) = (app.world().resource::<InteractionData>(), app.world().resource::<ObjectUseData>());
    let class_of = |id: &str, kind: &str| defs.prop_class(&ObjectFacts { record: RecordId::new(id), model: None, class: TagId::of(kind) }).cloned();

    // The cup: bound to the class the round's uses are of, on the table top at the clips' 0.80 m.
    let cup = placed(&level, "cup");
    assert!(cup.id.eq_ignore_ascii_case(CUP));
    assert!(db.get::<tes3::esp::MiscItem>(&RecordId::new(&cup.id)).is_some(), "the cup is a loose item record");
    let class = uses.table().get(&RecordId::new(PICK_UP)).expect("the pick-up").class.clone();
    assert_eq!(class_of(&cup.id, "misc"), Some(class));
    // BG-218: no breakable class, so a drop (the put-down lets go above the floor, BG-215) never breaks it.
    assert_eq!(mw_interaction::breakable::class_of(mw_interaction::breakable::Source::Misc, &cup.id, ""), None, "the lab's cup can't break");
    let table = level.objects.iter().find(|o| o.name.as_deref() == Some("table")).expect("the table");
    let sf_level::Shape::Box { size } = table.shape else { panic!("the table is a box") };
    assert!((table.at.y + size.y - 0.8).abs() < 1e-4, "table top at 0.80 m");
    // Its height on the top: `the_lab_cup_stands_on_the_table_top` (the body's bottom, BG-217).
    assert!((cup.at.x - table.at.x).abs() < size.x / 2.0 && (cup.at.z - table.at.z).abs() < size.z / 2.0, "the cup over the table");

    // Each use the round runs plays a clip of the humanoid graph with the marks it needs.
    let library = mw_bake::anim::AnimLibrary::new(store.clone(), manifest.clone());
    let anim = library.load(SKELETON, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph is baked");
    let marks = |use_id: &str| -> Vec<String> {
        let u = uses.table().get(&RecordId::new(use_id)).unwrap_or_else(|| panic!("{use_id} in object_use.ron"));
        let clip = anim.graph.slot_clip(&u.clips.0).unwrap_or_else(|| panic!("{use_id}: no clip {} on the humanoid graph", u.clips.0));
        anim.clips[usize::from(clip)].events.iter().map(|e| e.name.clone()).collect()
    };
    for (use_id, need) in [(PICK_UP, "attach"), (CARRY, "attach"), (DRINK, "attach"), (PUT_DOWN, "release"), ("chair.pull_out", "release"), ("chair.push_in", "release")] {
        let m = marks(use_id);
        println!("{use_id}: marks {m:?}");
        assert!(m.iter().any(|n| n == need), "{use_id}'s clip has its `{need}` mark (re-bake?)");
    }

    // The chair: a `chair` leading in from its stand spot, its seat facing the table, the spot reachable below.
    let chair = placed(&level, "chair");
    assert_eq!(class_of(&chair.id, "stat"), Some(RecordId::new("chair")));
    let lead = uses.table().get(&RecordId::new("chair.pull_out")).expect("the pull-out");
    let approach = lead.approach.expect("pulled out from its stand spot (IN9b2)");
    let furniture = mw_interaction_bevy::load_defs(&store, &manifest);
    let def = furniture.get(&RecordId::new(&chair.id)).expect("the chair's baked def");
    let slot = def.slots.first().expect("a seat slot");
    let turn = Quat::from_rotation_y(chair.yaw.to_radians());
    let seat = Frame { translation: chair.at + turn * slot.local.translation, rotation: turn * slot.local.rotation };
    let front = seat.rotation * Vec3::Z;
    // Half a metre ahead of the seat is over the table: the sitter faces it.
    let ahead = seat.translation + front * 0.5 - table.at;
    println!("chair seat at {}, front {front}", seat.translation);
    assert!(ahead.x.abs() < size.x / 2.0 && ahead.z.abs() < size.z / 2.0, "the seat faces the table: front {front}");
    // BG-220: the player's Sit on it binds a whole chain (enter, loop, exit) of the player's baked seat clips, as
    // `mw_player_bevy::add` resolves them (the binder's sets over `exterior::player_clips`, fallback family `seat.chair`).
    let clips = crate::exterior::player_clips(&store, &manifest, Some(&crate::sit_repro_tests::base_db()));
    let sets = sf_interaction_bevy::SeatClipSets::from_names(clips.slots.iter().map(|c| c.slot.as_str()), "seat.chair");
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a seat height in whole cm")]
    let band = (slot.band * 100.0).round() as u16;
    let name = |key: Option<sf_action::SlotKey>| key.and_then(|k| clips.slots.iter().find(|c| sf_action::SlotKey::of(&c.slot) == k)).map(|c| c.slot.clone());
    let bound = sets.resolve_chain(&slot.clips.0, band).unwrap_or_else(|| panic!("no whole seat chain for family {:?} at {band} cm", slot.clips.0));
    let side = sf_interaction_bevy::sf_interaction::Side::Front;
    let clip_names = [name(bound.enter(side)), name(bound.seated()), name(bound.exit(side))];
    let nearest = sets.resolve(&slot.clips.0, band).map(|s| [name(s.enter(side)), name(s.seated()), name(s.exit(side))]);
    println!("chair seat clips: family {:?}, band {band} cm -> {clip_names:?} (the nearest band alone, bound before BG-220: {nearest:?})", slot.clips.0);
    assert!(clip_names.iter().all(Option::is_some), "the player's Sit on the lab chair plays an enter, a loop and an exit: {clip_names:?}");
    let (stand, _) = approach.in_frame(&seat);
    println!("pull-out stand spot {stand}");
    assert!((stand.with_y(0.0) - (chair.at.with_y(0.0) + Vec3::new(0.0, 0.0, STAND_BEHIND_M))).length() < 0.05, "the stand spot the navmesh test walks to");
}

/// The NPC's walks on the level's own navmesh: its spawn to the cup's spot through the approach, from there to the
/// chair's stand spot (behind the backrest) and back to the approach.
#[test]
fn the_lab_npc_walks_are_on_the_level_navmesh() {
    let level = level();
    let ws = crate::level::worldspace(&level.name);
    let dir = tempfile::tempdir().unwrap();
    let nav = crate::level::nav::build(&level, &ws, sf_bake::Store::open(dir.path()).unwrap()).unwrap();
    let mut backend = RecastBackend::new(RecastConfig::new(mw_bake::nav::classes())).unwrap();
    assert_eq!(crate::level::nav::insert(&mut backend, &nav), 0);
    let at = |v: Vec3| Location::new(ws.clone(), WorldPos::from_f64(v.as_dvec3()));
    let filter = QueryFilter::for_class(&mw_bake::nav::areas(), mw_bake::nav::HUMANOID);
    let path = |from: Vec3, to: Vec3| {
        let p = backend.find_path_now(PathQuery::new(mw_bake::nav::HUMANOID, at(from), Goal::Point(at(to)), filter.clone())).expect("a path query");
        let end = p.waypoints.last().expect("waypoints").pos.to_f64().as_vec3();
        (p.status, (end - to).with_y(0.0).length())
    };
    let npc = spawn(&level, level.actors.first().map(|a| a.spawn.as_str()).expect("the NPC"));
    let (approach, spot) = (spawn(&level, APPROACH), spawn(&level, SPOT));
    // The chair's stand spot behind its seat (its position is the chair test's; the seat sits over the
    // chair's origin within a few cm, so the spot is taken behind the chair's origin along +Z, away from the table).
    let chair = placed(&level, "chair").at.with_y(0.0);
    let stand = chair + Vec3::new(0.0, 0.0, STAND_BEHIND_M);
    for (name, from, to) in [("spawn -> approach", npc, approach), ("approach -> cup spot", approach, spot), ("cup spot -> chair's stand spot", spot, stand), ("stand spot -> approach", stand, approach)] {
        let (status, off) = path(from, to);
        println!("{name}: {status:?}, ends {off:.2} m from the goal");
        assert_eq!(status, PathStatus::Complete, "{name}");
        assert!(off < 0.2, "{name} ends on its goal: {off} m");
    }
}

/// BG-212: the chair stands on the floor (its model's lowest visible point at the ground, within 2 cm).
#[test]
fn the_lab_chair_stands_on_the_floor() {
    let level = level();
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).expect("the install mounts").vfs;
    let content = mw_records::load(&vfs, &install.game_files()).expect("the records load");
    for (p, def) in crate::level::actors::resolve_placed(&level, &content.db).iter().zip(&level.placed) {
        if def.name.as_deref() != Some("chair") {
            continue;
        }
        let model = mw_nif::load(&vfs.read(p.model.as_ref().expect("a mesh")).expect("reads")).expect("parses");
        let (lo, _) = mw_nif::visible_bounds(&model).expect("visible geometry");
        let bottom = def.at.y + lo[1];
        assert!(bottom.abs() < 0.02, "the chair stands on the floor: bottom {bottom} m");
    }
}

/// The cup's body as the game builds it (its baked body shape at the level's placement) beside the table's box, in
/// a world of their own: (world, cup body, cup pose, table top height). `None` without an install or a bake.
fn cup_on_table() -> Option<(Physics, WorldspaceId, BodyId, WorldTransform, f32)> {
    use sf_physics::{BodyDesc, BodyShape, Layer, ShapeRef};
    let level = level();
    let (db, store, manifest) = real()?;
    let ws = crate::level::worldspace(&level.name);
    let placed = crate::level::actors::resolve_placed(&level, &db);
    let cup = placed.iter().zip(&level.placed).find(|(_, d)| d.name.as_deref() == Some("cup")).map(|(p, _)| p).expect("the cup resolves");
    let model = cup.model.as_ref().expect("a mesh");
    let digest = manifest.get(sf_physics::steps::BODY_COOK, model.as_str()).expect("the cup's body shape is baked (re-bake?)");
    let shape = std::sync::Arc::new(BodyShape::from_bytes(&store.get(&digest).expect("reads")).expect("a body shape"));
    let table = level.objects.iter().find(|o| o.name.as_deref() == Some("table")).expect("the table");
    let sf_level::Shape::Box { size } = table.shape else { panic!("the table is a box") };
    let mut physics = Physics::default();
    let centre = WorldPos::from_f64((table.at + Vec3::Y * 0.5 * size.y).as_dvec3());
    physics.insert(&ws, &BodyDesc::fixed(WorldTransform { pos: centre, ..WorldTransform::IDENTITY }, ShapeRef::Box(size * 0.5), Layer::STATIC));
    let body = physics.insert(&ws, &BodyDesc::item(cup.transform, ShapeRef::Body(shape), Layer::DEBRIS, Some(0.3)));
    physics.world_mut(&ws).expect("the lab's world").refresh_queries();
    Some((physics, ws, body, cup.transform, table.at.y + size.y))
}

/// BG-218: a cup gone from the world (the player took it, something broke it) is placed again at a round's start,
/// once: a new placement of the world overlay with the level's record and pose. A cup still in the world, one never
/// seen yet (the level still loading) and one placed and still streaming in are left alone.
#[test]
fn a_cup_gone_from_the_world_is_placed_again_once() {
    use sf_physics_bevy::ItemBase;
    use sf_world::{Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef};
    let ws = crate::level::worldspace(LEVEL);
    let at = WorldTransform { pos: WorldPos::from_f64(glam::DVec3::new(-0.07, 0.87, 0.33)), ..WorldTransform::IDENTITY };
    let cup = Placement { id: PlacementId(7), base: RecordRef::new("MISC", CUP), model: None, transform: at, class: PlacementClass::Dynamic, flags: PlacementFlags::empty() };
    let mut world = World::new();
    world.insert_resource(WorldOverlay::default());
    world.insert_resource(ObjectUseLab { cup_placed: cup_of(&ws, std::slice::from_ref(&cup)), ..ObjectUseLab::default() });
    // The cup the lab placed and waits for: its overlay placement.
    let coming = |world: &World| {
        let id = world.resource::<ObjectUseLab>().cup_coming?;
        let overlay = world.resource::<WorldOverlay>().0.read().unwrap();
        let (w, p) = overlay.placed(id).filter(|_| overlay.is_spawned(id) && !overlay.is_removed(id))?;
        Some((id, w.clone(), p.base.id.as_str().to_owned(), p.transform))
    };
    assert!(!recover_cup(&mut world), "never seen: the level is still loading");
    world.resource_mut::<ObjectUseLab>().cup_rest = Some(at);
    let live = world.spawn(ItemBase { base: cup.base.clone(), model: None }).id();
    assert!(!recover_cup(&mut world), "the cup is in the world");
    // Broken or taken: its item is gone.
    world.despawn(live);
    assert!(recover_cup(&mut world), "gone: placed again");
    let (first, w, base, pose) = coming(&world).expect("a new overlay placement");
    assert_eq!((w, base.as_str(), pose), (ws.clone(), CUP, at), "the level's cup, where the level has it");
    assert_ne!(first, cup.id, "a new placement (the level's own id stays removed)");
    assert!(!recover_cup(&mut world), "placed and still streaming in: not twice");
    assert_eq!(coming(&world).map(|c| c.0), Some(first));
    // It streamed in, then is lost again: one more.
    let live = world.spawn(ItemBase { base: cup.base.clone(), model: None }).id();
    assert!(!recover_cup(&mut world));
    assert_eq!(world.resource::<ObjectUseLab>().cup_coming, None, "seen in the world: no longer awaited");
    world.despawn(live);
    assert!(recover_cup(&mut world), "lost again: placed again");
    assert_ne!(coming(&world).map(|c| c.0), Some(first));
}

/// BG-217 (owner 2026-12-03, IN-OU: "the cup sits a bit embedded in the table top"): a `placed` entry puts the
/// model's origin at `at`, and the cup's origin is not its bottom. Over the real install and the last bake, the cup's
/// body stands on the table's top (its lowest point within 1 cm of it), not in the table.
#[test]
fn the_lab_cup_stands_on_the_table_top() {
    let Some((physics, ws, body, pose, top)) = cup_on_table() else { return };
    let (lo, hi) = physics.world(&ws).expect("the lab's world").local_bounds(body).expect("the cup's bounds");
    let bottom = pose.pos.to_f64().as_vec3().y + lo.y;
    println!("cup: body bounds {lo} .. {hi} about its origin, bottom at {bottom} m, table top {top} m");
    assert!((bottom - top).abs() < 0.01, "the cup stands on the table top: its bottom at {bottom} m, the top at {top} m (origin {} m above its bottom)", -lo.y);
}

/// The player can aim at the cup (owner 2026-12-03, IN-OU: no prompt on it): the focus ray (`mw_player_bevy`
/// `focus_ray`: the first hit on the statics', props' and debris' layers; a body with no placement, the table,
/// blocks) from a standing eye on each side the NPC and the chair leave open hits the cup's body first.
#[test]
fn the_focus_ray_reaches_the_lab_cup_from_every_open_side() {
    use sf_controller::ProbeQuery;
    use sf_physics::Layer;
    let Some((physics, ws, body, pose, _)) = cup_on_table() else { return };
    let w = physics.world(&ws).expect("the lab's world");
    let (lo, hi) = w.local_bounds(body).expect("the cup's bounds");
    let aim = pose.pos.offset(Vec3::Y * 0.5 * (lo.y + hi.y));
    let at = pose.pos.to_f64().as_vec3();
    for (side, offset) in [("north", Vec3::new(0.0, 0.0, -1.3)), ("east", Vec3::new(1.5, 0.0, 0.0)), ("west", Vec3::new(-1.5, 0.0, 0.0))] {
        for eye_y in [1.2, 1.7] {
            let eye = WorldPos::from_f64((at + offset).with_y(eye_y).as_dvec3());
            let to = eye.delta_f32(aim);
            let hit = w.probe(Layer::STATIC.union(Layer::PROP).union(Layer::DEBRIS)).cast(&ProbeQuery::ray(eye, to.normalize(), to.length() + 1.0));
            println!("{side}, eye {eye_y} m: first hit {:?}", hit.as_ref().map(|(b, h)| (*b == body, h.distance)));
            assert_eq!(hit.map(|(b, _)| b), Some(body), "from the {side} (eye {eye_y} m) the focus ray hits the cup first");
        }
    }
}

/// Reach and place ("Stand pose", owner 2026-12-07): the NPC arriving at the lab's cup spot can reach the cup on the
/// table, so its pick-up starts (aligning first if needed) and is not refused, and the put-down back on the same spot
/// too. Over the real install, the last bake's humanoid arm (rest pose, body scale 1), the level's table and cup and
/// the walkers' capsule; the framework's own stand rule (`mw_walkers_bevy::npc_hold::stand`).
#[test]
fn the_lab_npc_can_reach_the_cup_from_its_spot() {
    use mw_walkers_bevy::npc_hold::{Stand, stand};
    use sf_interaction_bevy::sf_interaction::InteractParams;
    let level = level();
    let Some((physics, ws, body, pose, _)) = cup_on_table() else { return };
    let Some((_, store, manifest)) = real() else { return };
    let library = mw_bake::anim::AnimLibrary::new(store, manifest);
    let a = library.load(SKELETON, mw_graphs::Template::Humanoid.path()).expect("the humanoid graph is baked");
    let animator = sf_anim_bevy::Animator::new(std::sync::Arc::new(sf_anim_bevy::AnimAsset::new(a.skeleton, a.graph, a.clips).expect("an asset")));
    let p = InteractParams::default();
    let reach = mw_walkers_bevy::held_host::reach_body(&animator, true, Vec3::ONE, p.use_trunk_reach_m).expect("the right arm");
    let w = physics.world(&ws).expect("the lab's world");
    let (lo, hi) = w.local_bounds(body).expect("the cup's bounds");
    let target = pose.pos.offset(pose.rotation * ((lo + hi) / 2.0)).to_f64().as_vec3();
    let feet = WorldPos::from_f64(spawn(&level, SPOT).as_dvec3());
    let yaw = {
        let d = (target - feet.to_f64().as_vec3()).with_y(0.0);
        d.x.atan2(d.z)
    };
    let result = stand(w, feet, yaw, &sf_controller::MoverParams::default(), &reach, target, body, &p);
    println!("lab cup from {SPOT}: {result:?} (reach {reach:?})");
    assert!(!matches!(result, Stand::Out(_)), "the NPC reaches the lab cup from its spot: {result:?}");
}
