//! `items.check` with its shapes shared: the same bytes as with a shape of its own for everybody.
#![allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::many_single_char_names)]

use std::collections::HashMap;

use glam::{IVec3, Quat};
use sf_bake::{Digest, Inputs, Store};
use sf_world::{Aabb, IndexCell, IndexedPlacement, Partition, PlacementId, RecordRef};

use super::*;

/// Products made beforehand, by step and subject.
type Products = Arc<HashMap<(&'static str, String), Vec<u8>>>;

struct StandIn(&'static str, Products);

impl Step for StandIn {
    fn id(&self) -> &'static str {
        self.0
    }
    fn version(&self) -> u32 {
        1
    }
    fn run(&self, subject: &str, _: &mut RunCx<'_>) -> Result<Vec<u8>, BakeError> {
        self.1.get(&(self.0, subject.to_owned())).cloned().ok_or_else(|| step_error(self.0, subject, "not made up"))
    }
}

struct NoInputs;

impl Inputs for NoInputs {
    fn file_fingerprint(&self, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
    fn read_file(&self, path: &str) -> Result<Vec<u8>, BakeError> {
        Err(BakeError::MissingInput(sf_bake::Input::File(path.into())))
    }
    fn record_fingerprint(&self, _: &str, _: &str) -> Result<Option<Digest>, BakeError> {
        Ok(None)
    }
}

fn baker(products: &Products) -> (tempfile::TempDir, Baker) {
    let dir = tempfile::tempdir().unwrap();
    let mut baker = Baker::new(Store::open(dir.path()).unwrap(), Arc::new(NoInputs));
    for step in [PAGE_STEP, COLLISION_COOK, SUPPORT_COOK, BODY_COOK] {
        baker.register(StandIn(step, products.clone()));
    }
    baker.register(ItemsCheckStep { rules: Arc::new(MadeUp), settings: CheckSettings::default() });
    (dir, baker)
}

struct MadeUp;
impl ItemsRules for MadeUp {}

/// A closed box, each side cut into `n` by `n` squares.
fn block(center: Vec3, half: Vec3, n: u32) -> CollisionMesh {
    let (mut ids, mut positions, mut triangles) = (HashMap::new(), Vec::new(), Vec::new());
    let mut corner = |p: Vec3| {
        *ids.entry(p.to_array().map(f32::to_bits)).or_insert_with(|| {
            positions.push(p.to_array());
            positions.len() as u32 - 1
        })
    };
    for axis in 0..3 {
        for side in [-1.0_f32, 1.0] {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let mut at = |i: u32, j: u32| {
                let mut p = Vec3::ZERO;
                p[axis] = side;
                p[u] = i as f32 / n as f32 * 2.0 - 1.0;
                p[v] = j as f32 / n as f32 * 2.0 - 1.0;
                corner(center + p * half)
            };
            for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
                let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                triangles.extend(if side > 0.0 { [[a, b, c], [a, c, d]] } else { [[a, c, b], [a, d, c]] });
            }
        }
    }
    let surfaces = vec![SurfaceId::DEFAULT; triangles.len()];
    CollisionMesh { positions, triangles, surfaces }
}

fn corners(center: Vec3, half: Vec3) -> Vec<Vec3> {
    block(center, half, 1).positions.into_iter().map(Vec3::from_array).collect()
}

/// A round thing of one piece, its origin in its middle.
fn bottle(r: f32, half: f32) -> BodyShape {
    let ring = |y: f32| (0..12).map(move |k| Quat::from_rotation_y(k as f32 * std::f32::consts::TAU / 12.0) * Vec3::new(r, y, 0.0));
    fit_authored(&[ring(-half).chain(ring(half)).collect()], &FitSettings::default()).unwrap()
}

/// A seat on seven legs: eight pieces, 0.3 m high, its origin in its middle.
fn stool(wide: f32) -> BodyShape {
    let mut parts = vec![corners(Vec3::Y * 0.135, Vec3::new(wide, 0.015, wide))];
    parts.extend((0..7).map(|k| {
        let out = Quat::from_rotation_y(k as f32 * std::f32::consts::TAU / 7.0) * Vec3::X * (wide * 0.8);
        corners(out - Vec3::Y * 0.015, Vec3::new(0.01, 0.135, 0.01))
    }));
    fit_authored(&parts, &FitSettings::default()).unwrap()
}

/// One page of a made-up room.
#[derive(Default)]
struct Room(Vec<IndexedPlacement>);

impl Room {
    fn put(&mut self, class: PlacementClass, model: &str, pos: Vec3, turn: Quat, scale: Vec3) {
        let placement = Placement {
            id: PlacementId(self.0.len() as u128 + 1),
            base: RecordRef::new("made.up", model),
            model: Some(model.try_into().unwrap()),
            transform: WorldTransform { pos: WorldPos::ORIGIN.offset(pos), rotation: turn, scale },
            class,
            flags: PlacementFlags::empty(),
        };
        self.0.push(IndexedPlacement { placement, radius: 1.0 });
    }
    fn fixed(&mut self, model: &str, pos: Vec3, scale: f32) {
        self.put(PlacementClass::Static, model, pos, Quat::IDENTITY, Vec3::splat(scale));
    }
    fn thing(&mut self, model: &str, pos: Vec3) {
        self.put(PlacementClass::Dynamic, model, pos, Quat::IDENTITY, Vec3::ONE);
    }
    fn page(self) -> Vec<u8> {
        let bounds = Aabb { min: Vec3::splat(-500.0), max: Vec3::splat(500.0) };
        let cell = IndexCell { cell: IVec3::ZERO, bounds, bytes_far: 0, bytes_all: 0, lod_distance: 0.0, placements: self.0 };
        IndexPage { partition: Partition::Single, page: IVec3::ZERO, cells: vec![cell] }.to_bytes()
    }
}

/// Everything the plan names: stacks, slopes, an edge, floating, sunk and leaning things, a thing in a closed shelf, many equal
/// bottles in two scales, a scaled table, a stool of eight pieces. `far` moves the whole room, another page of the same models.
fn room(far: f32) -> Vec<u8> {
    let mut r = Room::default();
    let at = |x: f32, y: f32| Vec3::new(x + far, y, far * 0.5);
    r.fixed("table", at(0.0, 0.95), 1.0);
    r.fixed("table", at(6.0, 0.95), 1.3);
    r.fixed("table", at(300.0, 0.95), 1.7); // near nothing
    r.fixed("shelf", at(12.0, 1.0), 1.0);
    r.fixed("nothing", at(0.0, 0.0), 1.0);
    for (x, degrees) in [(20.0, 15.0_f32), (26.0, 40.0)] {
        let turn = Quat::from_rotation_z(degrees.to_radians());
        r.put(PlacementClass::Static, "table", at(x, 0.95), turn, Vec3::ONE);
        r.put(PlacementClass::Dynamic, "box", at(x, 0.95) + turn * Vec3::Y * 0.1, turn, Vec3::ONE);
    }
    r.thing("box", at(0.0, 1.05));
    r.thing("box", at(0.0, 1.15));
    r.thing("box", at(0.0, 1.25));
    r.thing("box", at(0.98, 1.05)); // over the edge, its weight inside
    r.thing("box", at(1.03, 1.05)); // and outside
    r.thing("box", at(-0.4, 1.45)); // floating
    r.thing("bottle", at(-0.4, 1.60)); // on what floats
    r.thing("box", at(-0.7, 1.01)); // sunk
    r.thing("bottle", at(12.0, 1.0)); // in the shelf
    r.thing("no body", at(0.5, 1.05));
    r.put(PlacementClass::Dynamic, "book", at(0.45, 1.075), Quat::from_rotation_z(0.5), Vec3::ONE);
    for k in 0..10_u8 {
        let scale = if k % 2 == 0 { 1.0 } else { 0.8 };
        let pos = at(5.2 + 0.16 * f32::from(k), 0.95 + 0.065 + 0.1 * scale);
        r.put(PlacementClass::Dynamic, "bottle", pos, Quat::from_rotation_y(0.3 * f32::from(k)), Vec3::splat(scale));
    }
    r.put(PlacementClass::Dynamic, "stool", at(6.0, 1.165) + Vec3::Z * 0.5, Quat::from_rotation_y(0.4), Vec3::ONE);
    r.page()
}

fn made_up() -> Products {
    let boxed = |half: Vec3| fit_authored(&[corners(Vec3::ZERO, half)], &FitSettings::default()).unwrap();
    let mut out = HashMap::new();
    for (model, shape) in [("box", boxed(Vec3::splat(0.05))), ("book", boxed(Vec3::new(0.01, 0.075, 0.05))), ("bottle", bottle(0.04, 0.1)), ("stool", stool(0.15))] {
        out.insert((BODY_COOK, model.to_owned()), shape.to_bytes());
    }
    let whole = Vec3::new(0.5, 1.0, 0.25);
    for (step, model, mesh) in [
        (COLLISION_COOK, "table", block(Vec3::ZERO, Vec3::new(1.0, 0.05, 1.0), 4)),
        (COLLISION_COOK, "nothing", CollisionMesh::default()),
        (COLLISION_COOK, "shelf", block(Vec3::ZERO, whole, 1)),
        // Its board alone: the bottle stands on it.
        (SUPPORT_COOK, "shelf", block(Vec3::Y * -0.11, Vec3::new(0.5, 0.01, 0.25), 1)),
    ] {
        out.insert((step, model.to_owned()), mesh.to_bytes());
    }
    for (page, far) in [("room/0,0,0", 0.0), ("room/1,0,0", 900.0), ("room/2,0,0", -412.3)] {
        out.insert((PAGE_STEP, page.to_owned()), room(far));
    }
    Arc::new(out)
}

const PAGES: [&str; 3] = ["room/0,0,0", "room/1,0,0", "room/2,0,0"];

/// Each page by a baker of its own, then all by one: the same bytes, each static's shape built once, no scaled copy left.
#[test]
fn pages_that_share_the_statics_shapes_say_the_same_bytes() {
    let products = made_up();
    let key = |page: &str| ProductKey::new(ITEMS_CHECK, page);
    let read = |baker: &Baker, page: &str| baker.store().get(&baker.product(&key(page)).unwrap()).unwrap();
    let alone = PAGES.map(|page| read(&baker(&products).1, page));
    let (_dir, one) = baker(&products);
    assert_eq!(PAGES.map(|page| read(&one, page)), alone);

    let shapes = one.shared::<CheckShapes>();
    // Table, nothing, shelf and its boards, read once a page each.
    let stats = shapes.statics.stats();
    assert_eq!((stats.reads, stats.decoded), (12, 4));
    let table = shapes.statics.get(&one.product(&ProductKey::new(COLLISION_COOK, "table")).unwrap()).unwrap();
    assert_eq!(table.shape.get().unwrap().as_ref().unwrap().scaled_count(), 0, "scaled copies outlive their page");
    assert!(shapes.times.ticks() > 0 && shapes.times.slowest() > Duration::ZERO);

    // And what it says is what the room was made for.
    let checks = ItemChecks::from_bytes(&alone[0]).unwrap();
    let holds: Vec<Hold> = checks.items.iter().map(|c| c.hold).collect();
    let (no, falls) = (Hold::No, Hold::Unsupported);
    assert_eq!(holds[..13], [no, falls, no, no, no, no, falls, falls, no, no, no, Hold::NoShape, no], "{:#?}", checks.items);
    assert_eq!(holds[13..], [no; 11], "{:#?}", checks.items);
    assert_eq!((checks.supports, checks.statics), (vec![4], 5), "the shelf's own boards; the far table and the empty one are left out");
}

/// Equal things that share their hulls end where things with hulls of their own end, to the last bit.
#[test]
fn things_that_share_their_hulls_settle_the_same_to_the_bit() {
    let bodies = [bottle(0.04, 0.1), stool(0.15), fit_authored(&[corners(Vec3::ZERO, Vec3::new(0.01, 0.075, 0.05))], &FitSettings::default()).unwrap()].map(Arc::new);
    let table = MeshShape::new(&block(Vec3::ZERO, Vec3::new(4.0, 0.05, 4.0), 9)).unwrap();
    let items: Vec<SettleItem> = (0..120_u16)
        .map(|k| {
            let n = f32::from(k);
            // Some crowd each other, lean, float or hang over the edge.
            let pos = Vec3::new((n * 0.618_034).fract() * 8.2 - 4.1, 1.0 + 0.05 + 0.2 * (n * 0.37).fract(), (n * 0.754_877).fract() * 8.2 - 4.1);
            let rotation = Quat::from_rotation_y(n) * Quat::from_rotation_x(0.6 * (n * 0.21).fract());
            let scale = [Vec3::ONE, Vec3::splat(0.8), Vec3::new(1.0, 1.4, 0.9)][usize::from(k / 3 % 3)];
            let pose = WorldTransform { pos: WorldPos::ORIGIN.offset(pos), rotation, scale };
            SettleItem { id: u128::from(k), pose, shape: Some(bodies[usize::from(k % 3)].clone()), always_hold: false }
        })
        .collect();
    let run = |share: bool| {
        let mut world = PhysicsWorld::new(WorldPos::ORIGIN, PhysicsParams::default());
        let pose = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::Y * 0.95), ..WorldTransform::IDENTITY };
        world.insert(&BodyDesc::fixed(pose, ShapeRef::Mesh(table.clone()), Layer::STATIC));
        let (checks, ticks) = settle_with(&mut world, &items, &CheckSettings::default(), share);
        let bits: Vec<_> = checks.iter().map(|c| (c.id, c.hold, [c.drop, c.rise, c.shift].map(f32::to_bits))).collect();
        (bits, ticks)
    };
    let own = run(false);
    assert_eq!(own, run(true));
    let falls = own.0.iter().filter(|c| c.1 == Hold::Unsupported).count();
    assert!((10..110).contains(&falls), "{falls} of 120 fall: the room is too easy");
}

