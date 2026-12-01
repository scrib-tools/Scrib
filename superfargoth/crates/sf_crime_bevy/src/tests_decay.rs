//! `LW5d` headless tests: each game day passed lowers a bounty by `crime.law.decay_per_day`, never
//! under `crime.law.murder_floor` with a murder on record; the first day seen, an earlier day and a
//! load only restart the clock; a same-tick delivery is the base; tunable overrides change both.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_coords::WorldPos;
use sf_crime::{BountyCause, CrimeEffect, CrimeSave, JurisdictionId, PlaceView, Recognition};
use sf_ids::{ActorKey, PlayerId, PlayerKey};
use sf_interaction_bevy::InteractionPlugin;
use sf_records::RecordId;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{PLAYER, Scripts, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;

const P: PlayerId = PlayerId::HOST;

fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(s))
}

#[derive(Resource, Default)]
struct Seen(Vec<CrimeEffect>);

#[allow(clippy::needless_pass_by_value)]
fn gather(mut seen: ResMut<Seen>, mut fx: MessageReader<LawEffect>) {
    seen.0.extend(fx.read().map(|e| e.0.clone()));
}

/// The game's side: it writes every `SetBounty` back into the view's bounties.
#[allow(clippy::needless_pass_by_value)]
fn apply(mut view: ResMut<CrimeView>, mut fx: MessageReader<LawEffect>) {
    for LawEffect(e) in fx.read() {
        if let CrimeEffect::SetBounty { player, jurisdiction, value } = e {
            view.bounties.insert((*player, jurisdiction.clone()), *value);
        }
    }
}

fn app(bounty: i32) -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(2.0))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, (gather, apply).after(CrimeHostSystems::Arrest));
    {
        let place = PlaceView { worldspace: None, pos: WorldPos::ORIGIN };
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.players.push(CrimePlayer { id: P, key: PlayerKey(1), handle: PLAYER, place, exterior: WorldPos::ORIGIN });
        view.current.insert(P, jur("a"));
        view.bounties.insert((P, jur("a")), bounty);
    }
    app.update();
    app
}

/// Moves the game day, runs one fixed tick, returns the bounties set.
fn day(app: &mut App, d: u32) -> Vec<i32> {
    app.world_mut().resource_mut::<CrimeView>().day = d;
    app.world_mut().run_schedule(FixedUpdate);
    std::mem::take(&mut app.world_mut().resource_mut::<Seen>().0)
        .into_iter()
        .filter_map(|e| match e {
            CrimeEffect::SetBounty { value, .. } => Some(value),
            _ => None,
        })
        .collect()
}

fn bounty(app: &App) -> i32 {
    app.world().resource::<CrimeView>().bounties[&(P, jur("a"))]
}

fn murder_on_record(app: &mut App) {
    let mut law = app.world_mut().resource_mut::<CrimeLaw>();
    let ledger = law.ledgers.entry((P, jur("a"))).or_default();
    let crime = ledger.open();
    ledger.causes.push(BountyCause {
        crime,
        kind: RecordId::new("crime.murder"),
        reporter: ActorKey(9),
        place: PlaceView { worldspace: None, pos: WorldPos::ORIGIN },
        item: None,
        recognition: Recognition::Identified,
        tick: 0,
    });
}

#[test]
fn days_passed_lower_the_bounty_once_each() {
    let mut app = app(500);
    // The first day seen only starts the clock; the same day again does nothing.
    assert_eq!(day(&mut app, 4), Vec::<i32>::new());
    assert_eq!(day(&mut app, 4), Vec::<i32>::new());
    // Three days at the default 10 a day.
    assert_eq!(day(&mut app, 7), vec![470]);
    assert_eq!(day(&mut app, 7), Vec::<i32>::new());
    assert_eq!(bounty(&app), 470);
    // Never below 0.
    assert_eq!(day(&mut app, 100), vec![0]);
    assert_eq!(day(&mut app, 101), Vec::<i32>::new());
}

#[test]
fn a_murder_on_record_holds_the_bounty_at_the_floor() {
    let mut app = app(1200);
    murder_on_record(&mut app);
    day(&mut app, 0);
    assert_eq!(day(&mut app, 30), vec![1000], "stops at the default floor 1000");
    assert_eq!(day(&mut app, 60), Vec::<i32>::new());
}

#[test]
fn an_earlier_day_and_a_load_restart_the_clock() {
    let mut app = app(500);
    day(&mut app, 10);
    // An earlier day (another save's): no decay, the clock restarts there.
    assert_eq!(day(&mut app, 2), Vec::<i32>::new());
    assert_eq!(day(&mut app, 3), vec![490]);
    // A load: the loaded day is a new start.
    crime_load(app.world_mut(), CrimeSave::default());
    assert_eq!(day(&mut app, 50), Vec::<i32>::new());
    assert_eq!(day(&mut app, 51), vec![480]);
}

#[test]
fn a_same_tick_delivery_is_the_base() {
    let mut app = app(100);
    day(&mut app, 0);
    // A delivery this tick the game has not applied yet: 600, then one day off it.
    app.world_mut().write_message(LawEffect(CrimeEffect::SetBounty { player: P, jurisdiction: jur("a"), value: 600 }));
    assert_eq!(day(&mut app, 1), vec![600, 590]);
    assert_eq!(bounty(&app), 590);
}

#[test]
fn overrides_change_the_rate_and_the_floor() {
    let mut app = app(1200);
    murder_on_record(&mut app);
    for (name, v) in [("crime.law.decay_per_day", "100"), ("crime.law.murder_floor", "500")] {
        app.world_mut().write_message(SetTunable::new(name, v, SetBy::Console));
        app.update();
    }
    day(&mut app, 0);
    assert_eq!(day(&mut app, 2), vec![1000]);
    assert_eq!(day(&mut app, 20), vec![500]);
    // 0 = no decay.
    app.world_mut().write_message(SetTunable::new("crime.law.decay_per_day", "0", SetBy::Console));
    app.update();
    assert_eq!(day(&mut app, 40), Vec::<i32>::new());
}
