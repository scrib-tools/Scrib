//! `sf/crime` (crime.md "Saves", crime-locks.md "Saves"), through the real section codec: law state
//! and the object overlay save and load byte-identically; a save from before the section loads as
//! content state; an unordered overlay and a newer `sf/crime` are refused, naming the section,
//! before anything applies. The shape golden is `tests/shapes/sf.crime.v2.json`
//! (`tests_formats.rs`).

use std::collections::BTreeMap;

use sf_coords::WorldPos;
use sf_crime::{
    CrimeLedger, CrimeSave, JailClock, JurisdictionId, LockState, ObjectLawSave, Owner, OwnerKey, Ownership, PlaceView,
    PlayerLaw, Sentence, StolenLedger, Taken,
};
use sf_records::RecordId;
use sf_rpg::{ActorKey, PlayerId, PlayerKey};
use sf_save::{SaveFile, SectionFlags};
use sf_world::PlacementId;

use crate::sections;
use crate::tests::{Crime, app, load, new_game, play, save, state, wire, with_extra};
use crate::{LoadError, LoadRequest, MigrateError, SaveRequest};

const ARRILLE: ActorKey = ActorKey(0x0bad_cafe_0000_0000_0000_0000_0000_0002);

fn law() -> CrimeSave {
    let mut stolen = StolenLedger::default();
    assert!(stolen.record_taken(Taken {
        item: RecordId::new("silver_cup"),
        owner: OwnerKey::Actor(ARRILLE),
        count: 2,
        day: 3,
        at: WorldPos::ORIGIN,
        currency: false,
        victim_dead: false,
    }));
    let place = PlaceView { worldspace: None, pos: WorldPos::ORIGIN };
    let sentence = Sentence {
        player: PlayerId::HOST,
        jurisdiction: JurisdictionId(RecordId::new("crime.jurisdiction.hlaalu")),
        days: 4,
        release_place: place,
        clock: JailClock::PassTime,
        served: false,
    };
    let player = PlayerLaw {
        stolen,
        crime: vec![(JurisdictionId(RecordId::new("crime.jurisdiction.hlaalu")), CrimeLedger::default())],
        reports: Vec::new(),
        sentence: Some(sentence),
        fights: vec![ARRILLE],
    };
    let lock = LockState { level: 30, locked: false, key: Some(RecordId::new("door_key")), hp: 60, broken: false, impossible: false };
    CrimeSave {
        players: BTreeMap::from([(PlayerKey(0x00c0_ffee), player)]),
        objects: vec![
            ObjectLawSave { object: PlacementId(10), lock: Some(lock), trap: None, ownership: None },
            ObjectLawSave {
                object: PlacementId(11),
                lock: None,
                trap: Some(None),
                ownership: Some(Ownership { owner: Owner::Faction { id: RecordId::new("guild"), min_rank: 2 }, lifted_by: None }),
            },
        ],
    }
}

#[test]
fn crime_state_round_trips_through_the_section_codec() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, y) = new_game(dir.path());
    play(&mut a, &y);
    a.world_mut().resource_mut::<Crime>().0 = law();
    let first = save(&mut a, SaveRequest::quick());
    let f = SaveFile::open(std::fs::read(&first.path).unwrap()).unwrap();
    let key = sections::key(sections::CRIME);
    assert_eq!(key.to_string(), "sf/crime");
    assert_eq!(f.entry(&key).unwrap().version, sections::CRIME_VERSION);

    let (mut b, _) = new_game(dir.path());
    load(&mut b, LoadRequest::path(&first.path)).unwrap();
    assert_eq!(b.world().resource::<Crime>().0, law());
    assert_eq!(state(&b), state(&a));
    let again = save(&mut b, SaveRequest::quick());
    let raw = |p: &std::path::Path| SaveFile::open(std::fs::read(p).unwrap()).unwrap().raw(&key).unwrap();
    assert_eq!(raw(&again.path), raw(&first.path));
}

#[test]
fn a_save_from_before_the_section_loads_as_content_state() {
    let dir = tempfile::tempdir().unwrap();
    let s2 = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/s2.sfsave");
    let f = SaveFile::open(std::fs::read(&s2).unwrap()).unwrap();
    assert!(f.entry(&sections::key(sections::CRIME)).is_none());
    let mut b = app(dir.path(), false);
    wire(&mut b);
    b.world_mut().resource_mut::<Crime>().0 = law();
    let report = load(&mut b, LoadRequest::path(&s2)).unwrap();
    assert!(report.dormant.is_empty(), "{report:?}");
    assert_eq!(b.world().resource::<Crime>().0, CrimeSave::default());
    let again = save(&mut b, SaveRequest::quick());
    assert!(SaveFile::open(std::fs::read(&again.path).unwrap()).unwrap().entry(&sections::key(sections::CRIME)).is_none());
}

#[test]
fn an_unordered_overlay_and_a_newer_sf_crime_are_refused_before_anything_applies() {
    let dir = tempfile::tempdir().unwrap();
    let (mut a, _) = new_game(dir.path());
    let mut bad = law();
    bad.objects.reverse();
    a.world_mut().resource_mut::<Crime>().0 = bad;
    let unordered = save(&mut a, SaveRequest::quick());
    let (mut b, _) = new_game(dir.path());
    b.world_mut().resource_mut::<Crime>().0 = law();
    let before = state(&b);
    let err = load(&mut b, LoadRequest::path(&unordered.path)).unwrap_err();
    assert!(err.to_string().contains("sf/crime"), "{err}");
    assert_eq!(state(&b), before);

    let (mut c, _) = new_game(dir.path());
    let base = save(&mut c, SaveRequest::quick());
    let key = sections::key(sections::CRIME);
    let newer = with_extra(&base.path, &[(key.clone(), sections::CRIME_VERSION + 1, SectionFlags::NONE, vec![0])]);
    let err = load(&mut b, LoadRequest::path(&newer)).unwrap_err();
    assert_eq!(
        err,
        LoadError::Migrate(MigrateError::TooNew { key, version: sections::CRIME_VERSION + 1, current: sections::CRIME_VERSION })
    );
    assert_eq!(state(&b), before);
}

/// A save from before v2 keeps its law; whom the law set on the player is not known in it.
#[test]
fn a_v1_sf_crime_loads_with_nobody_known_to_fight() {
    use sf_crime::save::legacy::v1;
    let dir = tempfile::tempdir().unwrap();
    let CrimeSave { players, objects } = law();
    let old_law = |PlayerLaw { stolen, crime, reports, sentence, .. }| v1::PlayerLaw { stolen, crime, reports, sentence };
    let old = v1::CrimeSave { players: players.into_iter().map(|(key, l)| (key, old_law(l))).collect(), objects };
    let (mut a, _) = new_game(dir.path());
    let base = save(&mut a, SaveRequest::quick());
    let file = with_extra(&base.path, &[(sections::key(sections::CRIME), 1, SectionFlags::NONE, sf_save::encode(&old))]);
    load(&mut a, LoadRequest::path(&file)).unwrap();
    let mut expected = law();
    expected.players.values_mut().for_each(|l| l.fights.clear());
    assert_eq!(a.world().resource::<Crime>().0, expected);
}
