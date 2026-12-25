//! **A whole world from a sketch** (WG-G1, `docs/specs/worldgen.md` "World from a sketch"): one recipe (TOML) and a
//! seed give a guide folder (format v1, [`crate::guide`]) with `geology/`, `climate/`, `scatter/`, `world.json`,
//! `hillshade.png`.
//!
//! Recipe words ([`recipe::WorldRecipe`]): `[ground]` and `[[region]]` (relief, erodibility, rock shares, climate
//! shift, fault and cliff knobs), `[coast]`, `[[ridge]]`, `[[trough]]`, `[[bed]]`, `[[scarp]]`, `[values]`.
//! Stages: sketch fields -> uplift against erosion ([`ground`]) -> troughs and hard beds ([`sketch`]) -> scarps and
//! shelves ([`crate::cliffs`]) -> faults, talus and the rock map ([`crate::placed`]) -> climate and classes ->
//! rocks and plants ([`scatter`], when the recipe names a species file). The grass file ([`cover`]) is checked and
//! copied; it grows at run time. Ground shaped by hand since the last bake is laid on the new one ([`sculpt`]).
//!
//! Every file is a function of the texts, the values and the seed; run times go to `timings.json` alone, which
//! `world.json` does not hash.

pub mod cover;
pub mod materials;
pub mod ground;
pub mod recipe;
pub mod models;
pub mod scatter;
pub mod sculpt;
pub mod sketch;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use crate::climate::{Climate, ClimateFile, NamedOverride};
use crate::climate_override::Adjust;
use crate::filter::Declared;
use crate::geology::{GeologyParams, GeologyTable, RegionShares};
use crate::guide::Guide;
use crate::placed::{PlaceInput, PlaceParams, RegionArrays};
use crate::{Error, Grid, Result};
use ground::Frame;
use recipe::WorldRecipe;
use sketch::Sketch;

/// Format of `world.json`.
// tunables: const (format version)
pub const FORMAT: u32 = 1;

/// The file run times go to (never hashed).
// tunables: const (file name)
pub const TIMINGS_FILE: &str = "timings.json";

