//! Host map state and its one way of changing (map.md "Data model" and "Reveal and discovery"):
//! [`MapReveal`] changes only through [`MapReveal::apply`] of a [`MapCommand`].

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec2;
use sf_ids::PlayerId;
use sf_records::RecordId;

use crate::book::MapBook;
use crate::grid::RevealGrid;
use crate::model::{DiscoverRule, MapLayerId, MapPlace, RevealShape, point_in_polygon};
use crate::params::MapParams;
use crate::pins::{PinBook, PinError, PinId, PinLimits, PinOp};
use crate::raster::RegionRaster;

/// Which places a `Discover` names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlaceFilter {
    Id(RecordId),
    /// Case-insensitive prefix of `match_name` (never the localised label).
    NamePrefix(String),
    Layer(MapLayerId),
    All,
}

/// The only way to change [`MapReveal`]; the host applies commands on the fixed tick.
#[derive(Clone, Debug, PartialEq)]
pub enum MapCommand {
    /// A player is at `at`; stamps when it moved `map.reveal.step_m` since the last stamp.
    Explore { player: PlayerId, layer: MapLayerId, at: Vec2 },
    /// Applies a reveal record (once).
    Apply { player: PlayerId, record: RecordId },
    Reveal { player: PlayerId, layer: MapLayerId, shape: RevealShape },
    Discover { player: PlayerId, filter: PlaceFilter },
    /// A player's own pins; never shared with the party.
    Pin(PlayerId, PinOp),
}

/// Why a place was discovered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiscoverCause {
    Always,
    Near,
    Inside,
    Script,
    Record(RecordId),
}

/// One new discovery, for notifications, the journal, XP hooks and travel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlaceDiscovered {
    pub player: PlayerId,
    pub place: RecordId,
    pub cause: DiscoverCause,
}

/// What the game reads to know whether a place is known (travel's `Undiscovered` gate); the discovery
/// is stored only in [`MapReveal`].
pub trait DiscoverySource {
    fn is_discovered(&self, player: PlayerId, place: &RecordId) -> bool;
}

/// What a command did: the discoveries it caused (ordered by player then place id) and, for a
/// `Pin(Add)`, the id the new pin got, so a screen need not guess it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapOutcome {
    pub discovered: Vec<PlaceDiscovered>,
    pub pin: Option<PinId>,
}

/// A command the core refuses.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum MapError {
    #[error("unknown map layer {0:?}")]
    UnknownLayer(MapLayerId),
    #[error("unknown reveal record {0}")]
    UnknownRecord(RecordId),
    #[error("unknown place {0}")]
    UnknownPlace(RecordId),
    #[error(transparent)]
    Pin(#[from] PinError),
}

/// Everything a command reads besides the state.
#[derive(Clone, Copy)]
pub struct MapCtx<'a> {
    pub book: &'a MapBook,
    pub params: &'a MapParams,
    pub raster: &'a dyn RegionRaster,
}

/// One player's map.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlayerMap {
    pub fog: BTreeMap<MapLayerId, RevealGrid>,
    pub places: BTreeSet<RecordId>,
    pub applied: BTreeSet<RecordId>,
    pub pins: PinBook,
    pub last_stamp: Option<(MapLayerId, Vec2)>,
}

impl PlayerMap {
    pub fn is_revealed(&self, layer: &MapLayerId, at: Vec2) -> bool {
        self.fog.get(layer).is_some_and(|g| g.is_revealed(at))
    }
}

/// Host state, saved: one [`PlayerMap`] per player.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MapReveal {
    players: BTreeMap<PlayerId, PlayerMap>,
}

impl DiscoverySource for MapReveal {
    fn is_discovered(&self, player: PlayerId, place: &RecordId) -> bool {
        self.players.get(&player).is_some_and(|p| p.places.contains(place))
    }
}

