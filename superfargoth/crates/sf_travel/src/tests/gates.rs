//! TV10: each gate alone, the order, a profile with a gate off, a profile record override.

use super::*;

fn refusal_with(profile: &GateProfile, facts: &Facts) -> Option<Refusal> {
    let mut net = network();
    net.stops[1].place = Some(RecordId::new("hollow"));
    net.stops[1].discover = Discover::Place(RecordId::new("hollow"));
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    let env = Env::new();
    let gate = ProfileGate { profile, facts };
    let ctx = QuoteCtx { gate: &gate, ..env.ctx(0, 1.0, 0) };
    book.destinations(&StopKey::new("a"), &ctx).remove(0).refusal
}

#[test]
fn each_gate_refuses_alone() {
    let all = GateProfile::all_on();
    assert_eq!(refusal_with(&all, &Facts::rich()), None);
    let cases: Vec<(Facts, Refusal)> = vec![
        (Facts { blocked: true, ..Facts::rich() }, Refusal::TeleportBlocked),
        (Facts { hostiles: true, ..Facts::rich() }, Refusal::HostilesAlerted),
        (Facts { no_travel: true, ..Facts::rich() }, Refusal::NoTravel),
        (Facts { undiscovered: vec![RecordId::new("hollow")], ..Facts::rich() }, Refusal::Undiscovered),
        (Facts { needs_missing: true, ..Facts::rich() }, Refusal::Needs),
        (Facts { gold: 99, ..Facts::rich() }, Refusal::CannotAfford),
        (Facts { not_aboard: true, ..Facts::rich() }, Refusal::NotAboard),
        (Facts { adapter_bad: vec![RecordId::new("interior")], ..Facts::rich() }, Refusal::Adapter(RecordId::new("interior"))),
    ];
    let mut with_adapter = all;
    with_adapter.adapter = vec![RecordId::new("interior")];
    for (facts, want) in cases {
        assert_eq!(refusal_with(&with_adapter, &facts), Some(want));
    }
}

#[test]
fn operator_absent_refuses_through_the_gate() {
    let mut net = network();
    net.stops[0].operator.as_mut().unwrap().status = OperatorStatus::Absent(AbsentReason(RecordId::new("asleep")));
    let (book, _) = TravelBook::build([(RecordId::new("barges"), net)]);
    let env = Env::new();
    let (profile, facts) = (GateProfile::all_on(), Facts::rich());
    let gate = ProfileGate { profile: &profile, facts: &facts };
    let ctx = QuoteCtx { gate: &gate, ..env.ctx(0, 1.0, 0) };
    assert_eq!(book.destinations(&StopKey::new("a"), &ctx)[0].refusal, Some(Refusal::OperatorAbsent));
}

#[test]
fn the_order_holds_when_several_fail() {
    let all_bad = Facts {
        blocked: true,
        hostiles: true,
        no_travel: true,
        undiscovered: vec![RecordId::new("hollow")],
        needs_missing: true,
        gold: 0,
        not_aboard: true,
        adapter_bad: vec![],
    };
    let mut profile = GateProfile::all_on();
    // Peel the gates off front to back: each next one is what is returned.
    for want in [
        Refusal::TeleportBlocked,
        Refusal::HostilesAlerted,
        Refusal::NoTravel,
        Refusal::Undiscovered,
        Refusal::Needs,
        Refusal::CannotAfford,
        Refusal::NotAboard,
    ] {
        assert_eq!(refusal_with(&profile, &all_bad), Some(want.clone()));
        let gate = GateKind::ALL.into_iter().find(|g| g.refusal() == want).unwrap();
        profile.on.retain(|g| *g != gate);
    }
    assert_eq!(refusal_with(&profile, &all_bad), None);
}

#[test]
fn a_profile_with_a_gate_off_lets_it_through() {
    let facts = Facts { gold: 0, hostiles: true, ..Facts::rich() };
    let mut p = GateProfile::all_on();
    assert_eq!(refusal_with(&p, &facts), Some(Refusal::HostilesAlerted));
    p.on.retain(|g| *g != GateKind::HostilesAlerted);
    assert_eq!(refusal_with(&p, &facts), Some(Refusal::CannotAfford));
    p.on.retain(|g| *g != GateKind::CannotAfford);
    assert_eq!(refusal_with(&p, &facts), None);
}

#[test]
fn a_profile_record_override_changes_the_behaviour() {
    let facts = Facts { hostiles: true, ..Facts::rich() };
    let mut db = RecordDb::new();
    register_gate_kinds(&mut db).unwrap();
    assert_eq!(gate_profile(&db, "moonhop"), GateProfile::all_on(), "no record: every gate on");
    let files = [
        r#"[define(kind: "sf.travel.gates", id: "moonhop", value: (on: [TeleportBlocked, HostilesAlerted]))]"#,
        r#"[define(kind: "sf.travel.gates", id: "moonhop", value: (on: [TeleportBlocked], adapter: ["lunar"]))]"#,
    ];
    let mut seen = vec![];
    for (i, text) in files.iter().enumerate() {
        let src = db.add_source(format!("s{i}"), &[]);
        assert_eq!(apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap().errors, []);
        seen.push(refusal_with(&gate_profile(&db, "moonhop"), &facts));
    }
    assert_eq!(seen, [Some(Refusal::HostilesAlerted), None], "the later mod switched the gate off");
    assert_eq!(gate_profile(&db, "moonhop").adapter, [RecordId::new("lunar")]);
}

#[test]
fn plan_instant_uses_the_gate() {
    let (book, env) = (book(), Env::new());
    let q = quote_to(&book, &env, "a", "b", 1.0, 0);
    let (profile, facts) = (GateProfile::all_on(), Facts { blocked: true, ..Facts::rich() });
    let gate = ProfileGate { profile: &profile, facts: &facts };
    let ctx = QuoteCtx { gate: &gate, ..env.ctx(1_000, 1.0, 0) };
    assert_eq!(plan_instant(&book, &ctx, &q, &request(&[])), Err(PlanError::Refused(Refusal::TeleportBlocked)));
}
