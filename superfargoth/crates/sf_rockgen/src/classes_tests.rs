//! RG-9a tests (rockgen.md Build plan "RG-9a"): exact. The built-in rows reproduce the presets that were Rust
//! consts bit for bit (hashes recorded from those consts on 2026-11-27, before the move), and the parser rejects
//! what an adapter file must not carry. RG-9c tests (pit law), RG-9d tests (bed bands), RG-9e tests (fans),
//! RG-9f tests (clump): exact.

use super::{ClassTable, FIELDS, FIELD_PREFIX, Family};
use crate::boulder::tunables::TUNABLES;
use crate::boulder::boulder_solid;
use crate::{BoulderParams, generate_boulder};

/// `RockLods::hash` of every built-in class at seeds 1-4 over `BoulderParams::default()`, recorded from the
/// const presets (`classes.rs` before RG-9a). A later row that changes the mesh of an existing class on purpose
/// re-records it (rockgen.md: only RG-9h does).
const FIXTURE: [(&str, [u64; 4]); 9] = [
    ("block", [0xd4cb_ef63_eaef_0c05, 0x6ede_add4_bde2_f9d2, 0x6da3_69ed_9bf9_1259, 0x1f6e_68e5_d5ba_5acc]),
    ("platy", [0xc0fc_d1ee_3033_7d22, 0x5da5_419b_cfe5_0cc6, 0x215e_87fa_3f45_f3ad, 0x190f_7554_f601_aae1]),
    ("cobble", [0x9be8_d49e_aaf2_6a87, 0x6ebb_8586_256b_b204, 0x3d9e_66cb_f72f_9014, 0xaede_c762_c76d_bf1d]),
    ("chipped", [0xbfdc_5cdd_215c_4f01, 0x4146_7ed9_8bea_60ce, 0xa9d8_8719_fe74_2bf5, 0x070c_0af8_473c_ed8a]),
    ("talus", [0xb1d6_b99b_a309_15b0, 0x2f3d_7c67_d82b_3f76, 0x9f2a_1cc5_c011_3015, 0xafe4_8ff9_aa70_f9e7]),
    ("jagged", [0x1aac_8c1f_16bd_e858, 0xfc19_7649_37ef_7c8d, 0x764f_4753_72e4_3ff3, 0xb226_775a_0f4f_76ef]),
    ("columnar", [0xc740_ef6f_7066_ea3c, 0xecb5_f495_cee1_580a, 0xe97e_1112_3f45_2184, 0xc24a_442d_9c27_f532]),
    ("scoria", [0xc3d2_8472_498f_ab5a, 0xf830_5461_70d0_bed5, 0xb9cd_a994_848e_8a39, 0x20fe_0448_561a_3eb3]),
    ("slab", [0xd78f_5f8e_e8f5_dfad, 0x8ded_3599_492a_7bd8, 0x396b_8413_8548_aa95, 0xc1f9_ccf5_1a48_26d6]),
];

/// The RG-9b rows ("(e) Typology"), after the recorded ones; their meshes are covered by the per-class validity
/// tests (`tests.rs` `classes()`), not by hashes (their numbers are the look loop's to tune).
const TYPOLOGY: [&str; 8] =
    ["frost_block", "bomb", "column_segment", "beach_column", "soft_block", "ventifact", "river_cobble", "crust_plate"];

/// The parameter classes (rockgen.md "(e)": one per RG-9c-9f row once it lands), after the typology rows.
const PARAMETER_CLASSES: [&str; 4] = ["tafoni", "bedded", "entablature", "spatter"];

#[test]
fn builtin_rows_reproduce_the_recorded_hashes() {
    let table = ClassTable::builtin();
    let names: Vec<&str> = table.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names[..FIXTURE.len()], FIXTURE.map(|(n, _)| n), "the recorded classes come first, in order");
    let typology_end = FIXTURE.len() + TYPOLOGY.len();
    assert_eq!(names[FIXTURE.len()..typology_end], TYPOLOGY, "then the RG-9b typology rows");
    assert_eq!(names[typology_end..], PARAMETER_CLASSES, "then the parameter classes");
    std::thread::scope(|scope| {
        for (class, (name, hashes)) in table.iter().zip(FIXTURE) {
            scope.spawn(move || {
                let p = class.params(BoulderParams::default());
                for (seed, want) in (1..=4u64).zip(hashes) {
                    assert_eq!(generate_boulder(&p, seed).hash, want, "{name} seed {seed}");
                }
            });
        }
    });
    let families: Vec<Family> = table.iter().take(FIXTURE.len()).map(|c| c.family).collect();
    assert_eq!(families.iter().filter(|f| **f == Family::Eroded).count(), 4, "block, platy, cobble, chipped");
    assert!(families[4..].iter().all(|f| *f == Family::Sharp));
    #[allow(clippy::float_cmp)] // data values read back exactly
    {
        assert_eq!(table.get("scoria").map(|c| c.tint), Some(0.5));
    }
}

