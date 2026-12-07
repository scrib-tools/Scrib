use sf_records::{RecordFormat, apply_record_file};

use super::*;

const HABITS: Habits = Habits { gap_s: [5.0, 20.0], moment_share: 1.0, moment_delay_s: 1.0, taste: 0.8, pace: 0.1 };

fn table(rows: &str) -> (MannerismTable, Vec<DataIssue>) {
    let mut db = RecordDb::new();
    crate::data::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    let out = apply_record_file(&mut db, source, &format!("[{rows}]"), RecordFormat::Ron).unwrap();
    assert!(out.errors.is_empty(), "{:?}", out.errors);
    MannerismTable::from_db(&db)
}

fn row(id: &str, rest: &str) -> String {
    format!(r#"define(kind: "sf.interact.mannerism", id: "{id}", value: (clip: "life.{id}", channels: [pose, hand_l, hand_r], {rest})),"#)
}

fn street() -> Facts {
    Facts { outdoors: true, hour: 12.0, ..Facts::default() }
}

#[test]
fn a_row_fits_only_its_context() {
    let rain = RecordId::new("rain");
    let yawn = When { hours: Some([22.0, 5.0]), ..When::default() };
    let shiver = When { sky: Sky::Open, weather: vec![rain.clone()], ..When::default() };
    let brow = When { dry: true, hours: Some([11.0, 16.0]), ..When::default() };
    let warm = When { near: Some(NearData { landmark: "fire".into(), within_m: 1.5 }), ..When::default() };
    let stretch = When { after_work_s: Some(10.0), ..When::default() };
    let nod = When { glance_m: Some([3.0, 8.0]), ..When::default() };
    let wet = Facts { falling: vec![rain], ..street() };
    let fire = |m| Facts { near: vec![("lamp".into(), 0.5), ("fire".into(), m)], ..street() };
    let table = [
        (&yawn, Facts { hour: 23.0, ..street() }, true),
        (&yawn, Facts { hour: 4.9, ..street() }, true),
        (&yawn, Facts { hour: 5.0, ..street() }, false),
        (&shiver, wet.clone(), true),
        (&shiver, Facts { covered: true, ..wet.clone() }, false),
        (&shiver, Facts { outdoors: false, ..wet.clone() }, false),
        (&shiver, street(), false),
        (&brow, street(), true),
        (&brow, wet, false),
        (&warm, fire(1.4), true),
        (&warm, fire(1.6), false),
        (&stretch, street(), false),
        (&stretch, Facts { since_work_s: Some(9.0), ..street() }, true),
        (&stretch, Facts { since_work_s: Some(11.0), ..street() }, false),
        (&nod, Facts { glance_m: Some(5.0), ..street() }, true),
        (&nod, Facts { glance_m: Some(2.0), ..street() }, false),
        (&nod, street(), false),
    ];
    for (i, (when, facts, want)) in table.into_iter().enumerate() {
        assert_eq!(when.fits(&facts), want, "{i}: {when:?} in {facts:?}");
    }
}

#[test]
fn a_bad_row_is_skipped_with_its_field() {
    let rows = [
        r#"define(kind: "sf.interact.mannerism", id: "a", value: (channels: [pose])),"#.to_owned(),
        r#"define(kind: "sf.interact.mannerism", id: "b", value: (clip: "x", channels: [hand_l])),"#.to_owned(),
        row("c", "weight: 0.0"),
        row("d", "when: (hours: Some((3.0, 30.0)))"),
        row("e", "when: (glance_m: Some((8.0, 3.0)))"),
        row("f", "when: (near: Some((landmark: \"\", within_m: 1.0)))"),
        row("good", "weight: 2.0"),
        r#"define(kind: "sf.interact.landmark", id: "Pit_Fire", value: (is: "fire")),"#.to_owned(),
    ];
    let (table, issues) = table(&rows.concat());
    let mut fields: Vec<(&str, &str)> = issues.iter().map(|i| (i.record.as_str(), i.field.as_str())).collect();
    fields.sort_unstable();
    assert_eq!(fields, [("a", "clip"), ("b", "channels"), ("c", "weight"), ("d", "when.hours"), ("e", "when.glance_m"), ("f", "when.near")]);
    assert_eq!(table.rows().iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["good"]);
    assert_eq!(table.landmark(&RecordId::new("pit_fire")), Some("fire"));
}

/// The first `n` gestures of a person and when it makes them.
fn film(key: u128, at: u64, table: &MannerismTable, n: usize) -> Vec<(u64, String)> {
    let (mut p, mut out) = (Person::new(key, at), Vec::new());
    for tick in 0..100_000_u32 {
        let now = f64::from(tick) * 0.1;
        if p.due(now, &HABITS) {
            if let Some(m) = p.choose(table, &street(), |_| true, &HABITS) {
                out.push((u64::from(tick), m.clip.clone()));
            }
            p.rest(now, &HABITS);
        }
        if out.len() == n {
            break;
        }
    }
    out
}

#[test]
fn nobody_plays_the_same_film_and_nobody_repeats_a_gesture_at_once() {
    let (table, issues) = table(&["a", "b", "c", "d"].map(|i| row(i, "")).concat());
    assert!(issues.is_empty(), "{issues:?}");
    let films: Vec<_> = (1..=20).map(|key| film(key, 0, &table, 30)).collect();
    for (i, film) in films.iter().enumerate() {
        assert_eq!(film.len(), 30);
        assert!(film.windows(2).all(|w| w[0].1 != w[1].1), "person {i} repeats itself");
        assert!(!films[..i].contains(film), "person {i} plays another's film");
        assert!(film.windows(2).all(|w| (50..=201).contains(&(w[1].0 - w[0].0))), "a pause outside 5 to 20 s");
    }
    let clips = |f: &[(u64, String)]| f.iter().map(|(_, c)| c.clone()).collect::<Vec<_>>();
    assert!(films.iter().skip(1).all(|f| clips(f) != clips(&films[0])), "another order too, not only other times");
    assert_eq!(films[0], film(1, 0, &table, 30), "the same person at the same time");
    let later = film(1, 3_600_000, &table, 30);
    assert!(clips(&later) != clips(&films[0]) && later[0].0 != films[0][0].0, "an hour later it starts another film");
    let paces: Vec<f32> = (1..=20).map(|k| Person::new(k, 0).pace(&HABITS)).collect();
    let later = Person::new(1, 3_600_000);
    assert!((later.pace(&HABITS) - paces[0]).abs() < 1e-6, "its pace is its own");
    let taste = |p: &Person| table.rows().iter().map(|m| p.taste(m, &HABITS).to_bits()).collect::<Vec<_>>();
    assert_eq!(taste(&later), taste(&Person::new(1, 0)), "and its taste");
    assert!(paces.iter().all(|p| (0.9..=1.1).contains(p)) && paces.iter().any(|p| (p - paces[0]).abs() > 0.02), "{paces:?}");
}

#[test]
fn a_moment_is_answered_soon_by_its_own_gestures_only() {
    let (table, _) = table(&[row("plain", "weight: 100.0"), row("nod", "when: (glance_m: Some((3.0, 8.0)))")].concat());
    let seen = Facts { glance_m: Some(5.0), ..street() };
    let mut p = Person::new(7, 0);
    p.rest(0.0, &HABITS);
    p.moment(1.0, &HABITS);
    assert!(p.due(2.0, &HABITS), "within moment_delay_s");
    assert_eq!(p.choose(&table, &seen, |_| true, &HABITS).map(|m| m.id.as_str()), Some("nod"));
    p.rest(2.0, &HABITS);
    assert!(!p.due(6.0, &HABITS));
    assert_eq!(p.choose(&table, &seen, |_| true, &HABITS).map(|m| m.id.as_str()), Some("plain"), "without a moment, no nod");
    assert!(p.choose(&table, &seen, |m| m.id.as_str() != "plain", &HABITS).is_none(), "a body without the clip does something else");
    let never = Habits { moment_share: 0.0, ..HABITS };
    p.rest(10.0, &never);
    p.moment(10.0, &never);
    assert!(!p.due(14.0, &never), "a moment nobody answers");
}
