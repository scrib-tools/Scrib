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
//!   the primary use as [`VerbClass::Open`], a level-less `Lock` at `mw_crime::SCRIPT_LOCK_LEVEL` (100;
//!   scripts and the AI's scheduled shop locks send `CrimeCommand`s), the framework's Modern stolen-goods defaults
//!   (`VetoPolicy::Hot`, cooling from the host tunables), Morrowind's fences (none).
//! - **The view** ([`sync_view`], each fixed tick before the host, and before the gate in a frame that asks it):
//!   the host player (key from `PlayerCharacter`, position from its `ActionBody`, place from
//!   `ActiveWorldspace`, the last exterior position for cooling), the keys it holds, its ranks in
//!   the factions that own something, the lifting globals whose value is nonzero
//!   (`mw_crime::is_lifted`), the evidence chests (`stolen_goods`, never free) and the game day.
//! - **Takes** ([`forward_takes`]): `mw_rpg_bevy`'s `ItemsTaken` becomes the host's `ItemTaken`,
//!   valued per piece from its record (`mw_rpg::trade_item`), Morrowind's gold as currency.
//! - **Breaks** ([`forward_breaks`]): `mw_rpg_bevy`'s [`Broke`] becomes the host's `ObjectBroken`, worth the object and the
//!   pieces lost in it (valued as a take): vandalism when it was someone's. A record without a value (a crate) counts nothing.
//!   Nothing a player breaks while somebody fights them counts: a swing in defence meets the cups on the table too.
//! - **Spilled things** ([`pass_on`]): what came out of a broken container ([`CameOut`]) gets its owner as its own object law, saved
//!   in the host's overlay, so taking it is a theft as from the container.
//! - **Barter** ([`publish_vet`]): [`MwStolenVet`], a snapshot of the stolen ledgers and rules, goes
//!   into `Rpg::stolen_vet` whenever a ledger, a rule or a fence changes; the trade path asks it at Accept, and at every
//!   quote what a fence pays. Fences are `sf.crime.fence` records (reloaded in dev builds) while `crime.fence.enabled` is on.
//! - **Confiscation** ([`confiscate_vetoed`], LW-WIRE2): a deal the trade host vetoed with the
//!   confiscation label (`mw_rpg_bevy`'s [`SaleVetoed`]) is re-checked against the current ledger
//!   (the veto is pure); the victim's pieces move from the player to the merchant's store and
//!   `StolenConfiscated` goes to the host (lots given back, then a theft against the merchant, as
//!   `OpenMW`'s `confiscateStolenItemToOwner`).
//! - **Sales** ([`forget_sold`], Modern only): the stolen pieces of a settled deal leave the ledger with it, those a fence
//!   paid as hot, so an honest piece bought in the same deal stays honest.
//! - **Reconcile** ([`reconcile_held`], Modern only, [`MwStolenMode`]): every fixed tick, each item
//!   the ledger holds more of than the player's inventory gets a `HeldChanged`. Polling the ledger's
//!   few items covers every path that removes pieces (sale, drop, use, script `RemoveItem`) without
//!   a call site in each; a sold honest copy leaves the stolen one hot (held still covers it).
//! - **Log** ([`log_offences`]): one `crime: offence ...` line per filed offence, the proof line of
//!   owner check LW-7 (`visual-checks/crime.md`) until reports and bounty show on screen.
//! - **Bounty** ([`bounty`], `LW9b`): Morrowind's law rules for the host's reports, every cell's
//!   jurisdiction, the player's bounty counters into `CrimeView::bounties` and the host's
//!   `LawEffect(SetBounty)` back into them (Modern's `bounty` mirrors the current jurisdiction's).
//! - **Concern** ([`concern`], `LW-AI1`): the current jurisdiction goes into `CrimeView::current`; a
//!   `crime: concern` line per change of the host's `CrimeConcerns`; `mirror_concern::<M>` puts the AI's
//!   marker on the player's body (registered after the AI merge).
//! - **Arrest** ([`arrest`], `LW14b`): Morrowind's jurisdiction records, options and law in the host's
//!   `CrimeJurisdictions`; the guards' `PayFine` / `PayFineThief` / `GoToJail` settle the open arrest; gold
//!   taken, stolen goods into the prison's evidence chest; the player's gold into `CrimeView::gold`.
//! - **Jail** ([`jail`], `LW15b`): `GoToJail`'s second step travels the player to the closest prison marker and
//!   begins the host's sentence there; served, the days pass as a rest (Classic loses a skill a day) and
//!   `GetPCInJail` clears; a saved sentence begins again on load.
//! - **Said before the take** ([`say_owned`]): a container's window is owned where a take from it would be filed as a theft;
//!   the prompt's own answer is the host's (`sf_crime_bevy` `judge_focus`).
//! - **Witnesses** ([`witness`]): people see offences, report them and react; assaults and murders are filed.
//! - **Locks** ([`locks`], `LW11a`): the lockpick or probe in the player's hand, Morrowind's lock rules, the tool's wear.
//! - **Not yet**: NPC keys, actor conditions for inventories (pickpocket is Stage 4).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{error, info, warn};
use mw_crime::{MwOffence, RefLaw, STOLEN_GOODS, clean, is_gold, merchant_view};
use mw_rpg_bevy::dialogue::{GoodsSold, SaleVetoed};
use mw_rpg_bevy::inventory::move_stack;
use mw_rpg_bevy::item_drop::LooseMark;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_boot_bevy::hot_reload::{LiveRecords, RecordsChanged};
use mw_rpg::{StolenSale, StolenVet};
use mw_rpg_bevy::dialogue::{DialogueSheets, Rpg};
use mw_rpg_bevy::breakable::{BreaksApplied, Broke, CameOut};
use mw_rpg_bevy::inventory::{ItemsTaken, TakenSource};
use mw_rpg_bevy::inventory_ui::OpenContainer;
use sf_action_bevy::ActionBody;
use sf_coords::WorldPos;
use sf_crime::{CONFISCATE_LABEL, Confiscated, FenceRules, Lot, MerchantView, Owner, OwnerKey, PlaceView, SaleLine, StandardLockRules, StolenRefusal, VerbClass};
use sf_crime_bevy::{
    CrimeFences, CrimeHostPlugin, CrimeHostRules, CrimeHostSettings, CrimeHostSystems, CrimePlayer, CrimeView, HeldChanged, HostOffences,
    ItemTaken, LockSkillUsed, ObjectBroken, ObjectLaws, OffenceAttempted, StolenConfiscated, StolenLedgers, TakenFrom, fence_rules, take_verdict,
};
use sf_ids::PlayerId;
use sf_ai::PerceptTarget;
use sf_ai_bevy::AiHostilities;
use sf_interaction::{TagId, UserKey, VERB_OPEN};
use sf_interaction_bevy::ActivationSystems;
use sf_records::{RecordDb, RecordId, SourceId};
use sf_rpg::service::{DealVeto, QuoteLine, TradeLine};
use sf_rpg::{ActorKey, Holder};
use sf_script_bevy::PLAYER;
use sf_stats_bevy::{StatCommand, StatSystems};
use sf_ui_screens::{ContainerScreen, ScreenSystems};
use sf_world::PlacementId;
use sf_world_bevy::ActiveWorldspace;
use tes3::esp::Cell;

