//! The game's bash inputs (`IN37c3`; interaction-adapter.md "Bashing (IN37c)"): the shell
//! (`sf_interaction_bevy` `bash.rs`) queues and lands blows; this module fills its two host inputs.
//!
//! - **Rules** ([`BashSettings`] -> `InteractionBashRules`): every `mw.rules.interaction.bash*`
//!   tunable bound live, turned into the shell's rules by `mw_interaction::bash_rules` with GMST
//!   `fWeaponDamageMult` (the wear per force) whenever a tunable changes.
//! - **Blows** (`BashBlows`): each frame (`Update`, before `BashSystems::Press`) the host player's
//!   blow from its sheet's modified Strength, the `PlayerAvatar`'s `CharacterReadiness` and the
//!   loadout's `CarriedRight` weapon (`mw_interaction::blow`: a drawn unbroken melee weapon, else
//!   fists); when it differs from the last, `BashBlows` becomes a closure giving it to the host
//!   player and `None` to anyone else (NPC bashing is the AI lane's, later). The switch off gives
//!   `None` to everyone, so no blow runs.
//! - Known gap (adapter spec): nothing fills the player's `CarriedRight` yet (the held weapon is
//!   `mw_actors_bevy::held::EquippedHeld`), so a live bash is fists until an equip screen writes the slot.
//!
//! **Applying `Bashed`** (`IN37c4`; `FixedUpdate`, after `BashSystems::Land`): each landed blow of
//! the host player ([`apply_bashed`]; anyone else's changes nothing here) costs the player health
//! (`self_damage`, never below 1), wears the `CarriedRight` weapon (`wear_points`; unequipped at 0)
//! and breaks fragile contents of a bashed container (each fragile stack keeps
//! `kept_count(count, risk, spill_draw(seed, index, 0))`, broken pieces vanish). Lock hit points stay
//! crime's. Nothing is saved here: health, condition and the store save with their owners.
//!
//! This crate sees the sheet, the loadout and the GMSTs; `mw_interaction_bevy` does not depend on it.

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemState;
use bevy_log::debug;
use mw_game_core::player::{HOST_KEY, PlayerAvatar, PlayerCharacter};
use mw_interaction::breakable::draw;
use mw_interaction::{BashParams, BlowFacts, HeldWeapon, RecordClass, bash_rules, blow, fragile, kept_count, spill_draw, wear_points};
use mw_rpg::{ATTR_HEALTH, MwSlot, item_health};
use mw_scripts_bevy::ActivePlacements;
use mw_stats::{MwGmst, attr};
use sf_character::Readiness;
use sf_character_bevy::CharacterReadiness;
use sf_interaction_bevy::sf_interaction::{self, Blow, UserKey};
use sf_interaction_bevy::{BashBlows, BashSystems, Bashed, InteractionBashRules};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{ActorKey, AttrValue, CharacterRpg, Holder, PlayerId, RpgCommand};
use sf_stats_bevy::sf_stats::{Cause, CauseKind, StatOp};
use sf_stats_bevy::{PendingStatEvents, StatRules, StatTick, Stats};
use tes3::esp::{Alchemy, Container, MiscItem, Weapon};

use crate::dialogue::{Rpg, WorldSheets};
use crate::inventory::{container_store, player_level};
use crate::stats::MwStats;

/// The host player's claim key (the shell's `PLAYER_USER`).
pub const PLAYER_USER: UserKey = UserKey::Player(HOST_KEY);

/// The bash tunables (`mw.rules.interaction.bash*`), bound live.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq)]
pub struct BashSettings(pub BashParams);

type FloatDef = sf_tunables_bevy::Def<f32>;
/// The [`BashParams`] field a float tunable sets.
type FieldOf = fn(&mut BashParams) -> &mut f32;

