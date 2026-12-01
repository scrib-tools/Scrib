//! `LW9b` headless tests: the rules over no content, and over the real install (skipped without one) a
//! delivered report's bounty landing in the stat `PcCrimeLevel` reads, per jurisdiction.

use bevy_app::{App, FixedUpdate};
use bevy_time::{Fixed, Time, TimePlugin};
use mw_rpg_bevy::stats::MwStats;
use sf_crime::{
    Assessment, JurisdictionId, OffenceAttempt, PlaceView, PlannedReport, Recognition, ReportPlan, ReportTarget,
    TimeoutPolicy,
};
use sf_crime_bevy::{CrimeLawRules, OffenceAssessed};
use sf_interaction_bevy::InteractionPlugin;
use sf_script_bevy::sf_script::ScriptRuntime;
use sf_script_bevy::{Scripts, ScriptsPlugin};
use sf_stats_bevy::Stats;
use sf_stats_bevy::sf_stats::{CauseKind, StatKey, StatOp, StatOwner};
use sf_tunables_bevy::TunablesPlugin;
use sf_world_bevy::ActiveWorldspace;

use super::*;
use crate::bounty::{MwBountyState, MwJurisdictions};

fn j(s: &str) -> JurisdictionId {
    mw_crime::jurisdiction_id(s)
}

#[test]
fn modern_rules_cancel_late_reports_and_charge_morrowinds_theft() {
    let rules = bounty::law_rules(&mw_crime::MwCrimeGmst::from_db(&RecordDb::default()), false);
    assert_eq!(rules.on_timeout, TimeoutPolicy::Cancel);
    assert!(rules.offences.get(&RecordId::new(MwOffence::Theft.id())).is_ok(), "theft has a def");
    assert_eq!(bounty::law_rules(&mw_crime::MwCrimeGmst::from_db(&RecordDb::default()), true).on_timeout, TimeoutPolicy::Deliver);
}

pub(crate) fn app(db: Arc<RecordDb>) -> App {
    let mut app = App::new();
    app.insert_resource(Scripts::new(ScriptRuntime::default()))
        .add_plugins((TimePlugin, TunablesPlugin, ScriptsPlugin, InteractionPlugin))
        .insert_resource(Time::<Fixed>::from_hz(60.0))
        .insert_resource(ActiveWorldspace(None));
    mw_rpg_bevy::stats::add(&mut app, Some(db.clone()));
    add(&mut app, Some(db));
    app
}

pub(crate) fn ticks(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
        app.world_mut().run_schedule(FixedUpdate);
    }
}

/// The player's stat `key` (`bounty`: what `PcCrimeLevel` and `GetPCCrimeLevel` read, `MwIdx::bounty`).
#[allow(clippy::cast_possible_truncation)] // bounty is whole
pub(crate) fn stat(app: &mut App, key: &str) -> i32 {
    let table = app.world().resource::<MwStats>().table.clone();
    let idx = table.table.idx(&StatKey::new(key)).unwrap_or_else(|| panic!("{key} is in the table"));
    if key == "bounty" {
        assert_eq!(idx, table.idx.bounty, "the single value is the one dialogue reads");
    }
    let mut q = app.world_mut().query_filtered::<&Stats, With<PlayerCharacter>>();
    q.single(app.world()).unwrap().sheet.view(&table.table).modified(idx) as i32
}

/// Moves the player into an interior of `jurisdiction` (the first one the map resolved there).
pub(crate) fn go_to(app: &mut App, jurisdiction: &str) {
    let map = app.world().resource::<MwJurisdictions>().0.clone();
    let name = map
        .cells
        .iter()
        .filter(|(_, (jur, _))| *jur == j(jurisdiction))
        .find_map(|(k, _)| match k {
            mw_crime::MwCellKey::Interior(n) => Some(n.clone()),
            mw_crime::MwCellKey::Exterior(..) => None,
        })
        .unwrap_or_else(|| panic!("an interior in {jurisdiction}"));
    app.world_mut().resource_mut::<ActiveWorldspace>().0 = Some(mw_world::ids::interior(&name));
    ticks(app, 2);
    assert_eq!(app.world().resource::<MwBountyState>().current, Some(j(jurisdiction)), "{name}");
}

