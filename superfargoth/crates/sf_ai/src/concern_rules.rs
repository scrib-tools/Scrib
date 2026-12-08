//! How an NPC answers a concern it noticed (`AI20a`; world-reactions.md "Pipeline" 5, "Data records"
//! `ConcernRules`): a record table `(concern kind, relation, culprit known) -> ladder rung`, mod-patchable.
//!
//! - [`CONCERN_RULE_KIND`] (`sf.ai.concern_rule`): one row per key, the key in the record id,
//!   `<concern kind>.<relation>.<known|unknown|any>` (`trespass.owner.known`), so a mod overrides a row by
//!   defining the same id and two rows can never claim one key. The value is `(rung: Confront)`.
//! - **Relation** ([`ConcernRelation`]) of the observer to the concern (the object's owner, or the actor for an
//!   actor concern) is the host's answer through [`RelationOf`]: the framework never names a faction, family or
//!   job system. `owner` is the spec's "self".
//! - **Lookup** ([`ConcernRules::rung`]): the exact `known`/`unknown` row, else the `any` row, else
//!   [`Rung::Ignore`] (a missing row is no reaction, never an error).
//! - **Defaults**: rows in [`crate::DEFAULT_CONCERNS`] beside the kinds they answer (`superfargoth/base/framework/records/sf_ai_concerns.ron`),
//!   neutral Guess values tuned in play; the game's base mod patches them.
//! - **Table** ([`ConcernRules::from_db`]): concern kinds resolve through the loaded [`ConcernFeeds`]; a row with
//!   an unknown kind or a malformed id is refused with an error line and skipped, the rest load.
//!
//! Bevy-free, never names a game.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use sf_ids::ActorKey;
use sf_records::RecordDb;

use crate::concern::Concern;
use crate::concern_feed::ConcernFeeds;
use crate::ids::ConcernKindId;
use crate::temperament::{TemperamentId, Temperaments};

/// `sf_records` kind of the concern → rung rows.
pub const CONCERN_RULE_KIND: &str = "sf.ai.concern_rule";

/// The response ladder, cheapest first (world-reactions.md "Pipeline" 5); `Ord` follows the ladder.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rung {
    /// No reaction.
    #[default]
    Ignore,
    /// Look at it, keep doing what it does.
    Glance,
    /// Say something about it (a bark cue).
    Bark,
    /// Go there, look, search a while, return.
    Investigate,
    /// Demand the culprit undo it (a dialogue).
    Confront,
    /// Run to a guard or alarm and report it.
    Report,
    /// Put it right (relight, close, put back).
    Tidy,
    /// Get away from it.
    Flee,
}

impl Rung {
    /// Every rung, cheapest first.
    pub const ALL: [Self; 8] = [
        Self::Ignore,
        Self::Glance,
        Self::Bark,
        Self::Investigate,
        Self::Confront,
        Self::Report,
        Self::Tidy,
        Self::Flee,
    ];

    /// Its place on the ladder (`Ignore` 0 ... `Flee` 7), the `notice.rung` drive input.
    #[must_use]
    pub fn index(self) -> u8 {
        // Bounded by `ALL`'s length (8).
        Self::ALL.iter().position(|&r| r == self).and_then(|i| u8::try_from(i).ok()).unwrap_or(0)
    }
}

/// The observer's relation to a concern (module docs; the host decides through [`RelationOf`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ConcernRelation {
    /// The observer owns the object (the spec's "self").
    Owner,
    /// Family or household of the owner.
    Kin,
    /// The owner employs the observer.
    Employer,
    /// The owner is of the observer's faction.
    Faction,
    /// No tie.
    Stranger,
    /// The observer keeps the peace here, whoever owns it.
    Guard,
}

impl ConcernRelation {
    /// Every relation, in `Ord` order.
    pub const ALL: [Self; 6] = [Self::Owner, Self::Kin, Self::Employer, Self::Faction, Self::Stranger, Self::Guard];

    /// Its name in record ids.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Kin => "kin",
            Self::Employer => "employer",
            Self::Faction => "faction",
            Self::Stranger => "stranger",
            Self::Guard => "guard",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|r| r.name() == s)
    }
}

/// The host's hook: how `observer` relates to `concern` (its object's owner, or the actor it is about), and
/// (`AI49`) the temperament it picked for `observer` ([`crate::Temperaments::pick`]; none by default).
pub trait RelationOf {
    fn relation(&self, observer: ActorKey, concern: &Concern) -> ConcernRelation;

    fn temperament(&self, _observer: ActorKey) -> Option<TemperamentId> {
        None
    }
}

/// The framework's default hook (`AI21`): the observer owns what [`Concern::owner`] names, and is a
/// stranger to everything else. A game with households, employers, factions or guards replaces it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnerOrStranger;

