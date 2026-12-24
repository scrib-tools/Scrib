#![allow(clippy::cast_precision_loss)] // counts of test fixtures
#![allow(clippy::float_cmp)] // exact comparisons are the point of these tests
//! WG-E3b: talus candidates. On one straight 60 m scarp of one unit (spec "Tests"): the Pareto size slope of log
//! N(>s) is D within 10 %; size and distance from the scarp foot are rank-correlated with sorting on and not without
//! it; every block lies below the shadow line from its source, on loose ground; a tile built alone matches a larger
//! build bit for bit.

use super::*;

/// Scarp height, m.
const TOP_M: f64 = 60.0;
/// Scarp face angle, deg.
const FACE_DEG: f64 = 80.0;
/// Scarp length along y, m.
const LENGTH_M: f64 = 2000.0;

/// A plateau at `TOP_M` for x < 0, an 80 deg face down to 0 at `x = w`, flat beyond; downslope east; all one unit.
struct Scarp {
    w: f64,
}

impl Scarp {
    fn new() -> Self {
        Self { w: TOP_M / FACE_DEG.to_radians().tan() }
    }
    fn on_face(&self, x: f64, y: f64) -> bool {
        (0.0..self.w).contains(&x) && (0.0..LENGTH_M).contains(&y)
    }
}

impl RockGround for Scarp {
    fn height_m(&self, x: f64, _y: f64) -> f64 {
        if x < 0.0 {
            TOP_M
        } else if x < self.w {
            TOP_M - x * FACE_DEG.to_radians().tan()
        } else {
            0.0
        }
    }
    fn slope_aspect_deg(&self, x: f64, y: f64) -> (f64, f64) {
        (if self.on_face(x, y) { FACE_DEG } else { 0.0 }, 90.0)
    }
    fn cliff(&self, _x: f64, _y: f64) -> bool {
        false
    }
    fn unit(&self, _x: f64, _y: f64) -> Option<&str> {
        Some("basalt")
    }
}

/// A file with one talus row of `size_min..size_max` m and the unit `basalt` (rockfall 1).
fn file(size_min: f64, size_max: f64) -> SpeciesFile {
    let src = format!(
        r#"
[columns]
size_min_m = {{ unit = "m", min = 0.2, max = 40, source = "Guess" }}
size_max_m = {{ unit = "m", min = 0.2, max = 40, source = "Guess" }}

[rocks.talus]
size_min_m = {size_min}
size_max_m = {size_max}

[rock_units.basalt]
talus = [{{ kind = "class", class = "block", weight = 1 }}]
"#
    );
    SpeciesFile::parse_toml(&src).unwrap()
}

/// Dense sources (500/ha, 40 blocks each) so the statistics hold on one scarp.
fn values(size_dim: f64, sort_beta: f64) -> RockValues {
    RockValues { size_dim, sort_beta, talus_parent_per_ha: 500.0, talus_child_mean: 40.0, ..RockValues::default() }
}

/// Every block of the fixture.
const ALL: [f64; 4] = [-200.0, -200.0, 400.0, LENGTH_M + 200.0];

fn talus(file: &SpeciesFile, values: RockValues, rect: [f64; 4]) -> Vec<RockCandidate> {
    RockRules { file, values, seed: 7, tile_m: 256.0, prior: None }.talus_candidates(&Scarp::new(), &no_fields(), rect)
}

/// Least-squares slope of ln N(>s) on ln s at nine log-spaced sizes from `s_min` to `8 s_min`.
fn ccdf_slope(sizes: &[f64], s_min: f64) -> f64 {
    let pts: Vec<(f64, f64)> = (0..=8)
        .map(|k| {
            let s = s_min * 8f64.powf(f64::from(k) / 8.0);
            let n = sizes.iter().filter(|&&x| x > s).count();
            (s.ln(), (n as f64).ln())
        })
        .collect();
    let n = pts.len() as f64;
    let (mx, my) = (pts.iter().map(|p| p.0).sum::<f64>() / n, pts.iter().map(|p| p.1).sum::<f64>() / n);
    let sxy: f64 = pts.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = pts.iter().map(|p| (p.0 - mx).powi(2)).sum();
    sxy / sxx
}

fn ranks(v: &[f64]) -> Vec<f64> {
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|&a, &b| v[a].total_cmp(&v[b]));
    let mut r = vec![0.0; v.len()];
    for (k, &i) in idx.iter().enumerate() {
        r[i] = k as f64;
    }
    r
}

/// Spearman's rank correlation (continuous values: no ties).
fn spearman(a: &[f64], b: &[f64]) -> f64 {
    let (ra, rb) = (ranks(a), ranks(b));
    let n = ra.len() as f64;
    let m = (n - 1.0) / 2.0;
    let c: f64 = ra.iter().zip(&rb).map(|(x, y)| (x - m) * (y - m)).sum();
    let v: f64 = ra.iter().map(|x| (x - m).powi(2)).sum();
    c / v
}

#[test]
fn talus_sizes_follow_the_pareto_slope() {
    // The law itself, by inversion: bounds exact, monotone.
    assert_eq!(pareto_size(0.4, 12.0, 2.0, 0.0), 0.4);
    assert!((pareto_size(0.4, 12.0, 2.0, 1.0 - f64::EPSILON) - 12.0).abs() < 1e-6);
    assert_eq!(pareto_size(3.0, 3.0, 2.0, 0.7), 3.0);
    assert!(pareto_size(0.4, 12.0, 2.0, 0.3) < pareto_size(0.4, 12.0, 2.0, 0.6));
    // A `[params]` entry reaches the values.
    let src = r#"
[params]
"scatter.rock.size_dim" = { v = 1.6, unit = "ratio", min = 1, max = 3.5, source = "Guess" }
"#;
    let f = SpeciesFile::parse_toml(src).unwrap();
    assert_eq!(RockValues::from_declared(&f.declared).unwrap().size_dim, 1.6);
    assert_eq!(RockValues::from_declared(&file(0.4, 12.0).declared).unwrap(), RockValues::default());
    // Kept blocks: slope of log N(>s) within 10 % of D (no sorting, so the cuts do not depend on size).
    let f = file(0.4, 40.0);
    for d in [1.6, 2.0, 3.0] {
        let blocks = talus(&f, values(d, 0.0), ALL);
        assert!(blocks.len() > 10_000, "{} blocks", blocks.len());
        let sizes: Vec<f64> = blocks.iter().map(|b| b.size_m).collect();
        assert!(sizes.iter().all(|s| (0.4..=40.0).contains(s)));
        let slope = ccdf_slope(&sizes, 0.4);
        println!("D {d}: {} blocks, fitted slope {slope:.3}", blocks.len());
        assert!((-slope - d).abs() < 0.1 * d, "D {d}: slope {slope}");
    }
}

#[test]
fn talus_big_blocks_roll_further_with_sorting() {
    let f = file(0.4, 12.0);
    let w = Scarp::new().w;
    let rho = |beta: f64| {
        let blocks = talus(&f, values(2.0, beta), ALL);
        let s: Vec<f64> = blocks.iter().map(|b| b.size_m).collect();
        let dist: Vec<f64> = blocks.iter().map(|b| b.pos[0] - w).collect();
        let r = spearman(&s, &dist);
        println!("beta {beta}: {} blocks, Spearman(size, distance from the foot) {r:.3}", blocks.len());
        r
    };
    let (r0, r4, r10) = (rho(0.0), rho(0.4), rho(1.0));
    // Sanity bands (spec "As built" WG-E3b: the exponential run-out keeps the sorting a modest tendency).
    assert!(r0.abs() < 0.03, "beta 0: {r0}");
    assert!(r4 > 0.08, "beta 0.4: {r4}");
    assert!(r10 > r4 + 0.05, "beta 1: {r10} vs beta 0.4: {r4}");
}

