//! A frame budget per quality level: files beside the scenario, one gate per line of the budget.

use std::collections::BTreeMap;

use crate::counters::CounterKind;
use crate::gate::{CounterStat, Gate};
use crate::recorder::Recorder;
use crate::report::{CounterSummary, Report};
use crate::scenario::Scenario;
use crate::stats::Stats;

const SCENARIO: &str = r#"{ "name": "kite", "measure": { "kind": "duration", "seconds": 1.0 },
    "gates": [{ "gate": "max_frame_ms", "ms": 33.0 }],
    "budgets": { "tall": "budget.tall.json" } }"#;
const TALL: &str = r#"{ "source": "made up", "gates": [
    { "gate": "max_sum", "line": "Clouds", "counters": ["cloud/a", "cloud/b"], "stat": "median", "max": 1.0 }] }"#;

fn counter(ms: f64) -> CounterSummary {
    CounterSummary { unit: "ms".into(), kind: CounterKind::Gauge, total: None, last: Some(ms), per_frame: Stats::from_samples(&[ms, ms, ms]) }
}

#[test]
fn a_level_adds_the_gates_of_its_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("kite.json");
    std::fs::write(&path, SCENARIO).unwrap();
    let error = Scenario::load(&path).unwrap_err().to_string();
    assert!(error.contains("budget.tall.json"), "a missing file is an error, never a run without its gates: {error}");

    std::fs::write(dir.path().join("budget.tall.json"), TALL).unwrap();
    let kite = Scenario::load(&path).unwrap();
    assert_eq!(kite.gates_at(None).len(), 1);
    assert_eq!(kite.gates_at(Some("custom")).len(), 1);
    let tall = kite.gates_at(Some("tall"));
    assert!(matches!(&tall[..], [Gate::MaxFrameMs { .. }, Gate::MaxSum { line, .. }] if line == "Clouds"), "{tall:?}");
}

#[test]
fn a_line_is_the_sum_of_its_passes() {
    let gate = Gate::MaxSum { line: "Clouds".into(), counters: vec!["cloud/a".into(), "cloud/b".into()], stat: CounterStat::Median, max: 1.0 };
    let check = |of: &[(&str, f64)]| {
        let counters: BTreeMap<String, CounterSummary> = of.iter().map(|(n, ms)| ((*n).to_owned(), counter(*ms))).collect();
        gate.evaluate(&Recorder::new(), None, &counters)
    };
    let (over, under) = (check(&[("cloud/a", 0.6), ("cloud/b", 0.5)]), check(&[("cloud/a", 0.6), ("cloud/b", 0.3)]));
    assert!(!over.passed && under.passed, "{over:?} {under:?}");
    let off = check(&[("cloud/a", 0.6)]);
    assert!(off.passed && off.detail.contains("not reported: cloud/b"), "a pass that is off costs nothing, and is named: {}", off.detail);
    let blind = check(&[]);
    assert!(!blind.passed && blind.value.is_none(), "no timer at all is not a pass: {blind:?}");
    assert!(!Report::build("empty", &Recorder::new(), &[gate], 1.5, BTreeMap::new()).passed);
}
