//! RF-1 on synthetic beds: the same water passes every section, and the depth decides where it runs.

use glam::DVec2;

use crate::body_mesh::{RiverMeshParams, river_mesh_on, river_samples};
use crate::flow_field::{FlowField, FlowFieldSettings};
use crate::records::RiverPoint;

const SPEED: f64 = 1.2;
const WIDTH: f64 = 24.0;

fn settings() -> FlowFieldSettings {
    FlowFieldSettings { tolerance: 1e-7, ..FlowFieldSettings::new(1000.0) }
}

#[allow(clippy::cast_possible_truncation)]
fn river(points: &[DVec2]) -> Vec<RiverPoint> {
    points.iter().map(|&center| RiverPoint { center, width: WIDTH as f32, height: 0.0, flow_speed: SPEED as f32, river_ness: 1.0 }).collect()
}

fn straight() -> Vec<RiverPoint> {
    river(&(0..16).map(|i| DVec2::new(f64::from(i) * 12.0, 0.0)).collect::<Vec<_>>())
}

fn solve(spline: &[RiverPoint], depth: impl Fn(DVec2) -> f64) -> FlowField {
    FlowField::solve(spline, &RiverMeshParams::default(), &settings(), &|p| Some(-depth(p))).expect("a river")
}

/// Water through section `row`, m³/s, where the bed is deeper than the edge fade.
fn through(field: &FlowField, row: usize, at: DVec2, tangent: DVec2, depth: &dyn Fn(DVec2) -> f64) -> f64 {
    let n = 24;
    (0..n)
        .map(|i| {
            let off = (2.0 * (f64::from(i) + 0.5) / f64::from(n) - 1.0) * WIDTH * 0.5;
            field.at_section(row, off).dot(tangent) * depth(at + tangent.perp() * off).max(0.0) * WIDTH / f64::from(n)
        })
        .sum()
}

#[test]
fn a_uniform_bed_gives_the_rivers_own_speed() {
    let field = solve(&straight(), |_| 1.5);
    for row in 0..field.sections() {
        for off in [-11.0, -4.0, 0.0, 7.0, 11.0] {
            let v = field.at_section(row, off);
            assert!((v - DVec2::X * SPEED).length() < 1e-3, "row {row} off {off}: {v}");
        }
    }
    assert!((field.discharge - SPEED * 1.5 * WIDTH).abs() < 1e-3);
    assert_eq!(field.at_section(3, 20.0), DVec2::ZERO, "still past the bank");
}

/// Manning: the conveyance goes with depth^(5/3), the speed with depth^(2/3).
#[test]
fn the_deep_side_carries_the_larger_share() {
    let depth = |p: DVec2| if p.y < 0.0 { 2.0 } else { 1.0 };
    let field = solve(&straight(), depth);
    let row = field.sections() / 2;
    let (deep, shallow) = (field.at_section(row, -6.0).x, field.at_section(row, 6.0).x);
    assert!((deep / shallow - 2.0_f64.powf(2.0 / 3.0)).abs() < 0.01, "{deep} against {shallow}");
}

#[test]
fn the_same_water_passes_every_section() {
    // A pool, a bar on one side, then the channel on the other.
    let depth = |p: DVec2| 1.2 + 0.5 * (p.x * 0.05).sin() + 0.4 * (p.x * 0.07).cos() * p.y / 12.0;
    let spline = straight();
    let field = solve(&spline, depth);
    for (row, s) in river_samples(&spline, &RiverMeshParams::default(), DVec2::ZERO).iter().enumerate() {
        let q = through(&field, row, s.center, s.tangent, &depth);
        assert!((q / field.discharge - 1.0).abs() < 1e-3, "row {row}: {q} of {}", field.discharge);
    }
}

#[test]
fn an_island_parts_the_water_and_it_closes_behind() {
    let island = DVec2::new(90.0, 0.0);
    let depth = |p: DVec2| if p.distance(island) < 5.0 { 0.0 } else { 1.5 };
    let field = solve(&straight(), depth);
    let params = RiverMeshParams::default();
    let samples = river_samples(&straight(), &params, DVec2::ZERO);
    let row = |x: f64| samples.iter().position(|s| s.center.x >= x - 1e-6).expect("a row there");
    assert!(field.at_section(row(90.0), 0.0).length() < 1e-6, "dry");
    let beside = field.at_section(row(90.0), 8.5).x;
    assert!(beside > 1.3 * SPEED, "squeezed past it: {beside}");
    // It turns away ahead of the island and back behind it, on both sides.
    for side in [-1.0, 1.0] {
        assert!(field.at_section(row(80.0), 4.5 * side).y * side > 0.02);
        assert!(field.at_section(row(100.0), 4.5 * side).y * side < -0.02);
    }
    let far = field.at_section(row(168.0), 0.0).x;
    assert!((far / SPEED - 1.0).abs() < 0.05, "closed again: {far}");
}

#[test]
fn a_bend_runs_faster_on_its_outside_and_both_directions_agree() {
    let arc = |sign: f64| -> Vec<DVec2> { (0..14).map(|i| f64::from(i) * 0.12).map(|a| DVec2::new(a.sin(), sign * (1.0 - a.cos())) * 80.0).collect() };
    for sign in [1.0, -1.0] {
        let field = solve(&river(&arc(sign)), |_| 1.5);
        let row = field.sections() / 2;
        // The centre of the bend is on the side it turns to; `perp` of +X is +Y.
        let (inside, outside) = (field.at_section(row, 9.0 * sign).length(), field.at_section(row, -9.0 * sign).length());
        assert!(outside > 1.2 * inside, "sign {sign}: {outside} outside, {inside} inside");
    }
}

