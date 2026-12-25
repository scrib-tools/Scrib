//! [`WeatherBook`]: the weather records resolved into index form, built
//! once from the record database (and again when weather records change),
//! so `evaluate` does no id lookups.

use std::collections::HashMap;
use std::sync::Arc;

use sf_records::{RecordDb, RecordId};

use crate::hash;
use crate::moving::PatchScale;
use crate::regime::{Moving, MovingRecords};
use crate::records::{Climate, CloudForm, CloudGenus, CloudTerms, PrecipKind, SkyTerms, WeatherPreset};

/// Index of a preset in a [`WeatherBook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PresetIx(pub u32);

/// Index of a climate in a [`WeatherBook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClimateIx(pub u32);

/// Index of a precipitation kind in a [`WeatherBook`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PrecipIx(pub u32);

#[derive(Clone)]
pub(crate) struct BookPreset {
    pub id: RecordId,
    pub key: u64,
    pub record: WeatherPreset,
    /// `record.precipitation` resolved (unknown kinds dropped).
    pub precip: Vec<(PrecipIx, f32)>,
    /// `record.clouds.forms` resolved.
    pub own_forms: Option<sf_atmos::OwnForms>,
}

#[derive(Clone)]
pub(crate) struct BookClimate {
    pub id: RecordId,
    pub key: u64,
    pub record: Climate,
    /// Resolved positive weights.
    pub weights: Vec<(PresetIx, f32)>,
    /// Its own, or the world's while main weather is on ([`WeatherBook::set_moving`]).
    pub clock: Clock,
    /// Game hours, clamped to the clock's minimum interval.
    pub transition: f64,
}

/// When a timeline changes: its key, the mean interval, the jitter half-amplitude (a quarter of
/// the range) and the shortest interval, game hours.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    pub key: u64,
    pub mean: f64,
    pub jitter: f64,
    pub min_interval: f64,
}

impl Clock {
    pub fn new(key: u64, interval: (f32, f32)) -> Self {
        let a = f64::from(interval.0.max(0.01));
        let b = f64::from(interval.1).max(a);
        Self { key, mean: f64::midpoint(a, b), jitter: 0.25 * (b - a), min_interval: a }
    }
}

impl BookClimate {
    pub fn new(id: RecordId, record: Climate, weights: Vec<(PresetIx, f32)>) -> Self {
        let clock = Clock::new(hash::key(id.as_str()), record.change_interval_hours);
        let transition = f64::from(record.transition_hours.max(0.0)).min(clock.min_interval);
        Self { key: clock.key, id, weights, clock, transition, record }
    }

    /// Puts it on `clock`.
    pub fn follow(&mut self, clock: Clock) {
        self.clock = clock;
        self.transition = f64::from(self.record.transition_hours.max(0.0)).min(clock.min_interval);
    }
}

/// The cloud forms in the order the atlas holds them.
struct FormOrder<'a> {
    known: &'a [(RecordId, sf_atmos::FormRecipe)],
    placed: Vec<RecordId>,
}

impl FormOrder<'_> {
    fn recipe(&self, id: &RecordId) -> Option<&sf_atmos::FormRecipe> {
        self.known.iter().find(|(f, _)| f == id).map(|(_, r)| r)
    }

    /// The slots of the forms `names`, put at the end unless they stand there already.
    fn place(&mut self, owner: &str, names: &[RecordId], warnings: &mut Vec<String>) -> sf_atmos::FormSet {
        use sf_atmos::forms::{FORM_SEEDS, MAX_FORM_SLOTS};
        let mut wanted = Vec::new();
        for name in names {
            if self.recipe(name).is_some() {
                wanted.push(name.clone());
            } else {
                warnings.push(format!("{owner}: unknown cloud form {name}"));
            }
        }
        if wanted.is_empty() {
            return sf_atmos::FormSet::default();
        }
        let at = self.placed.windows(wanted.len()).position(|w| w == wanted.as_slice());
        let first = at.unwrap_or(self.placed.len());
        if at.is_none() {
            let room = ((MAX_FORM_SLOTS / FORM_SEEDS) as usize).saturating_sub(self.placed.len());
            for name in wanted.drain(room.min(wanted.len())..) {
                warnings.push(format!("{owner}: no room left for the cloud form {name}"));
            }
            self.placed.extend(wanted.iter().cloned());
        }
        sf_atmos::FormSet { first: ix(first) * FORM_SEEDS, count: ix(wanted.len()) * FORM_SEEDS }
    }
}

