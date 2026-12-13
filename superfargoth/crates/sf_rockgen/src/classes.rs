//! Rock class presets as data (rockgen.md RG-4 "Classes", RG-9a): each a set of [`BoulderParams`] overrides over
//! the live `rockgen.boulder.*` values, with the geology it imitates. Two families: **eroded** (RG-1/RG-3's classes,
//! smooth weathered rock: river boulders, old granite) and **sharp** (fresh fracture faces and hard edges: talus,
//! volcanic blocks, columnar basalt, scoria, slabs). The built-in rows are `classes.toml` ([`ClassTable::builtin`]);
//! a game's adapter adds rows or overrides one by name with its own file ([`ClassTable::with_adapter`]), the
//! `scatter_species.toml` pattern of `sf_worldgen`. Numbers are `Guess` (a look loop with the owner tunes them);
//! nothing here names a game.

use std::collections::HashSet;
use std::sync::LazyLock;

use sf_tunables::Def;

use crate::BoulderParams;
use crate::boulder::tunables as t;

/// The built-in class rows' path in the framework's base folder (`superfargoth/base/`).
pub const BUILTIN_PATH: &str = "framework/rockgen/classes.toml";
/// The built-in class rows, read at run time.
// tunables: const (fixture: the shipped data file; its values are declared per row against the boulder tunables)
static BUILTIN_TOML: LazyLock<String> = LazyLock::new(|| sf_base::FRAMEWORK.text(BUILTIN_PATH));

/// Prefix of the boulder tunables; a row's parameter key is the tunable's name without it.
// tunables: const (format: the tunable namespace)
const FIELD_PREFIX: &str = "rockgen.boulder.";

/// Which look family a class belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// Rounded, weathered (RG-1 defaults): the edges are smooth-max blends, no snap.
    Eroded,
    /// Fresh fractures: hard edges (feature snap), flat faces.
    Sharp,
}

/// One preset (a `[[class]]` row).
#[derive(Clone, Debug, PartialEq)]
pub struct RockClass {
    /// Lowercase ASCII letters, digits and `_` (it is a segment of the library's model ids, `crate::placed`).
    pub name: String,
    pub family: Family,
    /// What it imitates.
    pub analogue: String,
    /// Provenance of the row's numbers (`Guess` until a look loop tunes them).
    pub source: String,
    /// Albedo multiplier the renderer applies (scoria is darker than the texture).
    pub tint: f32,
    /// (index into [`FIELDS`], value) in file order; each value already checked against its tunable's range.
    overrides: Vec<(usize, Value)>,
}

impl RockClass {
    /// The class's parameters over `base` (the live tunables).
    pub fn params(&self, base: BoulderParams) -> BoulderParams {
        let mut p = base;
        for &(field, value) in &self.overrides {
            FIELDS[field].set(&mut p, value);
        }
        p
    }
}

/// Every class of a table, in row order (built-in rows first, then an adapter's new rows).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClassTable {
    classes: Vec<RockClass>,
}

impl ClassTable {
    /// The built-in rows (`classes.toml`: the eroded family first, RG-3's order, then the sharp family, RG-4).
    pub fn builtin() -> &'static ClassTable {
        static BUILTIN: LazyLock<ClassTable> =
            LazyLock::new(|| ClassTable::parse_toml(&BUILTIN_TOML).expect("built-in classes.toml parses (tested)"));
        &BUILTIN
    }

    /// Parses a classes file: only `[[class]]` rows; each needs `name` and `family`, may set `analogue`, `source`
    /// (default `Guess`), `tint` (default 1) and any `rockgen.boulder.*` field by its name. Rejects an unknown key,
    /// a value of the wrong type or outside its tunable's range, a bad name and a name used twice.
    pub fn parse_toml(text: &str) -> Result<Self, String> {
        let doc: toml::Table = text.parse().map_err(|e| format!("classes: {e}"))?;
        if let Some(key) = doc.keys().find(|k| k.as_str() != "class") {
            return Err(format!("classes: unknown top-level key {key:?} (only [[class]] rows)"));
        }
        let rows = match doc.get("class") {
            None => return Ok(Self::default()),
            Some(toml::Value::Array(rows)) => rows,
            Some(_) => return Err("classes: `class` must be an array of tables ([[class]])".into()),
        };
        let mut seen = HashSet::new();
        let mut classes = Vec::with_capacity(rows.len());
        for (i, row) in rows.iter().enumerate() {
            let row = row.as_table().ok_or_else(|| format!("classes: row {i} is not a table"))?;
            let class = parse_row(row).map_err(|e| format!("classes: row {i}: {e}"))?;
            if !seen.insert(class.name.clone()) {
                return Err(format!("classes: class {:?} repeated", class.name));
            }
            classes.push(class);
        }
        Ok(Self { classes })
    }

    /// This table plus an adapter's file: a row whose name is already here replaces that row in place, any
    /// other row is appended. The adapter file is checked as [`Self::parse_toml`] (a name twice in it is an error).
    pub fn with_adapter(mut self, text: &str) -> Result<Self, String> {
        for row in Self::parse_toml(text)?.classes {
            match self.classes.iter_mut().find(|c| c.name == row.name) {
                Some(slot) => *slot = row,
                None => self.classes.push(row),
            }
        }
        Ok(self)
    }

    pub fn classes(&self) -> &[RockClass] {
        &self.classes
    }

    pub fn iter(&self) -> std::slice::Iter<'_, RockClass> {
        self.classes.iter()
    }

    pub fn get(&self, name: &str) -> Option<&RockClass> {
        self.classes.iter().find(|c| c.name == name)
    }

    pub fn len(&self) -> usize {
        self.classes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.classes.is_empty()
    }
}

