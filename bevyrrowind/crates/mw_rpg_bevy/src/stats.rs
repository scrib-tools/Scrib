//! Character stats on the player, NPCs and creatures (stats.md S4, stats-adapter.md "Crates"):
//! `sf_stats_bevy` with Morrowind's table and `OpenMW`'s rules (`mw_stats`).
//!
//! - **Setup** ([`add`]): [`game_table`], `MwGmst::from_db` (missing names logged) and
//!   `openmw_rules` into `StatTableRes` / `StatRules`, plus [`MwStats`] for the glue.
//! - **Player**: the sheet lives on its own entity, [`PlayerCharacter`], not on the body (the
//!   body comes and goes with the free camera; the character stays). Owner
//!   `StatOwner::Player(HOST_KEY)`, built from who the player is ([`PlayerIdentity`]: chargen's
//!   picks, else the flow's quick start; without one the `player` record, [`player_start_ops`])
//!   with its start spells learned (race powers, birthsign spells, then the skills' own:
//!   [`MwStats::player_spells`]). [`apply_identity`] replaces it; a save restores it
//!   ([`restore_player_sheet`]).
//! - **NPCs and creatures**: every new `Character::Record` of an NPC or creature record (not the
//!   player's avatar) gets `Stats` and `Effects` (same owner, [`crate::effects`]) before the next
//!   effect and stat tick ([`attach_actor_stats`]), owner
//!   `ActorKey` = its placement id ([`crate::dialogue::key`]). A placement with an overlay
//!   [`STATS_BLOB`] loads it ([`load_sheet`]); else the record's init ops. Saved effects come
//!   back as saved; with none saved the character learns its record's start spells
//!   ([`MwStats::actor_spells`]), never both (a save holds the abilities' instances).
//! - **Unload and save** (save.md "One path for unload and save"): [`ActorStatsSpawner`] writes a
//!   changed sheet (`changed_since_init`, stats.md "Saves") and its effects
//!   ([`crate::effects::EFFECTS_BLOB`]) to the overlay when its placement
//!   leaves R0, never on a reload's discard; [`persist_actor_stats`] writes the same into the
//!   save's overlay copy. An untouched NPC re-initialises from its record.
//! - **Inputs**: `is_player`; the host player's `carried` follows its bag ([`feed_carried`], INV7: every
//!   piece, worn included; NPCs carry 0 until their inventories weigh). `combatant` is kept by the combat vitals glue
//!   (`mw_player_bevy::vitals`, S5): set while a `Combatant` links the sheet.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError};

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_log::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerCharacter};
use mw_effects::{AutoSpellActor, AutoSpellGmst, MwEffectGmst, MwEffects};
use mw_stats::{Chargen, MwGmst, MwTable, chargen_ops, creature_ops, is_autocalc, npc_ops, ops_for_missing, player_start_ops};
use sf_character_bevy::{Character, CharacterPlacement, CharacterSpawner};
use sf_records::{RecordDb, RecordId};
use sf_stats_bevy::sf_stats::{
    ActorKey, ApplyCtx, Cause, CauseKind, Inputs, Rules, Settle, Sheet, SheetSave, StatOp, StatOwner,
};
use sf_effects_bevy::sf_effects::EffectsSave;
use sf_effects_bevy::{EffectSystems, Effects};
use sf_stats_bevy::{SfStatsPlugin, StatCommand, StatRules, StatSystems, StatTableRes, StatTick, Stats};
use sf_world::{IndexedPlacement, PlacementOverlay};
use sf_world_bevy::{ActivateCx, PlacementSpawner, SpawnCx, WorldOverlay};
use tes3::esp::{Birthsign, Class, Creature, Npc, Race, Spell};

use crate::chargen::PlayerIdentity;
use crate::effects::{MwEffectGmstRes, MwEffectsRes};

