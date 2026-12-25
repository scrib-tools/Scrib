//! A mod's text file of values: the parser and the renderer (`place`), and a reload of the `Mod`
//! layer (`presets::reload_mod_values`).

use crate::place::{BadLine, parse, render, system_of, value_text};
use crate::presets::{RecordValue, Reloaded, TunableRecord, apply_mod_values, reload_mod_values};
use crate::{Lifetime, SetBy, Spec, Tunables, Unit, Value};

fn store() -> Tunables {
    let mut t = Tunables::default();
    for spec in [
        Spec::float("kite.pull_n", 3.0).float_range(0.0, 50.0).unit(Unit::Meters).help("How hard\nthe line pulls"),
        Spec::bool("kite.tail", true).lifetime(Lifetime::Restart),
        Spec::float2("kite.wind", [2.0, 8.5]),
        Spec::text("kite.label", "say \"hi\" \\ # now"),
        Spec::choice("host.kite.shape", &["delta", "box"], "delta"),
        Spec::int("spool.turns", 12),
    ] {
        t.register(spec).unwrap();
    }
    t
}

fn records(text: &str) -> Vec<(String, TunableRecord)> {
    parse(text)
        .lines
        .into_iter()
        .map(|l| (l.name, TunableRecord { value: l.value, source: l.reason, at: format!("tunables/a.toml:{}", l.line) }))
        .collect()
}

fn reload(t: &mut Tunables, text: &str, broken: &[&str]) -> Reloaded {
    let records = records(text);
    reload_mod_values(t, records.iter().map(|(n, r)| (n.as_str(), r, "a")), broken)
}

#[test]
fn every_kind_of_value_reads() {
    let place = parse(
        "# a note\n\nKite.Pull_n = 4.5   # tighter = better\nkite.tail=false\n a.b = 1_000 \nkite.wind = [ 1, 2.5, ]# gusts\n\
         kite.label = \"a # \\\"b\\\"\" # why\nkite.path = 'c:\\d'\n",
    );
    assert_eq!(place.bad, []);
    let got: Vec<_> = place.lines.iter().map(|l| (l.line, l.name.as_str(), l.value.clone(), l.reason.as_str())).collect();
    let text = |s: &str| RecordValue::Text(s.to_owned());
    assert_eq!(
        got,
        [
            (3, "kite.pull_n", RecordValue::Float(4.5), "tighter = better"),
            (4, "kite.tail", RecordValue::Bool(false), ""),
            (5, "a.b", RecordValue::Int(1000), ""),
            (6, "kite.wind", text("1,2.5"), "gusts"),
            (7, "kite.label", text("a # \"b\""), "why"),
            (8, "kite.path", text("c:\\d"), ""),
        ]
    );
}

#[test]
fn a_bad_line_is_named_and_the_rest_apply() {
    let place = parse("kite.pull_n = 4\nkite.tail\nkite tail = true\nkite.tail = maybe\nkite.wind = [1, x]\nkite.label = \"open\nkite.pull_n = 5 6\nkite.pull_n = inf\nkite.wind =\nspool.turns = 7\n");
    let lines: Vec<u32> = place.bad.iter().map(|b| b.line).collect();
    assert_eq!(lines, [2, 3, 4, 5, 6, 7, 8, 9], "{:#?}", place.bad);
    assert!(place.bad[2].message.contains("kite.tail") && place.bad[2].message.contains("maybe"), "{:?}", place.bad[2]);
    let names: Vec<&str> = place.lines.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["kite.pull_n", "spool.turns"]);

    // A name below a section would mean another tunable: nothing below it applies.
    let place = parse("kite.tail = true\n[kite]\npull_n = 5\nspool.turns = 7\n");
    assert_eq!(place.lines.len(), 1);
    assert!(matches!(&place.bad[..], [BadLine { line: 2, .. }]), "{:?}", place.bad);
}

#[test]
fn values_read_back_as_written() {
    let t = store();
    for (_, var) in t.iter() {
        let place = parse(&format!("{} = {}", var.name(), value_text(var.default())));
        let read = var.kind().parse(&place.lines[0].value.text());
        assert_eq!(read.as_ref(), Ok(var.default()), "{}", var.name());
    }
}

#[test]
fn systems_and_namespaces() {
    assert_eq!(system_of("kite.pull_n", &["host"]), "kite");
    assert_eq!(system_of("host.kite.shape", &["host"]), "host.kite");
    assert_eq!(system_of("host.kite.shape", &[]), "host");
    assert_eq!(system_of("lone", &["host"]), "lone");
}

