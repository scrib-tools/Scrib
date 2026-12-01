//! Value text, confirmations, the scene line and the open chord.

use crate::QuickKey;

/// A change's confirmation: `"Poise: 120 -> 150"` (toast and `[kit]` log line).
pub fn format_change(label: &str, old: &str, new: &str) -> String {
    format!("{label}: {old} -> {new}")
}

/// Decimals a step needs (1 -> 0, 0.1 -> 1, 0.05 -> 2), at most 6.
pub fn decimals(step: f64) -> usize {
    let mut s = step.abs();
    let mut d = 0;
    while d < 6 && (s - s.round()).abs() > 1e-6 * s.max(1.0) {
        s *= 10.0;
        d += 1;
    }
    d
}

/// A number at its step's precision.
pub fn format_number(v: f64, step: f64) -> String {
    format!("{v:.*}", decimals(step))
}

/// `v` on the step grid from `min`, inside `min..=max`.
pub fn snap(v: f64, min: f64, max: f64, step: f64) -> f64 {
    if step <= 0.0 {
        return v.clamp(min, max);
    }
    (min + ((v - min) / step).round() * step).clamp(min, max)
}

/// The one scene line: `<title>  |  <open>: panel  |  <quick keys>  |  <last confirmation>`, never
/// longer than `max_chars` (quick key labels shorten first, then go, then the confirmation is cut)
/// and never more than one line.
pub fn scene_line(title: &str, open: &str, quick: &[(QuickKey, &str)], last: Option<&str>, max_chars: usize) -> String {
    let one = |s: &str| s.replace(['\n', '\r'], " ");
    let compose = |label_chars: Option<usize>, last: Option<&str>| {
        let mut parts = vec![one(title), format!("{open}: panel")];
        if !quick.is_empty() {
            let keys: Vec<String> = quick
                .iter()
                .map(|(k, l)| match label_chars {
                    Some(0) => k.label(),
                    Some(n) if l.chars().count() > n => format!("{} {}~", k.label(), one(l).chars().take(n).collect::<String>()),
                    _ => format!("{} {}", k.label(), one(l)),
                })
                .collect();
            parts.push(keys.join("  "));
        }
        if let Some(last) = last.filter(|l| !l.is_empty()) {
            parts.push(one(last));
        }
        parts.join("  |  ")
    };
    let fits = |s: &String| s.chars().count() <= max_chars;
    let mut line = compose(None, last);
    for n in [12, 8, 4, 0] {
        if fits(&line) {
            return line;
        }
        line = compose(Some(n), last);
    }
    line.chars().take(max_chars).collect()
}

/// A key chord as text (`"ctrl+backspace"`, `"Ctrl+F1"`): the modifiers and the key's name, for
/// the Bevy side to map to its key codes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// The key's name, lowercase (`"backspace"`, `"f1"`).
    pub key: String,
}

impl Chord {
    /// Parses `[ctrl+][alt+][shift+]<key>`; `None` for an empty key or an unknown modifier.
    pub fn parse(text: &str) -> Option<Self> {
        let mut chord = Self { ctrl: false, alt: false, shift: false, key: String::new() };
        let parts: Vec<String> = text.split('+').map(|p| p.trim().to_ascii_lowercase()).collect();
        let (key, mods) = parts.split_last()?;
        for m in mods {
            match m.as_str() {
                "ctrl" | "control" => chord.ctrl = true,
                "alt" => chord.alt = true,
                "shift" => chord.shift = true,
                _ => return None,
            }
        }
        if key.is_empty() {
            return None;
        }
        chord.key.clone_from(key);
        Some(chord)
    }

    /// `"Ctrl+Backspace"`.
    pub fn label(&self) -> String {
        let mut s = String::new();
        for (on, name) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                s.push_str(name);
            }
        }
        let mut c = self.key.chars();
        if let Some(f) = c.next() {
            s.extend(f.to_uppercase());
            s.push_str(c.as_str());
        }
        s
    }
}
