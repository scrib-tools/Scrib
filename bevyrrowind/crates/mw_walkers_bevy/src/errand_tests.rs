//! `AI31` errands in the game (`errand.rs` module docs), headless on the drive harness (a flat 40 m navmesh room)
//! with physics, the interaction shell and the base pack's object-use data: a walker fetches a bucket from the
//! floor, carries it slower (its two-hand class's `speed_mul`), puts it down on a floor spot near the anchor and the
//! errand ends `Delivered`; a rock (no carry use) ends `Blocked`; a gone prop `Missing`; `ai.errand.reach_m`
//! changes where the walker stops to pick up. IN45 hand-overs over the one link: walker to walker, walker to a
//! player body and back, never loose in between; a busy recipient makes the giver wait `ai.errand.give_wait_s`, then
//! put the prop down (`Refused`).

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::TimeUpdateStrategy;
use bevy_transform::components::Transform;
use sf_ai::errand::ErrandResult;
use sf_controller_bevy::Mover;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::{Frame, TagFilter};
use sf_interaction_bevy::{HeldProp, HolderBones, InteractionPlugin, ObjectUseSystems, rebuild_interaction_data, rebuild_object_use_data};
use sf_nav_bevy::NavCorridor;
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, apply_record_file};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_world::{PlacementId, RecordRef};
use sf_ids::GameInstant;
use sf_interaction_bevy::ActiveUse;
use sf_physics_bevy::CarryInput;
use sf_sky_bevy::GameClock;
use sf_world_bevy::ActiveWorldspace;
use sf_world_bevy::big_space::prelude::CellCoord;

use super::directive_drive_tests::{HZ, spawn};
use super::drive_tests::{SPEED, app_with, home, nav_ws};
use sf_people_bevy::errand::{ErrandDone, ErrandTarget, StartErrand, WalkerErrand};
use sf_people_bevy::npc_hold::{GiveProp, HoldProp};

static OBJECT_USE: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| mw_base::GAME.text("records/object_use.ron"));
const KEY: u128 = 0x31;

thread_local! {
    /// A tunable override [`setup`] sends with the first updates (name, value).
    static TUNE: std::cell::Cell<Option<(&'static str, &'static str)>> = const { std::cell::Cell::new(None) };
}

/// The hand frame's bones at a fixed pose (the host samples them from the drawn skeleton in the game).
fn bones(mut q: Query<&mut HolderBones>) {
    for mut b in &mut q {
        for name in ["Bip01 R Hand", "Bip01 L Hand", "Bip01 Head", "Bip01 Spine2"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, 1.0, 0.4), rotation: Quat::IDENTITY });
        }
    }
}

#[derive(Resource, Default)]
struct Ended(Vec<ErrandDone>);

fn gather(mut done: MessageReader<ErrandDone>, mut ended: ResMut<Ended>) {
    ended.0.extend(done.read().copied());
}

