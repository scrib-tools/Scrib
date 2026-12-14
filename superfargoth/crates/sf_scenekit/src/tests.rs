use crate::*;

const FIXTURE: &str = r#"Kit(
  title: "Sparring lab",
  sections: [
    ( name: "Fighters", rows: [
      Choice( id: "armour", label: "Dummy armour", action: "dummy_armour", options: ["own", "bare", "heavy"], key: "Alt+1" ),
      Toggle( id: "knock", label: "Knockdown blow", action: "knockdown_arm", key: "alt+2" ),
      Slider( id: "poise", label: "Poise", tunable: "combat.poise.max", min: 0, max: 400, step: 10, unit: "pt" ),
      Button( id: "boss", label: "Mark boss bar", action: "boss_mark" ),
      Readout( id: "pool", label: "Dummy poise", action: "dummy_pool" ),
    ]),
    ( name: "Look", rows: [
      Ab( id: "ab", label: "Impostor depth", tunable: "far.depth_equal", a: ( value: "true", label: "new" ), b: ( value: "false", label: "stock" ) ),
    ]),
  ],
  checks: [ ( id: "CB-1r", look_for: "the hit reactions", questions: ["Does each hit play the reaction for its side?", "Do the townspeople get up?"] ) ],
)"#;

fn with_row(row: &str) -> String {
    format!("Kit( title: \"t\", sections: [ ( name: \"s\", rows: [ {row} ] ) ] )")
}

/// TK-2: the fixture parses with its sections, rows, quick keys and checks.
#[test]
fn the_fixture_parses() {
    let kit = Kit::parse(FIXTURE).expect("fixture");
    assert_eq!(kit.title, "Sparring lab");
    assert!(!kit.pause_world);
    assert_eq!(kit.sections.len(), 2);
    assert_eq!(kit.rows().count(), 6);
    let kinds: Vec<Kind> = kit.rows().map(Row::kind).collect();
    assert_eq!(kinds, [Kind::Choice, Kind::Toggle, Kind::Slider, Kind::Button, Kind::Readout, Kind::Ab]);
    assert_eq!(kit.row("poise").unwrap().bind(), Ok(Bind::Tunable("combat.poise.max")));
    assert_eq!(kit.row("boss").unwrap().bind(), Ok(Bind::Action("boss_mark")));
    let keys: Vec<(u8, &str)> = kit.quick_keys().iter().map(|(k, r)| (k.digit(), r.id())).collect();
    assert_eq!(keys, [(1, "armour"), (2, "knock")]);
    assert_eq!(kit.tunables().collect::<Vec<_>>(), ["combat.poise.max", "far.depth_equal"]);
    assert_eq!(kit.checks[0].questions.len(), 2);
    assert!(kit.check_bindings(|t| t.starts_with("combat.") || t.starts_with("far."), |_| true).is_ok());
}

/// TK-2: each broken kit fails with its named error.
#[test]
fn broken_kits_fail_with_a_named_error() {
    let dup = "Kit( title: \"t\", sections: [ ( name: \"s\", rows: [ Button( id: \"a\", label: \"A\", action: \"x\" ), Button( id: \"a\", label: \"B\", action: \"y\" ) ] ) ] )";
    assert_eq!(Kit::parse(dup), Err(KitError::DuplicateId("a".into())));

    let kit = Kit::parse(&with_row("Slider( id: \"p\", label: \"P\", tunable: \"no.such\", min: 0, max: 1, step: 0.1 )")).unwrap();
    assert_eq!(kit.check_bindings(|_| false, |_| true), Err(KitError::UnknownTunable { row: "p".into(), name: "no.such".into() }));
    let kit = Kit::parse(&with_row("Button( id: \"b\", label: \"B\", action: \"nope\" )")).unwrap();
    assert_eq!(kit.check_bindings(|_| true, |_| false), Err(KitError::UnknownAction { row: "b".into(), name: "nope".into() }));

    for key in ["J", "Ctrl+1", "Alt+0", "Alt+10", "Alt+J"] {
        let text = with_row(&format!("Button( id: \"b\", label: \"B\", action: \"x\", key: \"{key}\" )"));
        assert_eq!(Kit::parse(&text), Err(KitError::BadQuickKey { row: "b".into(), key: key.into() }), "{key}");
    }
    let two = with_row("Button( id: \"a\", label: \"A\", action: \"x\", key: \"Alt+3\" ), Button( id: \"b\", label: \"B\", action: \"y\", key: \"Alt+3\" )");
    assert_eq!(Kit::parse(&two), Err(KitError::DuplicateQuickKey { key: "Alt+3".into(), first: "a".into(), second: "b".into() }));

    let empty = "Kit( title: \"t\", sections: [ ( name: \"Nothing\", rows: [] ) ] )";
    assert_eq!(Kit::parse(empty), Err(KitError::EmptySection("Nothing".into())));

    assert_eq!(Kit::parse(&with_row("Toggle( id: \"t\", label: \"T\" )")), Err(KitError::Unbound("t".into())));
    assert_eq!(Kit::parse(&with_row("Toggle( id: \"t\", label: \"T\", tunable: \"a\", action: \"b\" )")), Err(KitError::TwoBindings("t".into())));
    assert_eq!(Kit::parse(&with_row("Slider( id: \"s\", label: \"S\", action: \"a\", min: 1, max: 1, step: 0.1 )")), Err(KitError::BadRange("s".into())));
    assert_eq!(Kit::parse(&with_row("Choice( id: \"c\", label: \"C\", action: \"a\", options: [\"one\"] )")), Err(KitError::NoOptions("c".into())));
    let five = "Kit( title: \"t\", checks: [ ( id: \"X-1\", questions: [\"a\", \"b\", \"c\", \"d\", \"e\"] ) ] )";
    assert_eq!(Kit::parse(five), Err(KitError::TooManyQuestions { check: "X-1".into(), count: 5 }));
    assert_eq!(Kit::parse("Kit( title: \"t\", checks: [ ( id: \"X-1\", questions: [] ) ] )"), Err(KitError::NoQuestions("X-1".into())));
    assert_eq!(Kit::parse("Kit( title: \" \" )"), Err(KitError::NoTitle));
    assert!(matches!(Kit::parse("Kit( title: \"t\", colour: 1 )"), Err(KitError::Parse(_))), "unknown fields are refused");
}