#[test]
fn a_file_renders_its_system_and_nothing_applies_until_uncommented() {
    let t = store();
    let text = render(&t, "kite", &["host"], "");
    assert!(text.contains("\n## float 0..=50 m, default 3.0: How hard the line pulls\n#kite.pull_n = 3.0\n"), "{text}");
    assert!(!text.contains("spool.") && !text.contains("shape"), "one system: {text}");
    assert_eq!(parse(&text), crate::place::Place::default());
    assert_eq!(render(&t, "kite", &["host"], &text), text, "stable");

    let uncommented = text.replace("#kite.", "kite.");
    let place = parse(&uncommented);
    assert_eq!((place.lines.len(), place.bad.len()), (4, 0), "{uncommented}");
}

#[test]
fn a_persons_lines_survive_word_for_word() {
    let mut t = store();
    let mine = "# my kite  \nkite.pull_n   = 4.25 # tuned on the beach\n\n#kite.tail = true\n# kite.tail = false\n\
                #kite.gone = 3\n\nkite.wind = oops\nother.thing = 1\n#kite.label = \"x\" # try later\n";
    let text = render(&t, "kite", &["host"], mine);
    let kept: Vec<&str> = text.lines().filter(|l| !l.starts_with("##") && !l.is_empty()).collect();
    assert_eq!(
        kept,
        [
            "# my kite  ",
            "kite.pull_n   = 4.25 # tuned on the beach",
            "#kite.tail = true",
            "# kite.tail = false",
            "kite.wind = oops",
            "other.thing = 1",
            "#kite.label = \"x\" # try later",
            "#kite.label = \"say \\\"hi\\\" \\\\ # now\"",
        ],
        "in place, a gone tunable's comment dropped, a missing one added: {text}"
    );
    assert_eq!(render(&t, "kite", &["host"], &text), text, "stable");
    // An untouched line follows the value below it, a person's never moves.
    let tail = t.id("kite.tail").unwrap();
    t.set_by(tail, Value::Bool(false), SetBy::Mod).unwrap();
    let again = render(&t, "kite", &["host"], &text);
    assert_eq!(again, text.replace("#kite.tail = true", "#kite.tail = false"));
    let windows = render(&t, "kite", &["host"], &text.replace('\n', "\r\n"));
    assert_eq!(windows, again.replace('\n', "\r\n"), "line ends kept");
}

#[test]
fn a_reload_sets_what_is_new_and_clears_only_what_a_record_wrote() {
    let mut t = store();
    let id = |t: &Tunables, name: &str| t.id(name).unwrap();
    let (pull, tail, turns) = (id(&t, "kite.pull_n"), id(&t, "kite.tail"), id(&t, "spool.turns"));
    // Other code's values on the same layer: one with a note, one without.
    t.set_noted(turns, Value::Int(20), SetBy::Mod, Some("from the old spool".into())).unwrap();
    let shape = id(&t, "host.kite.shape");
    t.set_by(shape, Value::Str("box".into()), SetBy::Mod).unwrap();
    let start = records("kite.pull_n = 4\nkite.tail = false");
    assert_eq!(apply_mod_values(&mut t, start.iter().map(|(n, r)| (n.as_str(), r, "a"))), Vec::<String>::new());

    let done = reload(&mut t, "kite.pull_n = 5.5\nkite.tail = false", &[]);
    assert_eq!(done.lines(&t), ["kite.pull_n = 5.5 (was 4)"], "only what changed is said");
    let done = reload(&mut t, "kite.pull_n = 5.5\nkite.tail = true", &[]);
    assert_eq!(done.lines(&t), ["kite.tail = on (was off); applies on restart"]);

    // Refused: said with its line, and the last good value stays.
    let done = reload(&mut t, "\nkite.pull_n = 900\nkite.nope = 1", &[]);
    assert_eq!(t.get(pull), &Value::Float(5.5));
    assert!(done.refused[0].starts_with("tunables/a.toml:2: ") && done.refused[0].contains("0..=50"), "{:?}", done.refused);
    assert!(done.refused[1].starts_with("tunables/a.toml:3: ") && done.refused[1].contains("no such tunable"), "{:?}", done.refused);

    // The mod has a file that can't be read: its values stay. Else a removed line uncovers the default.
    reload(&mut t, "", &["a"]);
    assert_eq!(t.get(pull), &Value::Float(5.5));
    let done = reload(&mut t, "", &["b"]);
    assert_eq!((t.get(pull), t.var(pull).set_by()), (&Value::Float(3.0), SetBy::Default));
    assert_eq!(done.lines(&t), ["kite.pull_n = 3 (was 5.5)"]);
    assert_eq!((t.get(tail), t.get(turns), t.get(shape)), (&Value::Bool(true), &Value::Int(20), &Value::Str("box".into())));

    // Under a stronger layer the edit shows nothing, and the log says so, once.
    t.set_by(pull, Value::Float(1.0), SetBy::Preset).unwrap();
    let done = reload(&mut t, "kite.pull_n = 7", &[]);
    assert_eq!(done.lines(&t), ["kite.pull_n = 7 has no effect: the preset sets it to 1"]);
    assert_eq!(reload(&mut t, "kite.pull_n = 7", &[]), Reloaded::default());
}

