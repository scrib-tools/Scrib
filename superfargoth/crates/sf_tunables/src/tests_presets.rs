//! Presets as data (slice T5b): merge, book checks, apply, derived level and custom, requests.

use std::collections::BTreeMap;

use crate::presets::{
    self, CUSTOM, MergedPresets, PresetBook, PresetRecord, RecordValue, TunableRecord,
};
use crate::{AnyDef, Def, SetBy, Tunables, Value, def};

const LAMPS: Def<u32> = def!(count "t.lamps" = 4).range(0, 16);
const FADE: Def<[f32; 2]> = def!(float2 "t.fade_m" = [15.0, 25.0]).range([0.0, 0.0], [500.0, 500.0]);
const BIAS: Def<f32> = def!(float "t.bias" = 1.0).range(0.25, 4.0);
const WATER: Def<&str> = def!(choice "t.water" = "high").choices(&["low", "high"]);
const DEFS: &[&dyn AnyDef] = &[&LAMPS, &FADE, &BIAS, &WATER];

fn store() -> Tunables {
    let mut t = Tunables::default();
    t.register_all(DEFS).unwrap();
    t.register_all(presets::TUNABLES).unwrap();
    t
}

fn level(pairs: &[(&str, RecordValue)]) -> BTreeMap<String, RecordValue> {
    pairs.iter().map(|(k, v)| ((*k).to_owned(), v.clone())).collect()
}

fn record(driver: &str, levels: &[(&str, &[(&str, RecordValue)])]) -> PresetRecord {
    PresetRecord {
        driver: driver.to_owned(),
        source: "guess".to_owned(),
        levels: levels.iter().map(|(l, v)| ((*l).to_owned(), level(v))).collect(),
        ..PresetRecord::default()
    }
}

use RecordValue::{Float as F, Int as I, Text as T};

fn records() -> Vec<PresetRecord> {
    vec![
        record(
            "sf.graphics_preset",
            &[
                ("low", &[("sg.shadows", T("low".into())), ("sg.view_distance", T("low".into()))]),
                ("high", &[("sg.shadows", T("high".into())), ("sg.view_distance", T("high".into()))]),
            ],
        ),
        record("sg.shadows", &[("low", &[("t.lamps", I(0))]), ("high", &[("t.lamps", I(8))])]),
        record(
            "sg.view_distance",
            &[("low", &[("t.bias", F(0.75)), ("t.water", T("low".into()))]), ("high", &[("t.bias", I(1)), ("t.water", T("high".into()))])],
        ),
    ]
}

fn book(store: &Tunables, records: &[PresetRecord], caps: &[&str]) -> PresetBook {
    let merged = MergedPresets::merge(records.iter().map(|r| (r, "base")), caps);
    let (book, issues) = PresetBook::build(store, &merged);
    assert!(issues.is_empty(), "{issues:?}");
    book
}

#[test]
fn a_level_writes_its_members_at_the_preset_layer_and_the_drivers_follow() {
    let mut t = store();
    let book = book(&t, &records(), &[]);
    assert_eq!(book.drivers[0].name, "sf.graphics_preset", "overall first");
    let applied = book.apply(&mut t, "sf.graphics_preset", "low").unwrap();
    assert_eq!(applied.changed.len(), 3);
    book.sync(&mut t);
    let lamps = t.id("t.lamps").unwrap();
    assert_eq!((t.get(lamps), t.var(lamps).set_by()), (&Value::Int(0), SetBy::Preset));
    assert_eq!(t.var(lamps).note(SetBy::Preset), Some("sg.shadows low; guess"));
    for driver in ["sf.graphics_preset", "sg.shadows", "sg.view_distance"] {
        assert_eq!(t.text(t.id(driver).unwrap()), "low", "{driver}");
    }
    assert_eq!(t.text(t.id("sg.water").unwrap()), CUSTOM, "a driver without records reads custom (its default)");
}

