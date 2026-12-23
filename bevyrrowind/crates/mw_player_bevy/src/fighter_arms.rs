//! What an NPC fighter fights with (superfargoth combat-delivery.md "Ranged fighters (C8e)"): the class of the weapon it holds
//! gives it its sheet, as [`Wielded`] does for the player.
//!
//! - **Who**: the sparring partner and the promoted `NPC_`s; creatures keep their rig's sheet.
//! - **Which class** ([`arm_fighters`]): the held weapon's, when that class has a compiled sheet of its own and a tactics table for
//!   it (`combat/tactics/<sheet>.ron`), and a launcher only with `mw.combat.ranged.npc.enabled` on and a [`Quiver`] it can shoot
//!   from. Everybody else keeps the default class: no [`Wielded`], the sword's sheet, as if this module were not there. So an archer
//!   out of arrows fights as one without.
//! - **When**: between its moves, as the player's ([`crate::combat`]): a swing, a draw or a loose under way is finished in the sheet it began in.
//! - **People of the world** (only while they may shoot, [`CombatTuning::npcs_shoot`]): one the host gave nothing to hold fights with
//!   what its record's own roll puts in its hand, the very roll its body is dressed from ([`RecordWeapon`]), and carries as many
//!   pieces as that roll gave it. Both are rolled once ([`roll_packs`]), as it begins to fight or is promoted: a demotion gives no
//!   arrow back, only a body spawned anew has its quiver full again.
//! - **How far off it stops** ([`write_reach`]): one with something to shoot tells the AI the far edge of its band
//!   (`combat.delivery.ranged.band_margin_m` inside it), a walker too, for there it becomes a fighter. Nobody else has a reach.
//! - **Shots**: `mw_rpg_bevy::shot` reads [`Wielded`] and the quiver, writes the launcher and spends the piece.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::system::SystemParam;
use mw_actors::held::{self, HeldContext, LevelledSeed};
use mw_combat::weapon_classes::WeaponClass;
use sf_ai_bevy::{AiCombat, AiCombatConfig, AiCombatReach, AiCombatSystems};
use sf_action::ActionClass;
use sf_action_bevy::{ActionCharacter, ActionSystems};
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use sf_combat::npc::shooting_m;
use sf_combat_bevy::npc::{NpcTuning, TacticsBook};
use sf_combat_bevy::npc_shot::Launcher;
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Npc, Weapon};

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

/// The weapon a person of the world holds by its record's own roll; `None`: bare hands. It stays with the body.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct RecordWeapon(pub Option<RecordId>);

/// What [`arm_fighters`] and the shots put on a fighter; it goes with the fighter. The [`Quiver`] stays.
pub(crate) type Arms = (Wielded, ReadiedShot, Launcher);

/// Registers the arming ([`crate::combat::add`] calls it).
pub(crate) fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (roll_packs, write_reach, arm_fighters).chain().after(crate::npc_fighters::promote).before(ActionSystems::Command).before(AiCombatSystems),
    );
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

/// Every piece `row` shoots among `stacks`: of the best kind (as [`held::best_weapon`] picks it), or the thrown `weapon` itself.
fn quiver_from(db: &RecordDb, row: &WeaponClass, weapon: &RecordId, stacks: &[(RecordId, u32)]) -> Option<Quiver> {
    let ammo = if row.own_ammo {
        weapon
    } else {
        let kinds = stacks.iter().filter_map(|(id, _)| Some((id, db.get::<Weapon>(id)?)));
        kinds.filter(|(_, w)| row.ammo.iter().any(|t| t == type_word(w.data.weapon_type))).max_by_key(|(_, w)| w.data.chop_max)?.0
    };
    let left = stacks.iter().filter(|(id, _)| id == ammo).map(|(_, n)| n).sum();
    (left > 0).then(|| Quiver { ammo: ammo.clone(), left })
}

/// The weapon `character`, an `NPC_`, fights with: what the host gave it to hold, else its record's (`own`).
fn weapon_of<'a>(db: &'a RecordDb, character: &Character, own: Option<&RecordWeapon>) -> Option<&'a Weapon> {
    match character {
        Character::Record { kind, .. } if &**kind != mw_actors::NPC_KIND => None,
        Character::Record { state, .. } if state.held.is_none() => db.get::<Weapon>(own?.0.as_ref()?),
        _ => held_weapon(db, character),
    }
}

/// What decides a fighter's class (module docs, "Which class").
#[derive(SystemParam)]
pub(crate) struct Classes<'w> {
    combat: Option<Res<'w, PlayerCombat>>,
    tuning: Option<Res<'w, CombatTuning>>,
    records: Option<Res<'w, DefenseRecords>>,
    book: Res<'w, TacticsBook>,
}