/// Every `rockgen.boulder.*` tunable has exactly one row key, and nothing else does.
#[test]
fn fields_cover_every_boulder_tunable() {
    let mut tunables: Vec<&str> =
        TUNABLES.iter().map(|d| d.name()).filter_map(|n| n.strip_prefix(FIELD_PREFIX)).collect();
    let mut keys: Vec<&str> = FIELDS.iter().map(|f| f.key()).collect();
    tunables.sort_unstable();
    keys.sort_unstable();
    assert_eq!(keys, tunables);
    assert!(FIELDS.iter().all(|f| f.name().starts_with(FIELD_PREFIX)));
}

fn row(body: &str) -> String {
    format!("[[class]]\nname = \"test\"\nfamily = \"sharp\"\n{body}\n")
}

#[test]
fn bad_rows_are_rejected() {
    let reject = |text: &str, why: &str| {
        let err = ClassTable::parse_toml(text).expect_err(why);
        assert!(err.starts_with("classes:"), "{why}: {err}");
    };
    reject(&row("chip = 3"), "unknown field");
    reject(&row("chips = 100000"), "count above its tunable's range");
    reject(&row("rounding = -0.1"), "float below its tunable's range");
    reject(&row("aspect = [2.0, 0.5]"), "array component outside its range");
    reject(&row("aspect = [0.5]"), "array of the wrong length");
    reject(&row("chips = 2.5"), "float for a count");
    reject(&row("edge_snap = 1"), "number for a bool");
    reject(&row("tint = -1.0"), "negative tint");
    reject(&format!("{}{}", row(""), row("")), "repeated name");
    reject("[[class]]\nname = \"Big Rock\"\nfamily = \"sharp\"\n", "name with capitals and a space");
    reject("[[class]]\nname = \"x\"\nfamily = \"round\"\n", "unknown family");
    reject("[[class]]\nname = \"x\"\n", "missing family");
    reject("[[rock]]\nname = \"x\"\nfamily = \"sharp\"\n", "unknown top-level key");
    // The boundaries themselves are inside the range.
    let ok = ClassTable::parse_toml(&row("chips = 0\nrounding = 0\naspect = [1, 0.05]\nedge_snap = true")).expect("ok");
    let p = ok.classes()[0].params(BoulderParams::default());
    assert_eq!((p.chips, p.aspect, p.edge_snap), (0, [1.0, 0.05], true));
}

#[test]
fn adapter_adds_a_row_and_overrides_one_by_name() {
    let adapter = "[[class]]\nname = \"talus\"\nfamily = \"sharp\"\nchips = 1\n\n\
                   [[class]]\nname = \"frost_test\"\nfamily = \"sharp\"\nsource = \"Owner: test\"\ntint = 0.7\njoint_sets = 2\n";
    let base = ClassTable::builtin();
    let table = base.clone().with_adapter(adapter).expect("adapter parses");
    assert_eq!(table.len(), base.len() + 1);
    // The override keeps its place and replaces the whole row (no field merge): only `chips` differs from the defaults.
    assert_eq!(table.classes()[4].name, "talus");
    let d = BoulderParams::default();
    assert_eq!(table.get("talus").map(|c| c.params(d)), Some(BoulderParams { chips: 1, ..d }));
    let added = table.classes().last().expect("added");
    assert_eq!((added.name.as_str(), added.source.as_str()), ("frost_test", "Owner: test"));
    assert_eq!(added.params(d), BoulderParams { joint_sets: 2, ..d });
    // Every other row is the built-in one.
    for c in table.iter().filter(|c| c.name != "talus" && c.name != "frost_test") {
        assert_eq!(Some(c), base.get(&c.name));
    }
    let twice = format!("{}{}", row(""), row(""));
    assert!(base.clone().with_adapter(&twice).is_err(), "a name twice in the adapter file");
}

/// RG-9c: side bias 0 with the old size law (spread 0.6) is the mesh every recorded class had, whatever the top
/// cosine (the gradient is never read at bias 0).
#[test]
fn pit_law_defaults_give_the_recorded_hashes() {
    let table = ClassTable::builtin();
    std::thread::scope(|scope| {
        for (name, hashes) in FIXTURE {
            let class = table.get(name).expect("recorded class");
            scope.spawn(move || {
                let p = BoulderParams { pit_side_bias: 0.0, pit_size_spread: 0.6, pit_top_cos: 0.2, ..class.params(BoulderParams::default()) };
                assert_eq!(generate_boulder(&p, 1).hash, hashes[0], "{name} seed 1");
            });
        }
    });
}

