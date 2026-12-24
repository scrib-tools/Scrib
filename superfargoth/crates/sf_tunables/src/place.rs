//! Tunables as a person's text file: `tunables/<anything>.toml` in a mod (spec "A text file per
//! system").
//!
//! One line per value, the whole name on it, and the reason behind a `#`:
//!
//! ```toml
//! shadow.lamp.fade_m = [35, 45]  # covers the street without pop-in
//! ```
//!
//! - [`parse`] reads line by line, so one bad line is reported with its number and every other line
//!   applies. What it accepts is TOML (dotted keys; bools, numbers, one-line text, arrays of
//!   numbers); `[sections]` are not read, so a line means the same wherever it stands.
//! - [`render`] writes the file of one system from the registered tunables: a help line (`##`) and
//!   the value in effect behind a `#`, for the person to uncomment. Written again over an edited
//!   file it refreshes those lines and keeps every other line, word for word and in place. A value that a
//!   bake uses ([`Lifetime::Bake`]) is shown as help only: no bake reads the person's file.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::presets::RecordValue;
use crate::{Lifetime, Tunable, Tunables, Unit, Value, check_name};

/// One value a file sets.
#[derive(Clone, Debug, PartialEq)]
pub struct PlaceLine {
    /// The tunable's name, lowercase; whether it exists is known where it applies.
    pub name: String,
    pub value: RecordValue,
    /// The text behind the `#` (empty: none given).
    pub reason: String,
    /// 1-based.
    pub line: u32,
}

/// A line that was skipped, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadLine {
    /// 1-based.
    pub line: u32,
    pub message: String,
}

/// What [`parse`] read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// In file order; a name set twice is here twice (the later one wins where they apply).
    pub lines: Vec<PlaceLine>,
    pub bad: Vec<BadLine>,
}

/// Reads a tunables file (module docs). Never fails as a whole.
pub fn parse(text: &str) -> Place {
    let mut place = Place::default();
    for (line, text) in (1..).zip(text.lines()) {
        let text = text.trim();
        if text.starts_with('[') {
            // Below it a name would mean another tunable than it says.
            let message = "sections are not read: write the whole name on every line (this line and all below it are skipped)";
            place.bad.push(BadLine { line, message: message.to_owned() });
            break;
        }
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        match parse_line(text) {
            Ok((name, value, reason)) => place.lines.push(PlaceLine { name, value, reason, line }),
            Err(message) => place.bad.push(BadLine { line, message }),
        }
    }
    place
}

fn parse_line(text: &str) -> Result<(String, RecordValue, String), String> {
    let (name, rest) = text.split_once('=').ok_or("expected `name = value`")?;
    let name = check_name(name.trim()).map_err(|e| e.to_string())?;
    let (value, rest) = parse_value(rest.trim_start()).map_err(|e| format!("{name}: {e}"))?;
    let rest = rest.trim();
    let reason = match rest.strip_prefix('#') {
        Some(reason) => reason.trim().to_owned(),
        None if rest.is_empty() => String::new(),
        None => return Err(format!("{name}: unexpected {rest:?} after the value (a reason starts with #)")),
    };
    Ok((name, value, reason))
}

/// The value `text` starts with, and what follows it.
fn parse_value(text: &str) -> Result<(RecordValue, &str), String> {
    if let Some(inner) = text.strip_prefix('"') {
        return quoted(inner).map(|(s, rest)| (RecordValue::Text(s), rest));
    }
    if let Some(inner) = text.strip_prefix('\'') {
        let (s, rest) = inner.split_once('\'').ok_or(NO_END_QUOTE)?;
        return Ok((RecordValue::Text(s.to_owned()), rest));
    }
    if let Some(inner) = text.strip_prefix('[') {
        let (items, rest) = inner.split_once(']').ok_or("the list has no closing ] on this line")?;
        let items = items.trim();
        let items = items.strip_suffix(',').unwrap_or(items);
        let numbers: Result<Vec<String>, String> = items
            .split(',')
            .map(|item| number(item.trim()).map(|n| n.text()).ok_or(format!("a list holds numbers, got {:?}", item.trim())))
            .collect();
        // Pairs and triples are text in a record, as in the console.
        return Ok((RecordValue::Text(numbers?.join(",")), rest));
    }
    let (word, rest) = text.split_at(text.find('#').unwrap_or(text.len()));
    let value = match word.trim() {
        "" => return Err("no value after the =".to_owned()),
        "true" => RecordValue::Bool(true),
        "false" => RecordValue::Bool(false),
        word => number(word).ok_or_else(|| format!("{word:?} is not a number, true or false (text goes in quotes)"))?,
    };
    Ok((value, rest))
}

const NO_END_QUOTE: &str = "the text has no closing quote on this line";

/// Text up to its closing `"`, unescaped, and what follows.
fn quoted(inner: &str) -> Result<(String, &str), String> {
    let mut out = String::new();
    let mut chars = inner.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return Ok((out, &inner[at + 1..])),
            '\\' => out.push(match chars.next().map(|(_, c)| c) {
                Some(c @ ('"' | '\\')) => c,
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some(c) => return Err(format!("unknown escape \\{c} (use '...' for text with backslashes)")),
                None => break,
            }),
            c => out.push(c),
        }
    }
    Err(NO_END_QUOTE.to_owned())
}

/// A finite number, `_` between digits allowed.
fn number(word: &str) -> Option<RecordValue> {
    let word = word.replace('_', "");
    // Rust also reads `inf`, `nan`, `infinity`.
    if !word.starts_with(|c: char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.')) {
        return None;
    }
    if let Ok(i) = word.parse() {
        return Some(RecordValue::Int(i));
    }
    word.parse().ok().filter(|x: &f64| x.is_finite()).map(RecordValue::Float)
}

