//! `LW11a` part 2 headless tests: pick and probe sessions on the host (crime-locks.md "Tests":
//! kinds as data, co-op `Busy`, wear, skill use, trespass once, a free `Abort`, the same spot on
//! return, the tunables wired).

use std::sync::Arc;

use bevy_app::{App, FixedUpdate};
use sf_crime::challenge::{
    ChallengeCatalog, ChallengeEnd, ChallengeEvent, ChallengeInput, ChallengeKindDef, ChallengeSlotDef, ChallengeSolver,
    ChallengeStart, ParamDef, Params, SLOT_PICK, SolverState,
};
use sf_crime::{AttemptKind, LockOutcome, StatId, StatView, Tool};
use sf_ids::PlayerId;
use sf_tunables::{Def, SetBy, Value};
use sf_tunables_bevy::Tunables;

use super::tests_host::{CHEST, DOOR, STRONGBOX, app, law, p1, rid, tick};
use super::*;

const SECURITY: StatId = StatId(3);

#[derive(Resource, Default)]
struct Got {
    started: Vec<ChallengeStarted>,
    events: Vec<ChallengeEvents>,
    worn: Vec<ToolWorn>,
    attempted: Vec<LockAttempted>,
    skill: Vec<LockSkillUsed>,
    offences: usize,
}

#[allow(clippy::needless_pass_by_value)]
fn gather(
    mut got: ResMut<Got>,
    mut started: MessageReader<ChallengeStarted>,
    mut events: MessageReader<ChallengeEvents>,
    mut worn: MessageReader<ToolWorn>,
    mut attempted: MessageReader<LockAttempted>,
    mut skill: MessageReader<LockSkillUsed>,
    mut offences: MessageReader<OffenceAttempted>,
) {
    got.started.extend(started.read().cloned());
    got.events.extend(events.read().cloned());
    got.worn.extend(worn.read().cloned());
    got.attempted.extend(attempted.read().cloned());
    got.skill.extend(skill.read().copied());
    got.offences += offences.read().count();
}

fn tool(item: &str, uses: u32) -> Tool {
    Tool { item: rid(item), quality: 1.0, uses }
}

/// The host app with a Security skill, both players holding a pick and a probe at `skill`.
fn picking(skill: f32) -> App {
    let mut app = app();
    app.init_resource::<Got>().add_systems(FixedUpdate, gather.after(CrimeHostSystems::Tags));
    app.world_mut().resource_mut::<CrimeHostSettings>().lock.skill = Some(SECURITY);
    let mut stats = StatView::default();
    stats.set(SECURITY, skill);
    let mut view = app.world_mut().resource_mut::<CrimeView>();
    for p in [PlayerId::HOST, p1()] {
        view.tools.insert(p, LockTools { stats, pick: Some(tool("pick", 5)), probe: Some(tool("probe", 3)) });
    }
    app
}

fn request(app: &mut App, player: PlayerId, action: LockAction) {
    app.world_mut().write_message(LockRequest { player, action });
}

fn got(app: &mut App) -> Got {
    std::mem::take(&mut *app.world_mut().resource_mut::<Got>())
}

fn set_tunable(app: &mut App, def: &Def<f32>, v: f32) {
    {
        let mut res = app.world_mut().resource_mut::<Tunables>();
        let id = res.0.id_of(def).expect("registered").untyped();
        res.0.set_by(id, Value::Float(f64::from(v)), SetBy::Console).expect("valid value");
    }
    app.update();
}