#[test]
fn a_hand_change_reads_custom_and_a_reset_goes_back() {
    let mut t = store();
    let book = book(&t, &records(), &[]);
    book.apply(&mut t, "sf.graphics_preset", "high").unwrap();
    book.sync(&mut t);
    let lamps = t.id("t.lamps").unwrap();
    t.set_by(lamps, Value::Int(3), SetBy::Console).unwrap();
    book.sync(&mut t);
    assert_eq!(t.text(t.id("sg.shadows").unwrap()), CUSTOM);
    assert_eq!(t.text(t.id("sf.graphics_preset").unwrap()), CUSTOM, "custom climbs to the overall driver");
    assert_eq!(t.text(t.id("sg.view_distance").unwrap()), "high", "the other group keeps its level");
    // The level, applied again, sits under the console value: still custom.
    let applied = book.apply(&mut t, "sg.shadows", "high").unwrap();
    assert_eq!(applied.outranked, vec![(lamps, SetBy::Console)]);
    assert!(applied.summary(&t).contains("kept above the preset: t.lamps (console)"));
    t.clear(lamps, SetBy::Console);
    book.sync(&mut t);
    assert_eq!(t.text(t.id("sf.graphics_preset").unwrap()), "high", "back to the level");
}

#[test]
#[allow(clippy::float_cmp)] // exact: values set by hand
fn layers_mod_under_preset_under_console() {
    let mut t = store();
    let book = book(&t, &records(), &[]);
    let fade = TunableRecord { value: T("35,45".into()), source: "measured: x".into(), at: String::new() };
    let bias = TunableRecord { value: F(2.0), source: String::new(), at: String::new() };
    let refused = presets::apply_mod_values(&mut t, [("t.fade_m", &fade, "base"), ("t.bias", &bias, "base"), ("t.nope", &bias, "m2")]);
    assert_eq!(refused.len(), 1, "unknown name refused: {refused:?}");
    let (fade_id, bias_id) = (t.id("t.fade_m").unwrap(), t.id("t.bias").unwrap());
    assert_eq!((t.get(fade_id), t.var(fade_id).set_by()), (&Value::Float2([35.0, 45.0]), SetBy::Mod));
    assert_eq!(t.var(fade_id).note(SetBy::Mod), Some("mod base: measured: x"));
    book.apply(&mut t, "sg.view_distance", "low").unwrap();
    assert_eq!((t.float(bias_id), t.var(bias_id).set_by()), (0.75, SetBy::Preset), "preset over mod");
    t.set_by(bias_id, Value::Float(3.0), SetBy::Console).unwrap();
    assert_eq!(t.float(bias_id), 3.0, "console over preset");
    t.clear(bias_id, SetBy::Console);
    t.clear(bias_id, SetBy::Preset);
    assert_eq!(t.float(bias_id), 2.0, "mod under both");
}

#[test]
fn requests_apply_and_clear_their_layer() {
    let mut t = store();
    let book = book(&t, &records(), &[]);
    book.apply(&mut t, "sf.graphics_preset", "high").unwrap();
    book.sync(&mut t);
    let overall = t.id("sf.graphics_preset").unwrap();
    let shadows = t.id("sg.shadows").unwrap();
    t.set_text_by(overall, "low", SetBy::Console).unwrap();
    t.set_text_by(shadows, "high", SetBy::CommandLine).unwrap();
    let done = book.take_requests(&mut t);
    assert_eq!(done.iter().map(|(d, l, r)| (d.as_str(), l.as_str(), r.is_ok())).collect::<Vec<_>>(), [("sf.graphics_preset", "low", true), ("sg.shadows", "high", true)], "overall first");
    assert_eq!(t.var(overall).set_by(), SetBy::Preset, "the request's layer is consumed");
    assert_eq!(t.text(overall), CUSTOM, "low, but shadows high");
    assert_eq!(t.int(t.id("t.lamps").unwrap()), 8);
    assert!(book.requests(&t).is_empty());
    assert!(!book.out_of_sync(&t));
}