#[test]
fn the_edges_fade_and_the_limit_holds() {
    let depth = |p: DVec2| (1.5 * (1.0 - (p.y / 12.0).powi(2))).max(0.0);
    let field = solve(&straight(), depth);
    let speeds: Vec<f64> = [0.0, 6.0, 9.0, 11.0, 12.0].iter().map(|o| field.at_section(8, *o).length()).collect();
    assert!(speeds.windows(2).all(|w| w[1] < w[0]), "slower towards the bank: {speeds:?}");
    let limited = FlowField::solve(&straight(), &RiverMeshParams::default(), &FlowFieldSettings::new(0.7), &|p| Some(-depth(p))).expect("a river");
    assert!((0..limited.sections()).all(|r| limited.at_section(r, 0.0).length() <= 0.7 + 1e-5));
}

/// Unknown ground is a flat bed, a river without length or with a repeated point has no field.
#[test]
fn bad_input_is_harmless() {
    let params = RiverMeshParams::default();
    let blind = FlowField::solve(&straight(), &params, &settings(), &|_| None).expect("a river");
    assert!((blind.at_section(4, 3.0).x - SPEED).abs() < 1e-3);
    let dry = solve(&straight(), |_| -1.0);
    assert!((0..dry.sections()).all(|r| dry.at_section(r, 0.0) == DVec2::ZERO));
    let mut twice = straight();
    twice[4] = twice[3];
    assert!(FlowField::solve(&twice, &params, &settings(), &|_| None).is_none());
    assert!(FlowField::solve(&twice[..1], &params, &settings(), &|_| None).is_none());
}

/// What is drawn is what the field says, and the point form lands on the same sections.
#[test]
fn the_mesh_carries_the_field() {
    let depth = |p: DVec2| (1.5 * (1.0 - (p.y / 12.0).powi(2))).max(0.0);
    let (spline, params) = (straight(), RiverMeshParams::default());
    let field = solve(&spline, depth);
    let mesh = river_mesh_on(&spline, &params, DVec2::ZERO, Some(&field));
    let columns = params.cross_samples as usize;
    for (i, (uv, flow)) in mesh.uvs.iter().zip(&mesh.flow).enumerate() {
        let v = field.at_section(i / columns, f64::from(uv[0])).as_vec2();
        assert!((v - glam::Vec2::from_array(*flow)).length() < 1e-4, "vertex {i}");
    }
    let samples = river_samples(&spline, &params, DVec2::ZERO);
    let row = samples.iter().position(|s| s.control == Some(5)).expect("a control row");
    assert!((field.at_point(5, 0.0, 2.0) - field.at_section(row, 2.0)).length() < 1e-9);
    assert!((field.at_point(4, 1.0, 2.0) - field.at_section(row, 2.0)).length() < 1e-9);
}

/// A swimmer feels the current that is drawn, in every piece a long river is cut into.
#[test]
fn the_query_reads_the_field() {
    use crate::{WaterBody, WaterKind, WaterShape, WaveTerms, WorldspaceWater};
    let depth = |p: DVec2| (1.5 * (1.0 - (p.y / 12.0).powi(2))).max(0.0);
    let spline = straight();
    let field = std::sync::Arc::new(solve(&spline, depth));
    let piece = |id: &str, points: &[RiverPoint]| WaterBody {
        id: sf_records::RecordId::new(id),
        worldspace: sf_world::WorldspaceId::new("w"),
        kind: WaterKind::River,
        shape: WaterShape::Ribbon { spline: points.to_vec() },
        level: 0.0,
        priority: 1,
        optics: None,
        waves: WaveTerms::for_kind(WaterKind::River),
        flow: None,
    };
    let mut water = WorldspaceWater::new(vec![piece("a", &spline[..8]), piece("b", &spline[7..])]);
    let flow = |w: &WorldspaceWater, x: f64, z: f64| w.sample(sf_coords::WorldPos::from_f64(glam::DVec3::new(x, 0.0, z))).expect("in the river").velocity;
    assert!((f64::from(flow(&water, 120.0, 9.0).x) - SPEED).abs() < 1e-4, "its points' own speed before");
    for (id, first) in [("a", 0), ("b", 7)] {
        water.set_flow(&sf_records::RecordId::new(id), field.clone(), first);
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    for (x, z) in [(40.0, 0.0), (40.0, 9.0), (120.0, -9.0), (132.0, 3.0)] {
        let want = field.at_point((x / 12.0) as usize, (x / 12.0_f64).fract(), z).as_vec2();
        let got = flow(&water, x, z);
        assert!((glam::Vec2::new(got.x, got.z) - want).length() < 1e-4, "{x} {z}: {got} against {want}");
    }
}

#[test]
fn the_masks_depth_is_read_between_its_texels() {
    let mut mask = crate::WetMask::new(3, 2, 2.0, DVec2::new(10.0, 20.0));
    assert_eq!(mask.depth_at(DVec2::new(11.0, 21.0)), None, "no bathymetry");
    mask.depth = Some(vec![0.0, 1.0, f32::NAN, 2.0, 3.0, 4.0]);
    assert_eq!(mask.depth_at(DVec2::new(11.0, 21.0)), Some(1.5));
    assert_eq!(mask.depth_at(DVec2::new(12.0, 20.0)), None, "beside the unknown");
    assert_eq!(mask.depth_at(DVec2::new(9.9, 21.0)), None, "off the grid");
}
