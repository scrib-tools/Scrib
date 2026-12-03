//! IN9 NPC held props (`npc_hold.rs` module docs): a walker asked to hold a redware cup gets a carrier, grabs
//! the cup's body, links it with its class and gates and runs its carry use (the cup in its hand); `LetGo`
//! puts it down and the link goes; an item with no carry use is let go at once (an NPC holds for a use).

use std::time::Duration;

use bevy_app::{App, Update};
use bevy_ecs::prelude::*;
use bevy_math::{Quat, Vec3};
use bevy_time::{TimePlugin, TimeUpdateStrategy};
use bevy_transform::components::Transform;
use sf_coords::{WorldPos, WorldTransform};
use sf_interaction_bevy::sf_interaction::data::{Vocabulary, register_kinds};
use sf_interaction_bevy::sf_interaction::Frame;
use sf_interaction_bevy::{
    ActiveUse, HeldProp, HolderBones, InteractionPlugin, ObjectUseSystems, PropPlacement, UseProp, rebuild_interaction_data,
    rebuild_object_use_data,
};
use sf_physics_bevy::sf_physics::{BodyDesc, BodyKind, Layer, ShapeRef};
use sf_physics_bevy::{Holder, ItemBase, ItemPivot, Physics, PhysicsPlugin, PhysicsStreaming};
use sf_records::{RecordDb, RecordFormat, RecordId, apply_record_file};
use sf_tunables_bevy::TunablesPlugin;
use sf_world::{PlacementId, RecordRef, WorldspaceId};
use sf_world_bevy::ActiveWorldspace;
use sf_world_bevy::big_space::prelude::CellCoord;

use crate::npc_hold::{HoldProp, LetGo};
use crate::walkers::test_harness::spawn_wanderer;

const OBJECT_USE: &str = include_str!("../../mw_mods/data/records/object_use.ron");

/// The hand frame's bones at a fixed pose (the host samples them from the drawn skeleton in the game).
fn bones(mut q: Query<&mut HolderBones>) {
    for mut b in &mut q {
        for name in ["Bip01 R Hand", "Bip01 L Hand", "Bip01 Head", "Bip01 Spine2"] {
            b.0.insert(name.into(), Frame { translation: Vec3::new(0.3, 1.0, 0.4), rotation: Quat::IDENTITY });
        }
    }
}

/// The app, a walker and two items beside it: a redware cup and a plain rock (no class): (app, walker, cup, rock).
fn setup() -> (App, Entity, Entity, Entity) {
    let ws = WorldspaceId::new("npc_hold");
    let mut app = App::new();
    app.add_plugins((TimePlugin, TunablesPlugin, PhysicsPlugin::default(), InteractionPlugin))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(1.0 / 60.0)))
        .insert_resource(ActiveWorldspace(Some(ws.clone())));
    crate::walkers::add_held(&mut app);
    app.add_systems(Update, bones.after(crate::npc_hold::link).before(ObjectUseSystems::Step));
    let mut db = RecordDb::new();
    register_kinds(&mut db).expect("kinds");
    let src = db.add_source("mw", &[]);
    apply_record_file(&mut db, src, OBJECT_USE, RecordFormat::Ron).expect("object_use.ron");
    rebuild_interaction_data(app.world_mut(), &db, &Vocabulary::default());
    rebuild_object_use_data(app.world_mut(), &db, &Vocabulary::default());
    let walker = spawn_wanderer(&mut app, &ws, WorldPos::ORIGIN, 9, 1);
    app.world_mut().entity_mut(walker).insert((CellCoord::default(), Transform::default()));
    let item = |app: &mut App, id: u128, record: &str, x: f32| {
        let at = WorldTransform { pos: WorldPos::ORIGIN.offset(Vec3::new(x, 0.8, 0.5)), ..WorldTransform::IDENTITY };
        let mut desc = BodyDesc::new(BodyKind::Dynamic { asleep: true }, at, ShapeRef::Box(Vec3::new(0.04, 0.05, 0.04)), Layer::DEBRIS);
        desc.mass = Some(0.3);
        let body = app.world_mut().resource_mut::<Physics>().insert(&ws, &desc);
        app.world_mut().resource_mut::<PhysicsStreaming>().insert_placed(&ws, PlacementId(id), body);
        app.world_mut()
            .spawn((
                ItemPivot { worldspace: ws.clone(), id: PlacementId(id), origin: WorldPos::ORIGIN },
                ItemBase { base: RecordRef::new("MISC", record), model: None },
                Transform::default(),
            ))
            .id()
    };
    let cup = item(&mut app, 81, "misc_com_redware_cup_01", 0.2);
    let rock = item(&mut app, 82, "misc_some_rock", -0.2);
    app.update();
    (app, walker, cup, rock)
}

fn run(app: &mut App, n: usize) {
    for _ in 0..n {
        app.update();
    }
}

fn holds(app: &App, walker: Entity) -> bool {
    app.world().get::<Holder>(walker).is_some_and(|h| h.carrier.held().is_some())
}

#[test]
fn a_walker_holds_a_cup_for_its_carry_use_and_lets_go() {
    let (mut app, walker, cup, _) = setup();
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    run(&mut app, 4);
    assert!(holds(&app, walker), "the walker's carrier grabbed the cup");
    let held = app.world().get::<HeldProp>(walker).expect("linked");
    assert_eq!((held.prop, held.class.as_ref().map(RecordId::as_str)), (cup, Some("cup")));
    assert_eq!(app.world().get::<ActiveUse>(walker).map(|a| a.use_id.as_str().to_owned()).as_deref(), Some("cup.carry"));
    assert!(matches!(app.world().get::<UseProp>(cup).map(|p| p.placement), Some(PropPlacement::InHand { .. })), "in the hand");
    // One at a time: a second ask is refused while it holds.
    app.world_mut().write_message(HoldProp { holder: walker, prop: cup });
    run(&mut app, 2);
    assert!(holds(&app, walker));

    app.world_mut().write_message(LetGo { holder: walker, at: None });
    run(&mut app, 3);
    assert!(!holds(&app, walker), "put down");
    assert!(app.world().get::<HeldProp>(walker).is_none() && app.world().get::<ActiveUse>(walker).is_none(), "the link went");
}

#[test]
fn a_walker_lets_go_of_an_item_with_no_use_at_once() {
    let (mut app, walker, _, rock) = setup();
    app.world_mut().write_message(HoldProp { holder: walker, prop: rock });
    run(&mut app, 5);
    assert!(!holds(&app, walker), "no class, no carry use: let go");
    assert!(app.world().get::<HeldProp>(walker).is_none() && app.world().get::<ActiveUse>(walker).is_none());
}
