//! What an item's body is made of (records `mw.item.surface`, [`mw_world::item_surfaces`]), for the sounds it makes when it hits
//! something (`audio.md` "Impacts"). A record of the item itself comes first, then its class with the finer word
//! (`weapon.longblade`, `armor.heavy`), then the class alone; without one it is the default surface. The words are those of the
//! inventory's `ui.feel` records (`mw_rpg_bevy::inventory_ui::carry_info`).
//!
//! [`load`] looks every item up once, since only the app can give a surface name its id ([`Surfaces`]) while the bodies are
//! made behind a shared reference. Loaded again (a dev build's saved records), it counts for bodies made from then on.

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use bevy_ecs::prelude::*;
use bevy_log::info;
use mw_actors::equip::EquipRules;
use mw_actors::held;
use mw_world::item_surfaces::ItemSurface;
use sf_controller::SurfaceId;
use sf_controller_bevy::Surfaces;
use sf_records::{RecordDb, RecordId};
use tes3::esp::{
    Alchemy, Apparatus, Armor, Book, Clothing, Ingredient, Light, Lockpick, MiscItem, Probe, RepairItem, Weapon,
};

/// The surface of every item that has one, shared with the physics' item rules.
#[derive(Resource, Clone, Debug, Default)]
pub struct ItemSurfaces(Arc<RwLock<HashMap<RecordId, SurfaceId>>>);

impl ItemSurfaces {
    /// The surface of `item`.
    #[must_use]
    pub fn of(&self, item: &RecordId) -> SurfaceId {
        self.0.read().unwrap_or_else(PoisonError::into_inner).get(item).copied().unwrap_or(SurfaceId::DEFAULT)
    }
}

/// Fills the app's [`ItemSurfaces`] from the records of `db`.
pub fn load(world: &mut World, db: &RecordDb) {
    let mut names = world.get_resource_or_init::<Surfaces>();
    let found = surfaces(db, |name| names.0.id(name));
    info!("physics: {} items have a surface of their own", found.len());
    let table = world.get_resource_or_init::<ItemSurfaces>();
    *table.0.write().unwrap_or_else(PoisonError::into_inner) = found;
}

fn surfaces(db: &RecordDb, mut id: impl FnMut(&str) -> SurfaceId) -> HashMap<RecordId, SurfaceId> {
    let rules = EquipRules::from_db(db);
    let mut found = HashMap::new();
    let mut add = |item: &RecordId, class: &str, finer: Option<String>| {
        let finer = finer.map(|f| RecordId::new(&format!("{class}.{f}")));
        let record = [Some(item.clone()), finer, Some(RecordId::new(class))].into_iter().flatten().find_map(|r| db.get::<ItemSurface>(&r));
        if let Some(record) = record {
            found.insert(item.clone(), id(&record.surface));
        }
    };
    for (item, w) in db.iter::<Weapon>() {
        add(item, "weapon", Some(format!("{:?}", held::weapon_skill(w.data.weapon_type))));
    }
    for (item, a) in db.iter::<Armor>() {
        add(item, "armor", Some(format!("{:?}", rules.weight_class(a))));
    }
    macro_rules! plain {
        ($($ty:ty => $class:literal),* $(,)?) => {$(
            for (item, _) in db.iter::<$ty>() {
                add(item, $class, None);
            }
        )*};
    }
    plain!(
        Clothing => "clothing", Alchemy => "potion", Ingredient => "ingredient", Book => "book", MiscItem => "misc",
        Apparatus => "apparatus", Lockpick => "lockpick", Probe => "probe", RepairItem => "repair", Light => "light",
    );
    found
}

#[cfg(test)]
mod tests {
    use mw_world::item_surfaces::register_kinds;
    use sf_coords::WorldTransform;
    use sf_records::RecordFormat;
    use sf_world::{Placement, PlacementClass, PlacementFlags, PlacementId, RecordRef, WorldspaceId};
    use tes3::esp::{ArmorType, WeaponType};

    use super::*;