/// RG-9c: at side bias 1 no kept pit sits on a top face (its union normal's z below the top cosine), exact; at
/// bias 0 the same seeds do keep some there (the bias, not the shape, removed them), and side pits remain.
#[test]
fn full_side_bias_keeps_no_pit_on_a_top_face() {
    let tafoni = ClassTable::builtin().get("tafoni").expect("tafoni row").params(BoulderParams::default());
    let (mut side, mut top_at_bias_0) = (0, 0);
    for seed in 0..16 {
        let p = BoulderParams { pit_side_bias: 1.0, ..tafoni };
        let solid = boulder_solid(&p, seed);
        for (c, _) in solid.pit_list() {
            let up = solid.union_up(c);
            assert!(up < p.pit_top_cos, "seed {seed}: pit at {c} on a top face (n_z {up})");
            side += 1;
        }
        let open = boulder_solid(&BoulderParams { pit_side_bias: 0.0, ..tafoni }, seed);
        top_at_bias_0 += open.pit_list().iter().filter(|(c, _)| open.union_up(*c) >= p.pit_top_cos).count();
    }
    assert!(side > 0, "side pits are kept");
    assert!(top_at_bias_0 > 0, "without the bias some pits sit on top faces");
}

/// RG-9c: pit radii fill [spread, 1] × the largest (a low spread gives small cavities beside large ones).
#[test]
fn size_spread_sets_the_smallest_pit() {
    // At 12 m the grid resolves pits down to well under the spread's smallest (at 2 m it drops those under 2.5 cells).
    let d = BoulderParams { size_m: 12.0, ..BoulderParams::default() };
    let tafoni = ClassTable::builtin().get("tafoni").expect("tafoni row").params(d);
    let largest = tafoni.pit_size; // the unit frame's long axis is 1
    let radii: Vec<f32> = (0..16).flat_map(|seed| boulder_solid(&tafoni, seed).pit_list()).map(|(_, r)| r).collect();
    assert!(!radii.is_empty());
    assert!(radii.iter().all(|r| *r <= largest * 1.000_01 && *r >= tafoni.pit_size_spread * largest * 0.999_99));
    assert!(radii.iter().any(|r| *r < 0.6 * largest), "some pits below the old law's smallest");
}

/// RG-9d: no beds (0, or 1: one band is the block) is the mesh every recorded class had, whatever the recess.
#[test]
fn no_beds_give_the_recorded_hashes() {
    let table = ClassTable::builtin();
    std::thread::scope(|scope| {
        for (name, hashes) in FIXTURE {
            let class = table.get(name).expect("recorded class");
            scope.spawn(move || {
                for beds in [0, 1] {
                    let p = BoulderParams { beds, bed_recess: 0.2, ..class.params(BoulderParams::default()) };
                    assert_eq!(generate_boulder(&p, 1).hash, hashes[0], "{name} seed 1, beds {beds}");
                }
            });
        }
    });
}