#[test]
fn talus_lies_below_the_shadow_line() {
    let g = Scarp::new();
    let f = file(0.4, 12.0);
    let v = values(2.0, 0.4);
    let blocks = talus(&f, v, ALL);
    assert!(blocks.len() > 10_000);
    let tan = v.shadow_angle_deg.to_radians().tan();
    let mut far = 0.0f64;
    for b in &blocks {
        let [sx, sy] = b.source;
        assert!(g.on_face(sx, sy), "source {:?} off the scarp", b.source);
        let x = (b.pos[0] - sx).hypot(b.pos[1] - sy);
        assert!(x <= v.reach_max_m);
        assert!(g.height_m(sx, sy) - g.height_m(b.pos[0], b.pos[1]) >= x * tan, "block {:?} above the line", b.key);
        assert!(g.slope_aspect_deg(b.pos[0], b.pos[1]).0 <= v.loose_slope_max_deg);
        // Downslope +- the spread: east of its source, within the cone.
        let ang = (b.pos[1] - sy).atan2(b.pos[0] - sx).to_degrees().abs();
        assert!(ang <= v.talus_spread_deg + 1e-9, "angle {ang}");
        far = far.max(b.pos[0] - g.w);
    }
    // Nothing past the shadow line from the scarp top.
    assert!(far <= TOP_M / tan, "farthest {far}");
    // Density falls away from the scarp: the first 20 m below the foot hold more than the next 20 m.
    let band = |a: f64, b: f64| blocks.iter().filter(|c| (a..b).contains(&(c.pos[0] - g.w))).count();
    assert!(band(0.0, 20.0) > band(20.0, 40.0));
    // A unit without a table, or a file without a talus row, sheds nothing.
    let none = SpeciesFile::parse_toml("[rock_units.basalt]\n").unwrap();
    assert!(talus(&none, v, ALL).is_empty());
}

#[test]
fn talus_tile_alone() {
    let f = file(0.4, 12.0);
    let v = values(2.0, 0.4);
    let all = talus(&f, v, ALL);
    for rect in [[0.0, 0.0, 256.0, 256.0], [-37.5, 900.0, 64.0, 1100.25], [8.0, -10.0, 300.0, 12.0]] {
        let alone = talus(&f, v, rect);
        let inside: Vec<RockCandidate> = all
            .iter()
            .filter(|c| c.pos[0] >= rect[0] && c.pos[0] < rect[2] && c.pos[1] >= rect[1] && c.pos[1] < rect[3])
            .copied()
            .collect();
        assert!(!alone.is_empty());
        assert_eq!(alone, inside, "rect {rect:?}");
    }
}

// WG-E3c: outcrop clusters and field stones on a plain: basalt (outcrops, field stones) for y < 1000, tuff (neither)
// beyond; flat for x < 800, a 50 deg slope (past the loose limit) from x = 800.

/// Where the plain turns steep, m.
const STEEP_X: f64 = 800.0;
/// Where basalt gives way to tuff, m.
const TUFF_Y: f64 = 1000.0;

struct Plain;

impl RockGround for Plain {
    fn height_m(&self, _x: f64, _y: f64) -> f64 {
        0.0
    }
    fn slope_aspect_deg(&self, x: f64, _y: f64) -> (f64, f64) {
        (if x >= STEEP_X { 50.0 } else { 0.0 }, 90.0)
    }
    fn cliff(&self, _x: f64, _y: f64) -> bool {
        false
    }
    fn unit(&self, _x: f64, y: f64) -> Option<&str> {
        Some(if y < TUFF_Y { "basalt" } else { "tuff" })
    }
}

/// Outcrop 1-20 m and field 0.3-2 m rows; basalt outcrops and has 100 field stones/ha; tuff has neither.
fn plain_file() -> SpeciesFile {
    let src = r#"
[columns]
size_min_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_max_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
field_stone_per_ha = { unit = "1/ha", min = 0, max = 500, source = "Guess" }

[rocks.outcrop]
size_min_m = 1
size_max_m = 20

[rocks.field]
size_min_m = 0.3
size_max_m = 2

[rock_units.basalt]
field_stone_per_ha = 100
outcrop = [{ kind = "class", class = "block", weight = 1 }]
field = [{ kind = "class", class = "block", weight = 1 }]

[rock_units.tuff]
field_stone_per_ha = 0
"#;
    SpeciesFile::parse_toml(src).unwrap()
}

/// Dense outcrops (10/ha) so the statistics hold.
fn plain_values() -> RockValues {
    RockValues { outcrop_parent_per_ha: 10.0, ..RockValues::default() }
}

const PLAIN: [f64; 4] = [-100.0, -100.0, 1100.0, 1300.0];

fn plain_rules(file: &SpeciesFile) -> RockRules<'_> {
    RockRules { file, values: plain_values(), seed: 11, tile_m: 256.0, prior: None }
}

/// g(r) over `[r0, r1)` of the points in `[0, side)^2`, centres kept `r1` from the border (edge correction).
fn pair_correlation(pts: &[[f64; 2]], side: f64, r0: f64, r1: f64) -> f64 {
    let pts: Vec<[f64; 2]> =
        pts.iter().filter(|p| (0.0..side).contains(&p[0]) && (0.0..side).contains(&p[1])).copied().collect();
    let lambda = pts.len() as f64 / (side * side);
    let centres: Vec<&[f64; 2]> =
        pts.iter().filter(|p| p[0] >= r1 && p[0] <= side - r1 && p[1] >= r1 && p[1] <= side - r1).collect();
    let mut pairs = 0usize;
    for c in &centres {
        pairs += pts.iter().filter(|p| (r0..r1).contains(&(p[0] - c[0]).hypot(p[1] - c[1]))).count();
    }
    let ring = std::f64::consts::PI * (r1 * r1 - r0 * r0);
    pairs as f64 / (centres.len() as f64 * lambda * ring)
}

#[test]
fn outcrop_children_are_smaller_than_their_parent() {
    let f = plain_file();
    let r = plain_rules(&f);
    let v = r.values;
    let rocks = r.outcrop_candidates(&Plain, &no_fields(), PLAIN);
    let parents: std::collections::BTreeMap<_, _> =
        rocks.iter().filter(|c| c.key.offspring == 0).map(|c| ((c.key.tile, c.key.parent), *c)).collect();
    assert!(parents.len() > 500, "{} parents", parents.len());
    let mut children = 0usize;
    for c in &rocks {
        assert_eq!(c.key.context, RockContext::Outcrop);
        // Only outcropping units; parents are exempt from the loose-slope drop, children are not.
        assert!(c.source[1] < TUFF_Y, "parent {:?} in tuff", c.source);
        if c.key.offspring == 0 {
            assert!((v.outcrop_parent_min_m..=20.0).contains(&c.size_m), "parent size {}", c.size_m);
            continue;
        }
        assert!(c.pos[0] < STEEP_X, "loose child on steep ground at {:?}", c.pos);
        let d = (c.pos[0] - c.source[0]).hypot(c.pos[1] - c.source[1]);
        assert!(d <= THOMAS_REACH_SIGMAS * v.cluster_sigma_m);
        assert!(c.size_m >= 1.0);
        if let Some(p) = parents.get(&(c.key.tile, c.key.parent)) {
            assert_eq!(p.pos, c.source);
            assert!(c.size_m <= v.child_size_ratio * p.size_m, "child {} vs parent {}", c.size_m, p.size_m);
            children += 1;
        }
    }
    println!("{} parents, {children} children checked against theirs", parents.len());
    assert!(children > 2000, "{children} children");
    assert!(rocks.iter().any(|c| c.key.offspring == 0 && c.source[0] >= STEEP_X), "a parent on steep ground");
}

