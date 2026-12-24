//! Repairing one's own gear, the game's host (`docs/specs/crafting-adapter.md` "Repair by the player", slice RP2): Use on
//! a repair tool in the bag opens a session, and each try on a damaged piece costs the tool one use. The rules are
//! `mw_rpg::self_repair`, the screen `crate::self_repair_screen`.
//!
//! - **Request in, event out:** [`RepairRequest`] tries or closes; the answer is a [`RepairEvent`], kept as the session's
//!   `note` for the screen. The session stays open after a try.
//! - **For the screen:** [`bench`] of the session: the tool with its uses and quality, and the damaged pieces by name. A
//!   row's `stack` goes into [`RepairRequest::Mend`]; after a try the rows are read again, as a piece that is whole joins
//!   its like and its stack id is gone. The sounds are played here (`ui.feel` rows `self_repair.*`).
//! - **A try:** one piece is split off a stack of tools, so only that one wears; at 0 it is gone and the next of the same
//!   record in the bag is taken up. Without one the session goes on with no tool and every try is refused.
//! - **The roll** counts the tries of this run as well as the tick, because an open screen stops the tick.
//! - **Refused** ([`Refusal`]), with nothing used up: a fight, no tool, nothing to mend there. `OpenMW` asks about a fight
//!   only when the window opens; here also at each try, for a screen that does not stop the world.
//! - **A session names its tool by stack and record,** both looked at again before every use: after a load it takes up
//!   another of its kind or none, never something else.
//! - **Off** ([`ENABLED`]) until the owner has seen it: the bag offers no Repair, and using a tool does nothing.
//!
//! Behaviour from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/mwmechanics/repair.cpp` 20-113 and
//! `apps/openmw/mwworld/actionrepair.cpp`. Not yet: breaking Invisibility (`repair.cpp` 25), as for every use of an item.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_rpg::self_repair::{Attempt, Mender, Tool, attempt, mended, tool};
use mw_rpg::{ATTR_HEALTH, Damaged, damaged};
use mw_stats::attr;
use sf_effects_bevy::sf_effects::{RollSeed, roll};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, InventoryError, Loadout, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTick, Stats};
use sf_tunables_bevy::TunablesAppExt;
use sf_tunables_bevy::sf_tunables::{AnyDef, Def, Lifetime, Net, Scope, Source, def};
use sf_ui_bevy::ScreenStackRes;
use sf_ui_bevy::motion::UiFeelEvent;
use sf_ui_screens::{InventoryOutcome, ScreenSystems, SheetRowChosen};

use crate::alchemy::percent;
use crate::dialogue::{Rpg, gmst_text};
use crate::fight_gate::FightGate;
use crate::inventory::ItemRecords;
use crate::self_repair_screen::SELF_REPAIR;
use crate::stats::MwStats;
use crate::window_work::{WindowWork, came};

/// Salt bit of a repair's rolls, apart from a brew's, a drink's and a meal's.
const REPAIR_SEED_SALT: u64 = 1 << 60; // tunables: const (seed layout)

/// The ESM index of the Armorer skill.
const ARMORER: usize = 1; // tunables: const (ESM skill order, `mw_stats::SKILLS`)

/// The skill's use for a repair (`loadskil.hpp` 74: `Armorer_Repair`).
const ARMORER_REPAIR: u8 = 0; // tunables: const (ESM order of a skill's uses)

/// The variable a repaired item's script reads (`repair.cpp` 70).
const ON_PC_REPAIR: &str = "onpcrepair";

/// `self_repair.enabled`: a repair tool in the bag can be used.
pub const ENABLED: Def<bool> = def!(bool "self_repair.enabled" = false)
    .help("Hammers and prongs in the bag repair the player's weapons and armour; off: they cannot be used")
    .source(Source::Reference("OpenMW ca5e2576 mwmechanics/repair.cpp; off until the owner's look"))
    .scope(Scope::Dev)
    .net(Net::Gameplay)
    .lifetime(Lifetime::Live);

/// The tunables of the player's own repairs (the game catalog lists them).
pub const TUNABLES: &[&dyn AnyDef] = &[&ENABLED];

/// The tunables' live values.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SelfRepairSettings {
    pub enabled: bool,
}

/// A player's session opens with that tool ([`RepairDoor`]).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepairOpen {
    pub player: PlayerId,
    pub tool: StackId,
}

/// What the player asks of the open session.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairRequest {
    /// One try on this stack of the bag.
    Mend(StackId),
    Close,
}

/// Why there was no try; nothing is used up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Fighting,
    NoTool,
    /// The stack is gone, whole or nothing that can be mended.
    NothingToMend,
    /// The log says why (no player sheet).
    Impossible,
}

/// What came of a request.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub enum RepairEvent {
    Refused(Refusal),
    Tried {
        item: RecordId,
        /// The stack that holds the piece now.
        stack: StackId,
        /// The condition points it got back; `None`: the try failed.
        points: Option<i32>,
        /// This tool was used up.
        tool_gone: Option<RecordId>,
    },
}

