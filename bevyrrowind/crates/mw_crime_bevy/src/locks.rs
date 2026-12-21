//! Lockpicks and probes in the player's hand (`LW11a` part 3; superfargoth `crime-locks.md` "The pick seam",
//! `crime-adapter.md` "Locks and traps (A5)").
//!
//! - **Rules** ([`sync_lock_rules`]): [`MwLockRules`] over the game's stat table and the host's bound tunables, rebuilt
//!   when either changes. Without a stat table the framework's standard rules stay.
//! - **Tools** ([`sync_lock_tools`], each fixed tick before the host): the right hand's `LOCK` or `PROB` item with its
//!   quality and uses left (its condition), and the stats the rules read, into `CrimeView::tools`; the player's user tag
//!   `holding.lockpick` / `holding.probe`, which the `pick` and `probe` verbs require (`base/records/interaction.ron`).
//! - **Wear** ([`apply_tool_wear`]): the host's `ToolWorn` sets the held piece's condition; broken or used up, that piece
//!   is gone and another of the same item in the bag is taken in hand, so the session goes on.
//! - **Records** ([`challenge_kinds`], [`trap_costs`]): the merged challenge kinds and slots; each trap spell's cost, a
//!   probe's difficulty (`security.cpp` 95-102).

use std::collections::BTreeMap;
use std::sync::Arc;

use bevy_ecs::prelude::*;
use bevy_log::warn;
use mw_crime::{MwCrimeGmst, MwLockRules, MwSecurityStats, RefLaw};
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use mw_interaction::data::{HOLDING_LOCKPICK, HOLDING_PROBE};
use mw_rpg::{ATTR_HEALTH, MwSlot, item_health};
use mw_rpg_bevy::dialogue::Rpg;
use mw_rpg_bevy::item_use::PcEquip;
use sf_crime::challenge::{ChallengeCatalog, ChallengeKindDef, ChallengeSlotDef};
use sf_crime::{StatId, StatView, Tool};
use sf_crime_bevy::{ChallengeKinds, CrimeHostRules, CrimeHostSettings, CrimeView, LockTools, ToolWorn};
use sf_ids::PlayerId;
use sf_interaction::TagId;
use sf_interaction_bevy::InteractionUser;
use sf_records::{RecordDb, RecordId};
use sf_rpg::{AttrValue, Holder, RpgCommand};
use sf_stats_bevy::sf_stats::StatTable;
use sf_stats_bevy::{StatTableRes, Stats};
use tes3::esp::{Lockpick, Probe, Spell};

use crate::MwCrimeRecords;
use crate::arrest::MwLaw;

/// The rules' name for the fatigue pool's maximum: the table has one index for the pool, the rules read two numbers.
// tunables: const (an id outside every stat table)
const FATIGUE_MAX: StatId = StatId(u16::MAX);

/// The Security stats of `table`; `None` when it lacks one.
fn security_stats(table: &StatTable) -> Option<MwSecurityStats> {
    let id = |key: &str| table.find(key).map(|i| StatId(i.0));
    Some(MwSecurityStats {
        agility: id("agility")?,
        luck: id("luck")?,
        security: id("security")?,
        fatigue: id("fatigue")?,
        fatigue_max: FATIGUE_MAX,
    })
}

/// The merged challenge records; a fallback cycle keeps the plain roll everywhere.
pub fn challenge_kinds(db: &RecordDb) -> ChallengeKinds {
    let kinds = db.iter::<ChallengeKindDef>().map(|(id, k)| (id.clone(), k.clone()));
    let slots = db.iter::<ChallengeSlotDef>().map(|(id, s)| (id.clone(), s.clone()));
    ChallengeKinds(ChallengeCatalog::new(kinds, slots).unwrap_or_else(|e| {
        warn!("crime: challenge records skipped, every lock runs the roll: {e:?}");
        ChallengeCatalog::default()
    }))
}

/// Every trap spell of `law` and its cost.
#[allow(clippy::cast_precision_loss)] // spell costs are small
pub fn trap_costs(db: &RecordDb, law: &RefLaw) -> BTreeMap<RecordId, f32> {
    let traps = law.objects.values().filter_map(|l| l.trap.source.clone());
    traps.filter_map(|t| db.get::<Spell>(&t).map(|s| s.data.cost as f32).map(|cost| (t, cost))).collect()
}

