//! `LW-AI1` headless tests: a player concerns every observer while wanted in the jurisdiction it
//! stands in, or for `crime.concern.offending_s` after a seen offence; tunable overrides change both.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time};
use sf_coords::WorldPos;
use sf_crime::{Assessment, JurisdictionId, OffenceAttempt, PlaceView, ReportPlan};
use sf_ids::{PlayerId, PlayerKey};
use sf_interaction_bevy::InteractionPlugin;
use sf_records::RecordId;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{PLAYER, Scripts, ScriptsPlugin};
use sf_tunables_bevy::{SetBy, SetTunable, TunablesPlugin};

use super::*;
use crate::concern::{OFFENDING_S, WANTED_FROM};

/// 2 Hz: 20 s are 40 ticks.
const HZ: f64 = 2.0;

fn jur(s: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(s))
}

#[derive(Resource, Default)]
struct Seen {
    changed: Vec<ConcernChanged>,
    entered: Vec<JurisdictionEntered>,
}

#[allow(clippy::needless_pass_by_value)]
fn gather(mut seen: ResMut<Seen>, mut c: MessageReader<ConcernChanged>, mut e: MessageReader<JurisdictionEntered>) {
    seen.changed.extend(c.read().copied());
    seen.entered.extend(e.read().cloned());
}

fn app() -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TunablesPlugin, ScriptsPlugin, InteractionPlugin, CrimeHostPlugin))
        .insert_resource(Time::<Fixed>::from_hz(HZ))
        .init_resource::<Seen>()
        .add_systems(FixedUpdate, gather.after(CrimeHostSystems::Concern));
    {
        let mut view = app.world_mut().resource_mut::<CrimeView>();
        view.players.push(CrimePlayer {
            id: PlayerId::HOST,
            key: PlayerKey(1),
            handle: PLAYER,
            place: PlaceView { worldspace: None, pos: WorldPos::ORIGIN },
            exterior: WorldPos::ORIGIN,
        });
        view.current.insert(PlayerId::HOST, jur("a"));
    }
    app.update();
    app
}

fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
}

fn concerning(app: &App) -> bool {
    app.world().resource::<CrimeConcerns>().concerning(PlayerId::HOST)
}

fn changes(app: &mut App) -> Vec<bool> {
    app.world_mut().resource_mut::<Seen>().changed.drain(..).map(|c| c.concerning).collect()
}

fn offence(app: &mut App, seen: bool) {
    let attempt = OffenceAttempt {
        offender: PlayerId::HOST,
        kind: RecordId::new("theft"),
        victim: None,
        subject: None,
        item: None,
        arg: 10,
        faction: None,
        victim_aware: false,
        place: PlaceView { worldspace: None, pos: WorldPos::ORIGIN },
        tick: 0,
    };
    let assessment = Assessment { jurisdiction: jur("a"), seen, per_witness: Vec::new(), reports: ReportPlan::default() };
    app.world_mut().write_message(OffenceAssessed { attempt, assessment });
}

#[test]
fn wanted_is_the_bounty_where_the_player_stands() {
    let mut app = app();
    tick(&mut app);
    assert!(!concerning(&app), "no bounty: lawful");
    assert_eq!(
        std::mem::take(&mut app.world_mut().resource_mut::<Seen>().entered),
        vec![JurisdictionEntered { player: PlayerId::HOST, jurisdiction: jur("a") }]
    );
    app.world_mut().resource_mut::<CrimeView>().bounties.insert((PlayerId::HOST, jur("a")), 5);
    tick(&mut app);
    assert!(concerning(&app), "a bounty here: wanted");
    assert_eq!(changes(&mut app), vec![true]);
    // Into B: A's bounty concerns no one there.
    app.world_mut().resource_mut::<CrimeView>().current.insert(PlayerId::HOST, jur("b"));
    tick(&mut app);
    assert!(!concerning(&app));
    assert_eq!(changes(&mut app), vec![false]);
    assert_eq!(app.world_mut().resource_mut::<Seen>().entered.drain(..).count(), 1, "B entered once");
    tick(&mut app);
    assert!(app.world_mut().resource_mut::<Seen>().entered.is_empty(), "no repeat while in B");
    // Back in A with `wanted_from` 10: a bounty of 5 is not wanted.
    app.world_mut().write_message(SetTunable::new(WANTED_FROM.name(), "10", SetBy::Console));
    app.update();
    app.world_mut().resource_mut::<CrimeView>().current.insert(PlayerId::HOST, jur("a"));
    tick(&mut app);
    assert!(!concerning(&app), "5 < wanted_from 10");
    assert!(changes(&mut app).is_empty());
}

#[test]
fn a_seen_offence_concerns_everyone_for_the_window_an_unseen_one_never() {
    let mut app = app();
    tick(&mut app);
    offence(&mut app, false);
    tick(&mut app);
    assert!(!concerning(&app), "nobody saw it");
    offence(&mut app, true);
    tick(&mut app);
    assert!(concerning(&app), "caught offending");
    assert_eq!(changes(&mut app), vec![true]);
    // 20 s at 2 Hz = 40 ticks from the offence's tick.
    for _ in 0..39 {
        tick(&mut app);
    }
    assert!(concerning(&app), "39 ticks after the offence's");
    tick(&mut app);
    assert!(!concerning(&app), "40 ticks after");
    assert_eq!(changes(&mut app), vec![false]);
    // A shorter window from the console: 5 s = 10 ticks.
    app.world_mut().write_message(SetTunable::new(OFFENDING_S.name(), "5", SetBy::Console));
    app.update();
    offence(&mut app, true);
    for _ in 0..10 {
        tick(&mut app);
    }
    assert!(concerning(&app), "9 ticks after the offence's");
    tick(&mut app);
    assert!(!concerning(&app), "the 5 s window ended");
    assert_eq!(changes(&mut app), vec![true, false]);
}