#[test]
fn outcrops_and_field_stones_clump_at_sigma() {
    let f = plain_file();
    let r = plain_rules(&f);
    let v = r.values;
    let side = 700.0;
    let outcrop: Vec<[f64; 2]> = r.outcrop_candidates(&Plain, &no_fields(), PLAIN).iter().map(|c| c.pos).collect();
    let field_c = r.field_candidates(&Plain, &no_fields(), PLAIN);
    let field: Vec<[f64; 2]> = field_c.iter().map(|c| c.pos).collect();
    let (so, sf) = (v.cluster_sigma_m, v.field_cluster_sigma_m);
    let (go, gf) =
        (pair_correlation(&outcrop, side, 0.5 * so, so), pair_correlation(&field, side, 0.5 * sf, sf));
    println!("g(0.5-1 sigma): outcrop {go:.2}, field {gf:.2}");
    assert!(go > 1.5, "outcrop g {go}");
    assert!(gf > 1.5, "field g {gf}");
    // Field stones: none on ground past the loose slope or in a unit without them; sizes in the row's range;
    // the flat basalt count near the declared density (sanity band).
    assert!(field_c.iter().all(|c| c.pos[0] < STEEP_X && c.source[1] < TUFF_Y && (0.3..=2.0).contains(&c.size_m)));
    let n = field_c.iter().filter(|c| (0.0..STEEP_X).contains(&c.pos[0]) && (100.0..900.0).contains(&c.pos[1])).count();
    let want = 100.0 * STEEP_X * 800.0 / M2_PER_HA;
    println!("{n} field stones on {want} expected");
    assert!((n as f64 - want).abs() < 0.1 * want, "{n} vs {want}");
    // No row, no rocks.
    let none = SpeciesFile::parse_toml("[rock_units.basalt]\n").unwrap();
    let rn = RockRules { file: &none, values: v, seed: 11, tile_m: 256.0, prior: None };
    assert!(rn.outcrop_candidates(&Plain, &no_fields(), PLAIN).is_empty() && rn.field_candidates(&Plain, &no_fields(), PLAIN).is_empty());
}

#[test]
fn outcrops_and_field_stones_tile_alone() {
    let f = plain_file();
    let r = plain_rules(&f);
    for build in [RockRules::outcrop_candidates, RockRules::field_candidates] {
        let all = build(&r, &Plain, &no_fields(), PLAIN);
        for rect in [[0.0, 0.0, 256.0, 256.0], [-37.5, 700.0, 64.0, 1100.25], [500.0, -10.0, 900.0, 12.0]] {
            let alone = build(&r, &Plain, &no_fields(), rect);
            let inside: Vec<RockCandidate> = all
                .iter()
                .filter(|c| c.pos[0] >= rect[0] && c.pos[0] < rect[2] && c.pos[1] >= rect[1] && c.pos[1] < rect[3])
                .copied()
                .collect();
            assert!(!alone.is_empty(), "rect {rect:?}");
            assert_eq!(alone, inside, "rect {rect:?}");
        }
    }
}

// WG-E3e: mesh pick and pose. Synthetic kept rocks (talus, one per parent index) on flat ground or on a 30 deg slope
// facing east. Basalt's talus entries: classes `a` (weight 1) and `b` (weight 3), the pack model `m` (axis 2 m, scale
// 0.5-2: sizes 1-4 m, weight 1); `bare` lists only `m`. Row 0.4-12 m, default sinks, align from the file.

/// A uniform slope of `slope_deg` facing east (0: flat); unit `unit` everywhere.
struct Slope {
    slope_deg: f64,
    unit: &'static str,
}

impl RockGround for Slope {
    fn height_m(&self, x: f64, _y: f64) -> f64 {
        -x * self.slope_deg.to_radians().tan()
    }
    fn slope_aspect_deg(&self, _x: f64, _y: f64) -> (f64, f64) {
        (self.slope_deg, 90.0)
    }
    fn cliff(&self, _x: f64, _y: f64) -> bool {
        false
    }
    fn unit(&self, _x: f64, _y: f64) -> Option<&str> {
        Some(self.unit)
    }
}

fn pick_file(align: f64) -> SpeciesFile {
    let src = format!(
        r#"
[columns]
size_min_m = {{ unit = "m", min = 0.2, max = 40, source = "Guess" }}
size_max_m = {{ unit = "m", min = 0.2, max = 40, source = "Guess" }}
align = {{ unit = "ratio", min = 0, max = 1, source = "Guess" }}

[rocks.talus]
size_min_m = 0.4
size_max_m = 12
align = {align}

[rock_units.basalt]
talus = [
  {{ kind = "class", class = "a", weight = 1 }},
  {{ kind = "class", class = "b", weight = 3 }},
  {{ kind = "model", model = "m", axis_m = 2, scale_min = 0.5, scale_max = 2, weight = 1 }},
]

[rock_units.bare]
talus = [{{ kind = "model", model = "m", axis_m = 2, scale_min = 0.5, scale_max = 2, weight = 1 }}]
"#
    );
    SpeciesFile::parse_toml(&src).unwrap()
}

fn pick_params(share: f64, tilt: f64) -> crate::scatter::Params {
    crate::scatter::Params { rock_pack_model_share: share, rock_tilt_jitter_deg: tilt, ..crate::scatter::Params::default() }
}

/// `n` kept talus rocks of size `size(i)`, keys (tile 0 0, parent i, offspring 0).
fn rocks(n: u32, size: impl Fn(u32) -> f64) -> Vec<RockCandidate> {
    (0..n)
        .map(|i| RockCandidate {
            key: RockKey { context: RockContext::Talus, tile: (0, 0), parent: i, offspring: 0 },
            pos: [f64::from(i % 100), f64::from(i / 100)],
            size_m: size(i),
            tiebreak: 0,
            source: [0.0, 0.0],
            regime: None,
        })
        .collect()
}

fn name(e: &RockEntry) -> &str {
    match e {
        RockEntry::Class { class, .. } => class,
        RockEntry::Model { model, .. } => model,
    }
}

/// `|got - p n| <= 3 sqrt(n p (1 - p))`.
fn within_3_sigma(got: usize, n: usize, p: f64) -> bool {
    let (g, n) = (got as f64, n as f64);
    (g - p * n).abs() <= 3.0 * (n * p * (1.0 - p)).sqrt()
}

#[test]
fn pick_entry_shares_hold_within_three_sigma() {
    let f = pick_file(0.0);
    let g = Slope { slope_deg: 0.0, unit: "basalt" };
    for share in [0.25, 0.5, 0.8] {
        let prm = pick_params(share, 15.0);
        // s = 2 m: the model fits; the kind first at `share`, then a:b = 1:3 among the classes.
        let picks: Vec<_> = rocks(10_000, |_| 2.0).iter().map(|c| pick(&f, &prm, &g, c).unwrap()).collect();
        let m = picks.iter().filter(|p| name(p.entry) == "m").count();
        let a = picks.iter().filter(|p| name(p.entry) == "a").count();
        assert!(within_3_sigma(m, picks.len(), share), "share {share}: {m} models of {}", picks.len());
        assert!(within_3_sigma(a, picks.len() - m, 0.25), "share {share}: {a} a of {} classes", picks.len() - m);
    }
    // s = 8 m: no model fits, the classes carry every rock at 1:3.
    let prm = pick_params(0.5, 15.0);
    let picks: Vec<_> = rocks(10_000, |_| 8.0).iter().map(|c| pick(&f, &prm, &g, c).unwrap()).collect();
    assert!(picks.iter().all(|p| matches!(p.entry, RockEntry::Class { .. })));
    let a = picks.iter().filter(|p| name(p.entry) == "a").count();
    assert!(within_3_sigma(a, picks.len(), 0.25), "{a} a of {}", picks.len());
}

