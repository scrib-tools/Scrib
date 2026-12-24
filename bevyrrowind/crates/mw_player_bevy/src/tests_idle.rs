//! What a player who does nothing costs (`docs/ledger/perf.md`): tests that count runs and writes, never
//! time. [`system_counts`] says how many systems the player's plugin puts into each schedule.

use bevy_ecs::change_detection::Tick;
use bevy_ecs::schedule::{InternedScheduleLabel, ScheduleLabel, Schedules};

use super::tests::app;
use super::*;

/// The systems [`add`] puts into each schedule of the main loop, with those of the plugins it brings along (enhanced input,
/// action, camera, controls, view model): Bevy's names are switched off in our builds, so this crate's own cannot be told
/// apart. What a change here adds or removes is the difference between two runs.
fn system_counts() -> Vec<(InternedScheduleLabel, usize)> {
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), bevy_time::TimePlugin, bevy_input::InputPlugin, sf_console_bevy::sf_tunables_bevy::TunablesPlugin));
    app.add_plugins(AssetPlugin::default());
    let count = |app: &App| {
        let schedules = app.world().resource::<Schedules>();
        let of = |label: InternedScheduleLabel| (label, schedules.get(label).map_or(0, |s| s.graph().systems.iter().count()));
        [FixedUpdate.intern(), Update.intern(), RunFixedMainLoop.intern(), PreUpdate.intern(), PostUpdate.intern()].map(of)
    };
    let before = count(&app);
    add(&mut app, None, true, PlayerStart::default(), PlayerClips::default());
    count(&app).into_iter().zip(before).map(|((label, n), (_, b))| (label, n - b)).collect()
}

#[test]
fn the_player_plugin_fills_its_schedules() {
    let counts = system_counts();
    println!("systems of mw_player_bevy::add and its plugins: {counts:?}");
    assert!(counts.iter().take(3).all(|(_, n)| *n > 0), "{counts:?}");
}

/// How often something was written, by an observer or a change filter.
#[derive(Resource, Default)]
struct Writes(usize);

fn writes(app: &mut App) -> usize {
    std::mem::take(&mut app.world_mut().resource_mut::<Writes>().0)
}

/// A body standing on the level's floor under the fall guard and the input switch, landed.
fn standing() -> (App, Entity) {
    let (mut app, player) = app(60);
    app.insert_resource(Physics::default())
        .init_resource::<ActiveWorldspace>()
        .init_resource::<ArrivalSpot>()
        .init_resource::<Writes>()
        .insert_resource(PlayerMode { on: true, paused: false, body: Some(player), last_ground: None })
        .add_observer(|_: On<Insert<ContextActivity<PlayerControls>>>, mut n: ResMut<Writes>| n.0 += 1)
        .add_systems(Update, (guard_fall, controls_active).chain());
    app.world_mut().entity_mut(player).insert(PlayerBody);
    for _ in 0..60 {
        app.update();
    }
    (app, player)
}

fn listens(app: &App, player: Entity) -> bool {
    **app.world().get::<ContextActivity<PlayerControls>>(player).expect("the input context")
}

#[test]
fn a_standing_player_gets_no_new_activity() {
    let (mut app, player) = standing();
    assert!(app.world().resource::<PlayerMode>().last_ground.is_some(), "it stands");
    writes(&mut app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "nothing changed: nothing inserted");
    // Walking moves the last ground every frame; the input switch does not follow it.
    for i in 0..100_u8 {
        app.world_mut().resource_mut::<PlayerMode>().last_ground = Some(WorldPos::ORIGIN.offset(Vec3::X * f32::from(i)));
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "a changed mode with the same pause");
    assert!(listens(&app, player));
}