/// Resolved weather records.
#[derive(Clone, Default)]
pub struct WeatherBook {
    pub(crate) presets: Vec<BookPreset>,
    pub(crate) climates: Vec<BookClimate>,
    pub(crate) precip: Vec<(RecordId, PrecipKind)>,
    /// The genus table, resampled from the genus records ([`WeatherBook::set_genera`]); default: cloudscape's.
    genus_table: sf_atmos::GenusTable,
    /// The genus records as last resolved: id and position on the type axis.
    genera: Vec<(RecordId, f32)>,
    /// The sculpted cloud forms as records, and the recipes the genera use, in atlas order.
    forms: Vec<(RecordId, sf_atmos::FormRecipe)>,
    form_recipes: Arc<Vec<sf_atmos::FormRecipe>>,
    preset_index: HashMap<RecordId, PresetIx>,
    climate_index: HashMap<RecordId, ClimateIx>,
    /// Unresolved references and bad values, for the mod report.
    pub warnings: Vec<String>,
    /// Weathers with [`crate::ValleyFogTerms`] lie in the low ground instead of filling the whole sky
    /// (weather/fog.md "Valley fog"); the renderer's switch sets it.
    pub valley_fog: bool,
    /// The records of weather that travels, and what they became for one world ([`WeatherBook::set_moving`]).
    pub(crate) moving_records: MovingRecords,
    pub(crate) moving: Option<Arc<Moving>>,
    pub(crate) patch_scale: PatchScale,
}

fn ix(i: usize) -> u32 {
    u32::try_from(i).expect("fewer than 2^32 weather records")
}

impl WeatherBook {
    /// Resolves the live weather records of a database (kinds registered by
    /// [`crate::register_kinds`]).
    pub fn from_db(db: &RecordDb) -> Self {
        let mut book = Self::new(
            db.iter::<WeatherPreset>().map(|(id, p)| (id.clone(), p.clone())),
            db.iter::<Climate>().map(|(id, c)| (id.clone(), c.clone())),
            db.iter::<PrecipKind>().map(|(id, k)| (id.clone(), k.clone())),
        );
        book.set_moving_records(MovingRecords::from_db(db));
        book.forms = db.iter::<CloudForm>().map(|(id, f)| (id.clone(), f.recipe())).collect();
        book.set_genera(db.iter::<CloudGenus>().map(|(id, g)| (id.clone(), g.clone())));
        book
    }

    /// Resolves the cloud genera (CL-7): the table the density reads, and each preset's
    /// `clouds.genus` into its `cloud_type` (the genus's position on the type axis). An unknown
    /// genus id is a warning and leaves the preset's `cloud_type`. No genus records: the default
    /// (cloudscape) table.
    pub fn set_genera(&mut self, genera: impl IntoIterator<Item = (RecordId, CloudGenus)>) {
        let genera: Vec<(RecordId, CloudGenus)> = genera.into_iter().collect();
        self.genera = genera.iter().map(|(id, g)| (id.clone(), g.position.clamp(0.0, 1.0))).collect();
        let mut warnings = Vec::new();
        let sets = self.resolve_forms(&genera, &mut warnings);
        let entries: Vec<(f32, sf_atmos::GenusEntry)> = genera
            .iter()
            .zip(sets)
            .map(|((_, g), forms)| (g.position, sf_atmos::GenusEntry { forms, form_share: if forms.count > 0 { 1.0 } else { 0.0 }, ..g.entry() }))
            .collect();
        self.genus_table = sf_atmos::GenusTable::resample(&entries);
        for preset in &mut self.presets {
            let Some(id) = preset.record.clouds.genus.clone() else { continue };
            match genera.iter().find(|(gid, _)| *gid == id) {
                Some((_, g)) => preset.record.clouds.cloud_type = g.position.clamp(0.0, 1.0),
                None => warnings.push(format!("preset {}: unknown cloud genus {id}", preset.id)),
            }
        }
        self.warnings.extend(warnings);
    }