/// The open session; [`RepairSession::open`] is `None` while nobody repairs.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct RepairSession {
    pub open: Option<Repairing>,
    /// Tries so far this run (module docs).
    tries: u32,
}

/// One player at work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repairing {
    /// The tool's stack; read it through [`bench`].
    tool: StackId,
    kind: RecordId,
    /// What came of the last request.
    pub note: Option<RepairEvent>,
}

/// What the player has before them.
#[derive(Clone, Debug, PartialEq)]
pub struct Bench<'a> {
    pub tool: Option<(StackId, &'a RecordId, Tool)>,
    pub rows: Vec<Damaged<'a>>,
}

/// The session's tool and the damaged pieces in `loadout`, as they are now.
#[must_use]
pub fn bench<'a>(db: &RecordDb, loadout: &'a Loadout, session: &Repairing) -> Bench<'a> {
    let stacks = loadout.inventory().stacks();
    let held = stacks.iter().find(|s| s.id == session.tool && s.item == session.kind);
    let found = held.or_else(|| stacks.iter().find(|s| s.item == session.kind));
    Bench { tool: found.and_then(|s| Some((s.id, &s.item, tool(db, &s.item, &s.attrs)?))), rows: damaged(db, loadout) }
}

/// After the item use (`inventory_ui::add`).
pub fn add(app: &mut App) {
    app.init_resource::<SelfRepairSettings>()
        .init_resource::<RepairSession>()
        .register_tunables(TUNABLES)
        .add_message::<RepairOpen>()
        .add_message::<RepairRequest>()
        .add_message::<RepairEvent>()
        .add_message::<UiFeelEvent>()
        .add_message::<StatCommand>()
        .add_message::<SheetRowChosen>()
        .configure_sets(Update, WindowWork::SelfRepair.run_if(at_work))
        .add_systems(
            Update,
            (open_session, apply_requests)
                .chain()
                .after(crate::item_use::apply_item_use)
                .after(ScreenSystems::Input)
                .before(crate::inventory_ui::sync_open)
                .in_set(WindowWork::SelfRepair),
        );
    let _ = app.add_tunable(&ENABLED).bind_resource(|s: &mut SelfRepairSettings, v| s.enabled = v);
}

/// Whether the window's systems, the screen's too, have something to do: a session or its screen is there, or something came
/// for them ([`crate::window_work`]).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn at_work(
    session: Res<RepairSession>,
    stack: Option<Res<ScreenStackRes>>,
    mut asks: MessageReader<RepairOpen>,
    mut chosen: MessageReader<SheetRowChosen>,
    mut requests: MessageReader<RepairRequest>,
) -> bool {
    let asked = came(&mut asks) | came(&mut chosen) | came(&mut requests);
    asked || session.open.is_some() || stack.is_some_and(|s| s.0.is_open(SELF_REPAIR))
}

/// Who may start repairing: `item_use` asks it when the player uses a tool.
#[derive(SystemParam)]
pub struct RepairDoor<'w, 's> {
    settings: Option<Res<'w, SelfRepairSettings>>,
    fight: FightGate<'w, 's>,
    opened: MessageWriter<'w, RepairOpen>,
}

impl RepairDoor<'_, '_> {
    #[must_use]
    pub fn enabled(&self) -> bool {
        self.settings.as_ref().is_some_and(|s| s.enabled)
    }

    /// Opens a session for `player` with `tool`, unless somebody is fighting them.
    pub fn open(&mut self, db: &RecordDb, player: PlayerId, tool: StackId) -> InventoryOutcome {
        if self.fight.fighting() {
            return InventoryOutcome::Refused(gmst_text(db, "sInventoryMessage2", "self-repair-refuse-combat"));
        }
        self.opened.write(RepairOpen { player, tool });
        InventoryOutcome::Used
    }
}

/// A [`RepairOpen`] of the host player starts a session; one that is open goes on (Use repeats while held).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn open_session(mut asks: MessageReader<RepairOpen>, rpg: Option<Res<Rpg>>, mut session: ResMut<RepairSession>) {
    let Some(rpg) = rpg else { return asks.clear() };
    for ask in asks.read().filter(|a| a.player == PlayerId::HOST) {
        if session.open.is_none()
            && let Some(stack) = rpg.state.pc.loadout.inventory().get(ask.tool)
        {
            session.open = Some(Repairing { tool: ask.tool, kind: stack.item.clone(), note: None });
        }
    }
}

/// Where a try leaves its marks.
#[derive(SystemParam)]
pub struct RepairOut<'w> {
    events: MessageWriter<'w, RepairEvent>,
    stats: MessageWriter<'w, StatCommand>,
    feel: MessageWriter<'w, UiFeelEvent>,
}