#[test]
fn a_later_record_wins_a_key_when_and_bad_entries_are_reported() {
    let mut t = store();
    let mut later = record("sg.shadows", &[("high", &[("t.lamps", I(12))])]);
    later.sources.insert("high".into(), [("t.lamps".to_owned(), "owner: 2026".to_owned())].into());
    let mut dlss_only = record("sg.shadows", &[("low", &[("t.lamps", I(1))])]);
    dlss_only.when = Some("dlss".into());
    let mut without = record("sg.shadows", &[("low", &[("t.lamps", I(2))])]);
    without.when = Some("!dlss".into());
    let all: Vec<PresetRecord> = records().into_iter().chain([later, dlss_only, without]).collect();
    let merged = MergedPresets::merge(all.iter().map(|r| (r, "m")), &[]);
    let flat = merged.flatten("sf.graphics_preset", "high");
    assert_eq!((flat["t.lamps"].value.clone(), flat["t.lamps"].source.as_str()), (I(12), "owner: 2026"));
    assert_eq!(merged.flatten("sg.shadows", "low")["t.lamps"].value, I(2), "!dlss without the capability");
    let with = MergedPresets::merge(all.iter().map(|r| (r, "m")), &["dlss"]);
    assert_eq!(with.flatten("sg.shadows", "low")["t.lamps"].value, I(1));
    let bad = [
        record("t.lamps", &[("low", &[("t.bias", F(1.0))])]),
        record("sg.water", &[("epic", &[("t.water", T("low".into()))]), ("low", &[("t.nope", I(1)), ("t.bias", F(9.0)), ("t.lamps", I(1))])]),
        record("sg.sky", &[("low", &[("t.lamps", I(1))])]),
    ];
    let merged = MergedPresets::merge(bad.iter().map(|r| (r, "m")), &[]);
    let (book, issues) = PresetBook::build(&t, &merged);
    assert_eq!(issues.len(), 5, "{issues:#?}");
    assert_eq!(book.driver("sg.water").unwrap().level("low").unwrap().values.len(), 1);
    assert_eq!(book.driver("sg.water").unwrap().next_level("low"), Some("low"), "one level wraps to itself");
    assert!(book.apply(&mut t, "sg.water", "ultra").is_err());
}

#[test]
fn identical_levels_show_the_one_asked_for() {
    let mut t = store();
    let same: &[(&str, RecordValue)] = &[("t.water", T("low".into()))];
    let records = [
        record("sf.graphics_preset", &[("extremely_low", &[("sg.water", T("extremely_low".into()))]), ("low", &[("sg.water", T("low".into()))])]),
        record("sg.water", &[("extremely_low", same), ("low", same)]),
    ];
    let book = book(&t, &records, &[]);
    book.apply(&mut t, "sf.graphics_preset", "low").unwrap();
    book.sync(&mut t);
    assert_eq!(t.text(t.id("sg.water").unwrap()), "low");
    assert_eq!(t.text(t.id("sf.graphics_preset").unwrap()), "low", "not custom: the group matches low's values");
    t.set_text_by(t.id("t.water").unwrap(), "high", SetBy::Console).unwrap();
    book.sync(&mut t);
    t.clear(t.id("t.water").unwrap(), SetBy::Console);
    book.sync(&mut t);
    assert_eq!(t.text(t.id("sf.graphics_preset").unwrap()), "extremely_low", "after custom: the first matching level");
}

/// A mod at a place in the load order.
fn at(order: u32) -> presets::Owner {
    presets::Owner { name: format!("mod{order}"), order: Some(order) }
}

fn value(v: RecordValue) -> TunableRecord {
    TunableRecord { value: v, source: String::new(), at: String::new() }
}

/// The book of [`records`], all of the mod at `base`, then `later` ones of their mods.
fn ordered(store: &Tunables, base: u32, later: &[(PresetRecord, u32)]) -> PresetBook {
    let base = records().into_iter().map(|r| (r, base));
    let all: Vec<(PresetRecord, presets::Owner)> = base.chain(later.iter().cloned()).map(|(r, o)| (r, at(o))).collect();
    let (book, issues) = PresetBook::build(store, &MergedPresets::merge(all.iter().map(|(r, o)| (r, o)), &[]));
    assert!(issues.is_empty(), "{issues:?}");
    book
}

