//! The Sneak use from the awareness the game runs: real `sf_ai` meters fed sight and damage stimuli; the timer's
//! `OpenMW` structure; the contact window tunable; the sneak eye, from people round the real player.

#![allow(clippy::float_cmp)]

use bevy_math::{IVec3, Vec3};
use sf_ai::{AwarenessConfig, PerceptClock, Stimulus};
use sf_console_bevy::sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};
use sf_controller_bevy::Mover;
use sf_coords::WorldPos;

use sf_action::Mode;

use super::*;
use crate::tests_combat::armed_with;

/// 60 Hz perception ticks.
// tunables: const (test fixture)
const TICK_S: f32 = 1.0 / 60.0;

fn clock(tick: u64) -> PerceptClock {
    PerceptClock::new(tick, TICK_S)
}

/// A meter that saw the player at `tick`, `concerned` or not.
fn seen_at(tick: u64, concerned: bool) -> AwarenessMeter {
    let mut m = AwarenessMeter::new();
    let pos = WorldPos::new(IVec3::ZERO, Vec3::ZERO);
    m.apply(&AwarenessConfig::default(), &Stimulus::Sight { target: HOST, gain: 0.01, pos, velocity: Vec3::ZERO, concerned }, clock(tick));
    m
}

#[test]
fn a_concerned_observer_below_alerted_is_avoided_notice_an_alerted_one_or_a_plain_onlooker_noticed() {
    let window = 30;
    assert_eq!(observer_notice(&AwarenessMeter::new(), true, 100, window), Notice::Unseen, "never saw the player");
    let watcher = seen_at(100, true);
    assert_ne!(watcher.band(HOST), AwarenessBand::Alerted);
    assert_eq!(observer_notice(&watcher, true, 110, window), Notice::Avoided);
    assert_eq!(observer_notice(&watcher, true, 200, window), Notice::Unseen, "the contact is old");
    assert_eq!(observer_notice(&seen_at(100, false), false, 110, window), Notice::Noticed, "an unconcerned onlooker's sight is notice");
    let mut hurt = AwarenessMeter::new();
    hurt.apply(&AwarenessConfig::default(), &Stimulus::Damage { by: Some(HOST), at: WorldPos::new(IVec3::ZERO, Vec3::ZERO) }, clock(100));
    assert_eq!(hurt.band(HOST), AwarenessBand::Alerted);
    assert_eq!(observer_notice(&hurt, true, 500, window), Notice::Noticed, "Alerted is the sneak eye's Detected");
}

#[test]
fn the_timer_pays_one_use_per_delay_of_avoided_notice_and_resets_when_noticed() {
    let (dt, delay) = (0.25, 1.0);
    let mut c = SneakClock::default();
    let uses = (0..12).filter(|_| c.step(true, Notice::Avoided, dt, delay)).count();
    assert_eq!(uses, 2, "3 s of avoided notice: a use past each whole second (OpenMW's strict >)");
    assert!(!c.step(true, Notice::Noticed, dt, delay));
    assert_eq!(c.timer_s, 0.0, "noticed resets");
    // A minute alone banks one delay at most: the first observer pays one use, not sixty.
    for _ in 0..240 {
        assert!(!c.step(true, Notice::Unseen, dt, delay));
    }
    let burst = (0..4).filter(|_| c.step(true, Notice::Avoided, dt, delay)).count();
    assert_eq!(burst, 1);
    c.step(false, Notice::Avoided, dt, delay);
    assert_eq!(c.timer_s, 0.0, "standing up resets");
}

#[test]
fn the_contact_window_tunable_reaches_the_rule() {
    let mut app = App::new();
    app.add_plugins(TunablesPlugin);
    add_settings(&mut app);
    app.update();
    let ticks = |app: &App| {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // the system's conversion
        let t = (app.world().resource::<SneakUseSettings>().contact_window_s / TICK_S).ceil() as u64;
        t
    };
    let watcher = seen_at(100, true);
    // One second after the contact: outside the default half second.
    assert_eq!(observer_notice(&watcher, true, 160, ticks(&app)), Notice::Unseen);
    app.world_mut().write_message(SetTunable::new("skill_use.sneak_contact_s", "2.0", SetBy::Console));
    app.update();
    assert_eq!(app.world().resource::<SneakUseSettings>().contact_window_s, 2.0);
    assert_eq!(observer_notice(&watcher, true, 160, ticks(&app)), Notice::Avoided);
}

/// The perception tick of the eye's tests.
// tunables: const (test fixture)
const NOW: u64 = 100;