/// The app, a walker at home and an item of `record` on the floor `offset` from home: (app, walker, item).
fn setup(record: &str, offset: Vec3, reach_m: Option<&str>) -> (App, Entity, Entity) {
    let ws = nav_ws();
    let mut app = app_with(|app| {
        if !app.is_plugin_added::<TunablesPlugin>() {
            app.add_plugins(TunablesPlugin);
        }
        app.add_plugins((PhysicsPlugin::default(), InteractionPlugin))
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
            .insert_resource(ActiveWorldspace(Some(nav_ws())))
            .insert_resource(GameClock::new(GameInstant(0), 1.0))
            .init_resource::<Ended>()
            .add_systems(Update, gather);
        crate::walkers::add_held(app);
        app.add_systems(Update, bones.after(sf_people_bevy::npc_hold::link).before(ObjectUseSystems::Step));
    });
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, &OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    if let Some((name, value)) = reach_m.map(|r| ("ai.errand.reach_m", r)).or(TUNE.with(std::cell::Cell::take)) {
        app.world_mut().write_message(SetTunable::new(name, value, SetBy::Console));
    }
    // The floor under the room, and the item resting on it.
    let floor = BodyDesc::new(
        BodyKind::Fixed,
        WorldTransform { pos: home().offset(Vec3::new(0.0, -0.5, 0.0)), ..WorldTransform::IDENTITY },
        ShapeRef::Box(Vec3::new(20.0, 0.5, 20.0)),
        Layer::STATIC,
    );
    app.world_mut().resource_mut::<Physics>().insert(&ws, &floor);
    let at = WorldTransform { pos: home().offset(offset + Vec3::new(0.0, 0.15, 0.0)), ..WorldTransform::IDENTITY };
    let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at, ShapeRef::Box(Vec3::new(0.15, 0.15, 0.15)), Layer::DEBRIS);
    desc.mass = Some(2.0);
    let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
    app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(0x31), body);
    let item = app
        .world_mut()
        .spawn((
            ItemPivot { worldspace: ws.clone(), id: PlacementId(0x31), origin: WorldPos::ORIGIN },
            ItemBase { base: RecordRef::new("MISC", record), model: None },
            Transform::default(),
        ))
        .id();
    let (walker, _) = spawn(&mut app, KEY, vec![]);
    // A walker as the game spawns it: a child of its cell, no `CellCoord` of its own (BG-216).
    app.world_mut().entity_mut(walker).insert(Transform::default());
    app.update();
    (app, walker, item)
}

fn feet(app: &App, e: Entity) -> WorldPos {
    app.world().get::<Mover>(e).expect("mover").loco.position
}

fn item_at(app: &App, item: Entity) -> Option<WorldPos> {
    let pivot = app.world().get::<ItemPivot>(item)?;
    let body = app.world().resource::<PhysicsStreaming>().body(&nav_ws(), pivot.id)?;
    app.world().resource::<Physics>().worlds.get(&nav_ws())?.pose(body).map(|t| t.pos)
}

fn holds(app: &App, walker: Entity) -> bool {
    app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some())
}

/// Runs until the errand ends (or `secs`): the result, the walker's distance to the item when it first held it, and
/// the corridor speeds seen while it held it.
fn run(app: &mut App, walker: Entity, item: Entity, secs: usize) -> (Option<ErrandResult>, Option<f32>, Vec<f32>) {
    let (mut picked_at, mut speeds) = (None, Vec::new());
    for _ in 0..secs * HZ {
        let before = item_at(app, item);
        app.world_mut().resource_mut::<GameClock>().advance(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
        if holds(app, walker) {
            if picked_at.is_none() {
                picked_at = before.map(|p| p.delta_f32(feet(app, walker)).with_y(0.0).length());
            }
            if app.world().get::<WalkerErrand>(walker).is_some_and(|e| e.errand().stage() == sf_ai::errand::ErrandStage::Carry) {
                speeds.push(app.world().get::<NavCorridor>(walker).expect("corridor").follower.speed);
            }
        }
        if let Some(d) = app.world().resource::<Ended>().0.iter().find(|d| d.holder == walker) {
            return (Some(d.result), picked_at, speeds);
        }
    }
    (None, picked_at, speeds)
}

fn place_errand(walker: Entity, item: Entity, anchor: Vec3) -> StartErrand {
    StartErrand { holder: walker, prop: item, to: ErrandTarget::Place { at: home().offset(anchor), placement: None, spot: TagFilter::default() } }
}

#[test]
fn a_walker_fetches_a_bucket_carries_it_slower_and_puts_it_down_near_the_anchor() {
    let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(4.0, 0.0, 0.0), None);
    let anchor = Vec3::new(-4.0, 0.0, 3.0);
    app.world_mut().write_message(place_errand(walker, bucket, anchor));
    let (result, picked_at, speeds) = run(&mut app, walker, bucket, 40);
    assert_eq!(result, Some(ErrandResult::Delivered), "the errand ended delivered");
    assert!(picked_at.is_some_and(|d| d <= 1.0), "picked up within reach: {picked_at:?}");
    // Two-hand class: 0.75 x the walk speed while carrying (the pack's `sf.interact.carry_class` row).
    assert!(!speeds.is_empty() && speeds.iter().all(|s| (s - SPEED * 0.75).abs() < 1e-4), "carry speeds {speeds:?}");
    assert!(!holds(&app, walker) && app.world().get::<HeldProp>(walker).is_none(), "put down, the link went");
    assert!(app.world().get::<WalkerErrand>(walker).is_none());
    assert!((app.world().get::<NavCorridor>(walker).expect("corridor").follower.speed - SPEED).abs() < 1e-4, "walk speed back");
    let rest = item_at(&app, bucket).expect("the bucket is still in the world");
    let off = home().offset(anchor).delta_f32(rest);
    assert!(off.with_y(0.0).length() <= 1.5 && off.y.abs() < 0.5, "on the floor near the anchor: {off:?}");
}