/// `t.lamps`: its value and the layer in effect; the shadows group's level and the overall one.
fn lamps(t: &Tunables) -> (i64, SetBy, &str, &str) {
    let id = t.id("t.lamps").unwrap();
    (t.int(id), t.var(id).set_by(), t.text(t.id("sg.shadows").unwrap()), t.text(t.id("sf.graphics_preset").unwrap()))
}

#[test]
fn a_later_mods_value_stands_in_for_the_presets_at_every_level() {
    let mut t = store();
    let book = ordered(&t, 1, &[]);
    let go = |t: &mut Tunables, level: &str| {
        let applied = book.apply(t, "sf.graphics_preset", level).unwrap();
        book.sync(t);
        applied
    };
    let reload = |t: &mut Tunables, rows: &[(&str, TunableRecord, u32)]| {
        let done = presets::reload_mod_values(t, rows.iter().map(|(n, r, o)| (*n, r, at(*o))), &[]);
        book.sync(t);
        done.lines(t)
    };
    // The preset's own mod, and one before it: the preset wins, at the start and live.
    for order in [0, 1] {
        go(&mut t, "low");
        let lines = reload(&mut t, &[("t.lamps", value(I(5)), order)]);
        assert_eq!(lines, ["t.lamps = 5 has no effect: the preset sets it to 0"]);
        assert_eq!(lamps(&t), (0, SetBy::Preset, "low", "low"));
        go(&mut t, "high");
        assert_eq!(lamps(&t), (8, SetBy::Preset, "high", "high"));
        reload(&mut t, &[]);
    }
    // A later mod's, saved while High runs: live, and the level still reads High.
    assert_eq!(reload(&mut t, &[("t.lamps", value(I(5)), 2)]), ["t.lamps = 5 (was 8)"]);
    assert_eq!(lamps(&t), (5, SetBy::Mod, "high", "high"));
    // It stays when the player switches, and the switch says so.
    let applied = go(&mut t, "low");
    assert!(applied.summary(&t).contains("kept above the preset: t.lamps (mod)"), "{}", applied.summary(&t));
    assert_eq!(lamps(&t), (5, SetBy::Mod, "low", "low"));
    let id = t.id("t.lamps").unwrap();
    assert_eq!(t.var(id).layers().map(|(l, _)| l).collect::<Vec<_>>(), [SetBy::Default, SetBy::Preset, SetBy::Mod], "as they rank");
    assert!(t.var(id).above_preset());
    // The console is above both; then the group is the player's own.
    t.set_by(id, Value::Int(3), SetBy::Console).unwrap();
    book.sync(&mut t);
    assert_eq!(lamps(&t), (3, SetBy::Console, CUSTOM, CUSTOM));
    assert_eq!(reload(&mut t, &[("t.lamps", value(I(6)), 2)]), ["t.lamps = 6 has no effect: the console sets it to 3"]);
    t.clear(id, SetBy::Console);
    book.sync(&mut t);
    assert_eq!(lamps(&t), (6, SetBy::Mod, "low", "low"));
    // The line removed: what the level now shown writes.
    assert_eq!(reload(&mut t, &[]), ["t.lamps = 0 (was 6)"]);
    assert_eq!(lamps(&t), (0, SetBy::Preset, "low", "low"));
    assert!(!t.var(id).above_preset());
    // At a start the values are written before the level: the same.
    let mut start = store();
    presets::apply_mod_values(&mut start, [("t.lamps", &value(I(5)), at(2)), ("t.bias", &value(F(2.0)), at(1))]);
    book.apply(&mut start, "sf.graphics_preset", "high").unwrap();
    book.sync(&mut start);
    assert_eq!(lamps(&start), (5, SetBy::Mod, "high", "high"));
    assert_eq!(start.var(start.id("t.bias").unwrap()).set_by(), SetBy::Preset);
}