impl RelationOf for OwnerOrStranger {
    fn relation(&self, observer: ActorKey, concern: &Concern) -> ConcernRelation {
        if concern.owner == Some(observer) { ConcernRelation::Owner } else { ConcernRelation::Stranger }
    }
}

/// An `sf.ai.concern_rule` record (the key is its id, module docs).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConcernRuleDef {
    pub rung: Rung,
}

/// Which culprit knowledge a row answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Knowledge {
    Known,
    Unknown,
    Any,
}

/// The loaded rows (module docs).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConcernRules {
    rows: BTreeMap<(ConcernKindId, ConcernRelation, Knowledge), Rung>,
    temperaments: Temperaments,
}

impl ConcernRules {
    /// The rows of `db` whose kinds `feeds` knows; the second value lists the refused rows' errors.
    #[must_use]
    pub fn from_db(db: &RecordDb, feeds: &ConcernFeeds) -> (Self, Vec<String>) {
        let mut errors = Vec::new();
        let mut rows = BTreeMap::new();
        for (id, def) in db.iter::<ConcernRuleDef>() {
            match parse_key(id.as_str(), feeds) {
                Ok(key) => {
                    rows.insert(key, def.rung);
                }
                Err(e) => errors.push(format!("{CONCERN_RULE_KIND} {}: {e}; ignored", id.as_str())),
            }
        }
        let (temperaments, t_errors) = Temperaments::from_db(db);
        errors.extend(t_errors);
        (Self { rows, temperaments }, errors)
    }

    /// The framework defaults alone ([`crate::DEFAULT_CONCERNS`]).
    ///
    /// # Panics
    /// The shipped file does not load (tests check it does).
    #[must_use]
    pub fn defaults() -> Self {
        let mut db = RecordDb::new();
        crate::register_concern_kinds(&mut db).expect("fresh db");
        let source = db.add_source("sf_ai defaults", &[]);
        let outcome = crate::apply_default_concerns(&mut db, source).expect("the shipped concerns.ron parses");
        assert!(outcome.errors.is_empty(), "concerns.ron: {:?}", outcome.errors);
        let (feeds, _) = ConcernFeeds::from_db(&db);
        Self::from_db(&db, &feeds).0
    }

    /// The rung for a concern of `kind` seen by an observer of `relation` who does or does not know the
    /// culprit: the exact row, else the `any` row, else [`Rung::Ignore`].
    #[must_use]
    pub fn rung(&self, kind: ConcernKindId, relation: ConcernRelation, culprit_known: bool) -> Rung {
        let exact = if culprit_known { Knowledge::Known } else { Knowledge::Unknown };
        self.rows
            .get(&(kind, relation, exact))
            .or_else(|| self.rows.get(&(kind, relation, Knowledge::Any)))
            .copied()
            .unwrap_or_default()
    }

    /// [`Self::rung`] for `observer` and `concern`: the relation from the host, culprit known when
    /// `observer` witnessed it ([`Concern::knows_culprit`]), then the observer's temperament (`AI49`,
    /// [`RelationOf::temperament`]).
    #[must_use]
    pub fn rung_for(&self, observer: ActorKey, concern: &Concern, host: &impl RelationOf) -> Rung {
        let rung = self.rung(concern.kind, host.relation(observer, concern), concern.knows_culprit(observer));
        self.temperaments.apply(host.temperament(observer), rung)
    }

    /// The loaded temperaments (`AI49`), for the host's picks.
    #[must_use]
    pub fn temperaments(&self) -> &Temperaments {
        &self.temperaments
    }

    /// The number of rows loaded.
    #[must_use]
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// No rows (every concern is ignored).
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

/// `<kind>.<relation>.<known|unknown|any>`; the kind may itself hold dots, so the last two parts are split off.
fn parse_key(id: &str, feeds: &ConcernFeeds) -> Result<(ConcernKindId, ConcernRelation, Knowledge), String> {
    let mut parts = id.rsplitn(3, '.');
    let (Some(known), Some(relation), Some(kind)) = (parts.next(), parts.next(), parts.next()) else {
        return Err("id is not <kind>.<relation>.<known|unknown|any>".to_owned());
    };
    let known = match known {
        "known" => Knowledge::Known,
        "unknown" => Knowledge::Unknown,
        "any" => Knowledge::Any,
        other => return Err(format!("{other:?} is not known, unknown or any")),
    };
    let relation = ConcernRelation::parse(relation).ok_or_else(|| format!("unknown relation {relation:?}"))?;
    let kind = feeds.kind(kind).ok_or_else(|| format!("unknown concern kind {kind:?}"))?;
    Ok((kind, relation, known))
}
