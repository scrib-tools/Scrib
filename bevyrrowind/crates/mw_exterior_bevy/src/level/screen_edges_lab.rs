//! The screen-edge cues' level (scene `level-screen-edges`; superfargoth `docs/specs/first-person-eye.md` "Screen edges",
//! check FR-1): the actions of its scene kit (`levels/screen-edges.kit.ron`). The blows are only their message, from
//! nobody and without a wound: what the screen shows of one, not a fight. The sprint and the sneaking are the game's own.
//!
//! - `hurt.<left|right|front|behind>`: a landed blow from that side of the view;
//! - `health.<low|full>`: the player's health, on the sheet when there is one;
//! - `hour` (a slider): the time of day, for the hidden edge at night.

use bevy::prelude::*;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::vitals::{CombatSheet, SheetOps};
use sf_action::TagId;
use sf_action_bevy::ActionBody;
use sf_camera_bevy::PlayerCamera;
use sf_combat::{DamageType, Dealt, GuardResult, Side, Tier};
use sf_combat_bevy::{Combatant, HitLanded};
use sf_scenekit_bevy::KitAppExt;
use sf_scenekit_bevy::sf_scenekit::KitValue;
use sf_sky_bevy::GameClock;
use sf_sky_bevy::sf_ids::clock::MS_PER_HOUR;
use sf_stats_bevy::sf_stats::{CauseKind, Role, StatOp};

/// The level's name: the lab's actions run in it.
pub const LEVEL: &str = "screen-edges";

/// A blow's side of the view: right, ahead.
const SIDES: [(&str, f32, f32); 4] = [("hurt.left", -1.0, 0.0), ("hurt.right", 1.0, 0.0), ("hurt.front", 0.0, 1.0), ("hurt.behind", 0.0, -1.0)];
/// Share of the whole health a button's blow stands for, and that the health buttons leave.
// tunables: const (fixture)
const BLOW: f32 = 0.15;
const HEALTH: [(&str, f32); 2] = [("health.low", 0.1), ("health.full", 1.0)]; // tunables: const (fixture)

pub fn add(app: &mut App) {
    for (action, right, ahead) in SIDES {
        app.kit_action(action, move |world, _| world.run_system_cached_with(strike, (right, ahead)).unwrap_or_else(|e| e.to_string()));
    }
    for (action, share) in HEALTH {
        app.kit_action(action, move |world, _| world.run_system_cached_with(set_health, share).unwrap_or_else(|e| e.to_string()));
    }
    app.kit_action("hour", |world, value| {
        let Some(KitValue::Float(h)) = value else { return String::new() };
        let Some(mut clock) = world.get_resource_mut::<GameClock>() else { return "no clock in this run".to_owned() };
        let day = 24 * MS_PER_HOUR;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
        let at = (h.clamp(0.0, 24.0) * MS_PER_HOUR as f64) as u64;
        clock.now.0 = clock.now.0 / day * day + at;
        format!("hour {h:.1}")
    })
    .kit_value("hour", |world| Some(KitValue::Float(world.get_resource::<GameClock>()?.now.hours().rem_euclid(24.0))));
}

/// A landed blow on the player from a side of the view; the message only.
fn strike(
    In((right, ahead)): In<(f32, f32)>,
    cameras: Query<&PlayerCamera>,
    bodies: Query<(&ActionBody, &Combatant), With<PlayerBody>>,
    mut hits: MessageWriter<HitLanded>,
) -> String {
    let Some((camera, (body, fighter))) = cameras.iter().find_map(|c| Some((c, bodies.get(c.follow).ok()?))) else {
        return "no player yet: F11 drops one under the camera".to_owned();
    };
    let look = camera.look();
    let from = look.right() * right + look.forward().with_y(0.0).normalize_or_zero() * ahead;
    hits.write(HitLanded {
        attacker: Entity::PLACEHOLDER,
        defender: camera.follow,
        hit: 0,
        point: body.loco.position.offset(from + Vec3::Y),
        kind: TagId::of("lab.blow"),
        tier: Tier::Additive,
        side: Side::default(),
        guard: GuardResult::Unguarded,
        feel: TagId::of("lab.blow"),
        credit: None,
        damage: Dealt::from_packet(&[(DamageType::default(), fighter.fighter.vitals.health.max * BLOW)]),
        buildup: Dealt::default(),
        push: 0.0,
        note: None,
        token: None,
        raw: 0.0,
        absorbed: 0.0,
    });
    "A blow landed".to_owned()
}

fn set_health(In(share): In<f32>, mut fighters: Query<(&mut Combatant, Option<&CombatSheet>), With<PlayerBody>>, mut sheets: SheetOps) -> String {
    let Ok((mut fighter, sheet)) = fighters.single_mut() else {
        return "no player yet: F11 drops one under the camera".to_owned();
    };
    let pool = sheets.table().and_then(|t| t.role(Role::Health));
    let written = sheet.zip(pool).is_some_and(|(sheet, pool)| {
        sheets.apply(sheet.owner, CauseKind::Debug, |s| vec![StatOp::PoolSetCurrent { pool, value: s.max(pool) * share }])
    });
    if !written {
        let health = &mut fighter.fighter.vitals.health;
        health.cur = health.max * share;
    }
    format!("health {:.0} %", share * 100.0)
}

#[cfg(test)]
#[path = "screen_edges_lab_tests.rs"]
mod tests;
