//! SH-46 reachability over the real install: the Census and Excise Office (scene `census-lamps-v2`)
//! has lamps for the shadow budget (`LIGH` placements, each spawned with `BudgetedShadow` by
//! `mw_assets::lights::spawn_light`) and world geometry for their static layer: statics,
//! containers, activators and lamp fixtures carry a model and get `LampShadowMobility::Static`
//! from the predicate `NifSpawner` applies at spawn (`exterior::lamp_shadow_mobility`,
//! local-shadows §3.1); its items take theirs from their physics pivot (`item_lamp_mobility`).
//! The scene runs the streamed game path (no `--single-cell`: that opens the old viewer,
//! `mw_viewers_bevy::view`, which marks nothing; SH-46 FAIL 2026-11-30).
//! Ignored: needs a Morrowind install (skips with a line when it is missing).

use std::collections::BTreeMap;

use sf_sky_bevy::lamp_cache::LampShadowMobility;
use sf_world::PlacementClass;

use crate::exterior::lamp_shadow_mobility;

const CELL: &str = "Seyda Neen, Census and Excise Office";

#[test]
#[ignore = "needs a Morrowind install; proves SH-46 is reachable: census lamps and static casters"]
fn census_office_has_lamps_and_static_casters() {
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let cell = mw_world::find_cell(db, CELL).expect("census cell");

    let mut classes: BTreeMap<String, u32> = BTreeMap::new();
    let (mut lamps, mut statics, mut items) = (0u32, 0u32, 0u32);
    for (&(_, index), reference) in &cell.references {
        let Some(p) = mw_world::source::placement(db, "Morrowind.esm", index, reference) else { continue };
        *classes.entry(format!("{:?}", p.class)).or_default() += 1;
        // Physics items (the game runs with physics) take their mark from their pivot.
        let item = p.class == PlacementClass::Dynamic;
        let mark = lamp_shadow_mobility(p.class, item);
        lamps += u32::from(p.class == PlacementClass::Light);
        match p.class {
            PlacementClass::Door | PlacementClass::Actor | PlacementClass::Marker | PlacementClass::Dynamic => {
                assert_eq!(mark, None, "{} ({:?}) is left to its mover", reference.id, p.class);
                items += u32::from(item);
            }
            _ if p.model.is_some() => {
                assert_eq!(mark, Some(LampShadowMobility::Static), "{} ({:?})", reference.id, p.class);
                statics += 1;
            }
            _ => {}
        }
    }
    eprintln!("{CELL}: {lamps} lamps, {statics} static casters, {items} items, classes {classes:?}");
    assert!(items > 0, "no item in {CELL}");
    assert!(lamps > 0, "no lamp in {CELL}");
    assert!(statics >= 10, "too few static casters in {CELL}: {statics}");
}

/// Spawns two mesh parts straight under `cx.parent`, as the framework's cooked `StaticSpawner` does.
struct TwoParts;

impl sf_world_bevy::PlacementSpawner for TwoParts {
    fn spawn(&self, world: &mut bevy::prelude::World, cx: &sf_world_bevy::SpawnCx<'_>, _: &sf_world::IndexedPlacement) -> u32 {
        for _ in 0..2 {
            world.spawn((bevy::prelude::Transform::IDENTITY, bevy::prelude::ChildOf(cx.parent)));
        }
        2
    }
}

fn placement(class: PlacementClass) -> sf_world::IndexedPlacement {
    let placement = sf_world::Placement {
        id: sf_world::PlacementId(7),
        base: sf_world::RecordRef::new("thing", "p"),
        model: None,
        transform: sf_coords::WorldTransform::from_pos(sf_coords::WorldPos::ORIGIN),
        class,
        flags: sf_world::PlacementFlags::empty(),
    };
    sf_world::IndexedPlacement { placement, radius: 1.0 }
}

/// Spawns `class` through the lamp mark wrapper under `parent`; returns the parent's children.
fn spawn_marked(world: &mut bevy::prelude::World, parent: bevy::prelude::Entity, class: PlacementClass) -> Vec<bevy::prelude::Entity> {
    use sf_world_bevy::PlacementSpawner;
    let lod = sf_world_bevy::StreamingConfig::default().lod;
    let layers = bevy::camera::visibility::RenderLayers::default();
    let worldspace = sf_world::WorldspaceId::new("test");
    let cx = sf_world_bevy::SpawnCx {
        worldspace: &worldspace,
        cell: bevy::math::IVec3::ZERO,
        level: sf_world::Level::Near,
        parent,
        layers: &layers,
        local: bevy::prelude::Transform::IDENTITY,
        model: None,
        max_distance: 200.0,
        end_band: 0.0,
        end: sf_world_bevy::EndInputs::fixed(200.0, 0.0),
        lod: &lod,
    };
    let spawner = crate::exterior::LampMarkSpawner(std::sync::Arc::new(TwoParts));
    assert_eq!(spawner.spawn(world, &cx, &placement(class)), 2);
    world.get::<bevy::prelude::Children>(parent).map(|c| c.to_vec()).unwrap_or_default()
}

/// SH-46 second cause (2026-11-30): cooked parts spawn straight under the load step's batch, shared by
/// many placements, and were never marked. The wrapper marks a placement's own new parts only.
#[test]
fn cooked_parts_are_marked_by_class_and_the_shared_batch_is_not() {
    let mut world = bevy::prelude::World::new();
    let batch = world.spawn(bevy::prelude::Transform::IDENTITY).id();
    let mark = |world: &bevy::prelude::World, e| world.get::<LampShadowMobility>(e).copied();

    let door = spawn_marked(&mut world, batch, PlacementClass::Door);
    assert!(door.iter().all(|e| mark(&world, *e).is_none()), "a door swings: left to its mover");
    let container = spawn_marked(&mut world, batch, mw_world::source::CONTAINER);
    assert_eq!(container.len(), 4);
    assert!(container[..2].iter().all(|e| mark(&world, *e).is_none()), "the door's parts stay unmarked");
    assert!(container[2..].iter().all(|e| mark(&world, *e) == Some(LampShadowMobility::Static)), "a container is world geometry");
    let fixture = spawn_marked(&mut world, batch, PlacementClass::Light);
    assert!(fixture[4..].iter().all(|e| mark(&world, *e) == Some(LampShadowMobility::Static)), "a lamp fixture is world geometry");
    assert!(mark(&world, batch).is_none(), "the shared batch carries no mark");

    // An item spawns under its physics pivot, which carries the mark (`item_lamp_mobility`).
    let pivot = world.spawn(bevy::prelude::Transform::IDENTITY).id();
    world.entity_mut(pivot).insert(sf_physics_bevy::ItemPivot { worldspace: sf_world::WorldspaceId::new("test"), id: sf_world::PlacementId(7), origin: sf_coords::WorldPos::ORIGIN });
    let item = spawn_marked(&mut world, pivot, PlacementClass::Dynamic);
    assert!(item.iter().all(|e| mark(&world, *e).is_none()), "an item's parts follow the pivot");
}