/// RG-9d, on the raw field (planes only, rounding 0, no weathering): every band's side plane is the unsplit block's
/// moved in by exactly `bed_recess × (1 - h)`, its bed-family planes are the block's, neighbours share their bed
/// plane exactly negated, and the field is zero on an inner band's recessed side.
#[test]
#[allow(clippy::float_cmp)] // the same operations give the same floats
fn bed_sides_sit_recess_times_softness_inside_the_block() {
    use crate::boulder::{bed_bands, bed_family_faces, bed_stream, joint_block, shape_stream, unit_half};
    use crate::sdf::{Solid, Weathering};
    use glam::Vec3;

    let bedded = ClassTable::builtin().get("bedded").expect("bedded row").params(BoulderParams::default()).clamped();
    assert!(bedded.beds >= 3, "the class has inner bands");
    let faces = bed_family_faces(&bedded);
    for seed in 0..16 {
        let half = unit_half(&bedded, seed);
        let (block, reach) = joint_block(&bedded, half, &mut shape_stream(seed));
        let mut beds = bed_stream(seed);
        let (bands, hardness) = bed_bands(&block, faces, half.z, bedded.beds, bedded.bed_recess, &mut beds);
        assert_eq!(bands.len(), bedded.beds as usize);
        for (b, (band, h)) in bands.iter().zip(&hardness).enumerate() {
            assert!((0.0..1.0).contains(h));
            let inset = bedded.bed_recess * (1.0 - h);
            assert_eq!(band.planes.len(), block.planes.len());
            for (i, (mine, theirs)) in band.planes.iter().zip(&block.planes).enumerate() {
                assert_eq!(mine.n, theirs.n, "seed {seed} band {b} plane {i}");
                let want = if i < faces { theirs.d } else { theirs.d - inset };
                assert_eq!(mine.d, want, "seed {seed} band {b} plane {i}: recess not {inset}");
            }
            assert_eq!(band.ellipsoid, block.ellipsoid);
            if let Some(above) = bands.get(b + 1) {
                let (top, bottom) = (band.hard.last().expect("top bed"), above.hard.first().expect("bottom bed"));
                assert_eq!((top.n, top.d), (-bottom.n, -bottom.d), "seed {seed}: bed {b} shared exactly negated");
            }
        }
        let voxel = 1.0 / 64.0;
        let solid = Solid::new(bands.clone(), 0.0, Weathering::default(), reach, voxel, false, seed);
        #[allow(clippy::cast_precision_loss)] // a handful of beds
        let thickness = 2.0 * half.z / bedded.beds as f32;
        let inner = bands.len() - 2;
        for (b, band) in bands.iter().enumerate().skip(1).take(inner) {
            #[allow(clippy::cast_precision_loss)] // a handful of beds
            let mid = Vec3::Z * (-half.z + (b as f32 + 0.5) * thickness);
            for plane in &band.planes[faces..] {
                let on_face = mid + plane.n * (plane.d - plane.n.dot(mid));
                let d = solid.eval(on_face);
                assert!(d.abs() < 1e-5, "seed {seed} band {b}: field {d} on its recessed side");
            }
        }
    }
}

/// RG-9d: a bedded rock is a union of bands (the mesher's shared-face pass runs), its meshes are covered by the
/// per-class validity tests (`tests.rs` `classes()`: closed, finite, in its size box).
#[test]
fn bedded_rock_is_a_union_of_bands() {
    let bedded = ClassTable::builtin().get("bedded").expect("bedded row").params(BoulderParams::default());
    assert!(boulder_solid(&bedded, 3).has_shared_faces());
    assert!(!boulder_solid(&BoulderParams { beds: 0, ..bedded }, 3).has_shared_faces());
}

/// RG-9e: one fan (whatever the tilt) or no tilt (whatever the fans) is the mesh every recorded class had.
#[test]
fn one_fan_or_no_tilt_gives_the_recorded_hashes() {
    let table = ClassTable::builtin();
    std::thread::scope(|scope| {
        for (name, hashes) in FIXTURE {
            let class = table.get(name).expect("recorded class");
            scope.spawn(move || {
                for (fans, tilt) in [(1, 30.0), (4, 0.0)] {
                    let p = BoulderParams {
                        column_fans: fans,
                        column_fan_tilt_deg: tilt,
                        column_fan_size: 0.8,
                        ..class.params(BoulderParams::default())
                    };
                    assert_eq!(generate_boulder(&p, 1).hash, hashes[0], "{name} seed 1, {fans} fans at {tilt} deg");
                }
            });
        }
    });
}

/// RG-9e, on a 2-fan fixture: every side plane of a fan's columns is parallel to that fan's axis, its tops and
/// joint floors lean at most the cross-joint tilt from it, the two axes lean `column_fan_tilt_deg` from +Z toward
/// opposite azimuths, and the entablature class takes the fan path.
#[test]
fn fan_columns_run_along_their_fan_axis() {
    use crate::boulder::shape_stream;
    use crate::columns::{ColumnSpec, FanSpec, column_fans};
    use glam::Vec3;

    let spec = ColumnSpec { count: 6, jitter: 0.22, groove: 0.15, step: 0.35, tilt_deg: 8.0, fuse: 0.3 };
    let fan = FanSpec { fans: 2, tilt_deg: 25.0, size: 0.6 };
    let top_cos = spec.tilt_deg.to_radians().cos();
    let mut sides = 0;
    for seed in 0..16 {
        let (fans, floor, reach) = column_fans(&spec, &fan, Vec3::new(0.5, 0.4, 0.3), 1.0 / 96.0, &mut shape_stream(seed));
        assert_eq!(fans.len(), 2);
        assert_eq!(floor.len(), 1, "one world floor");
        assert!(reach.is_finite() && reach.min_element() > 0.0);
        for f in &fans {
            assert!((f.axis.length() - 1.0).abs() < 1e-5);
            let lean = f.axis.z.clamp(-1.0, 1.0).acos();
            assert!((lean - fan.tilt_deg.to_radians()).abs() < 1e-4, "seed {seed}: axis leans {lean} rad");
            assert!(!f.pieces.is_empty());
            for plane in f.pieces.iter().flat_map(|p| p.planes.iter().chain(&p.hard)) {
                let along = plane.n.dot(f.axis).abs();
                if along < 0.5 {
                    assert!(along < 1e-5, "seed {seed}: side plane {plane:?} not parallel to {}", f.axis);
                    sides += 1;
                } else {
                    assert!(along >= top_cos - 1e-5, "seed {seed}: top plane {plane:?} leans past the cross joint");
                }
            }
        }
        let (a, b) = (fans[0].axis.truncate().normalize(), fans[1].axis.truncate().normalize());
        assert!((a.dot(b) + 1.0).abs() < 1e-5, "seed {seed}: two fans lean toward opposite azimuths");
    }
    assert!(sides > 0);
    let entablature = ClassTable::builtin().get("entablature").expect("entablature row").params(BoulderParams::default());
    assert!(entablature.column_fans >= 2 && entablature.column_fan_tilt_deg > 0.0);
    let upright = BoulderParams { column_fans: 1, ..entablature };
    assert_ne!(generate_boulder(&entablature, 1).hash, generate_boulder(&upright, 1).hash, "the class takes the fan path");
}

