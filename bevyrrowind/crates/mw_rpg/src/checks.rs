//! Dialogue checks and option sets, Morrowind adapter (dialogue-checks.md "Morrowind", DQ-42b).
//!
//! - **Pack content.** [`DialoguePack`] is what the game's own dialogue data adds beside the INFOs:
//!   rules (`sf.dialogue.rule`), check records (`sf.dialogue.check`) and the text of every pack
//!   line by response id. The quick replies (`replies.ron`, DQ-39c) and the showcase checks
//!   (`data/dialogue/checks.ron`, Modern only) both load into one, compiled once with the INFOs
//!   ([`crate::MwRules::compile_with`]). The text map is the named scaffold `PackLineText`
//!   (removal path: string tables, DQ-37a).
//! - **`player.stat.<id>`** answers the player's attributes and skills by their lowercase names
//!   (`mw_stats::ATTRIBUTES`, `mw_stats::SKILLS`) through the `Pc<Attribute>` / `Pc<Skill>`
//!   filter function ([`crate::stat_function`]), so a check reads exactly what an INFO filter
//!   reads. An unknown id is refused at load ([`validate_stats`]).
//! - **[`MwSkillCheckRules`]**: Morrowind's skills run 0-100 and its own rolls are percentile
//!   roll-under (`roll0to99 <= target`, `persuasion.rs`), so a pack `Roll` check passes iff
//!   `roll < clamp(50 + (stat - dc) * k, 0, 100)` on a d100 (`dc` is the stat at even odds, `k`
//!   the `mw.check.percent_per_point` tunable); `Score` checks are the framework's (`stat >= dc`).

use std::collections::BTreeMap;

use serde::Deserialize;
use sf_records::{RecordDb, RecordId};
use sf_rpg::checks::{CheckDef, CheckMode, CheckRules, CheckSpec, D20Rules, Retry};
use sf_rpg::rules::RuleDef;
use tes3::esp::{GameSetting, GameSettingValue};

use crate::stats::stat_function;

/// VFS paths of the pack's dialogue files (in the base folder, `bevyrrowind/base/`); a mod file at the same path
/// replaces one. `chat.ron` holds the showcase exchanges between two NPCs (dialogue-exchanges.md, DQ-45c).
pub const REPLIES_PATH: &str = "dialogue/replies.ron";
pub const CHECKS_PATH: &str = "dialogue/checks.ron";
pub const CHAT_PATH: &str = "dialogue/chat.ron";
/// What people say in a fight and on a search where Morrowind has no voice for it (call-outs.md).
pub const CALLOUTS_PATH: &str = "dialogue/callouts.ron";

/// The text of the pack's dialogue files: the quick replies, the showcase checks and exchanges, the call-outs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackTexts {
    pub replies: String,
    pub checks: String,
    pub chat: String,
    pub callouts: String,
}

impl PackTexts {
    /// The shipped files (no VFS: tests, viewers).
    pub fn builtin() -> Self {
        let text = |path| mw_base::GAME.text(path);
        Self { replies: text(REPLIES_PATH), checks: text(CHECKS_PATH), chat: text(CHAT_PATH), callouts: text(CALLOUTS_PATH) }
    }

