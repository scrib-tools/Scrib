//! Morrowind's free-time rules (`superfargoth/docs/specs/ai-freetime.md` sections 3-4, slice
//! `AI27d`): who goes for cover in a storm, which interiors are public, and the
//! [`AmbientRules`] the game installs in Modern.
//!
//! Not vanilla: Morrowind's NPCs never react to the weather (`OpenMW` only plays an idle in
//! storms, ai-freetime.md "Industry comparison"). The rules follow the "Go Home" mods' reading of
//! the records:
//! - **Who shelters** ([`shelter_veto`]): NPCs (creatures are never asked) whose first record
//!   package is a wander with a distance (`AI_W` > 0: they walk the streets), minus essential
//!   NPCs, NPCs with an attached script (ai-adapter.md "Quest safety": scripts address them;
//!   [`HARMLESS_SCRIPTS`] only flag dialogue), guards (class [`GUARD_CLASS`]) and travel-service
//!   NPCs (any travel destination). The rest of the quest-safety list (NPCs addressed by position
//!   in a script, own-cell dialogue filters) is the schedule validator's (`MA8`), and joins this
//!   veto when it lands. Followers and fighters are runtime states: their script directives
//!   outrank the shelter pair, so they are never pulled away.
//! - **Public interiors** ([`is_public_occupant`]): an interior with a publican (class
//!   [`PUBLICAN_CLASS`]) or a temple or guild NPC ([`PUBLIC_FACTIONS`]) who offers a service
//!   ([`PUBLIC_SERVICES`]): taverns, temples, guild halls. Locked doors are the host's (the
//!   worldspace graph closes refused doors, `AI12c`).
//! - **Night**: the caller's [`NightEdges`], from the held torches' `exterior_dark` (19-6 in
//!   vanilla), so torches and lamps light at the same hour.

use std::collections::{BTreeMap, BTreeSet};

use sf_ai::{ActorKey, AmbientRules, NightEdges};
use sf_records::{RecordDb, RecordId, SourceId};
use sf_world::{PlacementId, WorldspaceId};
use tes3::esp::{Cell, Npc, NpcFlags, ServiceFlags};

use crate::wander::Wander;

/// The guards' class (vanilla: town, house and faction guards alike).
pub const GUARD_CLASS: &str = "Guard";

/// The tavern keepers' class.
pub const PUBLICAN_CLASS: &str = "Publican";

/// Factions whose service NPCs make an interior public: temples and guild halls.
pub const PUBLIC_FACTIONS: &[&str] = &["Temple", "Imperial Cult", "Mages Guild", "Fighters Guild"];

/// Services that make a faction NPC's interior public (spells, training, spellmaking,
/// enchanting, repairs: what a visitor walks in for).
pub const PUBLIC_SERVICES: ServiceFlags = ServiceFlags::OFFERS_SPELLS
    .union(ServiceFlags::OFFERS_TRAINING)
    .union(ServiceFlags::OFFERS_SPELLMAKING)
    .union(ServiceFlags::OFFERS_ENCHANTING)
    .union(ServiceFlags::OFFERS_REPAIRS);

/// Attached scripts that only set dialogue flags (`NoLore`: the NPC knows no lore topics) and
/// address nobody: they do not bar an NPC from sheltering.
pub const HARMLESS_SCRIPTS: &[&str] = &["nolore"];

/// Why an NPC keeps its routine in a storm ([`shelter_veto`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NoShelter {
    /// No wander with a distance: it stands at its post.
    NoWander,
    /// Essential to the main quest.
    Essential,
    /// A script is attached (quest safety).
    Scripted,
    /// A guard keeps its post.
    Guard,
    /// A caravaner, boatman or guild guide keeps its stand.
    TravelService,
}

fn same(a: &str, b: &str) -> bool {
    a.eq_ignore_ascii_case(b)
}

/// Why `npc` never goes for cover, `None`: it shelters (module docs). Checked in this order: the
/// wander test, then [`quest_veto`].
pub fn shelter_veto(npc: &Npc) -> Option<NoShelter> {
    if !Wander::of_npc(npc).is_some_and(|w| w.distance > 0.0) {
        return Some(NoShelter::NoWander);
    }
    quest_veto(npc)
}