#[test]
fn a_later_mods_preset_wins_the_levels_it_writes() {
    let mut t = store();
    let book = ordered(&t, 0, &[(record("sg.shadows", &[("high", &[("t.lamps", I(12))])]), 2)]);
    presets::apply_mod_values(&mut t, [("t.lamps", &value(I(5)), at(1))]);
    for (level, want) in [("high", (12, SetBy::Preset)), ("low", (5, SetBy::Mod)), ("high", (12, SetBy::Preset))] {
        let applied = book.apply(&mut t, "sg.shadows", level).unwrap();
        book.sync(&mut t);
        let (value, by, shown, _) = lamps(&t);
        assert_eq!(((value, by), shown), (want, level));
        assert_eq!(applied.summary(&t).contains("kept above the preset"), by == SetBy::Mod, "{}", applied.summary(&t));
    }
}

/// A mod's value for a driver is no level: its members are what counts, and the driver shows them.
#[test]
fn a_mods_value_for_a_driver_changes_nothing() {
    let mut t = store();
    let book = ordered(&t, 0, &[]);
    book.apply(&mut t, "sf.graphics_preset", "high").unwrap();
    book.sync(&mut t);
    let done = presets::reload_mod_values(&mut t, [("sg.shadows", &value(T("low".into())), at(9))], &[]);
    assert_eq!(done.lines(&t), ["sg.shadows = low has no effect: the preset sets it to high"]);
    assert!(book.requests(&t).is_empty() && !book.out_of_sync(&t));
    assert_eq!(lamps(&t), (8, SetBy::Preset, "high", "high"));
}

/// When a later mod's value is all that told a group's levels apart, the group still finds its own back after custom.
#[test]
fn levels_a_mod_made_alike_are_told_apart_by_what_was_written() {
    let mut t = store();
    let book = ordered(&t, 0, &[]);
    presets::apply_mod_values(&mut t, [("t.lamps", &value(I(5)), at(1))]);
    book.apply(&mut t, "sg.shadows", "high").unwrap();
    let id = t.id("t.lamps").unwrap();
    t.set_by(id, Value::Int(3), SetBy::Console).unwrap();
    book.sync(&mut t);
    assert_eq!(lamps(&t).2, CUSTOM);
    t.clear(id, SetBy::Console);
    book.sync(&mut t);
    assert_eq!(lamps(&t).2, "high");
}

#[test]
fn an_edited_preset_record_writes_the_levels_in_use_again() {
    let mut t = store();
    let old = ordered(&t, 0, &[]);
    old.apply(&mut t, "sf.graphics_preset", "high").unwrap();
    old.apply(&mut t, "sg.view_distance", "low").unwrap();
    let bias = t.id("t.bias").unwrap();
    t.set_by(bias, Value::Float(3.0), SetBy::Console).unwrap();
    old.sync(&mut t);
    assert_eq!(t.text(t.id("sg.view_distance").unwrap()), CUSTOM);
    // Another value for the level in use, another for the group that reads custom, and a member gone.
    let mut edited = records();
    edited[1] = record("sg.shadows", &[("low", &[("t.lamps", I(1))]), ("high", &[("t.lamps", I(9))])]);
    edited[2] = record("sg.view_distance", &[("low", &[("t.bias", F(0.5))]), ("high", &[("t.bias", I(1))])]);
    let new = book(&t, &edited, &[]);
    let applied = new.replace(&mut t, &old);
    assert_eq!(lamps(&t), (9, SetBy::Preset, "high", CUSTOM));
    assert_eq!((t.float(bias), t.var(bias).layer(SetBy::Preset)), (3.0, Some(&Value::Float(0.5))), "set by hand: above the new value");
    let water = t.var(t.id("t.water").unwrap());
    assert_eq!((water.value(), water.set_by()), (&Value::Str("high".into()), SetBy::Default), "no preset has it now");
    assert_eq!(applied.changed, [t.id("t.water").unwrap(), t.id("t.lamps").unwrap()]);
    // The overall level sets another group level: the groups follow it.
    t.clear(bias, SetBy::Console);
    new.apply(&mut t, "sf.graphics_preset", "high").unwrap();
    new.sync(&mut t);
    edited[0] = record("sf.graphics_preset", &[("high", &[("sg.shadows", T("low".into())), ("sg.view_distance", T("high".into()))])]);
    book(&t, &edited, &[]).replace(&mut t, &new);
    assert_eq!(lamps(&t), (1, SetBy::Preset, "low", "high"));
}
