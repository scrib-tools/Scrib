//! Swings at breakable objects (combat-adapter.md "Prop targets (C14)"): the blade's way of every fighter (`sf_combat_bevy`
//! `BladeSwept`) as a blow of the interaction shell (`sf_interaction_bevy` `Blow`), which finds the object and counts it once.
//!
//! - **Amount**: the held weapon's record by the swing's direction, condition, Strength and skill ([`attack_stats`], whatever
//!   `mw.combat.weapon_damage.enabled` says: that switch is about people), times the row's motion value. Bare hands:
//!   `mw.rules.interaction.bash_fist_force` by Strength and Hand-to-hand, times it. A creature: its record's attack, even odds inside the range.
//! - **Kind**: [`weapon_kind`] (blunt or blade); no weapon is `hand`. What each does to a material: `DestructionRules`.
//! - **Culprit**: the attacker's [`InteractionUser`]; an NPC or a creature that uses nothing is named by the owner of its sheet.
//! - **Shots** ([`flights`]): an arrow, a bolt or a thrown weapon ([`ShotsInFlight`]) is one blow along its whole flight, spent on the
//!   first object it meets: kind `arrow`, worth what it would take off a person before armour (`Flying::shot`). Who shot is
//!   settled as it leaves. The way of every tick is asked, not only the end: a flight stops at what is fixed but passes light loose
//!   things (a pot, `DEBRIS`), and nothing outside combat ends one, so **an arrow breaks a light pot and flies on**.

use std::collections::BTreeMap;

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use bevy_ecs::schedule::common_conditions::on_message;
use bevy_math::Vec3;
use mw_combat::modern::SwingType;
use mw_interaction::breakable::kind;
use mw_interaction::weapon_kind;
use mw_player_bevy::combat::{ModernRules, Wielded};
use mw_player_bevy::defense::{DefenseRecords, attack_stats, own_terms};
use mw_player_bevy::vitals::CombatSheet;
use sf_combat::projectile::End;
use sf_combat_bevy::projectile::{ProjectileEnded, ProjectileSpawned, Projectiles};
use sf_combat_bevy::{CombatSystems, Combatant};
use sf_combat_bevy::swing_path::{BladeSwept, SwingPathPlugin, SwingPathSystems};
use sf_coords::WorldPos;
use sf_interaction_bevy::sf_interaction::{TagId, UserKey};
use sf_interaction_bevy::{Blow, BlowId, BlowSystems, BlowWay, InteractionUser};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use sf_tunables_bevy::rest::when;
use tes3::esp::Weapon;

use crate::bash::BashSettings;
use crate::shot::{ShotsInFlight, land};

/// Tells a shot's blow from the same body's swings, which count from 0.
// tunables: const (identity)
const SHOT_NR: u64 = 1 << 63;
/// How far past where it stopped a flight is asked: it stopped as its sphere touched, a hair before the object.
// tunables: const (contact slop)
const TOUCH_M: f32 = 0.05;
/// The stat of a blow without a weapon.
// content: code (a stat's key, as `mw_player_bevy::skill_use` has them)
const BARE_HANDS: &str = "handtohand";

/// Needs the combat layer, the interaction shell and [`crate::bash::add`].
pub fn add(app: &mut App) {
    app.add_plugins(SwingPathPlugin)
        .add_message::<Blow>()
        .add_message::<ProjectileSpawned>()
        .add_message::<ProjectileEnded>()
        .add_systems(FixedUpdate, swings.after(SwingPathSystems).before(BlowSystems).run_if(when(on_message::<BladeSwept>)))
        .add_systems(FixedUpdate, flights.after(CombatSystems::Delivery).before(land).before(BlowSystems));
}

fn culprit(user: Option<&InteractionUser>, sheet: Option<&CombatSheet>) -> Option<UserKey> {
    user.map(|u| u.user).or(match sheet.map(|l| l.owner) {
        Some(StatOwner::Actor(key)) => Some(UserKey::Actor(key)),
        _ => None,
    })
}

type Striker = (&'static Combatant, Option<&'static Wielded>, Option<&'static CombatSheet>, Option<&'static InteractionUser>);

