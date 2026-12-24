//! What an NPC fighter fights with (superfargoth combat-delivery.md "Ranged fighters (C8e)"): the class of the weapon it holds
//! gives it its sheet, as [`Wielded`] does for the player.
//!
//! - **Who**: the sparring partner and the promoted `NPC_`s; creatures keep their rig's sheet.
//! - **Which class** ([`arm_fighters`]): the held weapon's, when that class has a compiled sheet of its own and a tactics table for
//!   it (`combat/tactics/<sheet>.ron`), and a launcher only with `mw.combat.ranged.npc.enabled` on. Everybody else keeps the default
//!   class: no [`Wielded`], the sword's sheet, as if this module were not there.
//! - **Hand to hand**: one with a launcher it cannot shoot (nothing left in its [`Quiver`]), or with its target on top of it
//!   ([`feel_crowd`]), puts the launcher away ([`PutAway`]) and takes up the best other weapon of its record's roll and the shield
//!   that goes with it, else its bare hands. That goes through [`EquippedHeld`], as whatever the player equips: the body shows it, the
//!   rules read its numbers, the blade is fitted to it. With arrows left and room again the launcher comes back.
//!   [`feel_crowd`] has two distances and one wait, so a target at either edge does not make it change to and fro.
//!   Demoted, it carries its record's own weapon again; a corpse keeps what it died with.
//! - **When**: between its moves, as the player's ([`crate::combat`]): a swing, a draw or a loose under way is finished in the sheet it began in.
//! - **People of the world** (only while they may shoot, [`CombatTuning::npcs_shoot`]): one the host gave nothing to hold fights with
//!   what its record's own roll puts in its hand, the very roll its body is dressed from ([`RecordWeapon`]), and carries as many
//!   pieces as that roll gave it. Both are rolled once ([`roll_packs`]), as it begins to fight or is promoted: a demotion gives no
//!   arrow back, nor does a body spawned anew: its store knows what it shot (`mw_rpg_bevy::shot`).
//! - **How far off it stops** ([`write_reach`]): one who shoots tells the AI the far edge of its band
//!   (`combat.delivery.ranged.band_margin_m` inside it), a walker too, for there it becomes a fighter. A fighter's follows what it has in hand, not what it is about to take. Nobody else has a reach.
//! - **Shots**: `mw_rpg_bevy::shot` reads [`Wielded`] and the quiver, writes the launcher and spends the piece.

use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_ecs::query::QueryData;
use bevy_ecs::system::SystemParam;
use bevy_time::prelude::*;
use mw_actors::held::{self, HeldContext, LevelledSeed};
use mw_actors_bevy::held::EquippedHeld;
use mw_combat::weapon_classes::WeaponClass;
use sf_ai_bevy::{AiCombat, AiCombatConfig, AiCombatReach, AiCombatSystems};
use sf_action::ActionClass;
use sf_action_bevy::{ActionBody, ActionCharacter, ActionSystems};
use sf_character_bevy::Character;
use sf_combat_bevy::Combatant;
use sf_combat::npc::shooting_m;
use sf_combat_bevy::npc::{NpcEngage, NpcTuning, TacticsBook};
use sf_combat_bevy::npc_shot::Launcher;
use sf_records::{RecordDb, RecordId};
use tes3::esp::{Npc, Weapon};

use crate::combat::{ArmedClass, CombatTuning, PlayerCombat, ReadiedShot, Wielded, withhold};
use crate::defense::{DefenseRecords, held_weapon, type_word};
use crate::dummy::Sparring;
use crate::npc_fighters::{Dressed, NpcFighter};

/// The ammunition a fighter carries for its launcher; for a thrown weapon, that weapon. Whoever makes the fighter fills it, a shot
/// takes one. The player's is their inventory; for somebody placed in the world this is the count of what its store holds, once it
/// has one (`mw_rpg_bevy::shot`).
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct Quiver {
    pub ammo: RecordId,
    pub left: u32,
}