/// The place the player last stood in this life ([`ArrivalSpot`]) is written when it changes, not while they stand still.
#[test]
fn the_last_place_stood_is_written_only_when_it_moves() {
    let (mut app, player) = standing();
    let at = |app: &App| app.world().resource::<ArrivalSpot>().1.clone();
    app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(WorldspaceId::new("test"));
    app.add_systems(Last, |spot: Res<ArrivalSpot>, mode: Res<PlayerMode>, mut n: ResMut<Writes>| n.0 += usize::from(spot.is_changed()) + usize::from(mode.is_changed()));
    for _ in 0..3 {
        app.update();
    }
    let stood = at(&app).expect("a place stood on");
    writes(&mut app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!((writes(&mut app), at(&app)), (0, Some(stood.clone())), "standing writes neither");
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.motion.yaw += 1.0;
    app.update();
    assert!((at(&app).unwrap().1 - stood.1).abs() > 0.5, "a turn alone, in its frame");
    app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(WorldspaceId::new("next door"));
    app.update();
    assert_eq!(at(&app).unwrap().0.worldspace.as_str(), "next door");
}

#[test]
fn a_pause_switches_the_input_once_and_a_revive_under_it_is_switched_off_again() {
    let (mut app, player) = standing();
    writes(&mut app);
    app.world_mut().resource_mut::<PlayerMode>().paused = true;
    for _ in 0..10 {
        app.update();
    }
    assert!(!listens(&app, player));
    assert_eq!(writes(&mut app), 1, "one insert for the pause");
    // `sf_death_bevy` brings the player back with its input on, whatever is open.
    app.world_mut().entity_mut(player).insert(ContextActivity::<PlayerControls>::ACTIVE);
    app.update();
    assert!(!listens(&app, player), "still paused");
    app.world_mut().resource_mut::<PlayerMode>().paused = false;
    app.update();
    assert!(listens(&app, player));
    // A dead body's input belongs to the death cycle.
    app.world_mut().entity_mut(player).insert((sf_death_bevy::Dead, ContextActivity::<PlayerControls>::INACTIVE));
    app.update();
    assert!(!listens(&app, player), "dead: left off");
}

/// The free camera's state is read every frame and written only when somebody switched it on.
#[test]
fn the_free_camera_is_switched_off_once() {
    let mut app = App::new();
    let body = app.world_mut().spawn(PlayerBody).id();
    app.insert_resource(PlayerMode { on: true, paused: false, body: Some(body), last_ground: None })
        .insert_resource(PlayerVisual { capsule: Handle::default(), nose: Handle::default(), material: Handle::default() })
        .insert_resource(sf_ui_bevy::UiKeymap(mw_controls_bevy::keymap()))
        .insert_resource(Physics::default())
        .init_resource::<PlayerStart>()
        .init_resource::<ArrivalSpot>()
        .init_resource::<Writes>()
        .add_systems(Update, (apply_mode, |q: Query<(), Changed<FreeCameraState>>, mut n: ResMut<Writes>| n.0 += q.iter().count()).chain());
    let root = app.world_mut().spawn_empty().id();
    let camera = app
        .world_mut()
        .spawn((GlobalTransform::default(), FreeCameraState::default(), mw_doors_bevy::DoorUser, ChildOf(root)))
        .id();
    let on = |app: &App| app.world().get::<FreeCameraState>(camera).unwrap().enabled;
    app.update();
    assert!(!on(&app));
    writes(&mut app);
    for _ in 0..100 {
        app.update();
    }
    assert_eq!(writes(&mut app), 0, "off already: not written");
    app.world_mut().get_mut::<FreeCameraState>(camera).unwrap().enabled = true;
    app.update();
    assert!(!on(&app), "whoever switches it on: off again");
}

/// The store is read when it changed and when a camera comes, not every frame; the values arrive all the same, and a
/// fighter's own turn limit lasts for the tick it was set in.
#[test]
fn a_still_store_is_read_once() {
    use sf_action::VIEW_FACING_TUNABLES;
    use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesAppExt, TunablesPlugin};

    use crate::camera_tune::{self, Part, StoreReads};
    let (mut app, player) = tests::app_setup(60, &mw_controls_bevy::keymap(), |app| {
        app.add_plugins(TunablesPlugin).register_tunables(VIEW_FACING_TUNABLES).init_resource::<StoreReads>();
        player_view::add(app);
        camera_tune::add(app, Part::Eye);
    });
    let camera = |app: &mut App| app.world_mut().spawn(PlayerCamera::new(player)).id();
    let set = |app: &mut App, name: &str, v: &str| app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console)).is_some();
    let reads = |app: &mut App, frames: usize| {
        app.insert_resource(StoreReads::default());
        for _ in 0..frames {
            app.update();
        }
        let n = app.world().resource::<StoreReads>();
        (n.0, n.1)
    };
    let fov = |app: &App, cam| app.world().get::<PlayerCamera>(cam).unwrap().settings.fov_world;
    let limit = |app: &App| app.world().get::<ActionCharacter>(player).unwrap().params.view_turn_limit.to_degrees().round();
    app.add_systems(FixedUpdate, (|mut own: Local<bool>, mut c: Query<&mut ActionCharacter>| {
        *own = !*own;
        if *own {
            c.iter_mut().for_each(|mut c| c.params.view_turn_limit = 0.1);
        }
    }).in_set(ActionSystems::Command));
    let first = camera(&mut app);
    assert_eq!(reads(&mut app, 100), (1, 1));
    assert!(set(&mut app, "camera.fov_deg", "80") && set(&mut app, "move.view.turn_limit_deg", "70"));
    assert_eq!(reads(&mut app, 100), (1, 1), "a changed store");
    assert!((fov(&app, first) - 80.0).abs() < 1e-3);
    let seen = [(); 2].map(|()| {
        app.update();
        limit(&app)
    });
    assert!(seen.contains(&70.0) && seen.contains(&6.0), "its own limit for its tick, the store's again after it: {seen:?}");
    let second = camera(&mut app);
    assert_eq!(reads(&mut app, 100), (1, 0), "a camera that comes later");
    assert!((fov(&app, second) - 80.0).abs() < 1e-3);
}

