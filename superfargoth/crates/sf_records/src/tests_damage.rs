//! Broken record files (`sf_damage`): an error with its line, and what the file says rightly still counts.

use serde::{Deserialize, Serialize};
use sf_damage::Broken;

use crate::{RecordDb, RecordFormat, apply_record_file};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Lamp {
    name: String,
    radius: f32,
    count: u32,
    color: Option<[f32; 3]>,
    tags: Vec<String>,
    inner: Option<Box<Lamp>>,
}

const RON: &str = r#"// lamps
[
    define(kind: "x.lamp", id: "tall", value: (name: "Tall", radius: 5.0, count: 3, color: (1.0, 0.5, 0.25), tags: ["a", "b"], inner: (name: "In"))),
    copy(kind: "x.lamp", id: "wide", from: "tall"),
    patch(kind: "x.lamp", id: "wide", set: {"radius": 9.0, "inner.count": 4}, append: {"tags": ["c"]}),
    delete(kind: "x.lamp", id: "tall"),
]
"#;

const TOML: &str = r#"[[define]]
kind = "x.lamp"
id = "tall"
value = { name = "Tall", radius = 5.0, count = 3, color = [1.0, 0.5, 0.25], tags = ["a", "b"] }

[[copy]]
kind = "x.lamp"
id = "wide"
from = "tall"

[[patch]]
kind = "x.lamp"
id = "wide"
set = { radius = 9.0 }
append = { tags = ["c"] }
"#;

fn read(bytes: &[u8], format: RecordFormat) -> Result<(), String> {
    let text = std::str::from_utf8(bytes).map_err(|e| e.to_string())?;
    let mut db = RecordDb::new();
    db.register_serde::<Lamp>("x.lamp").unwrap();
    let source = db.add_source("x", &[]);
    let done = apply_record_file(&mut db, source, text, format).map_err(|e| e.to_string())?;
    drop(db.conflict_report());
    done.errors.first().map_or(Ok(()), |e| Err(e.to_string()))
}

fn run(cases: u64, seed: u64) {
    Broken::new("sf_records: ron").seed(seed).cases(cases).text(RON, |b| read(b, RecordFormat::Ron));
    Broken::new("sf_records: toml").seed(seed).cases(cases).text(TOML, |b| read(b, RecordFormat::Toml));
}

#[test]
fn a_broken_file_is_an_error() {
    run(1500, 1);
}

#[test]
#[ignore = "measurement: the long run over broken record files, minutes"]
fn long_run() {
    run(100_000, 2);
}