/// What a person of the world fights with by its record's own roll; it stays with the body.
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct RecordWeapon {
    /// The weapon it holds; `None`: bare hands.
    pub weapon: Option<RecordId>,
    /// What it takes up instead of a launcher ([`held::npc_melee_loadout`]), and the shield with it.
    pub melee: Option<RecordId>,
    pub shield: Option<RecordId>,
}

/// The launcher a fighter fights hand to hand without (module docs, "Hand to hand").
#[derive(Component, Clone, Debug, PartialEq, Eq)]
pub struct PutAway {
    pub launcher: RecordId,
    /// What the host had equipped its character with.
    held: Option<EquippedHeld>,
    /// `false`: taken up again. This stays until the body shows it, for till then it still shows the other weapon.
    pub away: bool,
}

/// Whether a shooter's target is on top of it, and for how long it has been about to change its mind.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct Crowd {
    pub near: bool,
    s: f32,
}

/// What [`arm_fighters`] and the shots put on a fighter who does not fight by the default class.
type Arms = (Wielded, ReadiedShot, Launcher);

/// All this module puts on a fighter; it goes with the fighter. The [`Quiver`] and the [`RecordWeapon`] stay.
pub(crate) type FighterArms = (Arms, PutAway, Crowd);

/// Anybody the four systems of this module look at: in a fight, a fighter, or one the AI's reach is still written on.
type Concerned = Or<(With<AiCombat>, With<AiCombatReach>, With<NpcFighter>, With<Sparring>)>;

/// Registers the arming ([`crate::combat::add`] calls it).
pub(crate) fn add(app: &mut App) {
    app.add_systems(
        FixedUpdate,
        (roll_packs, feel_crowd, arm_fighters, write_reach)
            .chain()
            .run_if(any_match_filter::<Concerned>)
            .after(crate::link_bodies::settle)
            .before(ActionSystems::Command)
            .before(AiCombatSystems),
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

/// What a fighter carries.
#[derive(QueryData)]
pub(crate) struct Kit {
    own: Option<&'static RecordWeapon>,
    quiver: Option<&'static Quiver>,
    put_away: Option<&'static PutAway>,
}

/// The weapon `character`, an `NPC_`, fights with when nothing keeps it from it: what it has put away, else what the host gave it to
/// hold, else its record's.
fn weapon_of<'a>(db: &'a RecordDb, character: &Character, own: Option<&RecordWeapon>, put_away: Option<&PutAway>) -> Option<&'a Weapon> {
    match (character, put_away) {
        (Character::Record { kind, .. }, _) if &**kind != mw_actors::NPC_KIND => None,
        (_, Some(p)) => db.get::<Weapon>(&p.launcher),
        (Character::Record { state, .. }, None) if state.held.is_none() => db.get::<Weapon>(own?.weapon.as_ref()?),
        _ => held_weapon(db, character),
    }
}