#[test]
fn pick_never_draws_a_pack_model_outside_its_scale_range() {
    let f = pick_file(0.0);
    let g = Slope { slope_deg: 0.0, unit: "basalt" };
    let sized = rocks(10_000, |i| pareto_size(0.4, 12.0, 1.0, f64::from(i) / 10_000.0));
    for share in [0.0, 0.5, 1.0] {
        let prm = pick_params(share, 15.0);
        let mut models = 0;
        for c in &sized {
            let p = pick(&f, &prm, &g, c).unwrap();
            let fits = (1.0..=4.0).contains(&c.size_m);
            match p.entry {
                RockEntry::Model { axis_m, .. } => {
                    models += 1;
                    assert!(fits, "model at {} m", c.size_m);
                    assert_eq!(p.scale, c.size_m / axis_m);
                }
                RockEntry::Class { .. } => {
                    assert_eq!(p.scale, c.size_m);
                    // Share 1: a pack model wherever one fits.
                    assert!(!(share == 1.0 && fits), "class at {} m with share 1", c.size_m);
                }
            }
        }
        // Share 0: library only.
        assert_eq!(models == 0, share == 0.0, "share {share}: {models} models");
    }
    // A unit with only pack models: share 0 leaves its rocks without a mesh; share 0.5 gives them the model where it
    // fits and nothing elsewhere.
    let bare = Slope { slope_deg: 0.0, unit: "bare" };
    for c in &sized {
        assert!(pick(&f, &pick_params(0.0, 15.0), &bare, c).is_none());
        let p = pick(&f, &pick_params(0.5, 15.0), &bare, c);
        assert_eq!(p.is_some(), (1.0..=4.0).contains(&c.size_m), "{} m", c.size_m);
    }
}

#[test]
fn pick_sinks_small_stones_deep_and_big_blocks_high() {
    let f = pick_file(0.0);
    let g = Slope { slope_deg: 0.0, unit: "basalt" };
    let prm = pick_params(0.5, 15.0);
    let row = &f.rocks[&RockContext::Talus];
    let sink = |s: f64| pick(&f, &prm, &g, &rocks(1, |_| s)[0]).unwrap().sink;
    assert_eq!(sink(0.4), row.sink_small);
    assert_eq!(sink(12.0), row.sink_large);
    let mid = sink((0.4f64 * 12.0).sqrt());
    assert!((mid - f64::midpoint(row.sink_small, row.sink_large)).abs() < 1e-12, "{mid}");
    assert!(sink(1.0) > sink(5.0));
}

fn angle_deg(a: [f64; 3], b: [f64; 3]) -> f64 {
    (a[0] * b[0] + a[1] * b[1] + a[2] * b[2]).clamp(-1.0, 1.0).acos().to_degrees()
}

#[test]
fn pick_up_follows_align_and_tilts_within_the_jitter() {
    let g = Slope { slope_deg: 30.0, unit: "basalt" };
    let normal = [30f64.to_radians().sin(), 0.0, 30f64.to_radians().cos()];
    let cs = rocks(2000, |_| 2.0);
    // No jitter: align 0 is upright, align 1 the normal (leaning downslope, east).
    for (align, want) in [(0.0, [0.0, 0.0, 1.0]), (1.0, normal)] {
        let f = pick_file(align);
        for c in &cs {
            let up = pick(&f, &pick_params(0.5, 0.0), &g, c).unwrap().up;
            assert!(angle_deg(up, want) < 1e-6, "align {align}: {up:?}");
        }
    }
    // Jitter 15 deg: every up within 15 deg of the aligned axis, spread over the range; yaw over the turn.
    let f = pick_file(1.0);
    let picks: Vec<_> = cs.iter().map(|c| pick(&f, &pick_params(0.5, 15.0), &g, c).unwrap()).collect();
    let tilts: Vec<f64> = picks.iter().map(|p| angle_deg(p.up, normal)).collect();
    assert!(tilts.iter().all(|t| *t <= 15.0 + 1e-9));
    assert!(tilts.iter().any(|t| *t > 14.0) && tilts.iter().any(|t| *t < 1.0));
    assert!(picks.iter().all(|p| (0.0..std::f64::consts::TAU).contains(&p.yaw_rad) && p.up.iter().all(|v| v.is_finite())));
    assert!(picks.iter().any(|p| p.yaw_rad > 6.0) && picks.iter().any(|p| p.yaw_rad < 0.3));
}

#[test]
fn pick_tile_alone() {
    let f = file(0.4, 12.0);
    let v = values(2.0, 0.4);
    let prm = pick_params(0.5, 15.0);
    let g = Scarp::new();
    let all = talus(&f, v, ALL);
    for rect in [[0.0, 0.0, 256.0, 256.0], [-37.5, 900.0, 64.0, 1100.25]] {
        let alone: Vec<_> = talus(&f, v, rect).iter().map(|c| pick(&f, &prm, &g, c)).collect();
        let inside: Vec<_> = all
            .iter()
            .filter(|c| c.pos[0] >= rect[0] && c.pos[0] < rect[2] && c.pos[1] >= rect[1] && c.pos[1] < rect[3])
            .map(|c| pick(&f, &prm, &g, c))
            .collect();
        assert!(!alone.is_empty() && alone.iter().all(Option::is_some));
        assert_eq!(alone, inside, "rect {rect:?}");
    }
}

// RG-9j: the regime key. On the plain ground over a two-class grid (taiga west of x = 450, desert east), basalt's
// frost override swaps its outcrop and field entries for `frost_block` and triples its field stones.

/// Fields with no class anywhere (the rock layer without a climate).
fn no_fields() -> crate::scatter_fields::NeutralFields {
    crate::scatter_fields::NeutralFields {
        sample: crate::scatter_fields::FieldSample {
            temperature_c: 10.0,
            precipitation_mm: 800.0,
            moisture: 0.5,
            class: None,
            slope_deg: 0.0,
            aspect_deg: 0.0,
            altitude_m: 100.0,
            curvature: 0.0,
            water_distance_m: 1000.0,
        },
        class_names: Vec::new(),
    }
}

/// 100 m samples over the plain rect: class 0 (`taiga`) in columns 0-6 (x < 450), class 1 (`desert`) east of it.
fn two_class_fields() -> crate::scatter_fields::GridFields {
    let mut g = crate::scatter_fields::GridFields::filled(
        15,
        17,
        100.0,
        [-200.0, 1400.0],
        &no_fields().sample,
        vec!["taiga".to_owned(), "desert".to_owned()],
    );
    for (i, c) in g.classes.iter_mut().enumerate() {
        *c = u8::from(i % 15 >= 7);
    }
    g
}

/// The plain file with `[rock_regimes]` (taiga frost, desert arid) and, with `overrides`, basalt's frost table.
fn regime_file(overrides: bool) -> SpeciesFile {
    let mut src = r#"
[columns]
size_min_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_max_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
field_stone_per_ha = { unit = "1/ha", min = 0, max = 500, source = "Guess" }

[rocks.outcrop]
size_min_m = 1
size_max_m = 20

[rocks.field]
size_min_m = 0.3
size_max_m = 2

[rock_regimes]
"taiga" = "frost"
"desert" = "arid"

[rock_units.basalt]
field_stone_per_ha = 100
outcrop = [{ kind = "class", class = "block", weight = 1 }]
field = [{ kind = "class", class = "block", weight = 1 }]

[rock_units.tuff]
field_stone_per_ha = 0
"#
    .to_owned();
    if overrides {
        src.push_str(
            r#"
[rock_units.basalt.regime.frost]
field_stone_per_ha = 300
outcrop = [{ kind = "class", class = "frost_block", weight = 1 }]
field = [{ kind = "class", class = "frost_block", weight = 1 }]
"#,
        );
    }
    SpeciesFile::parse_toml(&src).unwrap()
}

fn plain_rocks(r: &RockRules<'_>, fields: &dyn Fields, rect: [f64; 4]) -> Vec<RockCandidate> {
    let mut v = r.outcrop_candidates(&Plain, fields, rect);
    v.extend(r.field_candidates(&Plain, fields, rect));
    v
}