/// Where it stands is looked for once for the pick-up and once for the put-down, not every tick of the walks.
#[test]
fn the_stand_is_looked_for_once_per_target() {
    let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(4.0, 0.0, 0.0), None);
    let body = app.world_mut().spawn(sf_anim_bevy::Animator::new(super::lead_in_tests::asset(&[]))).id();
    app.world_mut().get_mut::<Mover>(walker).unwrap().animator = Some(body);
    app.world_mut().write_message(place_errand(walker, bucket, Vec3::new(-4.0, 0.0, 3.0)));
    let (mut looked, mut ticks) = (0, 0);
    while app.world().resource::<Ended>().0.is_empty() && ticks < 40 * HZ {
        step(&mut app, 1);
        looked = app.world().get::<WalkerErrand>(walker).map_or(looked, WalkerErrand::stands);
        ticks += 1;
    }
    assert_eq!(app.world().resource::<Ended>().0.first().map(|d| d.result), Some(ErrandResult::Delivered));
    assert_eq!(looked, 2, "in {ticks} ticks");
}

#[test]
fn an_item_with_no_carry_use_ends_blocked_and_a_gone_one_missing() {
    let (mut app, walker, rock) = setup("misc_some_rock", Vec3::new(2.0, 0.0, 0.0), None);
    app.world_mut().write_message(place_errand(walker, rock, Vec3::new(-2.0, 0.0, 0.0)));
    assert_eq!(run(&mut app, walker, rock, 20).0, Some(ErrandResult::Blocked));
    assert!(!holds(&app, walker));

    let (mut app, walker, cup) = setup("misc_com_redware_cup_01", Vec3::new(2.0, 0.0, 0.0), None);
    app.world_mut().entity_mut(cup).despawn();
    app.world_mut().write_message(place_errand(walker, cup, Vec3::new(-2.0, 0.0, 0.0)));
    assert_eq!(run(&mut app, walker, cup, 2).0, Some(ErrandResult::Missing));
}

#[test]
fn the_reach_override_changes_where_the_walker_picks_up() {
    let picked = |reach: Option<&str>| {
        let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(5.0, 0.0, 0.0), reach);
        app.world_mut().write_message(place_errand(walker, bucket, Vec3::new(-3.0, 0.0, 0.0)));
        run(&mut app, walker, bucket, 40).1.expect("picked up")
    };
    let (near, far) = (picked(None), picked(Some("2.5")));
    assert!(near <= 1.0 && far > 1.5, "default reach {near} m, override 2.5 m: {far} m");
}

/// A player-like body (a holder that is no walker: the player's carrier in the game) standing `offset` from home.
fn spawn_body(app: &mut App, offset: Vec3) -> Entity {
    let at = home().offset(offset);
    app.world_mut()
        .spawn((
            Mover::new(at, 0.0, sf_controller_bevy::MoverParams::default(), WorldPos::ORIGIN),
            Holder::new(crate::walkers::walker_limits()),
            CellCoord::default(),
            Transform::from_translation(at.to_f64().as_vec3() + Vec3::Y * 1.6),
        ))
        .id()
}