/// What a fighter fights with now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Choice {
    /// `None`: by the default class.
    wielded: Option<Wielded>,
    /// The launcher it would shoot with, which it has to put away for that.
    without: Option<RecordId>,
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

    /// The weapon of `character` and its class ([`weapon_of`]).
    fn weapon(&self, character: &Character, kit: &KitItem) -> Option<(&Weapon, usize, &ArmedClass)> {
        let (combat, records, on) = (self.combat.as_ref()?, self.records.as_ref()?, self.npcs_shoot());
        let w = weapon_of(records.db(), character, kit.own.filter(|_| on), kit.put_away.filter(|_| on))?;
        let class = combat.class_of(type_word(w.data.weapon_type), on);
        Some((w, class, combat.classes.get(class)?))
    }

    /// `w` in the hand of a fighter; `None`: it fights with it by the default class.
    fn wields(&self, w: &Weapon, class: usize) -> Option<Wielded> {
        let combat = self.combat.as_ref()?;
        let key = combat.classes.get(class)?.sheet.key;
        let has_table = key != combat.sheet.as_ref()?.key && self.book.tables.contains_key(&key);
        has_table.then(|| Wielded { class, weapon: Some(RecordId::new(&w.id)) })
    }

    /// What `character` fights with, `crowded` or not (module docs, "Which class", "Hand to hand").
    fn of(&self, character: &Character, kit: &KitItem, crowded: bool) -> Choice {
        let (Some((w, class, armed)), Some(combat), Some(records)) = (self.weapon(character, kit), &self.combat, &self.records) else { return Choice::default() };
        let (db, wielded, id) = (records.db(), self.wields(w, class), RecordId::new(&w.id));
        let shoots = armed.row.launcher();
        if !shoots || (!crowded && wielded.is_some() && supply(db, &armed.row, Some(&id), kit.quiver).is_some()) {
            return Choice { wielded, without: None };
        }
        let melee = kit.own.and_then(|o| db.get::<Weapon>(o.melee.as_ref()?));
        Choice { wielded: melee.and_then(|m| self.wields(m, combat.class_of(type_word(m.data.weapon_type), false))), without: Some(id) }
    }

    /// The nearest and the farthest a fighter of `class` stands to shoot, `margin_m` inside its bands; `None`: it does not shoot.
    fn band(&self, class: &ArmedClass, margin_m: f32) -> Option<(f32, f32)> {
        let rows = &self.book.tables.get(&class.sheet.key).filter(|_| class.row.launcher())?.tactics.rows;
        let at = |from: f32| rows.iter().filter_map(move |r| shooting_m(r, from, margin_m));
        Some((at(0.0).min_by(f32::total_cmp)?, at(f32::INFINITY).max_by(f32::total_cmp)?))
    }
}

/// The people [`roll_packs`] looks at: in a fight, or fighters.
type Unrolled = (Without<RecordWeapon>, Or<(With<AiCombat>, With<NpcFighter>)>);

/// Rolls what a person of the world fights with, once (module docs, "People of the world").
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn roll_packs(mut commands: Commands, classes: Classes, people: Query<(Entity, &Character, Has<Quiver>), Unrolled>) {
    let (true, Some(combat), Some(records)) = (classes.npcs_shoot(), &classes.combat, &classes.records) else { return };
    let db = records.db();
    for (body, character, has_quiver) in &people {
        let Character::Record { kind, id, .. } = character else { continue };
        let Some(npc) = db.get::<Npc>(id).filter(|_| &**kind == mw_actors::NPC_KIND) else { continue };
        let seed = LevelledSeed::BY_RECORD;
        let id = |w: &Weapon| RecordId::new(&w.id);
        let melee = held::npc_melee_loadout(db, npc, seed);
        let own = RecordWeapon {
            weapon: held::npc_loadout(db, npc, HeldContext::default(), seed).weapon.map(id),
            melee: melee.weapon.map(id),
            shield: melee.shield().map(|s| RecordId::new(&s.id)),
        };
        if let Some(w) = weapon_of(db, character, Some(&own), None).filter(|_| !has_quiver)
            && let Some(class) = combat.classes.get(combat.class_of(type_word(w.data.weapon_type), true)).filter(|c| c.row.launcher())
            && let Some(quiver) = quiver_from(db, &class.row, &RecordId::new(&w.id), &held::npc_stacks(db, npc, seed))
        {
            commands.entity(body).insert(quiver);
        }
        commands.entity(body).insert(own);
    }
}