#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)] // system parameters
fn swings(
    mut swept: MessageReader<BladeSwept>,
    records: Option<Res<DefenseRecords>>,
    rules: Option<Res<ModernRules>>,
    bash: Res<BashSettings>,
    (table, index): (Option<Res<StatTableRes>>, Option<Res<StatIndex>>),
    sheets: Query<&Stats>,
    strikers: Query<Striker>,
    mut out: MessageWriter<Blow>,
) {
    for s in swept.read() {
        let Ok((who, wielded, link, user)) = strikers.get(s.attacker) else { continue };
        let sheet = link.zip(index.as_ref()).and_then(|(l, i)| sheets.get(i.get(l.owner)?).ok()).zip(table.as_ref().map(|t| &*t.0));
        let armed = || -> Option<(f32, TagId)> {
            let (records, rules) = (records.as_ref()?, rules.as_ref()?);
            let weapon = records.db().get::<Weapon>(wielded?.weapon.as_ref()?)?;
            let a = attack_stats(records, weapon, sheet, &rules.0.params);
            let way = a.weapon.swing(SwingType::of_kind(s.kind)?, rules.0.params.dir_min_frac);
            Some((a.weapon.max(way) * a.weapon.condition * a.str_term * a.skill_term, weapon_kind(weapon.data.weapon_type)?))
        };
        let natural = || {
            let own = rules.as_ref()?.0.stats.get(&who.fighter.id)?.natural?;
            Some((own.damage(s.kind, 0.5)?, kind::HAND)) // tunables: const (the middle of its range)
        };
        let fists = || {
            let (strength, skill) = records.as_ref().zip(rules.as_ref()).map_or((1.0, 1.0), |(r, m)| own_terms(r, BARE_HANDS, sheet, &m.0.params));
            (bash.0.fist_force * strength * skill, kind::HAND)
        };
        let (worth, kind) = armed().or_else(natural).unwrap_or_else(fists);
        let culprit = culprit(user, link);
        let id = BlowId { by: s.attacker.to_bits(), nr: u64::from(s.swing.0), part: s.hit };
        out.write(Blow { id, amount: worth * s.mv * s.strength, kind, culprit, rays: s.rays.clone(), radius: s.radius, way: BlowWay::Swing });
    }
}

/// A shot on its way: its blow, whose ray is only filled in for a tick, and where it was.
struct Way {
    blow: Blow,
    at: WorldPos,
}

impl Way {
    /// The blow over the way to `to` and `past` m on along `dir`.
    fn to(&mut self, to: WorldPos, past: Vec3) -> Option<Blow> {
        let way = self.at.delta_f32(to) + past;
        let from = std::mem::replace(&mut self.at, to);
        (way != Vec3::ZERO).then(|| Blow { rays: vec![(from, way)], ..self.blow.clone() })
    }
}

/// Every shot's way through the tick (module docs, "Shots"). Only what [`ShotsInFlight`] knows: a spell's bolt is no weapon.
#[allow(clippy::needless_pass_by_value)] // system parameters
fn flights(
    mut spawned: MessageReader<ProjectileSpawned>,
    mut ended: MessageReader<ProjectileEnded>,
    (shots, projectiles): (Option<Res<ShotsInFlight>>, Option<Res<Projectiles>>),
    shooters: Query<(Option<&InteractionUser>, Option<&CombatSheet>)>,
    mut ways: Local<BTreeMap<u64, Way>>,
    mut out: MessageWriter<Blow>,
) {
    for s in spawned.read() {
        let token = s.launch.token;
        let Some(flying) = shots.as_ref().and_then(|f| f.get(token)) else { continue };
        let culprit = shooters.get(flying.by).ok().and_then(|(user, sheet)| culprit(user, sheet));
        let id = BlowId { by: flying.by.to_bits(), nr: SHOT_NR | token, part: 0 };
        let amount = flying.shot.power.damage;
        let blow = Blow { id, amount, kind: kind::ARROW, culprit, rays: Vec::new(), radius: s.launch.spec.radius, way: BlowWay::Flight };
        ways.insert(token, Way { blow, at: s.launch.from });
    }
    if ways.is_empty() {
        ended.clear();
        return;
    }
    for e in ended.read() {
        let e = &e.ended;
        let Some(mut way) = ways.remove(&e.token) else { continue };
        let past = match e.end {
            End::World => e.dir * TOUCH_M,
            End::Character(_) | End::Expired => Vec3::ZERO,
            End::Cleared => continue,
        };
        out.write_batch(way.to(e.at, past));
    }
    for (_, p) in projectiles.iter().flat_map(|p| p.0.iter()) {
        out.write_batch(ways.get_mut(&p.token).and_then(|way| way.to(p.pos, Vec3::ZERO)));
    }
}

#[cfg(test)]
#[allow(clippy::default_trait_access, clippy::needless_for_each)] // test fixtures
#[path = "prop_blows_tests.rs"]
mod tests;