impl<'a> IntoIterator for &'a ClassTable {
    type Item = &'a RockClass;
    type IntoIter = std::slice::Iter<'a, RockClass>;
    fn into_iter(self) -> Self::IntoIter {
        self.classes.iter()
    }
}

fn parse_row(row: &toml::Table) -> Result<RockClass, String> {
    let text = |key: &str| -> Result<Option<String>, String> {
        match row.get(key) {
            None => Ok(None),
            Some(toml::Value::String(s)) => Ok(Some(s.clone())),
            Some(v) => Err(format!("`{key}` must be a string, got {}", v.type_str())),
        }
    };
    let name = text("name")?.ok_or("missing `name`")?;
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_') {
        return Err(format!("name {name:?}: lowercase ASCII letters, digits and `_` only"));
    }
    let family = match text("family")?.as_deref() {
        Some("eroded") => Family::Eroded,
        Some("sharp") => Family::Sharp,
        Some(other) => return Err(format!("{name}: family {other:?} is not \"eroded\" or \"sharp\"")),
        None => return Err(format!("{name}: missing `family`")),
    };
    let tint = match row.get("tint") {
        None => 1.0,
        Some(v) => match number(v) {
            Some(x) if x.is_finite() && x >= 0.0 => x,
            _ => return Err(format!("{name}: `tint` must be a finite number >= 0")),
        },
    };
    let mut overrides = Vec::new();
    for (key, value) in row {
        if matches!(key.as_str(), "name" | "family" | "analogue" | "source" | "tint") {
            continue;
        }
        let index = FIELDS.iter().position(|f| f.key() == key).ok_or_else(|| format!("{name}: unknown key {key:?}"))?;
        overrides.push((index, FIELDS[index].parse(value).map_err(|e| format!("{name}: `{key}` {e}"))?));
    }
    // TOML tables keep keys sorted, not in file order; sort by field so `params` is independent of either.
    overrides.sort_by_key(|&(index, _)| index);
    Ok(RockClass {
        name,
        family,
        analogue: text("analogue")?.unwrap_or_default(),
        source: text("source")?.unwrap_or_else(|| "Guess".into()),
        tint,
        overrides,
    })
}

/// A TOML integer or float as `f32`.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)] // data values are small; f32 is the param type
fn number(v: &toml::Value) -> Option<f32> {
    match v {
        toml::Value::Float(x) => Some(*x as f32),
        toml::Value::Integer(n) => Some(*n as f32),
        _ => None,
    }
}

/// One parsed parameter value.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Value {
    F(f32),
    U(u32),
    B(bool),
    F2([f32; 2]),
}

