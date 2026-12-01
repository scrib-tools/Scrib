//! The crime record (crime.md "Jurisdictions, bounty and heat" fairness, "Prompt and HUD"; LW17):
//! why each bounty was charged, for the stats screen and the journal.
//!
//! Built from one player's `sf_crime::PlayerLaw` (its per-jurisdiction `CrimeLedger`s) and the
//! game's bounty per jurisdiction (counters are the game's stats, so the caller passes them in).
//! Two `sf_ui` view-models:
//!
//! - [`BountyRow`] (`crime.bounty`): every jurisdiction where the player has a bounty or a sum
//!   held back by a described (not yet identified) report; the current one first.
//! - [`CrimeRow`] (`crime.cause`): one row per reported crime (`CrimeId`): what, where, which item,
//!   who reported it and whether it is charged, held or paid. The stats screen binds the open
//!   ones ([`CrimeRow::open`]), the journal all of them, newest first.
//!
//! Crimes only seen by witnesses who did not know the player (`Recognition::Unknown`) charge
//! nothing and are not listed. Names come from [`CrimeLabels`] (the adapter, Fluent behind it);
//! status and recognition are keys (`charged`, `held`, `paid`; `identified`, `description`) the
//! screen localises.

use std::collections::BTreeMap;

use sf_crime::{BountyCause, CrimeId, CrimeLedger, JurisdictionId, PlaceView, PlayerLaw, Recognition};
use sf_rpg::{ActorKey, RecordId};
use sf_ui::{UiValue, ViewModel};

/// Adapter hook: display text for the crime record.
pub trait CrimeLabels {
    /// A jurisdiction's name; `None` shows the id.
    fn jurisdiction_name(&self, jurisdiction: &JurisdictionId) -> Option<String>;

    /// An offence kind's name (`crime.offence` record); `None` shows the id.
    fn offence_name(&self, kind: &RecordId) -> Option<String>;

    /// An item's name; `None` shows the id.
    fn item_name(&self, item: &RecordId) -> Option<String>;

    /// Who reported it (an NPC's name, or the screen's "a witness" text for a gone actor).
    fn actor_name(&self, actor: ActorKey) -> String;

    /// Where it happened (cell or region name).
    fn place_name(&self, place: &PlaceView) -> String;

    /// When it was reported, from the host tick (the calendar is the adapter's).
    fn when(&self, tick: u64) -> String;
}

/// Where a crime's bounty stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CrimeStatus {
    /// In the bounty: an identifying report reached the law.
    Charged,
    /// Waiting in the ledger until a guard identifies the player from the description.
    Held,
    /// Paid by fine, jail or a pardon.
    Paid,
}

impl CrimeStatus {
    /// The key screens localise.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Charged => "charged",
            Self::Held => "held",
            Self::Paid => "paid",
        }
    }
}

/// One jurisdiction with a bounty or a held sum.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BountyRow {
    pub jurisdiction: JurisdictionId,
    pub name: String,
    pub bounty: i32,
    /// Sums held back by described reports.
    pub held: i32,
    /// Unpaid crimes listed for it.
    pub crimes: u32,
    /// The player is in it now.
    pub current: bool,
}

impl ViewModel for BountyRow {
    const KIND: &'static str = "crime.bounty";

    fn fields() -> &'static [&'static str] {
        &["id", "name", "bounty", "held", "crimes", "current"]
    }

    fn field(&self, name: &str) -> Option<UiValue> {
        Some(match name {
            "id" => self.jurisdiction.0.as_str().into(),
            "name" => self.name.as_str().into(),
            "bounty" => self.bounty.into(),
            "held" => self.held.into(),
            "crimes" => self.crimes.into(),
            "current" => self.current.into(),
            _ => return None,
        })
    }
}

/// One reported crime and why it costs (or cost) the player.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrimeRow {
    pub jurisdiction: JurisdictionId,
    pub jurisdiction_name: String,
    pub crime: CrimeId,
    pub kind: RecordId,
    pub offence: String,
    pub item: Option<String>,
    pub place: String,
    /// Every witness who reported it knowing the player, first delivery first.
    pub reporters: Vec<String>,
    /// The best recognition among them.
    pub recognition: Recognition,
    pub status: CrimeStatus,
    /// The first counting report's tick, and its text.
    pub tick: u64,
    pub when: String,
}

impl CrimeRow {
    /// Still on the player's record (charged or held): the stats screen's filter.
    #[must_use]
    pub fn open(&self) -> bool {
        self.status != CrimeStatus::Paid
    }
}

impl ViewModel for CrimeRow {
    const KIND: &'static str = "crime.cause";

    fn fields() -> &'static [&'static str] {
        &[
            "jurisdiction", "jurisdiction_name", "crime", "offence", "item", "place", "reporter", "more_reporters",
            "recognition", "status", "open", "tick", "when",
        ]
    }

    fn field(&self, name: &str) -> Option<UiValue> {
        Some(match name {
            "jurisdiction" => self.jurisdiction.0.as_str().into(),
            "jurisdiction_name" => self.jurisdiction_name.as_str().into(),
            "crime" => UiValue::Int(i64::try_from(self.crime.0).unwrap_or(i64::MAX)),
            "offence" => self.offence.as_str().into(),
            "item" => self.item.as_deref().map_or(UiValue::None, Into::into),
            "place" => self.place.as_str().into(),
            "reporter" => self.reporters.first().map_or(UiValue::None, |r| r.as_str().into()),
            "more_reporters" => u32::try_from(self.reporters.len().saturating_sub(1)).unwrap_or(u32::MAX).into(),
            "recognition" => recognition_key(self.recognition).into(),
            "status" => self.status.key().into(),
            "open" => self.open().into(),
            "tick" => UiValue::Int(i64::try_from(self.tick).unwrap_or(i64::MAX)),
            "when" => self.when.as_str().into(),
            _ => return None,
        })
    }
}