pub mod arrest;
pub mod bounty;
pub mod concern;
pub mod given;
pub mod jail;
pub mod lock_view;
pub mod locks;
mod rest;
pub mod witness;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_arrest;
#[cfg(test)]
mod tests_bounty;
#[cfg(test)]
mod tests_concern;
#[cfg(test)]
mod tests_fence;
#[cfg(test)]
mod tests_idle;
#[cfg(test)]
mod tests_jail;
#[cfg(test)]
mod tests_locks;
#[cfg(test)]
mod tests_lock_reach;
#[cfg(test)]
mod tests_takes;
#[cfg(test)]
mod tests_witness;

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
    /// Each interior's evidence chest, by clean cell name (an arrest's confiscation, `LW14b`).
    pub evidence: BTreeMap<String, PlacementId>,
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
                    let chest = mw_world::ids::placement_id(file, refr_index);
                    out.never_take.insert(chest);
                    if cell.is_interior() {
                        out.evidence.entry(clean(&cell.name)).or_insert(chest);
                    }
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

/// Morrowind's stolen-goods switch the host does not carry (crime-adapter.md "Stolen items (A1)").
#[derive(Resource, Clone, Copy, Debug)]
pub struct MwStolenMode {
    /// Clamp the ledger to what the player holds after every change (`mw_crime::MwStolenRules::reconcile`).
    pub reconcile: bool,
}