/// TK-2: confirmations and value text.
#[test]
fn values_and_confirmations_read_as_the_owner_sees_them() {
    assert_eq!(format_change("Poise", "120", "150"), "Poise: 120 -> 150");
    assert_eq!((decimals(1.0), decimals(10.0), decimals(0.1), decimals(0.05), decimals(0.01)), (0, 0, 1, 2, 2));
    assert!((snap(0.537, 0.0, 1.0, 0.05) - 0.55).abs() < 1e-9 && (snap(7.0, 0.0, 5.0, 1.0) - 5.0).abs() < 1e-9);
    let kit = Kit::parse(FIXTURE).unwrap();
    assert_eq!(kit.row("poise").unwrap().show(&KitValue::Float(120.0)), "120 pt");
    assert_eq!(kit.row("knock").unwrap().show(&KitValue::Bool(true)), "ON");
    assert_eq!(kit.row("armour").unwrap().show(&KitValue::Index(2)), "heavy");
    let ab = kit.row("ab").unwrap();
    assert_eq!((ab.show(&KitValue::Text("false".into())), ab.arm_of("true")), ("stock".to_owned(), Some(0)));
    assert_eq!(QuickKey::parse(" Alt + 7 ").map(QuickKey::label), Some("Alt+7".to_owned()));
    let chord = Chord::parse("ctrl+backspace").unwrap();
    assert_eq!((chord.ctrl, chord.alt, chord.key.as_str(), chord.label()), (true, false, "backspace", "Ctrl+Backspace".to_owned()));
    assert_eq!(Chord::parse("hyper+x"), None);
}

/// TK-5: the scene line stays one line and within the window's width with nine quick keys.
#[test]
fn the_scene_line_is_one_line_within_its_width() {
    let labels: Vec<String> = (1..=9).map(|i| format!("A long control label number {i}")).collect();
    let quick: Vec<(QuickKey, &str)> = labels.iter().enumerate().map(|(i, l)| (QuickKey::parse(&format!("Alt+{}", i + 1)).unwrap(), l.as_str())).collect();
    let full = scene_line("Sparring lab", "Ctrl+Backspace", &quick, Some("Poise: 120 -> 150"), 10_000);
    assert!(full.contains("Alt+9 A long control label number 9") && full.ends_with("Poise: 120 -> 150"), "{full}");
    // 1440p: 2560 px at 14 px text, 0.6 glyph ratio.
    let max = 304; // 2560 px / (14 px x 0.6)
    for width in [max, 120, 60] {
        let line = scene_line("Sparring\nlab", "Ctrl+Backspace", &quick, Some("a\nb"), width);
        assert!(!line.contains('\n') && line.chars().count() <= width, "{width}: {line}");
        assert!(line.starts_with("Sparring lab  |  Ctrl+Backspace: panel"), "{line}");
    }
    assert_eq!(scene_line("T", "Ctrl+Backspace", &[], None, 200), "T  |  Ctrl+Backspace: panel");
}

/// TK-11: an answer and a note become TOML tables appended to the file.
#[test]
fn answers_and_notes_append_as_toml_tables() {
    let v = Verdict { scene: "level-sparring".into(), check: "CB-1r".into(), question: "Does \"each\" hit react?".into(), answer: Answer::Yes, time: "1764590000".into() };
    let file = append_toml("", &v.to_toml());
    let file = append_toml(&file, &note_toml("level-sparring", "CB-1r", "left side\nslow", "1764590001"));
    assert!(file.starts_with("[[verdict]]\nscene = \"level-sparring\"\ncheck = \"CB-1r\"\nquestion = \"Does \\\"each\\\" hit react?\"\nanswer = \"yes\""), "{file}");
    assert!(file.contains("\n\n[[note]]\n") && file.contains("note = \"left side\\nslow\""), "{file}");
    assert_eq!(Answer::ALL.map(Answer::word), ["yes", "no", "skip"]);
}

#[test]
fn a_choice_may_take_its_options_from_the_scene() {
    let ok = with_row("Choice( id: \"c\", label: \"C\", action: \"a\", options_from: \"o\" )");
    let kit = Kit::parse(&ok).expect("a provided choice needs no listed options");
    assert!(kit.check_options(|o| o == "o").is_ok());
    assert!(kit.check_options(|_| false).is_err(), "an unregistered provider is reported");
}