/// The key screens localise for a listed crime's recognition.
#[must_use]
pub const fn recognition_key(r: Recognition) -> &'static str {
    match r {
        Recognition::Unknown => "unknown",
        Recognition::Description => "description",
        Recognition::Identified => "identified",
    }
}

/// The whole record: bind [`bounties`](Self::bounties) and [`crimes`](Self::crimes) to `ListModel`s.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrimeRecord {
    /// Current jurisdiction first, then by bounty (highest first), then by name.
    pub bounties: Vec<BountyRow>,
    /// Newest first.
    pub crimes: Vec<CrimeRow>,
}

/// Builds the record from `law` and the game's `bounties` per jurisdiction (counters it keeps;
/// a jurisdiction missing there has 0). `current` is the jurisdiction the player stands in.
#[must_use]
pub fn crime_record(
    law: &PlayerLaw,
    bounties: &[(JurisdictionId, i32)],
    current: Option<&JurisdictionId>,
    labels: &dyn CrimeLabels,
) -> CrimeRecord {
    let mut totals: BTreeMap<&JurisdictionId, (i32, i32, u32)> = BTreeMap::new();
    for (j, b) in bounties {
        totals.entry(j).or_default().0 = *b;
    }
    let mut crimes = Vec::new();
    for (j, ledger) in &law.crime {
        let held = ledger.held.iter().fold(0_i32, |s, (_, v)| s.saturating_add(*v));
        let jname = jurisdiction_name(labels, j);
        let rows = crime_rows(j, &jname, ledger, labels);
        let open = u32::try_from(rows.iter().filter(|r| r.open()).count()).unwrap_or(u32::MAX);
        let t = totals.entry(j).or_default();
        t.1 = t.1.saturating_add(held);
        t.2 = t.2.saturating_add(open);
        crimes.extend(rows);
    }
    crimes.sort_by(|a, b| b.tick.cmp(&a.tick).then_with(|| a.jurisdiction.cmp(&b.jurisdiction)).then(b.crime.cmp(&a.crime)));

    let mut rows: Vec<BountyRow> = totals
        .into_iter()
        .filter(|(_, (bounty, held, _))| *bounty > 0 || *held > 0)
        .map(|(j, (bounty, held, crimes))| BountyRow {
            jurisdiction: j.clone(),
            name: jurisdiction_name(labels, j),
            bounty,
            held,
            crimes,
            current: current == Some(j),
        })
        .collect();
    rows.sort_by(|a, b| b.current.cmp(&a.current).then(b.bounty.cmp(&a.bounty)).then_with(|| a.name.cmp(&b.name)));
    CrimeRecord { bounties: rows, crimes }
}

/// One row per crime id with a report that knew the player, in first-delivery order.
fn crime_rows(j: &JurisdictionId, jname: &str, ledger: &CrimeLedger, labels: &dyn CrimeLabels) -> Vec<CrimeRow> {
    let mut by_id: Vec<(CrimeId, Vec<&BountyCause>)> = Vec::new();
    for c in ledger.causes.iter().filter(|c| c.recognition != Recognition::Unknown) {
        match by_id.iter_mut().find(|(id, _)| *id == c.crime) {
            Some((_, list)) => list.push(c),
            None => by_id.push((c.crime, vec![c])),
        }
    }
    by_id
        .into_iter()
        .map(|(id, causes)| {
            let first = causes[0];
            let status = if ledger.is_pardoned(id) {
                CrimeStatus::Paid
            } else if ledger.held.iter().any(|(h, _)| *h == id) {
                CrimeStatus::Held
            } else {
                CrimeStatus::Charged
            };
            let mut keys: Vec<ActorKey> = Vec::new();
            for c in &causes {
                if !keys.contains(&c.reporter) {
                    keys.push(c.reporter);
                }
            }
            let reporters = keys.into_iter().map(|k| labels.actor_name(k)).collect();
            CrimeRow {
                jurisdiction: j.clone(),
                jurisdiction_name: jname.to_owned(),
                crime: id,
                kind: first.kind.clone(),
                offence: labels.offence_name(&first.kind).unwrap_or_else(|| first.kind.as_str().to_owned()),
                item: first.item.as_ref().map(|i| labels.item_name(i).unwrap_or_else(|| i.as_str().to_owned())),
                place: labels.place_name(&first.place),
                reporters,
                recognition: causes.iter().map(|c| c.recognition).max().unwrap_or_default(),
                status,
                tick: first.tick,
                when: labels.when(first.tick),
            }
        })
        .collect()
}

fn jurisdiction_name(labels: &dyn CrimeLabels, j: &JurisdictionId) -> String {
    labels.jurisdiction_name(j).unwrap_or_else(|| j.0.as_str().to_owned())
}
