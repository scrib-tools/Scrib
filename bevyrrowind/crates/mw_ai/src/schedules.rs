//! `MA8a`: vanilla NPCs' day patterns as records (`docs/specs/ai-adapter.md` "Schedules for vanilla NPCs").
//!
//! - The patterns are framework `sf.ai.schedule` records ([`sf_ai::ScheduleDef`]) in the builtin mod
//!   (`mw_mods/data/records/schedules.ron`); their places are the anchors [`ANCHOR_POST`] and [`ANCHOR_BED`],
//!   resolved per NPC by the adapter (`MA8b`).
//! - Who gets which pattern is a Morrowind record kind, [`SCHEDULE_RULE_KIND`] ([`ScheduleRule`]): the first
//!   rule by [`ScheduleRule::order`] (ties by id) whose [`Who`] matches the NPC and whose anchors resolve.
//!   [`ordered_rules`] lists them in that order. Any mod may add, patch or delete rules and patterns.
//! - `MA8b`: [`ScheduleIndex::build`] resolves every placed NPC once at load, [`MorrowindSchedules`] answers the
//!   framework's [`ScheduleRules`] from it. Anchors: [`ANCHOR_POST`] = the placement (a `Stay` there takes the
//!   record wander distance, capped by the window's radius, so a day wanders as vanilla); [`ANCHOR_BED`] = the
//!   lowest placement of a bed (`mw_interaction::classify` gives [`Kind::Bed`]) whose owner is the NPC, in the
//!   NPC's own cell or an interior of its town ([`town_of`]). Vetoed first: [`quest_veto`] (essential, scripted,
//!   guard, travel). An NPC with no rule whose anchors resolve keeps its vanilla packages (no owned bed: nobody
//!   is sent to sleep on a floor).

use std::collections::{BTreeMap, HashMap, HashSet};

use mw_interaction::{Kind, classify};
use mw_world::convert::world_pos;
use mw_world::ids::{placement_id, worldspace_of};
use serde::{Deserialize, Serialize};
use sf_ai::{ActorKey, PlaceRef, ResolvedSchedule, ScheduleDef, ScheduleRules, WindowAct};
use sf_calendar::CalendarView;
use sf_records::{RecordDb, RecordError, RecordId, SourceId};
use sf_world::{Location, PlacementId, WorldspaceId};
use tes3::esp::{Activator, Cell, Container, Npc, Static};

use crate::ambient::{NoShelter, quest_veto};
use crate::wander::Wander;

/// `sf_records` kind of [`ScheduleRule`].
pub const SCHEDULE_RULE_KIND: &str = "mw.ai.schedule_rule";

/// Anchor: the NPC's own placement (cell, position).
pub const ANCHOR_POST: &str = "post";
/// Anchor: a bed the NPC owns, in its own cell or an interior of its town.
pub const ANCHOR_BED: &str = "bed";

/// Which NPCs a rule picks.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Who {
    /// Barter or any service flag but travel.
    Serves,
    /// The NPC's class record id (ASCII case-insensitive, as record ids compare).
    Class(String),
    /// Placed in an exterior cell with a wander package that has a distance.
    Wanderer,
}

/// A rule giving a schedule to the NPCs it picks (`mw.ai.schedule_rule`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduleRule {
    /// The `sf.ai.schedule` record.
    pub schedule: RecordId,
    pub who: Who,
    /// Lower first; ties by the rule's id.
    pub order: i32,
}

/// Registers [`SCHEDULE_RULE_KIND`] and the framework's `sf.ai.schedule` it points at. Call once before loading
/// mods (registering again is a no-op).
///
/// # Errors
/// A kind already registered with another type.
pub fn register_schedule_kinds(db: &mut RecordDb) -> Result<(), RecordError> {
    sf_ai::register_schedule_kinds(db)?;
    db.register_serde::<ScheduleRule>(SCHEDULE_RULE_KIND)
}

