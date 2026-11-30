//! Recall: NPCs talk about what they know of the player (dialogue-recall.md, DQ-49b).
//!
//! What a speaker knows comes through one seam, [`RecallSource`] (`sf_ai`'s memory implements it,
//! DQ-49a), as [`KnownView`]s. Rules read one fact through `speaker.knows.<kind>[.<detail>]`
//! ([`knows_fact`], routed by [`crate::rules::Facts::knows`] with the query's `event.fact`), on
//! the concepts `talk.recall.<kind>` and `bark.recall.<kind>`. Every rule on them declares a
//! [`RecallVoice`]: the builder adds the hops criterion, so a speaker never says it saw what it
//! only heard. Line text may use `{place}`, `{when}`, `{teller}`, `{value}` ([`expand`],
//! checked at load by [`check_text`]). Bevy-free.

use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use sf_records::RecordId;

use crate::ids::{ActorKey, PlayerKey};
use crate::rules::{FactPath, FactTable, FactValue, Query, event};

/// Recall concepts said as the greeting: `talk.recall.<kind>`.
pub const TALK_RECALL: &str = "talk.recall.";
/// Recall concepts said on first sight: `bark.recall.<kind>`.
pub const BARK_RECALL: &str = "bark.recall.";
/// Exchange gossip (dialogue-exchanges.md): queried with `event.fact` like recall.
pub const CHAT_GOSSIP: &str = "chat.gossip";

/// The memory owner's fact id (`sf_ai` `FactId`). `event.fact` carries it as `FactValue::Int`,
/// bit for bit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FactRef(pub u64);

impl FactRef {
    /// The `event.fact` value.
    pub fn to_value(self) -> FactValue {
        FactValue::Int(i64::from_ne_bytes(self.0.to_ne_bytes()))
    }

    /// From an `event.fact` value (`Int` only).
    pub fn from_value(v: &FactValue) -> Option<Self> {
        match v {
            FactValue::Int(i) => Some(Self(u64::from_ne_bytes(i.to_ne_bytes()))),
            _ => None,
        }
    }
}

/// The query's `event.fact`, if it carries one.
pub fn event_fact(q: &Query) -> Option<FactRef> {
    q.event.iter().find(|(k, _)| *k == event::FACT).and_then(|(_, v)| FactRef::from_value(v))
}

/// What a recall line claims: `Saw` needs `hops == 0`, `Heard` `hops >= 1`, `Any` neither.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum RecallVoice {
    Saw,
    Heard,
    Any,
}

/// One holder's view of one fact about the player: data, replicated with a line that uses it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownView {
    pub fact: FactRef,
    /// The fact kind id (`sf.ai.fact_kind`).
    pub kind: RecordId,
    /// 0 = witnessed.
    pub hops: u8,
    /// q8 confidence, 255 = certain.
    pub conf: u8,
    /// Whole game days since the deed.
    pub age_days: u32,
    /// The value as heard (a bounty, a count).
    pub value: i32,
    /// Who told it (a boast: `ActorKey::player`); `None`: witnessed, or told by a script or quest.
    pub teller: Option<ActorKey>,
    /// The settlement where it happened.
    pub place: Option<RecordId>,
}

/// The memory seam (`sf_ai` implements it, DQ-49a).
pub trait RecallSource {
    /// `holder`'s live (not retracted, not forgotten) facts whose subject is `player`, best
    /// first (salience x confidence, then fact id), at most `out`'s inline capacity.
    fn known_about(&self, holder: ActorKey, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
    /// The player's own live deeds (subject = player), for `Tell` (DQ-51).
    fn deeds_of(&self, player: PlayerKey, out: &mut SmallVec<[KnownView; 8]>);
}

/// Which field of the read fact `speaker.knows.<kind>[.<detail>]` answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KnowsDetail {
    /// Also the key with no detail.
    Conf,
    Hops,
    AgeDays,
    Value,
    Teller,
    Place,
}

impl KnowsDetail {
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "conf" => Self::Conf,
            "hops" => Self::Hops,
            "age_days" => Self::AgeDays,
            "value" => Self::Value,
            "teller" => Self::Teller,
            "place" => Self::Place,
            _ => return None,
        })
    }
}

/// A parsed `speaker.knows.*` key.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct KnowsKey {
    pub kind: RecordId,
    pub detail: KnowsDetail,
}

impl KnowsKey {
    /// From a `knows` path: `<kind>` alone or `<kind>.<detail>`. A last segment that is no
    /// detail belongs to a dotted kind id (`speaker.knows.my.theft` is kind `my.theft`). `None`
    /// for a bare `speaker.knows`.
    pub fn parse(path: &FactPath, table: &FactTable) -> Option<Self> {
        let arg = path.arg.as_ref()?;
        let Some(tail) = path.tail else { return Some(Self { kind: arg.clone(), detail: KnowsDetail::Conf }) };
        let text = table.sym_text(tail);
        Some(match KnowsDetail::parse(text) {
            Some(detail) => Self { kind: arg.clone(), detail },
            None => Self { kind: RecordId::new(&format!("{arg}.{text}")), detail: KnowsDetail::Conf },
        })
    }
}

