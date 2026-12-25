//! Dialogue option rows (dialogue-checks.md "Goal", DQ-42): the text of each option under an NPC's
//! line, from its [`OptionState`] and check. Bevy-free; the dialogue window only reads it.
//!
//! - Open: the option's text.
//! - Locked by a requirement: greyed, with what it needs and what the player has (Cyberpunk 2077's
//!   dulled option with "4/6"): `[Persuasion 35/40] Convince him`.
//! - Locked by a failed check: greyed, `[Failed]`, until its retry rule reopens it.
//! - A rolled check: its odds as a band and a percent (BG3 shows the difficulty and bonus, Disco
//!   Elysium a difficulty name and the percent): `[Persuasion: Likely 62%] Convince him`. A score
//!   check (no die) shows have/need like a requirement (Fallout: New Vegas).
//! - A `critical` check ("one chance", Disco Elysium's red checks) adds its mark.
//!
//! The band comes from the odds, not the difficulty, so it reads the same whatever scale an
//! adapter's stats use. Words and line templates are [`OptionLabels`] (Fluent, English
//! fallbacks); the band edges are tunables.

use sf_rpg::options::{OptionEnv, OptionRow, OptionState};
use sf_rpg::rules::Req;
use sf_rpg::{DialogueRules, DialogueSession};
use sf_tunables::{Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_ui::Localizer;

pub const UNLIKELY_BELOW: Def<u32> = def!(count "ui.dialogue.odds_unlikely_below" = 350)
    .range(1, 999)
    .unit(Unit::Count)
    .help("Check odds (permille) below which the option reads 'Unlikely'")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

pub const LIKELY_FROM: Def<u32> = def!(count "ui.dialogue.odds_likely_from" = 650)
    .range(1, 999)
    .unit(Unit::Count)
    .help("Check odds (permille) from which the option reads 'Likely'")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// A check's chance in words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OddsBand {
    /// 0 %.
    Impossible,
    Unlikely,
    Even,
    Likely,
    /// 100 %.
    Certain,
}

/// The band edges in permille ([`UNLIKELY_BELOW`], [`LIKELY_FROM`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OddsEdges {
    pub unlikely_below: u32,
    pub likely_from: u32,
}

impl Default for OddsEdges {
    fn default() -> Self {
        Self { unlikely_below: UNLIKELY_BELOW.default_value(), likely_from: LIKELY_FROM.default_value() }
    }
}

impl OddsEdges {
    pub fn band(&self, permille: u32) -> OddsBand {
        match permille {
            0 => OddsBand::Impossible,
            p if p >= 1000 => OddsBand::Certain,
            p if p < self.unlikely_below => OddsBand::Unlikely,
            p if p >= self.likely_from => OddsBand::Likely,
            _ => OddsBand::Even,
        }
    }
}

/// The window's words and line templates: English fallbacks in [`Default`], localised by the
/// host from Fluent ([`OptionLabels::localized`], the message id on each field). Templates use
/// the screens' `{hole}` convention ([`fill`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionLabels {
    /// `dialogue-odds-impossible`, `-unlikely`, `-even`, `-likely`, `-certain`
    pub impossible: String,
    pub unlikely: String,
    pub even: String,
    pub likely: String,
    pub certain: String,
    /// `dialogue-check-failed`
    pub failed: String,
    /// `dialogue-check-one-chance`
    pub one_chance: String,
    /// `dialogue-req-have-need`: a numeric requirement, `{name} {have}/{need}`.
    pub req_have_need: String,
    /// `dialogue-req-need`: a requirement whose current value is unknown, `{name} -/{need}`.
    pub req_need: String,
    /// `dialogue-check-score`: a score check, `{stat} {have}/{dc}`.
    pub score: String,
    /// `dialogue-check-odds`: a rolled check, `{stat}: {band} {percent}%`.
    pub odds: String,
    /// `dialogue-interjection`: a skill's passive line, `{skill} - {text}` (`{skill}` upper-cased).
    pub interjection: String,
}

impl Default for OptionLabels {
    fn default() -> Self {
        let s = |t: &str| t.to_owned();
        Self {
            impossible: s("Impossible"),
            unlikely: s("Unlikely"),
            even: s("Even"),
            likely: s("Likely"),
            certain: s("Certain"),
            failed: s("Failed"),
            one_chance: s("One chance"),
            req_have_need: s("{name} {have}/{need}"),
            req_need: s("{name} -/{need}"),
            score: s("{stat} {have}/{dc}"),
            odds: s("{stat}: {band} {percent}%"),
            interjection: s("{skill} - {text}"),
        }
    }
}

/// `template` with each `{hole}` replaced by its value.
pub fn fill(template: &str, holes: &[(&str, &str)]) -> String {
    holes.iter().fold(template.to_owned(), |t, (hole, value)| t.replace(&format!("{{{hole}}}"), value))
}

impl OptionLabels {
    pub fn band(&self, band: OddsBand) -> &str {
        match band {
            OddsBand::Impossible => &self.impossible,
            OddsBand::Unlikely => &self.unlikely,
            OddsBand::Even => &self.even,
            OddsBand::Likely => &self.likely,
            OddsBand::Certain => &self.certain,
        }
    }