/// RG-9f: no blobs (whatever the flattening and spread), or blobs on a column cluster (columns win), is the mesh
/// every recorded class had.
#[test]
fn no_blobs_give_the_recorded_hashes() {
    let table = ClassTable::builtin();
    std::thread::scope(|scope| {
        for (name, hashes) in FIXTURE {
            let class = table.get(name).expect("recorded class");
            scope.spawn(move || {
                let base = class.params(BoulderParams::default());
                let blobs = if base.columns > 0 { 5 } else { 0 };
                let p = BoulderParams { blobs, blob_flatten: 0.3, blob_size_spread: 0.9, ..base };
                assert_eq!(generate_boulder(&p, 1).hash, hashes[0], "{name} seed 1, {blobs} blobs");
            });
        }
    });
}

/// RG-9f, over 16 seeds: every blob after the first overlaps an earlier one (scaled distance under the sum of
/// radii by at least the overlap), every blob lies inside the rock's box, every blob centre is inside the spatter
/// class's solid (chips and pits included), and the class takes the clump path.
#[test]
fn clump_blobs_overlap_and_stay_inside() {
    use crate::boulder::{shape_stream, unit_half};
    use crate::clump::{ClumpSpec, clump_blobs, scaled_distance};
    use crate::formations::{MIN_OVERLAP_CELLS, OVERLAP};

    let spatter = ClassTable::builtin().get("spatter").expect("spatter row").params(BoulderParams::default()).clamped();
    assert!(spatter.blobs >= 3 && spatter.columns == 0);
    let spec = ClumpSpec { blobs: spatter.blobs, flatten: spatter.blob_flatten, size_spread: spatter.blob_size_spread };
    let voxel = spatter.voxel();
    for seed in 0..16 {
        let half = unit_half(&spatter, seed);
        let blobs = clump_blobs(&spec, half, voxel, &mut shape_stream(seed));
        assert_eq!(blobs.len(), spatter.blobs as usize);
        for (k, b) in blobs.iter().enumerate() {
            assert!(b.axes.is_finite() && b.axes.min_element() > 0.0);
            let far = b.centre.abs() + b.axes;
            assert!(far.cmple(half * (1.0 + 1e-5)).all(), "seed {seed}: blob {k} {b:?} outside the box {half}");
            if k > 0 {
                let overlaps = blobs[..k].iter().any(|a| {
                    let overlap = (OVERLAP * 2.0 * b.axes.x).max(MIN_OVERLAP_CELLS * voxel).min(a.axes.x + b.axes.x);
                    scaled_distance(a, b, spec.flatten) <= a.axes.x + b.axes.x - overlap + 1e-5
                });
                assert!(overlaps, "seed {seed}: blob {k} touches no earlier blob");
            }
        }
        let solid = boulder_solid(&spatter, seed);
        for (k, b) in blobs.iter().enumerate() {
            let v = solid.eval(b.centre);
            assert!(v < 0.0, "seed {seed}: blob {k} centre {} outside the solid ({v})", b.centre);
        }
    }
    let joint = BoulderParams { blobs: 0, ..spatter };
    assert_ne!(generate_boulder(&spatter, 1).hash, generate_boulder(&joint, 1).hash, "the class takes the clump path");
}