/// Creatures and people are looked at once, when they arrive: 500 walkers of a known skeleton cost nothing after it. The
/// first of an unknown one starts its build in the frame it comes, also when its rig, the clips or its new body come late.
#[test]
fn known_creatures_are_not_looked_at_again() {
    use creature_fighters::{CreatureRigs, RigLooks, start_rig_builds};
    use sf_character_bevy::CharacterBody;
    use tests_npc::{creature, creature_asset, walker};
    let (mut app, player) = tests::app_setup(60, &mw_controls_bevy::keymap(), |app| {
        vitals::testing::add_stats(app);
        app.init_resource::<CreatureRigs>().init_resource::<RigLooks>().add_systems(Update, start_rig_builds);
    });
    let looks = |app: &mut App, frames: usize| {
        app.insert_resource(RigLooks::default());
        tests_npc::frames(app, frames);
        app.world().resource::<RigLooks>().0
    };
    let known = |app: &App, skeleton: &str| {
        let rigs = app.world().resource::<CreatureRigs>();
        rigs.building(skeleton) || rigs.ready(skeleton).is_some()
    };
    let asset = creature_asset(&["Attack1"]);
    creature(&mut app, player, 2.0, "early", Arc::clone(&asset));
    assert_eq!(looks(&mut app, 3), 0, "no clips yet");
    app.insert_resource(combat::SheetClips(PlayerClips::default()));
    looks(&mut app, 1);
    assert!(known(&app, "early"), "came before the clips");
    for _ in 0..250 {
        walker(&mut app, player, 3.0);
        creature(&mut app, player, 3.0, "early", Arc::clone(&asset));
    }
    assert_eq!(looks(&mut app, 1), 500, "each once");
    assert_eq!(looks(&mut app, 100), 0, "known: never again");
    // Its animator comes five frames after its body.
    let late = creature(&mut app, player, 3.0, "late", Arc::clone(&asset));
    let rig = app.world().get::<CharacterBody>(late).unwrap().body;
    let animator = app.world_mut().entity_mut(rig).take::<sf_anim_bevy::Animator>().unwrap();
    assert_eq!(looks(&mut app, 5), 5, "only the one that waits");
    assert!(!known(&app, "late"));
    app.world_mut().entity_mut(rig).insert(animator);
    assert_eq!(looks(&mut app, 1), 1);
    assert!(known(&app, "late"), "in the frame its rig is there");
    // A body swapped in place, as `sf_character_bevy` dresses, and one that walks again.
    app.world_mut().get_mut::<CharacterBody>(late).unwrap().skeleton = "swapped".into();
    assert_eq!(looks(&mut app, 1), 1);
    assert!(known(&app, "swapped"));
    let mover = app.world_mut().entity_mut(late).take::<Mover>().unwrap();
    app.world_mut().get_mut::<CharacterBody>(late).unwrap().skeleton = "again".into();
    assert_eq!(looks(&mut app, 2), 0, "no walker meanwhile");
    app.world_mut().entity_mut(late).insert(mover);
    assert_eq!(looks(&mut app, 1), 1);
    assert!(known(&app, "again"));
}

