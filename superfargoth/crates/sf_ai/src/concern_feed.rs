//! What world changes concern NPCs (`AI19c`; world-reactions.md "Data records" `WorldChangeKinds`, "`WorldChange`
//! vocabulary" "Feeds"): two record kinds, mod-patchable, and the table the concern host reads them into.
//!
//! - [`CONCERN_KIND_KIND`] (`sf.ai.concern_kind`): a concern kind by name (`trespass`, `darkened`, `fire`, ...)
//!   and whether a room's concerns of it merge into one ([`ConcernKindDef::merge_by_room`]), and the bark concept
//!   an NPC says about it ([`ConcernKindDef::say`], `AI30`).
//! - [`CONCERN_FEED_KIND`] (`sf.ai.concern_feed`): keyed by a world-change kind's name (`change.snuffed`): the
//!   concern it raises with its severity and ttl, or the concern kind it resolves on the same object, and two
//!   gates (`owned_only`, `witnessed_only`; [`ConcernFeedDef`]).
//! - **Defaults** ([`DEFAULT_CONCERNS`], `superfargoth/base/framework/records/sf_ai_concerns.ron`): the framework's neutral rows, a record file a
//!   host applies below its mods ([`apply_default_concerns`]; the game's builtin mod lists it), so a mod patches
//!   or replaces any row by id.
//! - **Table** ([`ConcernFeeds::from_db`]): concern kinds get [`ConcernKindId`]s in name order, once, at load
//!   (nothing in a tick compares strings); a row with an unknown kind, a severity outside 0..1 or a bad ttl is
//!   refused with an error line and skipped, the rest load.
//!
//! Bevy-free, never names a game; the change kinds are the host's names (`sf_interaction`'s vocabulary in
//! `sf_ai_bevy`).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_records::{FileError, FileOutcome, RecordDb, RecordError, RecordFormat, RecordId, SourceId, apply_record_file};

use crate::ids::ConcernKindId;

/// `sf_records` kind of concern kinds.
pub const CONCERN_KIND_KIND: &str = "sf.ai.concern_kind";
/// `sf_records` kind of the world-change → concern rows.
pub const CONCERN_FEED_KIND: &str = "sf.ai.concern_feed";
/// The framework's default rows (module docs), a record file.
pub const DEFAULT_CONCERNS: &str = "framework/records/sf_ai_concerns.ron";

/// An `sf.ai.concern_kind` record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConcernKindDef {
    /// A room's concerns of this kind merge into one (a blaze is one fire).
    #[serde(default)]
    pub merge_by_room: bool,
    /// The bark concept an NPC whose rung is `Bark` says about it (`AI30`; dialogue-rules.md "Barks", as an
    /// offence's `say`); none: the host's generic notice concept, with the kind as the cue's reason.
    #[serde(default)]
    pub say: Option<String>,
}

/// One loaded concern kind.
#[derive(Clone, Debug, PartialEq)]
struct KindRow {
    name: String,
    merge_by_room: bool,
    say: Option<RecordId>,
}

/// An `sf.ai.concern_feed` record (id = the world-change kind's name).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConcernFeedDef {
    /// The concern kind raised.
    #[serde(default)]
    pub raise: Option<String>,
    /// The concern kind resolved on the same object (the state that raised it ended).
    #[serde(default)]
    pub resolve: Option<String>,
    /// The raised concern's severity, 0..1.
    #[serde(default)]
    pub severity: f32,
    /// Seconds unrefreshed before the raised concern is forgotten.
    #[serde(default)]
    pub ttl_s: f32,
    /// Only when the object has an owner other than the culprit.
    #[serde(default)]
    pub owned_only: bool,
    /// Only when a witness saw the culprit.
    #[serde(default)]
    pub witnessed_only: bool,
}

/// Registers [`CONCERN_KIND_KIND`], [`CONCERN_FEED_KIND`] and the rows that answer them
/// ([`crate::CONCERN_RULE_KIND`], `AI20a`), and those of what a fighter does by its record (temperaments, cover styles, call-outs). Call once before loading mods.
///
/// # Errors
/// A kind already registered with another type.
pub fn register_concern_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<ConcernKindDef>(CONCERN_KIND_KIND)?;
    db.register_serde::<ConcernFeedDef>(CONCERN_FEED_KIND)?;
    db.register_serde::<crate::concern_rules::ConcernRuleDef>(crate::concern_rules::CONCERN_RULE_KIND)?;
    db.register_serde::<crate::temperament::TemperamentDef>(crate::temperament::TEMPERAMENT_KIND)?;
    db.register_serde::<crate::temperament::TemperamentOfDef>(crate::temperament::TEMPERAMENT_OF_KIND)?;
    db.register_serde::<crate::callout::CalloutDef>(crate::callout::CALLOUT_KIND)?;
    crate::cover::register_cover_kinds(db)
}

/// Applies [`DEFAULT_CONCERNS`] into `source` (kinds registered first).
///
/// # Errors
/// The file is missing or does not parse.
pub fn apply_default_concerns(db: &mut RecordDb, source: SourceId) -> Result<FileOutcome, FileError> {
    let text = sf_base::FRAMEWORK.read(DEFAULT_CONCERNS).map_err(|e| FileError { message: e.to_string(), line: 0, column: 0 })?;
    apply_record_file(db, source, &text, RecordFormat::Ron)
}

