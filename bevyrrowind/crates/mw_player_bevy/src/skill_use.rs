//! Skill gain from use (stats.md row S9; stats-adapter.md "Use sources"): the player's actions call
//! `StatOp::UseSkill`, the sheet's `SkillUseModel` (`mw_stats::OpenMwSkillUse`: SKIL use values and the
//! GMST requirement, data) turns uses into progress, raises and the level tally.
//!
//! Ported call sites (`OpenMW` `ca5e2576`, player only as there):
//! - **Weapon**: a landed hit by the player: the wielded weapon's skill, `Weapon_SuccessfulHit` 0
//!   (`mwclass/npc.cpp:636-641`, `mwmechanics/combat.cpp:276`); bare hands: Hand-to-hand. The weapon is the
//!   first weapon record among the dressed character's held items; its type picks the skill ([`weapon_skill`],
//!   `components/esm3/loadskil.hpp:53-77` for the use kinds). A shot trains the skill it left with ([`shot_note`]),
//!   whatever its shooter holds when it lands.
//! - **Block**: a hit the player's guard held, `Block_Success` 0 (`combat.cpp:173`).
//! - **Armour**: a hit on the player that was not held and dealt damage (`healthDamage > 0`), by the armour the hit
//!   meets: its weight class's skill or Unarmored for flesh (`Armor_HitByOpponent` 0, `loadskil.hpp:53`; call site
//!   `files/data-mw/scripts/omw/combat/local.lua:21-29`). The piece is the hit feel's material, one of the eight places
//!   ([`armour_skill`]; `OpenMW` picks a random piece).
//! - **Athletics**: one use per whole second running (`Athletics_RunOneSecond` 0) or swimming
//!   (`Athletics_SwimOneSecond` 1), `character.cpp:2136-2153`.
//! - **Acrobatics**: a jump from the ground, `Acrobatics_Jump` 0 (`loadskil.hpp:65`; the call site is Lua). The
//!   fall use (`Acrobatics_Fall`, `character.cpp:2272`) waits for fall damage.
//!
//! Every raise (any source) shows a toast ([`raised_toast`], Fluent `skill-raised`). The tally this fills is offered by
//! `mw_rpg_bevy::level_up` (menu entry, screen, cue). Sneak: [`crate::sneak_use`]. Not here yet: security, magic, alchemy,
//! mercantile (dialogue) and speechcraft (dialogue) already call it from their own systems.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_time::{Fixed, Time};
use mw_combat::feel::{HEAVY_ARMOR, LIGHT_ARMOR, MEDIUM_ARMOR};
use mw_game_core::player::PlayerBody;
use sf_action::{ActionClass, TagId};
use sf_action_bevy::{ActionBody, ActionCharacter};
use sf_character_bevy::Character;
use sf_combat_bevy::{CombatSystems, HitFeelCue, HitLanded};
use sf_controller::{Gait, MoverMode};
use sf_records::RecordId;
use sf_stats_bevy::sf_stats::{CauseKind, IncreaseSource, StatEvent, StatOp, StatOwner, StatTable};
use sf_stats_bevy::{StatMessage, StatTableRes};
use sf_ui::{FluentArgs, FluentValue};
use sf_ui_bevy::{Toasts, UiLocalizer};
use tes3::esp::{GameSetting, GameSettingValue, WeaponType};

use crate::defense::DefenseRecords;
use crate::npc_fighters::Dressed;
use crate::vitals::{CombatSheet, SheetOps};

/// A use kind of a SKIL record's use values (`loadskil.hpp:53-77`; a record format fact).
pub mod kind {
    pub const WEAPON_HIT: u8 = 0;
    pub const ARMOUR_HIT: u8 = 0;
    pub const BLOCK: u8 = 0;
    pub const RUN_SECOND: u8 = 0;
    pub const SWIM_SECOND: u8 = 1;
    pub const JUMP: u8 = 0;
    pub const AVOID_NOTICE: u8 = 0;
}

/// The skill a weapon record's type trains (`weapontype.cpp`, `Weapon::getEquipmentSkill`), as the sheet's stat key.
#[must_use]
pub fn weapon_skill(t: WeaponType) -> &'static str {
    match t {
        WeaponType::ShortBladeOneHand => "shortblade",
        WeaponType::LongBladeOneHand | WeaponType::LongBladeTwoClose => "longblade",
        WeaponType::BluntOneHand | WeaponType::BluntTwoClose | WeaponType::BluntTwoWide => "bluntweapon",
        WeaponType::SpearTwoWide => "spear",
        WeaponType::AxeOneHand | WeaponType::AxeTwoHand => "axe",
        WeaponType::MarksmanBow | WeaponType::MarksmanCrossbow | WeaponType::MarksmanThrown | WeaponType::Arrow | WeaponType::Bolt => "marksman",
    }
}