impl Default for MwStolenMode {
    /// Modern (`MwStolenRules::modern`); the Classic preset (options row A8) sets `false`.
    fn default() -> Self {
        // tunables: const (preset rule: Modern reconciles, mw_crime::MwStolenRules::modern; Classic is A8)
        Self { reconcile: true }
    }
}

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
        script_lock_level: mw_crime::SCRIPT_LOCK_LEVEL,
        ..CrimeHostRules::default()
    };
    rules.verbs.insert(VERB_OPEN, VerbClass::Open);
    rules.verbs.insert(TagId::of(mw_interaction::data::VERB_PICK), VerbClass::Pick);
    rules.verbs.insert(TagId::of(mw_interaction::data::VERB_PROBE), VerbClass::Probe);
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
    app.world_mut().resource_mut::<CrimeView>().trap_difficulty = locks::trap_costs(&db, &law);
    app.insert_resource(locks::challenge_kinds(&db));
    let jurisdictions = bounty::MwJurisdictions::from_records(&db, false);
    let gmst = mw_crime::MwCrimeGmst::from_db(&db);
    let law_rules = bounty::law_rules(&gmst, jurisdictions.0.classic);
    {
        let mut laws = app.world_mut().resource_mut::<ObjectLaws>();
        for (object, l) in law.objects {
            laws.insert_base(object, l);
        }
    }
    read_fences(app.world_mut(), &db);
    app.insert_resource(mw_rules())
        .add_message::<RecordsChanged>()
        .add_systems(FixedUpdate, reload_fences.run_if(on_message::<RecordsChanged>).before(CrimeHostSystems::Apply))
        .insert_resource(STOLEN_MARK)
        .insert_resource(law_rules)
        .insert_resource(jurisdictions)
        .insert_resource(arrest::MwLaw { gmst })
        .add_message::<mw_rpg_bevy::dialogue::crime_hooks::MwCrimeScriptCall>()
        .add_message::<mw_rpg_bevy::dialogue::crime_hooks::JailDue>()
        .add_message::<mw_rpg_bevy::dialogue::crime_hooks::JailStatus>()
        .add_message::<sf_world_bevy::StartTravel>()
        .add_message::<sf_rpg::talk::TalkRequest>()
        .add_message::<sf_rpg::talk::TalkClosed>()
        .init_resource::<bounty::MwBountyState>()
        .add_message::<StatCommand>()
        .insert_resource(content)
        .insert_resource(MwCrimeRecords(db))
        .init_resource::<LastExterior>()
        .init_resource::<MwStolenMode>()
        .add_message::<ItemsTaken>()
        .add_message::<Broke>()
        .add_message::<CameOut>()
        .add_message::<SaleVetoed>()
        .add_message::<GoodsSold>()
        .add_message::<mw_rpg_bevy::inventory::ContainerOpened>()
        .add_systems(Update, sync_view.after(ActivationSystems::Collect).before(ActivationSystems::Gates).run_if(rest::frame_view_awake))
        .add_systems(
            FixedUpdate,
            (
                sync_view,
                (locks::sync_lock_rules, locks::sync_lock_tools).chain().run_if(rest::tools_awake),
                // In the tick of the break: a save right after it has the owner of what spilled.
                pass_on.after(BreaksApplied).run_if(rest::any::<CameOut>),
                forward_breaks.run_if(rest::any::<Broke>),
                (forward_takes, confiscate_vetoed, forget_sold, reconcile_held).chain().run_if(rest::takes_awake),
            )
                .chain()
                .before(CrimeHostSystems::Apply),
        )
        .add_systems(
            FixedUpdate,
            (publish_vet, log_offences, security_uses, locks::apply_tool_wear, lock_view::tell_attempts)
                .after(CrimeHostSystems::Apply)
                .run_if(rest::applied_awake),
        )
        .add_systems(
            FixedUpdate,
            bounty::sync_bounties
                .after(StatSystems::Apply)
                .after(CrimeHostSystems::Apply)
                .before(CrimeHostSystems::Reports)
                .run_if(rest::bounty_awake),
        )
        .add_systems(FixedUpdate, arrest::sync_jurisdictions.before(CrimeHostSystems::Reports).run_if(rest::jurisdictions_awake))
        .add_systems(
            FixedUpdate,
            (arrest::settle_dialogue_calls, arrest::arrest_talks, bounty::apply_law_effects, arrest::apply_arrest_effects)
                .chain()
                .after(CrimeHostSystems::Arrest)
                .before(CrimeHostSystems::Concern)
                .run_if(rest::arrest_awake),
        )
        .add_systems(
            FixedUpdate,
            (concern::log_concerns, concern::mirror_concern::<sf_ai_bevy::AiConcerning>)
                .after(CrimeHostSystems::Concern)
                .run_if(rest::concern_awake::<sf_ai_bevy::AiConcerning>),
        )
        .add_systems(Update, jail::begin_jail.run_if(rest::jail_awake))
        .add_systems(FixedUpdate, jail::apply_jail_effects.after(CrimeHostSystems::Jail).run_if(rest::any::<sf_crime_bevy::LawEffect>));
    lock_view::add(app);
    app.add_systems(Update, say_owned.after(ScreenSystems::Spawn).before(ScreenSystems::Sync).run_if(any_with_component::<OpenContainer>));
    add_witnesses::<mw_walkers_bevy::walkers::MwGround>(app);
}

