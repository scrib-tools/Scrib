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

    // So does what a use moves (a lever: `motions` of its record).
    let rest = bevy::prelude::Transform::IDENTITY;
    let pivot = world.spawn((rest, sf_interaction_bevy::MotionPivot { id: sf_world::PlacementId(8), rest, scale: rest.scale })).id();
    let lever = spawn_marked(&mut world, pivot, mw_world::source::ACTIVATOR);
    assert!(lever.iter().all(|e| mark(&world, *e).is_none()), "a lever's parts move with their pivot");
}


/// The v2 real-world A/B scenes (SH-49 street, SH-50 tavern, SH-51 cave), each Tab
/// `shadow.lamp.v2`: the place has lit lamps within reach of the scene's camera, world statics for
/// their static layer, and (street, tavern) NPCs; the street's NPCs carry a torch at the scene's
/// hour (`mw_actors::held`: dark from 19:00, an actor holds a carried `LIGH`).
#[test]
#[ignore = "needs a Morrowind install; proves SH-49..51 are reachable: lamps, statics, NPCs, torches near each camera"]
fn v2_real_world_scenes_have_lamps_npcs_and_statics_near_their_cameras() {
    use sf_records::RecordId;
    let Ok((install, _)) = mw_install::MorrowindInstall::detect(None) else {
        eprintln!("no Morrowind install detected; skipping");
        return;
    };
    let vfs = mw_vfs::mount_install(&install, sf_vfs::Vfs::builder()).unwrap().vfs;
    let content = mw_records::load(&vfs, &install.game_files()).unwrap();
    let db = &content.db;
    let registry = mw_base::GAME.text("scenes.ron");
    let scene = |name: &str| {
        let start = registry.find(&format!("name: \"{name}\"")).unwrap_or_else(|| panic!("scene {name}"));
        let entry = &registry[start..start + registry[start..].find("
        ),").expect("entry end")];
        for needle in ["set: \"shadow.lamp.v2\"", "\"--weather\", \"clear\""] {
            assert!(entry.contains(needle), "{name} lacks {needle}");
        }
        let camera = entry.split("camera: \"").nth(1).and_then(|c| c.split('"').next()).expect("a camera");
        let eye: Vec<f32> = camera.split(',').take(3).map(|v| v.trim_start_matches('+').parse().expect("number")).collect();
        (entry.to_owned(), bevy::math::Vec3::new(eye[0], eye[1], eye[2]))
    };
    // (lamps within `reach` of the eye, horizontally; NPCs; NPCs with a carried light; statics)
    let census = |cells: &[&tes3::esp::Cell], eye: bevy::math::Vec3, reach: f32| {
        let (mut lamps, mut npcs, mut torches, mut statics) = (0u32, 0u32, 0u32, 0u32);
        for cell in cells {
            for reference in cell.references.values() {
                let at = bevy::math::Vec3::from_array(mw_world::reference_transform(reference).translation);
                let near = (at - eye).with_y(0.0).length() < reach;
                match mw_world::resolve_base(db, &reference.id) {
                    Some((mw_world::BaseKind::Light, _, Some(_))) => lamps += u32::from(near),
                    Some((mw_world::BaseKind::Actor, ..)) => {
                        if let Some(npc) = db.get::<tes3::esp::Npc>(&RecordId::new(&reference.id)) {
                            npcs += 1;
                            let items: Vec<&str> = npc.inventory.iter().map(|(_, id)| id.as_str()).collect();
                            torches += u32::from(mw_actors::held::carried_light(db, &items).is_some());
                        }
                    }
                    Some((mw_world::BaseKind::Static | mw_world::BaseKind::Container | mw_world::BaseKind::Activator, Some(_), _)) => {
                        statics += u32::from(near);
                    }
                    _ => {}
                }
            }
        }
        (lamps, npcs, torches, statics)
    };

    // SH-49: Balmora's street at 22:00, its cells around the camera.
    let (entry, eye) = scene("lamps-v2-street");
    assert!(entry.contains("hour: 22.0") && mw_actors::held::exterior_dark(22.0, mw_actors::held::DayCycle::default()), "night: walkers hold torches");
    #[allow(clippy::cast_possible_truncation)]
    let cell_m = mw_world::convert::meters(mw_world::convert::CELL_UNITS as f32);
    #[allow(clippy::cast_possible_truncation)]
    let (gx, gy) = ((eye.x / cell_m).floor() as i32, (-eye.z / cell_m).floor() as i32);
    let cells: Vec<&tes3::esp::Cell> = (gx - 1..=gx + 1)
        .flat_map(|x| (gy - 1..=gy + 1).map(move |y| (x, y)))
        .filter_map(|(x, y)| mw_world::find_cell(db, &format!("{x},{y}")))
        .collect();
    let street = census(&cells, eye, 30.0);
    eprintln!("street (cells around {gx},{gy}): lamps within 30 m {}, NPCs {}, with a torch {}, statics within 30 m {}", street.0, street.1, street.2, street.3);
    assert!(street.0 >= 4 && street.2 >= 2 && street.3 >= 20, "street lamps, torch-bearers, statics: {street:?}");

    // SH-50: the Eight Plates tavern; SH-51: the Addamasartus cave.
    for (name, cell, lamps, npcs) in [("lamps-v2-tavern", "Balmora, Eight Plates", 5, 3), ("lamps-v2-cave", "Addamasartus", 3, 0)] {
        let (entry, eye) = scene(name);
        assert!(entry.contains(&format!("cell: \"{cell}\"")), "{name} opens {cell}");
        let c = mw_world::find_cell(db, cell).unwrap_or_else(|| panic!("{cell}"));
        let got = census(&[c], eye, 20.0);
        eprintln!("{cell}: lamps within 20 m {}, NPCs {}, statics within 20 m {}", got.0, got.1, got.3);
        assert!(got.0 >= lamps && got.1 >= npcs && got.3 >= 10, "{cell}: {got:?}");
    }
}
