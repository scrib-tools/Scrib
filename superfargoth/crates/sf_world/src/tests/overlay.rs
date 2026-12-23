use glam::{DVec3, Quat};
use sf_coords::WorldPos;

use super::{models, placement, ws};
use crate::*;

fn cell_ids(o: &PlacementOverlay, world: &str, page: &IndexPage, cell: glam::IVec3) -> Vec<PlacementId> {
    let indexed = page.cell(cell).map_or(&[][..], |c| &c.placements[..]);
    o.apply(&ws(world), page.partition, cell, indexed).iter().map(|p| p.placement.id).collect()
}

#[test]
fn overlay_removes_moves_and_spawns() {
    let params = IndexParams::default();
    let a = placement("a", DVec3::new(10.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let b = placement("b", DVec3::new(20.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let c = placement("c", DVec3::new(30.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let far = placement("far", DVec3::new(150.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Static);
    let (pages, _) = build_pages(&params, vec![a.clone(), b.clone(), c.clone(), far.clone()], &models);
    let page = &pages[0];
    let home = params.partition.cell_of(a.transform.pos);
    let next = params.partition.cell_of(far.transform.pos);
    assert_ne!(home, next);

    let mut o = PlacementOverlay::new();
    o.remove(b.id);
    // c moves into the next cell.
    let to = Location::new(ws("world"), WorldPos::from_f64(DVec3::new(140.0, 1.0, 12.0)));
    o.move_to(&c, &to, Quat::from_rotation_y(1.0));
    let spawned = o.spawn(ws("world"), placement("ignored", DVec3::new(12.0, 1.0, 12.0), None, PlacementClass::Dynamic));
    o.set_state(a.id, "inventory", vec![1, 2, 3]);

    assert_eq!(cell_ids(&o, "world", page, home), vec![a.id, spawned]);
    let mut next_ids = vec![far.id, c.id];
    assert_eq!(cell_ids(&o, "world", page, next), next_ids);
    // Other worldspaces never see them.
    assert_eq!(cell_ids(&o, "other", page, next), vec![far.id]);
    assert_eq!(o.state(a.id, "inventory"), Some(&[1, 2, 3][..]));
    assert_eq!(o.states(a.id).count(), 1);
    o.set_state(c.id, "physics", vec![4]);
    assert_eq!(o.states_of("inventory").collect::<Vec<_>>(), vec![(a.id, &[1, 2, 3][..])]);
    assert_eq!(o.states_of("physics").collect::<Vec<_>>(), vec![(c.id, &[4][..])]);
    assert_eq!(o.states_of("door").count(), 0);
    assert!(o.is_removed(b.id) && o.is_spawned(spawned));

    // Round trip through save bytes.
    let back = PlacementOverlay::from_bytes(&o.to_bytes()).unwrap();
    assert_eq!(back, o);

    // Moving c into another worldspace takes it out of this one.
    o.move_to(&c, &Location::new(ws("cave"), WorldPos::ORIGIN), Quat::IDENTITY);
    next_ids.pop();
    assert_eq!(cell_ids(&o, "world", page, next), next_ids);
    assert_eq!(o.placed(c.id).unwrap().0, &ws("cave"));
    // A removed spawned object is forgotten; ids are never reused.
    o.remove(spawned);
    assert!(!o.is_spawned(spawned) && !o.is_removed(spawned));
    let again = o.spawn(ws("world"), placement("x", DVec3::ZERO, None, PlacementClass::Dynamic));
    assert_ne!(again, spawned);
    // Placing a removed object restores it.
    o.place(ws("world"), b.clone());
    assert!(!o.is_removed(b.id));
    assert!(cell_ids(&o, "world", page, home).contains(&b.id));
}

#[test]
fn overlay_buckets_work_for_every_partition() {
    let p = placement("p", DVec3::new(700.0, 5.0, -300.0), None, PlacementClass::Dynamic);
    let mut o = PlacementOverlay::new();
    o.place(ws("w"), p.clone());
    for partition in [Partition::Grid { shift: -2 }, Partition::Grid { shift: 0 }, Partition::Grid { shift: 2 }, Partition::Single] {
        let cell = partition.cell_of(p.transform.pos);
        let got = o.apply(&ws("w"), partition, cell, &[]);
        assert_eq!(got.len(), 1, "{partition:?}");
        assert_eq!(got[0].radius, 0.0);
        if partition != Partition::Single {
            assert!(o.apply(&ws("w"), partition, cell + glam::IVec3::X, &[]).is_empty());
        }
    }
}

/// `IN15a`: a delta's window, `born <= now` and `now - born >= ttl`; a clock set back never expires it.
#[test]
fn a_delta_expires_once_its_window_has_passed() {
    let d = Delta { class: ResetClass::Broken, born_ms: 1_000 };
    assert!(!d.expired(1_999, 1_000));
    assert!(d.expired(2_000, 1_000));
    assert!(d.expired(u64::MAX, 1_000));
    assert!(!d.expired(999, 0), "stamped after now");
    assert!(d.expired(1_000, 0));
    // Ids round trip; an unknown id (a newer build's class) is pinned.
    for c in ResetClass::ALL {
        assert_eq!(ResetClass::from_id(c.id()), c);
    }
    assert_eq!(ResetClass::from_id(200), ResetClass::Pinned);
}

/// `mark_change`: a dropped (spawned, unstamped) item is never stamped by a change, so a reset never forgets it.
#[test]
fn a_change_never_stamps_a_spawned_placement_that_has_no_stamp_except_a_spill() {
    let mut o = PlacementOverlay::new();
    let dropped = o.spawn(ws("world"), placement("dropped", DVec3::new(1.0, 1.0, 1.0), None, PlacementClass::Dynamic));
    for class in [ResetClass::State, ResetClass::Broken, ResetClass::Burnt] {
        assert!(!o.mark_change(dropped, class, 5));
        assert_eq!(o.delta(dropped), None, "{class:?}");
    }
    // A spill takes its first stamp; later changes restamp it.
    assert!(o.mark_change(dropped, ResetClass::Ephemeral, 5));
    assert_eq!(o.delta(dropped).map(|d| d.class), Some(ResetClass::Ephemeral));
    assert!(o.mark_change(dropped, ResetClass::Broken, 9));
    // An authored placement is stamped by any class.
    let authored = placement("authored", DVec3::new(2.0, 1.0, 1.0), None, PlacementClass::Dynamic);
    assert!(o.mark_change(authored.id, ResetClass::State, 5));
    assert_eq!(o.delta(authored.id).map(|d| d.class), Some(ResetClass::State));
}

/// `IN15a`: a cell load resets the cell's stamped deltas whose window passed, whole, and nothing
/// else: a broken (removed) crate comes back, a moved chair goes home, a spawned item is
/// forgotten, a door's state blob is cleared; unstamped, pinned and other-cell changes stay.
#[test]
fn reconcile_resets_the_cell_s_expired_deltas_whole_and_nothing_else() {
    const HOUR: u64 = 3_600_000;
    let params = IndexParams::default();
    let crate_ = placement("crate", DVec3::new(10.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let chair = placement("chair", DVec3::new(20.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let door = placement("door", DVec3::new(30.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Door);
    let taken = placement("taken", DVec3::new(40.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let far = placement("far", DVec3::new(150.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let all = vec![crate_.clone(), chair.clone(), door.clone(), taken.clone(), far.clone()];
    let (pages, _) = build_pages(&params, all, &models);
    let page = &pages[0];
    let home = params.partition.cell_of(crate_.transform.pos);
    let next = params.partition.cell_of(far.transform.pos);
    let indexed = |cell| page.cell(cell).map_or(&[][..], |c| &c.placements[..]);

    let mut o = PlacementOverlay::new();
    o.remove(crate_.id);
    o.mark(crate_.id, ResetClass::Broken, 0);
    o.set_state(crate_.id, "destruct", vec![9]);
    o.move_to(&chair, &Location::new(ws("world"), WorldPos::from_f64(DVec3::new(12.0, 1.0, 14.0))), Quat::IDENTITY);
    o.mark(chair.id, ResetClass::Broken, 0);
    let junk = o.spawn(ws("world"), placement("junk", DVec3::new(14.0, 1.0, 12.0), None, PlacementClass::Dynamic));
    o.mark(junk, ResetClass::Ephemeral, 0);
    o.set_state(door.id, "door", vec![1]);
    o.mark(door.id, ResetClass::State, 0);
    o.remove(taken.id); // unstamped: never resets
    o.remove(far.id);
    o.mark(far.id, ResetClass::Broken, 0); // another cell
    // Pinned clears a stamp.
    o.mark(far.id, ResetClass::Pinned, 0);
    assert_eq!(o.delta(far.id), None);
    o.mark(far.id, ResetClass::Broken, 0);

    // Broken 240 h, ephemeral 24 h, door state 12 h; the round trip keeps every stamp.
    let ttl = |_: PlacementId, d: Delta| match d.class {
        ResetClass::Broken => Some(240 * HOUR),
        ResetClass::Ephemeral => Some(24 * HOUR),
        ResetClass::State => Some(12 * HOUR),
        _ => None,
    };
    let back = PlacementOverlay::from_bytes(&o.to_bytes()).unwrap();
    assert_eq!(back, o);
    assert_eq!(back.delta(junk), Some(Delta { class: ResetClass::Ephemeral, born_ms: 0 }));
    let mut o = back;

    // 11 h: nothing due.
    assert!(o.reconcile(&ws("world"), page.partition, home, indexed(home), 11 * HOUR, ttl).is_empty());
    // 30 h: the door's state and the junk reset; the crate stays broken, the chair moved.
    let mut want = vec![door.id, junk];
    want.sort_unstable();
    assert_eq!(o.reconcile(&ws("world"), page.partition, home, indexed(home), 30 * HOUR, ttl), want);
    assert_eq!(o.state(door.id, "door"), None);
    assert!(!o.is_spawned(junk) && o.placed(junk).is_none());
    assert!(o.is_removed(crate_.id) && o.placed(chair.id).is_some());
    // Another worldspace's load touches nothing.
    assert!(o.reconcile(&ws("other"), page.partition, home, &[], 300 * HOUR, ttl).is_empty());
    // 240 h: the crate comes back with no state, the chair goes home; the taken one and the other
    // cell's crate stay.
    let mut want = vec![crate_.id, chair.id];
    want.sort_unstable();
    assert_eq!(o.reconcile(&ws("world"), page.partition, home, indexed(home), 240 * HOUR, ttl), want);
    let ids: Vec<PlacementId> = o.apply(&ws("world"), page.partition, home, indexed(home)).iter().map(|p| p.placement.id).collect();
    let mut authored = vec![crate_.id, chair.id, door.id];
    authored.sort_unstable();
    let mut got = ids.clone();
    got.sort_unstable();
    assert_eq!(got, authored, "the cell loads as authored, minus the taken one");
    assert_eq!(o.state(crate_.id, "destruct"), None);
    assert!(o.is_removed(taken.id) && o.is_removed(far.id));
    assert_eq!(o.deltas().map(|(id, _)| id).collect::<Vec<_>>(), vec![far.id]);
    // Its own cell's load brings the far crate back.
    assert_eq!(o.reconcile(&ws("world"), page.partition, next, indexed(next), 240 * HOUR, ttl), vec![far.id]);
    assert_eq!(o.deltas().count(), 0);
}

/// `IN15c1`: over the per-cell cap, a cell load resets the excess of its resettable deltas, junk
/// first, then the oldest; never-resetting ("never" window), pinned, unstamped and other-cell
/// changes are neither counted nor evicted.
#[test]
fn trim_resets_the_cell_s_excess_junk_first_then_the_oldest() {
    let params = IndexParams::default();
    let at = |x: f64| DVec3::new(x, 1.0, 10.0);
    let crate_ = placement("crate", at(10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let chair = placement("chair", at(20.0), Some("small.mesh"), PlacementClass::Dynamic);
    let door = placement("door", at(30.0), Some("small.mesh"), PlacementClass::Door);
    let stock = placement("stock", at(35.0), Some("small.mesh"), PlacementClass::Dynamic);
    let taken = placement("taken", at(40.0), Some("small.mesh"), PlacementClass::Dynamic);
    let far = placement("far", at(150.0), Some("small.mesh"), PlacementClass::Dynamic);
    let all = vec![crate_.clone(), chair.clone(), door.clone(), stock.clone(), taken.clone(), far.clone()];
    let (pages, _) = build_pages(&params, all, &models);
    let page = &pages[0];
    let home = params.partition.cell_of(crate_.transform.pos);
    let indexed = page.cell(home).map_or(&[][..], |c| &c.placements[..]);

    let mut o = PlacementOverlay::new();
    o.remove(crate_.id);
    o.mark(crate_.id, ResetClass::Broken, 0);
    o.move_to(&chair, &Location::new(ws("world"), WorldPos::from_f64(at(22.0))), Quat::IDENTITY);
    o.mark(chair.id, ResetClass::Broken, 20);
    o.set_state(door.id, "door", vec![1]);
    o.mark(door.id, ResetClass::State, 10);
    let junk = o.spawn(ws("world"), placement("junk", at(14.0), None, PlacementClass::Dynamic));
    o.mark(junk, ResetClass::Ephemeral, 50);
    o.remove(stock.id);
    o.mark(stock.id, ResetClass::Stock, 0);
    o.remove(taken.id);
    o.remove(far.id);
    o.mark(far.id, ResetClass::Broken, 0);
    // Stock never resets here, so it is neither counted nor evicted.
    let resets = |_: PlacementId, d: Delta| d.class != ResetClass::Stock;

    // Four resettable deltas: a cap of four or more trims nothing.
    assert!(o.trim(&ws("world"), page.partition, home, indexed, 4, resets).is_empty());
    // Cap two: the junk (newest, but junk), then the oldest, the crate (0), go; door (10) and chair (20) stay.
    let mut want = vec![junk, crate_.id];
    want.sort_unstable();
    assert_eq!(o.trim(&ws("world"), page.partition, home, indexed, 2, resets), want);
    assert!(!o.is_spawned(junk) && !o.is_removed(crate_.id) && o.delta(crate_.id).is_none());
    assert!(o.placed(chair.id).is_some() && o.state(door.id, "door").is_some());
    assert!(o.is_removed(stock.id) && o.is_removed(taken.id) && o.is_removed(far.id), "never, unstamped, other cell");
    // Again at the same cap: nothing more.
    assert!(o.trim(&ws("world"), page.partition, home, indexed, 2, resets).is_empty());
}

/// `IN15a`: an overlay saved before the deltas (format v1) still loads, with none.
#[test]
fn a_v1_overlay_loads_with_no_deltas() {
    /// A placement's state blobs by owner, as v1 stored them.
    type Owners = Vec<(String, Vec<u8>)>;
    #[derive(serde::Serialize)]
    struct V1 {
        header: codec::Header,
        removed: Vec<u128>,
        spawned: Vec<u128>,
        next_spawn: u64,
        state: Vec<(u128, Owners)>,
        strings: Vec<String>,
        placed: Vec<(u32, codec::PlacementRepr)>,
    }
    let v1 = V1 {
        header: codec::Header::with_version(*b"SFWO", 1),
        removed: vec![7],
        spawned: Vec::new(),
        next_spawn: 3,
        state: vec![(8, vec![("door".to_owned(), vec![1])])],
        strings: Vec::new(),
        placed: Vec::new(),
    };
    let o = PlacementOverlay::from_bytes(&postcard::to_stdvec(&v1).unwrap()).unwrap();
    assert!(o.is_removed(PlacementId(7)));
    assert_eq!(o.state(PlacementId(8), "door"), Some(&[1][..]));
    assert_eq!(o.deltas().count(), 0);
    // A version this build never wrote is refused.
    let v9 = V1 { header: codec::Header::with_version(*b"SFWO", 9), ..v1 };
    assert!(PlacementOverlay::from_bytes(&postcard::to_stdvec(&v9).unwrap()).is_err());
}

/// The overlay [`V2_BYTES`] was written from: one of everything v2 holds.
fn lived_in() -> PlacementOverlay {
    let mut o = PlacementOverlay::new();
    let chair = placement("chair", DVec3::new(20.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    o.remove(PlacementId(7));
    o.move_to(&chair, &Location::new(ws("world"), WorldPos::from_f64(DVec3::new(12.0, 1.0, 14.0))), Quat::IDENTITY);
    o.mark(chair.id, ResetClass::Broken, 1234);
    let cup = o.spawn(ws("cave"), placement("cup", DVec3::new(14.0, 1.0, 12.0), None, PlacementClass::Dynamic));
    o.set_state(cup, "physics", vec![4, 5]);
    o
}

/// [`lived_in`] as the last build that wrote format v2 saved it. Never regenerate it: players have these bytes.
const V2_BYTES: &str = "5346574f02010701c5aadc99aac5e3ac9ff69efcdee591cc8f8f030101c5aadc99aac5e3ac9ff69efcdee591cc8f8f03010770687973696373\
                        020405060463617665057468696e670363757005776f726c640563686169720a736d616c6c2e6d6573680200c5aadc99aac5e3ac9ff69efcde\
                        e591cc8f8f03010200000000000060410000803f000040410000000000000000000000000000803f00010003e8e4cb93a0c6a490d4a9dafbba\
                        a3958ecca703010406000000000040410000803f000060410000000000000000000000000000803f000100";
/// The rest of it: the reset stamps, which v1 did not have.
const V2_DELTAS: &str = "01e8e4cb93a0c6a490d4a9dafbbaa3958ecca70304d209";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

/// The saved bytes of the older formats: v1, then v2.
fn older_bytes() -> [Vec<u8>; 2] {
    let mut v1 = unhex(V2_BYTES);
    v1[4] = 1; // the version, after the magic
    [v1, unhex(&format!("{V2_BYTES}{V2_DELTAS}"))]
}

/// DQ-7: the bytes of older saves load whole, with nothing hidden; saved again they are format v3 and still the same.
#[test]
fn older_overlay_bytes_load_with_nothing_hidden() {
    let [v1, v2] = older_bytes();
    let chair = PlacementId::from_key("test", b"chair");
    let mut without_stamps = lived_in();
    without_stamps.mark(chair, ResetClass::Pinned, 0);
    for (bytes, want) in [(v1, without_stamps), (v2, lived_in())] {
        let o = PlacementOverlay::from_bytes(&bytes).unwrap();
        assert_eq!(o, want, "format v{}", bytes[4]);
        assert!(o.is_removed(PlacementId(7)) && o.placed(chair).is_some());
        assert_eq!(o.disabled().count(), 0);
        let again = o.to_bytes();
        assert_eq!(again[4], 3, "written as v3");
        assert_eq!(PlacementOverlay::from_bytes(&again).unwrap(), want);
    }
}

/// DQ-7: a blob cut short anywhere, of any format, and one of a format this build does not know (a newer build's) are
/// refused, never half read.
#[test]
fn a_cut_or_newer_overlay_is_refused() {
    let mut o = lived_in();
    assert!(o.set_disabled(PlacementId(9), true));
    let v3 = o.to_bytes();
    let [v1, v2] = older_bytes();
    for bytes in [&v1, &v2, &v3] {
        assert!(PlacementOverlay::from_bytes(bytes).is_ok());
        for end in 0..bytes.len() {
            assert!(PlacementOverlay::from_bytes(&bytes[..end]).is_err(), "v{} cut at {end} of {}", bytes[4], bytes.len());
        }
    }
    for version in [0, 4, 9] {
        let mut other = v3.clone();
        other[4] = version;
        let err = PlacementOverlay::from_bytes(&other).unwrap_err();
        assert!(matches!(err, CodecError::Version { found, expected: 3 } if found == u16::from(version)), "{err}");
    }
}

/// DQ-7: a hidden placement is left out of its cell and `hidden_in` lists it instead, authored, moved or spawned;
/// moving it, removing it and putting it back never show it, only `set_disabled(false)` does.
#[test]
fn a_hidden_placement_stays_hidden_wherever_it_goes_until_shown() {
    let params = IndexParams::default();
    let at = |x: f64| DVec3::new(x, 1.0, 10.0);
    let guard = placement("guard", at(10.0), None, PlacementClass::Actor);
    let lamp = placement("lamp", at(20.0), Some("small.mesh"), PlacementClass::Dynamic);
    let far = placement("far", at(150.0), None, PlacementClass::Dynamic);
    let (pages, _) = build_pages(&params, vec![guard.clone(), lamp.clone(), far.clone()], &models);
    let page = &pages[0];
    let (home, next) = (params.partition.cell_of(guard.transform.pos), params.partition.cell_of(far.transform.pos));
    let hidden = |o: &PlacementOverlay, world: &str, cell| {
        let indexed = page.cell(cell).map_or(&[][..], |c| &c.placements[..]);
        o.hidden_in(&ws(world), page.partition, cell, indexed)
    };
    let ids = |list: Vec<IndexedPlacement>| list.iter().map(|p| p.placement.id).collect::<Vec<_>>();
    let mut shown = vec![guard.id, lamp.id];
    shown.sort_unstable();
    let sorted = |mut v: Vec<PlacementId>| {
        v.sort_unstable();
        v
    };

    let mut o = PlacementOverlay::new();
    assert!(!o.set_disabled(guard.id, false), "it was shown already");
    assert!(o.set_disabled(guard.id, true));
    assert!(!o.set_disabled(guard.id, true), "hidden already: nothing changed");
    assert!(o.is_disabled(guard.id) && !o.is_removed(guard.id));
    assert_eq!(cell_ids(&o, "world", page, home), [lamp.id]);
    let indexed = page.cell(home).unwrap().placements.iter().find(|p| p.placement.id == guard.id).unwrap();
    assert_eq!(hidden(&o, "world", home), std::slice::from_ref(indexed), "as the index has it, its radius too");
    assert!(hidden(&o, "world", next).is_empty());

    // Moved while hidden: hidden in the cell it is in now, and nowhere else.
    let there = Location::new(ws("world"), WorldPos::from_f64(at(140.0)));
    o.move_to(&guard, &there, Quat::IDENTITY);
    assert_eq!(cell_ids(&o, "world", page, next), [far.id]);
    assert_eq!(cell_ids(&o, "world", page, home), [lamp.id]);
    assert!(hidden(&o, "world", home).is_empty());
    let in_next = hidden(&o, "world", next);
    assert_eq!((in_next[0].placement.transform.pos, in_next[0].radius, in_next.len()), (there.pos, 0.0, 1));
    // Back home, still hidden; saved and loaded, still hidden.
    o.place(ws("world"), guard.clone());
    assert_eq!(cell_ids(&o, "world", page, home), [lamp.id]);
    let mut o = PlacementOverlay::from_bytes(&o.to_bytes()).unwrap();
    assert_eq!(o.disabled().collect::<Vec<_>>(), [guard.id]);

    // Removed wins over hidden, and putting it back leaves it hidden.
    o.remove(guard.id);
    assert!(o.is_removed(guard.id) && o.is_disabled(guard.id));
    assert!(hidden(&o, "world", home).is_empty(), "nothing to show");
    o.set_disabled(guard.id, false);
    assert_eq!(cell_ids(&o, "world", page, home), [lamp.id], "shown again, but it is gone");
    o.set_disabled(guard.id, true);
    o.place(ws("world"), guard.clone());
    assert_eq!(cell_ids(&o, "world", page, home), [lamp.id]);
    assert!(o.set_disabled(guard.id, false));
    assert_eq!(sorted(cell_ids(&o, "world", page, home)), shown);
    assert!(hidden(&o, "world", home).is_empty());

    // A spawned one: hidden and shown the same way; once removed it is forgotten, flag included.
    let cup = o.spawn(ws("world"), placement("cup", at(12.0), None, PlacementClass::Dynamic));
    o.set_disabled(cup, true);
    assert_eq!(sorted(cell_ids(&o, "world", page, home)), shown);
    assert_eq!(ids(hidden(&o, "world", home)), [cup]);
    assert!(hidden(&o, "cave", home).is_empty(), "another worldspace");
    o.remove(cup);
    assert_eq!(o.disabled().count(), 0);
}

/// DQ-7: a reset undoes what the world may undo by itself. Who is hidden is the story's: an authored placement goes home
/// and stays hidden; a spawned one is forgotten, flag included.
#[test]
fn a_reset_never_shows_a_hidden_placement() {
    let params = IndexParams::default();
    let chair = placement("chair", DVec3::new(20.0, 1.0, 10.0), Some("small.mesh"), PlacementClass::Dynamic);
    let (pages, _) = build_pages(&params, vec![chair.clone()], &models);
    let page = &pages[0];
    let home = params.partition.cell_of(chair.transform.pos);
    let indexed = &page.cell(home).unwrap().placements[..];

    let mut o = PlacementOverlay::new();
    o.move_to(&chair, &Location::new(ws("world"), WorldPos::from_f64(DVec3::new(12.0, 1.0, 14.0))), Quat::IDENTITY);
    o.mark(chair.id, ResetClass::Broken, 0);
    let junk = o.spawn(ws("world"), placement("junk", DVec3::new(14.0, 1.0, 12.0), None, PlacementClass::Dynamic));
    o.mark(junk, ResetClass::Ephemeral, 0);
    o.set_disabled(chair.id, true);
    o.set_disabled(junk, true);

    assert_eq!(o.reconcile(&ws("world"), page.partition, home, indexed, 10, |_, _| Some(5)).len(), 2);
    assert!(o.placed(chair.id).is_none() && !o.is_spawned(junk));
    assert_eq!(o.disabled().collect::<Vec<_>>(), [chair.id]);
    assert!(cell_ids(&o, "world", page, home).is_empty());
    assert_eq!(o.hidden_in(&ws("world"), page.partition, home, indexed), indexed, "at its authored place");
}

/// An overlay from before a removal dropped the earlier stamp: a used and taken object's `State` stamp goes on load, a
/// break's stamp, a standing object's and a taken one's other classes stay.
#[test]
fn an_older_overlay_loses_the_state_stamp_of_what_was_taken() {
    let (taken, broken, open, late) = (PlacementId(1), PlacementId(2), PlacementId(3), PlacementId(4));
    let mut o = PlacementOverlay::new();
    for id in [taken, broken, late] {
        o.remove(id);
    }
    // What `remove` then left behind, as its bytes had it.
    o.mark(taken, ResetClass::State, 10);
    o.mark(broken, ResetClass::Broken, 20);
    o.mark(open, ResetClass::State, 30);
    o.mark(late, ResetClass::Burnt, 40);
    let back = PlacementOverlay::from_bytes(&o.to_bytes()).unwrap();
    assert!(back.is_removed(taken) && back.delta(taken).is_none(), "taken for good");
    for id in [broken, open, late] {
        assert_eq!(back.delta(id), o.delta(id));
    }
}

/// An object moved or used (stamped) and then taken stays taken; a removal stamped afterwards (a break) keeps its stamp.
#[test]
fn a_removal_drops_the_stamp_of_an_earlier_change() {
    let mut o = PlacementOverlay::new();
    let jug = placement("jug", DVec3::new(1.0, 0.0, 1.0), None, PlacementClass::Dynamic);
    o.mark(jug.id, ResetClass::State, 10);
    o.remove(jug.id);
    assert!(o.is_removed(jug.id) && o.delta(jug.id).is_none());
    assert!(o.mark_change(jug.id, ResetClass::Broken, 20));
    assert_eq!(o.delta(jug.id), Some(Delta { class: ResetClass::Broken, born_ms: 20 }));
}