/// The rules in the order they are tried: [`ScheduleRule::order`], then id.
#[must_use]
pub fn ordered_rules(db: &RecordDb) -> Vec<(&RecordId, &ScheduleRule)> {
    let mut rules: Vec<_> = db.iter::<ScheduleRule>().collect();
    rules.sort_by(|(a_id, a), (b_id, b)| a.order.cmp(&b.order).then_with(|| a_id.cmp(b_id)));
    rules
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// The town a cell belongs to: an interior's name up to its first comma (`"Balmora, Council Club"` ->
/// `"Balmora"`), an exterior cell's name; `""`: none (wilderness).
#[must_use]
pub fn town_of(cell: &Cell) -> &str {
    if cell.is_interior() { cell.name.split(',').next().unwrap_or_default().trim() } else { cell.name.trim() }
}

impl Who {
    fn picks(&self, npc: &Npc, cell: &Cell) -> bool {
        match self {
            Self::Serves => !npc.ai_data.services.is_empty(),
            Self::Class(class) => same(&npc.class, class),
            Self::Wanderer => !cell.is_interior() && Wander::of_npc(npc).is_some_and(|w| w.distance > 0.0),
        }
    }
}

/// An owned bed placement.
struct Bed {
    placement: PlacementId,
    cell: RecordId,
    /// The town the bed's interior belongs to (`""`: an exterior bed, or no town).
    town: String,
    at: Location,
}

/// Every placed NPC's schedule under the rules, resolved once at load (module docs).
#[derive(Clone, Debug, Default)]
pub struct ScheduleIndex {
    /// By actor key (the NPC's placement id).
    pub schedules: BTreeMap<ActorKey, ResolvedSchedule>,
    /// Placed NPCs [`quest_veto`] kept on their vanilla packages, by reason.
    pub vetoed: BTreeMap<NoShelter, usize>,
    /// Placed NPCs some rule picked but whose anchors resolved for none (no owned bed).
    pub unanchored: usize,
    /// Rules left out: their schedule is missing or fails its calendar checks.
    pub bad_rules: Vec<(RecordId, String)>,
}

impl ScheduleIndex {
    /// Over every cell's references (deleted ones skipped), rules by [`ordered_rules`].
    #[must_use]
    pub fn build(db: &RecordDb, cal: &CalendarView) -> Self {
        let mut out = Self::default();
        let rules = out.valid_rules(db, cal);
        let beds = owned_beds(db);
        for (cell_id, cell) in db.iter::<Cell>() {
            let town = town_of(cell);
            for (&(source, refr_index), reference) in &cell.references {
                if reference.deleted == Some(true) {
                    continue;
                }
                let Some(npc) = db.get::<Npc>(&RecordId::new(&reference.id)) else { continue };
                if let Some(why) = quest_veto(npc) {
                    *out.vetoed.entry(why).or_default() += 1;
                    continue;
                }
                let post = Location::new(worldspace_of(cell), world_pos(reference.translation));
                let bed = beds
                    .get(&npc.id.to_ascii_lowercase())
                    .into_iter()
                    .flatten()
                    .filter(|b| b.cell == *cell_id || (!town.is_empty() && same(&b.town, town)))
                    .min_by_key(|b| b.placement);
                let place = |p: &PlaceRef| match p {
                    PlaceRef::Anchor(a) if same(a, ANCHOR_POST) => Some(post.clone()),
                    PlaceRef::Anchor(a) if same(a, ANCHOR_BED) => bed.map(|b| b.at.clone()),
                    PlaceRef::Anchor(_) => None,
                    PlaceRef::At(at) => Some(at.clone()),
                };
                let mut candidates = rules.iter().filter(|(rule, _)| rule.who.picks(npc, cell)).peekable();
                let picked = candidates.peek().is_some();
                let found = candidates.find_map(|(rule, def)| {
                    let sched = sf_ai::schedule::resolve(rule.schedule.clone(), def, cal, place).ok().flatten()?;
                    Some(with_post_radius(sched, def, Wander::of_npc(npc).map_or(0.0, |w| w.distance)))
                });
                match found {
                    Some(sched) => {
                        let file = &db.source(SourceId(source)).name;
                        out.schedules.insert(ActorKey(placement_id(file, refr_index).0), sched);
                    }
                    None => out.unanchored += usize::from(picked),
                }
            }
        }
        out
    }

    /// The rules in order whose schedule exists and passes its calendar checks; the others go to
    /// [`Self::bad_rules`].
    fn valid_rules<'a>(&mut self, db: &'a RecordDb, cal: &CalendarView) -> Vec<(&'a ScheduleRule, &'a ScheduleDef)> {
        let mut rules = Vec::new();
        for (id, rule) in ordered_rules(db) {
            let Some(def) = db.get::<ScheduleDef>(&rule.schedule) else {
                self.bad_rules.push((id.clone(), format!("no schedule {}", rule.schedule)));
                continue;
            };
            // The calendar checks come before the places: any place passes.
            let anywhere = |_: &PlaceRef| Some(Location::new(WorldspaceId::new(""), sf_coords::WorldPos::default()));
            match sf_ai::schedule::resolve(rule.schedule.clone(), def, cal, anywhere) {
                Ok(_) => rules.push((rule, def)),
                Err(e) => self.bad_rules.push((id.clone(), e.to_string())),
            }
        }
        rules
    }
}