fn holder_of(app: &mut App, item: Entity) -> Option<Entity> {
    let pivot = app.world().get::<ItemPivot>(item)?.id;
    let body = app.world().resource::<PhysicsStreaming>().body(&nav_ws(), pivot)?;
    let mut q = app.world_mut().query::<(Entity, &Holder)>();
    q.iter(app.world()).find(|(_, h)| h.carrier.held() == Some(body)).map(|(e, _)| e)
}

fn step(app: &mut App, n: usize) {
    for _ in 0..n {
        app.world_mut().resource_mut::<GameClock>().advance(Duration::from_secs_f64(1.0 / 60.0));
        app.update();
    }
}

#[test]
fn a_walker_hands_a_bucket_to_another_walker_in_one_frame() {
    let (mut app, giver, bucket) = setup("misc_com_bucket_01", Vec3::new(0.3, 0.0, 0.0), None);
    let (receiver, _) = spawn(&mut app, KEY + 1, vec![]);
    app.world_mut().entity_mut(receiver).insert(Transform::default());
    app.world_mut().write_message(HoldProp { holder: giver, prop: bucket });
    step(&mut app, 4);
    assert_eq!(holder_of(&mut app, bucket), Some(giver));
    app.world_mut().write_message(GiveProp { giver, receiver });
    // The receiver had no carrier: it gets one, the hand-over waits a frame; the giver holds meanwhile.
    let mut holders = Vec::new();
    for _ in 0..6 {
        step(&mut app, 1);
        holders.push(holder_of(&mut app, bucket));
    }
    assert!(holders.iter().all(Option::is_some), "never loose: {holders:?}");
    assert_eq!(holders.last().copied().flatten(), Some(receiver));
    assert_eq!(app.world().get::<HeldProp>(receiver).map(|h| h.prop), Some(bucket), "the receiver's link");
    assert_eq!(app.world().get::<ActiveUse>(receiver).map(|a| a.use_id.as_str().to_owned()).as_deref(), Some("bucket.carry"));
    assert!(app.world().get::<HeldProp>(giver).is_none() && app.world().get::<ActiveUse>(giver).is_none(), "the giver's link went");
}

#[test]
fn a_give_errand_hands_a_bucket_to_a_player_body_and_the_player_gives_it_back() {
    let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(3.0, 0.0, 0.0), None);
    let player = spawn_body(&mut app, Vec3::new(-3.0, 0.0, 0.0));
    step(&mut app, 2);
    app.world_mut().write_message(StartErrand { holder: walker, prop: bucket, to: ErrandTarget::Give(player) });
    let mut loose_after_pick = 0;
    let mut picked = false;
    let mut result = None;
    for _ in 0..40 * HZ {
        step(&mut app, 1);
        let h = holder_of(&mut app, bucket);
        picked |= h == Some(walker);
        loose_after_pick += usize::from(picked && h.is_none());
        if let Some(d) = app.world().resource::<Ended>().0.first() {
            result = Some(d.result);
            break;
        }
    }
    assert_eq!(result, Some(ErrandResult::Delivered));
    assert_eq!((holder_of(&mut app, bucket), loose_after_pick), (Some(player), 0), "handed over, never loose");
    // Back: the player body gives it to the walker, whose link starts the carry use.
    app.world_mut().write_message(GiveProp { giver: player, receiver: walker });
    step(&mut app, 4);
    assert_eq!(holder_of(&mut app, bucket), Some(walker));
    assert_eq!(app.world().get::<HeldProp>(walker).map(|h| h.prop), Some(bucket));
}

