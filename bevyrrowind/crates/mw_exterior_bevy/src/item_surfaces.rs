//! Live reload of what items are made of (`mw.item.surface`, [`mw_walkers_bevy::item_surfaces`]): when a dev build's records
//! reload, the table is made again from [`LiveRecords`]. It counts for the items that come into the world from then on.

use bevy::prelude::*;
use mw_boot_bevy::hot_reload::LiveRecords;

/// Adds the reload, with the physics.
pub fn add(app: &mut App) {
    app.add_systems(Update, reload.run_if(resource_exists_and_changed::<LiveRecords>));
}

fn reload(world: &mut World) {
    let db = world.resource::<LiveRecords>().0.clone();
    mw_walkers_bevy::item_surfaces::load(world, &db);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use mw_walkers_bevy::item_surfaces::ItemSurfaces;
    use sf_controller_bevy::Surfaces;
    use sf_records::{RecordDb, RecordId};

    use super::*;

    fn records(surface: &str) -> Arc<RecordDb> {
        let mut db = RecordDb::new();
        mw_records::register_kinds(&mut db).unwrap();
        mw_world::item_surfaces::register_kinds(&mut db).unwrap();
        let src = db.add_source("test", &[]);
        db.define(src, RecordId::new("quux"), tes3::esp::Book::default()).unwrap();
        db.define(src, RecordId::new("book"), mw_world::item_surfaces::ItemSurface { surface: surface.into() }).unwrap();
        Arc::new(db)
    }

    #[test]
    fn a_saved_item_surface_counts_for_the_next_item() {
        let mut app = App::new();
        mw_walkers_bevy::item_surfaces::load(app.world_mut(), &records("goo"));
        add(&mut app);
        // As the physics' item rules hold it: made once, before any reload.
        let held = app.world().resource::<ItemSurfaces>().clone();
        let name = |app: &App| app.world().resource::<Surfaces>().0.name(held.of(&RecordId::new("quux"))).to_owned();
        app.update();
        assert_eq!(name(&app), "goo");
        app.insert_resource(LiveRecords(records("felt")));
        app.update();
        assert_eq!(name(&app), "felt");
    }
}
