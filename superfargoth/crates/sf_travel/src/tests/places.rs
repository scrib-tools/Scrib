//! TV14: recall anchors and the nearest tagged place.

use std::collections::HashMap;

use super::*;

fn ws(name: &str) -> WorldspaceId {
    WorldspaceId::new(name)
}

fn at(w: &str, x: f32, z: f32) -> Location {
    Location::new(ws(w), WorldPos::new(IVec3::ZERO, Vec3::new(x, 0.0, z)))
}

fn place(id: &str, w: &str, x: f32, z: f32, tag: &str) -> Place {
    Place { id: RecordId::new(id), tags: vec![RecordId::new(tag)], pose: Pose { at: at(w, x, z), yaw: 0.0 } }
}

#[derive(Default)]
struct World {
    interiors: Vec<WorldspaceId>,
    places: HashMap<WorldspaceId, Vec<Place>>,
    doors: HashMap<WorldspaceId, Vec<Location>>,
}

impl World {
    fn add(&mut self, p: Place) {
        self.places.entry(p.pose.at.worldspace.clone()).or_default().push(p);
    }
}

impl PlaceWorld for World {
    fn is_interior(&self, w: &WorldspaceId) -> bool {
        self.interiors.contains(w)
    }
    fn places(&self, w: &WorldspaceId) -> &[Place] {
        self.places.get(w).map_or(&[], Vec::as_slice)
    }
    fn doors(&self, w: &WorldspaceId) -> Vec<Location> {
        self.doors.get(w).cloned().unwrap_or_default()
    }
}

fn tag() -> RecordId {
    RecordId::new("shrine")
}

#[expect(clippy::cast_possible_truncation, reason = "small test metres")]
fn ids(p: Option<Pose>) -> Option<f32> {
    p.map(|p| p.at.pos.to_f64().x as f32)
}

#[test]
fn exterior_nearest_by_each_metric_and_ties_by_id() {
    let mut w = World::default();
    // From (0,0): "far_x" is 60 m away on x only; "near" 50 m away diagonally in the next cell ring.
    w.add(place("far_x", "moonfold", 60.0, 0.0, "shrine"));
    w.add(place("near", "moonfold", 30.0, 40.0, "shrine"));
    w.add(place("untagged", "moonfold", 1.0, 1.0, "inn"));
    let from = at("moonfold", 0.0, 0.0);
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(30.0));
    // 50 m cells: far_x is ring 1, near and same_cell ring 0; in the ring the nearer one (49 m) wins.
    w.add(place("same_cell", "moonfold", 49.0, 0.0, "shrine"));
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::CellRing { cell_m: 50.0 }, 8)), Some(49.0));
    let mut w2 = World::default();
    w2.add(place("a_far_ring0", "moonfold", 49.0, 0.0, "shrine"));
    w2.add(place("b_near_ring1", "moonfold", -1.0, 0.0, "shrine"));
    // Euclid says b (1 m); the ring says a (cell 0) over b (cell -1).
    assert_eq!(ids(nearest_place(&w2, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(-1.0));
    assert_eq!(ids(nearest_place(&w2, &from, &tag(), PlaceMetric::CellRing { cell_m: 50.0 }, 8)), Some(49.0));
    // Tie on both: the lower id.
    let mut w3 = World::default();
    w3.add(place("b_twin", "moonfold", 10.0, 0.0, "shrine"));
    w3.add(place("a_twin", "moonfold", -10.0, 0.0, "shrine"));
    assert_eq!(ids(nearest_place(&w3, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(-10.0));
    assert_eq!(nearest_place(&w3, &from, &RecordId::new("none"), PlaceMetric::Euclid2d, 8), None);
}

#[test]
fn interior_own_places_win_then_doors_to_the_first_exterior() {
    let mut w = World { interiors: vec![ws("hall"), ws("cellar"), ws("tunnel")], ..World::default() };
    w.add(place("outside_near_hall", "moonfold", 500.0, 0.0, "shrine"));
    w.add(place("outside_far", "moonfold", 5000.0, 0.0, "shrine"));
    w.doors.insert(ws("hall"), vec![at("cellar", 0.0, 0.0), at("moonfold", 490.0, 0.0)]);
    let from = at("hall", 1.0, 1.0);
    // No tagged place anywhere inside: out through the exterior door, nearest to where it leads.
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(500.0));
    // The hall's own wins over the exterior.
    w.add(place("hall_altar", "hall", 5.0, 0.0, "shrine"));
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(5.0));
    // A visited interior's own tagged place is checked before going on to the exterior.
    let mut w = World { interiors: vec![ws("hall"), ws("cellar")], ..World::default() };
    w.add(place("cellar_altar", "cellar", 7.0, 0.0, "shrine"));
    w.add(place("outside", "moonfold", 500.0, 0.0, "shrine"));
    w.doors.insert(ws("hall"), vec![at("moonfold", 490.0, 0.0), at("cellar", 0.0, 0.0)]);
    w.doors.insert(ws("cellar"), vec![at("hall", 0.0, 0.0)]);
    // The exterior door is first in the list but the cellar is checked as the hop-1 interior... the walk
    // takes doors of a layer in order, so the exterior (hop 1) is reached first: documented order.
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(500.0));
    w.doors.insert(ws("hall"), vec![at("cellar", 0.0, 0.0)]);
    w.doors.insert(ws("cellar"), vec![at("hall", 0.0, 0.0), at("moonfold", 490.0, 0.0)]);
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 8)), Some(7.0));
}