/// A give errand to a player body that holds a cup: (game seconds until it ended, result, who holds the bucket).
fn give_to_busy(wait: Option<&'static str>) -> (Option<f64>, Option<ErrandResult>, Option<Entity>, bool) {
    TUNE.with(|t| t.set(wait.map(|w| ("ai.errand.give_wait_s", w))));
    let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(1.0, 0.0, 0.0), None);
    let player = spawn_body(&mut app, Vec3::new(-1.5, 0.0, 0.0));
    let cup_body = {
        let ws = nav_ws();
        let at = WorldTransform { pos: home().offset(Vec3::new(-1.5, 0.1, 0.3)), ..WorldTransform::IDENTITY };
        let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at, ShapeRef::Box(Vec3::splat(0.05)), Layer::DEBRIS);
        desc.mass = Some(0.3);
        app.world_mut().resource_mut::<Physics>().insert(&ws, &desc)
    };
    step(&mut app, 2);
    app.world_mut().write_message(CarryInput::GrabBody { holder: player, body: cup_body });
    step(&mut app, 2);
    assert!(app.world().get::<Holder>(player).is_some_and(|h| h.carrier.held() == Some(cup_body)), "the player holds a cup");
    app.world_mut().write_message(StartErrand { holder: walker, prop: bucket, to: ErrandTarget::Give(player) });
    let start = app.world().resource::<GameClock>().now.0;
    for _ in 0..90 * HZ {
        step(&mut app, 1);
        if let Some(d) = app.world().resource::<Ended>().0.first().copied() {
            #[allow(clippy::cast_precision_loss)]
            let secs = (app.world().resource::<GameClock>().now.0 - start) as f64 / 1000.0;
            let loose_near = item_at(&app, bucket).is_some_and(|p| p.delta_f32(feet(&app, walker)).with_y(0.0).length() < 1.5);
            return (Some(secs), Some(d.result), holder_of(&mut app, bucket), loose_near);
        }
    }
    (None, None, holder_of(&mut app, bucket), false)
}

#[test]
fn a_busy_recipient_makes_the_giver_wait_then_put_it_down() {
    let (secs, result, holder, near) = give_to_busy(Some("5"));
    assert_eq!((result, holder, near), (Some(ErrandResult::Refused), None, true), "refused, put down at the giver's feet");
    assert!(secs.is_some_and(|s| (5.0..20.0).contains(&s)), "refused after the 5 s override: {secs:?}");
    // The default waits its minute.
    let (secs, ..) = give_to_busy(None);
    assert!(secs.is_some_and(|s| s > 60.0), "the default waits a minute: {secs:?}");
}

/// A bucket stays in the hand of a walker whose body is lent for a navmesh link, up a ledge and all, and gets where it was
/// going; a fight that keeps the lent body drops it.
#[test]
fn an_errand_survives_a_loan_and_its_prop_falls_when_a_fight_keeps_the_body() {
    use super::activity_tests::{give_back, lend};
    for fight in [false, true] {
        let (mut app, walker, bucket) = setup("misc_com_bucket_01", Vec3::new(3.0, 0.0, 0.0), None);
        app.world_mut().write_message(place_errand(walker, bucket, Vec3::new(-4.0, 0.0, 3.0)));
        let carries = |app: &App| app.world().get::<WalkerErrand>(walker).is_some_and(|e| e.errand().stage() == sf_ai::errand::ErrandStage::Carry);
        assert!((0..30 * HZ).any(|_| {
            step(&mut app, 1);
            carries(&app)
        }));
        step(&mut app, HZ / 2);
        lend(&mut app, walker);
        for _ in 0..HZ {
            let mut body = app.world_mut().get_mut::<sf_action_bevy::ActionBody>(walker).unwrap();
            let to = body.loco.position.offset(Vec3::new(-2.0, 1.0, 0.0) / 60.0);
            let yaw = body.loco.motion.yaw;
            body.teleport(to, yaw);
            step(&mut app, 1);
        }
        assert!(holds(&app, walker) && carries(&app), "fight {fight}: still carried on the lent body");
        let hand = app.world().get::<sf_action_bevy::ActionBody>(walker).unwrap().loco.position;
        let off = item_at(&app, bucket).unwrap().delta_f32(hand);
        assert!(off.with_y(0.0).length() < 1.2 && off.y < -1.4, "the bucket came along, up too: {off:?}");
        if fight {
            app.world_mut().entity_mut(walker).remove::<sf_ai_bevy::link_cross::LentBody>();
            step(&mut app, HZ);
            assert!(!holds(&app, walker), "dropped");
        } else {
            give_back(&mut app, walker);
            assert_eq!(run(&mut app, walker, bucket, 40).0, Some(ErrandResult::Delivered));
        }
    }
}
