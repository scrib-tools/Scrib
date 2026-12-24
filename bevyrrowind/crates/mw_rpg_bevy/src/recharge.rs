//! Recharging with a soul gem (crafting-adapter.md "Recharge"): Use on a filled gem in the bag opens a list of the items
//! whose charge is short; choosing one spends the gem on it. Off with [`crate::cast::souls::ENABLED`], as filling gems is.
//!
//! - **The door** ([`RechargeDoor`], asked by `item_use`): not while someone fights the player, not with an empty gem.
//! - **The list** is `sf_ui_screens::list_screen` rows, read from the bag each frame; the world waits.
//! - **Request in, event out:** [`RechargeRequest`] names two stacks, the host looks at both again, rolls, and answers
//!   with [`Recharged`]. Won or lost the gem is spent and Enchant is trained ([`mw_effects::recharged`]).
//! - **The next gem:** the window goes on with another that holds the same soul, and closes when there is none.
//!
//! Ported from `OpenMW` `ca5e2576bfeb8fa64b53fdc8a31fefc360decc2f` `apps/openmw/`: `mwmechanics/recharge.cpp` `rechargeItem`
//! 39-108, `mwworld/actionsoulgem.cpp` 21-54, `mwgui/recharge.cpp`. Not as there: no dialog that asks for enchanting or
//! recharging (enchanting is not built), and Invisibility is not broken.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use bevy_log::{info, warn};
use mw_effects::RechargeIn;
use mw_game_core::player::{HOST_KEY, PlayerCharacter};
use mw_stats::attr;
use mw_walkers_bevy::physics::Dead;
use sf_ai::PerceptTarget;
use sf_ai_bevy::{AiActor, AiHostilities};
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_effects_bevy::sf_effects::{RollSeed, roll};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ItemStack, PlayerId, StackId};
use sf_stats_bevy::sf_stats::{CauseKind, StatOp, StatOwner};
use sf_stats_bevy::{StatCommand, StatTick, Stats};
use sf_ui_bevy::{ScreenStackRes, Toasts, UiLocalizer, UiRegistryRes, UiScreenRoot};
use sf_ui_inventory::InventoryData;
use sf_ui_screens::{DetailBlock, DetailLine, InventoryOutcome, ListDetail, ListGroup, ListPicture, ListRow, ListRowChosen, ListScreen, ListScreenModel, ScreenSystems};
use tes3::esp::Creature;

use crate::cast::items::{charge_of, item_name, magic_of, spend_charge};
use crate::cast::readied::Readied;
use crate::cast::souls::SoulSettings;
use crate::dialogue::{Rpg, gmst_text};
use crate::inventory::ItemRecords;
use crate::inventory_ui::carry_info;
use crate::item_magic::ItemMagic;
use crate::magic_window::{charge_text, number, say};
use crate::stats::MwStats;
use crate::window_work::{WindowWork, came};
use crate::worn::Enchantments;

/// The window's screen id (`records/screens.ron`).
pub const RECHARGE: &str = "recharge";

/// `Enchant_Recharge`, the SKIL use kind (`components/esm3/loadskil.hpp`).
// tunables: const (record format fact)
const USE_RECHARGE: u8 = 0;

/// Salt bit of a try's seed, apart from the other rolls of its tick.
const RECHARGE_SEED_SALT: u64 = 1 << 28;

/// Opens the list for a filled gem of the bag ([`RechargeDoor`]).
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RechargeOpen {
    pub player: PlayerId,
    pub gem: StackId,
}

/// Spend one piece of `gem` on `item`.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct RechargeRequest {
    pub player: PlayerId,
    pub gem: StackId,
    pub item: StackId,
}

/// A gem was spent.
#[derive(Message, Clone, Debug, PartialEq)]
pub struct Recharged {
    pub player: PlayerId,
    pub item: RecordId,
    pub gem: RecordId,
    /// The charge the item got; `None`: the try failed.
    pub gained: Option<f32>,
    /// It was the last gem with this soul.
    pub last: bool,
}

/// The gem in use while the window is open, and the tries of this run (the open window stops the tick, so the rolls of two
/// tries would be one).
#[derive(Resource, Clone, Copy, Debug, Default)]
struct Session {
    gem: Option<StackId>,
    tries: u32,
}