/// Registers the bash inputs (host; the app calls it beside the breakables' hook).
pub fn add(app: &mut App) {
    bind_settings(app);
    app.add_systems(
        Update,
        (sync_rules.run_if(resource_changed::<BashSettings>), refresh_blow).chain().before(BashSystems::Press),
    );
    app.add_message::<Bashed>().add_systems(FixedUpdate, apply_bashed.after(BashSystems::Land));
}

/// Binds every `mw.rules.interaction.bash*` tunable to [`BashSettings`].
fn bind_settings(app: &mut App) {
    use mw_interaction::tunables as t;
    use sf_tunables_bevy::TunablesAppExt;
    app.init_resource::<BashSettings>();
    let _ = app.add_tunable(&t::BASH).bind_resource(|s: &mut BashSettings, v| s.0.enabled = v);
    let floats: [(&FloatDef, FieldOf); 9] = [
        (&t::BASH_BLUNT, |p| &mut p.blunt),
        (&t::BASH_BLADE, |p| &mut p.blade),
        (&t::BASH_HAND, |p| &mut p.hand),
        (&t::BASH_THRESHOLD_METAL, |p| &mut p.threshold_metal),
        (&t::BASH_THRESHOLD_STONE, |p| &mut p.threshold_stone),
        (&t::BASH_SELF_PER_FORCE, |p| &mut p.self_per_force),
        (&t::BASH_CONTENTS_RISK_PER_FORCE, |p| &mut p.contents_risk_per_force),
        (&t::BASH_CONTENTS_RISK_MAX, |p| &mut p.contents_risk_max),
        (&t::BASH_FIST_FORCE, |p| &mut p.fist_force),
    ];
    for (def, field) in floats {
        let _ = app.add_tunable(def).bind_resource(move |s: &mut BashSettings, v| *field(&mut s.0) = v);
    }
}

/// The GMSTs: the content's snapshot, vanilla without stats.
fn gmst(stats: Option<&MwStats>) -> MwGmst {
    stats.map_or_else(MwGmst::vanilla, |s| s.gmst.clone())
}

/// The shell's rules from the live settings (module docs, "Rules").
fn sync_rules(settings: Res<BashSettings>, stats: Option<Res<MwStats>>, rules: Option<ResMut<InteractionBashRules>>) {
    let Some(mut rules) = rules else { return };
    let fresh = bash_rules(&settings.0, gmst(stats.as_deref()).weapon_damage_mult);
    if rules.0 != fresh {
        rules.0 = fresh;
    }
}

/// The right hand's melee facts of `pc` (`None`: empty, or not a `WEAP` record).
#[must_use]
pub fn held_weapon(pc: &CharacterRpg, db: &RecordDb) -> Option<HeldWeapon> {
    let stack = pc.loadout.inventory().get(pc.loadout.slot(MwSlot::CarriedRight.id())?)?;
    let w = db.get::<Weapon>(&stack.item)?;
    let d = &w.data;
    let max_condition = i32::from(d.health);
    Some(HeldWeapon {
        kind: d.weapon_type,
        best_max: f32::from(d.chop_max.max(d.slash_max).max(d.thrust_max)),
        condition: item_health(&stack.attrs, max_condition),
        max_condition,
    })
}

/// The host player's blow now (`None`: bashing off, or no player sheet).
fn player_blow(world_facts: &PlayerFacts<'_>, settings: &BashParams) -> Option<Blow> {
    if !settings.enabled {
        return None;
    }
    let stats = world_facts.stats?;
    let sheet = world_facts.sheet?;
    let strength = sheet.view(&stats.table.table).modified(stats.table.idx.attributes[attr::STRENGTH]);
    let g = &stats.gmst;
    let weapon = world_facts.rpg.and_then(|r| held_weapon(&r.state.pc, &stats.db));
    let facts = BlowFacts {
        strength,
        drawn: world_facts.drawn,
        weapon,
        str_base: g.damage_strength_base,
        str_mult: g.damage_strength_mult,
    };
    Some(blow(&facts, settings))
}

