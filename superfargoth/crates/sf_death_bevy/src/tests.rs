//! The cycle headless: death → locked input, death view, refused saves → beat, fade, screen →
//! the most recent save loads → the respawned player is alive and controllable.

use std::any::TypeId;
use std::path::Path;
use std::time::Duration;

use bevy_ecs::change_detection::Tick;
use bevy_ecs::system::System;
use bevy_math::Vec3;
use sf_action::{ActionState, CharacterId, CharacterParams, MovesetKey, RuleKey};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_combat::{Defense, Fighter, HurtShape, Offense, PoiseSpec, Pool, Tier, Vitals, WeaponShape};
use sf_controller::{Locomotion, MoverParams};
use sf_coords::WorldPos;
use sf_save::SaveReason;
use sf_save_bevy::{LoadSource, SaveDone, SaveError, SaveRequest, SfSavePlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

mod screen;

const ID: CharacterId = CharacterId(1);

fn fighter(health: f32) -> Fighter {
    Fighter {
        id: ID,
        moveset: MovesetKey::of("test"),
        vitals: Vitals { health: Pool { cur: health, max: 100.0 }, stamina: Pool::full(100.0), poise: None },
        weapon: WeaponShape { a: Vec3::ZERO, b: Vec3::Z, radius: 0.05 },
        hurt: HurtShape::from_capsule(0.3, 1.8),
        offense: Offense { attack: 10.0 },
        defense: Defense { absorb: 0.0, guard_absorb: 0.0, guard_stability: 0.0 },
        hostile: false,
        min_tier: Tier::Small,
        poise: PoiseSpec::default(),
    }
}

/// The game's player body: a combatant with the death cycle and an active input context.
fn spawn_player(app: &mut App, health: f32) -> Entity {
    let character = ActionCharacter::new(ID, ActionState::new(RuleKey::of("idle")), CharacterParams::default());
    let body = ActionBody::new(Locomotion::new(WorldPos::ORIGIN, 0.0), MoverParams::default(), WorldPos::ORIGIN);
    let ctx = ContextActivity::<PlayerControls>::ACTIVE;
    app.world_mut().spawn((character, body, Combatant::new(fighter(health)), DeathCycle, PlayerControls, ctx)).id()
}

/// A death-cycle app over a save folder at `root` (saves inline), with a first-person camera.
fn app(root: &Path) -> (App, Entity, Entity) {
    let mut a = App::new();
    let config = SaveConfig { root: root.to_owned(), background: false, ..SaveConfig::default() };
    a.add_plugins((SfSavePlugin { config }, SfDeathPlugin)).insert_resource(Time::<()>::default());
    a.world_mut().resource_mut::<sf_save_bevy::Autosave>().interval = None;
    let body = spawn_player(&mut a, 100.0);
    let mut cam = PlayerCamera::new(body);
    cam.set_view(ViewChoice::FirstPerson);
    let camera = a.world_mut().spawn(cam).id();
    (a, body, camera)
}

/// One frame `dt` seconds long.
fn frame(a: &mut App, dt: f32) {
    a.world_mut().resource_mut::<Time>().advance_by(Duration::from_secs_f32(dt));
    a.update();
}

fn drain<M: Message + Clone>(a: &mut App) -> Vec<M> {
    a.world_mut().resource_mut::<Messages<M>>().drain().collect()
}

fn kill(a: &mut App, body: Entity) {
    a.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.health.cur = 0.0;
    a.world_mut().write_message(CombatantDied { who: body, killer: None });
}

fn active(a: &App, body: Entity) -> bool {
    **a.world().get::<ContextActivity<PlayerControls>>(body).unwrap()
}

fn view(a: &App, camera: Entity) -> ViewChoice {
    a.world().get::<PlayerCamera>(camera).unwrap().view()
}

fn phase(a: &App) -> DeathPhase {
    a.world().resource::<PlayerDeath>().phase()
}

#[test]
fn death_locks_input_turns_to_the_third_person_view_and_refuses_saves() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, camera) = app(dir.path());
    kill(&mut a, body);
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Beat);
    assert!(a.world().get::<Dead>(body).is_some());
    assert!(!active(&a, body), "input context off");
    assert_eq!(view(&a, camera), ViewChoice::ThirdPerson, "death view");
    assert_eq!(a.world().resource::<SaveGate>().refusal(), Some(DEAD_REFUSAL));
    a.world_mut().write_message(SaveRequest::quick());
    frame(&mut a, 0.0);
    assert_eq!(drain::<SaveDone>(&mut a), [SaveDone(Err(SaveError::Refused(DEAD_REFUSAL.into())))]);
}

#[test]
fn a_death_already_refilled_or_of_another_combatant_starts_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    // A sparring bout refilled the health before `Update` read the death.
    a.world_mut().write_message(CombatantDied { who: body, killer: None });
    let npc = a.world_mut().spawn(Combatant::new(fighter(0.0))).id();
    a.world_mut().write_message(CombatantDied { who: npc, killer: Some(body) });
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert!(a.world().get::<Dead>(body).is_none());
    assert_eq!(a.world().resource::<SaveGate>().refusal(), None);
}