/// Registers the window (after the item use, the magic and the records).
pub fn add(app: &mut App) {
    mw_boot_bevy::ui_screens::add(app);
    app.init_resource::<Session>()
        .init_resource::<SoulSettings>()
        .add_message::<RechargeOpen>()
        .add_message::<RechargeRequest>()
        .add_message::<Recharged>()
        .add_message::<ListRowChosen>()
        .add_message::<PlaySound>()
        .add_message::<StatCommand>();
    app.add_systems(
        Update,
        (open, pick, apply_recharges, tell, refresh)
            .chain()
            .after(ScreenSystems::Input)
            .after(crate::item_use::apply_item_use)
            .before(crate::inventory_ui::sync_open)
            .before(ScreenSystems::Sync)
            .in_set(WindowWork::Recharge)
            .run_if(at_work),
    );
}

/// Whether the group has something to do: the list or its gem is there, or something came for it
/// ([`crate::window_work`]). Without what the systems read, nothing runs and no message counts as read.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn at_work(
    (stack, registry, rpg): (Option<Res<ScreenStackRes>>, Option<Res<UiRegistryRes>>, Option<Res<Rpg>>),
    (records, magic, readied): (Option<Res<ItemRecords>>, Option<Res<Enchantments>>, Option<Res<Readied>>),
    session: Res<Session>,
    mut asks: MessageReader<RechargeOpen>,
    mut chosen: MessageReader<ListRowChosen>,
    mut requests: MessageReader<RechargeRequest>,
    mut done: MessageReader<Recharged>,
) -> bool {
    let (Some(stack), Some(_), Some(_), Some(_), Some(_), Some(_)) = (stack, registry, rpg, records, magic, readied) else { return false };
    let asked = came(&mut asks) | came(&mut chosen) | came(&mut requests) | came(&mut done);
    asked || session.gem.is_some() || stack.0.is_open(RECHARGE)
}

/// Who may start: `item_use` asks it when the player uses a gem.
#[derive(SystemParam)]
pub struct RechargeDoor<'w, 's> {
    settings: Option<Res<'w, SoulSettings>>,
    hostilities: Option<Res<'w, AiHostilities>>,
    actors: Query<'w, 's, &'static AiActor, Without<Dead>>,
    opened: MessageWriter<'w, RechargeOpen>,
}

impl RechargeDoor<'_, '_> {
    /// Whether using `stack` is this module's matter: it is a gem, and gems do something.
    pub(crate) fn takes(&self, db: &RecordDb, stack: &ItemStack) -> bool {
        self.settings.as_ref().is_some_and(|s| s.enabled) && mw_rpg::gem_capacity(db, &stack.item).is_some()
    }

    /// Opens the list for `gem`, or says why not.
    pub(crate) fn open(&mut self, db: &RecordDb, player: PlayerId, gem: &ItemStack) -> InventoryOutcome {
        let refused = |gmst: &str, key: &str| InventoryOutcome::Refused(gmst_text(db, gmst, key));
        let host = PerceptTarget::Player(HOST_KEY);
        if self.hostilities.as_ref().is_some_and(|h| self.actors.iter().any(|a| h.hostile(a.0, host))) {
            return refused("sInventoryMessage5", "recharge-refuse-combat");
        }
        if soul_in(db, gem).is_none() {
            return refused("sNotifyMessage32", "recharge-refuse-empty");
        }
        self.opened.write(RechargeOpen { player, gem: gem.id });
        InventoryOutcome::Used
    }
}

/// The soul in a gem: its creature and size.
fn soul_in<'a>(db: &RecordDb, gem: &'a ItemStack) -> Option<(&'a RecordId, u32)> {
    let creature = mw_rpg::soul_of(&gem.attrs)?;
    Some((creature, mw_rpg::soul_size(db, creature)?))
}

/// The list over the bag it was asked from.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn open(
    mut commands: Commands,
    mut asks: MessageReader<RechargeOpen>,
    mut session: ResMut<Session>,
    mut stack: ResMut<ScreenStackRes>,
    registry: Res<UiRegistryRes>,
) {
    let Some(ask) = asks.read().filter(|a| a.player == PlayerId::HOST).last() else { return };
    if stack.0.is_open(RECHARGE) {
        return;
    }
    match stack.0.push(&registry.0, RECHARGE) {
        Ok(_) => {
            commands.spawn((UiScreenRoot(RECHARGE.into()), ListScreen::default()));
            session.gem = Some(ask.gem);
        }
        Err(e) => warn!("recharge window: {e:?}"),
    }
}