/// The offences seen by the game's people over ground probe `G` ([`witness`]); idle without the AI's sight and combat.
pub fn add_witnesses<G: sf_controller::GroundProbe + Resource>(app: &mut App) {
    app.init_resource::<witness::Fights>().add_systems(
        FixedUpdate,
        (
            (witness::mark_people, witness::silence_dead),
            witness::file_violence.run_if(resource_exists::<AiHostilities>),
        )
            .chain()
            .before(CrimeHostSystems::Assess)
            .run_if(rest::people_awake),
    )
    .add_systems(
        FixedUpdate,
        witness::assess_offences::<G>
            .in_set(CrimeHostSystems::Assess)
            .run_if(rest::offence_awake),
    )
    .add_systems(
        FixedUpdate,
        // Only a walk reads them; what moved while it was off is still a change when it comes on.
        (witness::mirror_space, witness::mirror_exits, witness::silence_downed)
            .before(CrimeHostSystems::Assess)
            .run_if(sf_crime_bevy::reports_walked),
    )
    .add_systems(FixedUpdate, (witness::tell_bounty, witness::log_reports).after(CrimeHostSystems::Reports).run_if(rest::told_awake));
}

/// One log line per filed offence (module docs).
pub fn log_offences(mut filed: MessageReader<OffenceAttempted>) {
    for OffenceAttempted(o) in filed.read() {
        info!(
            "crime: offence {} by {:?} against {:?} (item {:?}, value {})",
            o.kind.as_str(),
            o.offender,
            o.victim,
            o.item.as_ref().map(RecordId::as_str),
            o.arg
        );
    }
}

