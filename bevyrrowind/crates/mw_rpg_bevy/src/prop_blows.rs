//! Swings at breakable objects (combat-adapter.md "Prop targets (C14)"): the blade's way of every fighter (`sf_combat_bevy`
//! `BladeSwept`) as a blow of the interaction shell (`sf_interaction_bevy` `Blow`), which finds the object and counts it once.
//!
//! - **Amount**: the held weapon's record by the swing's direction, condition, Strength and skill ([`attack_stats`], whatever
//!   `mw.combat.weapon_damage.enabled` says: that switch is about people), times the row's motion value. Bare hands:
//!   `mw.rules.interaction.bash_fist_force` times it. A creature: its record's attack, even odds inside the range.
//! - **Kind**: [`weapon_kind`] (blunt or blade); no weapon is `hand`. What each does to a material: `DestructionRules`.
//! - **Culprit**: the attacker's [`InteractionUser`]; an NPC or a creature that uses nothing is named by the owner of its sheet.

use bevy_app::{App, FixedUpdate};
use bevy_ecs::prelude::*;
use mw_combat::modern::SwingType;
use mw_interaction::breakable::kind;
use mw_interaction::weapon_kind;
use mw_player_bevy::combat::{ModernRules, Wielded};
use mw_player_bevy::defense::{DefenseRecords, attack_stats};
use mw_player_bevy::vitals::CombatSheet;
use sf_combat_bevy::Combatant;
use sf_combat_bevy::swing_path::{BladeSwept, SwingPathPlugin, SwingPathSystems};
use sf_interaction_bevy::sf_interaction::{TagId, UserKey};
use sf_interaction_bevy::{Blow, BlowId, BlowSystems, BlowWay, InteractionUser};
use sf_stats_bevy::sf_stats::StatOwner;
use sf_stats_bevy::{StatIndex, StatTableRes, Stats};
use tes3::esp::Weapon;

use crate::bash::BashSettings;

/// Needs the combat layer, the interaction shell and [`crate::bash::add`].
pub fn add(app: &mut App) {
    app.add_plugins(SwingPathPlugin)
        .add_message::<Blow>()
        .add_systems(FixedUpdate, swings.after(SwingPathSystems).before(BlowSystems));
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
        let armed = || -> Option<(f32, TagId)> {
            let (records, rules) = (records.as_ref()?, rules.as_ref()?);
            let weapon = records.db().get::<Weapon>(wielded?.weapon.as_ref()?)?;
            let sheet = link.zip(index.as_ref()).and_then(|(l, i)| sheets.get(i.get(l.owner)?).ok()).zip(table.as_ref().map(|t| &*t.0));
            let a = attack_stats(records, weapon, sheet, &rules.0.params);
            let way = a.weapon.swing(SwingType::of_kind(s.kind)?, rules.0.params.dir_min_frac);
            Some((a.weapon.max(way) * a.weapon.condition * a.str_term * a.skill_term, weapon_kind(weapon.data.weapon_type)?))
        };
        let natural = || {
            let own = rules.as_ref()?.0.stats.get(&who.fighter.id)?.natural?;
            Some((own.damage(s.kind, 0.5)?, kind::HAND)) // tunables: const (the middle of its range)
        };
        let (worth, kind) = armed().or_else(natural).unwrap_or((bash.0.fist_force, kind::HAND));
        let culprit = user.map(|u| u.user).or(match link.map(|l| l.owner) {
            Some(StatOwner::Actor(key)) => Some(UserKey::Actor(key)),
            _ => None,
        });
        let id = BlowId { by: s.attacker.to_bits(), nr: u64::from(s.swing.0), part: s.hit };
        out.write(Blow { id, amount: worth * s.mv * s.strength, kind, culprit, rays: s.rays.clone(), radius: s.radius, way: BlowWay::Swing });
    }
}

#[cfg(test)]
#[allow(clippy::default_trait_access, clippy::needless_for_each)] // test fixtures
#[path = "prop_blows_tests.rs"]
mod tests;