/// A chosen row → [`RechargeRequest`].
fn pick(mut chosen: MessageReader<ListRowChosen>, session: Res<Session>, mut out: MessageWriter<RechargeRequest>) {
    for row in chosen.read().filter(|m| m.screen.as_str() == RECHARGE) {
        if let (Some(gem), Ok(item)) = (session.gem, row.key.parse()) {
            out.write(RechargeRequest { player: PlayerId::HOST, gem, item: StackId(item) });
        }
    }
}

/// The player's part of a try.
fn skill_of(stats: &MwStats, sheet: &Stats) -> Option<RechargeIn> {
    let (table, idx) = (&stats.table.table, &stats.table.idx);
    let view = sheet.view(table);
    Some(RechargeIn {
        enchant: view.modified(table.find("enchant")?),
        intelligence: view.modified(idx.attributes[attr::INTELLIGENCE]),
        luck: view.modified(idx.attributes[attr::LUCK]),
        fatigue_term: view.modified(idx.fatigue_term),
        soul: 0,
        roll: 0,
    })
}

/// Host side of [`RechargeRequest`] (module docs). Nothing is spent on a full item or from an empty gem.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn apply_recharges(
    mut requests: MessageReader<RechargeRequest>,
    (records, magic, stats): (Res<ItemRecords>, Res<Enchantments>, Option<Res<MwStats>>),
    tick: Option<Res<StatTick>>,
    settings: Res<SoulSettings>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    mut session: ResMut<Session>,
    mut rpg: ResMut<Rpg>,
    mut readied: ResMut<Readied>,
    mut commands: MessageWriter<StatCommand>,
    mut out: MessageWriter<Recharged>,
) {
    for request in requests.read().filter(|r| settings.enabled && r.player == PlayerId::HOST) {
        let sheet = sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s);
        let Some((stats, caster)) = stats.as_ref().and_then(|s| Some((s, skill_of(s, sheet?)?))) else {
            warn!("recharge: no player sheet");
            continue;
        };
        let loadout = &mut rpg.state.pc.loadout;
        let of = |stack| loadout.inventory().get(stack).cloned();
        let (Some(gem), Some(item)) = (of(request.gem), of(request.item)) else { continue };
        let Some((_, soul)) = soul_in(&records.0, &gem) else { continue };
        let Some(magic) = magic_of(&records.0, &magic.0, &item.item) else { continue };
        let max = magic.max_charge;
        let Some(had) = charge_of(magic, &item.attrs).filter(|left| *left < max) else { continue };

        session.tries = session.tries.wrapping_add(1);
        let seed = RollSeed((u64::from(tick.as_ref().map_or(0, |t| t.0)) << 32) | RECHARGE_SEED_SALT | u64::from(session.tries & 0xFFFF));
        let gained = mw_effects::recharged(&RechargeIn { soul, roll: percent(roll(seed, 0, 0)), ..caster });
        if let Err(e) = mw_rpg::spend_gem(&records.0, loadout, gem.id) {
            warn!("recharge: {}: {e:?}", gem.item);
            continue;
        }
        if let Some(gained) = gained {
            // One piece of a stack: the others keep what they have.
            match spend_charge(loadout, item.id, -gained, max) {
                Ok(now) => readied.item_moved(item.id, now),
                Err(e) => warn!("recharge: {}: {e:?}", item.item),
            }
        }
        let twin = loadout.inventory().stacks().iter().find(|s| s.is_same_kind(&gem.item, &gem.attrs)).map(|s| s.id);
        session.gem = twin;
        if let Some(skill) = stats.table.table.find("enchant") {
            let op = StatOp::UseSkill { skill, use_kind: USE_RECHARGE, scale: 1.0 };
            commands.write(StatCommand::new(StatOwner::Player(HOST_KEY), CauseKind::Rules, vec![op]));
        }
        info!("recharge: {} with {} ({soul}): {gained:?}", item.item, gem.item);
        out.write(Recharged { player: request.player, item: item.item, gem: gem.item, gained: gained.map(|g| g.min(max - had)), last: twin.is_none() });
    }
}

/// A roll in [0, 1) as 0 to 99 (`Misc::Rng::roll0to99`).
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "a roll in [0, 1) times 100")]
fn percent(roll: f32) -> u32 {
    ((roll * 100.0) as u32).min(99)
}

