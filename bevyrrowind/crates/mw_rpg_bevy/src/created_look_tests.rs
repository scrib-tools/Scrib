//! Things made in play from the maker to the hand, the body and the fight, over made-up records and models that are only
//! names: the ordinary equip request, the player's hands and outfit, `mw_actors_bevy`'s held items, the armed body. Nothing
//! in between is set by hand. Not here: the meshes of the outfit and the props (they need a bake); the recipe they are built from is.

use std::sync::Arc;

use bevy_asset::Assets;
use bevy_ecs::prelude::*;
use mw_actors_bevy::actors::MwCharacters;
use mw_combat::modern::CombatStats;
use mw_game_core::player::PlayerBody;
use mw_player_bevy::PLAYER_CHARACTER;
use mw_player_bevy::combat::{ModernRules, Wielded};
use mw_player_bevy::defense::WornArmour;
use sf_character::{CharacterRecipe, CharacterSource, CharacterState, HeldItem, View, resolve_recipe};
use sf_character_bevy::{Character, CharacterContent};
use sf_records::{RecordDb, RecordId};
use sf_rpg::{Attrs, PlayerId};
use sf_save_bevy::sections::RecordOverlay;
use sf_tunables_bevy::{SetBy, SetTunable};
use tes3::esp::{Armor, ArmorData, ArmorType, BipedObject, BipedObjectType, Bodypart, BodypartData, BodypartId, BodypartType, Weapon, WeaponData, WeaponType};

use crate::created::{CreatedRecords, get_or_create, replace};
use crate::dialogue::Rpg;
use crate::item_use::UseItemRequest;
use crate::shot_tests::Rig;

fn blade(mesh: &str, chop_max: u8) -> Weapon {
    let data = WeaponData { weapon_type: WeaponType::LongBladeOneHand, chop_min: 3, chop_max, weight: 6.0, health: 50, ..WeaponData::default() };
    Weapon { name: "Zorp blade".into(), mesh: mesh.into(), data, ..Weapon::default() }
}

fn armour(armor_type: ArmorType, slot: BipedObjectType, part: &str, armor_rating: u32) -> Armor {
    let on = BipedObject { biped_object_type: slot, male_bodypart: part.into(), female_bodypart: String::new() };
    let data = ArmorData { armor_type, armor_rating, weight: 9.0, health: 50, ..ArmorData::default() };
    Armor { name: "Zorp armour".into(), mesh: "z\\ground.nif".into(), biped_objects: vec![on], data, ..Armor::default() }
}

fn shield() -> Armor {
    armour(ArmorType::Shield, BipedObjectType::Shield, "zorp_shield_part", 12)
}

fn plate(part: &str) -> Armor {
    armour(ArmorType::Cuirass, BipedObjectType::Chest, part, 40)
}

/// The player with an empty hand on a flat yard, everything that dresses and arms them running. The content has the body
/// parts, and the same three things under its own ids (`zorp_*`).
struct Yard {
    rig: Rig,
    content: Arc<MwCharacters>,
    avatar: Entity,
    _store: tempfile::TempDir,
}