/// The real player with the use source and the eye, which `on` switches on; nobody round them.
fn eyed(on: bool) -> (App, Entity) {
    let (mut app, player) = armed_with(|app| {
        app.add_plugins((TunablesPlugin, sf_ui_screens::StealthEyePlugin));
        app.init_resource::<sf_ui_screens::widgets::ScreenColors>();
        add(app);
    });
    app.insert_resource(AiPerceptionSettings::default()).insert_resource(AiPerceptClock { tick: NOW, tick_s: TICK_S });
    if on {
        app.world_mut().write_message(SetTunable::new("ui.stealth.enabled", "true", SetBy::Console));
        app.update();
    }
    (app, player)
}

/// One tick with the player sneaking (or not): what the eye says.
fn eye_of(app: &mut App, player: Entity, sneaking: bool) -> Option<EyeState> {
    let mut character = app.world_mut().get_mut::<ActionCharacter>(player).unwrap();
    character.state.mode.mode = if sneaking { Mode::Sneak } else { Mode::FreeRun };
    character.output.intent.gait = if sneaking { Gait::Sneak } else { Gait::Run };
    app.world_mut().run_system_cached(sneak_uses).unwrap();
    app.world().resource::<StealthEyeView>().0.map(|e| e.state)
}

/// Somebody with `meter`, `metres` from the player.
fn onlooker(app: &mut App, player: Entity, key: u128, metres: f32, meter: AwarenessMeter) -> Entity {
    let at = app.world().get::<ActionBody>(player).unwrap().loco.position.offset(Vec3::X * metres);
    let mover = Mover::new(at, 0.0, crate::feel::mover_params(), WorldPos::ORIGIN);
    app.world_mut().spawn((AiActor(sf_ai::ActorKey(key)), AiAwareness(meter), mover)).id()
}

fn alerted() -> AwarenessMeter {
    let mut m = AwarenessMeter::new();
    m.apply(&AwarenessConfig::default(), &Stimulus::Damage { by: Some(HOST), at: WorldPos::ORIGIN }, clock(NOW));
    m
}

/// A meter a long look has raised part of the way.
fn suspicious() -> AwarenessMeter {
    let mut m = AwarenessMeter::new();
    m.apply(&AwarenessConfig::default(), &Stimulus::Sight { target: HOST, gain: 0.5, pos: WorldPos::ORIGIN, velocity: Vec3::ZERO, concerned: true }, clock(NOW));
    assert_eq!(m.band(HOST).exposure(), Exposure::Caution, "the fixture");
    m
}

#[test]
fn alone_the_eye_is_shut_and_standing_up_takes_it_away() {
    let (mut app, player) = eyed(true);
    assert_eq!(eye_of(&mut app, player, false), None);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
    assert_eq!(eye_of(&mut app, player, false), None);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
    app.world_mut().entity_mut(player).insert(sf_death_bevy::Dead);
    assert_eq!(eye_of(&mut app, player, true), None, "the dead hide from nobody");
    app.world_mut().entity_mut(player).remove::<sf_death_bevy::Dead>();
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
    app.world_mut().entity_mut(player).remove::<PlayerBody>();
    app.world_mut().run_system_cached(sneak_uses).unwrap();
    assert_eq!(app.world().resource::<StealthEyeView>().0, None, "no player, no eye");
}

#[test]
fn swimming_shows_no_eye() {
    let (mut app, player) = eyed(true);
    app.world_mut().get_mut::<ActionBody>(player).unwrap().loco.mode = MoverMode::Swim { surface: 0.0 };
    assert_eq!(eye_of(&mut app, player, true), None);
}

#[test]
fn off_by_default_nothing_is_shown_and_an_override_shows_it() {
    let (mut app, player) = eyed(false);
    onlooker(&mut app, player, 1, 3.0, alerted());
    assert_eq!(eye_of(&mut app, player, true), None);
    app.world_mut().write_message(SetTunable::new("ui.stealth.enabled", "true", SetBy::Console));
    app.update();
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open));
    app.world_mut().write_message(SetTunable::new("ui.stealth.enabled", "false", SetBy::Console));
    app.update();
    assert_eq!(eye_of(&mut app, player, true), None, "off again in the middle of sneaking");
}

/// The trap: a passer-by's meter never rises, so the meters alone would say hidden in plain view.
#[test]
fn a_passer_by_in_plain_view_is_seen_though_its_meter_is_low() {
    let (mut app, player) = eyed(true);
    let meter = seen_at(NOW, false);
    assert_eq!(meter.band(HOST).exposure(), Exposure::Hidden, "the trap");
    // Past the skill's distance too: from there they still witness a theft.
    for metres in [3.0, 10.0, 60.0] {
        let who = onlooker(&mut app, player, 1, metres, meter.clone());
        assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open), "{metres} m");
        app.world_mut().despawn(who);
    }
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
}