/// What [`player_blow`] reads.
struct PlayerFacts<'a> {
    stats: Option<&'a MwStats>,
    sheet: Option<&'a Stats>,
    rpg: Option<&'a Rpg>,
    drawn: bool,
}

/// The blow [`refresh_blow`] last wrote (`written`: false until its first run).
#[derive(Default)]
struct LastBlow {
    written: bool,
    blow: Option<Blow>,
}

/// The frame's host blow into `BashBlows` when it changed (module docs, "Blows").
#[allow(clippy::needless_pass_by_value, reason = "Bevy system parameters")]
fn refresh_blow(
    settings: Res<BashSettings>,
    stats: Option<Res<MwStats>>,
    rpg: Option<Res<Rpg>>,
    sheets: Query<(&PlayerCharacter, &Stats)>,
    avatar: Query<&CharacterReadiness, With<PlayerAvatar>>,
    blows: Option<ResMut<BashBlows>>,
    mut last: Local<LastBlow>,
) {
    let Some(mut blows) = blows else { return };
    let facts = PlayerFacts {
        stats: stats.as_deref(),
        sheet: sheets.iter().find(|(p, _)| p.key == HOST_KEY).map(|(_, s)| s),
        rpg: rpg.as_deref(),
        drawn: avatar.iter().any(|r| r.0 == Readiness::Drawn),
    };
    let now = player_blow(&facts, &settings.0);
    if last.written && last.blow == now {
        return;
    }
    *last = LastBlow { written: true, blow: now };
    blows.0 = Box::new(move |user| if user == PLAYER_USER { now } else { None });
}

/// The tick's landed blows into the host player's health, weapon and the bashed store (module
/// docs, "Applying `Bashed`").
fn apply_bashed(world: &mut World, reader: &mut SystemState<MessageReader<'static, 'static, Bashed>>) {
    let blows: Vec<Bashed> = reader.get_mut(world).map(|mut r| r.read().copied().collect()).unwrap_or_default();
    for Bashed(b) in blows.into_iter().filter(|b| b.0.culprit == PLAYER_USER) {
        let hurt = hurt_player(world, &b);
        let worn = wear_weapon(world, b.result.weapon_wear);
        let broken = break_contents(world, &b);
        debug!(
            "bash {:032x}: force {:.1}, health -{hurt:.1}, weapon -{worn}, {} broken",
            b.placement.0,
            b.force,
            broken.iter().map(|(id, n)| format!("{n} {id}")).collect::<Vec<_>>().join(", ")
        );
    }
}

/// The host player's health loss for blow `b`: `self_damage`, never below 1 health. Returns it.
fn hurt_player(world: &mut World, b: &sf_interaction::Bashed) -> f32 {
    let want = b.result.self_damage;
    if !want.is_finite() || want <= 0.0 {
        return 0.0;
    }
    let (Some(stats), Some(rules)) = (world.get_resource::<MwStats>().cloned(), world.get_resource::<StatRules>().map(|r| r.0.clone())) else {
        return 0.0;
    };
    let tick = world.get_resource::<StatTick>().map_or(0, |t| t.0);
    let health = stats.table.idx.health;
    let mut events = Vec::new();
    let mut q = world.query::<(&PlayerCharacter, &mut Stats)>();
    let Some((_, mut sheet)) = q.iter_mut(world).find(|(p, _)| p.key == HOST_KEY) else { return 0.0 };
    let current = sheet.view(&stats.table.table).current(health);
    let loss = want.min(current - 1.0).max(0.0);
    if loss <= 0.0 {
        return 0.0;
    }
    let op = StatOp::PoolAdjust { pool: health, delta: -loss, below_zero: false, above_max: false };
    let cause = Cause { kind: CauseKind::Combat, source: None, tick };
    let _ = sheet.apply(&stats.table.table, &rules, &[op], cause, &mut events);
    if let Some(mut pending) = world.get_resource_mut::<PendingStatEvents>() {
        pending.0.extend(events);
    }
    loss
}

