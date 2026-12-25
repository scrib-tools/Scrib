//! `LW14a` headless tests: a guard's warning becomes an arrest once its window passes; a session
//! settles one option, once, into law effects; pay needs the gold; jail sentences by the bounty; flee
//! and resist raise heat; a guard enforces only its own jurisdiction; kill on sight refuses even a
//! surrender; tunable overrides change the ladder, the heat and the days.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_coords::WorldPos;
use sf_crime::{
    ArrestKind, ArrestRefusal, BountyCause, CrimeEffect, HeatCause, JurisdictionId, LawStance, PlaceView, Recognition,
};
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_interaction_bevy::InteractionPlugin;
use sf_records::RecordId;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{PLAYER, Scripts, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::arrest::{
    ARREST_FROM, HEAT_ON_FLEE, JAIL_BOUNTY_PER_DAY, OPTION_FLEE, OPTION_JAIL, OPTION_PAY, OPTION_RESIST,
};

/// 2 Hz: the default 8 s warn window is 16 ticks.
const HZ: f64 = 2.0;
pub(crate) const P: PlayerId = PlayerId::HOST;
pub(crate) const GUARD: ActorKey = ActorKey(7);

pub(crate) fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(s))
}

pub(crate) fn origin() -> PlaceView {
    PlaceView { worldspace: None, pos: WorldPos::ORIGIN }
}

#[derive(Resource, Default)]
struct Seen {
    events: Vec<ArrestEvent>,
    effects: Vec<CrimeEffect>,
    stance: Option<LawStance>,
}

#[allow(clippy::needless_pass_by_value)]
fn gather(mut seen: ResMut<Seen>, mut ev: MessageReader<ArrestEvent>, mut fx: MessageReader<LawEffect>, law: LawQuery) {
    seen.events.extend(ev.read().cloned());
    seen.effects.extend(fx.read().map(|e| e.0.clone()));
    seen.stance = Some(law.stance(P, GUARD, &jur("a"), true));
}

pub(crate) fn app(bounty: i32, gold: i32) -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Arrest));
    {
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.players.push(CrimePlayer { id: P, key: PlayerKey(1), handle: PLAYER, place: origin(), exterior: WorldPos::ORIGIN });
        view.current.insert(P, jur("a"));
        view.bounties.insert((P, jur("a")), bounty);
        view.gold.insert(P, gold);
    }
    app.update();
    app
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

pub(crate) fn send(app: &mut App, r: ArrestRequest) {
    app.world_mut().write_message(r);
    tick(app);
}

pub(crate) fn events(app: &mut App) -> Vec<ArrestEvent> {
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().events)
}

pub(crate) fn effects(app: &mut App) -> Vec<CrimeEffect> {
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().effects)
}

fn stance(app: &App) -> Option<LawStance> {
    app.world().resource::<Seen>().stance
}

fn confront(j: &str) -> ArrestRequest {
    ArrestRequest::Confront { player: P, guard: GUARD, jurisdiction: jur(j) }
}

fn choose(option: &str) -> ArrestRequest {
    ArrestRequest::Choose { player: P, option: RecordId::new(option) }
}

fn refused(reason: ArrestRefusal) -> ArrestEvent {
    ArrestEvent::Refused { player: P, guard: Some(GUARD), reason }
}

fn set(app: &mut App, name: &str, v: &str) {
    app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console));
    app.update();
}