impl Yard {
    fn new() -> Self {
        let store = tempfile::tempdir().unwrap();
        let mut kept = None;
        let mut rig = Rig::with(false, "blunt_twig", |app, base| {
            let mut db = RecordDb::over(base.clone());
            let src = db.add_source("zorp", &[]);
            for (id, part) in [("zorp_shield_part", BodypartId::Hand), ("zorp_plate_part", BodypartId::Chest), ("zorp_rags_part", BodypartId::Chest)] {
                let data = BodypartData { part, bodypart_type: BodypartType::Armor, ..BodypartData::default() };
                db.define(src, RecordId::new(id), Bodypart { id: id.into(), mesh: format!("z\\{id}.nif"), data, ..Bodypart::default() }).unwrap();
            }
            db.define(src, RecordId::new("zorp_blade"), Weapon { id: "zorp_blade".into(), ..blade("z\\blade.nif", 21) }).unwrap();
            db.define(src, RecordId::new("zorp_shield"), Armor { id: "zorp_shield".into(), ..shield() }).unwrap();
            db.define(src, RecordId::new("zorp_plate"), Armor { id: "zorp_plate".into(), ..plate("zorp_plate_part") }).unwrap();
            let db = Arc::new(db);
            let files = ["blade", "club", "zorp_shield_part"].iter().fold(sf_vfs::MemSource::new("models"), |m, f| m.with(&format!("meshes/z/{f}.nif"), "not a model"));
            let vfs = Arc::new(sf_vfs::Vfs::builder().mount(files).build());
            let bake = sf_bake::Store::open(store.path()).unwrap();
            let content = Arc::new(MwCharacters::new(db.clone(), vfs, bake, sf_bake::Manifest::default(), mw_physics::ClothMode::default()));
            crate::stats::add(app, Some(db.clone()));
            crate::inventory::add(app, Some(db.clone()));
            let mut rpg = Rpg::new(db.clone()).unwrap();
            rpg.state.pc = app.world().resource::<Rpg>().state.pc.clone();
            app.insert_resource(rpg).init_resource::<Assets<bevy_pbr::StandardMaterial>>();
            mw_player_bevy::poise::add(app, Some(db.clone()));
            mw_player_bevy::defense::systems(app, mw_player_bevy::defense::DefenseRecords::new(db.clone(), mw_actors::equip::EquipRules::from_db(&db), 1.0));
            mw_actors_bevy::held::add(app, content.clone());
            kept = Some(content);
        });
        let world = rig.app.world_mut();
        let avatar = world.query_filtered::<Entity, With<Character>>().single(world).unwrap();
        world.entity_mut(avatar).insert(mw_game_core::player::PlayerAvatar);
        let damage = SetTunable::new(mw_combat::modern::WEAPON_DAMAGE.name(), "true", SetBy::Console);
        world.write_message(damage);
        rig.ticks(3);
        Self { rig, content: kept.unwrap(), avatar, _store: store }
    }

    /// The three things made in play: blade, shield, plate.
    fn make(&mut self) -> [RecordId; 3] {
        let world = self.rig.app.world_mut();
        [
            get_or_create(world, "WEAP", "weapon", &blade("z\\blade.nif", 21)).unwrap(),
            get_or_create(world, "ARMO", "shield", &shield()).unwrap(),
            get_or_create(world, "ARMO", "armor", &plate("zorp_plate_part")).unwrap(),
        ]
    }

    /// Into the bag, then equipped from it as the inventory screen asks.
    fn equip(&mut self, items: &[RecordId]) {
        for item in items {
            let stack = self.rig.app.world_mut().resource_mut::<Rpg>().state.pc.loadout.add(item.clone(), 1, Attrs::new()).unwrap();
            self.rig.app.world_mut().write_message(UseItemRequest { player: PlayerId::HOST, stack, slot: None });
        }
        self.rig.ticks(5);
    }

    fn state(&self) -> &CharacterState {
        let Some(Character::Record { state, .. }) = self.rig.app.world().get::<Character>(self.avatar) else { panic!("a record character") };
        state
    }

    fn held(&self) -> &[HeldItem] {
        self.state().held.as_deref().unwrap_or_default()
    }

    /// What the body is built from: the parts that came with something worn, and with what.
    fn dressed(&self) -> Vec<(String, String)> {
        let actors = self.content.actors();
        let recipe: CharacterRecipe = actors.recipe("NPC_", &RecordId::new("player"), self.state()).unwrap();
        let outfit = resolve_recipe(self.content.parts(), actors.slots(), &recipe, View::ThirdPerson).unwrap();
        let owned = outfit.parts.iter().zip(&outfit.owners).filter_map(|((_, part), owner)| Some((part, &recipe.worn[(*owner)?])));
        owned.map(|(part, item)| (part.as_str().to_owned(), item.as_str().to_owned())).collect()
    }

    fn wielded(&mut self) -> Option<RecordId> {
        let world = self.rig.app.world_mut();
        world.query_filtered::<&Wielded, With<PlayerBody>>().single(world).unwrap().weapon.clone()
    }

    fn fight(&self) -> CombatStats {
        self.rig.app.world().resource::<ModernRules>().0.stats[&PLAYER_CHARACTER].clone()
    }

    /// The armour ratings on the body.
    fn ratings(&mut self) -> Vec<f32> {
        let world = self.rig.app.world_mut();
        let mut all: Vec<f32> = world.query_filtered::<&WornArmour, With<PlayerBody>>().single(world).unwrap().0.iter().map(|p| p.rating).collect();
        all.sort_by(f32::total_cmp);
        all
    }