/// The quest-safety part of [`shelter_veto`] (no wander test): essential, scripted, guard, travel
/// service, in that order. The schedules' validator (`MA8`) uses it as is.
pub fn quest_veto(npc: &Npc) -> Option<NoShelter> {
    if npc.npc_flags.contains(NpcFlags::ESSENTIAL) {
        return Some(NoShelter::Essential);
    }
    let script = npc.script.trim();
    if !script.is_empty() && !HARMLESS_SCRIPTS.iter().any(|h| same(h, script)) {
        return Some(NoShelter::Scripted);
    }
    if same(&npc.class, GUARD_CLASS) {
        return Some(NoShelter::Guard);
    }
    if !npc.travel_destinations.is_empty() {
        return Some(NoShelter::TravelService);
    }
    None
}

/// Whether `npc` makes the interior it stands in public (module docs).
pub fn is_public_occupant(npc: &Npc) -> bool {
    same(&npc.class, PUBLICAN_CLASS)
        || (PUBLIC_FACTIONS.iter().any(|f| same(f, &npc.faction)) && npc.ai_data.services.intersects(PUBLIC_SERVICES))
}

/// The record content's free-time facts, built once at load.
#[derive(Clone, Debug, Default)]
pub struct AmbientIndex {
    /// Every placed NPC that shelters, by its actor key (its placement id).
    pub shelterers: BTreeSet<ActorKey>,
    /// How many placed NPCs each veto kept out (the report).
    pub vetoed: BTreeMap<NoShelter, usize>,
    /// The public interiors, by worldspace.
    pub public: BTreeSet<WorldspaceId>,
}

impl AmbientIndex {
    /// Over every cell's references (deleted ones skipped): shelterers by actor key, public
    /// interiors by their occupants.
    pub fn build(db: &RecordDb) -> Self {
        let mut out = Self::default();
        for (_, cell) in db.iter::<Cell>() {
            let mut public = false;
            for (&(source, refr_index), reference) in &cell.references {
                if reference.deleted == Some(true) {
                    continue;
                }
                let Some(npc) = db.get::<Npc>(&RecordId::new(&reference.id)) else { continue };
                public |= cell.is_interior() && is_public_occupant(npc);
                match shelter_veto(npc) {
                    None => {
                        let file = &db.source(SourceId(source)).name;
                        out.shelterers.insert(ActorKey(mw_world::ids::placement_id(file, refr_index).0));
                    }
                    Some(why) => *out.vetoed.entry(why).or_default() += 1,
                }
            }
            if public {
                out.public.insert(mw_world::ids::interior(&cell.name));
            }
        }
        out
    }
}

/// Morrowind's Modern [`AmbientRules`]: the index's shelterers, the lamplighters' rounds
/// (`AI27f` data), the torches' night.
#[derive(Clone, Debug)]
pub struct MorrowindAmbientRules {
    night: NightEdges,
    shelterers: BTreeSet<ActorKey>,
    rounds: BTreeMap<ActorKey, Vec<PlacementId>>,
    dark_by_day: bool,
}

impl MorrowindAmbientRules {
    /// Rules over `shelterers` (usually [`AmbientIndex::shelterers`]) with no lamp rounds.
    pub fn new(night: NightEdges, shelterers: BTreeSet<ActorKey>) -> Self {
        Self { night, shelterers, rounds: BTreeMap::new(), dark_by_day: false }
    }

    /// Street lamps dark by day (`AI27g`, the game's `mw.rules.ai.lamps_dark_by_day`): the
    /// lamplighters also walk a dawn round that puts their lit lamps out.
    #[must_use]
    pub fn with_dark_by_day(mut self, dark_by_day: bool) -> Self {
        self.dark_by_day = dark_by_day;
        self
    }

    /// `lamplighter` walks `lamps` at dusk.
    #[must_use]
    pub fn with_round(mut self, lamplighter: ActorKey, lamps: Vec<PlacementId>) -> Self {
        self.rounds.insert(lamplighter, lamps);
        self
    }
}

impl AmbientRules for MorrowindAmbientRules {
    fn night(&self) -> NightEdges {
        self.night
    }

    fn shelters(&self, actor: ActorKey) -> bool {
        self.shelterers.contains(&actor)
    }

    fn lamp_round(&self, actor: ActorKey) -> &[PlacementId] {
        self.rounds.get(&actor).map_or(&[], Vec::as_slice)
    }

    fn lamps_dark_by_day(&self) -> bool {
        self.dark_by_day
    }
}