/// The `CarriedRight` weapon loses [`wear_points`] of `wear`; at 0 it is unequipped. Returns the points.
fn wear_weapon(world: &mut World, wear: f32) -> i32 {
    let Some(db) = world.get_resource::<MwStats>().map(|s| s.db.clone()) else { return 0 };
    let Some(mut rpg) = world.get_resource_mut::<Rpg>() else { return 0 };
    let pc = &mut rpg.state.pc;
    let slot = MwSlot::CarriedRight.id();
    let (Some(stack), Some(held)) = (pc.loadout.slot(slot), held_weapon(pc, &db)) else { return 0 };
    let points = wear_points(wear, held.condition);
    if points == 0 {
        return 0;
    }
    let left = held.condition - points;
    let set = RpgCommand::SetStackAttr {
        holder: Holder::Player(PlayerId::HOST),
        stack,
        key: RecordId::new(ATTR_HEALTH),
        value: Some(AttrValue::Int(i64::from(left))),
    };
    if pc.apply(set).is_ok() && left == 0 {
        let before = rpg.worn_stacks();
        let _ = rpg.state.pc.loadout.unequip(slot);
        rpg.items_hear_worn(&before, None);
    }
    points
}

/// Whether a stack of `item` can break inside a bashed container (`mw_interaction::fragile`).
fn is_fragile(db: &RecordDb, item: &RecordId) -> bool {
    let class = if db.get::<Alchemy>(item).is_some() {
        RecordClass::Alchemy
    } else if db.get::<MiscItem>(item).is_some() {
        RecordClass::MiscItem
    } else {
        return false;
    };
    fragile(class, item.as_str())
}

/// The fragile pieces blow `b` breaks in its container's store (seeded first when a live `CONT`
/// was never opened; a door, or a placement with no store and no live record, has none).
fn break_contents(world: &mut World, b: &sf_interaction::Bashed) -> Vec<(RecordId, u32)> {
    let risk = b.result.contents_risk;
    if !risk.is_finite() || risk <= 0.0 {
        return Vec::new();
    }
    let Some(db) = world.get_resource::<MwStats>().map(|s| s.db.clone()) else { return Vec::new() };
    let key = ActorKey(b.placement.0);
    let record = world
        .get_resource::<ActivePlacements>()
        .and_then(|a| a.0.get(&b.placement))
        .map(|a| a.placement.placement.base.id.clone())
        .filter(|r| db.get::<Container>(r).is_some());
    let level = player_level(&WorldSheets(world));
    let Some(mut rpg) = world.get_resource_mut::<Rpg>() else { return Vec::new() };
    let store = match record {
        Some(record) => container_store(&mut rpg.state, &db, key, &record, level),
        None => match rpg.state.inventories.get_mut(&key) {
            Some(store) => store,
            None => return Vec::new(),
        },
    };
    let losses = fragile_losses(&db, store.loadout.inventory().stacks(), risk, b.seed);
    let holder = Holder::Actor(key);
    for (item, count) in &losses {
        let _ = store.apply(RpgCommand::RemoveItem { holder, item: item.clone(), count: *count });
    }
    losses
}

/// The pieces of each fragile stack of `stacks` that break at `risk` (store order; stacks that
/// lose none are left out): `count - kept_count(count, risk, spill_draw(seed, index, 0))`.
#[must_use]
pub fn fragile_losses(db: &RecordDb, stacks: &[sf_rpg::ItemStack], risk: f32, seed: u64) -> Vec<(RecordId, u32)> {
    (0u64..)
        .zip(stacks)
        .filter(|(_, s)| is_fragile(db, &s.item))
        .filter_map(|(index, s)| {
            let lost = s.count - kept_count(s.count, risk, spill_draw(seed, index, draw::COUNT), false);
            (lost > 0).then(|| (s.item.clone(), lost))
        })
        .collect()
}
