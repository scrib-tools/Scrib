//! A harmful spell that lands is an attack: its target perceives it as it does a blow (`OpenMW`'s
//! `mwmechanics/spelleffects.cpp` calls `MechanicsManager::actorAttacked` for a harmful effect on another
//! actor). Each target and caster of one tick make one [`AiDamaged`], blamed on the caster, so the target
//! turns to them, fights back or flees by its own policy (`sf_ai_bevy::combat::answer_hits`).
//!
//! - **What counts**: an effect whose definition is harmful ([`EffectFlags::harmful`], data), applied to
//!   someone other than its caster. A resisted effect or a missed touch says nothing,
//!   nor does one that lands on the dead: a strike's, whose blow already killed, would be a new assault after the murder.
//! - **By whom**: the caster's body in the world. The player's effects live on its character, an entity nobody can
//!   see; its target perceives, and blames, that player's body (the one with the character's key).
//! - **Harm**: the magnitudes against the target's max health, the threat a stronger spell builds.
//!
//! [`EffectFlags::harmful`]: sf_effects_bevy::sf_effects::EffectFlags

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_game_core::player::{HOST_KEY, PlayerBody, PlayerCharacter};
use sf_ai::PerceptTarget;
use sf_action_bevy::ActionBody;
use sf_ai_bevy::{AiDamaged, Perceivable};
use sf_coords::WorldPos;
use sf_effects_bevy::sf_effects::EffectEvent;
use sf_effects_bevy::{EffectIndex, EffectMessage, EffectTableRes};
use sf_ids::PlayerKey;
use sf_stats_bevy::sf_stats::{Role, StatOwner};
use sf_stats_bevy::{StatSystems, StatTableRes, Stats};

/// Before the effects' own ops land on the sheets: a spell that kills is still an attack on the living.
pub(super) fn add(app: &mut App) {
    app.add_message::<AiDamaged>().add_systems(FixedUpdate, report_harm.in_set(super::HearsEffects).before(StatSystems::Apply));
}

/// The body of the player `key`. One nobody can see yet has no key of its own: the host's.
pub(crate) fn body_of<'a>(key: PlayerKey, mut bodies: impl Iterator<Item = (Entity, Option<&'a Perceivable>)>) -> Option<Entity> {
    let is = |seen: Option<&Perceivable>| seen.map_or(PerceptTarget::Player(HOST_KEY), |p| p.target) == PerceptTarget::Player(key);
    bodies.find(|(_, seen)| is(*seen)).map(|(body, _)| body)
}

/// This tick's harmful effects, reported to their targets' perception (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
#[allow(clippy::too_many_arguments)] // system parameters
pub fn report_harm(
    mut events: MessageReader<EffectMessage>,
    defs: Option<Res<EffectTableRes>>,
    table: Option<Res<StatTableRes>>,
    index: Option<Res<EffectIndex>>,
    actors: Query<(Option<&Stats>, Option<&ActionBody>)>,
    characters: Query<&PlayerCharacter>,
    player_bodies: Query<(Entity, Option<&Perceivable>), With<PlayerBody>>,
    mut out: MessageWriter<AiDamaged>,
) {
    let (Some(defs), Some(table), Some(index)) = (defs, table, index) else {
        events.clear();
        return;
    };
    let mut harmed: Vec<(StatOwner, StatOwner, f32)> = Vec::new();
    for EffectMessage(event) in events.read() {
        let EffectEvent::Applied { target, effect, magnitude, caster: Some(caster), .. } = event else { continue };
        if caster == target || !defs.0.get(effect).is_some_and(|d| d.flags.harmful) {
            continue;
        }
        match harmed.iter_mut().find(|(t, c, _)| t == target && c == caster) {
            Some((_, _, sum)) => *sum += magnitude,
            None => harmed.push((*target, *caster, *magnitude)),
        }
    }
    for (target, caster, magnitude) in harmed {
        let Some(victim) = index.get(target) else { continue };
        let Ok((stats, body)) = actors.get(victim) else { continue };
        let health = stats.and_then(|s| Some((s.view(&table.0), table.0.role(Role::Health)?)));
        if health.as_ref().is_some_and(|(sheet, health)| sheet.is_depleted(*health)) {
            continue;
        }
        let max = health.map_or(0.0, |(sheet, health)| sheet.max(health));
        let by = index.get(caster).map(|by| {
            let Ok(character) = characters.get(by) else { return by };
            body_of(character.key, player_bodies.iter()).unwrap_or(by)
        });
        out.write(AiDamaged {
            victim,
            by,
            at: body.map_or(WorldPos::ORIGIN, |b| b.loco.position),
            harm: if max > 0.0 { (magnitude / max).max(0.0) } else { 0.0 },
        });
    }
}