static GOLD_ID: std::sync::LazyLock<RecordId> = std::sync::LazyLock::new(|| RecordId::new(mw_rpg_bevy::inventory::GOLD));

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
    dead: Option<Res<mw_rpg_bevy::body_loot::DeadBodies>>,
    death: Option<Res<sf_death_bevy::PlayerDeath>>,
) {
    // A dead body's things are free (`StandardUse`: `ActorTargetState::Dead`; a body's search, `body_loot.rs`).
    if let Some(dead) = dead.filter(DetectChanges::is_changed) {
        view.actor_states = dead.0.iter().map(|k| (*k, sf_crime::ActorTargetState::Dead)).collect();
    }
    // Nobody charges, chases or arrests a dead player.
    let Some(character) = characters.iter().next().filter(|_| !death.is_some_and(|d| d.is_dead())) else {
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
    // Written in place, and the lists only when they differ: this runs every tick.
    if let [p] = view.players.as_mut_slice() {
        *p = player;
    } else {
        view.players = vec![player];
    }
    if view.never_take != content.never_take {
        view.never_take.clone_from(&content.never_take);
    }
    let ranks = || content.owning_factions.iter().filter_map(|f| Some((PlayerId::HOST, f, mw_rpg::player_rank(&sheets, PlayerId::HOST, f)?)));
    if !ranks().eq(view.ranks.iter().map(|((p, f), r)| (*p, f, *r))) {
        view.ranks = ranks().map(|(p, f, r)| ((p, f.clone()), r)).collect();
    }
    let Some(rpg) = rpg else { return };
    let bag = rpg.state.pc.loadout.inventory().stacks();
    let held = || bag.iter().map(|s| &s.item).filter(|i| content.keys.contains(*i));
    if !view.keys.get(&PLAYER).is_some_and(|keys| held().eq(keys)) {
        view.keys.insert(PLAYER, held().cloned().collect());
    }
    let lifted = || content.lifting_globals.iter().filter(|g| rpg.state.globals.get(*g).is_some_and(|v| v.trunc() != 0.0));
    if !lifted().eq(&view.lifted) {
        view.lifted = lifted().cloned().collect();
    }
    view.day = rpg.game_time().day;
    let gold = rpg.state.pc.loadout.count(&GOLD_ID);
    view.gold.insert(PlayerId::HOST, i32::try_from(gold).unwrap_or(i32::MAX));
}

/// A take's source as the crime host names it.
const fn taken_from(source: TakenSource) -> TakenFrom {
    match source {
        TakenSource::Placement(p) => TakenFrom::Placement(p),
        TakenSource::Holder(h) => TakenFrom::Holder(h),
    }
}

/// An open container's window says it is owned exactly where a take from it would be filed as a theft ([`take_verdict`]):
/// asked every frame, as the world behind it is paused.
#[allow(clippy::needless_pass_by_value)] // system params
pub fn say_owned(
    laws: Res<ObjectLaws>,
    view: Res<CrimeView>,
    rules: Res<CrimeHostRules>,
    mut windows: Query<(&OpenContainer, &mut ContainerScreen)>,
) {
    let Some(player) = view.player(PlayerId::HOST) else { return };
    for (open, mut screen) in &mut windows {
        let owned = !take_verdict(&laws, &view, &rules, player, &taken_from(open.source)).is_allowed();
        if screen.owned != owned {
            screen.owned = owned;
        }
    }
}

/// `ItemsTaken` into the host's `ItemTaken` (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn forward_takes(mut taken: MessageReader<ItemsTaken>, records: Worth, mut out: MessageWriter<ItemTaken>) {
    for t in taken.read() {
        let (value, currency) = piece_value(records.db(), &t.item);
        out.write(ItemTaken { player: t.player, from: taken_from(t.from), item: t.item.clone(), count: t.count, value, currency });
    }
}

/// The records goods are priced from: the items' own table, which also holds what was made in play, else the loaded records.
#[derive(SystemParam)]
pub struct Worth<'w> {
    items: Option<Res<'w, mw_rpg_bevy::inventory::ItemRecords>>,
    loaded: Res<'w, MwCrimeRecords>,
}

impl Worth<'_> {
    fn db(&self) -> &RecordDb {
        self.items.as_ref().map_or(&self.loaded.0, |items| &items.0)
    }
}

/// What one piece of `item` is worth, and whether it is money.
fn piece_value(db: &RecordDb, item: &RecordId) -> (i32, bool) {
    if is_gold(item.as_str()) { (1, true) } else { (mw_rpg::trade_item(db, item).map_or(0, |i| i.value), false) }
}