/// One `BoulderParams` field: its tunable (name, range) and where it lives.
#[derive(Clone, Copy)]
enum Field {
    F(&'static Def<f32>, fn(&mut BoulderParams) -> &mut f32),
    U(&'static Def<u32>, fn(&mut BoulderParams) -> &mut u32),
    B(&'static Def<bool>, fn(&mut BoulderParams) -> &mut bool),
    F2(&'static Def<[f32; 2]>, fn(&mut BoulderParams) -> &mut [f32; 2]),
}

impl Field {
    fn name(self) -> &'static str {
        match self {
            Self::F(d, _) => d.name(),
            Self::U(d, _) => d.name(),
            Self::B(d, _) => d.name(),
            Self::F2(d, _) => d.name(),
        }
    }

    /// The row key: the tunable's name without [`FIELD_PREFIX`].
    fn key(self) -> &'static str {
        let name = self.name();
        name.strip_prefix(FIELD_PREFIX).unwrap_or(name)
    }

    fn set(self, p: &mut BoulderParams, value: Value) {
        match (self, value) {
            (Self::F(_, f), Value::F(x)) => *f(p) = x,
            (Self::U(_, f), Value::U(x)) => *f(p) = x,
            (Self::B(_, f), Value::B(x)) => *f(p) = x,
            (Self::F2(_, f), Value::F2(x)) => *f(p) = x,
            // `parse` builds the value from the same field, so the kinds always agree.
            _ => {}
        }
    }

    fn parse(self, v: &toml::Value) -> Result<Value, String> {
        let in_range = |x: f32, lo: f32, hi: f32| x.is_finite() && (lo..=hi).contains(&x);
        match self {
            Self::F(d, _) => {
                let x = number(v).ok_or("must be a number")?;
                let (lo, hi) = d.bounds().unwrap_or((f32::MIN, f32::MAX));
                if in_range(x, lo, hi) { Ok(Value::F(x)) } else { Err(format!("{x} outside [{lo}, {hi}]")) }
            }
            Self::U(d, _) => {
                let n = v.as_integer().ok_or("must be an integer")?;
                let (lo, hi) = d.bounds().unwrap_or((0, u32::MAX));
                match u32::try_from(n) {
                    Ok(x) if (lo..=hi).contains(&x) => Ok(Value::U(x)),
                    _ => Err(format!("{n} outside [{lo}, {hi}]")),
                }
            }
            Self::B(..) => v.as_bool().map(Value::B).ok_or_else(|| "must be true or false".into()),
            Self::F2(d, _) => {
                let a = v.as_array().filter(|a| a.len() == 2).ok_or("must be an array of two numbers")?;
                let (lo, hi) = d.bounds().unwrap_or(([f32::MIN; 2], [f32::MAX; 2]));
                let mut out = [0.0; 2];
                for k in 0..2 {
                    let x = number(&a[k]).ok_or("must be an array of two numbers")?;
                    if !in_range(x, lo[k], hi[k]) {
                        return Err(format!("[{k}] = {x} outside [{}, {}]", lo[k], hi[k]));
                    }
                    out[k] = x;
                }
                Ok(Value::F2(out))
            }
        }
    }
}

/// Every [`BoulderParams`] field a row may set (a test checks it against the `rockgen.boulder.*` tunables, so a
/// new parameter that joins `TUNABLES` without a line here fails).
static FIELDS: &[Field] = &[
    Field::F(&t::SIZE, |p| &mut p.size_m),
    Field::F2(&t::ASPECT, |p| &mut p.aspect),
    Field::F(&t::ASPECT_SPREAD, |p| &mut p.aspect_spread),
    Field::U(&t::JOINT_SETS, |p| &mut p.joint_sets),
    Field::F(&t::JOINT_JITTER, |p| &mut p.joint_jitter_deg),
    Field::U(&t::CHIPS, |p| &mut p.chips),
    Field::F(&t::CHIP_DEPTH, |p| &mut p.chip_depth),
    Field::F(&t::CHIP_SPREAD, |p| &mut p.chip_spread),
    Field::F(&t::ROUNDING, |p| &mut p.rounding),
    Field::F(&t::WEATHER_AMP, |p| &mut p.weather_amp),
    Field::F(&t::WEATHER_WAVELENGTH, |p| &mut p.weather_wavelength),
    Field::U(&t::WEATHER_OCTAVES, |p| &mut p.weather_octaves),
    Field::U(&t::RESOLUTION, |p| &mut p.resolution),
    Field::F(&t::LOD0_ERROR, |p| &mut p.lod0_error_voxels),
    Field::U(&t::LOD_LEVELS, |p| &mut p.lod_levels),
    Field::F(&t::LOD_RATIO, |p| &mut p.lod_ratio),
    Field::B(&t::EDGE_SNAP, |p| &mut p.edge_snap),
    Field::F(&t::CREASE, |p| &mut p.crease_deg),
    Field::F(&t::PIT_DENSITY, |p| &mut p.pit_density),
    Field::F(&t::PIT_SIZE, |p| &mut p.pit_size),
    Field::F(&t::PIT_SIZE_SPREAD, |p| &mut p.pit_size_spread),
    Field::F(&t::PIT_SIDE_BIAS, |p| &mut p.pit_side_bias),
    Field::F(&t::PIT_TOP_COS, |p| &mut p.pit_top_cos),
    Field::U(&t::BEDS, |p| &mut p.beds),
    Field::F(&t::BED_RECESS, |p| &mut p.bed_recess),
    Field::U(&t::COLUMNS, |p| &mut p.columns),
    Field::F(&t::COLUMN_JITTER, |p| &mut p.column_jitter),
    Field::F(&t::COLUMN_GROOVE, |p| &mut p.column_groove),
    Field::F(&t::COLUMN_STEP, |p| &mut p.column_step),
    Field::F(&t::COLUMN_TILT, |p| &mut p.column_tilt_deg),
    Field::F(&t::COLUMN_FUSE, |p| &mut p.column_fuse),
    Field::U(&t::COLUMN_FANS, |p| &mut p.column_fans),
    Field::F(&t::COLUMN_FAN_TILT, |p| &mut p.column_fan_tilt_deg),
    Field::F(&t::COLUMN_FAN_SIZE, |p| &mut p.column_fan_size),
    Field::U(&t::BLOBS, |p| &mut p.blobs),
    Field::F(&t::BLOB_FLATTEN, |p| &mut p.blob_flatten),
    Field::F(&t::BLOB_SIZE_SPREAD, |p| &mut p.blob_size_spread),
    Field::F(&t::RESOLUTION_REF, |p| &mut p.resolution_ref_m),
    Field::F(&t::RESOLUTION_SIZE_EXP, |p| &mut p.resolution_size_exp),
    Field::U(&t::RESOLUTION_MAX, |p| &mut p.resolution_max),
    Field::F(&t::LOD0_ERROR_MAX, |p| &mut p.lod0_error_max_m),
];

#[cfg(test)]
#[path = "classes_tests.rs"]
mod tests;