/// Host side of [`RepairRequest`] (module docs). Requests without a session do nothing.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn apply_requests(
    mut requests: MessageReader<RepairRequest>,
    records: Option<Res<ItemRecords>>,
    rpg: Option<ResMut<Rpg>>,
    mut session: ResMut<RepairSession>,
    stats: Option<Res<MwStats>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    tick: Option<Res<StatTick>>,
    fight: FightGate,
    mut out: RepairOut,
) {
    let (Some(records), Some(mut rpg)) = (records, rpg) else { return requests.clear() };
    let sheet = sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s);
    for request in requests.read() {
        let Some(mut at) = session.open.take() else { continue };
        let RepairRequest::Mend(stack) = *request else { continue };
        let event = match stats.as_deref().zip(sheet) {
            None => {
                warn!("repair: no stats or no player sheet");
                RepairEvent::Refused(Refusal::Impossible)
            }
            Some(_) if fight.fighting() => RepairEvent::Refused(Refusal::Fighting),
            Some((stats, sheet)) => {
                let seed = (u64::from(tick.as_ref().map_or(0, |t| t.0)) << 32) | REPAIR_SEED_SALT | u64::from(session.tries);
                let throw = percent(roll(RollSeed(seed), 0, 0));
                let mult = stats.gmst.repair_amount_mult;
                let event = mend(&records.0, &mut rpg.state.pc.loadout, &mut at, stack, |quality| {
                    attempt(&mender(stats, sheet), quality, mult, throw)
                });
                if matches!(event, RepairEvent::Tried { .. }) {
                    session.tries = session.tries.wrapping_add(1);
                }
                event
            }
        };
        if let RepairEvent::Tried { item, stack, points, tool_gone } = &event {
            info!("repair {item}: {points:?} points with {}, used up {}", at.kind, tool_gone.is_some());
            if points.is_some() {
                rpg.set_carried_local(*stack, &RecordId::new(ON_PC_REPAIR), 1.0);
                if let Some(stats) = &stats {
                    let used = StatOp::UseSkill { skill: stats.table.idx.skills[ARMORER], use_kind: ARMORER_REPAIR, scale: 1.0 };
                    out.stats.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![used]));
                }
            }
            // content: code (an action; its sound is a `ui.feel` row)
            out.feel.write(UiFeelEvent::new(if points.is_some() { "self_repair.mended" } else { "self_repair.failed" }, None));
            if tool_gone.is_some() && bench(&records.0, &rpg.state.pc.loadout, &at).tool.is_some() {
                // content: code (an action; its sound is a `ui.feel` row)
                out.feel.write(UiFeelEvent::new("self_repair.next_tool", None));
            }
        }
        at.note = Some(event.clone());
        session.open = Some(at);
        out.events.write(event);
    }
}

/// One try on `stack`: the piece first, then the use of the tool.
fn mend(db: &RecordDb, loadout: &mut Loadout, at: &mut Repairing, stack: StackId, attempt: impl Fn(f32) -> Attempt) -> RepairEvent {
    let now = bench(db, loadout, at);
    let Some((held, _, tool)) = now.tool else { return RepairEvent::Refused(Refusal::NoTool) };
    let Some(piece) = now.rows.iter().find(|d| d.stack == stack).copied() else {
        return RepairEvent::Refused(Refusal::NothingToMend);
    };
    let item = piece.item.clone();
    let points = match attempt(tool.quality) {
        Attempt::Failed => None,
        Attempt::Mended(points) => Some(points.min(piece.max - piece.condition)),
    };
    let after = points.map(|p| mended(piece.condition, piece.max, p));
    let used = wear_tool(loadout, held, tool.uses);
    let tool_gone = match used {
        Ok(left) => {
            // Taken up again only where [`bench`] finds one.
            at.tool = left.unwrap_or(held);
            left.is_none().then(|| at.kind.clone())
        }
        Err(e) => {
            warn!("repair: {held:?}: {e:?}");
            return RepairEvent::Refused(Refusal::Impossible);
        }
    };
    let stack = match after.map(|value| loadout.set_attr(stack, health(), value.map(|v| AttrValue::Int(v.into())))) {
        Some(Ok(now)) => now,
        Some(Err(e)) => {
            warn!("repair {item}: {e:?}");
            stack
        }
        None => stack,
    };
    RepairEvent::Tried { item, stack, points, tool_gone }
}

/// One use off one piece of `tool`: the stack that piece is in now, `None` when it was its last use.
fn wear_tool(loadout: &mut Loadout, tool: StackId, uses: i32) -> Result<Option<StackId>, InventoryError> {
    if uses <= 1 {
        return loadout.take(tool, 1).map(|_| None);
    }
    let many = loadout.inventory().get(tool).is_some_and(|s| s.count > 1);
    let one = if many { loadout.split(tool, 1)? } else { tool };
    loadout.set_attr(one, health(), Some(AttrValue::Int(i64::from(uses - 1)))).map(Some)
}

fn health() -> RecordId {
    RecordId::new(ATTR_HEALTH)
}

fn mender(stats: &MwStats, sheet: &Stats) -> Mender {
    let (view, idx) = (sheet.view(&stats.table.table), &stats.table.idx);
    Mender {
        strength: view.modified(idx.attributes[attr::STRENGTH]),
        luck: view.modified(idx.attributes[attr::LUCK]),
        armorer: view.modified(idx.skills[ARMORER]),
        fatigue_term: view.modified(idx.fatigue_term),
    }
}