impl Classes<'_> {
    fn npcs_shoot(&self) -> bool {
        self.tuning.as_ref().is_some_and(|t| t.npcs_shoot())
    }

    /// The class `character` fights by with `quiver`; `None`: the default one.
    fn of(&self, character: &Character, own: Option<&RecordWeapon>, quiver: Option<&Quiver>) -> Option<Wielded> {
        let (combat, tuning, records) = (self.combat.as_ref()?, self.tuning.as_ref()?, self.records.as_ref()?);
        let w = weapon_of(records.db(), character, own.filter(|_| tuning.npcs_shoot()))?;
        let now = Wielded { class: combat.class_of(type_word(w.data.weapon_type), tuning.npcs_shoot()), weapon: Some(RecordId::new(&w.id)) };
        let class = combat.classes.get(now.class)?;
        let has_table = class.sheet.key != combat.sheet.as_ref()?.key && self.book.tables.contains_key(&class.sheet.key);
        let armed = !class.row.launcher() || supply(records.db(), &class.row, now.weapon.as_ref(), quiver).is_some();
        (has_table && armed).then_some(now)
    }
}

/// The people [`roll_packs`] looks at: in a fight, or fighters.
type Unrolled = (Without<RecordWeapon>, Or<(With<AiCombat>, With<NpcFighter>)>);

/// Rolls what a person of the world fights with, once (module docs, "People of the world").
#[allow(clippy::needless_pass_by_value)] // system parameters
fn roll_packs(mut commands: Commands, classes: Classes, people: Query<(Entity, &Character, Has<Quiver>), Unrolled>) {
    let (true, Some(combat), Some(records)) = (classes.npcs_shoot(), &classes.combat, &classes.records) else { return };
    let db = records.db();
    for (body, character, has_quiver) in &people {
        let Character::Record { kind, id, .. } = character else { continue };
        let Some(npc) = db.get::<Npc>(id).filter(|_| &**kind == mw_actors::NPC_KIND) else { continue };
        let seed = LevelledSeed::BY_RECORD;
        let own = RecordWeapon(held::npc_loadout(db, npc, HeldContext::default(), seed).weapon.map(|w| RecordId::new(&w.id)));
        if let Some(w) = weapon_of(db, character, Some(&own)).filter(|_| !has_quiver)
            && let Some(class) = combat.classes.get(combat.class_of(type_word(w.data.weapon_type), true)).filter(|c| c.row.launcher())
            && let Some(quiver) = quiver_from(db, &class.row, &RecordId::new(&w.id), &held::npc_stacks(db, npc, seed))
        {
            commands.entity(body).insert(quiver);
        }
        commands.entity(body).insert(own);
    }
}

/// The people [`write_reach`] looks at.
type Reaching = (Entity, &'static Character, Option<&'static RecordWeapon>, Option<&'static Quiver>, Option<&'static mut AiCombatReach>, Has<AiCombat>);

/// Keeps how far off the AI brings a fight's shooters (module docs, "How far off it stops").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn write_reach(
    mut commands: Commands,
    classes: Classes,
    (npc, ai): (Option<Res<NpcTuning>>, Option<Res<AiCombatConfig>>),
    mut people: Query<Reaching, Or<(With<AiCombat>, With<AiCombatReach>)>>,
) {
    let (Some(npc), Some(ai)) = (npc, ai) else { return };
    for (body, character, own, quiver, written, fights) in &mut people {
        let class = classes.of(character, own, quiver).filter(|_| fights).and_then(|w| classes.combat.as_ref()?.classes.get(w.class));
        let next = class.filter(|c| c.row.launcher()).and_then(|class| {
            let rows = &classes.book.tables.get(&class.sheet.key)?.tactics.rows;
            let far = rows.iter().filter_map(|r| shooting_m(r, f32::INFINITY, npc.pick.band_margin_m)).max_by(f32::total_cmp)?;
            // The AI adds its own `engage_m` to it.
            Some(AiCombatReach((far - ai.0.engage_m).max(0.0)))
        });
        match (next, written) {
            (Some(next), Some(mut reach)) => _ = reach.set_if_neq(next),
            (Some(next), None) => _ = commands.entity(body).insert(next),
            (None, Some(_)) => _ = commands.entity(body).remove::<AiCombatReach>(),
            (None, None) => {}
        }
    }
}

/// The fighters [`arm_fighters`] arms.
type Fighters = (
    Entity,
    &'static mut ActionCharacter,
    &'static mut Combatant,
    Option<&'static mut Wielded>,
    Option<&'static RecordWeapon>,
    Option<&'static Quiver>,
);

/// Fixed tick, before the commands: each fighter's class and with it its sheet (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn arm_fighters(
    mut commands: Commands,
    classes: Classes,
    dressed: Dressed,
    mut fighters: Query<Fighters, Or<(With<Sparring>, With<NpcFighter>)>>,
) {
    let (Some(combat), Some(_), Some(_)) = (&classes.combat, &classes.tuning, &classes.records) else { return };
    let Some(default) = combat.sheet.as_ref() else { return };
    for (body, mut character, mut combatant, mut wielded, own, quiver) in &mut fighters {
        let now = dressed.of(body).and_then(|(_, c)| classes.of(c, own, quiver));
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