    /// Each genus's and each weather's own place in the form atlas, and [`WeatherBook::form_recipes`]: whoever names forms that
    /// already stand side by side shares them.
    fn resolve_forms(&mut self, genera: &[(RecordId, CloudGenus)], warnings: &mut Vec<String>) -> Vec<sf_atmos::FormSet> {
        let mut atlas = FormOrder { known: &self.forms, placed: Vec::new() };
        let sets = genera.iter().map(|(id, genus)| atlas.place(&format!("genus {id}"), &genus.forms, warnings)).collect();
        for preset in &mut self.presets {
            preset.own_forms = preset.record.clouds.forms.as_ref().and_then(|f| {
                let owner = format!("preset {}", preset.id);
                let set = atlas.place(&owner, &f.shapes, warnings);
                let sheets = f.shapes.iter().filter_map(|s| atlas.recipe(s)).filter(|r| r.sheet).count();
                if sheets > 0 && sheets < f.shapes.len() {
                    warnings.push(format!("{owner}: cloud forms that are sheets and forms that are not can't share a sky"));
                    return None;
                }
                (set.count > 0).then_some(sf_atmos::OwnForms {
                    set,
                    size: f.size.max(0.05),
                    sheet: sheets > 0,
                    aligned: f.aligned,
                    carve: f.carve.max(0.0),
                    detail: f.detail.max(0.0),
                    stretch: f.stretch.max(1.0),
                })
            });
        }
        self.form_recipes = Arc::new(atlas.placed.iter().filter_map(|id| atlas.recipe(id).cloned()).collect());
        sets
    }

    /// The sculpted clouds preset `p` brings itself ([`CloudTerms::forms`]), with their place in the atlas.
    pub fn own_forms(&self, p: PresetIx) -> Option<sf_atmos::OwnForms> {
        self.presets[p.0 as usize].own_forms
    }

    /// The sculpted cloud forms the genera and the weathers use, in the atlas order their [`sf_atmos::FormSet`]s count in.
    pub fn form_recipes(&self) -> &Arc<Vec<sf_atmos::FormRecipe>> {
        &self.form_recipes
    }

    /// The genus table (CL-7), resampled from the genus records.
    pub fn genus_table(&self) -> &sf_atmos::GenusTable {
        &self.genus_table
    }

    /// The genus records (id, position on the type axis), in record order.
    pub fn genera(&self) -> &[(RecordId, f32)] {
        &self.genera
    }

    /// The cloud terms of preset `p` as the book holds them (after the genus resolved `cloud_type`).
    pub fn clouds(&self, p: PresetIx) -> &CloudTerms {
        &self.presets[p.0 as usize].record.clouds
    }

    /// Replaces preset `p`'s cloud terms (a live edit: the lab's sliders). The caller keeps `genus` and `cloud_type`
    /// consistent: use [`WeatherBook::set_genus`] to change the genus.
    pub fn set_clouds(&mut self, p: PresetIx, clouds: CloudTerms) {
        self.presets[p.0 as usize].record.clouds = clouds;
    }

    /// Replaces preset `p`'s sky terms (a live edit, as [`WeatherBook::set_clouds`]).
    pub fn set_sky(&mut self, p: PresetIx, sky: SkyTerms) {
        self.presets[p.0 as usize].record.sky = sky;
    }

    /// Points preset `p` at the genus record `genus` and sets its `cloud_type` to the genus's position (as
    /// [`WeatherBook::set_genera`] does); false for an unknown genus (nothing changes).
    pub fn set_genus(&mut self, p: PresetIx, genus: &RecordId) -> bool {
        let Some(&(_, position)) = self.genera.iter().find(|(id, _)| id == genus) else { return false };
        let clouds = &mut self.presets[p.0 as usize].record.clouds;
        clouds.genus = Some(genus.clone());
        clouds.cloud_type = position;
        true
    }

