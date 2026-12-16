//! The Wear view's stage over the real install, without a GPU (`backends: None`, as `mw_exterior_bevy`'s live levels): which
//! parts of the player's body stand on the stage and when, where its shot is, how dark the place behind it is. How it looks
//! is the owner's to judge (`gpu_tests.rs` draws it). Run: `cargo test -p mw_rpg_bevy wear_camera::headless`.

use bevy::prelude::*;
use bevy::render::RenderPlugin;
use bevy::render::settings::{RenderCreation, WgpuSettings};
use bevy::window::ExitCondition;
use sf_character::CharacterState;
use sf_character_bevy::{Character, RoleLayers, StageCopy, ViewCopy};
use sf_records::RecordId;
use sf_stage_bevy::{StageBackdrop, StagePlugin, StageView};
use sf_tunables_bevy::{SetBy, Tunables};
use sf_ui_screens::{InventoryLayout, InventoryScreen, WearStage};

use super::*;
use crate::inventory::ItemRecords;

struct Rig {
    app: App,
    body: Entity,
    screen: Entity,
    nodes: WearStage,
}

fn open() -> Option<Rig> {
    let (baked, game) = (mw_testkit::bake()?, mw_testkit::game()?);
    let mut app = App::new();
    app.register_asset_source(bevy::asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(game.vfs.clone()));
    let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..WgpuSettings::default() })), ..RenderPlugin::default() };
    let window = WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() };
    app.add_plugins(DefaultPlugins.set(render).set(window).disable::<bevy::winit::WinitPlugin>().disable::<bevy::log::LogPlugin>())
        .add_plugins((mw_assets::MwAssetsPlugin { vfs: game.vfs.clone() }, sf_picture_bevy::PicturePlugin { folder: None }, StagePlugin));
    mw_actors_bevy::actors::add(&mut app, game.db.clone(), game.vfs.clone(), baked.store.clone(), baked.manifest.clone(), mw_physics::ClothMode::Authored);
    app.insert_resource(ItemRecords(game.db.clone())).init_resource::<InventoryCameraSettings>();
    add(&mut app);
    app.finish();
    app.cleanup();

    let player = game.db.get::<tes3::esp::Npc>(&RecordId::new("player")).expect("the player record");
    let worn = player.inventory.iter().map(|(_, id)| RecordId::new(id.as_str())).collect::<Vec<_>>();
    let dressed = Character::Record { kind: "NPC_".into(), id: RecordId::new("player"), state: CharacterState { worn: Some(worn), held: None } };
    let held = mw_actors_bevy::held::EquippedHeld(vec!["iron dagger".to_owned()]);
    // Opened from first person: the head and the arms are on no camera's layer.
    let body = app.world_mut().spawn((dressed, held, PlayerAvatar, RoleLayers::first_person(true), Transform::from_xyz(4.0, 2.0, -3.0), Visibility::Inherited)).id();
    // A node of the screen's own: the stage needs a UI camera to be laid out.
    let target = app.world_mut().resource_mut::<Assets<Image>>().add(Image::new_target_texture(1280, 720, bevy::render::render_resource::TextureFormat::Rgba8UnormSrgb, None));
    app.world_mut().spawn((Camera2d, bevy::camera::RenderTarget::Image(target.into())));
    let (stage, dim) = (app.world_mut().spawn(Node::default()).id(), app.world_mut().spawn(Node::default()).id());
    let data = crate::inventory_ui::inventory_data(&game.db);
    let view = sf_ui_inventory::InventoryView::new(sf_rpg::Holder::Player(sf_rpg::PlayerId::HOST), data.tabs.clone(), 1.0, 1.0);
    let nodes = WearStage { stage, dim };
    let screen = app.world_mut().spawn((InventoryScreen::new(view).with_layout(InventoryLayout::Carry).with_data(data, 0), nodes)).id();
    let mut rig = Rig { app, body, screen, nodes };
    for _ in 0..600 {
        rig.app.update();
        if rig.app.world().get::<CharacterBody>(body).is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(rig.app.world().get::<CharacterBody>(body).is_some(), "the body is built");
    Some(rig)
}

impl Rig {
    fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    fn layout(&mut self, layout: InventoryLayout) {
        self.app.world_mut().get_mut::<InventoryScreen>(self.screen).unwrap().layout = layout;
        self.frames(6);
    }

