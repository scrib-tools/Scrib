//! Morrowind's names in the AI debug labels (slice AIL-1, `superfargoth/docs/specs/ai-debug.md`
//! §3): the [`LabelNames`] hook `sf_ai_bevy` calls for every label line.
//!
//! - **Place:** the nearest smart-object slot within `mw.ai.labels.place_near_m` of the place
//!   (`seat`, `bed`, `door`, `counter`, ...: the slot's kind, [`slot_word`]), else the interior's
//!   name (its worldspace is its cell name), else `exterior <x>,<y>` (the grid square; the
//!   region's cell name lives in the dialogue lane's record tables, not reachable from here).
//! - **Origin:** the record id without the game's `mw.` prefix (a schedule pattern `mw.shop` ->
//!   `shop`), else as is (a script's or quest's id).
//! - **Object:** the slot word of the placement's first indexed slot (a lamp of the round:
//!   `lamp`), else the framework's hex.
//! - **Activity:** a walker holding a slot says what its body does there ([`activity_text`]:
//!   `going to seat`, `sitting on seat`, `lying in bed`, ...); a move performed by a stand-in adds `stand-in <move>` (the
//!   activity's words: `stand-in take drink`; `sf_people_bevy::stand_in`).

use bevy_app::App;
use bevy_ecs::prelude::*;
use sf_ai::slot_use::SlotPhase;
use sf_ai_bevy::{AiLabelNames, DefaultLabelNames, LabelNames};
use sf_interaction_bevy::sf_interaction::life::LifeTable;
use sf_interaction_bevy::{InteractionIndex, ObjectUseData};
use sf_interaction_bevy::sf_interaction::{IndexedSlot, KindTag, SlotRef, SlotUser, TagFilter, TagId};
use sf_records::RecordId;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, Unit, def};
use sf_tunables_bevy::TunablesAppExt;
use sf_world::{Location, PlacementId};

use sf_people_bevy::activity::WalkerActivity;
use sf_people_bevy::slot_use::{WalkerSlotUse, npc_tags};
use sf_people_bevy::stand_in::StandIn;

/// The prefix of the game's own record ids (schedule patterns `mw.shop`), dropped in labels.
const GAME_PREFIX: &str = "mw.";

/// `mw.ai.labels.place_near_m`: [`MwLabelSettings::place_near_m`].
pub const LABELS_PLACE_NEAR_M: Def<f32> = def!(float "mw.ai.labels.place_near_m" = 3.0)
    .range(0.5, 20.0)
    .unit(Unit::Meters)
    .help("AI debug labels name a place by the nearest seat, bed or door within this distance")
    .source(Source::Guess)
    .scope(Scope::Dev)
    .net(Net::Presentation)
    .lifetime(Lifetime::Live);

/// This module's tunables (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&LABELS_PLACE_NEAR_M];

/// Live settings of the Morrowind label names.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct MwLabelSettings {
    pub place_near_m: f32,
}

impl Default for MwLabelSettings {
    fn default() -> Self {
        Self { place_near_m: LABELS_PLACE_NEAR_M.default_value() }
    }
}

/// The word for a slot: its kind, a pose by its pose family's base record (`seat`, `bed`: the record's id), else
/// `pose`.
#[must_use]
pub fn slot_word(slot: &IndexedSlot<Entity>, life: Option<&LifeTable>) -> String {
    let word = match slot.kind {
        KindTag::Pose { family } => {
            let named = life.and_then(|l| l.bases.keys().find(|id| TagId::of(id.as_str()) == family));
            return named.map_or_else(|| "pose".to_owned(), |id| id.as_str().to_owned());
        }
        KindTag::Surface { .. } => "counter",
        KindTag::Door => "door",
        KindTag::Lever => "lever",
        KindTag::Ladder => "ladder",
        KindTag::Workstation => "workstation",
        KindTag::Light => "lamp",
    };
    word.to_owned()
}

/// The loaded bases, for [`slot_word`].
fn life(world: &World) -> Option<&LifeTable> {
    world.get_resource::<ObjectUseData>().map(|d| &**d.life())
}

/// What a walker's body does in phase `phase` of its slot use at a slot called `word`; `None`
/// while it still seeks one (the directive's line says it).
#[must_use]
pub fn activity_text<S>(phase: &SlotPhase<S>, word: &str) -> Option<String> {
    let doing = match phase {
        SlotPhase::Seeking { .. } | SlotPhase::Done => return None,
        SlotPhase::Claiming { .. } => "claiming",
        SlotPhase::Queued { .. } => "waiting for",
        SlotPhase::Approaching(_) => "going to",
        SlotPhase::Entering(_) => "getting onto",
        SlotPhase::Using(_) => match word {
            "bed" => return Some("lying in bed".into()),
            "seat" => "sitting on",
            _ => "using",
        },
        SlotPhase::Exiting { .. } => "leaving",
    };
    Some(format!("{doing} {word}"))
}

