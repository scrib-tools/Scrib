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
use sf_ui_screens::{InventoryLayout, InventoryScreen, ViewSlide, WearStage};

use super::*;
use crate::inventory::ItemRecords;

pub(crate) struct Rig {
    pub app: App,
    pub body: Entity,
    pub screen: Entity,
    pub nodes: WearStage,
}

pub(crate) fn open() -> Option<Rig> {
    open_as("player")
}

/// [`open`] with the body of the NPC `id`.
pub(crate) fn open_as(id: &str) -> Option<Rig> {
    open_with(id, mw_physics::ClothMode::Authored)
}

/// An app with the install's records, its characters and the stage, not finished yet.
pub(crate) fn app_with(cloth: mw_physics::ClothMode) -> Option<App> {
    let (baked, game) = (mw_testkit::bake()?, mw_testkit::game()?);
    let mut app = App::new();
    app.register_asset_source(bevy::asset::io::AssetSourceId::Default, sf_vfs::bevy::asset_source(game.vfs.clone()));
    let render = RenderPlugin { render_creation: RenderCreation::Automatic(Box::new(WgpuSettings { backends: None, ..WgpuSettings::default() })), ..RenderPlugin::default() };
    let window = WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() };
    app.add_plugins(DefaultPlugins.set(render).set(window).disable::<bevy::winit::WinitPlugin>().disable::<bevy::log::LogPlugin>())
        .add_plugins((mw_assets::MwAssetsPlugin { vfs: game.vfs.clone() }, sf_picture_bevy::PicturePlugin { folder: None }, StagePlugin));
    mw_actors_bevy::actors::add(&mut app, game.db.clone(), game.vfs.clone(), baked.store.clone(), baked.manifest.clone(), cloth);
    app.insert_resource(ItemRecords(game.db.clone())).init_resource::<InventoryCameraSettings>();
    Some(app)
}