/// What came of it, in words and sound.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn tell(
    mut done: MessageReader<Recharged>,
    records: Res<ItemRecords>,
    localizer: Option<Res<UiLocalizer>>,
    mut toasts: Option<ResMut<Toasts>>,
    mut sounds: MessageWriter<PlaySound>,
) {
    let l = localizer.as_deref().map(|l| &l.0);
    for event in done.read() {
        let family = mw_rpg::gem_family(&records.0, &event.gem);
        if let Some(cue) = family.and_then(|g| if event.gained.is_some() { &g.restored } else { &g.failed }.clone()) {
            sounds.write(PlaySound { cue, at: SoundAt::Listener });
        }
        let Some(toasts) = toasts.as_mut() else { continue };
        let item = item_name(&records.0, &event.item).unwrap_or_else(|| event.item.to_string());
        toasts.push(match event.gained {
            Some(points) => say(l, "recharge-done", &[("item", item.into()), ("points", number(points))]),
            None => say(l, "recharge-failed", &[("item", item.into())]),
        });
        if event.last {
            let gem = crate::inventory_ui::item_info(&records.0, &event.gem).name;
            toasts.push(gmst_text(&records.0, "sNotifyMessage51", &say(l, "recharge-last-gem", &[])).replace("%s", &gem));
        }
    }
}

/// The open list follows the bag; without a gem it closes.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn refresh(
    (records, table): (Res<ItemRecords>, Res<Enchantments>),
    (settings, magic): (Res<SoulSettings>, ItemMagic),
    rpg: Res<Rpg>,
    localizer: Option<Res<UiLocalizer>>,
    mut session: ResMut<Session>,
    mut stack: ResMut<ScreenStackRes>,
    mut screens: Query<(&UiScreenRoot, &mut ListScreen)>,
) {
    if session.gem.is_none() && !stack.0.is_open(RECHARGE) {
        return;
    }
    let bag = rpg.state.pc.loadout.inventory();
    let gem = session.gem.filter(|_| settings.enabled && stack.0.is_open(RECHARGE)).and_then(|g| bag.get(g));
    let Some((gem, (creature, soul))) = gem.and_then(|g| Some((g, soul_in(&records.0, g)?))) else {
        session.gem = None;
        stack.0.close(RECHARGE);
        return;
    };
    let (db, l) = (&*records.0, localizer.as_deref().map(|l| &l.0));
    let picture = |item: &RecordId| Some(ListPicture::of(&carry_info(db, &InventoryData::default(), item)));
    let whose = db.get::<Creature>(creature).map(|c| c.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| creature.to_string());
    let spent = DetailLine {
        picture: picture(&gem.item),
        name: crate::inventory_ui::item_info(db, &gem.item).name,
        value: say(l, "recharge-gems-left", &[("count", gem.count.into())]),
        about: say(l, "recharge-soul", &[("soul", whose.into()), ("size", soul.into())]),
        ..DetailLine::default()
    };
    let spent = DetailBlock { title: say(l, "recharge-gem", &[]), lines: vec![spent] };
    let short = |s: &ItemStack| {
        let kind = magic_of(db, &table.0, &s.item)?;
        let left = charge_of(kind, &s.attrs).filter(|left| *left < kind.max_charge)?;
        let value = charge_text(l, left, kind.max_charge);
        let charge = DetailLine {
            name: say(l, "magic-fact-charge", &[]),
            value: value.clone(),
            fraction: Some((left / kind.max_charge).clamp(0.0, 1.0)),
            ..DetailLine::default()
        };
        let (aside, effects) = magic.detail(s).unwrap_or_default();
        let blocks = vec![DetailBlock { title: String::new(), lines: vec![charge] }, spent.clone(), effects];
        Some(ListRow {
            key: s.id.0.to_string(),
            picture: picture(&s.item),
            name: item_name(db, &s.item).unwrap_or_else(|| s.item.to_string()),
            value,
            detail: ListDetail { blocks, aside, ..ListDetail::default() },
            ..ListRow::default()
        })
    };
    let rows = bag.stacks().iter().filter_map(short).collect();
    let model = ListScreenModel {
        title: say(l, "recharge-title", &[]),
        about: say(l, "recharge-about", &[]),
        groups: vec![ListGroup { title: say(l, "recharge-items", &[]), value_title: say(l, "magic-fact-charge", &[]), rows }],
        empty: say(l, "recharge-none", &[]),
        rest: ListDetail { blocks: vec![spent.clone()], ..ListDetail::default() },
        act: say(l, "recharge-act", &[]),
    };
    for (_, mut screen) in screens.iter_mut().filter(|(root, _)| root.0.as_str() == RECHARGE) {
        if screen.model != model {
            screen.model = model.clone();
        }
    }
}
