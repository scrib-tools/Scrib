//! The sea's wet mask knows the ground shapes (`sf.terrain.ground_shape`).

use mw_world::convert::UNIT_METERS_F64;
use sf_terrain_bevy::sf_terrain::GroundShapes;

#[test]
fn a_bed_cut_below_the_sea_is_sea_on_the_wet_mask() {
    let pit = r#"[define(kind: "sf.terrain.ground_shape", id: "a_pit", value: (worldspace: "@exterior", op: lower,
        side_slope: 1.0, max_change_m: 5.0, points: [(x: 58.5, y: 58.5, level: -2.0, width: 12.0)]))]"#;
    let mut db = sf_records::RecordDb::new();
    sf_terrain_bevy::sf_terrain::ground_shapes::register_kinds(&mut db).unwrap();
    let source = db.add_source("test", &[]);
    sf_records::apply_record_file(&mut db, source, pit, sf_records::RecordFormat::Ron).unwrap();
    let flat = vec![64.0f32; 65 * 65];
    let mut lands = vec![((0, 0), flat.clone()), ((3, 0), flat.clone())];
    crate::water::shape_lands(&mut lands, &GroundShapes::from_db(&db));
    let wet = lands[0].1.iter().filter(|h| **h < 0.0).count();
    assert!((50..70).contains(&wet), "{wet} vertices of the pit are under the sea");
    assert!((f64::from(lands[0].1[32 * 65 + 32]) * UNIT_METERS_F64 + 2.0).abs() < 0.01);
    assert_eq!(lands[1].1, flat, "no shape there: bit for bit");
}