/// Owner name of the per-placement stats blob (`PlacementOverlay::set_state`): a postcard
/// [`SheetSave`].
pub const STATS_BLOB: &str = "stats";
/// Its schema version (`sf_save_bevy::sections::BlobVersions`).
pub const STATS_BLOB_VERSION: u32 = 1;
/// The player record: level and the rest a chargen keeps, and the whole start without a [`PlayerIdentity`].
const PLAYER_RECORD: &str = "player";

/// The Morrowind side of the stats: the table with its indices and the GMST snapshot.
#[derive(Resource, Clone)]
pub struct MwStats {
    pub table: Arc<MwTable>,
    pub gmst: MwGmst,
    pub db: Arc<RecordDb>,
}

impl MwStats {
    /// The init ops of an NPC or creature record (`None`: neither, or the NPC can't initialise).
    pub fn actor_ops(&self, id: &RecordId) -> Option<Vec<StatOp>> {
        if let Some(npc) = self.db.get::<Npc>(id) {
            return npc_ops(&self.table, &self.gmst, &self.db, npc).map_err(|e| warn!("stats: {e}")).ok();
        }
        self.db.get::<Creature>(id).map(|c| creature_ops(&self.table, &self.gmst, c))
    }

    /// The start spells of an NPC (an autocalc one's by skill, `mw_effects::auto_npc_spells`, then its race's powers,
    /// then its record's spells) or creature (its record's spells); `mw_effects::start_spells`, unknown ids warned.
    /// `init`: its [`MwStats::actor_ops`]. `fx`: the magic effects with their GMSTs; without them nothing by skill.
    pub fn actor_spells(&self, id: &RecordId, init: &[StatOp], fx: Option<(&MwEffects, &MwEffectGmst)>) -> Vec<RecordId> {
        let by_skill;
        let lists: Vec<&[String]> = if let Some(npc) = self.db.get::<Npc>(id) {
            let race = self.db.get::<Race>(&RecordId::new(&npc.race));
            let powers = race.map_or(&[][..], |r| &r.spells);
            by_skill = fx.filter(|_| is_autocalc(npc)).map_or_else(Vec::new, |(fx, costs)| {
                let auto = AutoSpellGmst::from_db(&self.db);
                let spells = self.db.iter::<Spell>().map(|(_, s)| s);
                mw_effects::auto_npc_spells(fx, (costs, &auto, &self.gmst), spells, powers, &self.base_values(init))
            });
            vec![&by_skill, powers, &npc.spells]
        } else if let Some(c) = self.db.get::<Creature>(id) {
            vec![&c.spells]
        } else {
            return Vec::new();
        };
        self.start_spells(id, lists)
    }

    /// The new player's start spells (`buildPlayer`): the race's powers, then the birthsign's
    /// spells, then the `F_PCStart` spells its skills are good enough for
    /// (`mw_effects::auto_player_spells`); never the record's own list. `identity`: who the player
    /// is; `None`: the `player` record's race and no birthsign.
    pub fn player_spells(&self, identity: Option<&PlayerIdentity>) -> Vec<RecordId> {
        let player = RecordId::new(PLAYER_RECORD);
        let race = self.identity_records(identity).map(|(race, _)| race);
        let race = race.or_else(|| self.db.get::<Npc>(&player).and_then(|p| self.db.get::<Race>(&RecordId::new(&p.race))));
        let sign = identity.and_then(|i| i.birthsign.as_ref()).and_then(|b| {
            let sign = self.db.get::<Birthsign>(b);
            if sign.is_none() {
                warn!("effects: birthsign {b:?} has no BSGN record");
            }
            sign
        });
        let powers = race.map_or(&[][..], |r| &r.spells);
        let by_skill = self.skill_spells(&self.player_ops(identity), powers);
        self.start_spells(&player, [powers, sign.map_or(&[][..], |s| &s.spells), &by_skill])
    }

    /// The identity's race and class records, if both are there.
    fn identity_records(&self, identity: Option<&PlayerIdentity>) -> Option<(&Race, &Class)> {
        let i = identity?;
        self.db.get::<Race>(&i.race).zip(self.db.get::<Class>(&i.class))
    }

