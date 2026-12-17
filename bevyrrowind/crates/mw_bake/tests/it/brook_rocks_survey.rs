//! Which placed things cover or squeeze the Odai's brook, from the spring to its head. A print, for who picks the records of
//! `base/records/placements.ron`; the places and levels are the cut course's own (`ground_shapes.ron`), so no water is needed.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use glam::{DVec2, DVec3, Vec3};
use mw_bake::nav::NavObject;
use sf_terrain::GroundShape;
use sf_water::solids::{Solid, SolidTile};

/// Water over the middle of the cut bed, metres (the solved brook has 0.15 to 0.3).
const DEEP: f64 = 0.2;
/// Steps along and across the brook, metres.
const ALONG: f64 = 0.25;
const ACROSS: f64 = 0.125;

#[derive(Default)]
struct Met {
    model: String,
    number: u32,
    at: Vec3,
    /// Per step along: shares of the width hidden from above, and filled up to the surface.
    steps: BTreeMap<usize, (f64, f64)>,
}

/// Whether a vertical line through `p` meets `solid` over `level`.
fn over(solid: &Solid, p: DVec2, level: f64) -> bool {
    solid.triangles.iter().any(|t| {
        let c = t.map(|i| solid.vertices[i as usize]);
        let flat = c.map(|v| DVec2::new(v.x, v.z) - p);
        let whole = (flat[1] - flat[0]).perp_dot(flat[2] - flat[0]);
        let share = [(1, 2), (2, 0), (0, 1)].map(|(j, k)| flat[j].perp_dot(flat[k]) / whole);
        whole.abs() > 1e-12 && share.iter().all(|s| *s >= 0.0) && (0..3).map(|i| c[i].y * share[i]).sum::<f64>() > level
    })
}

/// Where the fall is looked at from, east and north, eyes 1.7 m over the ground or the pool.
const EYES: [(&str, f64, f64); 5] = [("ford", -120.0, -65.6), ("road south", -124.0, -76.0), ("road north", -126.0, -58.0), ("scene", -131.0, -73.0), ("pool", -156.0, -82.0)];
const POOL: f64 = 0.6;

/// Whether the line from `a` to `b` goes through `solid`.
#[allow(clippy::many_single_char_names)]
fn between(solid: &Solid, a: DVec3, b: DVec3) -> bool {
    let way = b - a;
    solid.triangles.iter().any(|t| {
        let [p, q, r] = t.map(|i| solid.vertices[i as usize]);
        let (e, f) = (q - p, r - p);
        let h = way.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-12 {
            return false;
        }
        let s = a - p;
        let (u, w) = (s.dot(h) / det, s.cross(e));
        let (v, at) = (way.dot(w) / det, f.dot(w) / det);
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..0.99).contains(&at)
    })
}