    /// Whether `other` has the same presets and climates in the same order, so indices into either
    /// book mean the same record (a records hot reload may swap the book only then).
    pub fn same_records_as(&self, other: &Self) -> bool {
        self.presets.len() == other.presets.len()
            && self.presets.iter().zip(&other.presets).all(|(a, b)| a.id == b.id)
            && self.climates.len() == other.climates.len()
            && self.climates.iter().zip(&other.climates).all(|(a, b)| a.id == b.id)
    }

    /// The genus record each preset names (`clouds.genus`), by preset, in book order.
    pub fn preset_genera(&self) -> Vec<(RecordId, Option<RecordId>)> {
        self.presets.iter().map(|p| (p.id.clone(), p.record.clouds.genus.clone())).collect()
    }

    /// Resolves records given directly (tests, tools).
    pub fn new(
        presets: impl IntoIterator<Item = (RecordId, WeatherPreset)>,
        climates: impl IntoIterator<Item = (RecordId, Climate)>,
        precip: impl IntoIterator<Item = (RecordId, PrecipKind)>,
    ) -> Self {
        let mut book = Self { precip: precip.into_iter().collect(), ..Self::default() };
        let precip_index: HashMap<RecordId, PrecipIx> =
            book.precip.iter().enumerate().map(|(i, (id, _))| (id.clone(), PrecipIx(ix(i)))).collect();
        for (id, record) in presets {
            let mut resolved = Vec::new();
            for term in &record.precipitation {
                match precip_index.get(&term.kind) {
                    Some(&k) => resolved.push((k, term.intensity.max(0.0))),
                    None => book.warnings.push(format!("preset {id}: unknown precipitation kind {}", term.kind)),
                }
            }
            book.preset_index.insert(id.clone(), PresetIx(ix(book.presets.len())));
            book.presets.push(BookPreset { key: hash::key(id.as_str()), id, record, precip: resolved, own_forms: None });
        }
        for (id, record) in climates {
            let weights = book.resolve_weights(&id, &record.weights);
            if weights.is_empty() {
                book.warnings.push(format!("climate {id}: no preset with a positive weight"));
            }
            book.climate_index.insert(id.clone(), ClimateIx(ix(book.climates.len())));
            book.climates.push(BookClimate::new(id, record, weights));
        }
        book
    }

    pub(crate) fn resolve_weights(&mut self, owner: &RecordId, weights: &[(RecordId, f32)]) -> Vec<(PresetIx, f32)> {
        let mut out = Vec::new();
        for (preset, w) in weights {
            match self.preset_index.get(preset) {
                Some(&p) if *w > 0.0 => out.push((p, *w)),
                Some(_) => {}
                None => self.warnings.push(format!("climate {owner}: unknown preset {preset}")),
            }
        }
        out
    }

    /// Number of climates ([`ClimateIx`] runs `0..climate_count`); the rows of the patch kinds
    /// ([`WeatherBook::patch_rows`]) come after them.
    pub fn climate_count(&self) -> usize {
        self.climates.len() - self.patch_rows().len()
    }

    pub fn preset(&self, id: &RecordId) -> Option<PresetIx> {
        self.preset_index.get(id).copied()
    }

    pub fn climate(&self, id: &RecordId) -> Option<ClimateIx> {
        self.climate_index.get(id).copied()
    }

    pub fn preset_id(&self, p: PresetIx) -> &RecordId {
        &self.presets[p.0 as usize].id
    }

    pub fn preset_record(&self, p: PresetIx) -> &WeatherPreset {
        &self.presets[p.0 as usize].record
    }

    pub fn climate_id(&self, c: ClimateIx) -> &RecordId {
        &self.climates[c.0 as usize].id
    }

    pub fn climate_record(&self, c: ClimateIx) -> &Climate {
        &self.climates[c.0 as usize].record
    }

    pub fn precip_id(&self, k: PrecipIx) -> &RecordId {
        &self.precip[k.0 as usize].0
    }

    pub fn precip_kind(&self, k: PrecipIx) -> &PrecipKind {
        &self.precip[k.0 as usize].1
    }

    pub(crate) fn p(&self, p: PresetIx) -> &BookPreset {
        &self.presets[p.0 as usize]
    }

    pub(crate) fn c(&self, c: ClimateIx) -> &BookClimate {
        &self.climates[c.0 as usize]
    }
}
