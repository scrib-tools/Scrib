//! RG-9a tests (rockgen.md Build plan "RG-9a"): exact. The built-in rows reproduce the presets that were Rust
//! consts bit for bit (hashes recorded from those consts on 2026-11-27, before the move), and the parser rejects
//! what an adapter file must not carry. RG-9c tests (pit law): exact.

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
const PARAMETER_CLASSES: [&str; 1] = ["tafoni"];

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