#[test]
#[ignore = "measurement: what stands over the Odai's brook"]
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::too_many_lines, clippy::type_complexity, clippy::similar_names, clippy::needless_for_each)]
fn what_covers_or_squeezes_the_brook() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else { return println!("no Morrowind install detected; skipping") };
    let store = sf_bake::Store::open(mw_bake::default_cache_root().expect("a cache")).expect("store");
    let manifest = store.load_manifest(&mw_bake::profile_name(&install)).expect("manifest");
    let ws = mw_world::ids::exterior();
    let ground = sf_water::network::world::baked_ground(sf_terrain::bake::BakedTerrain::new(store.clone(), &manifest, ws.clone()), |e| panic!("{e}"));
    let stuff = super::odai_water_real_install::Stuff::new(&install, store, manifest);
    let mut cells: HashMap<(i32, i32), std::sync::Arc<Vec<(NavObject, Solid, SolidTile)>>> = HashMap::new();
    let mut read = |at: (i32, i32)| {
        cells.entry(at).or_insert_with(|| {
            std::sync::Arc::new(stuff.at(at).into_iter().map(|(o, solid)| {
                let tile = SolidTile::new(at, std::slice::from_ref(&solid), ground.as_ref(), 0.3);
                (o, solid, tile)
            }).collect())
        }).clone()
    };
    let nodes: Vec<DVec3> = stuff.nodes.iter().filter(|n| n.x.abs() < 400.0 && n.z.abs() < 400.0).copied().collect();
    // The small lake between the two cuts: a natural hollow under 17.06, 45 m round its middle.
    let mut lake: BTreeMap<String, f64> = BTreeMap::new();
    let mut wet = 0.0;
    for p in (-180..180).flat_map(|i| (-180..180).map(move |j| DVec2::new(-112.0, -65.0) + DVec2::new(f64::from(i), f64::from(j)) * 0.25)).filter(|p| ground(*p).is_some_and(|g| g < 17.06)) {
        wet += 0.0625;
        let at = SolidTile::containing(p);
        for (object, _, tile) in read(at).iter() {
            if tile.height(p).is_some_and(|t| t > 17.06) {
                *lake.entry(format!("{} #{} at ({:.0}, {:.0}), {:.0} high", object.model, stuff.number(object), object.pos[0], -object.pos[2], object.max[1] - object.min[1])).or_default() += 0.0625;
            }
        }
    }
    println!("lake hollow {wet:.0} m2, filled by: {lake:.0?}");
    let records = super::odai_water_real_install::base_records("records/ground_shapes.ron", |db| sf_terrain::ground_shapes::register_kinds(db).expect("registers once"));
    for id in ["odai_spring_to_lake", "odai_lake_to_head"] {
        let shape = records.get::<GroundShape>(&sf_records::RecordId::new(id)).expect("the course");
        let mut met: BTreeMap<u128, Met> = BTreeMap::new();
        let mut all: BTreeMap<usize, (f64, f64)> = BTreeMap::new();
        let mut step = 0;
        let mut surface: Vec<DVec3> = Vec::new();
        let mut fall: Vec<DVec3> = Vec::new();
        #[allow(clippy::explicit_counter_loop)]
        for pair in shape.points.windows(2) {
            let (a, b) = (DVec2::new(pair[0].x, -pair[0].y), DVec2::new(pair[1].x, -pair[1].y));
            let side = (b - a).normalize().perp();
            let count = ((b - a).length() / ALONG).round().max(1.0) as usize;
            for i in 0..count {
                let t = i as f64 / count as f64;
                let middle = a.lerp(b, t);
                let mix = |a: f64, b: f64| a + (b - a) * t;
                let (bed, width) = (mix(f64::from(pair[0].level), f64::from(pair[1].level)), mix(f64::from(pair[0].width), f64::from(pair[1].width)));
                let level = bed + DEEP;
                let half = (width / 2.0 / ACROSS).ceil() as i32;
                let points: Vec<DVec2> = (-half..=half).map(|k| middle + side * (f64::from(k) * ACROSS)).collect();
                if (-147.0..-135.0).contains(&middle.x) && i % 2 == 0 {
                    fall.extend([-0.25, 0.0, 0.25].map(|k| middle + side * (k * width)).map(|p| DVec3::new(p.x, level.max(POOL) + 0.1, p.y)));
                }
                if i % 2 == 0 {
                    surface.extend([-0.5, -0.25, 0.0, 0.25, 0.5].map(|k| middle + side * (k * width)).map(|p| DVec3::new(p.x, level.max(POOL) + 0.1, p.y)));
                }
                let mut whole = vec![(false, false); points.len()];
                let squares: BTreeSet<(i32, i32)> = points.iter().map(|p| SolidTile::containing(*p)).collect();
                for at in squares {
                    for (object, solid, tile) in read(at).iter() {
                        let (low, high) = solid.vertices.iter().fold((DVec2::MAX, DVec2::MIN), |(l, h), v| (l.min(DVec2::new(v.x, v.z)), h.max(DVec2::new(v.x, v.z))));
                        if low.cmpgt(middle + width).any() || high.cmplt(middle - width).any() {
                            continue;
                        }
                        let (mut hid, mut filled) = (0, 0);
                        for (k, p) in points.iter().enumerate().filter(|(_, p)| SolidTile::containing(**p) == at) {
                            let hides = over(solid, *p, level);
                            let fills = tile.height(*p).is_some_and(|t| t > level);
                            hid += usize::from(hides);
                            filled += usize::from(fills);
                            whole[k] = (whole[k].0 || hides, whole[k].1 || fills);
                        }
                        if hid > 0 {
                            let m = met.entry(object.id).or_insert_with(|| Met { model: object.model.clone(), number: stuff.number(object), at: Vec3::from(object.pos), ..Met::default() });
                            m.steps.insert(step, (hid as f64 / points.len() as f64, filled as f64 / points.len() as f64));
                        }
                    }
                }
                let share = |f: &dyn Fn(&(bool, bool)) -> bool| whole.iter().filter(|w| f(w)).count() as f64 / whole.len() as f64;
                all.insert(step, (share(&|w| w.0), share(&|w| w.1)));
                step += 1;
            }
        }
        let long = |steps: &BTreeMap<usize, (f64, f64)>, f: &dyn Fn(&(f64, f64)) -> bool| steps.values().filter(|s| f(s)).count() as f64 * ALONG;
        println!("{id}: {:.0} m; half or more hidden from above on {:.2} m, half or more filled on {:.2} m", step as f64 * ALONG, long(&all, &|s| s.0 >= 0.5), long(&all, &|s| s.1 >= 0.5));
        for (name, x, y) in EYES.iter().filter(|_| !fall.is_empty()) {
            let eye = DVec3::new(*x, ground(DVec2::new(*x, -y)).expect("ground").max(POOL) + 1.7, -y);
            let open: Vec<DVec3> = fall.iter().copied().filter(|to| (1..100).all(|k| { let p = eye.lerp(*to, f64::from(k) / 100.0); ground(DVec2::new(p.x, p.z)).is_none_or(|h| h < p.y + 0.05) })).collect();
            let near: BTreeSet<(i32, i32)> = open.iter().flat_map(|to| (0..=8).map(|k| { let p = eye.lerp(*to, f64::from(k) / 8.0); SolidTile::containing(DVec2::new(p.x, p.z)) })).collect();
            let mut hid = vec![0_u32; open.len()];
            let mut by: BTreeMap<u128, (String, Vec<usize>)> = BTreeMap::new();
            for at in near {
                for (object, solid, _) in read(at).iter().filter(|o| !by.contains_key(&o.0.id)).collect::<Vec<_>>() {
                    let cut: Vec<usize> = (0..open.len()).filter(|&i| between(solid, eye, open[i])).collect();
                    cut.iter().for_each(|&i| hid[i] += 1);
                    by.insert(object.id, (format!("{} #{}", object.model.rsplit('/').next().expect("a name"), stuff.number(object)), cut));
                }
            }
            let seen = hid.iter().filter(|h| **h == 0).count();
            let by: Vec<String> = by.values().filter(|b| !b.1.is_empty()).map(|(n, cut)| format!("{n} hides {}, alone {}", cut.len(), cut.iter().filter(|&&i| hid[i] == 1).count())).collect();
            println!("fall from the {name}: of {} points the land leaves {}, things leave {seen}; {by:?}", fall.len(), open.len());
        }
        // The shortest way off the water for each, and of the fall's sight from the pool and the scene: how much of it then hangs
        // over the land, and how many of the roads' nodes it covers.
        for (id, m) in met.iter().filter(|(_, m)| long(&m.steps, &|s| s.0 >= 0.5) > 2.0) {
            let things = read(SolidTile::containing(DVec2::new(f64::from(m.at.x), f64::from(m.at.z))));
            let rock = &things.iter().find(|o| o.0.id == *id).expect("the rock").1;
            let moved = |by: DVec2| {
                let mut rock = rock.clone();
                rock.vertices.iter_mut().for_each(|v| *v += DVec3::new(by.x, 0.0, by.y));
                rock
            };
            let told = |by: DVec2| {
                let rock = moved(by);
                let wet = surface.iter().filter(|p| over(&rock, DVec2::new(p.x, p.z), p.y)).count();
                let sight: usize = EYES.iter().filter(|e| !fall.is_empty() && ["scene", "pool"].contains(&e.0)).map(|(_, x, y)| {
                    let eye = DVec3::new(*x, ground(DVec2::new(*x, -y)).expect("ground").max(POOL) + 1.7, -y);
                    fall.iter().filter(|to| between(&rock, eye, **to)).count()
                }).sum();
                (wet, sight)
            };
            let hangs = |by: DVec2| {
                let foot = moved(by).vertices.iter().map(|v| v.y - ground(DVec2::new(v.x, v.z)).unwrap_or(v.y)).fold(f64::MAX, f64::min);
                let covered = nodes.iter().filter(|n| over(&moved(by), DVec2::new(n.x, n.z), n.y + 0.5)).count();
                (foot, covered)
            };
            let mut ways: Vec<DVec2> = (-16..=16).flat_map(|x| (-16..=16).map(move |z| DVec2::new(f64::from(x), f64::from(z)))).collect();
            ways.sort_by(|a, b| a.length().total_cmp(&b.length()));
            let free: Vec<String> = ways.iter().filter(|by| told(**by) == (0, 0)).take(3).map(|by| format!("({}, {}) -> {:.1?}", by.x, -by.y, hangs(*by))).collect();
            println!("  #{} now covers {:?}, {:.1?}; free when moved east, north by {free:?}", m.number, told(DVec2::ZERO), hangs(DVec2::ZERO));
        }
        // What would hang in the air without them: things whose foot is on such a rock, not on the land.
        for (id, m) in met.iter().filter(|(_, m)| long(&m.steps, &|s| s.0 >= 0.5) > 2.0) {
            let square = SolidTile::containing(DVec2::new(f64::from(m.at.x), f64::from(m.at.z)));
            for at in (-1..=1).flat_map(|i| (-1..=1).map(move |j| (square.0 + i, square.1 + j))) {
                let things = read(at);
                let Some((_, rock, tile)) = things.iter().find(|o| o.0.id == *id) else { continue };
                if at == square {
                    let (low, high) = rock.vertices.iter().fold((DVec3::MAX, DVec3::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                    println!("  #{} is {:.0} x {:.0} m, {:.0} high", m.number, high.x - low.x, high.z - low.z, high.y - low.y);
                }
                for (object, solid, _) in things.iter().filter(|o| o.0.id != *id) {
                    let (low, high) = solid.vertices.iter().fold((DVec3::MAX, DVec3::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
                    let p = DVec2::new(f64::midpoint(low.x, high.x), f64::midpoint(low.z, high.z));
                    let stands = SolidTile::containing(p) == at && ground(p).is_some_and(|g| low.y > g + 0.3) && tile.height(p).is_some_and(|t| low.y < t + 0.3);
                    if stands {
                        println!("  on #{}: {} #{} at ({:.0}, {:.0}), foot {:.1} over the land", m.number, object.model, stuff.number(object), p.x, -p.y, low.y - ground(p).expect("land"));
                    }
                }
            }
        }
        for m in met.values() {
            let (first, last) = (m.steps.keys().min().expect("met"), m.steps.keys().max().expect("met"));
            println!(
                "  {} #{} at ({:.1}, {:.1}, {:.1}): m {:.1} to {:.1}; hides any {:.2} m, half or more {:.2} m, mean {:.2}; fills half or more {:.2} m, most {:.2}",
                m.model, m.number, m.at.x, -m.at.z, m.at.y, *first as f64 * ALONG, *last as f64 * ALONG, m.steps.len() as f64 * ALONG, long(&m.steps, &|s| s.0 >= 0.5),
                m.steps.values().map(|s| s.0).sum::<f64>() / m.steps.len() as f64, long(&m.steps, &|s| s.1 >= 0.5), m.steps.values().map(|s| s.1).fold(0.0, f64::max)
            );
        }
    }
}