#[test]
fn a_sure_pick_unlocks_wears_one_use_trains_and_trespasses_once() {
    // Skill 200 × quality 1 − level 10: the chance is 100.
    let mut app = picking(200.0);
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.started.len(), 1);
    let start = &g.started[0].start;
    assert_eq!((start.kind.as_str(), start.chance, start.tools, start.attempt), ("roll", 100.0, 5, 0));
    assert_eq!(start.rank, 0, "level 10 is Novice");
    assert!((start.term01 - 1.0).abs() < 1e-6, "term 190 over 100, clamped");
    assert_eq!(g.events.len(), 1);
    assert_eq!((g.events[0].events.clone(), g.events[0].end), (vec![ChallengeEvent::Wear], Some(ChallengeEnd::Success)));
    assert_eq!(g.worn, vec![ToolWorn { player: PlayerId::HOST, item: rid("pick"), uses_left: 4, broken: false, tick: g.worn[0].tick }]);
    assert_eq!(g.attempted.iter().map(|a| a.outcome).collect::<Vec<_>>(), vec![LockOutcome::Unlocked]);
    assert_eq!(g.skill.len(), 1);
    assert_eq!((g.skill[0].skill.skill, g.skill[0].skill.attempt), (SECURITY, AttemptKind::Pick));
    assert_eq!(g.offences, 1, "the guild's strongbox: trespass once, at the open");
    assert!(!law(&app, STRONGBOX).lock.expect("lock").locked);
    assert!(app.world().resource::<ChallengeSessions>().on(STRONGBOX).is_none(), "the roll ends in its first step");
}

#[test]
fn a_second_player_on_the_same_object_is_busy() {
    let mut app = picking(200.0);
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    request(&mut app, p1(), LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.started.len(), 1);
    let outcomes: Vec<_> = g.attempted.iter().map(|a| (a.player, a.outcome)).collect();
    assert_eq!(outcomes, vec![(p1(), LockOutcome::Busy), (PlayerId::HOST, LockOutcome::Unlocked)]);
}

#[test]
fn refusals_cost_nothing() {
    let mut app = picking(200.0);
    // A "requires a key" lock, an object with no lock, a probe with no trap, and no pick held.
    {
        let mut laws = app.world_mut().resource_mut::<ObjectLaws>();
        let mut door = laws.get(DOOR).cloned().expect("door");
        door.lock.as_mut().expect("lock").impossible = true;
        laws.insert_base(DOOR, door);
    }
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: DOOR });
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: CHEST });
    request(&mut app, PlayerId::HOST, LockAction::Probe { object: STRONGBOX });
    app.world_mut().resource_mut::<CrimeView>().tools.get_mut(&p1()).expect("tools").pick = None;
    request(&mut app, p1(), LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let g = got(&mut app);
    assert!(g.started.is_empty() && g.worn.is_empty() && g.skill.is_empty());
    assert_eq!(g.offences, 0);
    let outcomes: Vec<_> = g.attempted.iter().map(|a| a.outcome).collect();
    assert_eq!(outcomes, vec![LockOutcome::Impossible, LockOutcome::Failed, LockOutcome::Failed]);
}

#[test]
fn a_probe_disarms_and_trains() {
    let mut app = picking(200.0);
    request(&mut app, p1(), LockAction::Probe { object: CHEST });
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.worn[0].item, rid("probe"));
    assert_eq!(g.attempted.iter().map(|a| a.outcome).collect::<Vec<_>>(), vec![LockOutcome::Disarmed]);
    assert_eq!(g.skill[0].skill.attempt, AttemptKind::Probe);
    assert_eq!(law(&app, CHEST).trap.source, None);
}

#[test]
fn the_auto_floor_is_the_tunable_and_a_miss_wears_without_training() {
    // Skill 0: the rules' chance is 0, the Modern floor lifts it to `lock.auto_min_chance`.
    let mut app = picking(0.0);
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    assert!((got(&mut app).started[0].start.chance - 5.0).abs() < 1e-6);

    set_tunable(&mut app, &challenge::AUTO_MIN_CHANCE, 0.0);
    set_tunable(&mut app, &challenge::SNAP_NOVICE, 0.5);
    let _ = got(&mut app);
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let g = got(&mut app);
    let start = &g.started[0].start;
    assert_eq!((start.chance, start.break_chance), (0.0, 0.5));
    assert_eq!(g.events[0].end, Some(ChallengeEnd::Failed));
    assert_eq!(g.attempted.iter().map(|a| a.outcome).collect::<Vec<_>>(), vec![LockOutcome::Failed]);
    assert_eq!(g.worn.len(), 1);
    assert!(g.skill.is_empty());
    assert!(law(&app, STRONGBOX).lock.expect("lock").locked);
}