    /// The `F_PCStart` spells of a new player with the init ops `ops` (their base attributes and skills). The dev
    /// start's untrained `player` record gets none; a mage of character creation does.
    pub(crate) fn skill_spells(&self, ops: &[StatOp], race_powers: &[String]) -> Vec<String> {
        let fx = MwEffects::from_db(&self.db);
        let costs = MwEffectGmst::from_db(&self.db).0;
        let auto = AutoSpellGmst::from_db(&self.db);
        let spells = self.db.iter::<Spell>().map(|(_, s)| s);
        mw_effects::auto_player_spells(&fx, (&costs, &auto, &self.gmst), spells, race_powers, &self.base_values(ops))
    }

    /// The base attributes and skills the init ops `ops` set.
    fn base_values(&self, ops: &[StatOp]) -> AutoSpellActor {
        let base = |stat| ops.iter().rev().find_map(|op| match op {
            StatOp::SetBase { stat: s, value } if *s == stat => Some(*value),
            _ => None,
        });
        AutoSpellActor {
            attributes: self.table.idx.attributes.map(|i| base(i).unwrap_or(0.0)),
            skills: self.table.idx.skills.map(|i| base(i).unwrap_or(0.0)),
        }
    }

    fn start_spells<'a>(&self, who: &RecordId, lists: impl IntoIterator<Item = &'a [String]>) -> Vec<RecordId> {
        let s = mw_effects::start_spells(lists, |id| self.db.get::<Spell>(id).is_some());
        if !s.missing.is_empty() {
            warn!("effects: {who:?}: start spells without a SPEL record ignored: {:?}", s.missing);
        }
        s.known
    }

    /// The player's init ops: chargen over `identity`'s race, sex and class (`mw_stats::chargen_ops`).
    /// `None`, or a race or class without a record (warned): the `player` record as it is. None
    /// without a `player` record.
    pub fn player_ops(&self, identity: Option<&PlayerIdentity>) -> Vec<StatOp> {
        let Some(player) = self.db.get::<Npc>(&RecordId::new(PLAYER_RECORD)) else { return Vec::new() };
        if let Some(i) = identity {
            if let Some((race, class)) = self.identity_records(identity) {
                let choice = Chargen { race: Some(race), female: i.female, class: Some(class) };
                return chargen_ops(&self.table, &self.gmst, player, choice);
            }
            warn!("stats: no race {:?} or class {:?}: the `player` record's start", i.race, i.class);
        }
        player_start_ops(&self.table, &self.gmst, &self.db, player)
    }
}

/// The `player` record's sheet (no identity) with its table, as the host player's
/// [`mw_rpg::MwSheets`] (no actor sheets): dialogue runs over records without an app (tests,
/// tools). `None`: the records have no stat table.
pub struct NewGameSheets {
    table: Arc<MwTable>,
    player: Sheet,
}

impl NewGameSheets {
    pub fn from_db(db: Arc<RecordDb>) -> Option<Self> {
        let table = Arc::new(game_table(&db).ok()?);
        let (gmst, _) = MwGmst::from_db(&db);
        let rules = mw_stats::openmw_rules(&table, &gmst);
        let stats = MwStats { table, gmst, db };
        let player = new_sheet(&stats, &rules, StatOwner::Player(HOST_KEY), &player_inputs(), &stats.player_ops(None));
        Some(Self { table: stats.table, player })
    }
}

impl mw_rpg::MwSheets for NewGameSheets {
    fn table(&self) -> Option<&MwTable> {
        Some(&self.table)
    }

    fn player(&self, player: sf_rpg::PlayerId) -> Option<&Sheet> {
        (player == sf_rpg::PlayerId::HOST).then_some(&self.player)
    }

    fn actor(&self, _actor: ActorKey) -> Option<&Sheet> {
        None
    }
}