/// When `system` last ran in `schedule`: Bevy leaves it alone while a condition holds the system back.
fn last_run<M>(app: &App, schedule: impl ScheduleLabel, system: impl IntoSystem<(), (), M>) -> Tick {
    let kind = IntoSystem::into_system(system).system_type();
    let schedule = app.world().resource::<Schedules>().get(schedule).expect("the schedule");
    let mut systems = schedule.systems().expect("it ran");
    systems.find(|(_, s)| s.system_type() == kind).expect("the system is registered").1.get_last_run()
}

/// Of the systems in `schedule`: how many stood still over `frames` frames, and how many there are.
fn still(app: &mut App, schedule: impl ScheduleLabel + Clone, frames: usize) -> (usize, usize) {
    let runs = |app: &App| -> Vec<Tick> {
        let schedule = app.world().resource::<Schedules>().get(schedule.clone()).expect("the schedule");
        schedule.systems().expect("it ran").map(|(_, s)| s.get_last_run()).collect()
    };
    let before = runs(app);
    tests_npc::frames(app, frames);
    (runs(app).iter().zip(&before).filter(|(now, was)| now == was).count(), before.len())
}

/// Nobody fights: nothing of the fighters runs. The first one is seen in the tick it is promoted, its death in the tick of
/// the blow, and once it is gone everything rests again.
#[test]
fn without_a_fighter_no_fighter_system_runs() {
    use fighter_arms::{arm_fighters, feel_crowd, roll_packs, write_reach};
    use link_bodies::settle;
    use npc_fighters::{Dying, NpcFighter, bring_out, bury, demote, mark_dying};
    let (mut app, player) = tests_npc::armed_with(|_| {});
    let runs = |app: &App| {
        [
            last_run(app, FixedUpdate, bring_out),
            last_run(app, FixedUpdate, demote),
            last_run(app, FixedUpdate, settle),
            last_run(app, FixedUpdate, roll_packs),
            last_run(app, FixedUpdate, feel_crowd),
            last_run(app, FixedUpdate, arm_fighters),
            last_run(app, FixedUpdate, write_reach),
            last_run(app, FixedUpdate, mark_dying),
            last_run(app, FixedUpdate, bury),
        ]
    };
    let npc = tests_npc::walker(&mut app, player, 1.2);
    let rest = runs(&app);
    println!("(still, all) in FixedUpdate: {:?}", still(&mut app, FixedUpdate, 100));
    assert_eq!(runs(&app), rest, "100 ticks beside a sheathed sword");
    tests::hold_key(&mut app, KeyCode::KeyF, true);
    let mut waited = 0;
    let mut before = runs(&app);
    while app.world().get::<NpcFighter>(npc).is_none() {
        assert!(waited < 60, "never promoted");
        (before, waited) = (runs(&app), waited + 1);
        tests_npc::frames(&mut app, 1);
    }
    let now = runs(&app);
    assert_eq!(before, rest, "until then nothing");
    assert!(now[..8].iter().zip(&before).all(|(now, was)| now != was), "all in the tick of its promotion");
    assert_eq!(now[8], rest[8], "nobody to bury");
    tests::hold_key(&mut app, KeyCode::KeyF, false);
    // Its death, told in the tick the blow lands, and the burial in the next one.
    app.world_mut().write_message(sf_combat_bevy::CombatantDied { who: npc, killer: None });
    tests_npc::frames(&mut app, 1);
    assert!(app.world().get::<Dying>(npc).is_some());
    tests_npc::frames(&mut app, 1);
    assert!(app.world().get::<NpcFighter>(npc).is_none(), "buried");
    let rest = runs(&app);
    still(&mut app, FixedUpdate, 100);
    assert_eq!(runs(&app), rest, "at rest again");
}

