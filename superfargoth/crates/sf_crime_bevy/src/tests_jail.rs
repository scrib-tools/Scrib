//! `LW15a` headless tests: a started sentence is held until the game begins its scene; the scene
//! lasts `crime.jail.scene_s`, then the days pass (solo) or are credited (co-op), the jail rules
//! apply and the player is released, once; a saved sentence resumes after a load and for a player
//! who joins later; the scene tunable and a game's jail rules change the outcome.

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_coords::WorldPos;
use sf_crime::{CrimeEffect, JailClock, JailIn, JailRules, JurisdictionId, PlaceView, Sentence};
use sf_ids::{PlayerId, PlayerKey};
use sf_interaction_bevy::InteractionPlugin;
use sf_records::RecordId;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{PLAYER, Scripts, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

/// 2 Hz: the default 12 s scene is 24 ticks.
const HZ: f64 = 2.0;
const P: PlayerId = PlayerId::HOST;
const KEY: PlayerKey = PlayerKey(1);

fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(s))
}

fn place(x: f32) -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::ORIGIN.offset(glam::Vec3::new(x, 0.0, 0.0)) }
}

fn sentence(player: PlayerId, days: u32, clock: JailClock) -> Sentence {
    Sentence { player, jurisdiction: jur("a"), days, release_place: place(1.0), clock, served: false }
}

#[derive(Resource, Default)]
struct Seen(Vec<CrimeEffect>);

#[allow(clippy::needless_pass_by_value)]
fn gather(mut seen: ResMut<Seen>, mut fx: MessageReader<LawEffect>) {
    seen.0.extend(fx.read().map(|e| e.0.clone()).filter(|e| !matches!(e, CrimeEffect::SentenceStarted(_))));
}

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Jail));
    join(&mut app, P, KEY);
    app.update();
    app
}

fn join(app: &mut App, id: PlayerId, key: PlayerKey) {
    let place = PlaceView { worldspace: None, pos: WorldPos::ORIGIN };
    let mut view = app.world_mut().resource_mut::<CrimeView>();
    view.players.push(CrimePlayer { id, key, handle: PLAYER, place, exterior: WorldPos::ORIGIN });
}

fn tick(app: &mut App) -> Vec<CrimeEffect> {
    app.world_mut().run_schedule(FixedUpdate);
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
}

/// Ticks until something comes out, at most `max`: (ticks taken, effects).
fn until_served(app: &mut App, max: usize) -> (usize, Vec<CrimeEffect>) {
    for n in 1..=max {
        let fx = tick(app);
        if !fx.is_empty() {
            return (n, fx);
        }
    }
    (max, Vec::new())
}

fn start(app: &mut App, s: Sentence) {
    app.world_mut().write_message(LawEffect(CrimeEffect::SentenceStarted(s)));
    assert_eq!(tick(app), vec![]);
}

fn begin(app: &mut App, player: PlayerId, place: Option<PlaceView>) {
    app.world_mut().write_message(JailRequest::Begin { player, place });
}

fn sentences(app: &App) -> &CrimeSentences {
    app.world().resource::<CrimeSentences>()
}

#[test]
fn a_sentence_waits_for_its_scene_then_passes_the_days_and_releases_once() {
    let mut app = app();
    start(&mut app, sentence(P, 3, JailClock::PassTime));
    assert!(sentences(&app).in_jail(P));
    // No scene yet: nothing is served however long it waits.
    assert_eq!(until_served(&mut app, 40).1, vec![]);
    // The game jailed the player at its own spot: that is where it is released.
    begin(&mut app, P, Some(place(7.0)));
    let (ticks, fx) = until_served(&mut app, 40);
    assert_eq!(ticks, 24, "12 s at 2 Hz");
    assert_eq!(
        fx,
        vec![
            CrimeEffect::AdvanceTime { hours: 72 },
            CrimeEffect::Jailed { player: P, jurisdiction: jur("a"), days: 3 },
            CrimeEffect::MoveTo { player: P, place: place(7.0) },
            CrimeEffect::SentenceServed { player: P, jurisdiction: jur("a"), days: 3 },
        ]
    );
    assert!(!sentences(&app).in_jail(P));
    // A second Begin finds nothing to serve.
    begin(&mut app, P, None);
    assert_eq!(until_served(&mut app, 40).1, vec![]);
}

#[test]
fn co_op_credits_the_days_and_the_tunable_sets_the_scene() {
    let mut app = app();
    app.world_mut().write_message(SetTunable::new(jail::SCENE_S.name(), "3", SetBy::Console));
    app.update();
    start(&mut app, sentence(P, 2, JailClock::Credit));
    begin(&mut app, P, None);
    let (ticks, fx) = until_served(&mut app, 40);
    assert_eq!(ticks, 6, "3 s at 2 Hz");
    assert_eq!(fx[0], CrimeEffect::CreditDays { player: P, days: 2 }, "the shared clock never moves");
    assert_eq!(fx[2], CrimeEffect::MoveTo { player: P, place: place(1.0) }, "the jurisdiction's release place");
}

struct Penalty;

impl JailRules for Penalty {
    fn served(&self, q: &JailIn<'_>) -> Vec<CrimeEffect> {
        vec![CrimeEffect::TakeGold { player: q.player, amount: i32::try_from(q.days).unwrap_or(0) }]
    }
}

#[test]
fn a_games_jail_rules_replace_the_standard_ones() {
    let mut app = app();
    app.world_mut().resource_mut::<CrimeJurisdictions>().jail = Some(Arc::new(Penalty));
    start(&mut app, sentence(P, 4, JailClock::PassTime));
    begin(&mut app, P, None);
    let fx = until_served(&mut app, 40).1;
    assert_eq!(fx[1], CrimeEffect::TakeGold { player: P, amount: 4 });
    assert!(!fx.iter().any(|e| matches!(e, CrimeEffect::Jailed { .. })));
}

#[test]
fn a_saved_sentence_resumes_after_a_load_and_for_a_late_player() {
    let mut app = app();
    start(&mut app, sentence(P, 5, JailClock::PassTime));
    // Saved mid-scene.
    begin(&mut app, P, None);
    tick(&mut app);
    let save = crime_save(app.world()).expect("a sentence to save");
    assert_eq!(save.players[&KEY].sentence.as_ref().map(|s| s.days), Some(5));

    // Loaded where the same key is another live id: held again, remapped, resumed, waiting.
    let mut other = self::app();
    let live = PlayerId::new(3).expect("a player index");
    other.world_mut().resource_mut::<CrimeView>().players[0].id = live;
    crime_load(other.world_mut(), save.clone());
    let s = sentences(&other).get(live).expect("resumed").clone();
    assert_eq!((s.sentence.player, s.scene_left, s.resumed), (live, None, true));
    assert_eq!(until_served(&mut other, 40).1, vec![], "waits for its scene again");
    begin(&mut other, live, None);
    let fx = until_served(&mut other, 40).1;
    assert_eq!(fx[0], CrimeEffect::AdvanceTime { hours: 120 });

    // Loaded before the player joined: held, then handed over on joining.
    let mut late = self::app();
    late.world_mut().resource_mut::<CrimeView>().players.clear();
    crime_load(late.world_mut(), save);
    assert!(late.world().resource::<HeldLaw>().0[&KEY].sentence.is_some());
    join(&mut late, P, KEY);
    tick(&mut late);
    assert!(sentences(&late).get(P).is_some_and(|s| s.resumed));
    assert!(late.world().resource::<HeldLaw>().0.get(&KEY).is_none_or(|l| l.sentence.is_none()));
}