/// Morrowind's stat table plus the counters other systems keep on the sheet: crime's per-jurisdiction
/// bounties (`mw_crime::bounty_stat_defs`, crime-adapter.md "Bounty stats (`LW9b`)").
pub fn game_table(db: &RecordDb) -> Result<MwTable, mw_stats::MwTableError> {
    MwTable::from_db_with(db, mw_crime::bounty_stat_defs(&mw_crime::MwJurisdictionRows::vanilla()))
}

/// The player's inputs (`carried`: see the module docs).
/// The weight `loadout` carries: every piece, worn included (Bethesda's rule, the catalog's default
/// `carried_weight`; inventory.md "Weight").
pub fn carried_weight(db: &RecordDb, loadout: &sf_rpg::Loadout) -> f32 {
    #[allow(clippy::cast_precision_loss)] // counts far below 2^24
    loadout.inventory().stacks().iter().map(|s| crate::inventory_ui::item_info(db, &s.item).weight * s.count as f32).sum()
}

/// The host player's `Inputs::carried` follows its bag (INV7): on a changed RPG state or a new sheet
/// (a load). The sheet's `Role::Encumbrance` derives from it at the next tick.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn feed_carried(
    rpg: Option<Res<crate::dialogue::Rpg>>,
    records: Option<Res<crate::inventory::ItemRecords>>,
    live: Option<Res<mw_boot_bevy::hot_reload::LiveRecords>>,
    mut players: Query<(&PlayerCharacter, &mut Stats)>,
) {
    let (Some(rpg), Some(records)) = (rpg, records) else { return };
    let changed = rpg.is_changed() || live.as_ref().is_some_and(DetectChanges::is_changed);
    let db = live.as_ref().map_or(&*records.0, |l| &*l.0);
    let mut weight = None;
    for (player, mut stats) in &mut players {
        if player.key != HOST_KEY || !(changed || stats.is_added()) {
            continue;
        }
        let w = *weight.get_or_insert_with(|| carried_weight(db, &rpg.state.pc.loadout));
        if stats.inputs.carried.to_bits() != w.to_bits() {
            stats.inputs.carried = w;
        }
    }
}

fn player_inputs() -> Inputs {
    Inputs { is_player: true, ..Inputs::default() }
}

/// Stats for the game: the framework plugin, the Morrowind table and rules, the player's
/// character. `db`: the loaded records (`None`: no stats).
pub fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    let Some(db) = db else { return };
    let table = match game_table(&db) {
        Ok(t) => Arc::new(t),
        Err(e) => {
            warn!("stats off: {e}");
            return;
        }
    };
    let (gmst, missing) = MwGmst::from_db(&db);
    if !missing.is_empty() {
        warn!("stats: {} GMSTs missing, vanilla values used: {}", missing.len(), missing.join(", "));
    }
    let rules = Arc::new(mw_stats::openmw_rules(&table, &gmst));
    let stats = MwStats { table: table.clone(), gmst, db };
    let fx_db = stats.db.clone();
    if !app.is_plugin_added::<SfStatsPlugin>() {
        app.add_plugins(SfStatsPlugin);
    }
    app.insert_resource(StatTableRes(Arc::new(table.table.clone())))
        .insert_resource(StatRules(rules.clone()))
        .insert_resource(stats.clone())
        .add_systems(FixedUpdate, attach_actor_stats.before(EffectSystems::Commands).before(StatSystems::Apply))
        .add_systems(FixedUpdate, feed_carried.before(StatSystems::Apply));
    crate::effects::add(app, &fx_db);
    crate::fall::add(app);
    let owner = StatOwner::Player(HOST_KEY);
    let identity = app.world().get_resource::<PlayerIdentity>().cloned().or_else(|| crate::chargen::quick_start(&stats.db));
    if let Some(identity) = &identity {
        app.insert_resource(identity.clone());
    }
    let character = new_player(app.world_mut(), &stats, &rules, owner, identity.as_ref());
    app.world_mut().spawn((Name::new("player character"), PlayerCharacter { key: HOST_KEY }, character));
}