/// The shooters among the fighters, as [`feel_crowd`] sees them.
type Shooters = (Entity, &'static ActionBody, Option<&'static NpcEngage>, Kit, Option<&'static mut Crowd>);

/// Fixed tick: whether a shooter's target is on top of it. Nearer than `mw.combat.ranged.npc.melee_m` for `mw.combat.ranged.npc.melee_s`:
/// yes, until it has been farther off than the nearest its launcher shoots from (`combat.delivery.ranged.band_margin_m` inside the band;
/// never less than that margin beyond `melee_m`) for as long. Without a target it has all the room.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn feel_crowd(
    mut commands: Commands,
    time: Res<Time>,
    classes: Classes,
    npc: Option<Res<NpcTuning>>,
    dressed: Dressed,
    bodies: Query<(&ActionCharacter, &ActionBody)>,
    mut shooters: Query<Shooters, Or<(With<Sparring>, With<NpcFighter>)>>,
) {
    let (melee_m, melee_s) = classes.tuning.as_ref().map_or((0.0, 0.0), |t| t.ranged_npc_melee);
    let margin_m = npc.map_or(0.0, |n| n.pick.band_margin_m);
    for (body, stands, engage, kit, crowd) in &mut shooters {
        let armed = dressed.of(body).and_then(|(_, c)| classes.weapon(c, &kit));
        let Some((near_m, _)) = armed.and_then(|(.., class)| classes.band(class, margin_m)) else {
            if crowd.is_some() {
                commands.entity(body).remove::<Crowd>();
            }
            continue;
        };
        let target = engage.and_then(|e| e.target).and_then(|id| bodies.iter().find(|(c, _)| c.id == id));
        let off = target.map_or(f32::INFINITY, |(_, t)| stands.loco.position.delta_f32(t.loco.position).length());
        let mut now = crowd.as_deref().copied().unwrap_or_default();
        let turns = if now.near { off > near_m.max(melee_m + margin_m) } else { off < melee_m };
        now.s = if turns { now.s + time.delta_secs() } else { 0.0 };
        if turns && now.s >= melee_s {
            now = Crowd { near: !now.near, s: 0.0 };
        }
        match crowd {
            Some(mut c) => _ = c.set_if_neq(now),
            None => _ = commands.entity(body).insert(now),
        }
    }
}

/// The fighters [`arm_fighters`] arms.
type Fighters = (Entity, &'static mut ActionCharacter, &'static mut Combatant, Option<&'static mut Wielded>, Kit, Option<&'static Crowd>);

/// Fixed tick, before the commands: each fighter's class and with it its sheet, and what it holds for it (module docs).
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn arm_fighters(
    mut commands: Commands,
    classes: Classes,
    dressed: Dressed,
    equipped: Query<&EquippedHeld>,
    mut fighters: Query<Fighters, Or<(With<Sparring>, With<NpcFighter>)>>,
) {
    let (Some(combat), Some(_), Some(records)) = (&classes.combat, &classes.tuning, &classes.records) else { return };
    let Some(default) = combat.sheet.as_ref() else { return };
    for (body, mut character, mut combatant, mut wielded, kit, crowd) in &mut fighters {
        let holder = dressed.of(body);
        let now = holder.map(|(_, c)| classes.of(c, &kit, crowd.is_some_and(|c| c.near))).unwrap_or_default();
        let away = kit.put_away.is_some_and(|p| p.away);
        let changes_hands = away != now.without.is_some();
        // Without a class of its own it fights by the default sheet, whose moves are finished too.
        let playing = wielded.as_ref().and_then(|w| combat.classes.get(w.class)).map_or(default, |c| &c.sheet);
        if wielded.as_deref() == now.wielded.as_ref() && !changes_hands {
            // The body shows the launcher it took up again.
            let shown = |c: &Character| held_weapon(records.db(), c).is_none_or(|w| kit.put_away.is_some_and(|p| p.launcher == RecordId::new(&w.id)));
            if !away && kit.put_away.is_some() && holder.is_none_or(|(_, c)| shown(c)) {
                commands.entity(body).remove::<PutAway>();
            }
            continue;
        }
        // The dead keep what they hold.
        if playing.moves.moves.contains_key(&character.state.mov) || (changes_hands && combatant.fighter.dead()) {
            continue;
        }
        let sheet = now.wielded.as_ref().and_then(|w| combat.classes.get(w.class)).map_or(default, |c| &c.sheet);
        combatant.fighter.moveset = sheet.key;
        combatant.fighter.weapon = sheet.weapon;
        character.state.mode.moveset = Some(sheet.key);
        if let Some((holder, dressed)) = holder.filter(|_| changes_hands) {
            // Changing its mind before the body shows the launcher again: that is still what it had.
            let held = kit.put_away.map_or_else(|| equipped.get(holder).ok().cloned(), |p| p.held.clone());
            let launcher = now.without.clone().or_else(|| kit.put_away.map(|p| p.launcher.clone()));
            if now.without.is_some() {
                commands.entity(holder).insert(hand_to_hand(dressed, kit.own));
            } else {
                take_back(&mut commands, holder, held.clone());
            }
            if let Some(launcher) = launcher {
                commands.entity(body).insert(PutAway { launcher, held, away: now.without.is_some() });
            }
        }
        if now.wielded.is_none() || changes_hands {
            commands.entity(body).remove::<Arms>();
            // An empty launcher's draw was withheld; its hands are free again.
            for class in [ActionClass::Light, ActionClass::Heavy] {
                withhold(&mut combatant, class, false);
            }
        }
        match (now.wielded, wielded.as_mut()) {
            (Some(now), Some(w)) if !changes_hands => **w = now,
            (Some(now), _) => _ = commands.entity(body).insert(now),
            (None, _) => {}
        }
    }
}