#[test]
fn beat_then_fade_then_the_screen_which_stays_without_a_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    let t = *a.world().resource::<DeathTiming>();
    kill(&mut a, body);
    frame(&mut a, 0.0);
    frame(&mut a, t.beat_s * 0.5);
    assert_eq!(phase(&a), DeathPhase::Beat);
    assert!(a.world().resource::<PlayerDeath>().fade(&t) <= 0.0, "no cover in the beat");
    frame(&mut a, t.beat_s * 0.5 + t.fade_s * 0.5);
    assert_eq!(phase(&a), DeathPhase::Fade);
    let fade = a.world().resource::<PlayerDeath>().fade(&t);
    assert!((fade - 0.5).abs() < 1e-3, "{fade}");
    frame(&mut a, t.fade_s * 0.5);
    assert_eq!(phase(&a), DeathPhase::Screen);
    for _ in 0..10 {
        frame(&mut a, 60.0);
    }
    assert_eq!(phase(&a), DeathPhase::Screen, "no timed auto-dismiss (XAG 116)");
    assert!(a.world().resource::<PlayerDeath>().recent().is_none(), "no save: no first entry");
    a.world_mut().write_message(LoadMostRecent);
    frame(&mut a, 0.0);
    assert!(drain::<LoadRequest>(&mut a).is_empty(), "nothing to load");
}

#[test]
fn the_beat_and_fade_tunables_change_when_the_screen_comes() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    a.add_plugins(TunablesPlugin);
    a.world_mut().write_message(SetTunable::new("death.beat_s", "0", SetBy::Console));
    a.world_mut().write_message(SetTunable::new("death.fade_s", "0.5", SetBy::Console));
    frame(&mut a, 0.0);
    assert_eq!(*a.world().resource::<DeathTiming>(), DeathTiming { beat_s: 0.0, fade_s: 0.5 });
    kill(&mut a, body);
    frame(&mut a, 0.0);
    frame(&mut a, 0.5);
    assert_eq!(phase(&a), DeathPhase::Screen, "default beat alone is {} s", BEAT_S.default_value());
}

#[test]
fn load_most_recent_loads_the_newest_save_and_the_respawned_player_is_alive_and_controllable() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, camera) = app(dir.path());
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    frame(&mut a, 0.0);
    assert!(drain::<SaveDone>(&mut a)[0].0.is_ok());
    a.world_mut().write_message(SaveRequest::quick());
    frame(&mut a, 0.0);
    let newest = drain::<SaveDone>(&mut a)[0].0.as_ref().unwrap().sequence;

    kill(&mut a, body);
    frame(&mut a, 0.0);
    let t = *a.world().resource::<DeathTiming>();
    frame(&mut a, t.beat_s + t.fade_s);
    assert_eq!(phase(&a), DeathPhase::Screen);
    let recent = a.world().resource::<PlayerDeath>().recent().cloned().expect("the newest save");
    assert_eq!((recent.sequence, recent.reason), (newest, SaveReason::Quick), "the newest of any kind");

    a.world_mut().write_message(LoadMostRecent);
    a.world_mut().write_message(LoadMostRecent);
    frame(&mut a, 0.0);
    let sent: Vec<LoadRequest> = a.world().resource::<Messages<LoadRequest>>().iter_current_update_messages().cloned().collect();
    assert_eq!(sent, [LoadRequest(LoadSource::Latest(None))], "one request");
    frame(&mut a, 0.0);
    let loaded = drain::<LoadDone>(&mut a);
    assert!(loaded.len() == 1 && loaded[0].0.is_ok(), "{loaded:?}");
    assert!(!a.world().resource::<PlayerDeath>().loading());

    // The game respawns the player behind the load (Unreal `RestartPlayer`): a fresh body.
    a.world_mut().despawn(body);
    let fresh = spawn_player(&mut a, 100.0);
    a.world_mut().get_mut::<PlayerCamera>(camera).unwrap().follow = fresh;
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert_eq!(view(&a, camera), ViewChoice::FirstPerson, "the view as before the death");
    assert_eq!(a.world().resource::<SaveGate>().refusal(), None);
    assert!(active(&a, fresh));
    a.world_mut().write_message(SaveRequest::quick());
    frame(&mut a, 0.0);
    assert!(drain::<SaveDone>(&mut a)[0].0.is_ok(), "saves again");
    // It can die again.
    kill(&mut a, fresh);
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Beat);
}

#[test]
fn a_healed_body_comes_back_with_its_input() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, camera) = app(dir.path());
    kill(&mut a, body);
    frame(&mut a, 0.0);
    a.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.health.cur = 50.0;
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert!(a.world().get::<Dead>(body).is_none());
    assert!(active(&a, body));
    assert_eq!(view(&a, camera), ViewChoice::FirstPerson);
}