/// A new player character's sheet and effects: init ops, then the start spells' modifiers, then
/// one settle with full pools.
fn new_player(world: &mut World, stats: &MwStats, rules: &Rules, owner: StatOwner, identity: Option<&PlayerIdentity>) -> (Stats, Effects) {
    let (fx, modifiers) = crate::effects::learn_in_world(world, owner, &stats.player_spells(identity));
    let sheet = fresh_sheet(stats, rules, owner, &player_inputs(), &stats.player_ops(identity), &modifiers);
    (Stats::new(owner, sheet, player_inputs()), fx)
}

/// The character `identity` would start as, on nobody: the sheet and the start spells' ids. The code a new game
/// starts with, so a creation screen shows what it gives. `stats`: with the records they name, also one not made yet
/// ([`crate::chargen_made::with_class`]). `None` without rules.
pub fn preview(world: &mut World, stats: &MwStats, identity: &PlayerIdentity) -> Option<(Stats, Vec<RecordId>)> {
    let rules = world.get_resource::<StatRules>().cloned()?;
    let (sheet, _) = new_player(world, stats, &rules.0, StatOwner::Player(HOST_KEY), Some(identity));
    Some((sheet, stats.player_spells(Some(identity))))
}

/// A new sheet from init ops (`mw_stats::new_sheet`), warning on rejected ops.
fn new_sheet(stats: &MwStats, rules: &Rules, owner: StatOwner, inputs: &Inputs, ops: &[StatOp]) -> Sheet {
    let (sheet, rejected) = mw_stats::new_sheet(&stats.table, rules, owner, inputs, ops);
    if rejected > 0 {
        warn!("stats: {rejected} init ops rejected for {owner:?}");
    }
    sheet
}

/// A new sheet from init ops with `modifiers` (an effect source's, [`crate::effects`]) applied
/// before it settles with full pools, warning on rejected ops.
fn fresh_sheet(stats: &MwStats, rules: &Rules, owner: StatOwner, inputs: &Inputs, ops: &[StatOp], modifiers: &[(StatOwner, StatOp, Cause)]) -> Sheet {
    if modifiers.is_empty() {
        return new_sheet(stats, rules, owner, inputs, ops);
    }
    let t = &stats.table;
    let mut sheet = Sheet::new(&t.table);
    let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Rules, source: None, tick: 0 }, inputs };
    let rejected = sf_stats_bevy::sf_stats::apply(&t.table, rules, &mut sheet, ops, &ctx, &mut Vec::new());
    if rejected > 0 {
        warn!("stats: {rejected} init ops rejected for {owner:?}");
    }
    apply_modifiers(t, rules, &mut sheet, owner, inputs, modifiers);
    sheet.settle(&t.table, rules, inputs, Settle::NewCharacter);
    sheet
}

/// `modifiers` of `owner` on a building sheet, each with its own cause; others' are skipped.
fn apply_modifiers(t: &MwTable, rules: &Rules, sheet: &mut Sheet, owner: StatOwner, inputs: &Inputs, modifiers: &[(StatOwner, StatOp, Cause)]) {
    for (_, op, cause) in modifiers.iter().filter(|(o, _, _)| *o == owner) {
        let ctx = ApplyCtx { owner, cause: *cause, inputs };
        if sf_stats_bevy::sf_stats::apply(&t.table, rules, sheet, std::slice::from_ref(op), &ctx, &mut Vec::new()) > 0 {
            warn!("stats: {owner:?}: an effect modifier was rejected: {op:?}");
        }
    }
}