/// [`Broke`] into the host's `ObjectBroken` (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn forward_breaks(
    mut broken: MessageReader<Broke>,
    records: Worth,
    hostilities: Option<Res<AiHostilities>>,
    mut out: MessageWriter<ObjectBroken>,
) {
    let fought = |by: UserKey| {
        let UserKey::Player(key) = by else { return false };
        hostilities.as_ref().is_some_and(|h| h.iter().any(|(_, foes)| foes.get(PerceptTarget::Player(key)).is_some()))
    };
    for b in broken.read().filter(|b| !fought(b.culprit)) {
        let worth = |(item, n): &(RecordId, u32)| piece_value(records.db(), item).0.saturating_mul(i32::try_from(*n).unwrap_or(i32::MAX));
        let value = b.lost.iter().map(worth).fold(0, i32::saturating_add);
        out.write(ObjectBroken { object: b.placement, culprit: b.culprit, value });
    }
}

/// [`CameOut`] into the pieces' object laws (module docs).
pub fn pass_on(mut out: MessageReader<CameOut>, mut laws: ResMut<ObjectLaws>) {
    for c in out.read() {
        laws.pass_on(c.from, c.piece);
    }
}

/// The barter stolen-goods veto over a snapshot of the ledgers and rules (module docs).
pub struct MwStolenVet {
    pub ledgers: StolenLedgers,
    pub rules: CrimeHostRules,
    /// The fences in force ([`fence_rules`]).
    pub fences: Arc<dyn FenceRules>,
}

/// The merchant of `sale`, as the crime core sees it.
fn merchant_of(sale: &StolenSale<'_>) -> MerchantView {
    let faction = sale.faction.as_ref().map_or("", RecordId::as_str);
    MerchantView { keys: sale.fence_keys.clone(), ..merchant_view(sale.merchant, faction) }
}

impl StolenVet for MwStolenVet {
    fn vet(&self, sale: &StolenSale<'_>, lines: &[TradeLine]) -> Result<(), DealVeto> {
        self.ledgers
            .vet_sale(&self.rules, self.fences.as_ref(), sale.player, lines, sale.held, &merchant_of(sale))
            .map_err(|r| r.to_deal_veto())
    }

    fn price(&self, sale: &StolenSale<'_>, line: &QuoteLine<'_>, plain: &dyn Fn(u32) -> i64) -> i64 {
        let pieces = SaleLine { item: line.item, before: line.before, count: line.count, held: (sale.held)(line.item) };
        self.ledgers.sale_price(&self.rules, self.fences.as_ref(), sale.player, pieces, &merchant_of(sale), plain)
    }
}

/// The vetter the trade path reads, rebuilt when the ledgers or rules change.
#[derive(Resource, Clone)]
pub struct StolenVetNow(pub Arc<MwStolenVet>);

/// Reads the fence rows of `db` and logs what came of it.
fn read_fences(world: &mut World, db: &RecordDb) {
    let refused = sf_crime_bevy::load_fences(world, db);
    for line in &refused {
        error!("crime: {line}");
    }
    info!("crime: {} fence rows ({} refused)", world.resource::<CrimeFences>().0.len(), refused.len());
}

/// Dev builds: the fence rows follow the files. A reload with record errors keeps the rows from before.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn reload_fences(mut commands: Commands, mut changed: MessageReader<RecordsChanged>, live: Option<Res<LiveRecords>>) {
    let clean = changed.read().last().is_some_and(|c| c.errors.is_empty());
    let Some(live) = live.filter(|_| clean) else { return };
    let db = live.0.clone();
    commands.queue(move |world: &mut World| read_fences(world, &db));
}

/// Publishes [`MwStolenVet`] (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn publish_vet(
    mut commands: Commands,
    ledgers: Res<StolenLedgers>,
    rules: Res<CrimeHostRules>,
    settings: Res<CrimeHostSettings>,
    fences: Res<CrimeFences>,
    now: Option<Res<StolenVetNow>>,
    rpg: Option<ResMut<Rpg>>,
) {
    let changed = ledgers.is_changed() || rules.is_changed() || settings.is_changed() || fences.is_changed();
    if now.is_some() && !changed {
        return;
    }
    let vet = Arc::new(MwStolenVet { ledgers: ledgers.clone(), rules: rules.clone(), fences: fence_rules(&rules, &settings, &fences) });
    if let Some(mut rpg) = rpg {
        rpg.stolen_vet = Some(vet.clone());
    }
    commands.insert_resource(StolenVetNow(vet));
}

