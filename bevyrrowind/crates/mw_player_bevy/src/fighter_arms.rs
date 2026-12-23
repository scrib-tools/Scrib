//! What an NPC fighter fights with (superfargoth combat-delivery.md "Ranged fighters (C8e)"): the class of the weapon it holds
//! gives it its sheet, as [`Wielded`] does for the player.
//!
//! - **Who**: the sparring partner and the promoted `NPC_`s; creatures keep their rig's sheet.
//! - **Which class** ([`arm_fighters`]): the held weapon's, when that class has a compiled sheet of its own and a tactics table for
//!   it (`combat/tactics/<sheet>.ron`), and a launcher only with `mw.combat.ranged.npc.enabled` on and a [`Quiver`] it can shoot
//!   from. Everybody else keeps the default class: no [`Wielded`], the sword's sheet, as if this module were not there. So an archer
//!   out of arrows fights as one without.
//! - **When**: between its moves, as the player's ([`crate::combat`]): a swing, a draw or a loose under way is finished in the sheet it began in.
//! - **Shots**: `mw_rpg_bevy::shot` reads [`Wielded`] and the quiver, writes the launcher and spends the piece.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use mw_combat::weapon_classes::WeaponClass;
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use sf_combat_bevy::npc::TacticsBook;
use sf_combat_bevy::npc_shot::Launcher;
use sf_records::{RecordDb, RecordId};
use tes3::esp::Weapon;

use crate::combat::{CombatTuning, PlayerCombat, ReadiedShot, Wielded, withhold};
use crate::defense::{DefenseRecords, held_weapon, type_word};
use crate::dummy::Sparring;
use crate::npc_fighters::{Dressed, NpcFighter};

/// The ammunition a fighter carries for its launcher; for a thrown weapon, that weapon. Whoever makes the fighter fills it, a shot
/// takes one. The player's is their inventory.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Quiver {
    pub ammo: RecordId,
    pub left: u32,
}

/// What [`arm_fighters`] and the shots put on a fighter; it goes with the fighter. The [`Quiver`] stays.
pub(crate) type Arms = (Wielded, ReadiedShot, Launcher);

/// Registers the arming ([`crate::combat::add`] calls it).
pub(crate) fn add(app: &mut App) {
    app.add_systems(FixedUpdate, arm_fighters.after(crate::npc_fighters::promote).before(ActionSystems::Command));
}

/// The piece a fighter with `weapon` of class `row` shoots out of `quiver`; `None`: it is empty or does not fit.
#[must_use]
pub fn supply<'a>(db: &RecordDb, row: &WeaponClass, weapon: Option<&RecordId>, quiver: Option<&'a Quiver>) -> Option<&'a RecordId> {
    let ammo = &quiver.filter(|q| q.left > 0)?.ammo;
    let fits = if row.own_ammo {
        weapon == Some(ammo)
    } else {
        db.get::<Weapon>(ammo).is_some_and(|w| row.ammo.iter().any(|t| t == type_word(w.data.weapon_type)))
    };
    fits.then_some(ammo)
}

/// The fighters [`arm_fighters`] arms.
type Fighters = (Entity, &'static mut ActionCharacter, &'static mut Combatant, Option<&'static mut Wielded>, Option<&'static Quiver>);

/// Fixed tick, before the commands: each fighter's class and with it its sheet (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn arm_fighters(
    mut commands: Commands,
    (combat, tuning): (Option<Res<PlayerCombat>>, Option<Res<CombatTuning>>),
    records: Option<Res<DefenseRecords>>,
    book: Res<TacticsBook>,
    dressed: Dressed,
    mut fighters: Query<Fighters, Or<(With<Sparring>, With<NpcFighter>)>>,
) {
    let (Some(combat), Some(tuning), Some(records)) = (combat, tuning, records) else { return };
    let Some(default) = combat.sheet.as_ref() else { return };
    for (body, mut character, mut combatant, mut wielded, quiver) in &mut fighters {
        let weapon = dressed.of(body).and_then(|(_, c)| {
            let npc = matches!(c, Character::Record { kind, .. } if &**kind == mw_actors::NPC_KIND);
            held_weapon(records.db(), c).filter(|_| npc)
        });
        let now = weapon.and_then(|w| {
            let now = Wielded { class: combat.class_of(type_word(w.data.weapon_type), tuning.npcs_shoot()), weapon: Some(RecordId::new(&w.id)) };
            let class = combat.classes.get(now.class)?;
            let own = class.sheet.key != default.key && book.tables.contains_key(&class.sheet.key);
            let armed = !class.row.launcher() || supply(records.db(), &class.row, now.weapon.as_ref(), quiver).is_some();
            (own && armed).then_some(now)
        });
        // Without a class of its own it fights by the default sheet, whose moves are finished too.
        let playing = wielded.as_ref().and_then(|w| combat.classes.get(w.class)).map_or(default, |c| &c.sheet);
        if wielded.as_deref() == now.as_ref() || playing.moves.moves.contains_key(&character.state.mov) {
            continue;
        }
        let sheet = now.as_ref().and_then(|w| combat.classes.get(w.class)).map_or(default, |c| &c.sheet);
        combatant.fighter.moveset = sheet.key;
        combatant.fighter.weapon = sheet.weapon;
        character.state.mode.moveset = Some(sheet.key);
        match (now, wielded.as_mut()) {
            (Some(now), Some(w)) => **w = now,
            (Some(now), None) => _ = commands.entity(body).insert(now),
            (None, _) => {
                commands.entity(body).remove::<Arms>();
                // An empty launcher's draw was withheld; its hands are free again.
                for class in [ActionClass::Light, ActionClass::Heavy] {
                    withhold(&mut combatant, class, false);
                }
            }
        }
    }
}