#[test]
fn every_rock_of_a_frost_parent_draws_only_frost_entries() {
    let f = regime_file(true);
    let r = plain_rules(&f);
    let fields = two_class_fields();
    let frost = f.rock_regime_names.iter().position(|n| n == "frost").and_then(|i| u8::try_from(i).ok());
    let prm = pick_params(0.5, 0.0);
    let rocks = plain_rocks(&r, &fields, PLAIN);
    let (mut n_frost, mut n_arid) = ([0usize; 2], [0usize; 2]);
    for c in &rocks {
        let parent_frost = Fields::sample(&fields, c.source[0], c.source[1]).class == Some(0);
        assert_eq!(c.regime == frost, parent_frost, "{:?}: the regime is the parent's", c.key);
        assert!(c.regime.is_some(), "both classes map");
        let p = pick(&f, &prm, &Plain, c).unwrap();
        assert_eq!(name(p.entry), if parent_frost { "frost_block" } else { "block" }, "{:?}", c.key);
        let k = usize::from(c.key.context == RockContext::Field);
        if parent_frost { n_frost[k] += 1; } else { n_arid[k] += 1; }
        assert_eq!(parent_frost, c.source[0] < 450.0, "taiga lies west of x = 450");
    }
    assert!(n_frost.iter().chain(&n_arid).all(|&n| n > 100), "frost {n_frost:?}, arid {n_arid:?}");
    // The frost half (x in [-100, 450)) is 550 m wide, the arid one 350 m of flat ground (steep from `STEEP_X`):
    // per metre the frost field stones are about three times denser (300 vs 100 per ha).
    let per_m = |n: usize, w: f64| n as f64 / w;
    let ratio = per_m(n_frost[1], 550.0) / per_m(n_arid[1], STEEP_X - 450.0);
    assert!((2.0..4.5).contains(&ratio), "frost / arid field-stone density {ratio}");
}

#[test]
fn without_rock_regimes_the_rocks_are_todays() {
    let plain = plain_file();
    let grid = two_class_fields();
    let today = plain_rocks(&plain_rules(&plain), &no_fields(), PLAIN);
    assert!(!today.is_empty());
    assert_eq!(plain_rocks(&plain_rules(&plain), &grid, PLAIN), today, "no table: the climate is never read");
    assert!(today.iter().all(|c| c.regime.is_none()));
    let mapped = regime_file(false);
    let tagged = plain_rocks(&plain_rules(&mapped), &grid, PLAIN);
    let untag = |v: &[RockCandidate]| v.iter().map(|c| RockCandidate { regime: None, ..*c }).collect::<Vec<_>>();
    assert_eq!(untag(&tagged), today, "a map with no override only tags the rocks");
    assert!(tagged.iter().all(|c| c.regime.is_some()));
    let prm = pick_params(0.5, 0.0);
    for (a, b) in tagged.iter().zip(&today) {
        assert_eq!(pick(&mapped, &prm, &Plain, a), pick(&plain, &prm, &Plain, b));
    }
}

#[test]
fn regime_rocks_tile_alone() {
    let f = regime_file(true);
    let r = plain_rules(&f);
    let fields = two_class_fields();
    let all = plain_rocks(&r, &fields, PLAIN);
    for rect in [[300.0, 0.0, 556.0, 256.0], [-37.5, 700.0, 640.0, 1100.25]] {
        let alone = plain_rocks(&r, &fields, rect);
        let inside: Vec<RockCandidate> = all
            .iter()
            .filter(|c| c.pos[0] >= rect[0] && c.pos[0] < rect[2] && c.pos[1] >= rect[1] && c.pos[1] < rect[3])
            .copied()
            .collect();
        assert!(!alone.is_empty(), "rect {rect:?}");
        let key = |v: &[RockCandidate]| {
            let mut v = v.to_vec();
            v.sort_by_key(|c| c.key);
            v
        };
        assert_eq!(key(&alone), key(&inside), "rect {rect:?}");
    }
}

// WG-E3f.2: the field-stone region prior on the parent intensity.

/// FNV-1a over every field of the candidates (keys, position, size, tiebreak, source, regime bits).
fn digest(v: &[RockCandidate]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325_u64;
    let mut eat = |w: u64| {
        for b in w.to_le_bytes() {
            h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for c in v {
        eat(u64::from(c.key.parent) << 32 | u64::from(c.key.offspring));
        eat(c.key.tile.0 as u64 ^ (c.key.tile.1 as u64) << 32);
        for f in [c.pos[0], c.pos[1], c.size_m, c.source[0], c.source[1]] {
            eat(f.to_bits());
        }
        eat(c.tiebreak);
        eat(c.regime.map_or(0, |r| u64::from(r) + 1));
    }
    h
}

#[test]
fn field_stones_without_a_prior_are_todays() {
    let f = plain_file();
    let got = digest(&plain_rules(&f).field_candidates(&Plain, &no_fields(), PLAIN));
    // Captured on the code before the prior existed (2026-11-27).
    assert_eq!(got, 0x3a24_ed5c_19d4_3d6b, "field digest {got:#018x}");
}

/// Prior 0.5 west of `x = 400`, 1 east (the flat basalt plain is x < 800, 100 <= y < 900 kept off the edges).
fn half_prior(x: f64, _y: f64) -> f64 {
    if x < 400.0 { 0.5 } else { 1.0 }
}

fn count_in(v: &[RockCandidate], x0: f64, x1: f64) -> usize {
    v.iter().filter(|c| (x0..x1).contains(&c.pos[0]) && (100.0..900.0).contains(&c.pos[1])).count()
}

#[test]
fn a_prior_of_half_halves_the_field_stones_within_three_sigma() {
    let f = plain_file();
    let r = RockRules { prior: Some(&half_prior), ..plain_rules(&f) };
    let got = r.field_candidates(&Plain, &no_fields(), PLAIN);
    // 100 stones/ha on 400 x 800 m: 3200 at prior 1, 1600 at 0.5. A Thomas count varies as n (1 + child mean).
    let full = 100.0 * 400.0 * 800.0 / M2_PER_HA;
    let m = r.values.field_child_mean;
    for (n, want) in [(count_in(&got, 0.0, 400.0), 0.5 * full), (count_in(&got, 400.0, STEEP_X), full)] {
        let sigma = (want * (1.0 + m)).sqrt();
        println!("{n} field stones on {want} expected (sigma {sigma:.0})");
        assert!((n as f64 - want).abs() <= 3.0 * sigma, "{n} vs {want}");
    }
    // Clamped: a prior above `region_prior_max` places what the max places, a negative or NaN one nothing.
    let pmax = f.values.region_prior_max;
    let at = |p: &(dyn Fn(f64, f64) -> f64 + Sync)| RockRules { prior: Some(p), ..plain_rules(&f) }.field_candidates(&Plain, &no_fields(), PLAIN);
    assert_eq!(at(&|_, _| 4.0 * pmax), at(&move |_, _| pmax));
    assert!(at(&|_, _| -1.0).is_empty() && at(&|_, _| f64::NAN).is_empty());
}

#[test]
fn field_stones_with_a_prior_tile_alone() {
    let f = plain_file();
    let r = RockRules { prior: Some(&half_prior), ..plain_rules(&f) };
    let all = r.field_candidates(&Plain, &no_fields(), PLAIN);
    for rect in [[300.0, 0.0, 556.0, 256.0], [-37.5, 700.0, 640.0, 1100.25], [390.0, 100.0, 410.0, 900.0]] {
        let alone = r.field_candidates(&Plain, &no_fields(), rect);
        let inside: Vec<RockCandidate> = all
            .iter()
            .filter(|c| c.pos[0] >= rect[0] && c.pos[0] < rect[2] && c.pos[1] >= rect[1] && c.pos[1] < rect[3])
            .copied()
            .collect();
        assert!(!alone.is_empty(), "rect {rect:?}");
        assert_eq!(alone, inside, "rect {rect:?}");
    }
}

// Size tiers and the unit size scale. Basalt at scale 1.5 (y < 1000), tuff at 0.5; three tiers in every context.

const TIERED: &str = r#"
[params]
"scatter.rock.outcrop_parent_per_ha" = { v = 10, unit = "1/ha", min = 0, max = 50, source = "Guess" }
"scatter.rock.talus_parent_per_ha" = { v = 500, unit = "1/ha", min = 0, max = 500, source = "Guess" }
[columns]
size_min_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_max_m = { unit = "m", min = 0.2, max = 40, source = "Guess" }
size_scale = { unit = "ratio", min = 0.3, max = 3, source = "Guess" }
count_mean = { unit = "count", min = 0, max = 60, source = "Guess" }
ring = { unit = "ratio", min = 0, max = 8, source = "Guess" }
downslope = { unit = "ratio", min = 0, max = 1, source = "Guess" }
[[rocks.talus.tier]]
size_m = [5, 9]
[[rocks.talus.tier]]
size_m = [1.3, 2.2]
count_mean = 6
[[rocks.talus.tier]]
size_m = [0.35, 0.55]
count_mean = 20
[[rocks.outcrop.tier]]
size_m = [6, 14]
[[rocks.outcrop.tier]]
size_m = [1.4, 2.6]
count_mean = 4
ring = [0, 0.5]
[[rocks.outcrop.tier]]
size_m = [0.3, 0.6]
count_mean = 16
ring = [0, 6]
downslope = 1
[[rocks.field.tier]]
size_m = [1.2, 2]
[[rocks.field.tier]]
size_m = [0.3, 0.5]
count_mean = 6
ring = [0, 2]
[rock_units.basalt]
size_scale = 1.5
outcrop = [{ kind = "class", class = "block", weight = 1 }]
[rock_units.tuff]
size_scale = 0.5
outcrop = [{ kind = "class", class = "block", weight = 1 }]
"#;

type Build<'a> = fn(&RockRules<'a>, &dyn RockGround, &dyn Fields, [f64; 4]) -> Vec<RockCandidate>;

fn tiered_rules(file: &SpeciesFile) -> RockRules<'_> {
    RockRules { file, values: RockValues::from_declared(&file.declared).unwrap(), seed: 5, tile_m: 256.0, prior: None }
}