    /// Each file by its VFS path through `read` (the mounted profile, so a mod's file wins), the
    /// shipped file where `read` has none, an empty one where that is gone too. Returns the paths `read` lacks.
    pub fn read(read: &dyn Fn(&str) -> Option<String>) -> (Self, Vec<&'static str>) {
        let mut missing = Vec::new();
        let mut file = |path: &'static str| {
            read(path).unwrap_or_else(|| {
                missing.push(path);
                shipped_or_empty(path)
            })
        };
        let texts = Self {
            replies: file(REPLIES_PATH),
            checks: file(CHECKS_PATH),
            chat: file(CHAT_PATH),
            callouts: file(CALLOUTS_PATH),
        };
        (texts, missing)
    }

    /// The files as one pack, replies first.
    pub fn pack(&self) -> Result<(crate::replies::PackReplies, DialoguePack), String> {
        let replies = crate::replies::PackReplies::parse(&self.replies).map_err(|e| format!("{REPLIES_PATH}: {e}"))?;
        // A record file may leave a rule's `id` out; these files have nobody to fill it in.
        let file = |path: &str, text: &str| {
            let pack = DialoguePack::parse(text).map_err(|e| format!("{path}: {e}"))?;
            match pack.rules.iter().find(|r| r.id.as_str().is_empty()) {
                Some(rule) => Err(format!("{path}: a rule about {:?} has no `id`", rule.concept)),
                None => Ok(pack),
            }
        };
        let mut pack = replies.to_pack();
        pack.extend(file(CHECKS_PATH, &self.checks)?);
        pack.extend(file(CHAT_PATH, &self.chat)?);
        pack.extend(file(CALLOUTS_PATH, &self.callouts)?);
        Ok((replies, pack))
    }
}

/// The shipped file at `path`, or a pack file that says nothing: its lines are gone, the rest of the dialogue stays.
pub(crate) fn shipped_or_empty(path: &str) -> String {
    mw_base::GAME.read(path).unwrap_or_else(|_| "()".to_owned())
}

/// The fact key prefix of the player's attributes and skills.
pub const STAT_PREFIX: &str = "player.stat.";

/// Faces of the percentile die Morrowind's own rolls use (`Misc::Rng::roll0to99`).
// tunables: const (the die of Morrowind's rolls, a format of its rules)
pub const PERCENTILE: u32 = 100;

/// Odds of a `Roll` check at `stat == dc`, percent: `dc` names the even-odds stat.
// tunables: const (the definition of `dc` for percentile checks, dialogue-checks.md "Morrowind")
const EVEN_PERCENT: f64 = 50.0;

/// A pack's dialogue content beside the INFOs.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DialoguePack {
    #[serde(default)]
    pub rules: Vec<RuleDef>,
    #[serde(default)]
    pub checks: Vec<CheckDef>,
    /// Line text by response id (`LineRef.response`).
    #[serde(default)]
    pub labels: BTreeMap<RecordId, String>,
}

/// A pack file does not parse.
#[derive(Debug, thiserror::Error)]
#[error("dialogue pack: {0}")]
pub struct DialoguePackError(#[from] ron::error::SpannedError);

impl DialoguePack {
    pub fn parse(text: &str) -> Result<Self, DialoguePackError> {
        Ok(ron::from_str(text)?)
    }

    /// The shipped showcase checks.
    pub fn builtin_checks() -> Result<Self, DialoguePackError> {
        Self::parse(&mw_base::GAME.text(CHECKS_PATH))
    }

    /// The shipped showcase exchanges ([`CHAT_PATH`]).
    pub fn builtin_chat() -> Result<Self, DialoguePackError> {
        Self::parse(&mw_base::GAME.text(CHAT_PATH))
    }

    /// Appends `other` (its rules after ours; a later label for the same response wins).
    pub fn extend(&mut self, other: Self) {
        self.rules.extend(other.rules);
        self.checks.extend(other.checks);
        self.labels.extend(other.labels);
    }

    /// A pack line's text.
    pub fn text(&self, response: &RecordId) -> Option<&str> {
        self.labels.get(response).map(String::as_str)
    }
}

/// The stat id of a `player.stat.<id>` key text.
pub fn stat_id(key: &str) -> Option<&str> {
    key.trim().strip_prefix(STAT_PREFIX)
}

/// `player.stat.<id>` keys naming no attribute or skill, as (rule or check id, key text), in pack
/// order: the load refuses them (dialogue-checks.md "Morrowind").
pub fn unknown_stats(pack: &DialoguePack) -> Vec<(RecordId, String)> {
    stat_refs(pack).into_iter().filter(|(_, tok)| stat_id(tok).is_some_and(|s| stat_function(s).is_none())).collect()
}

/// The attributes and skills `pack` tests (its gates, criteria and checks), lowercase ids in pack
/// order, each once: what the talk lab's raise key lifts.
pub fn tested_stats(pack: &DialoguePack) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, tok) in stat_refs(pack) {
        if let Some(stat) = stat_id(&tok).filter(|s| stat_function(s).is_some())
            && !out.iter().any(|s| s == stat)
        {
            out.push(stat.to_owned());
        }
    }
    out
}