/// No dummy stands and nothing is armed: the dummies' nine systems rest. The first dummy is armed and released in the frame
/// it comes, as before, and picks its opponent in the tick after; arming a blow and taking it back both arrive.
#[test]
fn without_a_dummy_no_dummy_system_runs() {
    use dummy::{KnockdownBlow, KnockdownPrimed, LethalNextHit, arm, dummy_sheet, engage, land_knockdown, mark_boss, prime_knockdown, prime_lethal, refill, release};
    use sf_combat_bevy::Combatant;
    use tests::Statics;
    let (mut app, player) = tests_combat::armed_with(|_| {});
    dummy::systems::<Statics>(&mut app);
    tests_npc::frames(&mut app, 5);
    let runs = |app: &App| {
        [
            last_run(app, Update, arm),
            last_run(app, Update, release::<Statics>),
            last_run(app, Update, mark_boss),
            last_run(app, FixedUpdate, engage),
            last_run(app, FixedUpdate, dummy_sheet),
            last_run(app, FixedUpdate, refill),
            last_run(app, FixedUpdate, land_knockdown),
            last_run(app, FixedUpdate, prime_knockdown),
            last_run(app, FixedUpdate, prime_lethal),
        ]
    };
    let rest = runs(&app);
    println!("(still, all) in FixedUpdate: {:?}", still(&mut app, FixedUpdate, 100));
    assert_eq!(runs(&app), rest, "100 ticks alone");
    // The blow: held from the tick after it is armed until the tick after it is taken back.
    let tier = |app: &App| app.world().get::<Combatant>(player).unwrap().fighter.min_tier;
    let own = tier(&app);
    app.world_mut().resource_mut::<KnockdownBlow>().armed = true;
    tests_npc::frames(&mut app, 1);
    assert!(tier(&app) == sf_combat::Tier::Knockdown && own != sf_combat::Tier::Knockdown);
    app.world_mut().resource_mut::<KnockdownBlow>().armed = false;
    tests_npc::frames(&mut app, 1);
    assert!(tier(&app) == own && app.world().get::<KnockdownPrimed>(player).is_none(), "given back");
    let health = |app: &App| app.world().get::<Combatant>(player).unwrap().fighter.vitals.health;
    app.world_mut().resource_mut::<LethalNextHit>().armed = true;
    tests_npc::frames(&mut app, 1);
    assert!(health(&app).cur <= 1.0);
    app.world_mut().resource_mut::<LethalNextHit>().armed = false;
    tests_npc::frames(&mut app, 1);
    assert!((health(&app).cur - health(&app).max).abs() < 1e-3, "full again");
    tests_npc::frames(&mut app, 5);
    let rest = runs(&app);
    tests_npc::frames(&mut app, 100);
    assert_eq!(runs(&app), rest, "and rest");
    let root = app.world_mut().spawn_empty().id();
    let d = dummy::spawn_kind(&mut app.world_mut().commands(), 0, dummy::DummyKind::Sparring, (WorldPos::ORIGIN.offset(Vec3::new(0.0, 0.0, 5.0)), 0.0), root);
    app.world_mut().flush();
    tests_npc::frames(&mut app, 1);
    assert!(app.world().get::<Combatant>(d).is_some() && !app.world().entity(d).contains::<AwaitingGround>(), "in the frame it came");
    tests_npc::frames(&mut app, 1);
    assert!(app.world().get::<sf_combat_bevy::npc::NpcEngage>(d).unwrap().target.is_some(), "in the next tick");
}