macro_rules! values {
    ($($name:ident: $t:ty = $v:expr, $unit:expr, $min:expr, $max:expr, $src:expr, $help:expr;)*) => {
        /// The `world.*` values.
        #[derive(Debug, Clone, Copy, PartialEq)]
        pub struct WorldValues { $(#[doc = $help] pub $name: $t,)* }

        /// Declared `world.*` values (recipe `[values]`, `--set`).
        pub fn declared_defaults() -> Vec<Declared> {
            vec![$(Declared { name: stringify!($name), v: $v, unit: $unit, min: $min, max: $max, source: $src.into(), help: $help },)*]
        }

        impl WorldValues {
            /// The values of a checked list ([`WorldRecipe::declared`]), in declaration order.
            fn from_declared(d: &[Declared]) -> Self {
                let get = |n: &str| d.iter().find(|p| p.name == n).map_or(f64::NAN, |p| p.v);
                Self { $($name: get(stringify!($name)) as $t,)* }
            }
        }
    };
}

values! {
    margin_m: f64 = 1000.0, "m", 0.0, 20_000.0, "Guess", "land eroded beyond the map's edge and cut off, so rivers do not start at it";
    coarse_m: f64 = 32.0, "m", 4.0, 200.0, "Guess", "grid of the uplift and erosion runs";
    calib_rounds: usize = 4.0, "count", 0.0, 20.0, "Guess", "steady runs that bring each region to its relief";
    calib_steps: usize = 60.0, "count", 1.0, 5000.0, "Guess", "step cap of a calibration round";
    steady_rel: f64 = 0.05, "ratio", 0.0001, 1.0, "Guess", "a round is steady when the p99 change is this share of the uplift";
    rise_steps: f64 = 5.0, "count", 1.0, 10_000.0, "Guess", "first uplift guess: relief / this per step";
    k_dt: f64 = 5.0, "ratio", 0.001, 100.0, "Guess", "erosion per calibration step at erodibility 1 (a step size: the steady ground does not depend on it)";
    stream_m: f64 = 0.5, "ratio", 0.3, 0.7, "Industry(Braun & Willett 2013)", "drainage-area exponent";
    hillslope_m: f64 = 60.0, "m", 0.0, 5000.0, "Guess", "diffusion over uplift: how round ridges are";
    talus_deg: f64 = 42.0, "deg", 10.0, 80.0, "Guess", "steepest slope erosion leaves";
    uplift_noise: f64 = 0.35, "ratio", 0.0, 1.0, "Guess(WG-S5 D3)", "uplift varies by this share";
    uplift_wave_m: f64 = 2600.0, "m", 100.0, 100_000.0, "Guess", "size of the uplift blocks";
    rough_m: f64 = 30.0, "m", 0.0, 500.0, "Guess(WG-S5 D3)", "bumps the young run starts from";
    rough_wave_m: f64 = 400.0, "m", 20.0, 20_000.0, "Guess", "size of those bumps";
    young: f64 = 0.8, "ratio", 0.05, 1.0, "Guess(WG-S5 D3)", "age of the ground: relief reached at this share of the steady state";
    young_dt: f64 = 0.03, "ratio", 0.0001, 1.0, "Guess", "time step of the young run over a calibration step";
    young_steps: usize = 500.0, "count", 1.0, 100_000.0, "Guess", "step cap of the young run";
    refine_steps: usize = 8.0, "count", 0.0, 10_000.0, "Guess", "erosion steps on the output grid";
    fine_rough_m: f64 = 1.5, "m", 0.0, 50.0, "Guess", "bumps added before the refine steps";
    region_warp_m: f64 = 180.0, "m", 0.0, 5000.0, "Guess", "how far region edges and ridge lines wander";
    region_wave_m: f64 = 1100.0, "m", 10.0, 50_000.0, "Guess", "wavelength of that wander";
    coast_warp_m: f64 = 220.0, "m", 0.0, 5000.0, "Guess", "how far the coast wanders off its outline";
    coast_wave_m: f64 = 900.0, "m", 10.0, 50_000.0, "Guess", "wavelength of the coast's wander";
    shelf_depth_m: f64 = 70.0, "m", 1.0, 5000.0, "Guess", "depth of the open sea bed";
    shelf_width_m: f64 = 700.0, "m", 1.0, 50_000.0, "Guess", "distance offshore at which 63 % of that depth is reached";
    trough_exponent: f64 = 2.0, "ratio", 1.0, 8.0, "Reference(siim carve.py @8f5c4524: parabolic trough)", "cross-section of an ice trough, height ~ distance^this";
    trough_wobble: f64 = 0.35, "ratio", 0.0, 2.0, "Guess", "how far a trough wanders, share of its half width";
    trough_bar_m: f64 = 12.0, "m", 0.0, 500.0, "Guess", "rock bars and basins along a trough floor, +- m";
    bed_run: f64 = 0.25, "ratio", 0.02, 0.95, "Reference(aerialsynth world.rs @2d1983ff: riser 0.25 of a step)", "ground height that becomes a bed's cliff, share of the cliff";
    bed_fade: f64 = 3.0, "ratio", 1.1, 50.0, "Guess", "depth under a cliff over which the ground is back at its own height, in cliffs";
    bed_flat: f64 = 0.8, "ratio", 0.0, 0.99, "Guess", "how flat ground lies on a bed";
    bed_warp_m: f64 = 10.0, "m", 0.0, 500.0, "Guess", "how far a bed bends up and down";
    bed_wave_m: f64 = 1800.0, "m", 10.0, 50_000.0, "Guess", "wavelength of that bend";
    cliff_deg: f64 = 50.0, "deg", 30.0, 89.0, "Guess(as scatter.rock.scarp_slope_deg)", "ground at least this steep is a mapped cliff, whatever made it";
    start_slope_deg: f64 = 12.0, "deg", 0.0, 60.0, "Guess", "steepest ground a start may lie on";
}

/// The `q` quantile of `v` (reordered; 0 when empty).
pub(crate) fn quantile(v: &mut [f64], q: f64) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let k = ((v.len() - 1) as f64 * q).round() as usize;
    *v.select_nth_unstable_by(k, f64::total_cmp).1
}

/// One `scrib-worldgen world` invocation.
#[derive(Debug, Clone)]
pub struct WorldRequest {
    pub recipe: PathBuf,
    pub seed: Option<u64>,
    pub out: PathBuf,
    pub sets: Vec<(String, f64)>,
    /// No rocks and plants yet: water or roads come in first ([`scatter::rebake`] places them).
    pub bare: bool,
}

/// What a bake did (printed; `world.json` keeps the parts that do not depend on the machine).
#[derive(Debug, Clone, Default)]
pub struct WorldReport {
    pub name: String,
    pub seed: u64,
    pub times_s: Vec<(&'static str, f64)>,
    pub stats: WorldStats,
    /// blake3 over every file's name and hash.
    pub hash: String,
}

/// Measured ground, rock and climate.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct WorldStats {
    pub land_share: f64,
    /// Land height above the sea: p5, p50, p95, max, m.
    pub height_m: [f64; 4],
    /// Land slope: p10, p50, p90, p99, deg.
    pub slope_deg: [f64; 4],
    pub cliff_share: f64,
    pub faults: usize,
    pub rock_shares: BTreeMap<String, f64>,
    pub class_shares: BTreeMap<String, f64>,
    pub erosion: ground::GroundReport,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scatter: Option<scatter::ScatterStats>,
    /// What was shaped by hand and laid on the new ground.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sculpt: Option<sculpt::SculptStats>,
}

/// Slope at sample `i` of a `w` wide field, deg.
fn slope_deg(z: &[f64], w: usize, i: usize, spacing: f64) -> f64 {
    let (x, y, h) = (i % w, i / w, z.len() / w);
    let d = |a: usize, b: usize, n: usize| (z[b] - z[a]) / (n.max(1) as f64 * spacing);
    let (x0, x1) = (x.saturating_sub(1), (x + 1).min(w - 1));
    let (y0, y1) = (y.saturating_sub(1), (y + 1).min(h - 1));
    d(y * w + x0, y * w + x1, x1 - x0).hypot(d(y0 * w + x, y1 * w + x, y1 - y0)).atan().to_degrees()
}

/// Bakes the recipe's world into `req.out`.
///
/// # Errors
/// A recipe, table or value that does not hold, or a file that cannot be read or written.
#[allow(clippy::too_many_lines)] // the stages in order, each a call
pub fn run_world(req: &WorldRequest) -> Result<WorldReport> {
    let mut tick = Instant::now();
    let mut times: Vec<(&'static str, f64)> = Vec::new();
    let mut lap = |name| {
        times.push((name, tick.elapsed().as_secs_f64()));
        tick = Instant::now();
    };
    let text = std::fs::read_to_string(&req.recipe)?;
    let r = WorldRecipe::parse_toml(&text)?;
    // First: a world whose hand work would be lost is told before minutes of work.
    let hand = sculpt::Sculpt::read(&req.out)?;
    let seed = req.seed.unwrap_or(r.seed);
    let groups = ["world.", "cliffs.", "place.", "geology.", "climate.", "scatter."];
    if let Some((k, _)) = r.values.iter().map(|(k, v)| (k, *v)).chain(req.sets.iter().map(|(k, v)| (k, *v))).find(|(k, _)| !groups.iter().any(|g| k.starts_with(g))) {
        return Err(Error::Invalid(format!("world recipe: value {k} names no group ({})", groups.join(" "))));
    }
    let v = WorldValues::from_declared(&r.declared("world", declared_defaults(), &req.sets)?);
    let geology_text = std::fs::read_to_string(req.recipe.parent().unwrap_or(Path::new("")).join(&r.geology))?;
    let mut table = GeologyTable::from_toml(&geology_text)?;
    for g in &r.region {
        if !g.look.rocks.is_empty() {
            table.region.insert(g.name.clone(), RegionShares { shares: g.look.rocks.clone() });
        }
    }
    if !r.ground.rocks.is_empty() {
        table.shares.clone_from(&r.ground.rocks);
    }
    table.check()?;
    let species = r.species.as_ref().map(|name| species_text(&req.recipe.with_file_name(name), &r, &req.sets)).transpose()?;
    let cover = r.cover.as_ref().map(|name| std::fs::read_to_string(req.recipe.with_file_name(name))).transpose()?;
    let cover = cover.map(|text| cover::CoverFile::parse_toml(&text).map(|_| text)).transpose()?;
    let materials = r.materials.as_ref().map(|name| std::fs::read_to_string(req.recipe.with_file_name(name))).transpose()?;
    let materials = materials.map(|text| materials::MaterialsFile::parse_toml(&text).map(|_| text)).transpose()?;
    let bridges = r.bridges.as_ref().map(|name| std::fs::read_to_string(req.recipe.with_file_name(name))).transpose()?;
    let bridges = bridges.map(|text| crate::bridges::BridgesFile::parse_toml(&text).map(|_| text)).transpose()?;
    if species.is_none() && r.values.keys().chain(req.sets.iter().map(|(k, _)| k)).any(|k| k.starts_with("scatter.")) {
        return Err(Error::Invalid("world recipe: a scatter value without a species file".into()));
    }
    let seeded = |mut d: Vec<Declared>, salt: u64| {
        if let Some(p) = d.iter_mut().find(|p| p.name == "seed") {
            // The passes take 32-bit seeds; the world's own seed feeds each one its own.
            p.v = f64::from((crate::scatter::mix(seed ^ salt) >> 32) as u32);
        }
        d
    };
    let gdecl = seeded(r.declared("geology", table.declared()?, &req.sets)?, 1);
    let gp = GeologyParams::from_declared(&gdecl)?;

    let f = Frame::new(r.extent_m, 0.0, r.spacing_m);
    let sk = Sketch { recipe: &r, v: &v, seed: crate::scatter::mix(seed) };
    let reg = ground::regions(&sk, &f);
    lap("sketch");
    let (heights, erosion) = ground::build(&sk, &f, &table, &gp, &reg)?;
    lap("ground");

    let to_f32 = |h: &[f64]| h.iter().map(|&z| z as f32).collect::<Vec<f32>>();
    let mut guide = Guide {
        w: f.w,
        h: f.h,
        spacing_m: f.spacing_m,
        sea_level_m: r.sea_level_m,
        fill_m: None,
        origin_m: f.origin_m,
        heights: to_f32(&heights),
        regions: Some(reg),
    };
    let cd = seeded(r.declared("cliffs", crate::cliffs::declared_defaults(), &req.sets)?, 2);
    let shapes = r.region.iter().filter_map(|g| Some((g.name.clone(), g.look.cliffs?))).collect();
    let cp = crate::cliffs::CliffParams::from_declared(&cd, r.scarp.clone(), shapes)?;
    let (cut, rep) = crate::cliffs::apply_cliffs(&guide, &cp, None)?;
    if !rep.audit.is_clean() {
        return Err(Error::Invalid(format!("world: the cliff pass moved the coast: {:?}", rep.audit)));
    }
    lap("cliffs");

    let pd = seeded(r.declared("place", crate::placed::declared_defaults(), &req.sets)?, 3);
    let pp = PlaceParams::from_declared(&pd)?;
    let mut knobs = RegionArrays::uniform(&pp);
    for (i, look) in std::iter::once(&r.ground).chain(r.region.iter().map(|g| &g.look)).enumerate() {
        if let Some(k) = &look.faults {
            knobs.set(i as u8, k)?;
        }
    }
    let base: Vec<f64> = cut.iter().map(|&z| f64::from(z)).collect();
    let mut placed = crate::placed::place(
        &PlaceInput {
            heights: &base,
            w: f.w,
            h: f.h,
            spacing_m: f.spacing_m,
            origin_m: f.origin_m,
            sea_level_m: r.sea_level_m,
            regions: guide.regions.as_ref(),
            frozen: &vec![false; base.len()],
            weight: &knobs.weight,
            budget: &knobs.budget,
            size_m: &knobs.size_m,
            throw_ratio: &knobs.throw_ratio,
        },
        &table,
        &gp,
        &pp,
    )?;
    let pr = &placed.report;
    if pr.new_wet + pr.new_dry + pr.sea_moved > 0 {
        return Err(Error::Invalid(format!("world: the faults moved the coast: {} {} {}", pr.new_wet, pr.new_dry, pr.sea_moved)));
    }
    let generated = to_f32(&placed.heights);
    // Everything below is worked out from the ground as the hand left it.
    let sculpted = hand.map(|s| s.lay_on(&f, &mut placed.heights));
    guide.heights = to_f32(&placed.heights);
    // The fault pass maps its own faces alone; scarps, beds, trough walls and eroded cliffs are cliffs too.
    for i in (0..placed.heights.len()).filter(|&i| placed.heights[i] >= r.sea_level_m) {
        if slope_deg(&placed.heights, f.w, i, f.spacing_m) >= v.cliff_deg {
            placed.geology.cliff[i] = u8::MAX;
        }
    }
    lap("faults");

    let declared = r.declared("climate", crate::climate::declared_defaults(), &req.sets)?;
    let shift = |scale: Option<f64>, add: Option<f64>| Adjust { scale: scale.unwrap_or(1.0), add: add.unwrap_or(0.0), pin: None };
    let mut overrides: Vec<NamedOverride> = r
        .region
        .iter()
        .filter(|g| g.look.climate.t_add_c.is_some() || g.look.climate.p_scale.is_some())
        .map(|g| NamedOverride {
            region: g.name.clone(),
            temperature: shift(None, g.look.climate.t_add_c),
            rain: shift(g.look.climate.p_scale, None),
        })
        .collect();
    overrides.sort_by(|a, b| a.region.cmp(&b.region));
    let file = ClimateFile { climate: Climate::from_declared(&declared)?, declared, overrides };
    let climate = crate::climate_map::build(&guide, &file, &crate::climate_classes::ClassTable::whittaker())?;
    lap("climate");

    let z = &placed.heights;
    let land: Vec<usize> = (0..z.len()).filter(|&i| z[i] >= r.sea_level_m).collect();
    let share = |n: usize| (n as f64 / land.len().max(1) as f64 * 1e4).round() / 1e4;
    let mut high: Vec<f64> = land.iter().map(|&i| z[i] - r.sea_level_m).collect();
    let mut steep: Vec<f64> = land.iter().map(|&i| slope_deg(z, f.w, i, f.spacing_m)).collect();
    let by_id = |ids: &[u8], names: &mut dyn Iterator<Item = &String>| -> BTreeMap<String, f64> {
        let mut n = [0usize; 256];
        for &i in &land {
            n[usize::from(ids[i])] += 1;
        }
        names.zip(n).filter(|(_, n)| *n > 0).map(|(k, n)| (k.clone(), share(n))).collect()
    };
    let mut stats = WorldStats {
        land_share: (land.len() as f64 / z.len() as f64 * 1e4).round() / 1e4,
        height_m: [0.05, 0.5, 0.95, 1.0].map(|q| quantile(&mut high, q).round()),
        slope_deg: [0.1, 0.5, 0.9, 0.99].map(|q| (quantile(&mut steep, q) * 10.0).round() / 10.0),
        cliff_share: share(land.iter().filter(|&&i| placed.geology.cliff[i] > 0).count()),
        faults: pr.placed,
        rock_shares: by_id(&placed.geology.unit, &mut placed.geology.units.iter().map(|u| &u.name)),
        class_shares: by_id(&climate.classes, &mut climate.class_names.iter()),
        erosion,
        scatter: None,
        sculpt: sculpted,
    };
    let start = r.start_m.and_then(|s| {
        let far = |i: usize| (f.at(i)[0] - s[0]).hypot(f.at(i)[1] - s[1]);
        let gentle = land.iter().filter(|&&i| slope_deg(z, f.w, i, f.spacing_m) <= v.start_slope_deg);
        gentle.min_by(|&&a, &&b| far(a).total_cmp(&far(b))).map(|&i| [f.at(i)[0], f.at(i)[1], z[i]])
    });

    let out = &req.out;
    std::fs::create_dir_all(out)?;
    sculpt::write(out, &f, &generated, &guide.heights)?;
    let json = |name: &str, v: &serde_json::Value| -> Result<()> { Ok(std::fs::write(out.join(name), serde_json::to_string_pretty(v)?)?) };
    json("meta.json", &serde_json::json!({
        "format": 1, "dims": [f.w, f.h], "sample_spacing_m": f.spacing_m, "sea_level_m": r.sea_level_m,
        "origin_m": f.origin_m, "cell_size_m": f.spacing_m, "producer": "scrib-worldgen world",
    }))?;
    if let Some(m) = &guide.regions {
        crate::shade::write_png(&out.join("regions.png"), &crate::shade::Gray { w: m.w, h: m.h, px: m.index.clone() })?;
        let legend: Vec<_> = m.names.iter().enumerate().filter(|(_, n)| !n.is_empty()).map(|(i, n)| serde_json::json!({ "index": i, "name": n })).collect();
        json("regions.json", &serde_json::json!({ "regions": legend }))?;
    }
    placed.geology.write(out, &gdecl)?;
    climate.write(out, &file.declared)?;
    std::fs::write(out.join("recipe.toml"), &text)?;
    std::fs::write(out.join("geology.toml"), toml::to_string(&table).map_err(|e| Error::Invalid(e.to_string()))?)?;
    let grid = Grid { w: f.w, h: f.h, spacing: f.spacing_m, data: placed.heights.clone() };
    // tunables: const (the GIS hillshade default light; a preview, no product)
    let light = crate::shade::Light { azimuth_deg: 315.0, altitude_deg: 45.0, sea_gray: 40 };
    crate::shade::write_png(&out.join("hillshade.png"), &crate::shade::hillshade(&grid, r.sea_level_m, light))?;
    let mut names: Vec<String> = ["meta.json", "heights.f32", "regions.png", "regions.json", "recipe.toml", "geology.toml", "hillshade.png"].map(String::from).into();
    names.extend(product_files(out, "geology", "geology.json")?);
    names.extend(product_files(out, "climate", "climate.json")?);
    lap("write");
    match &materials {
        Some(text) => {
            std::fs::write(out.join(materials::FILE), text)?;
            names.push(materials::FILE.into());
            // Before the scatter: its inputs hash names the layers. A bare world gets them with its water and fields.
            if !req.bare {
                materials::bake(out, seed)?;
                names.extend(["layers.json", "layers.u16"].map(String::from));
                lap("materials");
            }
        }
        None => materials::clear(out)?,
    }
    match &bridges {
        Some(text) => {
            std::fs::write(out.join(crate::bridges::FILE), text)?;
            names.push(crate::bridges::FILE.into());
        }
        // An earlier bake's: this world has none now.
        None => match std::fs::remove_file(out.join(crate::bridges::FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        },
    }
    if let Some(text) = &species {
        std::fs::write(out.join(scatter::SPECIES_FILE), text)?;
        names.push(scatter::SPECIES_FILE.into());
        if !req.bare {
            let baked = scatter::bake(out, seed, None)?;
            names.extend(product_files(out, crate::scatter_product::DIR, crate::scatter_calib::FILE)?);
            stats.scatter = Some(baked.stats);
            lap(if baked.reused { "scatter (read)" } else { "scatter" });
        }
    }
    match &cover {
        Some(text) => {
            std::fs::write(out.join(cover::FILE), text)?;
            names.push(cover::FILE.into());
            // Its classes and rocks are this world's.
            cover::WorldCover::load(out)?;
        }
        // An earlier bake into this folder may have left one.
        None => match std::fs::remove_file(out.join(cover::FILE)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
            _ => {}
        },
    }
    let (files, hash) = hash_files(out, names)?;
    json("world.json", &serde_json::json!({
        "format": FORMAT, "name": r.name, "seed": seed, "start_m": start, "hash": hash, "files": files, "stats": stats,
        "set": req.sets,
    }))?;
    lap("hash");
    json(TIMINGS_FILE, &serde_json::json!(times))?;
    Ok(WorldReport { name: r.name, seed, times_s: times, stats, hash })
}

/// The species file's text with the recipe's and the command's `scatter.*` values (none: as written).
fn species_text(path: &Path, r: &WorldRecipe, sets: &[(String, f64)]) -> Result<String> {
    let text = std::fs::read_to_string(path)?;
    let mut file = crate::scatter_species::SpeciesFile::parse_toml(&text)?;
    let mut changed = false;
    for (k, v) in r.values.iter().chain(sets.iter().map(|(k, v)| (k, v))).filter(|(k, _)| k.starts_with("scatter.")) {
        let d = file.declared.iter_mut().find(|d| d.name == k).ok_or_else(|| Error::Invalid(format!("world recipe: unknown value {k}")))?;
        (d.v, changed) = (*v, true);
    }
    if !changed {
        return Ok(text);
    }
    file.values = crate::scatter_species::ScatterValues::from_declared(&file.declared)?;
    file.to_toml()
}

/// The files of the product folder `sub`: `meta.json`, what it lists, and `more`.
fn product_files(dir: &Path, sub: &str, more: &str) -> Result<Vec<String>> {
    let meta: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(dir.join(sub).join("meta.json"))?)?;
    let listed = meta["files"].as_object().into_iter().flat_map(|m| m.keys().map(String::as_str));
    Ok(listed.chain(["meta.json", more]).map(|n| format!("{sub}/{n}")).collect())
}

/// blake3 per named file, and over all of them. Only files a bake owns are named: a stranger in the folder does not
/// change the world's hash.
fn hash_files(dir: &Path, names: Vec<String>) -> Result<(BTreeMap<String, String>, String)> {
    let mut all = BTreeMap::new();
    for n in names {
        let h = blake3::hash(&std::fs::read(dir.join(&n))?).to_hex().to_string();
        all.insert(n, h);
    }
    let hash = blake3::hash(serde_json::to_string(&all)?.as_bytes()).to_hex().to_string();
    Ok((all, hash))
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_damage;
#[cfg(test)]
mod tests_sculpt;
