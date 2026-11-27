//! `IN41a1` exact tests: the material table from the tunables' defaults, a changed tunable reaching
//! its def, and [`classify`]'s id rows.

use sf_interaction::{Flammable, MaterialDef, TagId};


use crate::material::{Material, MaterialField, MaterialParams, classify, material_defs};
use crate::tunables::{MATERIAL_FIELDS, TUNABLES};

fn burns(ignite_heat: f32, fuel_s: f32) -> Flammable {
    Flammable { ignite_heat, fuel_s, burnt_stage: None, spread: true, structure: false }
}

fn def(m: &str, reach: f32, flammable: Option<Flammable>) -> MaterialDef {
    let noise = format!("noise.impact.{m}");
    MaterialDef { id: TagId::of(m), flammable, noise: TagId::of(&noise), impact_reach_m: reach }
}

#[test]
fn every_tag_has_its_def_from_the_defaults() {
    let want = vec![
        def("wood", 10.0, Some(burns(3.0, 120.0))),
        def("cloth", 4.0, Some(burns(1.0, 40.0))),
        def("straw", 3.0, Some(burns(0.5, 20.0))),
        def("clay", 12.0, None),
        def("glass", 14.0, None),
        def("metal", 16.0, None),
        def("stone", 10.0, None),
        def("grass", 0.0, Some(burns(0.75, 15.0))),
    ];
    assert_eq!(material_defs(&MaterialParams::default()), want);
    for m in Material::ALL {
        assert_eq!(m.tag(), TagId::of(m.name()), "{m:?}");
        assert_eq!(Material::of_tag(m.tag()), Some(m));
    }
    // The four breakable tags are the breakable module's.
    for (m, t) in [
        (Material::Wood, crate::breakable::material::WOOD),
        (Material::Clay, crate::breakable::material::CLAY),
        (Material::Glass, crate::breakable::material::GLASS),
        (Material::Cloth, crate::breakable::material::CLOTH),
    ] {
        assert_eq!(m.tag(), t);
    }
}

#[test]
fn every_material_tunable_is_registered_and_named_after_its_field() {
    let names: Vec<&str> = TUNABLES.iter().map(|d| d.name()).collect();
    for (d, field) in MATERIAL_FIELDS {
        let (m, key) = match field {
            MaterialField::Reach(m) => (m, "impact_reach_m"),
            MaterialField::Ignite(m) => (m, "ignite_heat"),
            MaterialField::Fuel(m) => (m, "fuel_s"),
        };
        assert_eq!(d.name(), format!("mw.interact.material.{}.{key}", m.name()));
        assert!(names.contains(&d.name()), "{} not in TUNABLES", d.name());
        assert!(!matches!(field, MaterialField::Ignite(m) | MaterialField::Fuel(m) if !m.flammable()));
    }
    // Every flammable material has both burn tunables, every material its reach.
    let count = |f: fn(Material) -> MaterialField| Material::ALL.into_iter().filter(|&m| MATERIAL_FIELDS.iter().any(|r| r.1 == f(m))).count();
    assert_eq!(count(MaterialField::Reach), 8);
    assert_eq!(count(MaterialField::Ignite), 4);
    assert_eq!(count(MaterialField::Fuel), 4);
}

#[test]
fn a_changed_tunable_reaches_its_def() {
    let mut p = MaterialParams::default();
    p.set(MaterialField::Reach(Material::Clay), 20.0);
    p.set(MaterialField::Fuel(Material::Wood), 60.0);
    p.set(MaterialField::Ignite(Material::Straw), 0.25);
    // Metal does not burn: its burn values are ignored.
    p.set(MaterialField::Ignite(Material::Metal), 1.0);
    let defs = material_defs(&p);
    assert!((defs[Material::Clay.index()].impact_reach_m - 20.0).abs() < f32::EPSILON);
    assert_eq!(defs[Material::Wood.index()].flammable, Some(burns(3.0, 60.0)));
    assert_eq!(defs[Material::Straw.index()].flammable, Some(burns(0.25, 20.0)));
    assert_eq!(defs[Material::Metal.index()].flammable, None);
    // Nothing else moved.
    let base = material_defs(&MaterialParams::default());
    for m in [Material::Cloth, Material::Glass, Material::Stone, Material::Grass] {
        assert_eq!(defs[m.index()], base[m.index()], "{m:?}");
    }
}

#[test]
fn classify_by_id_tokens() {
    for (id, want) in [
        ("furn_de_rug_01", Some("cloth")),
        ("active_de_bedroll", Some("cloth")),
        ("furn_hay", Some("straw")),
        ("furn_dwrv_chair", Some("metal")),
        ("furn_de_bench_01", Some("wood")),
        ("Furn_De_Bench_01", Some("wood")),
        ("furn_stone_bench", Some("stone")),
        ("furn_bone_chair", None),
        ("furn_daedric_throne", None),
    ] {
        assert_eq!(classify(id), want.map(TagId::of), "{id}");
    }
}