/// Morrowind's lock rules (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn sync_lock_rules(
    table: Option<Res<StatTableRes>>,
    law: Res<MwLaw>,
    settings: Res<CrimeHostSettings>,
    mut rules: ResMut<CrimeHostRules>,
) {
    let Some(table) = table else { return };
    if rules.locks.is_some() && !settings.is_changed() && !table.is_changed() {
        return;
    }
    let Some(stats) = security_stats(&table.0) else { return };
    let gmst: MwCrimeGmst = law.gmst;
    rules.locks = Some(Arc::new(MwLockRules { gmst, stats, config: settings.lock }));
}

/// The right hand's tool: whether it is a pick (else a probe).
fn held_tool(rpg: &Rpg, db: &RecordDb) -> Option<(bool, Tool)> {
    let pc = &rpg.state.pc;
    let stack = pc.loadout.inventory().get(pc.loadout.slot(MwSlot::CarriedRight.id())?)?;
    let (pick, quality, full) = if let Some(l) = db.get::<Lockpick>(&stack.item) {
        (true, l.data.quality, l.data.uses)
    } else {
        let p = db.get::<Probe>(&stack.item)?;
        (false, p.data.quality, p.data.uses)
    };
    let full = i32::try_from(full).unwrap_or(i32::MAX);
    let uses = u32::try_from(item_health(&stack.attrs, full)).unwrap_or(0);
    Some((pick, Tool { item: stack.item.clone(), quality, uses }))
}

/// The host player's tool, stats and user tags (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub fn sync_lock_tools(
    rpg: Option<Res<Rpg>>,
    records: Res<MwCrimeRecords>,
    table: Option<Res<StatTableRes>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut view: ResMut<CrimeView>,
    mut users: Query<&mut InteractionUser, With<PlayerBody>>,
) {
    let held = rpg.as_deref().and_then(|r| held_tool(r, &records.0));
    for (name, on) in [(HOLDING_LOCKPICK, matches!(held, Some((true, _)))), (HOLDING_PROBE, matches!(held, Some((false, _))))] {
        let tag = TagId::of(name);
        for mut user in users.iter_mut().filter(|u| u.tags.contains(&tag) != on) {
            if on {
                user.tags.push(tag);
            } else {
                user.tags.retain(|t| *t != tag);
            }
        }
    }
    let Some((pick, tool)) = held else {
        view.tools.remove(&PlayerId::HOST);
        return;
    };
    let mut stats = StatView::default();
    let sheet = sheets.iter().find(|(c, _)| c.key == HOST_KEY).map(|(_, s)| s);
    if let Some((table, sheet)) = table.as_ref().zip(sheet)
        && let Some(ids) = security_stats(&table.0)
        && let Some(fatigue) = table.0.find("fatigue")
    {
        let read = sheet.view(&table.0);
        for id in [ids.agility, ids.luck, ids.security] {
            stats.set(id, read.modified(sf_stats_bevy::sf_stats::StatIdx(id.0)));
        }
        stats.set(ids.fatigue, read.current(fatigue));
        stats.set(ids.fatigue_max, read.max(fatigue));
    }
    let (pick, probe) = if pick { (Some(tool), None) } else { (None, Some(tool)) };
    view.tools.insert(PlayerId::HOST, LockTools { stats, pick, probe });
}

/// The held piece's condition after a tick of picking (module docs). Other players' tools wait for co-op inventories.
pub fn apply_tool_wear(mut worn: MessageReader<ToolWorn>, equip: Option<Res<PcEquip>>, rpg: Option<ResMut<Rpg>>) {
    let Some(mut rpg) = rpg else {
        worn.clear();
        return;
    };
    for w in worn.read().filter(|w| w.player == PlayerId::HOST) {
        let pc = &mut rpg.state.pc;
        let held = pc.loadout.slot(MwSlot::CarriedRight.id());
        let Some(stack) = held.filter(|s| pc.loadout.inventory().get(*s).is_some_and(|s| s.item == w.item)) else { continue };
        let done = if w.broken || w.uses_left == 0 {
            pc.loadout.take(stack, 1).is_ok()
        } else {
            let value = Some(AttrValue::Int(i64::from(w.uses_left)));
            pc.apply(RpgCommand::SetStackAttr { holder: Holder::Player(PlayerId::HOST), stack, key: RecordId::new(ATTR_HEALTH), value }).is_ok()
        };
        if !done {
            warn!("crime: the wear of {} was not applied", w.item);
        } else if pc.loadout.slot(MwSlot::CarriedRight.id()).is_none()
            && let Some(next) = pc.loadout.inventory().stacks().iter().find(|s| s.item == w.item).map(|s| s.id)
            && let Some(Err(e)) = equip.as_ref().map(|r| r.0.equip(&mut pc.loadout, next))
        {
            warn!("crime: the next {} was not readied: {e:?}", w.item);
        }
    }
}