/// What a shot of a weapon of type `t` carries to its hit ([`HitLanded::note`]): the skill it trains.
#[must_use]
pub fn shot_note(t: WeaponType) -> TagId {
    TagId::of(weapon_skill(t))
}

/// The skill a [`shot_note`] names; every type that shoots trains the same one.
fn noted_skill(note: TagId) -> Option<&'static str> {
    use WeaponType::{MarksmanBow, MarksmanCrossbow, MarksmanThrown};
    [MarksmanBow, MarksmanCrossbow, MarksmanThrown].map(weapon_skill).into_iter().find(|s| TagId::of(s) == note)
}

/// The skill a hit trains by what it met: the weight class of the armour piece, Unarmored for anything else (flesh).
#[must_use]
pub fn armour_skill(material: TagId) -> &'static str {
    if material == LIGHT_ARMOR {
        "lightarmor"
    } else if material == MEDIUM_ARMOR {
        "mediumarmor"
    } else if material == HEAVY_ARMOR {
        "heavyarmor"
    } else {
        "unarmored"
    }
}

/// One `UseSkill` op for the stat `key`, `None` when the sheet has no such skill.
pub(crate) fn use_op(table: &StatTable, key: &str, use_kind: u8) -> Option<StatOp> {
    Some(StatOp::UseSkill { skill: table.find(key)?, use_kind, scale: 1.0 })
}

/// The skill of the weapon a dressed character holds: the first weapon record among its held items, else bare hands.
fn held_weapon_skill(records: &DefenseRecords, character: &Character) -> &'static str {
    let Character::Record { state, .. } = character else { return "handtohand" };
    let held = state.held.iter().flatten().map(|h| &h.item);
    for id in held {
        if let Some(w) = records.db().get::<tes3::esp::Weapon>(&RecordId::new(id.as_str().split('#').next().unwrap_or(id.as_str()))) {
            return weapon_skill(w.data.weapon_type);
        }
    }
    "handtohand"
}

/// A sheet owner that is a player.
fn is_player(owner: StatOwner) -> bool {
    matches!(owner, StatOwner::Player(_))
}

