//! Morrowind's hit feel (C29m; combat-adapter.md "Hit feel (C29)"): what a struck body is made of
//! and what a landed hit sounds like. Presentation only: nothing here feeds the fight.
//!
//! - **Materials** ([`dress_materials`], `Update`): a combatant whose avatar is an `NPC_` record
//!   gets a `sf_combat_bevy::HitMaterial` with one material per armour slot ([`ARMOUR_SLOTS`]) of
//!   the outfit the record wears (`mw_actors::equip::auto_equip`, levelled lists by record, as the
//!   footsteps read it): the piece's weight class (`mw_combat::feel::LIGHT_ARMOR` ...) or `flesh`
//!   for an empty slot. The framework picks one per hit, `OpenMW`'s random armour slot (`local.lua`
//!   20-47 @ `388d36c`). A creature is all of one material, its record's blood type ([`blood_material`]). No guard material yet: the guard is the weapon's (a shield block, C2d,
//!   would set it).
//! - **Sounds** ([`play_hit_sounds`], `FixedUpdate` after `CombatSystems::Apply`): each
//!   `HitFeelCue` plays `mw_combat::feel::hit_sounds` (the armour's hit sound, then `Health Damage`
//!   unless guarded) on the struck body.
//! - **Rows** ([`load_rows`], `Update`): the `sf.combat.hit_feel` records (`base/records/hit_feel.ron`) become the table of
//!   `Movesets::feel`, again after a saved file. A row that cannot be is one error in the log, the others count.
//! - **Particles** ([`show_hits`], `FixedUpdate` after `CombatSystems::Apply`; superfargoth `particles.md` "Who asks"): each
//!   `HitLanded` asks once for the effect its row names (`vfx`), at the contact, along attacker to defender. Hit feel off
//!   changes nothing here. A guarded hit meets the weapon the defender has in hand, given or its record's own
//!   ([`crate::defense::weapon_in_hand`]): its type's word ([`crate::defense::type_word`]) is the row's material; bare hands: the body's.
//! - Not yet: the attacker's weight class from its weapon record (`Outcome.feel`) waits for a
//!   gameplay equipment source for the player and the dummies (the sheet's `defaults.feel` holds:
//!   `medium` for the 1H sword).

use std::sync::Arc;

use bevy_app::{App, FixedUpdate, Update};
use bevy_ecs::prelude::*;
use mw_actors::equip::{EquipRules, EquipSlot, Item, WeightClass, auto_equip, npc_skills};
use mw_actors::held::{LevelledSeed, inventory_items};
use mw_actors::{CREATURE_KIND, NPC_KIND, leveled_pick};
use bevy_log::{error, warn};
use mw_boot_bevy::hot_reload::LiveRecords;
use mw_combat::feel::{HEAVY_ARMOR, LIGHT_ARMOR, MEDIUM_ARMOR, hit_sounds};
use sf_action::TagId;
use sf_action_bevy::ActionBody;
use sf_audio_bevy::{PlaySound, SoundAt};
use sf_character_bevy::Character;
use sf_combat::feel::FLESH;
use sf_combat::{GuardResult, HitFeelRowDef, HitFeelTable};
use sf_combat_bevy::{CombatData, CombatSystems, Combatant, HitFeelCue, HitLanded, HitMaterial, StruckMaterial};
use sf_fx::{EffectDef, FxPlace, FxRequest, NOTHING, PlayFx};
use sf_records::{RecordDb, RecordId};

/// The armour slots a hit may meet (the shield answers a block instead).
pub const ARMOUR_SLOTS: [EquipSlot; 8] = [
    EquipSlot::Helmet,
    EquipSlot::Cuirass,
    EquipSlot::LeftPauldron,
    EquipSlot::RightPauldron,
    EquipSlot::Greaves,
    EquipSlot::Boots,
    EquipSlot::LeftGauntlet,
    EquipSlot::RightGauntlet,
];