pub(crate) fn open_with(id: &str, cloth: mw_physics::ClothMode) -> Option<Rig> {
    let (game, mut app) = (mw_testkit::game()?, app_with(cloth)?);
    add(&mut app);
    app.finish();
    app.cleanup();

    let player = game.db.get::<tes3::esp::Npc>(&RecordId::new(id)).expect("the NPC record");
    let worn = player.inventory.iter().map(|(_, id)| RecordId::new(id.as_str())).collect::<Vec<_>>();
    let dressed = Character::Record { kind: "NPC_".into(), id: RecordId::new(id), state: CharacterState { worn: Some(worn), held: None, person: None } };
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
    pub fn frames(&mut self, n: usize) {
        for _ in 0..n {
            self.app.update();
        }
    }

    pub fn layout(&mut self, layout: InventoryLayout) {
        self.app.world_mut().get_mut::<InventoryScreen>(self.screen).unwrap().layout = layout;
        self.frames(6);
    }

    /// Parts of the body that are drawn, and copies of them.
    pub fn counts(&mut self) -> (usize, usize) {
        let body = self.body;
        let world = self.app.world_mut();
        let mut parts = world.query_filtered::<Entity, (With<Mesh3d>, With<MeshMaterial3d<StandardMaterial>>, (Without<StageCopy>, Without<ViewCopy>))>();
        let ours: Vec<Entity> = parts.iter(world).collect();
        let originals = ours.into_iter().filter(|&e| is_below(world, e, body)).count();
        let copies = world.query_filtered::<Entity, With<StageCopy>>().iter(world).filter(|&e| is_below(world, e, body)).count();
        (originals, copies)
    }

    pub fn shot(&self) -> Option<StageShot> {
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
    rig.app.world_mut().get_mut::<InventoryScreen>(rig.screen).unwrap().choose_wear_slot(&RecordId::new("helmet"));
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

/// While the pages slide (the screen has a `ViewSlide`) the body stays on its stage until its page is gone, and the screen's
/// one dim never moves and is never lighter than the weaker of its two rest strengths: the bag's scrim and `stage.backdrop.dim`.
/// A turn-round (back to the Wear view while the page is still going) keeps both.
#[test]
fn the_stage_lives_until_its_page_is_gone_and_the_dim_never_lets_the_place_through() {
    let Some(mut rig) = open() else { return };
    let (scrim, stage_dim) = (0.8_f32, sf_stage_bevy::tunables::DIM.default_value());
    let weaker = scrim.min(stage_dim) - 1e-3;
    let dim = rig.nodes.dim;
    rig.app.world_mut().entity_mut(dim).insert(BackgroundColor(Color::srgba(0.0, 0.0, 0.0, scrim)));
    rig.app.world_mut().entity_mut(rig.screen).insert(ViewSlide::default());
    let watch = |rig: &mut Rig, frames: usize| {
        for _ in 0..frames {
            rig.frames(1);
            let alpha = rig.app.world().get::<BackgroundColor>(dim).unwrap().0.alpha();
            assert!(alpha >= weaker, "the place shows through: {alpha} < {weaker}");
            assert_eq!(rig.app.world().get::<UiTransform>(dim).map(|t| t.translation), Some(Val2::ZERO), "the dim never moves");
        }
    };
    watch(&mut rig, 2);
    rig.layout(InventoryLayout::Wear);
    watch(&mut rig, 40);
    assert!(rig.counts().1 > 0 && rig.app.world().get::<StageView>(rig.nodes.stage).is_some());

    // To the bag with the page still going: the stage and the body stay, and so does the dim.
    rig.layout(InventoryLayout::Carry);
    watch(&mut rig, 40);
    assert!(rig.app.world().get::<StageView>(rig.nodes.stage).is_some(), "the body stays while its page slides out");
    assert!(rig.counts().1 > 0);
    // Turned round: back to the Wear view.
    rig.layout(InventoryLayout::Wear);
    watch(&mut rig, 40);
    assert!(rig.app.world().get::<StageView>(rig.nodes.stage).is_some());
    rig.layout(InventoryLayout::Carry);

    // The page is gone (its stage node with it): the body goes, and the dim eases to the bag's scrim.
    rig.app.world_mut().despawn(rig.nodes.stage);
    for _ in 0..40 {
        watch(&mut rig, 10);
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    assert_eq!(rig.counts().1, 0, "the body went with its page");
    let alpha = rig.app.world().get::<BackgroundColor>(dim).unwrap().0.alpha();
    assert!((alpha - scrim).abs() < 1e-2, "the dim is the scrim again: {alpha}");
}

/// The background is a row: with none chosen the first one shows (black dim at the slider's value, white glow at the sliders'
/// values: what the stage did before it was data), a made-up row chosen while the view is open shows its colour, picture and
/// glow at once, and an id no row has falls back to the first.
#[test]
fn a_made_up_backdrop_row_is_chosen_while_the_view_is_open() {
    let Some(mut rig) = open() else { return };
    let mut db = sf_records::RecordDb::new();
    sf_ui_inventory::register_kinds(&mut db).unwrap();
    let source = db.add_source("framework", &[]);
    let text = include_str!("../../../../../superfargoth/base/framework/records/inventory.ron");
    assert!(sf_records::apply_record_file(&mut db, source, text, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    let rows = r#"[
        define(kind: "inv.backdrop", id: "made_up", value: (colour: (0.1, 0.2, 0.3), image: Some("sf_ui_content://x/y.png"), dim: 0.5, glow_colour: (0.9, 0.1, 0.2), glow_strength: 2.0, glow_reach: 0.5, order: 50)),
        define(kind: "inv.backdrop", id: "other", value: (colour: (0.5, 0.5, 0.5), order: 60)),
    ]"#;
    let more = db.add_source("mod", &[source]);
    assert!(sf_records::apply_record_file(&mut db, more, rows, sf_records::RecordFormat::Ron).unwrap().errors.is_empty());
    rig.app.insert_resource(ItemRecords(std::sync::Arc::new(db)));
    rig.layout(InventoryLayout::Wear);
    rig.frames(20);
    let seen = |rig: &Rig| {
        let back = rig.app.world().get::<StageBackdrop>(rig.nodes.dim).unwrap().clone();
        let view = rig.app.world().get::<StageView>(rig.nodes.stage).unwrap();
        (back.color, back.strength, back.image, view.glow, view.glow_scale)
    };
    let (color, strength, image, glow, scale) = seen(&rig);
    assert_eq!((color, strength, image, glow, scale), (Color::srgb(0.0, 0.0, 0.0), 1.0, None, LinearRgba::WHITE, Vec2::ONE), "the default row is the old look");

    rig.app.insert_resource(BackdropChoice(Some(RecordId::new("made_up"))));
    rig.frames(3);
    let (color, strength, image, glow, scale) = seen(&rig);
    assert_eq!(color, Color::srgb(0.1, 0.2, 0.3));
    assert_eq!((strength, image.as_deref(), scale), (0.5, Some("sf_ui_content://x/y.png"), Vec2::new(2.0, 0.5)));
    assert_eq!(glow, LinearRgba::from(Color::srgb(0.9, 0.1, 0.2)));
    rig.frames(3);
    assert!(rig.app.world().get::<ImageNode>(rig.nodes.dim).is_some(), "its picture is on the dim node");

    rig.app.insert_resource(BackdropChoice(Some(RecordId::new("other"))));
    rig.frames(3);
    assert_eq!(seen(&rig).0, Color::srgb(0.5, 0.5, 0.5));
    rig.frames(3);
    assert!(rig.app.world().get::<ImageNode>(rig.nodes.dim).is_none(), "and gone with the row");
    rig.app.insert_resource(BackdropChoice(Some(RecordId::new("no_such_row"))));
    rig.frames(3);
    assert_eq!(seen(&rig).0, Color::srgb(0.0, 0.0, 0.0), "an unknown id shows the first row");
}

/// BG-312: Bevy draws a UI without a camera of its own on the window's camera of the highest order, active or not. The game's
/// UI is such a one: the stage's camera must never be on the window, or the whole UI is gone until it has its image. The
/// other rigs give the UI a camera by name and cannot see this.
#[test]
fn the_games_ui_stays_on_the_games_camera_while_the_view_opens_and_closes() {
    let Some(mut rig) = open() else { return };
    let game = rig.app.world_mut().spawn((Camera3d::default(), Camera::default())).id();
    let shown_on = |rig: &mut Rig| {
        let world = rig.app.world_mut();
        let mut state = bevy::ecs::system::SystemState::<DefaultUiCamera>::new(world);
        state.get(world).unwrap().get()
    };
    for (round, layout) in [InventoryLayout::Wear, InventoryLayout::Carry, InventoryLayout::Wear].into_iter().enumerate() {
        rig.app.world_mut().get_mut::<InventoryScreen>(rig.screen).unwrap().layout = layout;
        for frame in 0..40 {
            rig.frames(1);
            assert_eq!(shown_on(&mut rig), Some(game), "round {round}, frame {frame}: the UI left the game's camera");
        }
    }
}