    /// `items` (blade, shield, plate) are in the hands, on the body and in the fight under their own ids.
    fn assert_equipped(&mut self, items: &[RecordId; 3]) {
        let [blade, shield, plate] = items;
        let held: Vec<(&RecordId, &str)> = self.held().iter().map(|h| (&h.item, h.model.as_str())).collect();
        assert_eq!(held, [(blade, "meshes/z/blade.nif"), (shield, "meshes/z/zorp_shield_part.nif")]);
        assert_eq!(self.state().worn.as_deref(), Some(std::slice::from_ref(plate)));
        assert_eq!(self.dressed(), [("zorp_plate_part#chest".to_owned(), format!("{plate}#m"))]);
        assert_eq!(self.wielded().as_ref(), Some(blade));
        assert_eq!(self.fight().attack.expect("armed").weapon.ranges[0], (3.0, 21.0));
        assert_eq!(self.ratings(), [12.0, 40.0]);
    }
}

/// A save file's worth of `overlay`: written and read back.
fn saved(overlay: &RecordOverlay) -> RecordOverlay {
    postcard::from_bytes(&postcard::to_allocvec(overlay).unwrap()).unwrap()
}

/// The content's own three.
const OWN: [&str; 3] = ["zorp_blade", "zorp_shield", "zorp_plate"];

#[test]
fn the_contents_own_things_are_held_worn_and_fought_with() {
    let mut yard = Yard::new();
    let own = OWN.map(RecordId::new);
    yard.equip(&own);
    yard.assert_equipped(&own);
}

#[test]
fn things_made_in_play_are_held_worn_and_fought_with_as_content_is_and_after_a_load_too() {
    let mut yard = Yard::new();
    let bare = yard.fight();
    assert!(yard.held().is_empty() && yard.wielded().is_none() && bare.attack.is_none(), "{:?} {bare:?}", yard.held());
    let made = yard.make();
    yard.equip(&made);
    yard.assert_equipped(&made);
    let fight = yard.fight();
    assert!(fight.defend.as_ref().unwrap().armor_rating > bare.defend.unwrap().armor_rating, "{fight:?}");

    // The content's own three: the same numbers.
    let mut twin = Yard::new();
    twin.equip(&OWN.map(RecordId::new));
    assert_eq!(twin.fight(), fight);

    // A new session loads the save: its records first, then the character.
    let world = yard.rig.app.world();
    let (records, pc) = (saved(world.resource::<CreatedRecords>().overlay()), world.resource::<Rpg>().state.pc.clone());
    let mut later = Yard::new();
    replace(later.rig.app.world_mut(), records);
    later.rig.app.world_mut().resource_mut::<Rpg>().state.pc = pc;
    later.rig.ticks(5);
    later.assert_equipped(&made);
    assert_eq!(later.fight(), fight);
}

/// A load over the running game, in which the same ids are other things: hand, body and fight follow; a load without them
/// leaves nothing. An avatar that wears and holds only the content's is not touched by a new record.
#[test]
fn ids_that_are_other_things_after_a_load_change_what_is_seen() {
    let mut yard = Yard::new();
    let made = yard.make();
    yard.equip(&made);
    let mut other = Yard::new();
    let world = other.rig.app.world_mut();
    get_or_create(world, "WEAP", "weapon", &blade("z\\club.nif", 7)).unwrap();
    get_or_create(world, "ARMO", "shield", &shield()).unwrap();
    get_or_create(world, "ARMO", "armor", &plate("zorp_rags_part")).unwrap();
    let records = saved(world.resource::<CreatedRecords>().overlay());
    replace(yard.rig.app.world_mut(), records);
    yard.rig.ticks(5);
    assert_eq!((&yard.held()[0].item, yard.held()[0].model.as_str()), (&made[0], "meshes/z/club.nif"));
    assert_eq!(yard.dressed(), [("zorp_rags_part#chest".to_owned(), format!("{}#m", made[2]))]);
    assert_eq!(yard.fight().attack.unwrap().weapon.ranges[0], (3.0, 7.0));
    replace(yard.rig.app.world_mut(), RecordOverlay::default());
    yard.rig.ticks(5);
    assert!(yard.held().is_empty() && yard.dressed().is_empty() && yard.wielded().is_none());

    other.equip(&OWN.map(RecordId::new));
    let written = |y: &Yard| y.rig.app.world().entity(y.avatar).get_change_ticks::<Character>().unwrap().changed;
    let before = written(&other);
    get_or_create(other.rig.app.world_mut(), "WEAP", "weapon", &blade("z\\blade.nif", 9)).unwrap();
    other.rig.ticks(5);
    assert_eq!(written(&other), before);
}