/// One material per [`ARMOUR_SLOTS`] entry of a worn outfit: the armour piece's weight class, or
/// `flesh` (empty, or clothing).
pub fn armour_materials(rules: &EquipRules, worn: &[(EquipSlot, Item<'_>)]) -> Vec<TagId> {
    ARMOUR_SLOTS
        .iter()
        .map(|slot| match worn.iter().find(|(s, _)| s == slot) {
            Some((_, Item::Armor(a))) => match rules.weight_class(a) {
                WeightClass::Light => LIGHT_ARMOR,
                WeightClass::Medium => MEDIUM_ARMOR,
                WeightClass::Heavy => HEAVY_ARMOR,
            },
            _ => FLESH,
        })
        .collect()
}

/// The records the materials read.
#[derive(Resource)]
pub(crate) struct HitFeelRecords {
    pub(crate) db: Arc<RecordDb>,
    rules: EquipRules,
}

/// The hit materials of an `NPC_` record's worn outfit, one per armour slot ([`armour_materials`]); empty
/// without the record (a body without one is flesh all over).
pub fn npc_materials(db: &RecordDb, rules: &EquipRules, id: &RecordId) -> Vec<TagId> {
    with_npc_worn(db, rules, id, |worn| armour_materials(rules, worn)).unwrap_or_default()
}

/// What a body of blood type `n` is made of: 0 (the default) is `flesh`, any other `blood_<n>`, a word of the rows
/// (`base/records/hit_feel.ron`), which alone decide what it looks like. The number is the record's, 0 to 7: `(FLAG >> 10) & 7`,
/// as `OpenMW` reads it (`components/esm3/loadcrea.cpp` 151 @ `47de293`).
pub fn blood_material(n: u8) -> TagId {
    if n == 0 { FLESH } else { TagId::of(&format!("blood_{n}")) }
}

/// The material of a creature, or of the creature a levelled list shows (the pick its avatar is drawn with, [`leveled_pick`]);
/// `None` for anybody else, a list that shows a person too.
fn creature_material(db: &RecordDb, character: &Character) -> Option<TagId> {
    let Character::Record { id, .. } = character else { return None };
    let (kind, id) = leveled_pick(db, id)?;
    (kind == CREATURE_KIND).then(|| db.get::<tes3::esp::Creature>(&id).map(|c| blood_material(c.blood_type)))?
}

/// `f` over the outfit an `NPC_` record wears (`auto_equip` of its inventory, levelled lists by record,
/// as the footsteps read it); `None` without the record. Shared with the poise pool ([`crate::poise`]).
pub fn with_npc_worn<T>(db: &RecordDb, rules: &EquipRules, id: &RecordId, f: impl FnOnce(&[(EquipSlot, Item<'_>)]) -> T) -> Option<T> {
    let npc = db.get::<tes3::esp::Npc>(id)?;
    let beast = db.get::<tes3::esp::Race>(&RecordId::new(&npc.race)).is_some_and(|r| r.data.flags.contains(tes3::esp::RaceFlags::BEAST_RACE));
    let inventory = npc.inventory.iter().map(|(count, item)| (*count, item.as_str()));
    let items = inventory_items(db, id, inventory, LevelledSeed::BY_RECORD);
    let worn = auto_equip(db, rules, items.iter().map(RecordId::as_str), &npc_skills(db, npc), beast);
    Some(f(&worn))
}

/// `f` over what a dressed character wears now: the state equipment wrote over its record, else the record's own
/// outfit ([`with_npc_worn`]); `None` without an `NPC_` record.
pub fn with_worn_now<T>(db: &RecordDb, rules: &EquipRules, character: &Character, f: impl FnOnce(&[(EquipSlot, Item<'_>)]) -> T) -> Option<T> {
    let Character::Record { kind, id, state } = character else { return None };
    if &**kind != NPC_KIND {
        return None;
    }
    let item = |id: &RecordId| {
        let i = Item::find(db, &RecordId::new(id.as_str().split('#').next()?))?;
        Some((*i.slots().first()?, i))
    };
    let in_hand = held_armour(db, state);
    // A shield taken in hand, unless the record's own outfit has one there.
    let with_held = |worn: &[(EquipSlot, Item<'_>)]| {
        let mut all = worn.to_vec();
        for (slot, i) in in_hand.iter().filter_map(item) {
            if all.iter().all(|(s, _)| *s != slot) {
                all.push((slot, i));
            }
        }
        f(&all)
    };
    match &state.worn {
        Some(ids) => Some(with_held(&ids.iter().filter_map(item).collect::<Vec<_>>())),
        None => with_npc_worn(db, rules, id, with_held),
    }
}

/// The armour among what a character was given to hold (a shield; `CharacterState::held`).
pub(crate) fn held_armour(db: &RecordDb, state: &sf_character::CharacterState) -> Vec<RecordId> {
    let held = state.held.iter().flatten().map(|h| &h.item);
    held.filter(|id| matches!(Item::find(db, id), Some(Item::Armor(_)))).cloned().collect()
}

/// Fixed tick, after `CombatSystems::Apply`: what follows a landed hit (its effect, sounds, noise, tint, skill uses). The set
/// runs only in a tick with a new hit or hit cue ([`wake_on_hits`]).
#[derive(SystemSet, Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HitSystems;

/// [`HitSystems`] rests until something landed. The condition reads with cursors of its own in every tick, so its systems,
/// which keep theirs meanwhile, miss nothing. Called from `combat::add`, once the messages are there.
pub(crate) fn wake_on_hits(app: &mut App) {
    app.configure_sets(FixedUpdate, HitSystems.after(CombatSystems::Apply).run_if(on_message::<HitLanded>.or_eager(on_message::<HitFeelCue>)));
}

pub(crate) fn add(app: &mut App, db: Option<Arc<RecordDb>>) {
    app.add_message::<PlaySound>().add_systems(FixedUpdate, play_hit_sounds.in_set(HitSystems).after(CombatSystems::Apply));
    if let Some(db) = db {
        app.add_message::<FxRequest>()
            .insert_resource(HitFeelRecords { rules: EquipRules::from_db(&db), db })
            .add_systems(Update, (dress_materials.after(crate::poise::redress_on_change), load_rows))
            .add_systems(FixedUpdate, show_hits.in_set(HitSystems).after(CombatSystems::Apply));
    }
}

/// The rows into the table, at the start and after a saved file (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
fn load_rows(records: Res<HitFeelRecords>, live: Option<Res<LiveRecords>>, mut data: ResMut<CombatData>) {
    if !records.is_added() && !live.as_ref().is_some_and(DetectChanges::is_changed) {
        return;
    }
    let db = live.as_ref().map_or(&records.db, |l| &l.0);
    let mut table = HitFeelTable::default();
    table.tuning = data.movesets.feel.tuning;
    for (id, row) in db.iter::<HitFeelRowDef>() {
        if let Err(e) = table.add(row) {
            error!("{}: {e}; the row is left out", id.as_str());
        } else if let Some(vfx) = row.feel.vfx.as_deref().filter(|v| *v != NOTHING && db.get::<EffectDef>(&RecordId::new(v)).is_none()) {
            warn!("hit feel {}: no effect {vfx}; the hit shows nothing", id.as_str());
        }
    }
    data.movesets.feel = table;
}

/// Each landed hit's particles (module docs).
#[allow(clippy::needless_pass_by_value)] // system parameters
pub(crate) fn show_hits(
    mut hits: MessageReader<HitLanded>,
    (records, live): (Res<HitFeelRecords>, Option<Res<LiveRecords>>),
    data: Res<CombatData>,
    struck: StruckMaterial,
    (dressed, shown): (crate::npc_fighters::Dressed, Query<&sf_character_bevy::HeldProps>),
    bodies: Query<&ActionBody>,
    mut out: MessageWriter<FxRequest>,
) {
    let db = live.as_ref().map_or(&records.db, |l| &l.0);
    for h in hits.read() {
        let guard = (h.guard != GuardResult::Unguarded)
            .then(|| {
                let (root, character) = dressed.of(h.defender)?;
                crate::defense::weapon_in_hand(db, character, shown.get(root).ok())
            })
            .flatten()
            .map(|w| TagId::of(crate::defense::type_word(w.data.weapon_type)));
        let table = &data.movesets.feel;
        let feel = table.feel(h.feel, h.tier, guard.unwrap_or_else(|| struck.of(h)));
        let Some(effect) = feel.vfx.and_then(|v| table.vfx_name(v)).map(RecordId::new).filter(|id| db.get::<EffectDef>(id).is_some()) else { continue };
        let play = PlayFx::new(effect, FxPlace::World(h.point));
        let along = bodies.get_many([h.attacker, h.defender]).ok().and_then(|[a, d]| {
            let way = a.loco.position.delta_f32(d.loco.position);
            way.with_y(0.0).try_normalize()
        });
        out.write(PlayFx { dir: along.unwrap_or(play.dir), ..play }.into());
    }
}

/// A combatant without materials, or whose outfit changed (BG-308), takes its avatar's: a person's outfit, a creature's
/// blood type, else `flesh` all over.
#[allow(clippy::needless_pass_by_value, clippy::type_complexity)] // system parameters
fn dress_materials(
    mut commands: Commands,
    records: Res<HitFeelRecords>,
    dressed: crate::npc_fighters::Dressed,
    bodies: Query<Entity, (With<Combatant>, Or<(Without<HitMaterial>, Changed<crate::poise::DressedIn>)>)>,
) {
    for body in &bodies {
        let Some((_, character)) = dressed.of(body) else { continue };
        let materials = with_worn_now(&records.db, &records.rules, character, |worn| armour_materials(&records.rules, worn))
            .unwrap_or_else(|| creature_material(&records.db, character).into_iter().collect());
        commands.entity(body).insert(HitMaterial { body: materials, guard: None });
    }
}

/// Each hit cue's sounds, on the struck body.
pub(crate) fn play_hit_sounds(mut cues: MessageReader<HitFeelCue>, mut sounds: MessageWriter<PlaySound>) {
    for cue in cues.read() {
        for s in hit_sounds(cue.material, cue.guard != GuardResult::Unguarded) {
            sounds.write(PlaySound { cue: RecordId::new(s), at: SoundAt::Entity(cue.defender) });
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy_app::App;
    use tes3::esp::{Armor, ArmorData, ArmorType, Clothing};

    use super::*;

    fn rules() -> EquipRules {
        EquipRules {
            unarmored_base1: 0.1,
            unarmored_base2: 0.065,
            base_armor_skill: 30.0,
            light_max_mod: 0.6,
            med_max_mod: 0.9,
            weights: [5.0, 30.0, 10.0, 15.0, 20.0, 5.0, 15.0],
        }
    }

    fn armor(armor_type: ArmorType, weight: f32) -> Armor {
        Armor { data: ArmorData { armor_type, weight, ..Default::default() }, ..Default::default() }
    }

    /// One material per armour slot in `ARMOUR_SLOTS` order: each piece by its weight class
    /// (cuirass base 30: light <= 18, medium <= 27), empty and clothed slots flesh.
    #[test]
    fn armour_materials_by_slot_and_weight_class() {
        let (light, medium, heavy) = (armor(ArmorType::Cuirass, 18.0), armor(ArmorType::Helmet, 4.0), armor(ArmorType::Boots, 25.0));
        let shirt = Clothing::default();
        let worn = [
            (EquipSlot::Boots, Item::Armor(&heavy)),
            (EquipSlot::Cuirass, Item::Armor(&light)),
            (EquipSlot::Helmet, Item::Armor(&medium)),
            (EquipSlot::LeftGauntlet, Item::Clothing(&shirt)),
        ];
        let f = FLESH;
        assert_eq!(armour_materials(&rules(), &worn), [MEDIUM_ARMOR, LIGHT_ARMOR, f, f, f, HEAVY_ARMOR, f, f]);
        assert_eq!(armour_materials(&rules(), &[]), [f; 8]);
    }

    /// A cue plays its sounds on the struck body, in order.
    #[test]
    fn hit_cues_play_their_sounds_on_the_defender() {
        #[derive(Resource, Default)]
        struct Played(Vec<PlaySound>);
        let mut app = App::new();
        app.add_message::<HitFeelCue>()
            .init_resource::<Played>()
            .add_systems(Update, (play_hit_sounds, |mut m: MessageReader<PlaySound>, mut p: ResMut<Played>| p.0.extend(m.read().cloned())).chain());
        app.add_message::<PlaySound>();
        let (a, d) = (app.world_mut().spawn_empty().id(), app.world_mut().spawn_empty().id());
        let cue = |material, guard| HitFeelCue {
            attacker: a,
            defender: d,
            point: sf_coords::WorldPos::ORIGIN,
            tier: sf_combat::Tier::Small,
            guard,
            class: sf_combat::feel::MEDIUM,
            material,
            feel: sf_combat::HitFeel::default(),
        };
        app.world_mut().write_message(cue(HEAVY_ARMOR, GuardResult::Unguarded));
        app.world_mut().write_message(cue(FLESH, GuardResult::Held));
        app.world_mut().write_message(cue(FLESH, GuardResult::Unguarded));
        app.update();
        let played: Vec<_> = app.world().resource::<Played>().0.iter().map(|p| (p.cue.as_str().to_owned(), p.at)).collect();
        let at = SoundAt::Entity(d);
        assert_eq!(played, [("heavy armor hit".to_owned(), at), ("health damage".to_owned(), at), ("health damage".to_owned(), at)]);
    }
}
