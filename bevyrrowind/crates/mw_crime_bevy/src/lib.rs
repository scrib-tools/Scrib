//! Morrowind's crime host wiring (crime roadmap LW-WIRE; superfargoth `crime.md` "Commands and
//! events", `crime-adapter.md` "Ownership (A1)", "Stolen items (A1)"): [`add`] puts
//! `sf_crime_bevy::CrimeHostPlugin` in the game with Morrowind's rules and keeps its inputs current.
//!
//! - **Object laws.** Every merged CELL ref's owner, lock and trap ([`mw_crime::RefLaw`], sparse:
//!   only refs with one of them) goes into `ObjectLaws` once at load, through the host's own lock
//!   rules (its tunables at that moment). The vanilla install gives ~45k entries (A0 counts), a
//!   one-time `BTreeMap` fill; per-cell filling waits until a world needs it (crime.md "Saves": a
//!   save entry for an object with no base yet waits for it, so either works).
//! - **Rules** ([`mw_rules`]): Morrowind's offence ids (`mw.crime.theft`, ...), the `open` verb and
//!   the primary use as [`VerbClass::Open`], the framework's Modern stolen-goods defaults
//!   (`VetoPolicy::Hot`, cooling from the host tunables), Morrowind's fences (none).
//! - **The view** ([`sync_view`], each frame before the gate and each fixed tick before the host):
//!   the host player (key from `PlayerCharacter`, position from its `ActionBody`, place from
//!   `ActiveWorldspace`, the last exterior position for cooling), the keys it holds, its ranks in
//!   the factions that own something, the lifting globals whose value is nonzero
//!   (`mw_crime::is_lifted`), the evidence chests (`stolen_goods`, never free) and the game day.
//! - **Takes** ([`forward_takes`]): `mw_rpg_bevy`'s `ItemsTaken` becomes the host's `ItemTaken`,
//!   valued per piece from its record (`mw_rpg::trade_item`), Morrowind's gold as currency.
//! - **Barter** ([`publish_vet`]): [`MwStolenVet`], a snapshot of the stolen ledgers and rules, goes
//!   into `Rpg::stolen_vet` whenever a ledger changes; the trade path asks it at Accept.
//! - **Not yet** (fix plan rows): moving confiscated goods back to the victim (`StolenConfiscated`)
//!   and `HeldChanged` after sales and drops (Modern reconcile), NPC keys, actor conditions for
//!   inventories (pickpocket is Stage 4).

use std::collections::BTreeSet;
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_crime::{MwOffence, RefLaw, STOLEN_GOODS, clean, is_gold, merchant_view};
use mw_game_core::player::{PlayerBody, PlayerCharacter};
use mw_rpg::StolenVet;
use mw_rpg_bevy::dialogue::{DialogueSheets, Rpg};
use mw_rpg_bevy::inventory::{ItemsTaken, TakenSource};
use sf_action_bevy::ActionBody;
use sf_coords::WorldPos;
use sf_crime::{Owner, PlaceView, StandardLockRules, VerbClass};
use sf_crime_bevy::{
    CrimeHostPlugin, CrimeHostRules, CrimeHostSettings, CrimeHostSystems, CrimePlayer, CrimeView, HostOffences, ItemTaken,
    ObjectLaws, StolenLedgers, TakenFrom,
};
use sf_ids::PlayerId;
use sf_interaction::VERB_OPEN;
use sf_interaction_bevy::ActivationSystems;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_rpg::service::{DealVeto, TradeLine};
use sf_rpg::ActorKey;
use sf_script_bevy::PLAYER;
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::Cell;

#[cfg(test)]
mod tests;

/// What the view reads of the content, found once at load.
#[derive(Resource, Clone, Debug, Default)]
pub struct MwCrimeContent {
    /// Every lock's key item.
    pub keys: BTreeSet<RecordId>,
    /// Every faction that owns something.
    pub owning_factions: BTreeSet<RecordId>,
    /// Every global that frees an owned ref.
    pub lifting_globals: BTreeSet<RecordId>,
    /// The evidence chests (`stolen_goods` refs).
    pub never_take: BTreeSet<PlacementId>,
}