#[test]
fn a_warning_turns_into_an_arrest_once_its_window_passes() {
    // 10 is past `warn_from` 1, under `arrest_from` 40.
    let mut app = app(10, 0);
    tick(&mut app);
    assert_eq!(stance(&app), Some(LawStance::Warn));
    send(&mut app, confront("a"));
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::Stance(LawStance::Warn))], "no arrest before a warning");
    let start = app.world().resource::<sf_interaction_bevy::InteractionTick>().0.0 + 1;
    send(&mut app, ArrestRequest::Warn { player: P, guard: GUARD, jurisdiction: jur("a") });
    assert_eq!(
        events(&mut app),
        vec![ArrestEvent::Warned { player: P, guard: GUARD, jurisdiction: jur("a"), until: start + 16 }]
    );
    // A repeat keeps the first start.
    send(&mut app, ArrestRequest::Warn { player: P, guard: GUARD, jurisdiction: jur("a") });
    assert!(matches!(events(&mut app)[..], [ArrestEvent::Warned { until, .. }] if until == start + 16));
    for _ in 0..13 {
        tick(&mut app);
    }
    assert_eq!(stance(&app), Some(LawStance::Warn), "15 ticks into the window");
    send(&mut app, confront("a"));
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::Stance(LawStance::Warn))]);
    tick(&mut app);
    assert_eq!(stance(&app), Some(LawStance::Arrest), "the window passed");
    send(&mut app, confront("a"));
    let ev = events(&mut app);
    assert!(matches!(&ev[..], [ArrestEvent::Opened(s)] if s.bounty == 10 && s.fine == 10), "{ev:?}");
    // A second guard can't open another session on the same player.
    send(&mut app, ArrestRequest::Surrender { player: P, guard: GUARD, jurisdiction: jur("a") });
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::Busy)]);
}

#[test]
fn paying_settles_once_with_the_fine_confiscation_and_pardon() {
    let mut app = app(50, 100);
    send(&mut app, confront("a"));
    let ev = events(&mut app);
    let [ArrestEvent::Opened(s)] = &ev[..] else { panic!("{ev:?}") };
    let offered: Vec<_> = s.options.iter().map(|o| (o.id.as_str().to_owned(), o.available)).collect();
    assert_eq!(
        offered,
        [OPTION_PAY, OPTION_JAIL, OPTION_RESIST, OPTION_FLEE].map(|o| (o.to_owned(), true)).to_vec(),
        "the default jurisdiction offers every option; 100 gold covers the fine of 50"
    );
    send(&mut app, choose(OPTION_PAY));
    let fx = effects(&mut app);
    assert!(matches!(
        &fx[..],
        [
            CrimeEffect::TakeGold { amount: 50, .. },
            CrimeEffect::SetBounty { value: 0, .. },
            CrimeEffect::Confiscate { .. },
            CrimeEffect::Pardon(_),
            CrimeEffect::Holster { .. },
        ]
    ), "{fx:?}");
    assert_eq!(
        events(&mut app),
        vec![ArrestEvent::Settled { player: P, guard: GUARD, jurisdiction: jur("a"), option: RecordId::new(OPTION_PAY), kind: ArrestKind::Pay }]
    );
    assert!(app.world().resource::<CrimeArrests>().session(P).is_none());
    send(&mut app, choose(OPTION_PAY));
    assert_eq!(events(&mut app), vec![ArrestEvent::Refused { player: P, guard: None, reason: ArrestRefusal::Closed }]);
    assert!(effects(&mut app).is_empty(), "paid once");
    // Dismissed unsettled: nothing charged, the guard can offer again.
    send(&mut app, confront("a"));
    events(&mut app);
    send(&mut app, ArrestRequest::Dismiss { player: P });
    assert_eq!(events(&mut app), vec![ArrestEvent::Dismissed { player: P, guard: GUARD }]);
    assert!(effects(&mut app).is_empty());
}

/// BG-573: the guard of the game before does not take the load for a refusal and attack.
#[test]
fn a_load_ends_an_open_arrest_and_a_late_resist_starts_no_fight() {
    let mut app = app(100, 10);
    send(&mut app, confront("a"));
    events(&mut app);
    assert!(app.world().resource::<CrimeArrests>().session(P).is_some());
    crime_load(app.world_mut(), sf_crime::CrimeSave::default());
    assert!(app.world().resource::<CrimeArrests>().session(P).is_none());
    send(&mut app, choose(OPTION_RESIST));
    assert_eq!(events(&mut app), vec![ArrestEvent::Refused { player: P, guard: None, reason: ArrestRefusal::Closed }]);
    assert!(effects(&mut app).is_empty(), "no fight");
}