/// A made-up kind: holds until button 1 (success) or button 2 (a jam); never ends alone.
struct Hold;

impl ChallengeSolver for Hold {
    fn params(&self) -> &'static [ParamDef] {
        &[]
    }
    fn start(&self, _s: &ChallengeStart, _p: &Params) -> SolverState {
        SolverState::default()
    }
    fn step(
        &self,
        _st: &mut SolverState,
        _s: &ChallengeStart,
        _p: &Params,
        input: Option<&ChallengeInput>,
        events: &mut Vec<ChallengeEvent>,
    ) -> Option<ChallengeEnd> {
        match input.map(|i| i.buttons) {
            Some(1) => Some(ChallengeEnd::Success),
            Some(2) => {
                events.push(ChallengeEvent::Jam);
                None
            }
            _ => None,
        }
    }
    fn progress(&self, _st: &SolverState) -> f32 {
        0.0
    }
}

fn kind(solver: &str, view: Option<&str>) -> ChallengeKindDef {
    ChallengeKindDef { solver: solver.into(), view: view.map(Into::into), fallback: Some("roll".into()), ..ChallengeKindDef::default() }
}

/// `lock.pick` runs `test.hold` (a made-up kind and solver), patched in as data.
fn holding() -> App {
    let mut app = picking(0.0);
    app.world_mut().resource_mut::<ChallengeSolvers>().insert("test.hold", Arc::new(Hold));
    let catalog = ChallengeCatalog::new(
        [(rid("test.hold"), kind("test.hold", None)), (rid("roll"), ChallengeKindDef { solver: "roll".into(), ..ChallengeKindDef::default() })],
        [(rid(SLOT_PICK), ChallengeSlotDef { default: "test.hold".into(), auto: "roll".into() })],
    )
    .expect("no cycle");
    app.insert_resource(ChallengeKinds(catalog));
    app
}

fn input(app: &mut App, player: PlayerId, session: u64, tick: u32, buttons: u8) {
    app.world_mut().write_message(ChallengeInputSent { player, session, input: ChallengeInput { tick, axes: [0; 2], buttons } });
}

#[test]
fn a_kind_from_data_runs_jams_wear_leaving_is_free_and_the_spot_stays() {
    let mut app = holding();
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let g = got(&mut app);
    let first = g.started[0].clone();
    assert_eq!(first.start.kind, rid("test.hold"));
    assert!(g.events.is_empty() && g.worn.is_empty(), "no input: nothing happens");
    assert_eq!(g.offences, 1);

    // Leaving costs nothing; the second open has the same seed and counts one more attempt.
    app.world_mut().write_message(ChallengeLeave { player: PlayerId::HOST });
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.events.iter().map(|e| e.end).collect::<Vec<_>>(), vec![Some(ChallengeEnd::Abort)]);
    assert!(g.worn.is_empty() && g.attempted.is_empty());
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let second = got(&mut app).started[0].clone();
    assert_eq!((second.start.seed, second.start.attempt), (first.start.seed, 1));

    // A jam on the session's next tick costs one use; then success opens it.
    input(&mut app, PlayerId::HOST, second.session, 1, 2);
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.worn.iter().map(|w| w.uses_left).collect::<Vec<_>>(), vec![4]);
    assert_eq!(g.attempted.iter().map(|a| a.outcome).collect::<Vec<_>>(), vec![LockOutcome::Jammed]);
    input(&mut app, PlayerId::HOST, second.session, 2, 1);
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.events.last().and_then(|e| e.end), Some(ChallengeEnd::Success));
    assert_eq!(g.attempted.iter().map(|a| a.outcome).collect::<Vec<_>>(), vec![LockOutcome::Unlocked]);
    assert!(g.worn.is_empty(), "this kind's success spends nothing");
}