/// A `Stay` at [`ANCHOR_POST`] keeps the record wander distance, capped by the window's radius.
fn with_post_radius(mut sched: ResolvedSchedule, def: &ScheduleDef, wander_m: f32) -> ResolvedSchedule {
    for (window, w) in sched.windows.iter_mut().zip(&def.windows) {
        if let (PlaceRef::Anchor(a), WindowAct::Stay { radius_m }) = (&w.place, &mut window.act)
            && same(a, ANCHOR_POST)
        {
            *radius_m = radius_m.min(wander_m);
        }
    }
    sched
}

/// Bed placements with an owner, by the owner's lowercase id.
fn owned_beds(db: &RecordDb) -> HashMap<String, Vec<Bed>> {
    let mut bed_ids = HashSet::new();
    let mut add = |id: &RecordId, mesh: &str| {
        if classify(id.as_str(), mw_world::model_path(mesh).as_deref()) == Some(Kind::Bed) {
            bed_ids.insert(id.as_str().to_ascii_lowercase());
        }
    };
    for (id, r) in db.iter::<Static>() {
        add(id, &r.mesh);
    }
    for (id, r) in db.iter::<Activator>() {
        add(id, &r.mesh);
    }
    for (id, r) in db.iter::<Container>() {
        add(id, &r.mesh);
    }
    let mut beds: HashMap<String, Vec<Bed>> = HashMap::new();
    for (cell_id, cell) in db.iter::<Cell>() {
        let town = if cell.is_interior() { town_of(cell) } else { "" };
        for (&(source, refr_index), reference) in &cell.references {
            let Some(owner) = reference.owner.as_deref().map(str::trim).filter(|o| !o.is_empty()) else { continue };
            if reference.deleted == Some(true) || !bed_ids.contains(&reference.id.to_ascii_lowercase()) {
                continue;
            }
            beds.entry(owner.to_ascii_lowercase()).or_default().push(Bed {
                placement: placement_id(&db.source(SourceId(source)).name, refr_index),
                cell: cell_id.clone(),
                town: town.to_owned(),
                at: Location::new(worldspace_of(cell), world_pos(reference.translation)),
            });
        }
    }
    beds
}

/// Morrowind's Modern [`ScheduleRules`]: the [`ScheduleIndex`]'s answers.
#[derive(Clone, Debug, Default)]
pub struct MorrowindSchedules {
    pub index: ScheduleIndex,
}

impl MorrowindSchedules {
    #[must_use]
    pub fn new(index: ScheduleIndex) -> Self {
        Self { index }
    }
}

impl ScheduleRules for MorrowindSchedules {
    fn schedule_of(&self, actor: ActorKey) -> Option<&ResolvedSchedule> {
        self.index.schedules.get(&actor)
    }
}