/// A load heals the corpse (the stats link) while the game's respawn despawns it in the same frame,
/// its commands applied first: `revive` must not panic on the despawned body.
#[test]
fn a_healed_corpse_despawned_in_the_same_frame_revives_without_a_panic() {
    fn respawn(bodies: Query<(Entity, &Combatant), With<Dead>>, mut commands: Commands) {
        for (e, c) in &bodies {
            if !c.fighter.dead() {
                commands.entity(e).despawn();
            }
        }
    }
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, camera) = app(dir.path());
    a.add_systems(Update, respawn.before_ignore_deferred(DeathSystems));
    kill(&mut a, body);
    frame(&mut a, 0.0);
    assert_eq!(phase(&a), DeathPhase::Beat);
    a.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.health.cur = 50.0;
    frame(&mut a, 0.0);
    assert!(a.world().get_entity(body).is_err(), "despawned");
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert_eq!(view(&a, camera), ViewChoice::FirstPerson);
}

/// A load chosen from the save list ("Choose a save"), not only the screen's most recent one, holds
/// the screen closed until it is done.
#[test]
fn any_load_asked_while_dead_holds_the_screen_until_done() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    kill(&mut a, body);
    frame(&mut a, 0.0);
    assert!(!a.world().resource::<PlayerDeath>().loading());
    a.world_mut().write_message(LoadRequest::latest(None));
    frame(&mut a, 0.0);
    assert!(a.world().resource::<PlayerDeath>().loading(), "a chosen load is on its way");
    // No save in the folder: the load fails and the wait ends.
    for _ in 0..4 {
        frame(&mut a, 0.0);
    }
    assert!(!a.world().resource::<PlayerDeath>().loading(), "its LoadDone ends the wait");
}

/// The only save got damaged and its backup is good: "Load most recent" is offered, as its load would work.
#[test]
fn a_good_backup_alone_still_offers_the_most_recent_save() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    a.world_mut().write_message(SaveRequest::slot(SaveReason::Manual));
    frame(&mut a, 0.0);
    let path = drain::<SaveDone>(&mut a)[0].0.as_ref().unwrap().path.clone();
    std::fs::copy(&path, sf_save::with_suffix(&path, "bak")).unwrap();
    std::fs::write(&path, b"garbage").unwrap();
    kill(&mut a, body);
    frame(&mut a, 0.0);
    let t = *a.world().resource::<DeathTiming>();
    frame(&mut a, t.beat_s + t.fade_s);
    assert_eq!(phase(&a), DeathPhase::Screen);
    assert!(a.world().resource::<PlayerDeath>().recent().is_some());
}

/// When each system of the cycle last ran.
fn last_runs(a: &App) -> Vec<Tick> {
    fn kind<M>(system: impl IntoSystem<(), (), M>) -> TypeId {
        IntoSystem::into_system(system).system_type()
    }
    let ours = [kind(revive), kind(die), kind(step), kind(load_most_recent), kind(note_loads)];
    let runs: Vec<Tick> =
        a.get_schedule(Update).unwrap().systems().unwrap().filter(|(_, s)| ours.contains(&(***s).system_type())).map(|(_, s)| s.get_last_run()).collect();
    assert_eq!(runs.len(), ours.len(), "every system of the cycle is found");
    runs
}

/// Frames out of `frames` in which a system of the cycle ran.
fn frames_with_work(a: &mut App, frames: usize) -> usize {
    let mut worked = 0;
    for _ in 0..frames {
        let before = last_runs(a);
        frame(a, 0.1);
        worked += usize::from(last_runs(a) != before);
    }
    worked
}

#[test]
fn nothing_of_the_cycle_runs_while_the_player_lives_and_all_of_it_after_a_death() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, body, _) = app(dir.path());
    frame(&mut a, 0.1);
    assert_eq!(frames_with_work(&mut a, 100), 0, "alive, nothing asked");
    // Somebody else's death is looked at once.
    let npc = a.world_mut().spawn(Combatant::new(fighter(0.0))).id();
    a.world_mut().write_message(CombatantDied { who: npc, killer: None });
    assert_eq!(frames_with_work(&mut a, 10), 1);
    kill(&mut a, body);
    assert_eq!(frames_with_work(&mut a, 100), 100, "dead: every frame, up to the screen");
    assert_eq!(phase(&a), DeathPhase::Screen);
    a.world_mut().write_message(LoadMostRecent);
    frame(&mut a, 0.1);
    a.world_mut().get_mut::<Combatant>(body).unwrap().fighter.vitals.health.cur = 100.0;
    frame(&mut a, 0.1);
    assert_eq!(phase(&a), DeathPhase::Alive);
    assert_eq!(frames_with_work(&mut a, 100), 0, "back to life: asleep again, no old message wakes it");
}