impl MwCrimeContent {
    #[must_use]
    pub fn new(db: &RecordDb, law: &RefLaw) -> Self {
        let mut out = Self::default();
        for l in law.objects.values() {
            if let Some(key) = l.lock.as_ref().and_then(|k| k.key.clone()) {
                out.keys.insert(key);
            }
            if let Owner::Faction { id, .. } = &l.ownership.owner {
                out.owning_factions.insert(id.clone());
            }
            if let Some(g) = &l.ownership.lifted_by {
                out.lifting_globals.insert(g.clone());
            }
        }
        for (_, cell) in db.iter::<Cell>() {
            for (&(source, refr_index), r) in &cell.references {
                if clean(&r.id) == STOLEN_GOODS {
                    let file = &db.source(SourceId(source)).name;
                    out.never_take.insert(mw_world::ids::placement_id(file, refr_index));
                }
            }
        }
        out
    }
}

/// The record db the take values come from.
#[derive(Resource, Clone)]
pub struct MwCrimeRecords(pub Arc<RecordDb>);

/// The player's last position in the exterior (cooling distance; `None` before the first).
#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct LastExterior(pub Option<WorldPos>);

/// Morrowind's host rules (module docs).
#[must_use]
pub fn mw_rules() -> CrimeHostRules {
    let mut rules = CrimeHostRules {
        offences: HostOffences {
            theft: RecordId::new(MwOffence::Theft.id()),
            trespass: RecordId::new(MwOffence::Trespass.id()),
            vandalism: RecordId::new(MwOffence::Vandalism.id()),
        },
        primary: VerbClass::Open,
        // tunables: const (rule slot: Morrowind content has no fences, crime-adapter.md A1)
        fences: Arc::new(mw_crime::MW_FENCES),
        ..CrimeHostRules::default()
    };
    rules.verbs.insert(VERB_OPEN, VerbClass::Open);
    rules
}

/// Wires the crime host into the game (module docs). After `mw_rpg_bevy::inventory::add` (the take
/// paths) and `dialogue::add` (the `Rpg` host); needs `InteractionPlugin`. No records: nothing.
pub fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    let Some(db) = db else { return };
    if !app.is_plugin_added::<CrimeHostPlugin>() {
        app.add_plugins(CrimeHostPlugin);
    }
    let lock = app.world().resource::<CrimeHostSettings>().lock;
    let law = RefLaw::from_records(&db, &StandardLockRules(lock));
    info!("crime: {} object laws ({:?})", law.objects.len(), law.counts);
    let content = MwCrimeContent::new(&db, &law);
    {
        let mut laws = app.world_mut().resource_mut::<ObjectLaws>();
        for (object, l) in law.objects {
            laws.insert_base(object, l);
        }
    }
    app.insert_resource(mw_rules())
        .insert_resource(content)
        .insert_resource(MwCrimeRecords(db))
        .init_resource::<LastExterior>()
        .add_message::<ItemsTaken>()
        .add_systems(Update, sync_view.before(ActivationSystems::Gates))
        .add_systems(FixedUpdate, (sync_view, forward_takes).chain().before(CrimeHostSystems::Apply))
        .add_systems(FixedUpdate, publish_vet.after(CrimeHostSystems::Apply));
}