/// The skill keeps its distance (`fSneakUseDist`): who is farther neither trains nor resets it.
#[test]
fn far_onlookers_open_the_eye_and_mean_nothing_to_the_skill() {
    for meter in [seen_at(NOW, false), seen_at(NOW, true), alerted()] {
        let notice = observer_notice(&meter, true, NOW, 30).max(observer_notice(&meter, false, NOW, 30));
        assert_eq!(notice, Notice::Noticed, "the fixture");
        let far = Watched::NOBODY.and(&meter, notice, false);
        assert_eq!((far.notice, far.eye().state), (Notice::Unseen, EyeState::Open));
    }
}

/// Near a drawn weapon, in a fight or shot at, a person has a fighter's body in place of the walker's.
#[test]
fn a_fighter_counts_like_a_walker() {
    let (mut app, player) = eyed(true);
    let guard = onlooker(&mut app, player, 1, 3.0, alerted());
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open));
    let mut body = app.world().get::<ActionBody>(player).unwrap().clone();
    body.loco.position = body.loco.position.offset(Vec3::X * 3.0);
    app.world_mut().entity_mut(guard).remove::<Mover>().insert(body);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open), "he took up arms and sees as before");
    app.world_mut().get_mut::<AiAwareness>(guard).unwrap().0 = seen_at(NOW, false);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open), "sight counts from a fighter too");
}

#[test]
fn the_worst_observer_wins_at_any_distance_and_the_dead_no_longer_count() {
    let (mut app, player) = eyed(true);
    onlooker(&mut app, player, 1, 3.0, AwarenessMeter::new());
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut), "near, and sees nothing");
    let guard = onlooker(&mut app, player, 2, 5.0, suspicious());
    app.world_mut().entity_mut(guard).insert(perception::AiWatchful);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Half));
    let level = app.world().resource::<StealthEyeView>().0.unwrap().level;
    assert!(level > 0.0 && level < 1.0, "{level}");
    let archer = onlooker(&mut app, player, 3, 60.0, alerted());
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open));
    app.world_mut().entity_mut(archer).insert(Dead);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Half));
    app.world_mut().entity_mut(guard).insert(Dormant);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
}

/// A guard who lost the player and looks for them: the eye says so, neither half open nor open.
#[test]
fn whoever_searches_shows_as_searched_for() {
    let (mut app, player) = eyed(true);
    let cfg = AwarenessConfig::default();
    let mut meter = alerted();
    // Long past the hold of the alert and the last sight of the player: down to the search.
    let mut tick = NOW;
    while meter.band(HOST) == AwarenessBand::Alerted && tick < NOW + 60 * 120 {
        tick += 1;
        meter.update(&cfg, clock(tick));
    }
    assert_eq!(meter.band(HOST), AwarenessBand::Searching, "the fixture");
    app.insert_resource(AiPerceptClock { tick, tick_s: TICK_S });
    let guard = onlooker(&mut app, player, 1, 6.0, meter);
    app.world_mut().entity_mut(guard).insert(perception::AiWatchful);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Searched));
    onlooker(&mut app, player, 2, 9.0, suspicious());
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Searched), "worse than somebody who only wonders");
    onlooker(&mut app, player, 3, 30.0, alerted());
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open), "and better than being seen");
}

#[test]
fn a_follower_never_opens_the_eye() {
    let (mut app, player) = eyed(true);
    onlooker(&mut app, player, 1, 2.0, alerted());
    let (who, now) = (sf_ai::ActorKey(1), sf_ai::GameTime::default());
    let mut stack = sf_ai::DirectiveStack::new(who, now);
    let follow = sf_ai::DirectiveKind::Follow(sf_ai::ActorKey::player(HOST_KEY));
    stack.push(sf_ai::DirectiveSpec::new(follow, sf_ai::DirectiveSource::Quest), now, &mw_ai::policy::MorrowindPolicy, &mut Vec::new());
    let mut all = AiDirectives::default();
    all.insert(stack);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open));
    app.insert_resource(all);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Shut));
    let mut hostile = AiHostilities::default();
    let _ = hostile.entry(who).add(HOST, sf_ai::HostileReason::Attacked, clock(NOW), &sf_ai::CombatConfig::default());
    app.insert_resource(hostile);
    assert_eq!(eye_of(&mut app, player, true), Some(EyeState::Open), "until they turn on the player");
}

/// The eye and the skill ask the same rule: whatever earns no skill because it was noticed is never shown as hidden.
#[test]
fn the_eye_is_never_shut_when_the_skill_says_noticed() {
    for meter in [AwarenessMeter::new(), seen_at(NOW, true), seen_at(NOW, false), seen_at(1, false), suspicious(), alerted()] {
        for concerned in [false, true] {
            let notice = observer_notice(&meter, concerned, NOW, 30);
            let watched = Watched::NOBODY.and(&meter, notice, true);
            assert_eq!(watched.notice, notice);
            assert!(notice != Notice::Noticed || watched.eye().state == EyeState::Open, "{meter:?}, concerned {concerned}");
        }
    }
}
