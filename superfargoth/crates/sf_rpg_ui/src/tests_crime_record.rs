//! Crime record rows (LW17): exact rows from a player's ledgers and the game's bounties.

use sf_crime::{BountyCause, CrimeId, CrimeLedger, JurisdictionId, PlaceView, PlayerLaw, Recognition};
use sf_rpg::{ActorKey, RecordId};
use sf_ui::{UiValue, ViewModel};

use crate::{BountyRow, CrimeLabels, CrimeRow, CrimeStatus, crime_record};

const GUARD: ActorKey = ActorKey(4);
const PASSER: ActorKey = ActorKey(12);
const STRANGER: ActorKey = ActorKey(30);

struct Labels;

impl CrimeLabels for Labels {
    fn jurisdiction_name(&self, j: &JurisdictionId) -> Option<String> {
        match j.0.as_str() {
            "town_a" => Some("Town A".into()),
            "town_b" => Some("Town B".into()),
            _ => None,
        }
    }
    fn offence_name(&self, kind: &RecordId) -> Option<String> {
        (kind.as_str() == "theft").then(|| "Theft".into())
    }
    fn item_name(&self, item: &RecordId) -> Option<String> {
        (item.as_str() == "silver_cup").then(|| "Silver Cup".into())
    }
    fn actor_name(&self, actor: ActorKey) -> String {
        match actor {
            GUARD => "Guard".into(),
            PASSER => "Passer".into(),
            _ => "Someone".into(),
        }
    }
    fn place_name(&self, place: &PlaceView) -> String {
        format!("x{}", place.pos.local.x)
    }
    fn when(&self, tick: u64) -> String {
        format!("t{tick}")
    }
}

fn jur(id: &str) -> JurisdictionId {
    JurisdictionId(RecordId::new(id))
}

fn place(x: f32) -> PlaceView {
    let mut p = PlaceView { worldspace: None, pos: sf_coords::WorldPos::default() };
    p.pos.local.x = x;
    p
}

fn cause(crime: u64, kind: &str, reporter: ActorKey, recognition: Recognition, item: Option<&str>, x: f32, tick: u64) -> BountyCause {
    BountyCause {
        crime: CrimeId(crime),
        kind: RecordId::new(kind),
        reporter,
        place: place(x),
        item: item.map(RecordId::new),
        recognition,
        tick,
    }
}

fn law() -> PlayerLaw {
    let town_a = CrimeLedger {
        next_id: CrimeId(4),
        paid_through: CrimeId::NONE,
        causes: vec![
            // Crime 1: a theft two people reported knowing the player, a third did not.
            cause(1, "theft", GUARD, Recognition::Identified, Some("silver_cup"), 1.0, 10),
            cause(1, "theft", STRANGER, Recognition::Unknown, Some("silver_cup"), 1.0, 11),
            cause(1, "theft", PASSER, Recognition::Description, Some("silver_cup"), 1.0, 12),
            // Crime 2: an assault only described: the sum is held.
            cause(2, "assault", PASSER, Recognition::Description, None, 2.0, 20),
            // Crime 3: nobody knew who: charges nothing, not listed.
            cause(3, "theft", STRANGER, Recognition::Unknown, None, 3.0, 30),
        ],
        held: vec![(CrimeId(2), 25)],
    };
    let town_b = CrimeLedger {
        next_id: CrimeId(2),
        paid_through: CrimeId(1),
        causes: vec![cause(1, "theft", GUARD, Recognition::Identified, None, 4.0, 5)],
        held: Vec::new(),
    };
    PlayerLaw { crime: vec![(jur("town_a"), town_a), (jur("town_b"), town_b)], ..PlayerLaw::default() }
}

#[test]
fn record_lists_each_bounty_with_its_causes() {
    // Town B paid (0); the far fort's bounty came from a script, with no ledger.
    let bounties = [(jur("town_a"), 40), (jur("town_b"), 0), (jur("fort"), 100)];
    let rec = crime_record(&law(), &bounties, Some(&jur("town_a")), &Labels);

    assert_eq!(
        rec.bounties,
        vec![
            BountyRow { jurisdiction: jur("town_a"), name: "Town A".into(), bounty: 40, held: 25, crimes: 2, current: true },
            BountyRow { jurisdiction: jur("fort"), name: "fort".into(), bounty: 100, held: 0, crimes: 0, current: false },
        ]
    );

    let row = |j: &str, jn: &str, crime: u64, kind: &str, offence: &str, item: Option<&str>, x: &str, reporters: &[&str], recognition, status, tick: u64| CrimeRow {
        jurisdiction: jur(j),
        jurisdiction_name: jn.into(),
        crime: CrimeId(crime),
        kind: RecordId::new(kind),
        offence: offence.into(),
        item: item.map(Into::into),
        place: x.into(),
        reporters: reporters.iter().map(|r| (*r).to_owned()).collect(),
        recognition,
        status,
        tick,
        when: format!("t{tick}"),
    };
    assert_eq!(
        rec.crimes,
        vec![
            row("town_a", "Town A", 2, "assault", "assault", None, "x2", &["Passer"], Recognition::Description, CrimeStatus::Held, 20),
            row(
                "town_a",
                "Town A",
                1,
                "theft",
                "Theft",
                Some("Silver Cup"),
                "x1",
                &["Guard", "Passer"],
                Recognition::Identified,
                CrimeStatus::Charged,
                10,
            ),
            row("town_b", "Town B", 1, "theft", "Theft", None, "x4", &["Guard"], Recognition::Identified, CrimeStatus::Paid, 5),
        ]
    );
    assert_eq!(rec.crimes.iter().filter(|r| r.open()).count(), 2, "the stats screen shows the unpaid ones");
}

#[test]
fn rows_bind_their_fields() {
    let rec = crime_record(&law(), &[(jur("town_a"), 40)], None, &Labels);
    let b = &rec.bounties[0];
    assert!(!b.current);
    for f in BountyRow::fields() {
        assert!(b.field(f).is_some(), "bounty field {f}");
    }
    let theft = rec.crimes.iter().find(|r| r.crime == CrimeId(1) && r.jurisdiction == jur("town_a")).unwrap();
    for f in CrimeRow::fields() {
        assert!(theft.field(f).is_some(), "cause field {f}");
    }
    assert_eq!(theft.field("reporter"), Some(UiValue::Text("Guard".into())));
    assert_eq!(theft.field("more_reporters"), Some(UiValue::Int(1)));
    assert_eq!(theft.field("status"), Some(UiValue::Text("charged".into())));
    assert_eq!(theft.field("recognition"), Some(UiValue::Text("identified".into())));
    assert_eq!(theft.field("item"), Some(UiValue::Text("Silver Cup".into())));
    assert_eq!(theft.field("nope"), None);
}

#[test]
fn empty_law_and_no_bounty_is_an_empty_record() {
    let rec = crime_record(&PlayerLaw::default(), &[(jur("town_a"), 0)], Some(&jur("town_a")), &Labels);
    assert!(rec.bounties.is_empty() && rec.crimes.is_empty());
}