/// `value` as a file spells it; [`parse`] reads it back.
pub fn value_text(value: &Value) -> String {
    match value {
        Value::Bool(b) => b.to_string(),
        Value::Int(i) => i.to_string(),
        // `{:?}` keeps the point: `3.0`.
        Value::Float(x) => format!("{x:?}"),
        Value::Str(s) => {
            let mut out = String::from("\"");
            for c in s.chars() {
                match c {
                    '"' | '\\' => out.extend(['\\', c]),
                    '\n' => out.push_str("\\n"),
                    '\t' => out.push_str("\\t"),
                    '\r' => out.push_str("\\r"),
                    c => out.push(c),
                }
            }
            out + "\""
        }
        Value::Float2(v) => format!("{v:?}"),
        Value::Float3(v) => format!("{v:?}"),
    }
}

/// The system a tunable's file is named after: the first part of its name, or the first two when
/// the first is one of the host's `namespaces` (`game.ai.sight_m` with `game`: `game.ai`).
pub fn system_of<'a>(name: &'a str, namespaces: &[&str]) -> &'a str {
    let mut dots = name.match_indices('.').map(|(at, _)| at);
    let first = dots.next().map_or(name, |at| &name[..at]);
    if !namespaces.contains(&first) {
        return first;
    }
    dots.next().map_or(name, |at| &name[..at])
}

/// The file of `system` ([`system_of`]), over what it holds now (`existing`, empty for a new file).
///
/// Written by this function, and refreshed each time: lines starting with `##`, and `#name = value`
/// lines without a space or a reason. Everything else is the person's and stays as it is. A tunable
/// the file doesn't have yet is added at the end, by name; one that is gone loses its help and its
/// commented value, not a line the person wrote.
pub fn render(store: &Tunables, system: &str, namespaces: &[&str], existing: &str) -> String {
    let mut left: Vec<&Tunable> =
        store.iter().map(|(_, t)| t).filter(|t| system_of(t.name(), namespaces) == system).collect();
    left.sort_by(|a, b| a.name().cmp(b.name()));
    // Named by a line of the person's, readable or not: no commented copy beside it.
    let theirs: BTreeSet<String> = existing.lines().filter_map(set_name).collect();

    let mut out = vec![format!("## {system}: remove the # before a name to set its value; say why behind a # at the end of the line.")];
    let mut take = |name: &str| left.iter().position(|t| t.name() == name).map(|at| left.remove(at));
    let mut dropped = false;
    for line in existing.lines() {
        let was_dropped = std::mem::take(&mut dropped);
        let written = commented_name(line).or_else(|| baked_name(line));
        if written.is_none() && line.starts_with("##") {
            continue;
        }
        if let Some(name) = written {
            match (!theirs.contains(&name)).then(|| take(&name)).flatten() {
                Some(t) => push_untouched(&mut out, t),
                None => dropped = true,
            }
            continue;
        }
        if was_dropped && line.is_empty() {
            continue; // the gap that stood behind the dropped entry
        }
        if let Some(t) = set_name(line).and_then(|name| take(&name)) {
            out.push(help_line(t));
            out.extend(baked_line(t));
        }
        out.push(line.to_owned());
    }
    for t in left {
        if out.last().is_some_and(|l| !l.is_empty()) {
            out.push(String::new());
        }
        push_untouched(&mut out, t);
    }
    let end = if existing.contains("\r\n") { "\r\n" } else { "\n" };
    out.iter().fold(String::new(), |text, line| text + line + end)
}

fn push_untouched(out: &mut Vec<String>, t: &Tunable) {
    out.push(help_line(t));
    out.push(baked_line(t).unwrap_or_else(|| format!("#{} = {}", t.name(), value_text(t.value()))));
}

/// What the reason of a [`baked_line`] starts with.
const BAKED: &str = "baked:";

/// The value of a tunable a bake uses: to read, not to uncomment.
fn baked_line(t: &Tunable) -> Option<String> {
    let line = || format!("## {} = {}  # {BAKED} a line here is not applied; set it in a mod of your own, then bake again", t.name(), value_text(t.value()));
    (t.meta().lifetime == Lifetime::Bake).then(line)
}

/// The name of a [`baked_line`].
fn baked_name(line: &str) -> Option<String> {
    let (name, _, reason) = parse_line(line.strip_prefix("## ")?).ok()?;
    reason.starts_with(BAKED).then_some(name)
}

/// `## float 0..=500 m, default 15.0: help`.
fn help_line(t: &Tunable) -> String {
    let mut line = format!("## {}", t.kind().describe());
    if t.meta().unit != Unit::None {
        let _ = write!(line, " {}", t.meta().unit.symbol());
    }
    let _ = write!(line, ", default {}", value_text(t.default()));
    if !t.help().is_empty() {
        let _ = write!(line, ": {}", t.help().split_whitespace().collect::<Vec<_>>().join(" "));
    }
    line
}

/// The name a line sets (`name = ...`), whether its value can be read or not.
fn set_name(line: &str) -> Option<String> {
    check_name(line.split_once('=')?.0.trim()).ok()
}

/// The name of a commented value as [`render`] writes it: `#name = value` and nothing behind it.
fn commented_name(line: &str) -> Option<String> {
    let line = line.strip_prefix('#')?;
    if !line.starts_with(|c: char| c.is_ascii_lowercase()) {
        return None;
    }
    let (name, _, reason) = parse_line(line).ok()?;
    reason.is_empty().then_some(name)
}