/// A guard saw `arg` worth of theft in `jurisdiction`: one identified report, delivered on its first tick.
pub(crate) fn guard_saw_theft(app: &mut App, jurisdiction: &str, arg: i32) {
    const GUARD: ActorKey = ActorKey(4242);
    let attempt = OffenceAttempt {
        offender: PlayerId::HOST,
        kind: RecordId::new(MwOffence::Theft.id()),
        victim: None,
        subject: None,
        item: Some(RecordId::new("misc_com_bucket_01")),
        arg,
        faction: None,
        victim_aware: false,
        place: PlaceView { worldspace: None, pos: WorldPos::ORIGIN },
        tick: 0,
    };
    let plan = PlannedReport { reporter: GUARD, target: ReportTarget::Guard(GUARD), recognition: Recognition::Identified };
    let assessment =
        Assessment { jurisdiction: j(jurisdiction), seen: true, per_witness: Vec::new(), reports: ReportPlan(vec![plan]) };
    app.world_mut().write_message(OffenceAssessed { attempt, assessment });
    // File and deliver, then the stat commands apply on the next tick.
    ticks(app, 3);
}

/// Reachability for the bounty half of owner check LW-8 (Balmora): a delivered report's bounty is in the
/// stat dialogue reads, per jurisdiction; a script's `SetPCCrimeLevel` clears only the current one.
#[test]
fn a_delivered_report_sets_the_bounty_dialogue_reads_per_jurisdiction() {
    let Some(db) = tests::install_db() else { return };
    let mut app = app(Arc::new(db));
    ticks(&mut app, 2);
    assert!(app.world().resource::<CrimeLawRules>().offences.get(&RecordId::new(MwOffence::Theft.id())).is_ok());

    go_to(&mut app, "hlaalu");
    guard_saw_theft(&mut app, "hlaalu", 150);
    assert_eq!(stat(&mut app, "bounty.hlaalu"), 150, "fCrimeStealing 1 x 150");
    assert_eq!(stat(&mut app, "bounty"), 150, "PcCrimeLevel in Balmora");
    assert_eq!(app.world().resource::<CrimeView>().bounties.get(&(PlayerId::HOST, j("hlaalu"))), Some(&150));

    // A second crime adds on the bounty the host was told.
    guard_saw_theft(&mut app, "hlaalu", 50);
    assert_eq!(stat(&mut app, "bounty.hlaalu"), 200);

    go_to(&mut app, "telvanni");
    assert_eq!(stat(&mut app, "bounty"), 0, "PcCrimeLevel in Telvanni land: Hlaalu's bounty stays in Balmora");
    assert_eq!(stat(&mut app, "bounty.hlaalu"), 200);

    go_to(&mut app, "hlaalu");
    assert_eq!(stat(&mut app, "bounty"), 200);
    // `SetPCCrimeLevel 0` (a script write to the single value) clears Hlaalu only.
    let mut characters = app.world_mut().query::<&PlayerCharacter>();
    let owner = StatOwner::Player(characters.single(app.world()).unwrap().key);
    let single = app.world().resource::<MwStats>().table.idx.bounty;
    app.world_mut().write_message(StatCommand::new(
        owner,
        CauseKind::Script,
        vec![StatOp::CounterSet { stat: single, value: 0.0 }],
    ));
    ticks(&mut app, 3);
    assert_eq!(stat(&mut app, "bounty.hlaalu"), 0);
    assert!(app.world().resource::<CrimeView>().bounties.is_empty(), "{:?}", app.world().resource::<CrimeView>().bounties);
}
