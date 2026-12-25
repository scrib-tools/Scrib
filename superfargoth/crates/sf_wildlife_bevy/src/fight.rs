//! What a bite does, and what a blow does to an animal.

use bevy_ecs::prelude::*;
use bevy_math::{DVec2, Vec3};
use sf_action::TagId;
use sf_action_bevy::ActionCharacter;
use sf_combat::{Dealt, GuardResult, HitMask, Side, Tier};
use sf_combat_bevy::harm::lose_health;
use sf_combat_bevy::{CombatData, Combatant, CombatantDied, HitLanded};
use sf_coords::WorldPos;
use sf_ids::GameClock;
use sf_interaction_bevy::{Blow, BlowId, BlowWay};
use sf_wildlife::herd::{Manner, Strike, Who};
use std::collections::BTreeMap;

use crate::{Herds, Stood, Wildlife, WildlifeLosses, WildlifeSettings, instant};

/// A bite on somebody who is no animal.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bitten {
    who: Entity,
    by: Entity,
    at: WorldPos,
    damage: f64,
}

/// How many blows are remembered, so that each strikes an animal once.
// tunables: const (memory, not feel: far more than are under way at once)
const REMEMBER: usize = 64;

fn mouth(s: Stood, height_m: f64) -> WorldPos {
    WorldPos::from_f64(bevy_math::DVec3::new(s.at.x, s.height + height_m, s.at.y))
}

/// One member of `hunter` bit: an animal takes it now, anybody else in [`bites`].
pub(crate) fn strike(herds: &mut Herds, losses: &mut WildlifeLosses, wildlife: &Wildlife, manner: &Manner, now: u64, hunter: u64, s: Strike) {
    match s.on {
        Who::Animal { herd, member } => {
            let by = Who::Animal { herd: hunter, member: s.by };
            if let Some(at) = wound(herds, losses, wildlife, manner, now, (herd, member), s.damage, Some(by))
                && let Some(l) = herds.living.get_mut(&hunter)
            {
                l.herd.feed(at, manner);
            }
        }
        Who::Other(bits) => {
            let Some((l, who)) = herds.living.get(&hunter).zip(Entity::try_from_bits(bits)) else { return };
            let (_, stood, by) = l.members[s.by];
            let height = wildlife.file.kinds[l.herd.home.kind].look.height_m / 2.0;
            herds.bites.push(Bitten { who, by, at: mouth(stood, height), damage: s.damage });
        }
    }
}

/// Takes `damage` off a member; where it lies if it died of it.
#[allow(clippy::too_many_arguments)]
fn wound(herds: &mut Herds, losses: &mut WildlifeLosses, wildlife: &Wildlife, manner: &Manner, now: u64, (herd, member): (u64, usize), damage: f64, by: Option<Who>) -> Option<DVec2> {
    let l = herds.living.get_mut(&herd)?;
    if !l.herd.hurt(member, damage, by, &wildlife.file.kinds[l.herd.home.kind], manner) {
        return None;
    }
    losses.0.lose(wildlife.worldspace.as_str(), herd, now);
    Some(l.herd.members[member].at)
}

/// The tick's bites, off whoever they met; whoever dodges is not met.
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn bites(
    mut herds: ResMut<Herds>,
    data: Option<Res<CombatData>>,
    mut fighters: Query<(&mut Combatant, &mut ActionCharacter)>,
    mut hits: Option<MessageWriter<HitLanded>>,
    mut deaths: Option<MessageWriter<CombatantDied>>,
) {
    if herds.bites.is_empty() {
        return;
    }
    let bites = std::mem::take(&mut herds.bites);
    let (Some(data), Some(hits), Some(deaths)) = (data, hits.as_mut(), deaths.as_mut()) else { return };
    for b in bites {
        let Ok((mut fighter, mut character)) = fighters.get_mut(b.who) else { continue };
        let doing = data.movesets.spec(fighter.fighter.moveset, character.state.mov);
        if fighter.fighter.dead() || doing.is_some_and(|m| m.iframes_at(character.output.clock.1).covers(HitMask::NONE)) {
            continue;
        }
        #[allow(clippy::cast_possible_truncation)] // health
        let damage = b.damage as f32;
        let kind = TagId::of("bite"); // content: code (the engine's word for an animal's blow)
        hits.write(HitLanded {
            attacker: b.by,
            defender: b.who,
            hit: 0,
            point: b.at,
            kind,
            tier: Tier::Additive,
            side: Side::default(),
            guard: GuardResult::Unguarded,
            feel: kind,
            credit: None,
            damage: Dealt::from_packet(&[(sf_ids::DamageType::default(), damage)]),
            buildup: Dealt::default(),
            push: 0.0,
            raw: damage,
            absorbed: 0.0,
            note: None,
            token: None,
        });
        if lose_health(&data, &mut fighter, &mut character, damage) {
            deaths.write(CombatantDied { who: b.who, killer: None });
        }
    }
}

/// A blow, and the animals (herd, member) it has struck.
type Met = (BlowId, Vec<(u64, usize)>);

/// How far the way `from + 0..1 * way` stays off the upright middle line of an animal, `height` m tall at `foot`; m.
fn gap(from: WorldPos, way: Vec3, foot: WorldPos, height: f32) -> f32 {
    let to = from.delta_f32(foot);
    let flat = way.with_y(0.0);
    let t = (to.with_y(0.0).dot(flat) / flat.length_squared().max(f32::EPSILON)).clamp(0.0, 1.0);
    let at = way * t;
    let nearest = to.with_y(at.y.clamp(to.y, to.y + height));
    at.distance(nearest)
}

/// Swings and shots at animals: each blow strikes one once, a shot only the first it meets.
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
pub(crate) fn blows(
    mut blows: MessageReader<Blow>,
    (wildlife, settings): (Res<Wildlife>, Res<WildlifeSettings>),
    clock: Option<Res<GameClock>>,
    (mut herds, mut losses): (ResMut<Herds>, ResMut<WildlifeLosses>),
    mut done: Local<Vec<Met>>,
) {
    let now = instant(clock.as_deref());
    for b in blows.read() {
        let index = done.iter().position(|d| d.0 == b.id).unwrap_or_else(|| {
            if done.len() >= REMEMBER {
                done.remove(0);
            }
            done.push((b.id, Vec::new()));
            done.len() - 1
        });
        let met = &mut done[index].1;
        // Along the way: who is met, and how far off the start they stand.
        let mut on_way = BTreeMap::new();
        for (id, l) in &herds.living {
            #[allow(clippy::cast_possible_truncation)] // an animal's size
            let (height, half) = {
                let look = &wildlife.file.kinds[l.herd.home.kind].look;
                (look.height_m as f32, look.length_m as f32 / 2.0)
            };
            for (member, _) in l.herd.members.iter().enumerate().filter(|(_, m)| m.dead.is_none()) {
                let foot = mouth(l.members[member].1, 0.0);
                if let Some((from, _)) = b.rays.iter().find(|(from, way)| gap(*from, *way, foot, height) <= half + b.radius) {
                    on_way.insert((*id, member), from.delta_f32(foot).length());
                }
            }
        }
        let mut on_way: Vec<_> = on_way.into_iter().filter(|(who, _)| !met.contains(who)).collect();
        if b.way == BlowWay::Flight {
            on_way.sort_by(|a, b| a.1.total_cmp(&b.1));
            on_way.truncate(usize::from(met.is_empty()));
        }
        for (who, _) in on_way {
            met.push(who);
            wound(&mut herds, &mut losses, &wildlife, &settings.manner, now, who, b.amount.into(), Some(Who::Other(b.id.by)));
        }
    }
}