/// What `character` holds without its launcher: the weapon and shield of its roll (`own`), and the light it carries now.
fn hand_to_hand(character: &Character, own: Option<&RecordWeapon>) -> EquippedHeld {
    let light = match character {
        Character::Record { state, .. } => state.held.iter().flatten().find(|h| h.light.is_some()).map(|h| &h.item),
        Character::Recipe(_) => None,
    };
    let rolled = own.into_iter().flat_map(|o| [o.melee.as_ref(), o.shield.as_ref()]).flatten();
    EquippedHeld(rolled.chain(light).map(|id| id.as_str().to_owned()).collect())
}

/// `holder` holds what it did before it put its launcher away: `held` by the host, else its record's.
fn take_back(commands: &mut Commands, holder: Entity, held: Option<EquippedHeld>) {
    match held {
        Some(held) => commands.entity(holder).insert(held),
        None => commands.entity(holder).remove::<EquippedHeld>(),
    };
}

/// A person of the world who fights no more has its launcher in hand again ([`crate::npc_fighters::demote`]).
pub(crate) fn lay_down(commands: &mut Commands, body: Entity, put_away: Option<&PutAway>) {
    if let Some(p) = put_away.filter(|p| p.away) {
        take_back(commands, body, p.held.clone());
    }
}

/// The people [`write_reach`] looks at.
type Reaching = (Entity, &'static Character, Kit, Option<&'static Wielded>, Has<NpcFighter>, Option<&'static mut AiCombatReach>, Has<AiCombat>);

/// Keeps how far off the AI brings a fight's shooters (module docs, "How far off it stops").
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
pub(crate) fn write_reach(
    mut commands: Commands,
    classes: Classes,
    (npc, ai): (Option<Res<NpcTuning>>, Option<Res<AiCombatConfig>>),
    mut people: Query<Reaching, Or<(With<AiCombat>, With<AiCombatReach>)>>,
) {
    let (Some(npc), Some(ai)) = (npc, ai) else { return };
    for (body, character, kit, wielded, fighter, written, fights) in &mut people {
        let class = if fighter { wielded.map(|w| w.class) } else { classes.of(character, &kit, false).wielded.map(|w| w.class) };
        let class = class.filter(|_| fights).and_then(|c| classes.combat.as_ref()?.classes.get(c));
        let band = class.and_then(|c| classes.band(c, npc.pick.band_margin_m));
        // The AI adds its own `engage_m` to it.
        let next = band.map(|(_, far)| AiCombatReach((far - ai.0.engage_m).max(0.0)));
        match (next, written) {
            (Some(next), Some(mut reach)) => _ = reach.set_if_neq(next),
            (Some(next), None) => _ = commands.entity(body).insert(next),
            (None, Some(_)) => _ = commands.entity(body).remove::<AiCombatReach>(),
            (None, None) => {}
        }
    }
}