/// A saved sheet back (stats.md "Saves", load order): keys the save lacks take their init
/// values (`ops_for_missing` of `init`), unknown keys are dropped and reported, sources re-add
/// their modifiers (`modifiers`: the effect runtime's, [`crate::effects::restore`]; ops for other
/// owners are skipped; equipment comes later), then one settle.
pub fn load_sheet(
    t: &MwTable,
    rules: &Rules,
    owner: StatOwner,
    save: &SheetSave,
    init: &[StatOp],
    inputs: &Inputs,
    modifiers: &[(StatOwner, StatOp, Cause)],
) -> Sheet {
    let (mut sheet, report) = Sheet::from_save(&t.table, save);
    if !report.dropped.is_empty() {
        warn!("stats: {owner:?}: {} saved stats unknown to this mod list, dropped", report.dropped.len());
    }
    let missing = ops_for_missing(t, init, &report.missing);
    if !missing.is_empty() {
        let ctx = ApplyCtx { owner, cause: Cause { kind: CauseKind::Load, source: None, tick: 0 }, inputs };
        sf_stats_bevy::sf_stats::apply(&t.table, rules, &mut sheet, &missing, &ctx, &mut Vec::new());
    }
    apply_modifiers(t, rules, &mut sheet, owner, inputs, modifiers);
    sheet.settle(&t.table, rules, inputs, Settle::Loaded);
    sheet
}

/// `Stats` and `Effects` for every new NPC or creature character (see the module docs). A
/// placement with saved stats loads them, an untouched one builds its sheet from the record;
/// either way saved effects re-register their modifiers before the sheet settles, and without
/// saved effects (none yet, or a save from before abilities) the record's start spells are
/// learned.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub fn attach_actor_stats(
    mut commands: Commands,
    stats: Res<MwStats>,
    rules: Res<StatRules>,
    overlay: Option<Res<WorldOverlay>>,
    mut fx: crate::effects::EffectLoad,
    magic: (Option<Res<MwEffectsRes>>, Option<Res<MwEffectGmstRes>>),
    added: Query<(Entity, &Character, Option<&CharacterPlacement>), (Added<Character>, Without<Stats>, Without<PlayerAvatar>)>,
) {
    let magic = magic.0.as_deref().zip(magic.1.as_deref()).map(|(fx, costs)| (&*fx.0, &costs.0));
    for (e, character, placement) in &added {
        let Character::Record { id, .. } = character else { continue };
        let Some(init) = stats.actor_ops(id) else { continue };
        let owner = StatOwner::Actor(crate::dialogue::key(e, placement));
        let inputs = Inputs::default();
        let (saved, saved_fx) = placement.zip(overlay.as_deref()).map_or((None, None), |(p, o)| {
            let o = o.0.read().unwrap_or_else(PoisonError::into_inner);
            (saved_sheet(&o, p), crate::effects::saved_effects(&o, p))
        });
        let (effects, modifiers) = match saved_fx {
            Some(saved_fx) => fx.restore(owner, Some(saved_fx)),
            None => fx.learn(owner, &stats.actor_spells(id, &init, magic)),
        };
        let sheet = match saved {
            Some(save) => load_sheet(&stats.table, &rules.0, owner, &save, &init, &inputs, &modifiers),
            None => fresh_sheet(&stats, &rules.0, owner, &inputs, &init, &modifiers),
        };
        commands.entity(e).try_insert((Stats::new(owner, sheet, inputs), effects));
    }
}

/// The placement's saved sheet, if its blob decodes.
fn saved_sheet(overlay: &PlacementOverlay, placement: &CharacterPlacement) -> Option<SheetSave> {
    let bytes = overlay.state(placement.0, STATS_BLOB)?;
    postcard::from_bytes(bytes).map_err(|e| warn!("stats: placement {:032x}: bad {STATS_BLOB} blob: {e}", placement.0.0)).ok()
}

/// Writes a changed actor sheet into `overlay` as its placement's [`STATS_BLOB`].
fn write_sheet(overlay: &mut PlacementOverlay, table: &StatTableRes, placement: &CharacterPlacement, stats: &Stats) {
    if !stats.sheet.changed_since_init() {
        return;
    }
    match postcard::to_stdvec(&stats.sheet.to_save(&table.0)) {
        Ok(bytes) => overlay.set_state(placement.0, STATS_BLOB, bytes),
        Err(e) => warn!("stats: {:?} not saved: {e}", stats.owner),
    }
}