    fn game(text: &str) -> RecordDb {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        let outcome = sf_records::apply_record_file(&mut db, src, text, RecordFormat::Ron).unwrap();
        assert!(outcome.errors.is_empty(), "{:?}", outcome.errors);
        for (item, weapon_type) in [("a sword", WeaponType::LongBladeTwoClose), ("a bow", WeaponType::MarksmanBow), ("an oar", WeaponType::BluntTwoWide)] {
            let mut w = Weapon::default();
            w.data.weapon_type = weapon_type;
            db.define(src, RecordId::new(item), w).unwrap();
        }
        let mut plate = Armor::default();
        (plate.data.armor_type, plate.data.weight) = (ArmorType::Cuirass, 1000.0);
        db.define(src, RecordId::new("a plate"), plate).unwrap();
        db.define(src, RecordId::new("a flask"), Alchemy::default()).unwrap();
        db.define(src, RecordId::new("a spoon"), MiscItem::default()).unwrap();
        db
    }

    fn surfaces_of(db: &RecordDb, items: &[&str]) -> Vec<String> {
        let mut world = World::new();
        load(&mut world, db);
        let of = |item: &&str| world.resource::<ItemSurfaces>().of(&RecordId::new(item));
        items.iter().map(|i| world.resource::<Surfaces>().0.name(of(i)).to_owned()).collect()
    }

    #[test]
    fn an_items_class_names_its_surface() {
        let db = game(
            r#"[
                define(kind: "mw.item.surface", id: "weapon", value: (surface: "goo")),
                define(kind: "mw.item.surface", id: "weapon.LongBlade", value: (surface: "tin")),
                define(kind: "mw.item.surface", id: "an oar", value: (surface: "felt")),
                define(kind: "mw.item.surface", id: "armor.heavy", value: (surface: "gong")),
                define(kind: "mw.item.surface", id: "potion", value: (surface: "tin")),
            ]"#,
        );
        let items = ["a sword", "a bow", "an oar", "a plate", "a flask", "a spoon", "nothing"];
        assert_eq!(surfaces_of(&db, &items), ["tin", "goo", "felt", "gong", "tin", "default", "default"]);
    }

    /// The physics the game adds asks this table for the body of an item.
    #[test]
    fn the_games_item_bodies_have_their_surface() {
        let db = game(r#"[define(kind: "mw.item.surface", id: "potion", value: (surface: "tin"))]"#);
        let dir = std::env::temp_dir().join(format!("scrib-item-surfaces-{}", std::process::id()));
        let mut app = bevy_app::App::new();
        let store = sf_bake::Store::open(&dir).unwrap();
        crate::physics::add(&mut app, store, sf_bake::Manifest::default(), false, Some(Arc::new(db)));
        let flask = Placement {
            id: PlacementId(1),
            base: RecordRef::new("ALCH", RecordId::new("a flask")),
            model: None,
            transform: WorldTransform::IDENTITY,
            class: PlacementClass::Dynamic,
            flags: PlacementFlags::default(),
        };
        let id = app.world().resource::<sf_physics_bevy::PhysicsBodySource>().items.surface(&WorldspaceId::new("room"), &flask);
        assert_eq!(app.world().resource::<Surfaces>().0.name(id), "tin");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Every record of the game's own file is one [`surfaces`] asks for: a misspelt class would only be silent.
    #[test]
    fn the_games_classes_are_met() {
        let db = game(&mw_base::GAME.text("records/item_surfaces.ron"));
        assert_eq!(surfaces_of(&db, &["a sword", "a bow", "an oar", "a plate", "a flask", "a spoon"]), ["long_blade", "bow", "blunt", "heavy_armor", "flask", "default"]);
        let classes = [
            "weapon.shortblade", "weapon.longblade", "weapon.bluntweapon", "weapon.axe", "weapon.spear", "weapon.marksman", "armor.light",
            "armor.medium", "armor.heavy", "weapon", "armor", "clothing", "potion", "ingredient", "book", "misc", "apparatus", "lockpick",
            "probe", "repair", "light",
        ];
        for (id, _) in db.iter::<ItemSurface>() {
            assert!(classes.contains(&id.as_str()), "{id}: no class of items");
        }
    }
}