fn grid_for<'a>(pm: &'a mut PlayerMap, book: &MapBook, layer: &MapLayerId) -> Option<&'a mut RevealGrid> {
    if !pm.fog.contains_key(layer) {
        pm.fog.insert(layer.clone(), book.new_grid(layer)?);
    }
    pm.fog.get_mut(layer)
}

/// Discovers one place for one player (a no-op when already known); a kind that says so reveals its footprint.
fn discover(
    pm: &mut PlayerMap,
    player: PlayerId,
    book: &MapBook,
    place: &MapPlace,
    cause: DiscoverCause,
    out: &mut Vec<PlaceDiscovered>,
) {
    if !pm.places.insert(place.id.clone()) {
        return;
    }
    out.push(PlaceDiscovered { player, place: place.id.clone(), cause });
    if book.kind_of(place).reveals_footprint
        && let Some(poly) = &place.footprint
        && let Some(grid) = grid_for(pm, book, &place.layer)
    {
        grid.stamp_polygon(poly);
    }
}

fn reveal_shape(pm: &mut PlayerMap, ctx: &MapCtx, layer: &MapLayerId, shape: &RevealShape) {
    let Some(grid) = grid_for(pm, ctx.book, layer) else { return };
    match shape {
        RevealShape::Disc { at, r_m } => drop(grid.stamp_disc(*at, *r_m)),
        RevealShape::Polygon(poly) => drop(grid.stamp_polygon(poly)),
        RevealShape::Layer => drop(grid.reveal_all()),
        RevealShape::PlaceFootprint(id) => {
            if let Some(poly) = ctx.book.place(id).and_then(|p| p.footprint.as_ref()) {
                grid.stamp_polygon(poly);
            }
        }
        RevealShape::Region(id) => {
            if let Some(idx) = ctx.raster.index_of(layer, id) {
                grid.stamp_where(|c| ctx.raster.region_index_at(layer, c) == idx);
            }
        }
    }
}

impl MapReveal {
    pub fn player(&self, player: PlayerId) -> Option<&PlayerMap> {
        self.players.get(&player)
    }

    pub fn players(&self) -> impl Iterator<Item = (PlayerId, &PlayerMap)> {
        self.players.iter().map(|(p, m)| (*p, m))
    }

    /// Mutable access for the pin commands and the loader.
    pub fn player_mut(&mut self, player: PlayerId) -> Option<&mut PlayerMap> {
        self.players.get_mut(&player)
    }

    /// Replaces a player's map wholesale (a load).
    pub fn insert_player(&mut self, player: PlayerId, map: PlayerMap) {
        self.players.insert(player, map);
    }

    /// Adds a player: an empty map plus every `Always` place. With `map.coop.shared_reveal` the newcomer
    /// starts from the party's knowledge (silently: no discovery events for what the party already knew).
    pub fn join(&mut self, player: PlayerId, ctx: &MapCtx) -> Vec<PlaceDiscovered> {
        let mut out = Vec::new();
        if self.players.contains_key(&player) {
            return out;
        }
        let mut pm = PlayerMap::default();
        if ctx.params.shared_reveal
            && let Some(first) = self.players.values().next()
        {
            pm.fog = first.fog.clone();
            pm.places.clone_from(&first.places);
            pm.applied.clone_from(&first.applied);
        }
        for place in ctx.book.always() {
            discover(&mut pm, player, ctx.book, place, DiscoverCause::Always, &mut out);
        }
        self.players.insert(player, pm);
        out
    }

    /// The players a command on `player` changes.
    fn targets(&self, player: PlayerId, params: &MapParams) -> Vec<PlayerId> {
        if params.shared_reveal { self.players.keys().copied().collect() } else { vec![player] }
    }