/// Saving (save.md "One path for unload and save"): every resident actor's changed sheet and
/// its effects into `overlay` (the snapshot's copy), as its deactivation would, without removing
/// anything. What a sheet was asked for and no fixed tick carried out (it stands while a screen is open: a taunt's new will
/// to fight) is in it: a loaded actor may not be there yet to take a command.
pub fn persist_actor_stats(world: &World, overlay: &mut PlacementOverlay) {
    let Some(table) = world.get_resource::<StatTableRes>() else { return };
    let tick = world.get_resource::<StatTick>().map_or(0, |t| t.0);
    // Parked worldspaces' actors (CW-9: the exterior's while indoors, `Disabled`) are resident too.
    let Some(mut q) =
        world.try_query_filtered::<(&CharacterPlacement, &Stats, Option<&Effects>), Allow<bevy_ecs::entity_disabling::Disabled>>()
    else {
        return;
    };
    let rules = world.get_resource::<StatRules>();
    let mut waiting: HashMap<StatOwner, Vec<StatCommand>> = HashMap::new();
    for c in StatCommand::waiting(world) {
        waiting.entry(c.owner).or_default().push(c);
    }
    for (placement, stats, effects) in q.iter(world) {
        match (waiting.get(&stats.owner), rules) {
            (Some(asked), Some(rules)) => {
                let mut stats = stats.clone();
                for c in asked {
                    let cause = Cause { kind: c.cause, source: c.source, tick };
                    stats.apply(&table.0, &rules.0, &c.ops, cause, &mut Vec::new());
                }
                write_sheet(overlay, table, placement, &stats);
            }
            _ => write_sheet(overlay, table, placement, stats),
        }
        if let Some(effects) = effects {
            crate::effects::write_effects(overlay, placement, effects, tick);
        }
    }
}

/// The player's sheet for its `CharacterSave` (`None` without stats).
pub fn player_sheet_save(world: &World, key: sf_rpg::PlayerKey) -> Option<SheetSave> {
    let table = world.get_resource::<StatTableRes>()?;
    let mut q = world.try_query::<(&PlayerCharacter, &Stats)>()?;
    q.iter(world).find(|(p, _)| p.key == key).map(|(_, s)| s.sheet.to_save(&table.0))
}

/// The player's sheet and effects from a loaded `CharacterSave`: the saved sheet with the saved
/// effects' modifiers re-registered before it settles, or (a save from before stats, `None`) a
/// new sheet from the `player` record, the new-game path (stats.md "Saves"); no saved effects
/// (a v3 save, a save from before abilities, or nothing was active and the book was empty)
/// learns the new player's start spells (effects-adapter.md "Saves": the init hook), never on
/// top of saved effects (their abilities are in the save).
pub fn restore_player_sheet(world: &mut World, key: sf_rpg::PlayerKey, save: Option<&SheetSave>, effects: Option<&EffectsSave>) {
    let (Some(stats), Some(rules)) = (world.get_resource::<MwStats>().cloned(), world.get_resource::<StatRules>().cloned()) else { return };
    let owner = StatOwner::Player(key);
    let identity = world.get_resource::<PlayerIdentity>().cloned();
    let init = stats.player_ops(identity.as_ref());
    let inputs = player_inputs();
    let character = match (save, effects) {
        (Some(save), Some(effects)) => {
            let (fx, modifiers) = crate::effects::restore_in_world(world, owner, Some(effects.clone()));
            (Stats::new(owner, load_sheet(&stats.table, &rules.0, owner, save, &init, &inputs, &modifiers), inputs), fx)
        }
        (Some(save), None) => {
            let (fx, modifiers) = crate::effects::learn_in_world(world, owner, &stats.player_spells(identity.as_ref()));
            (Stats::new(owner, load_sheet(&stats.table, &rules.0, owner, save, &init, &inputs, &modifiers), inputs), fx)
        }
        (None, _) => new_player(world, &stats, &rules.0, owner, identity.as_ref()),
    };
    set_player_character(world, key, character);
    crate::cast::items::forget(world);
}