/// Answers `speaker.knows.<kind>[.<detail>]` for the host's [`crate::rules::Facts::knows`]: the
/// fact `event.fact` names when the speaker holds it and it is of `<kind>`, else the speaker's
/// best fact of `<kind>`; none: `Missing`. `teller` is the teller's base record (`base_of`),
/// `Missing` for none or a player; `place` `Missing` when unknown.
pub fn knows_fact(
    source: &dyn RecallSource,
    holder: ActorKey,
    player: PlayerKey,
    key: &KnowsKey,
    fact: Option<FactRef>,
    base_of: &dyn Fn(ActorKey) -> Option<RecordId>,
) -> FactValue {
    let mut known = SmallVec::new();
    source.known_about(holder, player, &mut known);
    let of_kind = |k: &&KnownView| k.kind == key.kind;
    let hit = fact.and_then(|f| known.iter().filter(of_kind).find(|k| k.fact == f)).or_else(|| known.iter().find(of_kind));
    let Some(k) = hit else { return FactValue::Missing };
    match key.detail {
        KnowsDetail::Conf => FactValue::Int(i64::from(k.conf)),
        KnowsDetail::Hops => FactValue::Int(i64::from(k.hops)),
        KnowsDetail::AgeDays => FactValue::Int(i64::from(k.age_days)),
        KnowsDetail::Value => FactValue::Int(i64::from(k.value)),
        KnowsDetail::Teller => {
            k.teller.filter(|t| !t.is_player()).and_then(base_of).map_or(FactValue::Missing, FactValue::Id)
        }
        KnowsDetail::Place => k.place.clone().map_or(FactValue::Missing, FactValue::Id),
    }
}

/// The recall kind of a concept id (`talk.recall.<kind>` or `bark.recall.<kind>`).
pub fn recall_kind(concept: &str) -> Option<&str> {
    concept.strip_prefix(TALK_RECALL).or_else(|| concept.strip_prefix(BARK_RECALL)).filter(|k| !k.is_empty())
}

/// Names for line arguments (the adapter's words).
pub trait RecallNames {
    /// A settlement's display name.
    fn place(&self, place: &RecordId) -> String;
    /// An actor's display name (a player's too).
    fn actor(&self, actor: ActorKey) -> String;
    /// An age in words ("today", "yesterday", "a few days ago").
    fn when(&self, age_days: u32) -> String;
    /// An unknown teller or place.
    fn someone(&self) -> String;
}

/// The line arguments a recall line may use.
pub const MACROS: [&str; 4] = ["place", "when", "teller", "value"];

/// Why a recall line's text was refused at load.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MacroError {
    #[error("unknown argument `{{{0}}}` (known: place, when, teller, value)")]
    Unknown(String),
    #[error("unclosed `{{`")]
    Unclosed,
    #[error("`{{teller}}` in a `saw` line: a witness has no teller")]
    TellerInSaw,
}

/// The `{name}` tokens of `text`, in order, as (byte range of the token, name).
fn tokens(text: &str) -> impl Iterator<Item = Result<(std::ops::Range<usize>, &str), MacroError>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let open = at + text[at..].find('{')?;
        let Some(len) = text[open + 1..].find('}') else {
            at = text.len();
            return Some(Err(MacroError::Unclosed));
        };
        let close = open + 1 + len;
        at = close + 1;
        Some(Ok((open..close + 1, &text[open + 1..close])))
    })
}

/// Checks a recall line's text: every `{name}` known and closed, no `{teller}` in a `saw` line.
pub fn check_text(text: &str, voice: RecallVoice) -> Result<(), MacroError> {
    for t in tokens(text) {
        let (_, name) = t?;
        if !MACROS.contains(&name) {
            return Err(MacroError::Unknown(name.to_owned()));
        }
        if name == "teller" && voice == RecallVoice::Saw {
            return Err(MacroError::TellerInSaw);
        }
    }
    Ok(())
}

/// Expands a recall line's arguments from the picked fact (after the adapter's `render`, only for
/// lines picked through recall). Unknown tokens stay as written (refused at load).
pub fn expand(text: &str, known: &KnownView, names: &dyn RecallNames) -> String {
    let mut out = String::with_capacity(text.len() + 16);
    let mut at = 0;
    for (range, name) in tokens(text).map_while(Result::ok) {
        out.push_str(&text[at..range.start]);
        match name {
            "place" => out.push_str(&known.place.as_ref().map_or_else(|| names.someone(), |p| names.place(p))),
            "when" => out.push_str(&names.when(known.age_days)),
            "teller" => out.push_str(&known.teller.map_or_else(|| names.someone(), |t| names.actor(t))),
            "value" => out.push_str(&known.value.to_string()),
            _ => out.push_str(&text[range.clone()]),
        }
        at = range.end;
    }
    out.push_str(&text[at..]);
    out
}