    /// Applies a command; returns its [`MapOutcome`].
    pub fn apply(&mut self, cmd: MapCommand, ctx: &MapCtx) -> Result<MapOutcome, MapError> {
        let mut out = Vec::new();
        let mut pin = None;
        let player = match &cmd {
            MapCommand::Explore { player, .. }
            | MapCommand::Apply { player, .. }
            | MapCommand::Reveal { player, .. }
            | MapCommand::Discover { player, .. }
            | MapCommand::Pin(player, _) => *player,
        };
        out.extend(self.join(player, ctx));
        match cmd {
            MapCommand::Explore { layer, at, .. } => {
                if ctx.book.layer(&layer).is_none() {
                    return Ok(MapOutcome { discovered: out, pin }); // an interior or unknown surface stamps nothing
                }
                let pm = self.players.get_mut(&player).expect("joined above");
                if let Some((l, last)) = &pm.last_stamp
                    && *l == layer
                    && last.distance(at) < ctx.params.reveal_step_m
                {
                    return Ok(MapOutcome { discovered: out, pin });
                }
                pm.last_stamp = Some((layer.clone(), at));
                for t in self.targets(player, ctx.params) {
                    let pm = self.players.get_mut(&t).expect("target exists");
                    if let Some(grid) = grid_for(pm, ctx.book, &layer) {
                        grid.stamp_disc(at, ctx.params.reveal_radius_m);
                    }
                    for place in ctx.book.candidates(&layer, at) {
                        let cause = match place.discover {
                            DiscoverRule::Near { radius_m } if place.pos.distance(at) <= ctx.book.radius_of(radius_m) => {
                                DiscoverCause::Near
                            }
                            DiscoverRule::Inside if place.footprint.as_deref().is_some_and(|f| point_in_polygon(at, f)) => {
                                DiscoverCause::Inside
                            }
                            _ => continue,
                        };
                        discover(pm, t, ctx.book, place, cause, &mut out);
                    }
                }
            }
            MapCommand::Apply { record, .. } => {
                let rec = ctx.book.reveal_record(&record).ok_or_else(|| MapError::UnknownRecord(record.clone()))?;
                for t in self.targets(player, ctx.params) {
                    let pm = self.players.get_mut(&t).expect("target exists");
                    if !pm.applied.insert(record.clone()) {
                        continue;
                    }
                    for shape in &rec.shapes {
                        reveal_shape(pm, ctx, &rec.layer, shape);
                    }
                    for id in &rec.places {
                        if let Some(place) = ctx.book.place(id) {
                            discover(pm, t, ctx.book, place, DiscoverCause::Record(record.clone()), &mut out);
                        }
                    }
                }
            }
            MapCommand::Reveal { layer, shape, .. } => {
                if ctx.book.layer(&layer).is_none() {
                    return Err(MapError::UnknownLayer(layer));
                }
                for t in self.targets(player, ctx.params) {
                    reveal_shape(self.players.get_mut(&t).expect("target exists"), ctx, &layer, &shape);
                }
            }
            MapCommand::Pin(_, op) => {
                if let PinOp::Add(new) = &op
                    && ctx.book.layer(&new.layer).is_none()
                {
                    return Err(MapError::UnknownLayer(new.layer.clone()));
                }
                let pm = self.players.get_mut(&player).expect("joined above");
                pin = pm.pins.apply(op, PinLimits::from(ctx.params))?;
            }
            MapCommand::Discover { filter, .. } => {
                let matched: Vec<&MapPlace> = match &filter {
                    PlaceFilter::Id(id) => vec![ctx.book.place(id).ok_or_else(|| MapError::UnknownPlace(id.clone()))?],
                    PlaceFilter::NamePrefix(prefix) => ctx.book.with_name_prefix(prefix).collect(),
                    PlaceFilter::Layer(layer) => ctx.book.places().iter().filter(|p| p.layer == *layer).collect(),
                    PlaceFilter::All => ctx.book.places().iter().collect(),
                };
                for t in self.targets(player, ctx.params) {
                    let pm = self.players.get_mut(&t).expect("target exists");
                    for place in &matched {
                        discover(pm, t, ctx.book, place, DiscoverCause::Script, &mut out);
                    }
                }
            }
        }
        Ok(MapOutcome { discovered: out, pin })
    }
}
