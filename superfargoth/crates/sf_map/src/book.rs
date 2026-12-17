//! `MapBook`: every layer, place, kind, region and reveal record indexed once at load, with the uniform
//! bucket grid that finds the places near a position (map.md "Reveal and discovery").

use std::collections::{BTreeMap, HashMap};

use glam::Vec2;
use sf_records::{RecordDb, RecordId};

use crate::grid::RevealGrid;
use crate::model::{
    DiscoverRule, MapLayer, MapLayerId, MapPlace, MapRegion, PlaceKind, Rect2, RevealRecord,
};
use crate::params::MapParams;

/// Something the data got wrong; the rest still loads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BuildIssue {
    /// A place on a layer that does not exist (dropped).
    PlaceUnknownLayer { place: RecordId, layer: MapLayerId },
    /// A place of a kind that does not exist (kept, treated as a default kind).
    PlaceUnknownKind { place: RecordId, kind: RecordId },
    /// A region on a layer that does not exist (dropped).
    RegionUnknownLayer { region: RecordId, layer: MapLayerId },
    /// A reveal record on a layer that does not exist (dropped).
    RevealUnknownLayer { record: RecordId, layer: MapLayerId },
}

/// The places near a position, by bucket.
#[derive(Debug, Default)]
struct Buckets {
    cells: HashMap<(i32, i32), Vec<usize>>,
}

pub struct MapBook {
    layers: BTreeMap<MapLayerId, MapLayer>,
    kinds: BTreeMap<RecordId, PlaceKind>,
    /// Sorted by id (deterministic iteration).
    places: Vec<MapPlace>,
    place_index: HashMap<RecordId, usize>,
    regions: BTreeMap<RecordId, MapRegion>,
    reveals: BTreeMap<RecordId, RevealRecord>,
    buckets: HashMap<MapLayerId, Buckets>,
    /// Places that are discovered at load.
    always: Vec<usize>,
    bucket_m: f32,
    default_radius_m: f32,
    default_cell_m: f32,
    default_kind: PlaceKind,
}

impl MapBook {
    /// Builds the indices from records (id and value). The value's own `id` is overwritten by the record id.
    #[allow(clippy::too_many_arguments, reason = "one argument per record kind")]
    pub fn build(
        layers: impl IntoIterator<Item = (RecordId, MapLayer)>,
        kinds: impl IntoIterator<Item = (RecordId, PlaceKind)>,
        places: impl IntoIterator<Item = (RecordId, MapPlace)>,
        regions: impl IntoIterator<Item = (RecordId, MapRegion)>,
        reveals: impl IntoIterator<Item = (RecordId, RevealRecord)>,
        params: &MapParams,
    ) -> (Self, Vec<BuildIssue>) {
        let mut issues = Vec::new();
        let layers: BTreeMap<_, _> = layers
            .into_iter()
            .map(|(id, mut l)| {
                l.id = MapLayerId(id.clone());
                (MapLayerId(id), l)
            })
            .collect();
        let kinds: BTreeMap<_, _> = kinds.into_iter().collect();
        let mut place_list: Vec<MapPlace> = Vec::new();
        for (id, mut p) in places {
            p.id = id.clone();
            if !layers.contains_key(&p.layer) {
                issues.push(BuildIssue::PlaceUnknownLayer { place: id, layer: p.layer });
                continue;
            }
            if !kinds.contains_key(&p.kind) {
                issues.push(BuildIssue::PlaceUnknownKind { place: id, kind: p.kind.clone() });
            }
            place_list.push(p);
        }
        place_list.sort_by(|a, b| a.id.cmp(&b.id));
        let place_index = place_list.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
        let mut region_map = BTreeMap::new();
        for (id, mut r) in regions {
            r.id = id.clone();
            if layers.contains_key(&r.layer) {
                region_map.insert(id, r);
            } else {
                issues.push(BuildIssue::RegionUnknownLayer { region: id, layer: r.layer });
            }
        }
        let mut reveal_map = BTreeMap::new();
        for (id, mut r) in reveals {
            r.id = id.clone();
            if layers.contains_key(&r.layer) {
                reveal_map.insert(id, r);
            } else {
                issues.push(BuildIssue::RevealUnknownLayer { record: id, layer: r.layer });
            }
        }
        let mut book = Self {
            layers,
            kinds,
            places: place_list,
            place_index,
            regions: region_map,
            reveals: reveal_map,
            buckets: HashMap::new(),
            always: Vec::new(),
            bucket_m: params.bucket_m,
            default_radius_m: params.discover_radius_m,
            default_cell_m: params.reveal_cell_m,
            default_kind: PlaceKind {
                icon: String::new(),
                label_class: String::new(),
                label_priority: 0,
                zoom_min: None,
                zoom_max: None,
                compass: crate::model::CompassRule::Never,
                reveals_footprint: false,
            },
        };
        book.index_places();
        (book, issues)
    }