/// Every `player.stat.<id>` token of `pack`, as (rule or check id, token), in pack order.
fn stat_refs(pack: &DialoguePack) -> Vec<(RecordId, String)> {
    let mut out = Vec::new();
    let mut scan = |id: &RecordId, text: &str| {
        for tok in text.split_whitespace().map(|t| t.trim_start_matches('@')) {
            if stat_id(tok).is_some() {
                out.push((id.clone(), tok.to_owned()));
            }
        }
    };
    for r in &pack.rules {
        for c in r.criteria.iter().chain(&r.requires) {
            scan(&r.id, c);
        }
    }
    for c in &pack.checks {
        scan(&c.id, &c.stat);
        if let Retry::OnChange { facts } = &c.retry {
            for f in facts {
                scan(&c.id, f);
            }
        }
    }
    out
}

/// A stat's display name: its GMST (`sAttribute<Name>`, `sSkill<Name>`), the game's own words.
pub fn stat_name(records: &RecordDb, id: &str) -> Option<String> {
    let id = id.to_ascii_lowercase();
    let mut cap = id.clone();
    if let Some(first) = cap.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    let gmst = if mw_stats::ATTRIBUTES.contains(&id.as_str()) {
        format!("sAttribute{cap}")
    } else if mw_stats::SKILLS.contains(&id.as_str()) {
        format!("sSkill{cap}")
    } else {
        return None;
    };
    match records.get::<GameSetting>(&RecordId::from(gmst)).map(|g| &g.value) {
        Some(GameSettingValue::String(s)) if !s.is_empty() => Some(s.clone()),
        _ => Some(cap),
    }
}

/// Every attribute and skill id with its display name ([`stat_name`]).
pub fn stat_names(records: &RecordDb) -> BTreeMap<RecordId, String> {
    mw_stats::ATTRIBUTES
        .iter()
        .chain(&mw_stats::SKILLS)
        .filter_map(|id| stat_name(records, id).map(|n| (RecordId::new(id), n)))
        .collect()
}

/// Morrowind's percentile skill checks (module docs).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MwSkillCheckRules {
    /// Percent of odds per stat point (`mw.check.percent_per_point`).
    pub percent_per_point: f64,
}

impl MwSkillCheckRules {
    /// `clamp(50 + (stat - dc) * k, 0, 100)`: the roll-under target.
    pub fn target(&self, spec: CheckSpec, stat: f64) -> f64 {
        (EVEN_PERCENT + (stat - f64::from(spec.dc)) * self.percent_per_point).clamp(0.0, f64::from(PERCENTILE))
    }
}

impl CheckRules for MwSkillCheckRules {
    fn faces(&self, spec: CheckSpec) -> u32 {
        match spec.mode {
            CheckMode::Roll => PERCENTILE,
            CheckMode::Score => D20Rules.faces(spec),
        }
    }

    #[expect(clippy::cast_possible_truncation, reason = "the margin is within -100..=100")]
    fn pass(&self, spec: CheckSpec, stat: f64, roll: u32) -> (bool, i32) {
        match spec.mode {
            CheckMode::Score => D20Rules.pass(spec, stat, roll),
            CheckMode::Roll => {
                let margin = self.target(spec, stat) - f64::from(roll);
                (margin > 0.0, margin.floor() as i32)
            }
        }
    }
}