    /// Parts of the body that are drawn, and copies of them.
    fn counts(&mut self) -> (usize, usize) {
        let body = self.body;
        let world = self.app.world_mut();
        let mut parts = world.query_filtered::<Entity, (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>, (Without<StageCopy>, Without<ViewCopy>))>();
        let ours: Vec<Entity> = parts.iter(world).collect();
        let originals = ours.into_iter().filter(|&e| is_below(world, e, body)).count();
        let copies = world.query_filtered::<Entity, With<StageCopy>>().iter(world).filter(|&e| is_below(world, e, body)).count();
        (originals, copies)
    }

    fn shot(&self) -> Option<StageShot> {
        self.app.world().get::<StageView>(self.nodes.stage).map(|v| v.shot)
    }
}

fn is_below(world: &World, mut e: Entity, root: Entity) -> bool {
    while let Some(parent) = world.get::<ChildOf>(e) {
        e = parent.parent();
        if e == root {
            return true;
        }
    }
    false
}

/// The Wear view puts every part and held thing of the dressed player on the stage and takes them off again, an equip while it
/// is open follows, the place behind goes dark by `stage.backdrop.dim`, and a slot with a bone moves the shot; the shot is
/// the same wherever the body stands.
#[test]
fn the_wear_view_stages_the_whole_body_and_clears_it_away() {
    let Some(mut rig) = open() else { return };
    assert_eq!(rig.counts().1, 0, "nothing on a stage before the view");
    rig.layout(InventoryLayout::Wear);
    rig.frames(60);
    let (originals, copies) = rig.counts();
    assert!(originals > 3 && copies == originals, "every part has its copy: {originals} parts, {copies} copies");
    assert!(rig.app.world().get::<StageBackdrop>(rig.nodes.dim).is_some());

    // The shot: the whole body, then a slot with a bone; the body elsewhere (a corner, another turn) gives the same.
    let whole = rig.shot().expect("a shot");
    rig.app.world_mut().get_mut::<InventoryScreen>(rig.screen).unwrap().choose_wear_slot(&RecordId::new("head"));
    rig.frames(4);
    let head = rig.shot().unwrap();
    assert_ne!(head, whole, "the head's shot is not the whole body's");
    rig.app.world_mut().get_mut::<Transform>(rig.body).unwrap().translation = Vec3::new(-40.0, 9.0, 11.0);
    rig.frames(4);
    // (The bone breathes with the body's idle clip: centimetres, not metres.)
    let moved = rig.shot().unwrap();
    assert!((moved.eye - head.eye).length() < 0.1 && (moved.aim - head.aim).length() < 0.1, "the shot is in the body's space, no wall or place changes it: {moved:?} / {head:?}");

    // An equip while it is open: the new piece has its copy.
    if let Character::Record { state, .. } = &mut *rig.app.world_mut().get_mut::<Character>(rig.body).unwrap() {
        state.worn.get_or_insert_with(Vec::new).push(RecordId::new("iron_cuirass"));
    }
    for _ in 0..300 {
        rig.frames(1);
        let (o, c) = rig.counts();
        if o > originals && c == o {
            break;
        }
    }
    let (o, c) = rig.counts();
    assert!(o > originals && c == o, "the equipped piece is on the stage: {o} parts, {c} copies");

    // The dim follows its tunable.
    let alpha = |rig: &Rig| rig.app.world().get::<BackgroundColor>(rig.nodes.dim).unwrap().0.alpha();
    rig.frames(120);
    let id = rig.app.world().resource::<Tunables>().id_of(&sf_stage_bevy::tunables::DIM).unwrap();
    let before = alpha(&rig);
    assert!(before > 0.5, "the place is dark: {before}");
    rig.app.world_mut().resource_mut::<Tunables>().write(id, 0.2_f32, SetBy::Console).unwrap();
    // Not the page slide: the dim eases by `stage.fade_s` (0.25 s) of real wall-clock time (`sf_stage_bevy` `backdrop::dim`, `Time<Real>`),
    // and a headless frame takes a few ms, so a handful of frames has not covered it; 30 do with margin.
    rig.frames(30);
    assert!((alpha(&rig) - 0.2).abs() < 1e-3 && alpha(&rig) < before, "the dim follows stage.backdrop.dim: {}", alpha(&rig));

    // The bag, and the view again, and closed: nothing is left on the stage.
    rig.layout(InventoryLayout::Carry);
    assert_eq!(rig.counts().1, 0, "none after the switch to the bag");
    rig.layout(InventoryLayout::Wear);
    assert!(rig.counts().1 > 0);
    let screen = rig.screen;
    rig.app.world_mut().despawn(screen);
    rig.app.world_mut().despawn(rig.nodes.stage);
    rig.frames(6);
    assert_eq!(rig.counts().1, 0, "none after it closes");
}