#[test]
fn without_the_gold_pay_is_refused_and_jail_sentences_by_the_bounty() {
    let mut app = app(250, 10);
    send(&mut app, confront("a"));
    events(&mut app);
    send(&mut app, choose(OPTION_PAY));
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::NotAvailable)]);
    assert!(app.world().resource::<CrimeArrests>().session(P).is_some(), "still open");
    send(&mut app, choose(OPTION_JAIL));
    let days = effects(&mut app).into_iter().find_map(|e| match e {
        CrimeEffect::SentenceStarted(s) => Some(s.days),
        _ => None,
    });
    assert_eq!(days, Some(2), "250 / 100 per day");
    // 50 per day from the console: 5 days.
    set(&mut app, JAIL_BOUNTY_PER_DAY.name(), "50");
    send(&mut app, confront("a"));
    events(&mut app);
    send(&mut app, choose(OPTION_JAIL));
    let fx = effects(&mut app);
    assert!(fx.iter().any(|e| matches!(e, CrimeEffect::SentenceStarted(s) if s.days == 5)), "{fx:?}");
    assert!(fx.iter().any(|e| matches!(e, CrimeEffect::MoveTo { .. })), "to the jail");
}

#[test]
fn fleeing_and_resisting_raise_heat_and_overrides_follow() {
    let mut app = app(10, 0);
    // `arrest_from` 5: a bounty of 10 is an arrest at once, no warning.
    set(&mut app, ARREST_FROM.name(), "5");
    set(&mut app, HEAT_ON_FLEE.name(), "0.9");
    send(&mut app, confront("a"));
    assert!(matches!(events(&mut app)[..], [ArrestEvent::Opened(_)]));
    send(&mut app, choose(OPTION_FLEE));
    let fx = effects(&mut app);
    assert!(
        matches!(&fx[..], [CrimeEffect::Heat(h)] if h.cause == HeatCause::Fled && (h.amount - 0.9).abs() < 1e-6 && h.jurisdiction == jur("a")),
        "{fx:?}"
    );
    send(&mut app, confront("a"));
    events(&mut app);
    send(&mut app, choose(OPTION_RESIST));
    let fx = effects(&mut app);
    assert!(
        matches!(&fx[..], [CrimeEffect::Heat(h), CrimeEffect::GuardFights { guard: GUARD, .. }] if h.cause == HeatCause::Resisted && (h.amount - 1.0).abs() < 1e-6),
        "{fx:?}"
    );
}

#[test]
fn a_guard_enforces_its_own_jurisdiction_and_kill_on_sight_refuses_surrender() {
    let mut app = app(2000, 0);
    // A guard of B: A's bounty is nothing to it.
    send(&mut app, confront("b"));
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::NoBounty)]);
    // 2000 without a murder: pursue, still an arrest.
    tick(&mut app);
    assert_eq!(stance(&app), Some(LawStance::Pursue));
    send(&mut app, confront("a"));
    assert!(matches!(events(&mut app)[..], [ArrestEvent::Opened(_)]));
    send(&mut app, ArrestRequest::Dismiss { player: P });
    events(&mut app);
    // A murder on record: attack, no arrest and no surrender.
    {
        let mut law = app.world_mut().resource_mut::<CrimeLaw>();
        let ledger = law.ledgers.entry((P, jur("a"))).or_default();
        let crime = ledger.open();
        ledger.causes.push(BountyCause {
            crime,
            kind: RecordId::new("crime.murder"),
            reporter: ActorKey(9),
            place: origin(),
            item: None,
            recognition: Recognition::Identified,
            tick: 0,
        });
    }
    tick(&mut app);
    assert_eq!(stance(&app), Some(LawStance::Attack));
    send(&mut app, ArrestRequest::Surrender { player: P, guard: GUARD, jurisdiction: jur("a") });
    assert_eq!(events(&mut app), vec![refused(ArrestRefusal::KillOnSight)]);
}
