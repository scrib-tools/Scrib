//! Which of Morrowind's places are of which kind (LF-3; superfargoth ai-schedules.md "Doing something at a place"): the areas
//! a `Do` window looks for something to do in, from rules that are records ([`PLACE_RULE_KIND`], the builtin mod's in
//! `bevyrrowind/base/records/places.ron`). What a kind of place offers is the framework's `sf.ai.place`.
//!
//! - **Interiors** ([`PlaceAt::Interior`]): the first rule by [`PlaceRule::order`] (ties by id) that fits the cell gives the whole
//!   cell its kind. It fits by who is placed in it, by the furniture it holds and by whether it belongs to a town (its name up
//!   to the first comma is a named exterior cell's, [`town_of`]).
//! - **Streets** ([`PlaceAt::Around`]): the exterior of a town around the posts of the NPCs a rule picks, each by the first
//!   rule that picks it. Posts within the rule's `reach_m` of an area's middle share it, so neighbours share its room.
//!
//! [`areas`] answers over the records once at load, in a fixed order: the same records, the same areas.

use std::collections::{BTreeMap, BTreeSet};

use mw_interaction::Kind;
use mw_world::convert::world_pos;
use mw_world::ids::{placement_id, worldspace_of};
use serde::{Deserialize, Serialize};
use sf_ai::place::Area;
use sf_records::{RecordDb, RecordError, RecordId, SourceId};
use sf_world::{Location, PlacementId};
use tes3::esp::{Cell, Npc, Reference};

use crate::schedules::{Who, furniture_kinds, town_of};

/// `sf_records` kind of [`PlaceRule`].
pub const PLACE_RULE_KIND: &str = "mw.ai.place_rule";

/// A rule giving places a kind (`mw.ai.place_rule`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceRule {
    /// The `sf.ai.place` record.
    pub place: RecordId,
    pub at: PlaceAt,
    /// Lower first; ties by the rule's id.
    pub order: i32,
}

/// Which places a rule is about (module docs).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum PlaceAt {
    Interior {
        /// Somebody placed in it is one of these (left out: whoever is).
        #[serde(default)]
        who: Option<Who>,
        /// At least one piece of furniture of each of these kinds (`seat`, `table`, `counter`, `bed`, `shelf`).
        #[serde(default)]
        holds: Vec<String>,
        /// It belongs to a town.
        #[serde(default)]
        town: bool,
    },
    Around { who: Who, reach_m: f32 },
}

pub(crate) fn register_kind(db: &mut RecordDb) -> Result<(), RecordError> {
    db.register_serde::<PlaceRule>(PLACE_RULE_KIND)
}

/// The references of `cell` that are there.
fn placed(cell: &Cell) -> impl Iterator<Item = (&(u32, u32), &Reference)> {
    cell.references.iter().filter(|(_, r)| r.deleted != Some(true))
}

/// The middle of everything placed in `cell`, and how far it reaches from there, m.
fn extent(cell: &Cell) -> Option<(Location, f32)> {
    let mut at = placed(cell).map(|(_, r)| r.translation);
    let first = at.next()?;
    let (min, max) = at.fold((first, first), |(min, max), p| {
        (std::array::from_fn(|i| f32::min(min[i], p[i])), std::array::from_fn(|i| f32::max(max[i], p[i])))
    });
    let middle = world_pos(std::array::from_fn(|i| f32::midpoint(min[i], max[i])));
    let reach = world_pos(max).delta_f32(middle).length();
    Some((Location::new(worldspace_of(cell), middle), reach))
}

/// The areas the rules of `db` name (module docs), by id, and the rules left out with why.
#[must_use]
pub fn areas(db: &RecordDb) -> (Vec<Area>, Vec<(RecordId, String)>) {
    let mut rules: Vec<(&RecordId, &PlaceRule)> = db.iter::<PlaceRule>().collect();
    rules.sort_by(|(a_id, a), (b_id, b)| a.order.cmp(&b.order).then_with(|| a_id.cmp(b_id)));
    let mut bad = Vec::new();
    rules.retain(|(id, rule)| {
        let why = match &rule.at {
            PlaceAt::Interior { holds, .. } => {
                holds.iter().find(|h| !Kind::ALL.iter().any(|k| k.key() == *h)).map(|h| format!("no furniture is a {h:?}"))
            }
            PlaceAt::Around { reach_m, .. } => (!(*reach_m > 0.0 && reach_m.is_finite())).then(|| format!("it reaches {reach_m} m")),
        };
        let why = why.or_else(|| db.get::<sf_ai::place::PlaceKindData>(&rule.place).is_none().then(|| format!("no place {}", rule.place)));
        bad.extend(why.clone().map(|w| ((*id).clone(), w)));
        why.is_none()
    });
    if rules.is_empty() {
        return (Vec::new(), bad);
    }
    let furniture = furniture_kinds(db);
    let towns: BTreeSet<String> =
        db.iter::<Cell>().map(|(_, c)| c).filter(|c| !c.is_interior() && !town_of(c).is_empty()).map(|c| town_of(c).to_ascii_lowercase()).collect();
    let mut out: Vec<Area> = Vec::new();
    // The posts of each street rule, in placement order.
    let mut posts: BTreeMap<(usize, PlacementId), (String, Location)> = BTreeMap::new();
    for (_, cell) in db.iter::<Cell>() {
        let town = town_of(cell).to_ascii_lowercase();
        let npcs = || placed(cell).filter_map(|(key, r)| Some((key, r, db.get::<Npc>(&RecordId::new(&r.id))?)));
        if !cell.is_interior() {
            if !towns.contains(&town) {
                continue;
            }
            for (&(source, index), reference, npc) in npcs() {
                let picks = |(_, rule): &(&RecordId, &PlaceRule)| matches!(&rule.at, PlaceAt::Around { who, .. } if who.picks(npc, cell));
                if let Some(rule) = rules.iter().position(picks) {
                    let id = placement_id(&db.source(SourceId(source)).name, index);
                    posts.insert((rule, id), (town.clone(), Location::new(worldspace_of(cell), world_pos(reference.translation))));
                }
            }
            continue;
        }
        let holds_one = |kind: &String| placed(cell).any(|(_, r)| furniture.get(&r.id.to_ascii_lowercase()).is_some_and(|k| k.key() == *kind));
        let rule = rules.iter().find(|(_, rule)| match &rule.at {
            PlaceAt::Interior { who, holds, town: in_town } => {
                (!in_town || towns.contains(&town))
                    && who.as_ref().is_none_or(|w| npcs().any(|(_, _, npc)| w.picks(npc, cell)))
                    && holds.iter().all(holds_one)
            }
            PlaceAt::Around { .. } => false,
        });
        if let Some(((_, rule), (at, reach_m))) = rule.zip(extent(cell)) {
            out.push(Area { id: RecordId::new(&format!("mw.place/{}", cell.name.trim())), kind: rule.place.clone(), at, reach_m });
        }
    }
    let streets = out.len();
    for ((rule, post), (town, at)) in posts {
        let rule = rules[rule].1;
        let PlaceAt::Around { reach_m, .. } = rule.at else { continue };
        let near = |a: &Area| a.kind == rule.place && a.at.worldspace == at.worldspace && a.at.pos.delta_f32(at.pos).length() <= reach_m;
        if !out[streets..].iter().any(near) {
            out.push(Area { id: RecordId::new(&format!("mw.place/{town}/{:032x}", post.0)), kind: rule.place.clone(), at, reach_m });
        }
    }
    (out, bad)
}
