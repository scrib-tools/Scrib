//! Nearest tagged place (travel.md "Teleport anchors and gates"; `OpenMW` `worldimp.cpp` 3191-3245: from an
//! interior, the interior's own markers win, else the search walks door links breadth-first to the first
//! exterior). The places and the door graph come in through [`PlaceWorld`]; tags and the metric are data.

use std::collections::HashSet;

use sf_records::RecordId;
use sf_world::{Location, WorldspaceId};

use crate::model::Pose;

/// A place that carries tags.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub id: RecordId,
    /// Opaque, adapter data (a shrine marker, a guild hall...).
    pub tags: Vec<RecordId>,
    pub pose: Pose,
}

/// How "nearest" is measured in an exterior.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlaceMetric {
    /// Straight 2D distance.
    Euclid2d,
    /// Chebyshev distance over grid cells of `cell_m` metres, then Euclid.
    CellRing { cell_m: f32 },
}

/// The world as the search sees it (the adapter's, via the world graph).
pub trait PlaceWorld {
    fn is_interior(&self, worldspace: &WorldspaceId) -> bool;
    /// Every place of a worldspace.
    fn places(&self, worldspace: &WorldspaceId) -> &[Place];
    /// Where each door of an interior leads (the far side's location), in a stable order.
    fn doors(&self, interior: &WorldspaceId) -> Vec<Location>;
}

type Key = (i64, f64, RecordId);

fn key(metric: PlaceMetric, from: &Location, place: &Place) -> Key {
    let d = from.pos.delta(place.pose.at.pos);
    let euclid = d.x.hypot(d.z);
    let ring = match metric {
        PlaceMetric::Euclid2d => 0,
        PlaceMetric::CellRing { cell_m } => {
            let cell = f64::from(cell_m.max(f32::MIN_POSITIVE));
            let (a, b) = (from.pos.to_f64(), place.pose.at.pos.to_f64());
            #[expect(clippy::cast_possible_truncation, reason = "cell indices of a real world")]
            let c = |v: f64| (v / cell).floor() as i64;
            (c(a.x) - c(b.x)).abs().max((c(a.z) - c(b.z)).abs())
        }
    };
    (ring, euclid, place.id.clone())
}

/// The nearest place of `from`'s worldspace carrying `tag`; ties by id.
fn nearest_in(world: &dyn PlaceWorld, from: &Location, tag: &RecordId, metric: PlaceMetric) -> Option<Pose> {
    world
        .places(&from.worldspace)
        .iter()
        .filter(|p| p.tags.contains(tag))
        .min_by(|a, b| {
            let (ka, kb) = (key(metric, from, a), key(metric, from, b));
            ka.0.cmp(&kb.0).then(ka.1.total_cmp(&kb.1)).then(ka.2.cmp(&kb.2))
        })
        .map(|p| p.pose.clone())
}

/// The nearest place tagged `tag` for someone at `from`; `None` refuses.
///
/// In an exterior: the nearest of that worldspace. In an interior: the interior's own tagged places win
/// (nearest to `from`); else a breadth-first walk over door links, each visited interior's tagged places
/// checked first (nearest to the door it was entered by), until the first exterior is reached, then that
/// exterior's nearest place from where the door leads. At most `max_door_hops` doors are walked.
pub fn nearest_place(
    world: &dyn PlaceWorld,
    from: &Location,
    tag: &RecordId,
    metric: PlaceMetric,
    max_door_hops: u32,
) -> Option<Pose> {
    if !world.is_interior(&from.worldspace) {
        return nearest_in(world, from, tag, metric);
    }
    let mut seen: HashSet<WorldspaceId> = HashSet::from([from.worldspace.clone()]);
    let mut layer = vec![from.clone()];
    for hop in 0..=max_door_hops {
        // Each interior of this layer: its own places first.
        for entry in &layer {
            if let Some(p) = nearest_in(world, entry, tag, metric) {
                return Some(p);
            }
        }
        if hop == max_door_hops {
            break;
        }
        let mut next = Vec::new();
        for entry in &layer {
            for beyond in world.doors(&entry.worldspace) {
                if !world.is_interior(&beyond.worldspace) {
                    // The first exterior: from where the door leads.
                    return nearest_in(world, &beyond, tag, metric);
                }
                if seen.insert(beyond.worldspace.clone()) {
                    next.push(beyond);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        layer = next;
    }
    None
}