/// When each kind of message was first seen behind the systems that follow a hit, by tick: hits, noises, sounds.
#[derive(Resource, Default)]
struct FirstSeen([Option<u32>; 3]);

#[allow(clippy::needless_pass_by_value)] // system parameters
fn first_seen(
    tick: Res<sf_action_bevy::ActionTick>,
    mut hits: MessageReader<sf_combat_bevy::HitLanded>,
    mut noises: MessageReader<sf_ai_bevy::NoiseEvent>,
    mut sounds: MessageReader<sf_audio_bevy::PlaySound>,
    mut first: ResMut<FirstSeen>,
) {
    for (n, seen) in [hits.read().count(), noises.read().count(), sounds.read().count()].into_iter().zip(&mut first.0) {
        if n > 0 {
            seen.get_or_insert(tick.0.0);
        }
    }
}

/// Nothing lands: the five systems that follow a hit rest. The first real blow, after a long rest, is heard and seen in the
/// tick it lands.
#[test]
fn without_a_hit_no_hit_system_runs() {
    use crate::blow_sounds::play_hit_sounds;
    use hit_feel::{HitSystems, show_hits};
    let (mut app, player) = tests_npc::armed_with(|app| {
        app.add_message::<sf_ai_bevy::NoiseEvent>().add_message::<sf_anim_bevy::tint::TintRequested>();
        hit_feel::add(app, Some(tests_hit_fx::records("[]")));
        combat_noise::add(app);
        hit_tint::add(app);
        skill_use::add(app);
        let db = Arc::new(RecordDb::new());
        app.insert_resource(defense::DefenseRecords::new(Arc::clone(&db), mw_actors::equip::EquipRules::from_db(&db), 1.0));
        app.init_resource::<FirstSeen>().add_systems(FixedUpdate, first_seen.after(HitSystems));
    });
    let runs = |app: &App| {
        [
            last_run(app, FixedUpdate, show_hits),
            last_run(app, FixedUpdate, play_hit_sounds),
            last_run(app, FixedUpdate, combat_noise::report_hits),
            last_run(app, FixedUpdate, hit_tint::request_staggers),
            last_run(app, FixedUpdate, skill_use::combat_uses),
        ]
    };
    // A swing is heard before it lands: only what follows a hit counts here.
    tests_hit_fx::set(&mut app, "combat.sound.swing.enabled", sf_console_bevy::sf_tunables_bevy::Value::Bool(false));
    let npc = tests_npc::walker(&mut app, player, 1.2);
    tests_npc::tap_f(&mut app);
    let rest = runs(&app);
    tests_npc::frames(&mut app, 100);
    assert_eq!(runs(&app), rest, "100 ticks with nothing landed");
    let hits = tests_npc::strike(&mut app, npc, 1, 6);
    let first = app.world().resource::<FirstSeen>().0;
    assert_eq!(first, [Some(hits[0].0); 3], "the hit, its noise and its sound in one tick");
    assert!(runs(&app).iter().zip(&rest).all(|(now, was)| now != was));
    app.world_mut().despawn(npc);
    tests_npc::frames(&mut app, 60);
    let rest = runs(&app);
    tests_npc::frames(&mut app, 100);
    assert_eq!(runs(&app), rest, "and rest");
}