/// What the host player holds of `item` (other players' inventories are not in `Rpg` yet).
fn held_by(rpg: &Rpg, player: PlayerId, item: &RecordId) -> u32 {
    if player != PlayerId::HOST {
        return 0;
    }
    u32::try_from(rpg.state.pc.loadout.count(item)).unwrap_or(u32::MAX)
}

/// Moves up to `count` pieces of `item` from the player to `merchant`'s store, stack by stack;
/// returns how many moved (0 when the store does not exist).
fn hand_back(rpg: &mut Rpg, player: PlayerId, merchant: ActorKey, item: &RecordId, count: u32) -> u32 {
    let stacks: Vec<_> =
        rpg.state.pc.loadout.inventory().stacks().iter().filter(|s| s.item == *item).map(|s| (s.id, s.count)).collect();
    let mut left = count;
    for (stack, n) in stacks {
        if left == 0 {
            break;
        }
        if let Some((_, moved)) = move_stack(&mut rpg.state, Holder::Player(player), Holder::Actor(merchant), stack, n.min(left)) {
            left -= moved.min(left);
        }
    }
    count - left
}

/// A confiscation veto moves the victim's goods back and tells the host (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn confiscate_vetoed(
    mut vetoed: MessageReader<SaleVetoed>,
    ledgers: Res<StolenLedgers>,
    rules: Res<CrimeHostRules>,
    records: Worth,
    rpg: Option<ResMut<Rpg>>,
    mut out: MessageWriter<StolenConfiscated>,
) {
    let Some(mut rpg) = rpg else {
        vetoed.clear();
        return;
    };
    for v in vetoed.read() {
        if v.reason.as_str() != CONFISCATE_LABEL {
            continue;
        }
        let merchant = merchant_view(v.merchant, v.merchant_faction.as_ref().map_or("", RecordId::as_str));
        // What the victim takes back does not depend on who is a fence.
        let verdict = ledgers.vet_sale(&rules, &sf_crime::NoFences, v.player, &v.lines, |item| held_by(&rpg, v.player, item), &merchant);
        let Err(StolenRefusal::Confiscate(goods)) = verdict else { continue };
        let mut moved = Vec::with_capacity(goods.len());
        let mut value = 0_i32;
        for g in goods {
            let n = hand_back(&mut rpg, v.player, v.merchant, &g.item, g.count);
            if n == 0 {
                continue;
            }
            let each = mw_rpg::trade_item(records.db(), &g.item).map_or(0, |i| i.value);
            value = value.saturating_add(each.saturating_mul(i32::try_from(n).unwrap_or(i32::MAX)));
            moved.push(Confiscated { item: g.item, owner: g.owner, count: n });
        }
        if moved.is_empty() {
            warn!("crime: confiscation by {:?} moved nothing (no store or no pieces)", v.merchant);
            continue;
        }
        info!("crime: {:?} took back {moved:?}", v.merchant);
        out.write(StolenConfiscated { player: v.player, merchant, goods: moved, value });
    }
}

/// The overlay owner of a dropped item's stolen lots: `[1]`, then the lots (postcard).
const STOLEN_STATE_OWNER: &str = "mw.stolen";
const STOLEN_VERSION: u8 = 1;

/// The stolen lots lie in the world with what the player drops and come back when it is taken.
pub const STOLEN_MARK: LooseMark = LooseMark { blob: STOLEN_STATE_OWNER, leave: stolen_leave, back: stolen_back, shrink: stolen_shrink };

/// One of `lying` pieces broke. A stack leaves honest copies first, so the lost piece is honest unless every piece lying
/// there is stolen: then the oldest lot loses one.
fn stolen_shrink(blob: &[u8], lying: u32) -> Vec<u8> {
    let lots: Option<Vec<(OwnerKey, Lot)>> = blob.strip_prefix(&[STOLEN_VERSION]).and_then(|b| postcard::from_bytes(b).ok());
    let Some(mut lots) = lots else { return Vec::new() };
    if lots.iter().map(|(_, l)| l.count).sum::<u32>() >= lying
        && let Some((_, oldest)) = lots.iter_mut().filter(|(_, l)| l.count > 0).min_by_key(|(_, l)| l.day)
    {
        oldest.count -= 1;
    }
    lots.retain(|(_, l)| l.count > 0);
    if lots.is_empty() { Vec::new() } else { postcard::to_extend(&lots, vec![STOLEN_VERSION]).expect("in-memory serialization") }
}