#[test]
fn the_door_hop_limit_refuses() {
    let mut w = World { interiors: vec![ws("i0"), ws("i1"), ws("i2")], ..World::default() };
    w.add(place("outside", "moonfold", 10.0, 0.0, "shrine"));
    w.doors.insert(ws("i0"), vec![at("i1", 0.0, 0.0)]);
    w.doors.insert(ws("i1"), vec![at("i0", 0.0, 0.0), at("i2", 0.0, 0.0)]);
    w.doors.insert(ws("i2"), vec![at("moonfold", 9.0, 0.0)]);
    let from = at("i0", 0.0, 0.0);
    // i0 -> i1 -> i2 -> exterior: three doors.
    assert_eq!(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 2), None);
    assert_eq!(ids(nearest_place(&w, &from, &tag(), PlaceMetric::Euclid2d, 3)), Some(10.0));
}

#[test]
fn anchors_set_replace_the_oldest_and_recall_goes_without_followers_in_zero_ms() {
    let mut anchors = RecallAnchors::default();
    let p = PlayerId::HOST;
    assert_eq!(anchors.set(p, pose(1.0, 0.0), 2), []);
    assert_eq!(anchors.set(p, pose(2.0, 0.0), 2), []);
    let dropped = anchors.set(p, pose(3.0, 0.0), 2);
    assert_eq!(dropped, [RecallAnchor { player: p, at: pose(1.0, 0.0) }]);
    assert_eq!(anchors.newest(p, 0).unwrap().at, pose(3.0, 0.0));
    assert_eq!(anchors.newest(p, 1).unwrap().at, pose(2.0, 0.0));
    assert!(anchors.newest(p, 2).is_none());
    let other = PlayerId::new(1).unwrap();
    assert!(anchors.set(other, pose(9.0, 0.0), 1).is_empty(), "the cap is per player");

    let env = Env::new();
    let follow = [ActorKey(5)];
    let plan = plan_recall(&anchors, 1, &env.ctx(0, 1.0, 0), &request(&follow)).unwrap();
    assert_eq!(plan.effects[0], TravelEffect::Pay { amount: 0 });
    assert_eq!(
        plan.effects[2],
        TravelEffect::Teleport { to: pose(2.0, 0.0), with_followers: false, followers: vec![], ring_m: 1.5 }
    );
    assert_eq!(plan.effects[3], TravelEffect::SkipClock { ms: 0 });
    assert_eq!(plan_recall(&anchors, 5, &env.ctx(0, 1.0, 0), &request(&[])), Err(PlanError::Gone));

    // A blocked teleport refuses a recall too.
    let (profile, facts) = (GateProfile::all_on(), Facts { blocked: true, ..Facts::rich() });
    let gate = ProfileGate { profile: &profile, facts: &facts };
    let ctx = QuoteCtx { gate: &gate, ..env.ctx(0, 1.0, 0) };
    assert_eq!(plan_recall(&anchors, 0, &ctx, &request(&[])), Err(PlanError::Refused(Refusal::TeleportBlocked)));

    // Saved and loaded.
    let save = TravelSave::capture(&book(), &[], 0, anchors.as_slice());
    let (mut b, _) = TravelBook::build([]);
    let loaded = RecallAnchors::from_saved(save.apply(&mut b).unwrap().anchors);
    assert_eq!(loaded, anchors);
}

#[test]
fn anchor_and_door_tunables_follow_the_store() {
    let mut store = Tunables::default();
    TravelParams::register(&mut store).unwrap();
    let id = store.id_of(&ANCHORS_COUNT).unwrap();
    store.write(id, 3, SetBy::Mod).unwrap();
    let id = store.id_of(&MAX_DOOR_HOPS).unwrap();
    store.write(id, 2, SetBy::Mod).unwrap();
    let params = TravelParams::from_store(&store).unwrap();
    assert_eq!((params.anchors_count, params.max_door_hops), (3, 2));
    let mut anchors = RecallAnchors::default();
    for i in 0..5 {
        anchors.set(PlayerId::HOST, pose(i as f32, 0.0), params.anchors_count);
    }
    assert_eq!(anchors.of(PlayerId::HOST).count(), 3);
}