/// Eight pages of 200 statics (60 models of 432 triangles, one of 10,800) and 300 things (40 models, a quarter in eight pieces).
#[test]
#[ignore = "measurement: items.check, seconds of eight made-up pages and where they go"]
#[allow(clippy::print_stdout, reason = "a measurement")]
fn measure_items_check() {
    let mut out = HashMap::new();
    for m in 0..60_u8 {
        let n = if m == 0 { 30 } else { 6 };
        out.insert((COLLISION_COOK, format!("static{m}")), block(Vec3::ZERO, Vec3::new(0.9, 0.05, 0.6 + 0.005 * f32::from(m)), n).to_bytes());
    }
    for m in 0..40_u8 {
        let k = 0.001 * f32::from(m);
        out.insert((BODY_COOK, format!("thing{m}")), if m % 4 == 0 { stool(0.12 + k) } else { bottle(0.03 + k, 0.15) }.to_bytes());
    }
    let pages: Vec<String> = (0..8).map(|n| format!("room/{n},0,0")).collect();
    for (n, page) in pages.iter().enumerate() {
        let mut r = Room::default();
        let spot = |k: usize| Vec3::new((k % 20) as f32 * 2.0, 0.95, (k / 20) as f32 * 2.0 + n as f32 * 100.0);
        for k in 0..200 {
            let scale = if k % 5 == 0 { 1.1 } else { 1.0 };
            r.fixed(&format!("static{}", (k * 7 + n) % 60), spot(k), scale);
        }
        for k in 0..300 {
            let beside = Vec3::new(if k >= 200 { 0.45 } else { -0.3 }, 0.05 + 0.15 + if k % 12 == 0 { 0.3 } else { 0.01 }, 0.0);
            r.thing(&format!("thing{}", (k * 3 + n) % 40), spot(k % 200) + beside);
        }
        out.insert((PAGE_STEP, page.clone()), r.page());
    }
    let products: Products = Arc::new(out);
    for _ in 0..3 {
        let (_dir, baker) = baker(&products);
        let started = Instant::now();
        let mut bytes = Vec::new();
        for page in &pages {
            bytes.extend(baker.store().get(&baker.product(&ProductKey::new(ITEMS_CHECK, page.as_str())).unwrap()).unwrap());
        }
        println!("items.check, 8 pages, one thread: {:.2} s, all bytes {:?}", started.elapsed().as_secs_f64(), Digest::of(&bytes));
        let shared = baker.shared::<CheckShapes>();
        let t = &shared.times;
        println!("  static shapes {:.2} s, settle {:.2} s ({} ticks), slowest page {:.2?}", t.meshes.seconds(), t.settle.seconds(), t.ticks(), t.slowest());
    }
}