    /// Builds from a record database.
    pub fn from_records(db: &RecordDb, params: &MapParams) -> (Self, Vec<BuildIssue>) {
        Self::build(
            db.iter::<MapLayer>().map(|(i, v)| (i.clone(), v.clone())),
            db.iter::<PlaceKind>().map(|(i, v)| (i.clone(), v.clone())),
            db.iter::<MapPlace>().map(|(i, v)| (i.clone(), v.clone())),
            db.iter::<MapRegion>().map(|(i, v)| (i.clone(), v.clone())),
            db.iter::<RevealRecord>().map(|(i, v)| (i.clone(), v.clone())),
            params,
        )
    }

    fn index_places(&mut self) {
        for idx in 0..self.places.len() {
            let p = &self.places[idx];
            let reach: Option<Rect2> = match p.discover {
                DiscoverRule::Always => {
                    self.always.push(idx);
                    None
                }
                DiscoverRule::Scripted => None,
                DiscoverRule::Near { radius_m } => {
                    let r = radius_m.unwrap_or(self.default_radius_m).max(0.0);
                    Some(Rect2::new(p.pos - Vec2::splat(r), p.pos + Vec2::splat(r)))
                }
                DiscoverRule::Inside => p.footprint.as_deref().and_then(Rect2::of_points),
            };
            let Some(reach) = reach else { continue };
            let layer = p.layer.clone();
            let (a, b) = (self.bucket_of(reach.min), self.bucket_of(reach.max));
            let buckets = self.buckets.entry(layer).or_default();
            for by in a.1..=b.1 {
                for bx in a.0..=b.0 {
                    buckets.cells.entry((bx, by)).or_default().push(idx);
                }
            }
        }
    }

    fn bucket_of(&self, p: Vec2) -> (i32, i32) {
        let c = (p / self.bucket_m).floor();
        (c.x as i32, c.y as i32)
    }

    pub fn layer(&self, id: &MapLayerId) -> Option<&MapLayer> {
        self.layers.get(id)
    }

    pub fn layers(&self) -> impl Iterator<Item = &MapLayer> {
        self.layers.values()
    }

    /// The kind of a place; a default kind when the record is missing.
    pub fn kind_of(&self, place: &MapPlace) -> &PlaceKind {
        self.kinds.get(&place.kind).unwrap_or(&self.default_kind)
    }

    pub fn place(&self, id: &RecordId) -> Option<&MapPlace> {
        self.place_index.get(id).map(|&i| &self.places[i])
    }

    /// Every place, sorted by id.
    pub fn places(&self) -> &[MapPlace] {
        &self.places
    }

    pub fn region(&self, id: &RecordId) -> Option<&MapRegion> {
        self.regions.get(id)
    }

    pub fn regions(&self) -> impl Iterator<Item = &MapRegion> {
        self.regions.values()
    }

    pub fn reveal_record(&self, id: &RecordId) -> Option<&RevealRecord> {
        self.reveals.get(id)
    }

    /// Fog cell size of a layer: its own, else `map.reveal.cell_m` as read at build.
    pub fn cell_m_of(&self, layer: &MapLayer) -> f32 {
        layer.reveal_cell_m.unwrap_or(self.default_cell_m)
    }

    /// A fresh all-fog grid for `layer`.
    pub fn new_grid(&self, layer: &MapLayerId) -> Option<RevealGrid> {
        let l = self.layers.get(layer)?;
        Some(RevealGrid::new(&l.bounds_m, self.cell_m_of(l)))
    }

    /// Places that are discovered at load.
    pub(crate) fn always(&self) -> impl Iterator<Item = &MapPlace> {
        self.always.iter().map(|&i| &self.places[i])
    }

    /// Places whose reach box overlaps the bucket of `at` (candidates, not yet tested).
    pub(crate) fn candidates(&self, layer: &MapLayerId, at: Vec2) -> impl Iterator<Item = &MapPlace> {
        let key = self.bucket_of(at);
        self.buckets
            .get(layer)
            .and_then(|b| b.cells.get(&key))
            .into_iter()
            .flatten()
            .map(|&i| &self.places[i])
    }

    /// The radius a `Near` place discovers at.
    pub(crate) fn radius_of(&self, radius_m: Option<f32>) -> f32 {
        radius_m.unwrap_or(self.default_radius_m)
    }

    /// Case-insensitive prefix over `match_name`.
    pub(crate) fn with_name_prefix<'a>(&'a self, prefix: &str) -> impl Iterator<Item = &'a MapPlace> + use<'a> {
        let prefix = prefix.to_lowercase();
        self.places.iter().filter(move |p| p.match_name.to_lowercase().starts_with(&prefix))
    }
}