/// Makes the living player `key` the character `identity` describes: a new sheet and book, as a
/// new game builds them, and no book has taught them yet. The body's inputs stay.
pub fn apply_identity(world: &mut World, key: sf_rpg::PlayerKey, identity: PlayerIdentity) -> Result<(), String> {
    let stats = world.get_resource::<MwStats>().cloned().ok_or("no stats in this run")?;
    let rules = world.get_resource::<StatRules>().cloned().ok_or("no stats in this run")?;
    crate::chargen::validate(&stats.db, &identity)?;
    let owner = StatOwner::Player(key);
    let (mut sheet, fx) = new_player(world, &stats, &rules.0, owner, Some(&identity));
    let mut q = world.query::<(&PlayerCharacter, &Stats)>();
    if let Some((_, old)) = q.iter(world).find(|(p, _)| p.key == key) {
        sheet.inputs.clone_from(&old.inputs);
    }
    set_player_character(world, key, (sheet, fx));
    if key == HOST_KEY {
        crate::reading::set_books_used(world, std::collections::BTreeSet::default());
        // `show_identity` sees no change when a new game's identity equals the last one's.
        if let Some(mut rpg) = world.get_resource_mut::<crate::dialogue::Rpg>() {
            rpg.set_player_identity(Some(&identity));
        }
        world.insert_resource(identity);
    }
    Ok(())
}

/// `character` on the player `key`'s entity (spawned if there is none).
fn set_player_character(world: &mut World, key: sf_rpg::PlayerKey, character: (Stats, Effects)) {
    let found = world.try_query::<(Entity, &PlayerCharacter)>().and_then(|mut q| q.iter(world).find(|(_, p)| p.key == key).map(|(e, _)| e));
    match found {
        Some(e) => {
            world.entity_mut(e).insert(character);
        }
        None => {
            world.spawn((Name::new("player character"), PlayerCharacter { key }, character));
        }
    }
}

/// The actor `PlacementSpawner`: [`CharacterSpawner`] plus the stats write-back when the
/// placement leaves R0 (register it for `PlacementClass::Actor`).
pub struct ActorStatsSpawner;

impl PlacementSpawner for ActorStatsSpawner {
    fn spawn(&self, world: &mut World, cx: &SpawnCx<'_>, placement: &IndexedPlacement) -> u32 {
        CharacterSpawner.spawn(world, cx, placement)
    }

    fn needs_model(&self, placement: &IndexedPlacement) -> bool {
        CharacterSpawner.needs_model(placement)
    }

    fn deactivate(&self, world: &mut World, cx: &ActivateCx<'_>, placement: &IndexedPlacement) {
        if cx.discard {
            return;
        }
        let owner = StatOwner::Actor(ActorKey(placement.placement.id.0));
        let Some(e) = world.get_resource::<sf_stats_bevy::StatIndex>().and_then(|i| i.get(owner)) else { return };
        let (Some(table), Some(overlay), Some(stats)) = (world.get_resource::<StatTableRes>(), world.get_resource::<WorldOverlay>(), world.get::<Stats>(e))
        else {
            return;
        };
        let mut overlay = overlay.0.write().unwrap_or_else(PoisonError::into_inner);
        let p = CharacterPlacement(placement.placement.id);
        write_sheet(&mut overlay, table, &p, stats);
        if let Some(effects) = world.get::<Effects>(e) {
            let tick = world.get_resource::<StatTick>().map_or(0, |t| t.0);
            crate::effects::write_effects(&mut overlay, &p, effects, tick);
        }
    }
}