/// A record names a tunable its plugin registers later: the plugin reads the record's value in its next line. What
/// is still not in effect is told, with its line.
#[test]
fn a_record_waits_for_its_tunable() {
    let mut t = Tunables::default();
    let start = records("kite.pull_n = 4\nkite.turns = 900\nkite.nope = 1");
    apply_mod_values(&mut t, start.iter().map(|(n, r)| (n.as_str(), r, "a")));
    let pull = t.register(Spec::float("kite.pull_n", 3.0).float_range(0.0, 50.0)).unwrap();
    assert_eq!((t.get(pull), t.var(pull).set_by()), (&Value::Float(4.0), SetBy::Mod));
    let turns = t.register(Spec::int("kite.turns", 8).int_range(0, 99)).unwrap();
    assert_eq!(t.get(turns), &Value::Int(8));
    let why: Vec<_> = t.refused_records().collect();
    assert_eq!(why.len(), 2, "{why:?}");
    assert!(why[0].starts_with("tunables/a.toml:3: ") && why[0].contains("no such tunable"), "{why:?}");
    assert!(why[1].starts_with("tunables/a.toml:2: ") && why[1].contains("0..=99"), "{why:?}");

    // A reload replaces what waits, but for a mod with a file that can't be read.
    reload(&mut t, "", &["a"]);
    assert_eq!(t.refused_records().count(), 2);
    reload(&mut t, "kite.late = 5", &[]);
    assert_eq!(t.refused_records().count(), 1);
    let late = t.register(Spec::int("kite.late", 1)).unwrap();
    assert_eq!((t.get(late), t.refused_records().count()), (&Value::Int(5), 0));
}

/// What the content says stands under a mod's line, whichever is written first, and comes back when the line goes.
#[test]
fn a_removed_line_uncovers_the_contents_value() {
    let mut t = store();
    let pull = t.id("kite.pull_n").unwrap();
    let content = |t: &mut Tunables, v: f64| t.set_noted(pull, Value::Float(v), SetBy::Content, Some("from the kite's card".into())).unwrap();
    content(&mut t, 8.0);
    assert_eq!((t.get(pull), t.var(pull).set_by()), (&Value::Float(8.0), SetBy::Content));
    reload(&mut t, "kite.pull_n = 5", &[]);
    assert_eq!(t.get(pull), &Value::Float(5.0));
    content(&mut t, 9.0);
    assert_eq!((t.get(pull), t.var(pull).set_by()), (&Value::Float(5.0), SetBy::Mod), "written after the line");
    let done = reload(&mut t, "", &[]);
    assert_eq!(done.lines(&t), ["kite.pull_n = 9 (was 5)"]);
    t.set_by(pull, Value::Float(1.0), SetBy::Preset).unwrap();
    assert_eq!(t.get(pull), &Value::Float(1.0), "a preset ranks above both");
}

/// A value a bake uses is there to read. An older file's line for it goes; a person's stays, word for word.
#[test]
fn a_baked_value_is_help_only() {
    let mut t = store();
    let spec = Spec::float("kite.sail_m", 1.5).float_range(0.0, 9.0).unit(Unit::Meters).help("Its width").lifetime(Lifetime::Bake);
    let sail = t.register(spec).unwrap();
    let older = "## float 0..=9 m, default 1.5: Its width\n#kite.sail_m = 1.5\n\n# my note\n";
    let text = render(&t, "kite", &["host"], older);
    assert!(text.contains("\n## float 0..=9 m, default 1.5: Its width\n## kite.sail_m = 1.5  # baked: "), "{text}");
    assert!(!text.contains("\n#kite.sail_m") && text.contains("\n# my note\n"), "{text}");
    assert_eq!(text.matches("kite.sail_m").count(), 1);
    assert!(parse(&text).lines.is_empty());
    assert_eq!(render(&t, "kite", &["host"], &text), text, "stable");
    t.set_by(sail, Value::Float(2.5), SetBy::Mod).unwrap();
    let again = render(&t, "kite", &["host"], &text);
    assert_eq!(again, text.replace("kite.sail_m = 1.5", "kite.sail_m = 2.5"), "another mod's value");

    let mine = format!("{again}\nkite.sail_m  = 4.0 # wider\n");
    let kept = render(&t, "kite", &["host"], &mine);
    assert!(kept.contains("## kite.sail_m = 2.5  # baked: ") && kept.contains("\nkite.sail_m  = 4.0 # wider\n"), "{kept}");
    assert_eq!(kept.matches("kite.sail_m").count(), 2, "{kept}");
    assert_eq!(render(&t, "kite", &["host"], &kept), kept, "stable");
}