fn stolen_leave(world: &mut World, player: PlayerId, item: &RecordId, count: u32, held: u32) -> Option<Vec<u8>> {
    let mut ledgers = world.get_resource_mut::<StolenLedgers>()?;
    if ledgers.get(player)?.stolen_count(item) == 0 {
        return None;
    }
    let lots = ledgers.of_mut(player).leave(item, count, held);
    (!lots.is_empty()).then(|| postcard::to_extend(&lots, vec![STOLEN_VERSION]).expect("in-memory serialization"))
}

fn stolen_back(world: &mut World, player: PlayerId, item: &RecordId, blob: &[u8]) {
    let lots = blob.strip_prefix(&[STOLEN_VERSION]).and_then(|b| postcard::from_bytes(b).ok());
    let (Some(lots), Some(mut ledgers)) = (lots, world.get_resource_mut::<StolenLedgers>()) else {
        warn!("crime: the stolen mark of {item} is unreadable, dropped");
        return;
    };
    ledgers.of_mut(player).put_back(item, lots);
}

/// The stolen pieces the player sold leave its ledger, honest copies first as the fence's price counted them
/// ([`sf_crime::hot_pieces`]). Before [`reconcile_held`], which then finds the ledger within what is held. Classic: stolen
/// forever.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn forget_sold(mode: Res<MwStolenMode>, mut sold: MessageReader<GoodsSold>, mut ledgers: ResMut<StolenLedgers>) {
    for s in sold.read() {
        // Asked first: a write makes the barter's snapshot new ([`publish_vet`]).
        if mode.reconcile && ledgers.get(s.player).is_some_and(|l| l.stolen_count(&s.item) > 0) {
            let _ = ledgers.of_mut(s.player).leave(&s.item, s.count, s.held);
        }
    }
}

/// Modern reconcile: `HeldChanged` for each item the ledger holds more of than the player (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn reconcile_held(
    mode: Res<MwStolenMode>,
    ledgers: Res<StolenLedgers>,
    rpg: Option<Res<Rpg>>,
    mut out: MessageWriter<HeldChanged>,
) {
    if !mode.reconcile {
        return;
    }
    let (Some(rpg), Some(ledger)) = (rpg, ledgers.get(PlayerId::HOST)) else { return };
    let mut last: Option<&RecordId> = None;
    // Entries are ordered by item, then owner: one check per item.
    for (item, _, _) in ledger.iter() {
        if last == Some(item) {
            continue;
        }
        last = Some(item);
        let held = held_by(&rpg, PlayerId::HOST, item);
        if held < ledger.stolen_count(item) {
            out.write(HeldChanged { player: PlayerId::HOST, item: item.clone(), held });
        }
    }
}

/// A successful pick or probe trains the host player's Security ([`LockSkillUsed`]: the skill the
/// lock rules named, the SKIL use kind of the attempt, [`mw_crime::security_use_kind`]; `OpenMW`
/// `security.cpp:68,119`). Other players' uses wait for co-op stats.
pub fn security_uses(mut used: MessageReader<LockSkillUsed>, mut out: MessageWriter<StatCommand>) {
    for u in used.read() {
        if u.player != PlayerId::HOST {
            continue;
        }
        let op = sf_stats_bevy::sf_stats::StatOp::UseSkill {
            skill: sf_stats_bevy::sf_stats::StatIdx(u.skill.skill.0),
            use_kind: mw_crime::security_use_kind(u.skill.attempt),
            scale: 1.0,
        };
        out.write(StatCommand::new(sf_stats_bevy::sf_stats::StatOwner::Player(HOST_KEY), sf_stats_bevy::sf_stats::CauseKind::Rules, vec![op]));
    }
}