fn phase_slot(phase: &SlotPhase<SlotRef>) -> Option<SlotRef> {
    match *phase {
        SlotPhase::Claiming { slot, .. }
        | SlotPhase::Queued { slot, .. }
        | SlotPhase::Exiting { slot, .. }
        | SlotPhase::Approaching(slot)
        | SlotPhase::Entering(slot)
        | SlotPhase::Using(slot) => Some(slot),
        SlotPhase::Seeking { .. } | SlotPhase::Done => None,
    }
}

/// The exterior grid square of an engine position (metres; Morrowind's `y` is the engine's `-z`).
#[allow(clippy::cast_possible_truncation)] // a Morrowind grid square
fn grid_of(at: &Location) -> (i32, i32) {
    let p = at.pos.to_f64() / mw_world::convert::UNIT_METERS_F64;
    mw_world::convert::grid_of([p.x as f32, -p.z as f32, 0.0])
}

/// Morrowind's [`LabelNames`] (module docs).
#[derive(Clone, Copy, Debug, Default)]
pub struct MwLabelNames;

impl LabelNames for MwLabelNames {
    fn place(&self, world: &World, at: &Location) -> String {
        let near = world.get_resource::<MwLabelSettings>().copied().unwrap_or_default().place_near_m;
        if let Some(index) = world.get_resource::<InteractionIndex>() {
            let tags: Vec<TagId> = npc_tags().collect();
            let user = SlotUser { tags: &tags, need: None };
            // Score = falloff only (no need): the nearest slot first.
            let nearest = index
                .0
                .find_slots(at.pos.to_f64().as_vec3(), near, &TagFilter::default(), user, |d| 1.0 / (1.0 + d))
                .next()
                .and_then(|(slot, _)| index.0.get(slot));
            if let Some(slot) = nearest {
                return slot_word(slot, life(world));
            }
        }
        if at.worldspace == mw_world::ids::exterior() {
            let (x, y) = grid_of(at);
            format!("exterior {x},{y}")
        } else {
            at.worldspace.to_string()
        }
    }

    fn origin(&self, _world: &World, id: &RecordId) -> String {
        let s = id.as_str();
        s.strip_prefix(GAME_PREFIX).unwrap_or(s).to_owned()
    }

    fn object(&self, world: &World, id: PlacementId) -> String {
        world
            .get_resource::<InteractionIndex>()
            .and_then(|index| index.0.get(SlotRef { placement: id, slot: 0 }))
            .map_or_else(|| DefaultLabelNames.object(world, id), |slot| slot_word(slot, life(world)))
    }

    fn activity(&self, world: &World, entity: Entity) -> Option<String> {
        let slot = || {
            let phase = world.get::<WalkerSlotUse>(entity)?.phase();
            let held = phase_slot(&phase)?;
            let noun = world.get_resource::<InteractionIndex>().and_then(|i| i.0.get(held)).map_or_else(|| "slot".to_owned(), |s| slot_word(s, life(world)));
            activity_text(&phase, &noun)
        };
        // A base held, and a move performed, by a stand-in (dev text): their names.
        let base = world.get::<WalkerSlotUse>(entity).and_then(WalkerSlotUse::stand_in);
        let base = base.or_else(|| world.get::<WalkerActivity>(entity).and_then(WalkerActivity::stand_in)).map(|b| format!("stand-in base {}", b.as_str()));
        let stand_in = world.get::<StandIn>(entity).map(|s| format!("stand-in {}", s.label));
        let stand_in = stand_in.or_else(|| Some(format!("stand-in {}", world.get::<WalkerActivity>(entity)?.stand_in_clip()?)));
        let stand_in = base.into_iter().chain(stand_in).reduce(|a, b| format!("{a}, {b}"));
        match (slot(), stand_in) {
            (Some(a), Some(b)) => Some(format!("{a}, {b}")),
            (a, b) => a.or(b),
        }
    }
}

/// Installs [`MwLabelNames`] and binds `mw.ai.labels.place_near_m`.
pub(crate) fn add(app: &mut App) {
    app.insert_resource(AiLabelNames(Box::new(MwLabelNames))).init_resource::<MwLabelSettings>();
    let _near = app.add_tunable(&LABELS_PLACE_NEAR_M).bind_resource(|s: &mut MwLabelSettings, v| s.place_near_m = v);
}


#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