#[test]
fn jams_down_to_no_uses_end_out_of_tools() {
    let mut app = holding();
    app.world_mut().resource_mut::<CrimeView>().tools.get_mut(&PlayerId::HOST).expect("tools").pick = Some(tool("pick", 1));
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    let session = got(&mut app).started[0].session;
    // The game puts the next piece of the same item in the hand: the session goes on.
    input(&mut app, PlayerId::HOST, session, 1, 2);
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!((g.events[0].end, g.worn[0].uses_left), (None, 0));
    app.world_mut().resource_mut::<CrimeView>().tools.get_mut(&PlayerId::HOST).expect("tools").pick = Some(tool("pick", 2));
    input(&mut app, PlayerId::HOST, session, 2, 0);
    tick(&mut app);
    assert!(got(&mut app).events.is_empty());
    assert_eq!(app.world().resource::<ChallengeSessions>().on(STRONGBOX).map(|s| s.tool.uses), Some(2));
    // Two more jams and no piece left: over.
    for n in [3, 4] {
        input(&mut app, PlayerId::HOST, session, n, 2);
        tick(&mut app);
    }
    app.world_mut().resource_mut::<CrimeView>().tools.get_mut(&PlayerId::HOST).expect("tools").pick = None;
    tick(&mut app);
    let g = got(&mut app);
    assert_eq!(g.events.last().and_then(|e| e.end), Some(ChallengeEnd::OutOfTools));
    assert_eq!(g.attempted.last().map(|a| a.outcome), Some(LockOutcome::Failed));
    assert!(app.world().resource::<ChallengeSessions>().on(STRONGBOX).is_none());
}

#[test]
fn a_kind_whose_view_is_missing_falls_back_to_the_roll() {
    let mut app = holding();
    let catalog = ChallengeCatalog::new(
        [(rid("test.hold"), kind("test.hold", Some("test.view")))],
        [(rid(SLOT_PICK), ChallengeSlotDef { default: "test.hold".into(), auto: "roll".into() })],
    )
    .expect("no cycle");
    app.insert_resource(ChallengeKinds(catalog));
    request(&mut app, PlayerId::HOST, LockAction::Pick { object: STRONGBOX });
    tick(&mut app);
    assert_eq!(got(&mut app).started[0].start.kind, rid("roll"));

    app.world_mut().resource_mut::<ChallengeViews>().0.insert("test.view".into());
    request(&mut app, p1(), LockAction::Pick { object: DOOR });
    tick(&mut app);
    assert_eq!(got(&mut app).started[0].start.kind, rid("test.hold"));
}

#[test]
fn the_challenge_defaults_are_the_tunable_defaults() {
    let s = ChallengeSettings::default();
    assert_eq!((s.term_full, s.auto_min_chance), (100.0, 5.0));
    let want = [0.05, 0.1, 0.15, 0.25, 0.4];
    assert!(s.snap_chance.iter().zip(want).all(|(a, b)| (a - b).abs() < 1e-6));
    assert_eq!((s.by_hand, s.mouse_deg_per_px, s.stick_deg_per_s), (false, 0.2, 90.0));
    assert_eq!(CHALLENGE_TUNABLES.len(), 10);
}

#[test]
fn an_override_changes_how_far_the_view_turns_the_pick() {
    let mut app = holding();
    set_tunable(&mut app, &challenge::VIEW_MOUSE, 0.5);
    set_tunable(&mut app, &challenge::VIEW_STICK, 45.0);
    let s = app.world().resource::<ChallengeSettings>();
    assert_eq!((s.mouse_deg_per_px, s.stick_deg_per_s), (0.5, 45.0));
}