/// A raise of one feed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FeedRaise {
    pub kind: ConcernKindId,
    pub severity: f32,
    pub ttl_s: f32,
}

/// One world-change kind's row, resolved.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Feed {
    pub raise: Option<FeedRaise>,
    pub resolve: Option<ConcernKindId>,
    pub owned_only: bool,
    pub witnessed_only: bool,
}

/// The loaded concern kinds and feeds (module docs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConcernFeeds {
    /// By [`ConcernKindId`] index.
    kinds: Vec<KindRow>,
    feeds: BTreeMap<String, Feed>,
}

impl ConcernFeeds {
    /// The table of `db`'s records; the second value lists the refused rows' errors.
    #[must_use]
    pub fn from_db(db: &RecordDb) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut kinds = Vec::new();
        for (id, def) in db.iter::<ConcernKindDef>() {
            if kinds.len() > usize::from(u16::MAX) {
                errors.push(format!("{CONCERN_KIND_KIND} {}: more kinds than ids; ignored", id.as_str()));
                continue;
            }
            kinds.push(KindRow { name: id.as_str().to_owned(), merge_by_room: def.merge_by_room, say: def.say.as_deref().map(RecordId::new) });
        }
        kinds.sort_by(|a, b| a.name.cmp(&b.name));
        let mut table = Self { kinds, feeds: BTreeMap::new() };
        for (id, def) in db.iter::<ConcernFeedDef>() {
            match table.resolve_feed(def) {
                Ok(feed) => {
                    table.feeds.insert(id.as_str().to_owned(), feed);
                }
                Err(e) => errors.push(format!("{CONCERN_FEED_KIND} {}: {e}; ignored", id.as_str())),
            }
        }
        (table, errors)
    }

    /// The framework defaults alone ([`DEFAULT_CONCERNS`]).
    ///
    /// # Panics
    /// The shipped file does not load (tests check it does).
    #[must_use]
    pub fn defaults() -> Self {
        let mut db = RecordDb::new();
        register_concern_kinds(&mut db).expect("fresh db");
        let source = db.add_source("sf_ai defaults", &[]);
        let outcome = apply_default_concerns(&mut db, source).expect("the shipped concerns.ron parses");
        assert!(outcome.errors.is_empty(), "concerns.ron: {:?}", outcome.errors);
        Self::from_db(&db).0
    }

    fn resolve_feed(&self, def: &ConcernFeedDef) -> Result<Feed, String> {
        let kind = |name: &String| self.kind(name).ok_or_else(|| format!("unknown concern kind {name:?}"));
        let raise = match &def.raise {
            Some(name) => {
                if !(0.0..=1.0).contains(&def.severity) {
                    return Err(format!("severity {} outside 0..1", def.severity));
                }
                if !(def.ttl_s.is_finite() && def.ttl_s >= 0.0) {
                    return Err(format!("ttl_s {} not a finite non-negative number", def.ttl_s));
                }
                Some(FeedRaise { kind: kind(name)?, severity: def.severity, ttl_s: def.ttl_s })
            }
            None => None,
        };
        let resolve = def.resolve.as_ref().map(kind).transpose()?;
        Ok(Feed { raise, resolve, owned_only: def.owned_only, witnessed_only: def.witnessed_only })
    }

    /// A concern kind's id by name (case-insensitive, as record ids).
    #[must_use]
    pub fn kind(&self, name: &str) -> Option<ConcernKindId> {
        let name = name.to_ascii_lowercase();
        let i = self.kinds.binary_search_by(|k| k.name.as_str().cmp(&name)).ok()?;
        u16::try_from(i).ok().map(ConcernKindId)
    }

    /// A concern kind's name.
    #[must_use]
    pub fn name(&self, id: ConcernKindId) -> Option<&str> {
        self.kinds.get(usize::from(id.0)).map(|k| k.name.as_str())
    }

    /// Whether a room's concerns of `id` merge.
    #[must_use]
    pub fn merges_by_room(&self, id: ConcernKindId) -> bool {
        self.kinds.get(usize::from(id.0)).is_some_and(|k| k.merge_by_room)
    }

    /// The bark concept said about `id` ([`ConcernKindDef::say`]); `None`: the host's generic one.
    #[must_use]
    pub fn say(&self, id: ConcernKindId) -> Option<&RecordId> {
        self.kinds.get(usize::from(id.0)).and_then(|k| k.say.as_ref())
    }

    /// The row of a world-change kind (by name).
    #[must_use]
    pub fn feed(&self, change: &str) -> Option<&Feed> {
        self.feeds.get(&change.to_ascii_lowercase())
    }

    /// Every row, by change-kind name.
    pub fn feeds(&self) -> impl Iterator<Item = (&str, &Feed)> {
        self.feeds.iter().map(|(n, f)| (n.as_str(), f))
    }

    /// The number of concern kinds.
    #[must_use]
    pub fn kind_count(&self) -> usize {
        self.kinds.len()
    }
}