/// The candidates over neighbouring tiles as one build and tile by tile: the same.
fn tiles_match<'a>(build: Build<'a>, r: &RockRules<'a>, ground: &dyn RockGround, [nx, ny]: [i32; 2]) -> Vec<RockCandidate> {
    let (t, far) = (256.0, [f64::from(nx) * 256.0, f64::from(ny) * 256.0]);
    let all = build(r, ground, &no_fields(), [0.0, 0.0, far[0], far[1]]);
    let mut parts = Vec::new();
    for i in 0..nx * ny {
        let (x, y) = (f64::from(i % nx) * t, f64::from(i / nx) * t);
        parts.extend(build(r, ground, &no_fields(), [x, y, x + t, y + t]));
    }
    parts.sort_unstable_by_key(|c| c.key);
    assert_eq!(parts, all, "tiles alone against one build");
    // Groups do cross the borders, or the check says nothing.
    let tile = |c: &RockCandidate| ((c.pos[0] / t).floor() as i32, (c.pos[1] / t).floor() as i32);
    assert!(all.windows(2).any(|w| (w[0].key.tile, w[0].key.parent) == (w[1].key.tile, w[1].key.parent) && tile(&w[0]) != tile(&w[1])));
    all
}

#[test]
fn tiers_leave_their_gaps_empty_and_followers_outside_the_leading_rock() {
    let f = SpeciesFile::parse_toml(TIERED).unwrap();
    let r = tiered_rules(&f);
    let cases: [(Build<'_>, &dyn RockGround, RockContext, [i32; 2]); 3] = [
        (RockRules::talus_candidates, &Scarp::new(), RockContext::Talus, [1, 8]),
        (RockRules::outcrop_candidates, &Plain, RockContext::Outcrop, [3, 5]),
        (RockRules::field_candidates, &Plain, RockContext::Field, [3, 5]),
    ];
    for (build, ground, context, tiles) in cases {
        let rocks = tiles_match(build, &r, ground, tiles);
        let row = &f.rocks[&context];
        let leads: std::collections::BTreeMap<_, _> =
            rocks.iter().filter(|c| c.key.offspring == 0).map(|c| ((c.key.tile, c.key.parent), *c)).collect();
        let (mut n, mut checked) = (vec![0usize; row.tiers.len()], 0);
        let mut scales = [0usize; 2];
        for c in &rocks {
            let scale = if ground.unit(c.source[0], c.source[1]) == Some("tuff") { 0.5 } else { 1.5 };
            scales[usize::from(scale > 1.0)] += 1;
            // The gap: every size, its unit's scale taken off, lies inside one tier.
            let s = c.size_m / scale;
            let t = row.tiers.iter().position(|t| s >= t.size_m[0] - 1e-9 && s <= t.size_m[1] + 1e-9);
            let t = t.unwrap_or_else(|| panic!("{context:?}: {s} m is in no tier"));
            assert_eq!((t == 0, row.tier_of(s)), (c.key.offspring == 0, Some(t)));
            n[t] += 1;
            if let Some(lead) = leads.get(&(c.key.tile, c.key.parent)).filter(|_| t > 0) {
                let d = (c.pos[0] - lead.pos[0]).hypot(c.pos[1] - lead.pos[1]);
                let gap = (d - f64::midpoint(lead.size_m, c.size_m)) / (lead.size_m / 2.0);
                assert!(gap > row.tiers[t].ring[0] - 1e-6 && gap < row.tiers[t].ring[1] + 1e-6, "{context:?} tier {t}: gap {gap}");
                checked += 1;
            }
        }
        println!("{context:?}: {n:?} rocks per tier, {} groups, {checked} followers", leads.len());
        assert!(checked > 500 && n.windows(2).all(|w| w[1] > w[0]));
        assert!(scales[1] > 0 && (context == RockContext::Talus || scales[0] > 0), "both scales");
    }
    assert_eq!(r.size_max_m(), 21.0, "the largest rock of the largest scale: the competition halo");
}

/// `downslope` 1: no stone of that tier above its leading rock on a slope; the tier without it lies all round.
#[test]
fn a_downslope_tier_lies_below_its_leading_rock() {
    let f = SpeciesFile::parse_toml(TIERED).unwrap();
    let g = Slope { slope_deg: 20.0, unit: "basalt" };
    let rocks = tiered_rules(&f).outcrop_candidates(&g, &no_fields(), [0.0, 0.0, 700.0, 700.0]);
    let (mut middle, mut small) = ([0usize; 2], [0usize; 2]);
    for c in rocks.iter().filter(|c| c.key.offspring > 0) {
        let n = if c.size_m > 1.5 { &mut middle } else { &mut small };
        n[usize::from(c.pos[0] > c.source[0])] += 1; // downslope is east
    }
    println!("above and below: middle {middle:?}, small {small:?}");
    assert!(small[0] == 0 && small[1] > 1000 && middle[0] * 10 > middle[1] * 8);
}

/// The share of a 14 m rock's debris that the competition removes, with an offset from its centre (no tiers) and with
/// tiers of the same numbers.
#[test]
fn tiers_keep_the_debris_of_a_big_rock() {
    let lost = |outcrop: &str| {
        let head = "[params]\n\"scatter.rock.outcrop_parent_min_m\" = { v = 13.9, unit = \"m\", min = 1, max = 40, source = \"Guess\" }\n";
        let f = SpeciesFile::parse_toml(&format!("{head}{}{outcrop}\n[rock_units.basalt]\noutcrop = [{{ kind = \"class\", class = \"block\", weight = 1 }}]", &TIERED[TIERED.find("[columns]").unwrap()..TIERED.find("[[rocks").unwrap()])).unwrap();
        let r = RockRules { values: RockValues { outcrop_parent_per_ha: 1.0, ..tiered_rules(&f).values }, ..tiered_rules(&f) };
        let g = Slope { slope_deg: 0.0, unit: "basalt" };
        let rocks = r.outcrop_candidates(&g, &no_fields(), [0.0, 0.0, 2560.0, 2560.0]);
        let won = crate::scatter::compete_rocks(&rocks, r.values.rock_k, 3);
        let debris: Vec<bool> = rocks.iter().zip(&won).filter(|(c, _)| c.key.offspring > 0).map(|(_, w)| *w).collect();
        assert!(debris.len() > 2000);
        debris.iter().filter(|w| !**w).count() as f64 / debris.len() as f64
    };
    let before = lost("[rocks.outcrop]\nsize_min_m = 1\nsize_max_m = 14");
    let after = lost("[[rocks.outcrop.tier]]\nsize_m = [13.9, 14]\n[[rocks.outcrop.tier]]\nsize_m = [1.4, 2.6]\ncount_mean = 4\nring = [0, 0.5]\n[[rocks.outcrop.tier]]\nsize_m = [0.3, 0.6]\ncount_mean = 16\nring = [0, 1]");
    println!("debris of a 14 m rock lost to the competition: {before:.2} without tiers, {after:.2} with");
    assert!(after < 0.5 * before);
}

/// Without tiers a unit's `size_scale` multiplies its sizes and moves nothing.
#[test]
fn a_size_scale_scales_the_same_rocks() {
    let columns = "[columns]\nsize_min_m = { unit = \"m\", min = 0.2, max = 40, source = \"Guess\" }\nsize_max_m = { unit = \"m\", min = 0.2, max = 40, source = \"Guess\" }\nsize_scale = { unit = \"ratio\", min = 0.3, max = 3, source = \"Guess\" }\n";
    let rows = "[rocks.talus]\nsize_min_m = 0.4\nsize_max_m = 12\n[rocks.outcrop]\nsize_min_m = 1\nsize_max_m = 20\n[rocks.field]\nsize_min_m = 0.3\nsize_max_m = 2\n";
    let list = "[{ kind = \"class\", class = \"a\", weight = 1 }]";
    let of = |scale: &str| SpeciesFile::parse_toml(&format!("{columns}{rows}[rock_units.basalt]\n{scale}\ntalus = {list}\noutcrop = {list}\nfield = {list}")).unwrap();
    let (one, two) = (of(""), of("size_scale = 2"));
    let all = |f: &SpeciesFile| {
        let r = tiered_rules(f);
        let mut v = r.talus_candidates(&Scarp::new(), &no_fields(), ALL);
        v.extend(plain_rocks(&r, &no_fields(), PLAIN));
        v
    };
    let (a, b) = (all(&one), all(&two));
    assert!(a.len() > 1000 && a.len() == b.len());
    let prm = pick_params(0.5, 15.0);
    for (a, b) in a.iter().zip(&b) {
        assert_eq!(*b, RockCandidate { size_m: 2.0 * a.size_m, ..*a });
        let sink = |f: &SpeciesFile, c| pick(f, &prm, &Slope { slope_deg: 0.0, unit: "basalt" }, c).unwrap().sink;
        assert_eq!(sink(&one, a), sink(&two, b), "as deep in its row");
    }
    assert_eq!(tiered_rules(&two).size_max_m(), 40.0);
}

#[test]
fn bad_tiers_are_refused_and_narrow_gaps_warned_of() {
    let f = SpeciesFile::parse_toml(TIERED).unwrap();
    assert!(f.warnings().is_empty(), "{:?}", f.warnings());
    let text = f.to_toml().unwrap();
    let g = SpeciesFile::parse_toml(&text).unwrap();
    assert!(f == g && text == g.to_toml().unwrap(), "written and read back");
    let with = |from: &str, to: &str| {
        assert!(TIERED.contains(from), "{from}");
        SpeciesFile::parse_toml(&TIERED.replacen(from, to, 1))
    };
    for (from, to, want) in [
        ("size_m = [1.4, 2.6]", "size_m = [1.4, 6]", "Outcrop tier 2 [1.4, 6] m overlaps the tier above it, [6, 14] m"),
        ("size_m = [6, 14]", "size_m = [14, 6]", "Outcrop tier 1 sizes [14, 6] are not positive and ordered"),
        ("size_m = [6, 14]", "size_m = [6, 14]\ncount_mean = 2", "Outcrop tier 1 is the group's one leading rock"),
        ("ring = [0, 0.5]", "ring = [0.5, 0]", "ring [0.5, 0] is not ordered"),
        ("ring = [0, 0.5]", "ring = [0, 9]", "ring = 9 outside"),
        ("downslope = 1", "downslope = 2", "downslope = 2 outside"),
        ("size_scale = 1.5", "size_scale = 4", "size_scale = 4 outside"),
        ("[[rocks.field.tier]]", "[rocks.field]\nsize_min_m = 1\n[[rocks.field.tier]]", "gives a size range beside its tiers"),
    ] {
        let e = with(from, to).expect_err(to).to_string();
        assert!(e.contains(want), "{to}: {e}");
    }
    let near = with("size_m = [1.4, 2.6]", "size_m = [1.4, 4]").unwrap().warnings();
    assert!(near.len() == 1 && near[0].contains("Outcrop") && near[0].contains("only 1.50 x"), "{near:?}");
}

// Rocks where they belong: the outcrops' slope hat, and entries for a shore, a slope, a height or a size.

/// Slope rises east, 1 deg per 10 m; the sea lies west of x = 0 and a lake's shore at `LAKE_X`.
struct Shore;

/// The lake's west shore, m.
const LAKE_X: f64 = 600.0;

impl RockGround for Shore {
    fn height_m(&self, x: f64, _y: f64) -> f64 {
        x / 10.0
    }
    fn slope_aspect_deg(&self, x: f64, _y: f64) -> (f64, f64) {
        ((x / 10.0).clamp(0.0, 90.0), 270.0)
    }
    fn cliff(&self, _x: f64, _y: f64) -> bool {
        false
    }
    fn unit(&self, _x: f64, _y: f64) -> Option<&str> {
        Some("basalt")
    }
    fn water_distance_m(&self, x: f64, _y: f64, cap: f64) -> f64 {
        let (sea, lake) = (x.max(0.0), (LAKE_X - x).max(0.0));
        if lake <= cap { sea.min(lake) } else { sea }
    }
}

const HAT_COLUMNS: &str = r#"
hat_water_distance_m = { unit = "m", min = 0, max = 5000, source = "Guess" }
hat_slope_deg = { unit = "deg", min = 0, max = 90, source = "Guess" }
hat_altitude_m = { unit = "m", min = -100, max = 9000, source = "Guess" }
"#;

/// [`TIERED`] with the hats' columns, `edit`ed.
fn placed_file(edits: &[(&str, &str)]) -> Result<SpeciesFile> {
    let mut text = TIERED.replace("[columns]", &format!("[columns]{HAT_COLUMNS}"));
    for (from, to) in edits {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    SpeciesFile::parse_toml(&text)
}

const OUTCROP_LIST: &str = "outcrop = [{ kind = \"class\", class = \"block\", weight = 1 }]";

#[test]
fn a_slope_hat_puts_outcrops_where_rock_shows() {
    let row = "[rocks.outcrop]\nhat_slope_deg = [8, 18, 30, 40]\n[[rocks.outcrop.tier]]";
    let (all, some) = (placed_file(&[]).unwrap(), placed_file(&[("[[rocks.outcrop.tier]]", row)]).unwrap());
    let rocks = tiles_match(RockRules::outcrop_candidates, &tiered_rules(&some), &Shore, [3, 5]);
    let before = tiered_rules(&all).outcrop_candidates(&Shore, &no_fields(), [0.0, 0.0, 768.0, 1280.0]);
    let slope = |c: &RockCandidate| Shore.slope_aspect_deg(c.source[0], 0.0).0;
    assert!(rocks.iter().all(|c| slope(c) > 8.0 && slope(c) < 40.0));
    // Where the hat is full every group stays, stone by stone; on its shoulders some do.
    let of = |v: &[RockCandidate], lo: f64, hi: f64| v.iter().filter(|c| slope(c) >= lo && slope(c) < hi).copied().collect::<Vec<_>>();
    assert_eq!(of(&rocks, 18.0, 30.0), of(&before, 18.0, 30.0));
    let edge = (of(&rocks, 8.0, 18.0).len(), of(&before, 8.0, 18.0).len());
    println!("on the shoulder {edge:?} of the rocks");
    assert!(edge.0 * 4 > edge.1 && edge.0 * 4 < edge.1 * 3);
}

#[test]
fn shore_kinds_lie_by_the_water_and_no_rock_vanishes() {
    let at = |list: &str| placed_file(&[(OUTCROP_LIST, &format!("outcrop = [{list}]"))]).unwrap();
    let wet = r#"{ kind = "class", class = "round", weight = 20, hat_water_distance_m = [0, 0, 15, 40] }"#;
    let dry = r#"{ kind = "class", class = "sharp", weight = 1, hat_water_distance_m = [15, 40, 5000, 5000] }"#;
    let file = at(&format!("{wet}, {dry}, {}", r#"{ kind = "class", class = "block", weight = 1 }"#));
    let rocks: Vec<RockCandidate> = rocks(4000, |_| 3.0).iter().zip(0u32..).map(|(c, i)| {
        let key = RockKey { context: RockContext::Outcrop, ..c.key };
        RockCandidate { key, pos: [f64::from(i) * 0.15, 0.0], ..*c }
    }).collect();
    let mut n = std::collections::BTreeMap::new();
    for c in &rocks {
        let kind = name(pick(&file, &pick_params(0.5, 0.0), &Shore, c).expect("an entry").entry).to_owned();
        let d = c.pos[0].min(LAKE_X - c.pos[0]);
        let zone = if d <= 15.0 { "shore" } else if d >= 40.0 { "inland" } else { "between" };
        *n.entry((zone, kind)).or_insert(0) += 1;
    }
    println!("{n:?}");
    let of = |zone, kind: &str| n.get(&(zone, kind.to_owned())).copied().unwrap_or(0);
    assert!(of("shore", "round") > 10 * of("shore", "block") && of("shore", "block") > 0 && of("shore", "sharp") == 0);
    assert!(of("inland", "round") == 0 && within_3_sigma(of("inland", "sharp"), of("inland", "sharp") + of("inland", "block"), 0.5));

    // Every hat 0 at a point: the plain weights.
    let only = at(&format!("{wet}, {}", wet.replace("round", "flat").replace("20", "60")));
    let inland: Vec<&RockCandidate> = rocks.iter().filter(|c| c.pos[0] > 40.0 && c.pos[0] < LAKE_X - 40.0).collect();
    let flat = inland.iter().filter(|c| name(pick(&only, &pick_params(0.5, 0.0), &Shore, c).expect("a rock never vanishes").entry) == "flat").count();
    assert!(within_3_sigma(flat, inland.len(), 0.75), "{flat} of {}", inland.len());
}

/// Whatever the hat, looking for inland water only as far as it can matter gives the weight at the true distance.
#[test]
fn a_shore_hat_sees_the_nearer_of_sea_and_lake() {
    for a in [[0.0, 0.0, 15.0, 40.0], [15.0, 40.0, 5000.0, 5000.0], [15.0, 40.0, 100.0, 100.0], [50.0, 100.0, 200.0, 400.0]] {
        let h = Hat::from(a);
        for x in (0..=600).step_by(7).map(f64::from) {
            assert_eq!(shore_hat(&Shore, &h, x, 0.0), hat(&h, x.min(LAKE_X - x)), "{a:?} at {x}");
        }
    }
}

/// `size_m` counts before the unit's scale (1.5 here), so a tier's own numbers pick its rocks; slope and height weigh too.
#[test]
fn an_entry_takes_the_sizes_slopes_and_heights_it_names() {
    let list = r#"outcrop = [{ kind = "class", class = "big", weight = 1, size_m = [6, 14] }, { kind = "class", class = "steep", weight = 1, size_m = [0.3, 2.6], hat_slope_deg = [20, 20, 90, 90] },
        { kind = "class", class = "low", weight = 1, size_m = [0.3, 2.6], hat_altitude_m = [0, 0, 19, 20] }]"#.replace('\n', "");
    let file = placed_file(&[(OUTCROP_LIST, &list)]).unwrap();
    let r = tiered_rules(&file);
    let rocks = r.outcrop_candidates(&Shore, &no_fields(), [0.0, 0.0, 400.0, 2000.0]);
    let mut n = [0; 3];
    for c in &rocks {
        let (kind, x) = (name(pick(&file, &pick_params(0.5, 0.0), &Shore, c).unwrap().entry), c.pos[0]);
        // Height is x / 10 m and slope x / 10 deg: only one of the two small kinds is right on either side of 200 m.
        let want = if c.key.offspring == 0 { 0 } else if x > 200.0 { 1 } else { 2 };
        assert_eq!(kind, ["big", "steep", "low"][want], "{} m at {x}", c.size_m);
        n[want] += 1;
    }
    println!("big, steep, low: {n:?}");
    assert!(n.iter().all(|&n| n > 20));
}

#[test]
fn places_are_written_and_read_back_and_bad_ones_refused() {
    let hat = |s: &str| format!("outcrop = [{{ kind = \"class\", class = \"block\", weight = 1, {s} }}]");
    let row = ("[[rocks.outcrop.tier]]", "[rocks.outcrop]\nhat_slope_deg = [8, 18, 90, 90]\n[[rocks.outcrop.tier]]");
    let entry = hat("hat_water_distance_m = [0, 0, 15, 40], hat_altitude_m = [0, 0, 9, 10], size_m = [6, 14]");
    let twice = entry.replace("}]", "}, { kind = \"class\", class = \"block\", weight = 2 }]");
    let f = placed_file(&[row, (OUTCROP_LIST, &twice)]).unwrap();
    let text = f.to_toml().unwrap();
    let g = SpeciesFile::parse_toml(&text).unwrap();
    assert!(f == g && text == g.to_toml().unwrap(), "written and read back");
    assert!(format!("{f:?}").contains("place") && !format!("{:?}", placed_file(&[]).unwrap().rock_units).contains("place"));
    let field = ("[[rocks.field.tier]]", "[rocks.field]\nhat_slope_deg = [0, 0, 9, 9]\n[[rocks.field.tier]]");
    for (edit, want) in [
        (field, "which only [rocks.outcrop] has"),
        ((OUTCROP_LIST, hat("hat_slope_deg = [0, 9, 3, 9]").as_str()), "is not ordered"),
        ((OUTCROP_LIST, hat("hat_slope_deg = [0, 0, 9, 91]").as_str()), "outside"),
        ((OUTCROP_LIST, hat("hat_moisture = [0, 0, 1, 1]").as_str()), "unknown field `hat_moisture`"),
        ((OUTCROP_LIST, hat("size_m = [14, 6]").as_str()), "not positive and ordered"),
        ((OUTCROP_LIST, entry.replace("}]", "}, ").as_str()), "repeated"),
    ] {
        let edit = if want == "repeated" { (edit.0, edit.1.to_owned() + &entry["outcrop = [".len()..]) } else { (edit.0, edit.1.to_owned()) };
        let e = placed_file(&[(edit.0, &edit.1)]).expect_err(want).to_string();
        assert!(e.contains(want), "{want}: {e}");
    }
}