/// Combat uses (module docs): the player's hits, blocks and the armour that took a blow.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn combat_uses(
    mut hits: MessageReader<HitLanded>,
    mut cues: MessageReader<HitFeelCue>,
    records: Res<DefenseRecords>,
    links: Query<&CombatSheet>,
    dressed: Dressed,
    mut sheets: SheetOps,
) {
    let owner_of = |e: Entity| links.get(e).ok().map(|l| l.owner).filter(|o| is_player(*o));
    let mut uses: Vec<(StatOwner, &'static str, u8)> = Vec::new();
    // Each un-held hit on a player, and whether it dealt damage: its cue trains armour only then.
    let mut struck: Vec<(Entity, Entity, bool)> = Vec::new();
    for hit in hits.read() {
        if hit.guard != sf_combat::GuardResult::Held && owner_of(hit.defender).is_some() {
            struck.push((hit.attacker, hit.defender, hit.damage.total() > 0.0));
        }
        if let Some(owner) = owner_of(hit.attacker) {
            let held = || dressed.of(hit.attacker).map_or("handtohand", |(_, c)| held_weapon_skill(&records, c));
            let skill = hit.note.and_then(noted_skill).unwrap_or_else(held);
            uses.push((owner, skill, kind::WEAPON_HIT));
        }
        if hit.guard == sf_combat::GuardResult::Held
            && let Some(owner) = owner_of(hit.defender)
        {
            uses.push((owner, "block", kind::BLOCK));
        }
    }
    for cue in cues.read() {
        if cue.guard != sf_combat::GuardResult::Held
            && let Some(owner) = owner_of(cue.defender)
            && let Some(n) = struck.iter().position(|(a, d, _)| (*a, *d) == (cue.attacker, cue.defender))
            && struck.remove(n).2
        {
            uses.push((owner, armour_skill(cue.material), kind::ARMOUR_HIT));
        }
    }
    for (owner, skill, use_kind) in uses {
        let Some(table) = sheets.table() else { return };
        let Some(op) = use_op(table, skill, use_kind) else { continue };
        sheets.apply(owner, CauseKind::Combat, |_| vec![op]);
    }
}

/// Whole seconds of running and swimming counted so far, and whether the body stood on the ground last tick.
#[derive(Default)]
struct MoveClock {
    run: f32,
    swim: f32,
}

/// Movement uses (module docs): a use per whole second run or swum, one per jump from the ground.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn movement_uses(time: Res<Time<Fixed>>, bodies: Query<(&ActionBody, &ActionCharacter, &CombatSheet), With<PlayerBody>>, mut clock: Local<MoveClock>, mut sheets: SheetOps) {
    let dt = time.delta_secs();
    for (body, character, link) in &bodies {
        let loco = &body.loco;
        // tunables: const (a body that moves at all; below it is standing)
        let moving = loco.motion.velocity.length() > 0.1;
        let mut ops: Vec<(&'static str, u8)> = Vec::new();
        match loco.mode {
            MoverMode::Swim { .. } if moving => {
                clock.swim += dt;
                while clock.swim > 1.0 {
                    clock.swim -= 1.0;
                    ops.push(("athletics", kind::SWIM_SECOND));
                }
            }
            MoverMode::Ground if moving && loco.grounded.is_some() && matches!(character.output.intent.gait, Gait::Run | Gait::Sprint) => {
                clock.run += dt;
                while clock.run > 1.0 {
                    clock.run -= 1.0;
                    ops.push(("athletics", kind::RUN_SECOND));
                }
            }
            _ => {}
        }
        if matches!(loco.mode, MoverMode::Ground) && loco.grounded.is_some() && character.command.pressed(ActionClass::Jump) {
            ops.push(("acrobatics", kind::JUMP));
        }
        for (skill, use_kind) in ops {
            let Some(op) = sheets.table().and_then(|t| use_op(t, skill, use_kind)) else { continue };
            sheets.apply(link.owner, CauseKind::Rules, |_| vec![op]);
        }
    }
}

/// The skill's display name: the GMST its label names, else the stat's key.
fn skill_name(records: &DefenseRecords, table: &StatTable, skill: sf_stats_bevy::sf_stats::StatIdx) -> String {
    let def = table.def(skill);
    match records.db().get::<GameSetting>(&RecordId::new(&def.label)).map(|g| &g.value) {
        Some(GameSettingValue::String(s)) if !s.is_empty() => s.clone(),
        _ => def.key.as_str().to_owned(),
    }
}

/// The toast of one raise (`skill-raised`, Fluent): "Your Long Blade skill increased to 31."
#[must_use]
pub fn raised_toast(localizer: Option<&UiLocalizer>, name: &str, level: f32) -> String {
    let Some(l) = localizer.filter(|l| l.0.has("skill-raised")) else { return format!("{name} {level:.0}") };
    let mut args = FluentArgs::new();
    args.set("skill", FluentValue::from(name.to_owned()));
    args.set("level", FluentValue::from(f64::from(level)));
    l.0.format("skill-raised", Some(&args)).into_owned()
}

/// A raise of a player's skill shows a quiet toast.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn raise_toasts(
    mut events: MessageReader<StatMessage>,
    table: Option<Res<StatTableRes>>,
    records: Option<Res<DefenseRecords>>,
    localizer: Option<Res<UiLocalizer>>,
    toasts: Option<ResMut<Toasts>>,
) {
    let (Some(table), Some(mut toasts)) = (table, toasts) else {
        events.clear();
        return;
    };
    for StatMessage(e) in events.read() {
        let StatEvent::SkillRaised { owner, skill, base, source, .. } = e else { continue };
        if !is_player(*owner) || *source == IncreaseSource::Penalty {
            continue;
        }
        let name = records.as_ref().map_or_else(|| table.0.def(*skill).key.as_str().to_owned(), |r| skill_name(r, &table.0, *skill));
        toasts.push(raised_toast(localizer.as_deref(), &name, *base));
    }
}

/// Registers the use sources and the raise toasts (needs the stats plugin and the combat plugin's messages).
pub(crate) fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (
            combat_uses.in_set(crate::hit_feel::HitSystems).after(CombatSystems::Apply).run_if(resource_exists::<DefenseRecords>).run_if(resource_exists::<Messages<HitLanded>>).run_if(resource_exists::<Messages<HitFeelCue>>),
            movement_uses.run_if(resource_exists::<Time<Fixed>>),
            raise_toasts.run_if(resource_exists::<Messages<StatMessage>>),
        ),
    );
}

#[cfg(test)]
#[path = "tests_skill_use.rs"]
mod tests;
