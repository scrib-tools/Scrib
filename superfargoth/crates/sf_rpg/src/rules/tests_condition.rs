//! Conditions: criteria with all, any and not (condition.rs).

use sf_records::RecordId;

use super::{Condition, FactPath, FactTable, FactValue, NoResolver, Outside, RuleError, Sym, sym};

fn holds(text: &str, facts: &[(&str, FactValue)]) -> bool {
    let mut table = FactTable::default();
    let c = Condition::parse(text, &mut table, &NoResolver).unwrap();
    let facts: Vec<_> = facts.iter().filter_map(|(k, v)| Some((table.key(k)?, v.clone()))).collect();
    c.holds(&mut |key| facts.iter().find(|(k, _)| *k == key).map_or(FactValue::Missing, |(_, v)| v.clone()))
}

#[test]
fn and_or_not_and_parentheses() {
    let f = |hour: i64, rain: i64| [("world.hour", FactValue::Int(hour)), ("world.raining", FactValue::Int(rain))];
    let text = "world.hour >= 20 or world.hour < 6 and not world.raining = 1";
    // `and` binds tighter than `or`.
    assert!(holds(text, &f(21, 1)));
    assert!(holds(text, &f(3, 0)));
    assert!(!holds(text, &f(3, 1)));
    assert!(!holds(text, &f(12, 0)));
    let grouped = "(world.hour >= 20 or world.hour < 6) and not world.raining = 1";
    assert!(!holds(grouped, &f(21, 1)));
    assert!(holds(grouped, &f(21, 0)));
    assert!(holds("not not world.hour = 3", &f(3, 0)));
    // `is not` stays a criterion.
    assert!(holds("world.weather is not fog", &[("world.weather", FactValue::Id("sun".into()))]));
    assert!(holds("world.weather absent or world.weather is fog", &[]));
}

#[test]
fn a_list_is_all_and_says_which_text_fails() {
    let mut table = FactTable::default();
    let all = Condition::parse_all(&["world.hour > 1", "world.day > 2"], &mut table, &NoResolver).unwrap();
    let hour = table.key("world.hour").unwrap();
    assert!(!all.holds(&mut |k| FactValue::Int(if k == hour { 5 } else { 0 })));
    assert!(all.holds(&mut |_| FactValue::Int(5)));
    let mut keys = Vec::new();
    all.keys(&mut keys);
    assert_eq!(keys, [hour, table.key("world.day").unwrap()]);
    assert!(Condition::parse_all::<&str>(&[], &mut table, &NoResolver).unwrap().is_always());
    let (at, _) = Condition::parse_all(&["world.hour > 1", "world.hour >> 1"], &mut table, &NoResolver).unwrap_err();
    assert_eq!(at, 1);
}

#[test]
fn malformed_texts_are_refused() {
    for text in ["", "world.hour > 1 and", "(world.hour > 1", "world.hour > 1)", "not", "or world.hour > 1", "()"] {
        assert!(matches!(Condition::check(text), Err(RuleError::BadCondition(_))), "{text:?}");
    }
    assert!(matches!(Condition::check("world.hour >== 1"), Err(RuleError::BadCriterion(_))));
    // Grammar only: any namespace passes the check, the real table refuses an unknown one.
    assert!(Condition::check("someone.mood > 1").is_ok());
    let err = Condition::parse("someone.mood > 1", &mut FactTable::default(), &NoResolver).unwrap_err();
    assert!(matches!(err, RuleError::Key(_)), "{err:?}");
}

/// The world outside answers its own three facts and leaves the others to the host.
#[test]
fn the_world_outside_answers_weather_rain_and_night() {
    let path = |head: Sym, arg: Option<&str>| FactPath { head, arg: arg.map(RecordId::new), tail: None };
    let now = Outside { weather: Some(RecordId::new("zq/squall")), raining: true, night: false };
    assert_eq!(now.fact(&path(sym::WEATHER, None)), Some(FactValue::Id(RecordId::new("zq/squall"))));
    assert_eq!(now.fact(&path(sym::RAINING, None)), Some(FactValue::Int(1)));
    assert_eq!(now.fact(&path(sym::NIGHT, None)), Some(FactValue::Int(0)));
    assert_eq!(now.fact(&path(sym::HOUR, None)), None);
    assert_eq!(now.fact(&path(sym::WEATHER, Some("elsewhere"))), None);
    assert_eq!(Outside::default().fact(&path(sym::WEATHER, None)), Some(FactValue::Missing), "a game without weather");
}