    /// The labels from `l10n`'s messages (ids on the fields); a missing message keeps its
    /// fallback.
    pub fn localized(l10n: &Localizer) -> Self {
        let mut labels = Self::default();
        let text = |field: &mut String, key: &str| {
            if let Some(t) = l10n.text(key) {
                *field = t;
            }
        };
        text(&mut labels.impossible, "dialogue-odds-impossible");
        text(&mut labels.unlikely, "dialogue-odds-unlikely");
        text(&mut labels.even, "dialogue-odds-even");
        text(&mut labels.likely, "dialogue-odds-likely");
        text(&mut labels.certain, "dialogue-odds-certain");
        text(&mut labels.failed, "dialogue-check-failed");
        text(&mut labels.one_chance, "dialogue-check-one-chance");
        let template = |field: &mut String, key: &str, holes: &[&str]| {
            if let Some(t) = l10n.template(key, holes) {
                *field = t;
            }
        };
        template(&mut labels.req_have_need, "dialogue-req-have-need", &["name", "have", "need"]);
        template(&mut labels.req_need, "dialogue-req-need", &["name", "need"]);
        template(&mut labels.score, "dialogue-check-score", &["stat", "have", "dc"]);
        template(&mut labels.odds, "dialogue-check-odds", &["stat", "band", "percent"]);
        template(&mut labels.interjection, "dialogue-interjection", &["skill", "text"]);
        labels
    }
}

/// A check as the window shows it (the host reads the check record and calls `checks::odds`).
#[derive(Clone, Debug, PartialEq)]
pub struct CheckShown {
    /// The tested stat's display name.
    pub stat: String,
    /// `checks::odds` now, permille.
    pub odds: u32,
    /// A score check (no die): shown as have/need.
    pub score: bool,
    pub have: f64,
    pub dc: i32,
    pub critical: bool,
}

/// One option row as shown. Hidden options have none.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OptionRowView {
    /// What the host's `pick_option` expects.
    pub value: i32,
    /// The option's own text.
    pub label: String,
    /// The bracketed parts before it (requirements, odds, failed, one chance), in order.
    pub tags: Vec<String>,
    /// Pickable now (open); a locked row is shown greyed.
    pub enabled: bool,
    pub band: Option<OddsBand>,
}

impl OptionRowView {
    /// `[tag] [tag] label`.
    pub fn text(&self) -> String {
        self.tags.iter().map(|t| format!("[{t}] ")).chain(std::iter::once(self.label.clone())).collect()
    }
}

/// A stat number: whole numbers without decimals, else one decimal.
pub fn stat_number(v: f64) -> String {
    if v.fract() == 0.0 { format!("{v:.0}") } else { format!("{v:.1}") }
}

/// `name have/need` for a numeric requirement, else its name alone.
fn req_tag(req: &Req, name: &str, labels: &OptionLabels) -> String {
    match (req.have(), req.need()) {
        (Some(have), Some(need)) => {
            fill(&labels.req_have_need, &[("name", name), ("have", &stat_number(have)), ("need", &stat_number(need))])
        }
        (None, Some(need)) => fill(&labels.req_need, &[("name", name), ("need", &stat_number(need))]),
        _ => name.to_owned(),
    }
}

/// The row of `row` (`None` when hidden). `label` is the option's rendered text, `check` the
/// check it rolls (if any), `req_name` a requirement's display name.
pub fn option_row(
    row: &OptionRow,
    label: &str,
    check: Option<&CheckShown>,
    req_name: &dyn Fn(&Req) -> String,
    labels: &OptionLabels,
    edges: OddsEdges,
) -> Option<OptionRowView> {
    let mut tags = Vec::new();
    let (enabled, failed) = match &row.state {
        OptionState::Hidden => return None,
        OptionState::Open => (true, false),
        OptionState::Locked { reqs, failed } => {
            tags.extend(reqs.iter().map(|r| req_tag(r, &req_name(r), labels)));
            (false, *failed)
        }
    };
    let mut band = None;
    if failed {
        tags.push(labels.failed.clone());
    } else if let Some(c) = check {
        if c.score {
            tags.push(fill(&labels.score, &[("stat", &c.stat), ("have", &stat_number(c.have)), ("dc", &c.dc.to_string())]));
        } else {
            let b = edges.band(c.odds);
            band = Some(b);
            let percent = ((c.odds + 5) / 10).to_string();
            tags.push(fill(&labels.odds, &[("stat", &c.stat), ("band", labels.band(b)), ("percent", &percent)]));
        }
    }
    if check.is_some_and(|c| c.critical) {
        tags.push(labels.one_chance.clone());
    }
    Some(OptionRowView { value: row.value, label: label.to_owned(), tags, enabled, band })
}

/// The rows under the last line of `session`, for `DialogueView::set_options`: each option of `env` with its text from `rules`.
/// `check` is the check an option rolls (`None`: the game rolls none), the rest as for [`option_row`].
pub fn option_rows(
    session: &DialogueSession,
    env: &OptionEnv<'_>,
    rules: &dyn DialogueRules,
    check: &dyn Fn(&OptionRow) -> Option<CheckShown>,
    req_name: &dyn Fn(&Req) -> String,
    labels: &OptionLabels,
    edges: OddsEdges,
) -> Vec<OptionRowView> {
    let row = |row: &OptionRow| {
        let label = row.label.as_ref().map_or_else(String::new, |l| rules.render(session.ctx(), &l.topic, &l.response));
        option_row(row, &label, check(row).as_ref(), req_name, labels, edges)
    };
    session.options(env).iter().filter_map(row).collect()
}

/// A skill interjection as one line from `template` ([`OptionLabels::interjection`], English
/// `SKILL - text`): the skill speaks, not the NPC.
pub fn interjection_line(template: &str, skill: &str, text: &str) -> String {
    fill(template, &[("skill", &skill.to_uppercase()), ("text", text)])
}