/// Keeps `CrimeView` current (module docs).
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub fn sync_view(
    mut view: ResMut<CrimeView>,
    content: Res<MwCrimeContent>,
    rpg: Option<Res<Rpg>>,
    sheets: DialogueSheets,
    characters: Query<&PlayerCharacter>,
    bodies: Query<&ActionBody, With<PlayerBody>>,
    space: Option<Res<ActiveWorldspace>>,
    mut last_exterior: ResMut<LastExterior>,
) {
    let Some(character) = characters.iter().next() else {
        view.players.clear();
        return;
    };
    let worldspace = space.and_then(|s| s.0.clone());
    let pos = bodies.iter().next().map_or(WorldPos::ORIGIN, |b| b.loco.position);
    if worldspace.as_ref() == Some(&mw_world::ids::exterior()) {
        last_exterior.0 = Some(pos);
    }
    let player = CrimePlayer {
        id: PlayerId::HOST,
        key: character.key,
        handle: PLAYER,
        place: PlaceView { worldspace, pos },
        exterior: last_exterior.0.unwrap_or(pos),
    };
    view.players = vec![player];
    view.never_take.clone_from(&content.never_take);
    view.ranks = content
        .owning_factions
        .iter()
        .filter_map(|f| mw_rpg::player_rank(&sheets, PlayerId::HOST, f).map(|r| ((PlayerId::HOST, f.clone()), r)))
        .collect();
    let Some(rpg) = rpg else { return };
    let held: Vec<RecordId> = rpg
        .state
        .pc
        .loadout
        .inventory()
        .stacks()
        .iter()
        .filter(|s| content.keys.contains(&s.item))
        .map(|s| s.item.clone())
        .collect();
    view.keys.insert(PLAYER, held);
    view.lifted = content
        .lifting_globals
        .iter()
        .filter(|g| rpg.state.globals.get(*g).is_some_and(|v| v.trunc() != 0.0))
        .cloned()
        .collect();
    view.day = rpg.game_time().day;
}

/// `ItemsTaken` into the host's `ItemTaken` (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn forward_takes(mut taken: MessageReader<ItemsTaken>, records: Res<MwCrimeRecords>, mut out: MessageWriter<ItemTaken>) {
    for t in taken.read() {
        let currency = is_gold(t.item.as_str());
        let value = if currency { 1 } else { mw_rpg::trade_item(&records.0, &t.item).map_or(0, |i| i.value) };
        let from = match t.from {
            TakenSource::Placement(p) => TakenFrom::Placement(p),
            TakenSource::Holder(h) => TakenFrom::Holder(h),
        };
        out.write(ItemTaken { player: t.player, from, item: t.item.clone(), count: t.count, value, currency });
    }
}

/// The barter stolen-goods veto over a snapshot of the ledgers and rules (module docs).
pub struct MwStolenVet {
    pub ledgers: StolenLedgers,
    pub rules: CrimeHostRules,
}

impl StolenVet for MwStolenVet {
    fn vet(
        &self,
        player: PlayerId,
        merchant: ActorKey,
        merchant_faction: Option<&RecordId>,
        lines: &[TradeLine],
        held: &dyn Fn(&RecordId) -> u32,
    ) -> Result<(), DealVeto> {
        let merchant = merchant_view(merchant, merchant_faction.map_or("", RecordId::as_str));
        self.ledgers.vet_sale(&self.rules, player, lines, held, &merchant).map_err(|r| r.to_deal_veto())
    }
}

/// The vetter the trade path reads, rebuilt when the ledgers or rules change.
#[derive(Resource, Clone)]
pub struct StolenVetNow(pub Arc<MwStolenVet>);

/// Publishes [`MwStolenVet`] (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn publish_vet(
    mut commands: Commands,
    ledgers: Res<StolenLedgers>,
    rules: Res<CrimeHostRules>,
    now: Option<Res<StolenVetNow>>,
    rpg: Option<ResMut<Rpg>>,
) {
    if now.is_some() && !ledgers.is_changed() && !rules.is_changed() {
        return;
    }
    let vet = Arc::new(MwStolenVet { ledgers: ledgers.clone(), rules: rules.clone() });
    if let Some(mut rpg) = rpg {
        rpg.stolen_vet = Some(vet.clone());
    }
    commands.insert_resource(StolenVetNow(vet));
}
